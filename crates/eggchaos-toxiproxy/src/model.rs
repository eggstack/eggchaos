use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Toxiproxy-compatible proxy JSON shape (responses).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proxy {
    /// Name.
    pub name: String,
    /// Listener.
    pub listen: String,
    /// Fixed upstream.
    pub upstream: String,
    /// Enabled state.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Optional logger object emitted by the oracle-compatible response.
    #[serde(rename = "Logger", default)]
    pub logger: Option<Value>,
    /// Toxics attached to the proxy.
    #[serde(default)]
    pub toxics: Vec<Toxic>,
}

fn default_true() -> bool {
    true
}

/// Compatibility proxy create/populate/update input. `toxics` on create
/// (which the oracle ignores) is accepted and dropped; any other unknown
/// field is rejected.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProxyInput {
    /// Name; required on create/populate entries.
    #[serde(default)]
    pub name: Option<String>,
    /// Listener; absent means an ephemeral loopback listener.
    #[serde(default)]
    pub listen: Option<String>,
    /// Fixed upstream; required on create/populate entries.
    #[serde(default)]
    pub upstream: Option<String>,
    /// Enabled state; defaults to true.
    #[serde(default)]
    pub enabled: Option<bool>,
    /// Tolerated oracle-compat field: ignored on create/populate.
    #[serde(default)]
    pub toxics: Option<serde_json::Value>,
}

/// Compatibility proxy update input: every field is optional.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProxyUpdate {
    /// Replacement listener (restart-class).
    #[serde(default)]
    pub listen: Option<String>,
    /// Replacement fixed target (restart-class).
    #[serde(default)]
    pub upstream: Option<String>,
    /// Enable or disable the listener lifecycle.
    #[serde(default)]
    pub enabled: Option<bool>,
}

/// Toxiproxy v2.12 toxic JSON shape.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Toxic {
    /// Optional stable name; absent defaults to `<type>_<stream>`.
    #[serde(default)]
    pub name: Option<String>,
    /// Toxic type.
    pub r#type: String,
    /// Direction; Toxiproxy defaults to downstream.
    #[serde(default = "default_stream")]
    pub stream: String,
    /// Activation probability; defaults to 1.0.
    #[serde(default = "default_toxicity")]
    pub toxicity: f64,
    /// Typed toxic attributes; omitted attributes default to zero.
    #[serde(default)]
    pub attributes: ToxicAttributes,
}

fn default_stream() -> String {
    "downstream".into()
}
fn default_toxicity() -> f64 {
    1.0
}

/// Compatibility toxic update input. `type` and `stream` are accepted and
/// ignored, matching the oracle: updates only change toxicity and the
/// same-type attributes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToxicUpdate {
    /// Ignored; toxic type is immutable.
    #[serde(default)]
    pub r#type: Option<String>,
    /// Ignored; toxic direction is immutable.
    #[serde(default)]
    pub stream: Option<String>,
    /// Replacement activation probability.
    #[serde(default)]
    pub toxicity: Option<f64>,
    /// Replacement attributes; only keys belonging to the toxic's own type
    /// are applied.
    #[serde(default)]
    pub attributes: Option<ToxicAttributes>,
}

/// Bounded v2.12 toxic attribute superset. All fields are optional on input;
/// omitted attributes default to zero per the oracle baseline.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToxicAttributes {
    /// Milliseconds of latency.
    pub latency: Option<u64>,
    /// Milliseconds of jitter.
    pub jitter: Option<u64>,
    /// Bandwidth rate in oracle units (KiB/s).
    pub rate: Option<u64>,
    /// Slice average size.
    pub average_size: Option<u64>,
    /// Slice variation.
    pub size_variation: Option<u64>,
    /// Slice delay in microseconds; `slow_close` delay in milliseconds.
    pub delay: Option<u64>,
    /// Timeout in milliseconds.
    pub timeout: Option<u64>,
    /// Limit bytes.
    pub bytes: Option<u64>,
    /// Post-v2.12 packet loss baseline probability in [0, 1].
    pub loss_rate: Option<f64>,
    /// Post-v2.12 packet loss burst-correlation addend in [0, 1].
    pub correlation: Option<f64>,
}

/// Toxiproxy compatibility profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CompatProfile {
    /// Strict Toxiproxy v2.12 profile.
    #[serde(rename = "strict-v2.12")]
    StrictV2_12,
    /// Post-v2.12 profile pinned to `40f7fd31bee529d824116bd2a11a9e3425e904ec`.
    /// Adds `packet_loss` with `loss_rate` and `correlation`.
    #[serde(rename = "post-v2.12-2026-09-25")]
    PostV2_12_2026_09_25,
}

impl Default for CompatProfile {
    fn default() -> Self {
        Self::StrictV2_12
    }
}

impl CompatProfile {
    /// Stable lower-kebab-case spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StrictV2_12 => "strict-v2.12",
            Self::PostV2_12_2026_09_25 => "post-v2.12-2026-09-25",
        }
    }
    /// Whether this profile exposes the post-v2.12 `packet_loss` toxic.
    pub const fn accepts_packet_loss(self) -> bool {
        matches!(self, Self::PostV2_12_2026_09_25)
    }
}
