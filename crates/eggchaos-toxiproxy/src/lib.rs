#![forbid(unsafe_code)]
//! Toxiproxy v2.12 compatibility adapter over canonical native state.
//! Views derive from `eggchaos_server::ControlState` snapshots; mutations use its authority.

mod adapter;
mod error;
mod http;
mod model;
mod translate;

pub use adapter::ToxiproxyAdapter;
pub use error::{CompatError, CompatibilityError};
pub use http::{ToxiproxyHttp, ToxiproxyHttpHandle};
pub use model::{
    CompatProfile, Proxy, ProxyInput, ProxyUpdate, Toxic, ToxicAttributes, ToxicUpdate,
};
pub use translate::{fault_to_toxic, proxy_json, translate_proxy, translate_proxy_with_profile};

#[cfg(test)]
mod tests;
