use std::collections::BTreeMap;

use eggchaos_core::Direction;
use eggchaos_server::{
    ControlError, ControlState, FaultPatch, FaultUpsert, ProxyPatch, ProxySpec, ProxyView,
};
use serde_json::{json, Value};

use crate::error::CompatError;
use crate::model::{CompatProfile, ProxyInput, ProxyUpdate, Toxic, ToxicUpdate};
use crate::translate::{
    attrs_from_kind, clamp_toxicity, fault_identity, fault_to_toxic, kind_from_attrs,
    merge_attributes, parse_stream, proxy_json, toxic_name,
};

/// Native mutation authority facade for compatibility clients. Holds no proxy
/// or toxic definitions: reads derive from [`ControlState`] snapshots and
/// writes go through the native control authority.
#[derive(Clone)]
pub struct ToxiproxyAdapter {
    state: ControlState,
    profile: CompatProfile,
}

impl ToxiproxyAdapter {
    /// Create a compatibility facade with the strict-v2.12 default profile.
    pub fn new(state: ControlState) -> Self {
        Self::with_profile(state, CompatProfile::default())
    }
    /// Create a compatibility facade with an explicit profile.
    pub fn with_profile(state: ControlState, profile: CompatProfile) -> Self {
        Self { state, profile }
    }
    /// Active compatibility profile.
    pub fn profile(&self) -> CompatProfile {
        self.profile.clone()
    }

    /// Borrow the underlying native authority.
    pub fn control_state(&self) -> &ControlState {
        &self.state
    }

    /// List canonical proxy views.
    pub async fn list_views(&self) -> Vec<ProxyView> {
        self.state.list().await
    }

    /// List oracle-shaped proxies keyed by name.
    pub async fn list_json(&self) -> Result<BTreeMap<String, Value>, CompatError> {
        let profile = self.profile.clone();
        self.state
            .list()
            .await
            .into_iter()
            .map(|view| Ok((view.name.clone(), proxy_json(&view, profile.clone())?)))
            .collect()
    }

    /// Get one oracle-shaped proxy.
    pub async fn proxy_json(&self, name: &str) -> Result<Option<Value>, CompatError> {
        let profile = self.profile.clone();
        self.state
            .get(name)
            .await
            .map(|view| proxy_json(&view, profile))
            .transpose()
    }

    fn resolve_addrs(
        input: &ProxyInput,
    ) -> Result<(String, std::net::SocketAddr, std::net::SocketAddr), CompatError> {
        let name = input
            .name
            .clone()
            .filter(|name| !name.is_empty())
            .ok_or_else(|| CompatError::new(400, "missing required field: name"))?;
        let upstream = input
            .upstream
            .clone()
            .filter(|upstream| !upstream.is_empty())
            .ok_or_else(|| CompatError::new(400, "missing required field: upstream"))?;
        // Native fixed-target invariant: upstream must be a socket address.
        // The oracle stores arbitrary strings; this is a recorded divergence.
        let upstream_addr: std::net::SocketAddr = upstream
            .parse()
            .map_err(|error: std::net::AddrParseError| CompatError::new(400, error.to_string()))?;
        let listen_addr: std::net::SocketAddr = match input.listen.clone().filter(|l| !l.is_empty())
        {
            Some(listen) => listen.parse().map_err(|error: std::net::AddrParseError| {
                CompatError::new(400, error.to_string())
            })?,
            None => "127.0.0.1:0"
                .parse()
                .expect("loopback ephemeral addr parses"),
        };
        Ok((name, listen_addr, upstream_addr))
    }

    /// Create a proxy through the native authority. Disabled creates import
    /// the definition without binding, matching the oracle.
    pub async fn create(&self, input: ProxyInput) -> Result<Value, CompatError> {
        let (name, listen, upstream) = Self::resolve_addrs(&input)?;
        let enabled = input.enabled.unwrap_or(true);
        let mut spec = ProxySpec::new(name.clone(), listen, upstream);
        spec.enabled = enabled;
        let profile = self.profile.clone();
        if enabled {
            match self.state.create_proxy(spec).await {
                Ok((view, _)) => proxy_json(&view, profile),
                Err(ControlError::Conflict(_)) => Err(CompatError::proxy_exists()),
                Err(ControlError::BindFailed { reason, .. }) => Err(CompatError::new(
                    500,
                    format!("listen tcp {listen}: bind: {reason}"),
                )),
                Err(error) => Err(CompatError::new(400, error.to_string())),
            }
        } else {
            match self.state.import_definition(spec).await {
                Ok(_) => self
                    .proxy_json(&name)
                    .await?
                    .ok_or_else(CompatError::proxy_not_found),
                Err(ControlError::Conflict(_)) => Err(CompatError::proxy_exists()),
                Err(error) => Err(CompatError::new(400, error.to_string())),
            }
        }
    }

