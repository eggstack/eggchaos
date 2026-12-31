//! Protocol-neutral deterministic byte-stream fault injection.
#![deny(unsafe_code)]

mod datagram;
mod engine;
mod plan;
mod policy;
mod rng;
mod stream;

pub use datagram::{
    derive_datagram_seed, DatagramAdmission, DatagramDirectionEngine, DatagramEvidence,
    DatagramFaultKind, DatagramFaultSpec, DatagramLivePolicy, DatagramPlan, DatagramQueueLimits,
    DatagramScheduled, PublishedDatagramPolicy, DATAGRAM_FAULT_TYPE_NAMES,
};
pub use engine::{
    DirectionEngine, EngineEvidence, TerminationHandle, TerminationInfo, TerminationRequest,
};
pub use plan::{
    BandwidthConfig, BlackholeConfig, DisconnectConfig, FaultId, FaultKind, FaultPlan, FaultSpec,
    LatencyConfig, LimitDataConfig, Probability, RngVersion, SliceConfig, SlowCloseConfig,
    StreamLossConfig, ValidationError, FAULT_TYPE_NAMES, MAX_STREAM_FAULTS,
    MAX_STREAM_FAULT_DURATION, STREAM_LOSS_GRAIN_BYTES, STREAM_LOSS_TYPE_NAME,
};
pub use policy::{LivePolicy, PolicyConflict, PublishError, PublishedPolicy};
pub use rng::{
    derive_policy_seed, derive_schedule_policy_seed, derive_seed, derive_stream_loss_seed,
    DeterministicRng, RngEvidence,
};
pub use stream::{
    ActiveFault, BidirectionalChaosStream, BidirectionalEvidenceSnapshot, ChaosStream,
    DirectionEvidenceSnapshot, DirectionSummary, EngineError, LiveBidirectionalEvidence,
    StreamEvidence, MAX_EVIDENCE_FAULTS,
};

/// The direction in which application bytes travel through a proxy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    /// Client to target.
    Upstream,
    /// Target to client.
    Downstream,
}

impl Direction {
    /// Return a stable wire/config spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Upstream => "upstream",
            Self::Downstream => "downstream",
        }
    }

    /// Return the opposite direction.
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Upstream => Self::Downstream,
            Self::Downstream => Self::Upstream,
        }
    }
}

/// Transport capabilities that an embedding runtime may expose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StreamCapabilities {
    /// Whether graceful shutdown is available.
    pub graceful_shutdown: bool,
    /// Whether an independent half-close is available.
    pub half_close: bool,
    /// Whether a true hard reset is available.
    pub hard_reset: bool,
}
