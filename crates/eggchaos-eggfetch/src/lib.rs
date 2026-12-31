//! Composable Eggfetch [`Dialer`] integration for physical-stream faults.
//! Eggfetch retains HTTP/TLS ownership; one pooled connection shares one fault identity.
#![forbid(unsafe_code)]

use std::{
    collections::VecDeque,
    io,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use eggchaos_core::{BidirectionalChaosStream, FaultPlan, LiveBidirectionalEvidence, LivePolicy};
use eggfetch_core::{DialError, DialErrorKind, DialFuture, DialStream, DialTarget, Dialer};
use tokio::{net::lookup_host, time::timeout};

/// First successfully wrapped physical connection ordinal.
pub const INITIAL_CONNECTION_ORDINAL: u64 = 1;

/// Maximum byte length of a caller-supplied integration identity.
pub const MAX_INTEGRATION_ID_BYTES: usize = 128;

/// Maximum byte length retained from a connection-key provider failure.
pub const MAX_KEY_ERROR_BYTES: usize = 256;

/// Default capacity of [`RecordingObserver`].
pub const DEFAULT_RECORDING_CAPACITY: usize = 1024;

/// Maximum physical connect timeout accepted by [`DirectDialer`].
pub const MAX_CONNECT_TIMEOUT: Duration = Duration::from_secs(300);

/// Adapter configuration failure. Returned at configuration time, never
/// after a successful network dial.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ChaosConfigError {
    /// Caller integration identity exceeds [`MAX_INTEGRATION_ID_BYTES`].
    #[error("integration identity exceeds 128 bytes")]
    IntegrationIdTooLong,
    /// Connect timeout exceeds [`MAX_CONNECT_TIMEOUT`].
    #[error("connect timeout exceeds 300 seconds")]
    ConnectTimeoutTooLong,
}

/// Connection-key provider failure. Fails the dial before any byte is
/// exposed to Eggfetch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyError {
    message: String,
}

impl KeyError {
    /// Construct a bounded provider error; overlong messages are truncated
    /// to [`MAX_KEY_ERROR_BYTES`] bytes on a character boundary.
    pub fn new(message: impl Into<String>) -> Self {
        let message = message.into();
        let truncated = truncate_to_bytes(&message, MAX_KEY_ERROR_BYTES);
        Self { message: truncated }
    }

    /// Bounded failure description (no payloads, no secrets).
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl std::fmt::Display for KeyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "connection key provider failed: {}", self.message)
    }
}

impl std::error::Error for KeyError {}

fn truncate_to_bytes(input: &str, max_bytes: usize) -> String {
    if input.len() <= max_bytes {
        return input.to_owned();
    }
    let mut end = max_bytes;
    while !input.is_char_boundary(end) {
        end -= 1;
    }
    input[..end].to_owned()
}

/// Inputs available to deterministic physical connection-key providers.
#[derive(Debug, Clone, Copy)]
pub struct ConnectionKeyContext<'a> {
    /// Adapter-local physical connection ordinal (`1, 2, ...`).
    pub ordinal: u64,
    /// Logical dial target supplied to the inner dialer.
    pub target: &'a DialTarget,
    /// Caller integration identity (possibly empty).
    pub integration_id: &'a str,
}

/// Caller-controlled source of deterministic physical connection keys.
pub trait ConnectionKeyProvider: Send + Sync + 'static {
    /// Derive a key for one physical dial; errors fail the dial before handoff.
    fn connection_key(&self, ctx: &ConnectionKeyContext<'_>) -> Result<u64, KeyError>;
}

impl<T> ConnectionKeyProvider for Arc<T>
where
    T: ConnectionKeyProvider + ?Sized,
{
    fn connection_key(&self, ctx: &ConnectionKeyContext<'_>) -> Result<u64, KeyError> {
        self.as_ref().connection_key(ctx)
    }
}

/// Default provider using the physical connection ordinal as its key.
#[derive(Debug, Clone, Copy, Default)]
pub struct DefaultConnectionKeyProvider;

impl ConnectionKeyProvider for DefaultConnectionKeyProvider {
    fn connection_key(&self, ctx: &ConnectionKeyContext<'_>) -> Result<u64, KeyError> {
        Ok(ctx.ordinal)
    }
}