    /// Update listen/upstream/enabled through native restart-class machinery.
    /// Address parse failures are client errors, consistent with create.
    pub async fn update(&self, name: &str, patch: ProxyUpdate) -> Result<Value, CompatError> {
        if self.state.get(name).await.is_none() {
            return Err(CompatError::proxy_not_found());
        }
        if let Some(enabled) = patch.enabled {
            self.state
                .set_enabled(name, enabled)
                .await
                .map_err(Self::map_update_error)?;
        }
        if patch.listen.is_some() || patch.upstream.is_some() {
            let listen = patch
                .listen
                .map(|listen| {
                    listen.parse::<std::net::SocketAddr>().map_err(
                        |error: std::net::AddrParseError| CompatError::new(400, error.to_string()),
                    )
                })
                .transpose()?;
            let upstream = patch
                .upstream
                .map(|upstream| {
                    upstream.parse::<std::net::SocketAddr>().map_err(
                        |error: std::net::AddrParseError| CompatError::new(400, error.to_string()),
                    )
                })
                .transpose()?;
            self.state
                .update_proxy(
                    name,
                    ProxyPatch {
                        listen,
                        upstream,
                        enabled: None,
                        max_connections: None,
                        connect_timeout_ms: None,
                    },
                )
                .await
                .map_err(Self::map_update_error)?;
        }
        self.proxy_json(name)
            .await?
            .ok_or_else(CompatError::proxy_not_found)
    }

    fn map_update_error(error: ControlError) -> CompatError {
        match error {
            ControlError::NotFound(_) => CompatError::proxy_not_found(),
            ControlError::RestartFailed { reason, .. }
            | ControlError::BindFailed { reason, .. } => CompatError::new(500, reason),
            ControlError::Invalid(message) => CompatError::new(400, message),
            ControlError::Conflict(message) => CompatError::new(409, message),
        }
    }

    /// Delete a proxy through the native authority.
    pub async fn delete(&self, name: &str) -> Result<(), CompatError> {
        match self.state.delete_proxy(name).await {
            Ok(_) => Ok(()),
            Err(ControlError::NotFound(_)) => Err(CompatError::proxy_not_found()),
            Err(error) => Err(CompatError::new(400, error.to_string())),
        }
    }

    /// Populate proxies with oracle semantics: existing proxies whose
    /// listen+upstream match are returned untouched; entries with changed
    /// addresses are deleted and recreated (dropping toxics); unknown names
    /// are created; entries that fail to bind are skipped. Always 201.
    /// A missing entry name aborts with the oracle-exact 400 shape
    /// (1-based entry index, plus `"proxies":null`).
    pub async fn populate(&self, inputs: Vec<ProxyInput>) -> Result<Value, CompatError> {
        let mut rendered = Vec::with_capacity(inputs.len());
        for (index, input) in inputs.iter().enumerate() {
            if input.name.clone().filter(|n| !n.is_empty()).is_none() {
                return Err(CompatError {
                    status: 400,
                    message: format!("missing required field: name at proxy {}", index + 1),
                });
            }
            if let Some(value) = self.populate_entry(input).await {
                rendered.push(value);
            }
        }
        Ok(json!({ "proxies": Value::Array(rendered) }))
    }

    async fn populate_entry(&self, input: &ProxyInput) -> Option<Value> {
        let (name, listen, upstream) = Self::resolve_addrs(input).ok()?;
        let enabled = input.enabled.unwrap_or(true);
        if let Some(view) = self.state.get(&name).await {
            if view.listen == listen && view.upstream == upstream {
                // Keep-path preserves the existing proxy verbatim
                // (toxics and enabled state), matching the observed
                // v2.12.0 oracle which ignores the populate entry when
                // name/listen/upstream already exist.
                return proxy_json(&view, self.profile.clone()).ok();
            }
            // Changed addresses: delete and recreate (toxics drop by
            // construction), matching observed oracle replace behavior.
            let _ = self.state.delete_proxy(&name).await;
        }
        let mut spec = ProxySpec::new(name.clone(), listen, upstream);
        spec.enabled = enabled;
        if enabled {
            match self.state.create_proxy(spec).await {
                Ok((view, _)) => proxy_json(&view, self.profile.clone()).ok(),
                Err(_) => None,
            }
        } else {
            match self.state.import_definition(spec).await {
                Ok(_) => self.proxy_json(&name).await.ok().flatten(),
                Err(_) => None,
            }
        }
    }

