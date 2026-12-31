use std::{num::NonZeroU64, time::Duration};

use eggchaos_core::{
    BandwidthConfig, BlackholeConfig, Direction, DisconnectConfig, FaultId, FaultKind, FaultPlan,
    FaultSpec, LatencyConfig, LimitDataConfig, Probability, SliceConfig, SlowCloseConfig,
    StreamLossConfig,
};
use eggchaos_server::{ProxySpec, ProxyView};
use serde_json::{json, Value};

use crate::error::{CompatError, CompatibilityError};
use crate::model::{CompatProfile, Proxy, Toxic, ToxicAttributes};

pub(crate) fn parse_stream(stream: &str) -> Result<Direction, CompatError> {
    if stream.eq_ignore_ascii_case("upstream") {
        Ok(Direction::Upstream)
    } else if stream.eq_ignore_ascii_case("downstream") {
        Ok(Direction::Downstream)
    } else {
        Err(CompatError::invalid_stream())
    }
}

pub(crate) fn clamp_toxicity(toxicity: f64) -> Result<f64, CompatError> {
    if toxicity.is_finite() {
        Ok(toxicity.clamp(0.0, 1.0))
    } else {
        Err(CompatError::new(400, "toxicity must be finite"))
    }
}

pub(crate) fn toxic_name(toxic: &Toxic, direction: Direction) -> String {
    toxic
        .name
        .as_deref()
        .filter(|name| !name.is_empty())
        .map_or_else(
            || format!("{}_{}", toxic.r#type, direction.as_str()),
            str::to_owned,
        )
}

pub(crate) fn fault_identity(
    name: String,
    toxicity: f64,
) -> Result<(FaultId, Probability), CompatibilityError> {
    let id = FaultId::new(name).map_err(|error| CompatibilityError::Invalid(error.to_string()))?;
    let toxicity =
        clamp_toxicity(toxicity).map_err(|error| CompatibilityError::Invalid(error.message))?;
    let probability = Probability::new(toxicity)
        .map_err(|error| CompatibilityError::Invalid(error.to_string()))?;
    Ok((id, probability))
}

pub(crate) fn kind_from_attrs(
    kind: &str,
    attrs: &ToxicAttributes,
    profile: CompatProfile,
) -> Result<FaultKind, CompatError> {
    let clamp_probability = |value: f64| value.clamp(0.0, 1.0);
    match kind {
        "latency" => Ok(FaultKind::Latency(LatencyConfig {
            delay: Duration::from_millis(attrs.latency.unwrap_or(0)),
            jitter: Duration::from_millis(attrs.jitter.unwrap_or(0)),
            max_buffer_bytes: NonZeroU64::new(64 * 1024).unwrap(),
        })),
        "bandwidth" => Ok(FaultKind::Bandwidth(BandwidthConfig {
            bytes_per_second: NonZeroU64::new(attrs.rate.unwrap_or(1).max(1).saturating_mul(1024))
                .expect("rate is non-zero after max(1)"),
            burst_bytes: NonZeroU64::new(64 * 1024).unwrap(),
        })),
        "timeout" => Ok(FaultKind::Blackhole(BlackholeConfig {
            close_after: attrs
                .timeout
                .filter(|timeout| *timeout > 0)
                .map(Duration::from_millis),
        })),
        "slow_close" => Ok(FaultKind::SlowClose(SlowCloseConfig {
            delay: Duration::from_millis(attrs.delay.unwrap_or(0)),
        })),
        "reset_peer" => Ok(FaultKind::Disconnect(DisconnectConfig {
            after: Duration::from_millis(attrs.timeout.unwrap_or(0)),
            hard_reset: true,
        })),
        "slicer" => Ok(FaultKind::Slice(SliceConfig {
            average_size: NonZeroU64::new(attrs.average_size.unwrap_or(1).max(1))
                .expect("average_size is non-zero after max(1)"),
            variation: attrs.size_variation.unwrap_or(0),
            delay: Duration::from_micros(attrs.delay.unwrap_or(0)),
        })),
        "limit_data" => Ok(FaultKind::LimitData(LimitDataConfig {
            bytes: NonZeroU64::new(attrs.bytes.unwrap_or(1).max(1))
                .expect("bytes is non-zero after max(1)"),
        })),
        "packet_loss" => {
            if !profile.accepts_packet_loss() {
                return Err(CompatError::invalid_type());
            }
            let loss_rate = clamp_probability(attrs.loss_rate.unwrap_or(0.0));
            let correlation = clamp_probability(attrs.correlation.unwrap_or(0.0));
            Ok(FaultKind::StreamLoss(StreamLossConfig {
                loss_rate: Probability::new(loss_rate)
                    .map_err(|error| CompatError::new(400, error.to_string()))?,
                correlation: Probability::new(correlation)
                    .map_err(|error| CompatError::new(400, error.to_string()))?,
            }))
        }
        _ => Err(CompatError::invalid_type()),
    }
}

#[allow(clippy::cast_possible_truncation)]
pub(crate) fn attrs_from_kind(
    kind: &FaultKind,
    profile: CompatProfile,
) -> Result<(&'static str, ToxicAttributes), CompatError> {
    match *kind {
        // Native durations are nanosecond-precise; the oracle toxics carry
        // millisecond (latency/jitter/timeout/delay) or microsecond
        // (slicer delay) units. Sub-unit precision truncates on export: a
        // documented divergence, not a silent no-op.
        FaultKind::Latency(config) => Ok((
            "latency",
            ToxicAttributes {
                latency: Some(config.delay.as_millis().min(u128::from(u64::MAX)) as u64),
                jitter: Some(config.jitter.as_millis().min(u128::from(u64::MAX)) as u64),
                ..ToxicAttributes::default()
            },
        )),
        FaultKind::Bandwidth(config) => Ok((
            "bandwidth",
            ToxicAttributes {
                // Native stores exact bytes/s; the oracle toxic carries
                // KiB/s. Round to nearest (min 1) and document the
                // sub-KiB divergence: non-1024 multiples do not round-trip.
                rate: Some(((config.bytes_per_second.get() + 512) / 1024).max(1)),
                ..ToxicAttributes::default()
            },
        )),
        FaultKind::Blackhole(config) => Ok((
            "timeout",
            ToxicAttributes {
                timeout: Some(config.close_after.map_or(0, |after| {
                    after.as_millis().min(u128::from(u64::MAX)) as u64
                })),
                ..ToxicAttributes::default()
            },
        )),
        FaultKind::LimitData(config) => Ok((
            "limit_data",
            ToxicAttributes {
                bytes: Some(config.bytes.get()),
                ..ToxicAttributes::default()
            },
        )),
        FaultKind::SlowClose(config) => Ok((
            "slow_close",
            ToxicAttributes {
                delay: Some(config.delay.as_millis().min(u128::from(u64::MAX)) as u64),
                ..ToxicAttributes::default()
            },
        )),
        FaultKind::Slice(config) => Ok((
            "slicer",
            ToxicAttributes {
                average_size: Some(config.average_size.get()),
                size_variation: Some(config.variation),
                delay: Some(config.delay.as_micros().min(u128::from(u64::MAX)) as u64),
                ..ToxicAttributes::default()
            },
        )),
        FaultKind::Disconnect(config) => Ok((
            "reset_peer",
            ToxicAttributes {
                timeout: Some(config.after.as_millis().min(u128::from(u64::MAX)) as u64),
                ..ToxicAttributes::default()
            },
        )),
        FaultKind::StreamLoss(config) => {
            // Reverse mapping must be profile-aware so a native
            // `stream-loss` never silently becomes another toxic in the
            // strict v2.12 frozen profile.
            if profile.accepts_packet_loss() {
                Ok((
                    "packet_loss",
                    ToxicAttributes {
                        loss_rate: Some(config.loss_rate.get()),
                        correlation: Some(config.correlation.get()),
                        ..ToxicAttributes::default()
                    },
                ))
            } else {
                Err(CompatError::invalid_type())
            }
        }
    }
}

fn attributes_object(kind: &str, attrs: &ToxicAttributes) -> Value {
    let get = |value: Option<u64>| value.unwrap_or(0);
    let get_f64 = |value: Option<f64>| value.unwrap_or(0.0);
    match kind {
        "latency" => json!({"latency": get(attrs.latency), "jitter": get(attrs.jitter)}),
        "bandwidth" => json!({"rate": get(attrs.rate)}),
        "slow_close" => json!({"delay": get(attrs.delay)}),
        "timeout" | "reset_peer" => json!({"timeout": get(attrs.timeout)}),
        "slicer" => {
            json!({"average_size": get(attrs.average_size), "size_variation": get(attrs.size_variation), "delay": get(attrs.delay)})
        }
        "limit_data" => json!({"bytes": get(attrs.bytes)}),
        "packet_loss" => json!({
            "loss_rate": get_f64(attrs.loss_rate),
            "correlation": get_f64(attrs.correlation),
        }),
        _ => json!({}),
    }
}

/// Render a native fault as a toxic object for the selected profile.
pub fn fault_to_toxic(
    direction: Direction,
    fault: &FaultSpec,
    profile: CompatProfile,
) -> Result<Value, CompatError> {
    let (kind, attrs) = attrs_from_kind(&fault.kind, profile)?;
    Ok(json!({
        "name": fault.id.as_str(),
        "type": kind,
        "stream": direction.as_str(),
        "toxicity": fault.probability.get(),
        "attributes": attributes_object(kind, &attrs),
    }))
}

pub(crate) fn merge_attributes(
    kind: &str,
    base: &ToxicAttributes,
    patch: &ToxicAttributes,
) -> ToxicAttributes {
    let pick = |current: Option<u64>, incoming: Option<u64>| incoming.or(current);
    let pick_f = |current: Option<f64>, incoming: Option<f64>| incoming.or(current);
    match kind {
        "latency" => ToxicAttributes {
            latency: pick(base.latency, patch.latency),
            jitter: pick(base.jitter, patch.jitter),
            ..ToxicAttributes::default()
        },
        "bandwidth" => ToxicAttributes {
            rate: pick(base.rate, patch.rate),
            ..ToxicAttributes::default()
        },
        "slow_close" => ToxicAttributes {
            delay: pick(base.delay, patch.delay),
            ..ToxicAttributes::default()
        },
        "timeout" | "reset_peer" => ToxicAttributes {
            timeout: pick(base.timeout, patch.timeout),
            ..ToxicAttributes::default()
        },
        "slicer" => ToxicAttributes {
            average_size: pick(base.average_size, patch.average_size),
            size_variation: pick(base.size_variation, patch.size_variation),
            delay: pick(base.delay, patch.delay),
            ..ToxicAttributes::default()
        },
        "limit_data" => ToxicAttributes {
            bytes: pick(base.bytes, patch.bytes),
            ..ToxicAttributes::default()
        },
        "packet_loss" => ToxicAttributes {
            loss_rate: pick_f(base.loss_rate, patch.loss_rate),
            correlation: pick_f(base.correlation, patch.correlation),
            ..ToxicAttributes::default()
        },
        _ => ToxicAttributes::default(),
    }
}

impl Toxic {
    /// Translate this toxic using the strict v2.12 profile.
    pub fn to_fault(&self) -> Result<(Direction, FaultSpec), CompatibilityError> {
        self.to_fault_with_profile(&CompatProfile::default())
    }

    /// Profile-aware variant: post-v2.12 profiles can translate
    /// `packet_loss`; strict v2.12 rejects it as an unsupported toxic.
    pub fn to_fault_with_profile(
        &self,
        profile: &CompatProfile,
    ) -> Result<(Direction, FaultSpec), CompatibilityError> {
        let direction = parse_stream(&self.stream)
            .map_err(|error| CompatibilityError::Invalid(error.message))?;
        if !matches!(
            self.r#type.as_str(),
            "latency"
                | "bandwidth"
                | "timeout"
                | "slow_close"
                | "reset_peer"
                | "slicer"
                | "limit_data"
                | "packet_loss"
        ) {
            return Err(CompatibilityError::Unsupported(self.r#type.clone()));
        }
        // Strict v2.12 rejects `packet_loss` as unsupported before kind
        // translation (which would otherwise report it as invalid type).
        if self.r#type == "packet_loss" && !profile.clone().accepts_packet_loss() {
            return Err(CompatibilityError::Unsupported("packet_loss".into()));
        }
        let kind = kind_from_attrs(&self.r#type, &self.attributes, profile.clone())
            .map_err(|error| CompatibilityError::Invalid(error.message))?;
        let (id, probability) = fault_identity(toxic_name(self, direction), self.toxicity)?;
        Ok((
            direction,
            FaultSpec {
                id,
                probability,
                kind,
            },
        ))
    }
}

/// Translate a Toxiproxy proxy into the native fixed-target model.
pub fn translate_proxy(proxy: &Proxy) -> Result<ProxySpec, CompatibilityError> {
    translate_proxy_with_profile(proxy, &CompatProfile::default())
}

/// Profile-aware proxy translation. `translate_proxy` remains strict v2.12.
pub fn translate_proxy_with_profile(
    proxy: &Proxy,
    profile: &CompatProfile,
) -> Result<ProxySpec, CompatibilityError> {
    let listen = proxy
        .listen
        .parse()
        .map_err(|e: std::net::AddrParseError| CompatibilityError::Address(e.to_string()))?;
    let upstream = proxy
        .upstream
        .parse()
        .map_err(|e: std::net::AddrParseError| CompatibilityError::Address(e.to_string()))?;
    let mut native = ProxySpec::new(proxy.name.clone(), listen, upstream);
    native.enabled = proxy.enabled;
    let mut up = Vec::new();
    let mut down = Vec::new();
    for toxic in &proxy.toxics {
        let (direction, fault) = toxic.to_fault_with_profile(profile)?;
        if direction == Direction::Upstream {
            up.push(fault);
        } else {
            down.push(fault);
        }
    }
    native.upstream_faults =
        FaultPlan::new(up).map_err(|e| CompatibilityError::Invalid(e.to_string()))?;
    native.downstream_faults =
        FaultPlan::new(down).map_err(|e| CompatibilityError::Invalid(e.to_string()))?;
    Ok(native)
}

/// Render a canonical proxy view as a compatibility JSON object.
#[allow(clippy::needless_pass_by_value)]
pub fn proxy_json(view: &ProxyView, profile: CompatProfile) -> Result<Value, CompatError> {
    let listen = view.bound_addr.unwrap_or(view.listen);
    let mut toxics = Vec::new();
    for fault in view.upstream_faults.faults() {
        match fault_to_toxic(Direction::Upstream, fault, profile.clone()) {
            Ok(value) => toxics.push(value),
            Err(error) => return Err(error),
        }
    }
    for fault in view.downstream_faults.faults() {
        match fault_to_toxic(Direction::Downstream, fault, profile.clone()) {
            Ok(value) => toxics.push(value),
            Err(error) => return Err(error),
        }
    }
    Ok(json!({
        "name": view.name,
        "listen": listen.to_string(),
        "upstream": view.upstream.to_string(),
        "enabled": view.enabled,
        "Logger": {},
        "toxics": toxics,
    }))
}