/// Bounded transport metadata delivered per successfully wrapped dial.
#[derive(Debug, Clone)]
pub struct ConnectionReport {
    /// Adapter-local physical connection ordinal.
    pub ordinal: u64,
    /// Derived deterministic connection key (fault identity for life).
    pub connection_key: u64,
    /// Logical target host (from [`DialTarget`]; never credentials).
    pub target_host: String,
    /// Logical target port.
    pub target_port: u16,
    /// Caller integration identity.
    pub integration_id: Arc<str>,
    /// Shareable live evidence; safe to inspect after stream drop.
    pub evidence: LiveBidirectionalEvidence,
}

/// Synchronous hook invoked before each wrapped stream is handed to Eggfetch.
/// Implementations must be non-blocking and retain only bounded metadata.
pub trait ConnectionObserver: Send + Sync + 'static {
    /// Observe one wrapped physical connection.
    fn on_connection(&self, report: &ConnectionReport);
}

impl<T> ConnectionObserver for Arc<T>
where
    T: ConnectionObserver + ?Sized,
{
    fn on_connection(&self, report: &ConnectionReport) {
        self.as_ref().on_connection(report);
    }
}

/// One retained connection record: bounded metadata plus a snapshot.
#[derive(Debug, Clone)]
pub struct ConnectionRecord {
    /// Adapter-local physical connection ordinal.
    pub ordinal: u64,
    /// Derived deterministic connection key.
    pub connection_key: u64,
    /// Logical target host.
    pub target_host: String,
    /// Logical target port.
    pub target_port: u16,
    /// Caller integration identity.
    pub integration_id: Arc<str>,
    /// Live evidence handle (readable after stream drop).
    pub evidence: LiveBidirectionalEvidence,
}

/// Bounded test observer that evicts the oldest record when full.
#[derive(Debug)]
pub struct RecordingObserver {
    capacity: usize,
    records: Mutex<VecDeque<ConnectionRecord>>,
}

impl RecordingObserver {
    /// Create a collector retaining at most `capacity` records.
    /// A zero capacity retains nothing.
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            records: Mutex::new(VecDeque::new()),
        }
    }

    /// Create a collector with [`DEFAULT_RECORDING_CAPACITY`].
    pub fn with_default_capacity() -> Self {
        Self::new(DEFAULT_RECORDING_CAPACITY)
    }

    /// Number of retained records (never exceeds capacity).
    pub fn len(&self) -> usize {
        self.records
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len()
    }

    /// Whether no record is retained.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Clone the retained records in dial order (oldest first).
    pub fn records(&self) -> Vec<ConnectionRecord> {
        self.records
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .cloned()
            .collect()
    }
}

impl ConnectionObserver for RecordingObserver {
    fn on_connection(&self, report: &ConnectionReport) {
        if self.capacity == 0 {
            return;
        }
        let mut records = self
            .records
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while records.len() >= self.capacity {
            records.pop_front();
        }
        records.push_back(ConnectionRecord {
            ordinal: report.ordinal,
            connection_key: report.connection_key,
            target_host: report.target_host.clone(),
            target_port: report.target_port,
            integration_id: report.integration_id.clone(),
            evidence: report.evidence.clone(),
        });
    }
}

/// Direct TCP dialer used by the convenience path.
#[derive(Debug, Clone)]
pub struct DirectDialer {
    connect_timeout: Duration,
}

impl DirectDialer {
    /// Create a direct dialer with a 10s physical connect timeout.
    pub fn new() -> Self {
        Self {
            connect_timeout: Duration::from_secs(10),
        }
    }

    /// Set the physical connect timeout; rejects zero or values above [`MAX_CONNECT_TIMEOUT`].
    pub fn with_connect_timeout(mut self, timeout: Duration) -> Result<Self, ChaosConfigError> {
        if timeout.is_zero() || timeout > MAX_CONNECT_TIMEOUT {
            return Err(ChaosConfigError::ConnectTimeoutTooLong);
        }
        self.connect_timeout = timeout;
        Ok(self)
    }
}

impl Default for DirectDialer {
    fn default() -> Self {
        Self::new()
    }
}