    /// Add a toxic through native fault CRUD. Names are unique proxy-wide
    /// (both directions); the name defaults to `<type>_<stream>`.
    pub async fn add_toxic(&self, proxy: &str, toxic: Toxic) -> Result<Value, CompatError> {
        if self.state.get(proxy).await.is_none() {
            return Err(CompatError::proxy_not_found());
        }
        let direction = parse_stream(&toxic.stream)?;
        let profile = self.profile.clone();
        let kind = kind_from_attrs(&toxic.r#type, &toxic.attributes, profile.clone())?;
        // Empty-string names auto-generate like absent names: the pinned Go
        // client serializes an unset name as `""`, not null.
        let name = toxic_name(&toxic, direction);
        if self.state.get_fault(proxy, &name).await.is_some() {
            return Err(CompatError::toxic_exists());
        }
        let (id, probability) = fault_identity(name, toxic.toxicity).map_err(CompatError::from)?;
        match self
            .state
            .add_fault(
                proxy,
                FaultUpsert {
                    direction,
                    id: id.as_str().to_owned(),
                    probability: probability.get(),
                    kind,
                },
            )
            .await
        {
            Ok((direction, spec, _)) => fault_to_toxic(direction, &spec, profile),
            Err(ControlError::NotFound(_)) => Err(CompatError::proxy_not_found()),
            Err(ControlError::Conflict(_)) => Err(CompatError::toxic_exists()),
            Err(ControlError::Invalid(message)) => Err(CompatError::new(400, message)),
            Err(error) => Err(CompatError::new(400, error.to_string())),
        }
    }

    /// List toxics from live native snapshots (upstream faults then
    /// downstream faults; differential comparison sorts by name). A native
    /// fault with no compatibility mapping fails the listing.
    pub async fn list_toxics(&self, proxy: &str) -> Result<Vec<Value>, CompatError> {
        let Some((upstream, downstream)) = self.state.list_faults(proxy).await else {
            return Err(CompatError::proxy_not_found());
        };
        let profile = self.profile.clone();
        let mut toxics = Vec::with_capacity(upstream.len() + downstream.len());
        for fault in &upstream {
            match fault_to_toxic(Direction::Upstream, fault, profile.clone()) {
                Ok(value) => toxics.push(value),
                Err(error) => return Err(error),
            }
        }
        for fault in &downstream {
            match fault_to_toxic(Direction::Downstream, fault, profile.clone()) {
                Ok(value) => toxics.push(value),
                Err(error) => return Err(error),
            }
        }
        Ok(toxics)
    }

    /// Get one toxic from live native snapshots.
    pub async fn get_toxic(&self, proxy: &str, name: &str) -> Result<Value, CompatError> {
        let profile = self.profile.clone();
        match self.state.get_fault(proxy, name).await {
            Some((direction, spec)) => fault_to_toxic(direction, &spec, profile),
            None => {
                if self.state.get(proxy).await.is_none() {
                    Err(CompatError::proxy_not_found())
                } else {
                    Err(CompatError::toxic_not_found())
                }
            }
        }
    }

    /// Update toxicity and same-type attributes; type and stream are
    /// immutable and ignored, matching the oracle.
    pub async fn update_toxic(
        &self,
        proxy: &str,
        name: &str,
        patch: ToxicUpdate,
    ) -> Result<Value, CompatError> {
        let profile = self.profile.clone();
        let Some((_direction, existing)) = self.state.get_fault(proxy, name).await else {
            if self.state.get(proxy).await.is_none() {
                return Err(CompatError::proxy_not_found());
            }
            return Err(CompatError::toxic_not_found());
        };
        let (kind_name, base_attrs) = attrs_from_kind(&existing.kind, profile.clone())?;
        let merged = match patch.attributes {
            Some(attrs) => merge_attributes(kind_name, &base_attrs, &attrs),
            None => base_attrs,
        };
        let kind = kind_from_attrs(kind_name, &merged, profile.clone())?;
        let probability = match patch.toxicity {
            Some(toxicity) => clamp_toxicity(toxicity)?,
            None => existing.probability.get(),
        };
        match self
            .state
            .update_fault(
                proxy,
                name,
                FaultPatch {
                    probability: Some(probability),
                    kind: Some(kind),
                },
            )
            .await
        {
            Ok((direction, spec, _)) => fault_to_toxic(direction, &spec, profile),
            Err(ControlError::NotFound(_)) => Err(CompatError::toxic_not_found()),
            Err(ControlError::Invalid(message)) => Err(CompatError::new(400, message)),
            Err(error) => Err(CompatError::new(400, error.to_string())),
        }
    }

    /// Remove a toxic through native fault CRUD.
    pub async fn remove_toxic(&self, proxy: &str, name: &str) -> Result<(), CompatError> {
        match self.state.remove_fault(proxy, name).await {
            Ok(_) => Ok(()),
            Err(ControlError::NotFound(_)) => {
                if self.state.get(proxy).await.is_none() {
                    Err(CompatError::proxy_not_found())
                } else {
                    Err(CompatError::toxic_not_found())
                }
            }
            Err(error) => Err(CompatError::new(400, error.to_string())),
        }
    }

    /// Reset through the native authority: re-enable every proxy and clear
    /// all fault plans. Always reports success once committed.
    pub async fn reset(&self) -> Result<(), CompatError> {
        self.state
            .reset()
            .await
            .map(|_| ())
            .map_err(|error| CompatError::new(500, error.to_string()))
    }

    /// Return the profile's compatibility version identifier.
    pub fn version(&self) -> &'static str {
        match self.profile {
            CompatProfile::StrictV2_12 => "2.12.0",
            CompatProfile::PostV2_12_2026_09_25 => "git",
        }
    }
}
