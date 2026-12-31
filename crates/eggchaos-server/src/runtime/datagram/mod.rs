//! Fixed-target UDP runtime with one connected upstream socket per association.
//! The registry owns shared state; associations own datagram processing.

use std::time::Duration;

pub(crate) mod association;
pub(crate) mod model;
pub(crate) mod registry;
pub(crate) mod supervisor;
#[cfg(test)]
mod tests;

pub use model::{
    DatagramAssociationSnapshot, DatagramProxySpec, DatagramProxyView, DatagramRuntimeError,
    DatagramRuntimeLimits,
};
pub use registry::DatagramRuntime;

pub(crate) const UDP_RECEIVE_BUFFER_BYTES: usize = 65_536;
pub(crate) const MAX_DATAGRAM_ASSOCIATIONS: usize = 65_536;
pub(crate) const MAX_DATAGRAM_PROXIES: usize = 1024;
pub(crate) const MAX_ASSOCIATION_HISTORY: usize = 65_536;
pub(crate) const MAX_INGRESS_QUEUE: usize = 1024;
pub(crate) const MAX_INGRESS_BUFFER_BYTES: usize = 1_073_741_824;
pub(crate) const MAX_IDLE_TIMEOUT: Duration = Duration::from_secs(86_400);