impl Dialer for DirectDialer {
    fn dial(&self, target: DialTarget) -> DialFuture<'_> {
        let timeout_duration = self.connect_timeout;
        Box::pin(async move {
            let addresses = lookup_host((target.host(), target.port()))
                .await
                .map_err(|error| {
                    DialError::with_source(
                        DialErrorKind::Connection,
                        "direct route resolution failed",
                        error,
                    )
                })?;
            let mut last_error = None;
            let deadline = tokio::time::Instant::now() + timeout_duration;
            for address in addresses {
                let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
                if remaining.is_zero() {
                    last_error = Some(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "direct route connect timed out",
                    ));
                    break;
                }
                match timeout(remaining, tokio::net::TcpStream::connect(address)).await {
                    Ok(Ok(stream)) => return Ok(Box::new(stream) as DialStream),
                    Ok(Err(error)) => last_error = Some(error),
                    Err(_) => {
                        // Per-address timeout: record and try the next
                        // resolved address instead of failing fast.
                        last_error = Some(io::Error::new(
                            io::ErrorKind::TimedOut,
                            "direct route connect timed out",
                        ));
                    }
                }
            }
            Err(DialError::with_source(
                DialErrorKind::Connection,
                "direct route connection failed",
                last_error.unwrap_or_else(|| {
                    io::Error::new(io::ErrorKind::NotFound, "no resolved address")
                }),
            ))
        })
    }
}

/// Wrap an inner dialer's physical streams with live bidirectional fault policies.
/// Existing pooled connections observe policy updates at stream transition boundaries.
pub struct ChaosDialer<D = DirectDialer> {
    inner: D,
    upstream: LivePolicy,
    downstream: LivePolicy,
    proxy_name: Arc<str>,
    integration_id: Arc<str>,
    key_provider: Arc<dyn ConnectionKeyProvider>,
    observer: Option<Arc<dyn ConnectionObserver>>,
    connection_ordinal: Arc<AtomicU64>,
}

impl<D> std::fmt::Debug for ChaosDialer<D> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChaosDialer")
            .field("proxy_name", &self.proxy_name)
            .field("integration_id", &self.integration_id)
            .field("upstream", &self.upstream)
            .field("downstream", &self.downstream)
            .finish_non_exhaustive()
    }
}

impl<D: Clone> Clone for ChaosDialer<D> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            upstream: self.upstream.clone(),
            downstream: self.downstream.clone(),
            proxy_name: self.proxy_name.clone(),
            integration_id: self.integration_id.clone(),
            key_provider: self.key_provider.clone(),
            observer: self.observer.clone(),
            connection_ordinal: self.connection_ordinal.clone(),
        }
    }
}

impl ChaosDialer<DirectDialer> {
    /// Create a direct dialer with empty policies.
    pub fn new(run_seed: u64, proxy_name: impl Into<Arc<str>>) -> Self {
        Self::with_policies(run_seed, proxy_name, FaultPlan::empty(), FaultPlan::empty())
    }

    /// Create a direct dialer with validated initial directional plans. The
    /// seed is the namespace for both initial policy generations.
    pub fn with_policies(
        run_seed: u64,
        proxy_name: impl Into<Arc<str>>,
        upstream: FaultPlan,
        downstream: FaultPlan,
    ) -> Self {
        Self::wrap_with_policies(
            DirectDialer::new(),
            run_seed,
            proxy_name,
            upstream,
            downstream,
        )
    }

    /// Set the direct dialer's physical connect timeout.
    pub fn with_connect_timeout(self, timeout: Duration) -> Result<Self, ChaosConfigError> {
        Ok(Self {
            inner: self.inner.with_connect_timeout(timeout)?,
            ..self
        })
    }
}

impl<D> ChaosDialer<D> {
    /// Decorate an arbitrary inner dialer with empty policies.
    pub fn wrap(inner: D, run_seed: u64, proxy_name: impl Into<Arc<str>>) -> Self {
        Self::wrap_with_policies(
            inner,
            run_seed,
            proxy_name,
            FaultPlan::empty(),
            FaultPlan::empty(),
        )
    }

