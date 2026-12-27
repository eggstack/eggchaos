//! Standalone Toxiproxy compatibility server for local testing.
//! The unauthenticated API requires explicit opt-in for non-loopback binds.

use eggchaos_server::ControlState;
use eggchaos_toxiproxy::{CompatProfile, ToxiproxyAdapter, ToxiproxyHttp};

#[tokio::main]
async fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let allow_public = args
        .iter()
        .position(|argument| argument == "--allow-public")
        .is_some_and(|index| {
            args.remove(index);
            true
        });
    let bind: std::net::SocketAddr = args
        .first()
        .map_or("127.0.0.1:8474", String::as_str)
        .parse()
        .expect("bind address parses");
    let profile = match args.get(1).map(String::as_str) {
        None => CompatProfile::default(),
        Some("strict-v2.12") => CompatProfile::StrictV2_12,
        Some("post-v2.12-2026-09-25") => CompatProfile::PostV2_12_2026_09_25,
        Some(other) => panic!("unknown profile {other:?}: strict-v2.12 or post-v2.12-2026-09-25"),
    };
    assert!(args.len() <= 2, "unexpected extra argument");
    assert!(
        bind.ip().is_loopback() || allow_public,
        "non-loopback compatibility binds require --allow-public"
    );

    let adapter = ToxiproxyAdapter::with_profile(ControlState::default(), profile.clone());
    let handle = if allow_public {
        ToxiproxyHttp::start_with_public_bind(bind, adapter).await
    } else {
        ToxiproxyHttp::start(bind, adapter).await
    }
    .expect("compat server starts");
    println!(
        "compat server on {} (profile={})",
        handle.local_addr(),
        profile.as_str()
    );
    handle.wait().await;
}