    /// Decorate an arbitrary inner dialer with initial directional plans.
    pub fn wrap_with_policies(
        inner: D,
        run_seed: u64,
        proxy_name: impl Into<Arc<str>>,
        upstream: FaultPlan,
        downstream: FaultPlan,
    ) -> Self {
        Self {
            inner,
            upstream: LivePolicy::new(upstream, run_seed),
            downstream: LivePolicy::new(downstream, run_seed),
            proxy_name: proxy_name.into(),
            integration_id: Arc::from(""),
            key_provider: Arc::new(DefaultConnectionKeyProvider),
            observer: None,
            connection_ordinal: Arc::new(AtomicU64::new(INITIAL_CONNECTION_ORDINAL)),
        }
    }

    /// Set the caller identity used for key derivation and connection reports.
    pub fn with_integration_id(
        mut self,
        integration_id: impl Into<String>,
    ) -> Result<Self, ChaosConfigError> {
        let integration_id = integration_id.into();
        if integration_id.len() > MAX_INTEGRATION_ID_BYTES {
            return Err(ChaosConfigError::IntegrationIdTooLong);
        }
        self.integration_id = Arc::from(integration_id);
        Ok(self)
    }

    /// Set the deterministic connection-key provider.
    #[must_use]
    pub fn with_key_provider(mut self, provider: Arc<dyn ConnectionKeyProvider>) -> Self {
        self.key_provider = provider;
        self
    }

    /// Set the optional evidence observer invoked per wrapped dial.
    #[must_use]
    pub fn with_observer(mut self, observer: Arc<dyn ConnectionObserver>) -> Self {
        self.observer = Some(observer);
        self
    }

    /// Access the upstream live policy.
    pub fn upstream_policy(&self) -> LivePolicy {
        self.upstream.clone()
    }

    /// Access the downstream live policy.
    pub fn downstream_policy(&self) -> LivePolicy {
        self.downstream.clone()
    }

    /// Access the inner route-authoritative dialer.
    pub fn inner(&self) -> &D {
        &self.inner
    }

    /// Publish a new upstream generation, retaining the seed namespace.
    pub fn publish_upstream(&self, plan: FaultPlan) -> Result<u64, eggchaos_core::ValidationError> {
        let namespace = self.upstream.seed_namespace();
        self.upstream
            .publish(plan, namespace)
            .map(|snapshot| snapshot.generation)
    }

    /// Publish a new downstream generation, retaining the seed namespace.
    pub fn publish_downstream(
        &self,
        plan: FaultPlan,
    ) -> Result<u64, eggchaos_core::ValidationError> {
        let namespace = self.downstream.seed_namespace();
        self.downstream
            .publish(plan, namespace)
            .map(|snapshot| snapshot.generation)
    }

    fn wrap_stream(
        &self,
        stream: DialStream,
        target: &DialTarget,
    ) -> Result<DialStream, DialError> {
        let ordinal = self.connection_ordinal.fetch_add(1, Ordering::AcqRel);
        let ctx = ConnectionKeyContext {
            ordinal,
            target,
            integration_id: &self.integration_id,
        };
        let connection_key = self.key_provider.connection_key(&ctx).map_err(|error| {
            DialError::new(
                DialErrorKind::Other,
                format!("connection key provider failed: {}", error.message()),
            )
        })?;
        let wrapped = BidirectionalChaosStream::new_live(
            stream,
            self.upstream.clone(),
            self.downstream.clone(),
            &*self.proxy_name,
            connection_key,
        )
        .map_err(|error| DialError::new(DialErrorKind::Other, error.to_string()))?;
        if let Some(observer) = &self.observer {
            observer.on_connection(&ConnectionReport {
                ordinal,
                connection_key,
                target_host: target.host().to_owned(),
                target_port: target.port(),
                integration_id: self.integration_id.clone(),
                evidence: wrapped.live_evidence(),
            });
        }
        Ok(Box::new(wrapped))
    }
}

impl<D> Dialer for ChaosDialer<D>
where
    D: Dialer,
{
    fn dial(&self, target: DialTarget) -> DialFuture<'_> {
        Box::pin(async move {
            // Preserve the inner dialer's error and never retry or redial.
            let stream = self.inner.dial(target.clone()).await?;
            self.wrap_stream(stream, &target)
        })
    }
}

#[cfg(test)]
mod tests;
