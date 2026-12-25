use super::*;
use crate::translate::merge_attributes;
use eggchaos_core::{
    BlackholeConfig, Direction, FaultId, FaultKind, FaultPlan, FaultSpec, Probability,
    StreamLossConfig,
};
use eggchaos_server::{ControlState, ProxySpec, ProxyView};
use serde_json::{json, Value};

#[test]
fn maps_all_v212_toxics_and_defaults_downstream() {
    for (kind, attributes) in [
        (
            "latency",
            ToxicAttributes {
                latency: Some(10),
                ..Default::default()
            },
        ),
        (
            "bandwidth",
            ToxicAttributes {
                rate: Some(10),
                ..Default::default()
            },
        ),
        (
            "slow_close",
            ToxicAttributes {
                delay: Some(10),
                ..Default::default()
            },
        ),
        ("timeout", ToxicAttributes::default()),
        ("reset_peer", ToxicAttributes::default()),
        (
            "slicer",
            ToxicAttributes {
                average_size: Some(10),
                ..Default::default()
            },
        ),
        (
            "limit_data",
            ToxicAttributes {
                bytes: Some(10),
                ..Default::default()
            },
        ),
    ] {
        let toxic = Toxic {
            name: None,
            r#type: kind.into(),
            stream: "downstream".into(),
            toxicity: 1.0,
            attributes,
        };
        assert_eq!(toxic.to_fault().unwrap().0, Direction::Downstream);
    }
}

#[test]
fn packet_loss_conversion_is_snapshot_only_and_round_trips() {
    let toxic = Toxic {
        name: Some("loss".into()),
        r#type: "packet_loss".into(),
        stream: "downstream".into(),
        toxicity: 1.0,
        attributes: ToxicAttributes {
            loss_rate: Some(0.25),
            correlation: Some(0.5),
            ..Default::default()
        },
    };
    assert!(toxic.to_fault().is_err());
    assert!(toxic
        .to_fault_with_profile(&CompatProfile::StrictV2_12)
        .is_err());
    let (direction, fault) = toxic
        .to_fault_with_profile(&CompatProfile::PostV2_12_2026_09_25)
        .unwrap();
    assert_eq!(direction, Direction::Downstream);
    assert_eq!(
        fault_to_toxic(direction, &fault, CompatProfile::PostV2_12_2026_09_25).unwrap()["type"],
        "packet_loss"
    );
    assert!(fault_to_toxic(direction, &fault, CompatProfile::StrictV2_12).is_err());
}

#[tokio::test]
async fn snapshot_populate_keep_preserves_packet_loss_profile() {
    let state = ControlState::default();
    let addr = "127.0.0.1:0".parse().unwrap();
    let mut spec = ProxySpec::new("snapshot", addr, "127.0.0.1:1".parse().unwrap());
    spec.enabled = false;
    spec.downstream_faults = FaultPlan::new(vec![FaultSpec {
        id: FaultId::new("loss").unwrap(),
        probability: Probability::new(1.0).unwrap(),
        kind: FaultKind::StreamLoss(StreamLossConfig {
            loss_rate: Probability::new(0.25).unwrap(),
            correlation: Probability::new(0.0).unwrap(),
        }),
    }])
    .unwrap();
    state.create_proxy(spec).await.unwrap();
    let adapter = ToxiproxyAdapter::with_profile(state, CompatProfile::PostV2_12_2026_09_25);
    let handle = ToxiproxyHttp::start("127.0.0.1:0".parse().unwrap(), adapter)
        .await
        .unwrap();
    let client = eggfetch_core::Client::builder().build();
    let mut response = client.post(&format!("http://{}/populate", handle.local_addr()))
        .unwrap().json(&json!([{"name":"snapshot","listen":"127.0.0.1:0","upstream":"127.0.0.1:1","enabled":false}]))
        .unwrap().send().await.unwrap();
    assert_eq!(response.status().as_u16(), 201);
    let body = response.bytes().await.unwrap();
    let output: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(output["proxies"][0]["toxics"][0]["type"], "packet_loss");
    handle.shutdown();
    handle.wait().await;
}

#[test]
fn rejects_invalid_stream_before_type() {
    let toxic = Toxic {
        name: Some("x".into()),
        r#type: "nope".into(),
        stream: "sideways".into(),
        toxicity: 1.0,
        attributes: ToxicAttributes::default(),
    };
    let error = toxic.to_fault().unwrap_err();
    assert!(
        matches!(error, CompatibilityError::Invalid(_))
            && error.to_string().contains("stream was invalid")
    );
}

#[test]
#[allow(clippy::float_cmp)]
fn defaults_name_stream_and_clamps_toxicity() {
    let toxic = Toxic {
        name: None,
        r#type: "latency".into(),
        stream: "Upstream".into(),
        toxicity: 2.5,
        attributes: ToxicAttributes::default(),
    };
    let (direction, spec) = toxic.to_fault().unwrap();
    assert_eq!(direction, Direction::Upstream);
    // Auto-name uses the normalized lowercase stream.
    assert_eq!(spec.id.as_str(), "latency_upstream");
    assert_eq!(spec.probability.get(), 1.0);
    // Reverse translation echoes the normalized stream and zero-filled
    // attributes.
    let rendered = fault_to_toxic(Direction::Upstream, &spec, CompatProfile::StrictV2_12)
        .expect("strict profile reverses native latency fault");
    assert_eq!(rendered["stream"], json!("upstream"));
    assert_eq!(rendered["attributes"], json!({"latency": 0, "jitter": 0}));
}

#[test]
fn timeout_zero_is_indefinite_and_round_trips() {
    for timeout in [None, Some(0)] {
        let toxic = Toxic {
            name: Some("t".into()),
            r#type: "timeout".into(),
            stream: "downstream".into(),
            toxicity: 1.0,
            attributes: ToxicAttributes {
                timeout,
                ..Default::default()
            },
        };
        let (_, spec) = toxic.to_fault().unwrap();
        assert!(matches!(
            spec.kind,
            FaultKind::Blackhole(BlackholeConfig { close_after: None })
        ));
        let rendered = fault_to_toxic(Direction::Downstream, &spec, CompatProfile::StrictV2_12)
            .expect("strict profile reverses native blackhole fault");
        assert_eq!(rendered["attributes"], json!({"timeout": 0}));
    }
}

#[test]
fn zero_valued_numerics_coalesce_to_minimum() {
    let cases = [
        (
            "bandwidth",
            ToxicAttributes {
                rate: Some(0),
                ..Default::default()
            },
        ),
        (
            "slicer",
            ToxicAttributes {
                average_size: Some(0),
                ..Default::default()
            },
        ),
        (
            "limit_data",
            ToxicAttributes {
                bytes: Some(0),
                ..Default::default()
            },
        ),
    ];
    for (kind, attributes) in cases {
        let toxic = Toxic {
            name: Some(format!("{kind}-zero")),
            r#type: kind.into(),
            stream: "downstream".into(),
            toxicity: 1.0,
            attributes,
        };
        assert!(toxic.to_fault().is_ok(), "{kind} zero must coalesce");
    }
}

#[test]
fn cross_type_attributes_do_not_leak_into_update() {
    let base = ToxicAttributes {
        latency: Some(10),
        jitter: Some(1),
        ..Default::default()
    };
    let patch = ToxicAttributes {
        rate: Some(99),
        latency: Some(20),
        ..Default::default()
    };
    let merged = merge_attributes("latency", &base, &patch);
    assert_eq!(merged.latency, Some(20));
    assert_eq!(merged.jitter, Some(1));
    assert_eq!(merged.rate, None);
}

#[tokio::test]
async fn compatibility_http_exposes_version_route() {
    let adapter = ToxiproxyAdapter::new(ControlState::default());
    let handle = ToxiproxyHttp::start("127.0.0.1:0".parse().unwrap(), adapter)
        .await
        .unwrap();
    let client = eggfetch_core::Client::builder().build();
    let mut response = client
        .get(&format!("http://{}/version", handle.local_addr()))
        .unwrap()
        .send()
        .await
        .unwrap();
    let body = response.bytes().await.unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        json!({"version": "2.12.0"})
    );
    handle.shutdown();
    handle.wait().await;
}

#[tokio::test]
async fn strict_v212_rejects_post_v212_packet_loss_toxic() {
    // The strict profile rejects `packet_loss` as an unsupported toxic.
    let adapter = ToxiproxyAdapter::new(ControlState::default());
    let handle = ToxiproxyHttp::start("127.0.0.1:0".parse().unwrap(), adapter)
        .await
        .unwrap();
    let client = eggfetch_core::Client::builder().build();
    let create = serde_json::json!({
        "name": "echo",
        "listen": "127.0.0.1:0",
        "upstream": "127.0.0.1:1",
        "enabled": true,
        "toxics": []
    });
    let response = client
        .post(&format!("http://{}/proxies", handle.local_addr()))
        .unwrap()
        .json(&create)
        .unwrap()
        .send()
        .await
        .unwrap();
    assert!(response.status().is_success(), "proxy create");
    let toxic = serde_json::json!({
        "name": "loss",
        "type": "packet_loss",
        "stream": "downstream",
        "toxicity": 1.0,
        "attributes": {"loss_rate": 0.5, "correlation": 0.0}
    });
    let response = client
        .post(&format!(
            "http://{}/proxies/echo/toxics",
            handle.local_addr()
        ))
        .unwrap()
        .json(&toxic)
        .unwrap()
        .send()
        .await
        .unwrap();
    assert_eq!(
        response.status().as_u16(),
        400,
        "strict v2.12 must reject packet_loss with 400 invalid toxic type"
    );
    handle.shutdown();
    handle.wait().await;
}

#[tokio::test]
async fn snapshot_profile_accepts_packet_loss_and_echoes_post_v212_version() {
    let adapter = ToxiproxyAdapter::with_profile(
        ControlState::default(),
        CompatProfile::PostV2_12_2026_09_25,
    );
    let handle = ToxiproxyHttp::start("127.0.0.1:0".parse().unwrap(), adapter)
        .await
        .unwrap();
    let client = eggfetch_core::Client::builder().build();
    let mut response = client
        .get(&format!("http://{}/version", handle.local_addr()))
        .unwrap()
        .send()
        .await
        .unwrap();
    let body = response.bytes().await.unwrap();
    let version: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(version["version"], json!("git"));
    let proxy = serde_json::json!({
        "name": "echo",
        "listen": "127.0.0.1:0",
        "upstream": "127.0.0.1:1",
        "enabled": true,
        "toxics": []
    });
    let created = client
        .post(&format!("http://{}/proxies", handle.local_addr()))
        .unwrap()
        .json(&proxy)
        .unwrap()
        .send()
        .await
        .unwrap();
    assert_eq!(created.status().as_u16(), 201);
    let toxic = serde_json::json!({
        "name": "loss",
        "type": "packet_loss",
        "stream": "downstream",
        "toxicity": 1.0,
        "attributes": {"loss_rate": 0.5, "correlation": 0.2}
    });
    let mut added = client
        .post(&format!(
            "http://{}/proxies/echo/toxics",
            handle.local_addr()
        ))
        .unwrap()
        .json(&toxic)
        .unwrap()
        .send()
        .await
        .unwrap();
    assert_eq!(added.status().as_u16(), 200);
    let added_body: Value = serde_json::from_slice(&added.bytes().await.unwrap()).unwrap();
    assert_eq!(added_body["type"], json!("packet_loss"));
    assert_eq!(added_body["attributes"]["loss_rate"], json!(0.5));
    assert_eq!(added_body["attributes"]["correlation"], json!(0.2));
    let oor = serde_json::json!({
        "name": "loss-oor",
        "type": "packet_loss",
        "stream": "downstream",
        "toxicity": 1.0,
        "attributes": {"loss_rate": 1.5, "correlation": -0.5}
    });
    let mut oor_resp = client
        .post(&format!(
            "http://{}/proxies/echo/toxics",
            handle.local_addr()
        ))
        .unwrap()
        .json(&oor)
        .unwrap()
        .send()
        .await
        .unwrap();
    assert_eq!(oor_resp.status().as_u16(), 200);
    let oor_body: Value = serde_json::from_slice(&oor_resp.bytes().await.unwrap()).unwrap();
    assert_eq!(oor_body["attributes"]["loss_rate"], json!(1.0));
    assert_eq!(oor_body["attributes"]["correlation"], json!(0.0));
    handle.shutdown();
    handle.wait().await;
}

#[tokio::test]
async fn strict_v212_native_stream_loss_fails_to_reverse_map() {
    // Strict v2.12 cannot represent native `stream-loss`.
    let native_view = ProxyView {
        name: "x".into(),
        listen: "127.0.0.1:9".parse().unwrap(),
        upstream: "127.0.0.1:1".parse().unwrap(),
        bound_addr: None,
        running: false,
        enabled: true,
        upstream_faults: eggchaos_core::FaultPlan::new(vec![eggchaos_core::FaultSpec {
            id: eggchaos_core::FaultId::new("loss").unwrap(),
            probability: eggchaos_core::Probability::new(1.0).unwrap(),
            kind: eggchaos_core::FaultKind::StreamLoss(eggchaos_core::StreamLossConfig {
                loss_rate: eggchaos_core::Probability::new(0.5).unwrap(),
                correlation: eggchaos_core::Probability::new(0.0).unwrap(),
            }),
        }])
        .unwrap(),
        downstream_faults: eggchaos_core::FaultPlan::empty(),
        upstream_generation: 0,
        downstream_generation: 0,
        upstream_seed_namespace: 0,
        downstream_seed_namespace: 0,
        max_connections: None,
        connect_timeout_ms: 0,
        seed: 0,
    };
    let error = proxy_json(&native_view, CompatProfile::StrictV2_12).unwrap_err();
    assert_eq!(error.status, 400);
    assert!(error.message.contains("invalid toxic type"));
}

#[tokio::test]
async fn compatibility_http_create_list_and_toxic_routes_share_native_state() {
    let adapter = ToxiproxyAdapter::new(ControlState::default());
    let handle = ToxiproxyHttp::start("127.0.0.1:0".parse().unwrap(), adapter)
        .await
        .unwrap();
    let client = eggfetch_core::Client::builder().build();
    let proxy = serde_json::json!({"name":"echo","listen":"127.0.0.1:0","upstream":"127.0.0.1:1","enabled":true,"toxics":[]});
    let created = client
        .post(&format!("http://{}/proxies", handle.local_addr()))
        .unwrap()
        .json(&proxy)
        .unwrap()
        .send()
        .await
        .unwrap();
    assert_eq!(created.status().as_u16(), 201);
    let toxic = serde_json::json!({"name":"delay","type":"latency","stream":"downstream","toxicity":1.0,"attributes":{"latency":10}});
    let added = client
        .post(&format!(
            "http://{}/proxies/echo/toxics",
            handle.local_addr()
        ))
        .unwrap()
        .json(&toxic)
        .unwrap()
        .send()
        .await
        .unwrap();
    assert_eq!(added.status().as_u16(), 200);
    let mut listed = client
        .get(&format!(
            "http://{}/proxies/echo/toxics",
            handle.local_addr()
        ))
        .unwrap()
        .send()
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&listed.bytes().await.unwrap()).contains("latency"));
    handle.shutdown();
    handle.wait().await;
}

#[tokio::test]
async fn compatibility_http_matches_oracle_shapes_and_errors() {
    let adapter = ToxiproxyAdapter::new(ControlState::default());
    let handle = ToxiproxyHttp::start("127.0.0.1:0".parse().unwrap(), adapter)
        .await
        .unwrap();
    let client = eggfetch_core::Client::builder().build();
    let base = format!("http://{}", handle.local_addr());
    let get_json = |path: &str| {
        let client = eggfetch_core::Client::builder().build();
        let url = format!("{base}{path}");
        async move {
            let mut response = client.get(&url).unwrap().send().await.unwrap();
            let status = response.status().as_u16();
            let body = response.bytes().await.unwrap();
            (status, serde_json::from_slice::<Value>(&body).unwrap())
        }
    };

    let (status, body) = get_json("/proxies").await;
    assert_eq!((status, body), (200, json!({})));

    let (status, body) = get_json("/proxies/nope").await;
    assert_eq!(
        (status, body),
        (404, json!({"error": "proxy not found", "status": 404}))
    );

    let missing = client
        .post(&format!("{base}/proxies"))
        .unwrap()
        .json(&json!({"name": "m"}))
        .unwrap()
        .send()
        .await
        .unwrap();
    assert_eq!(missing.status().as_u16(), 400);

    let created = client
        .post(&format!("{base}/proxies"))
        .unwrap()
        .json(
            &json!({"name":"off","listen":"127.0.0.1:0","upstream":"127.0.0.1:1","enabled":false}),
        )
        .unwrap()
        .send()
        .await
        .unwrap();
    assert_eq!(created.status().as_u16(), 201);

    let mut dup = client
        .post(&format!("{base}/proxies"))
        .unwrap()
        .json(&json!({"name":"off","listen":"127.0.0.1:0","upstream":"127.0.0.1:1"}))
        .unwrap()
        .send()
        .await
        .unwrap();
    let dup_body = dup.bytes().await.unwrap();
    assert_eq!(dup.status().as_u16(), 409);
    assert_eq!(
        serde_json::from_slice::<Value>(&dup_body).unwrap(),
        json!({"error": "proxy already exists", "status": 409})
    );

    let mut empty = client
        .post(&format!("{base}/populate"))
        .unwrap()
        .body("[]")
        .send()
        .await
        .unwrap();
    let empty_body = empty.bytes().await.unwrap();
    assert_eq!(empty.status().as_u16(), 201);
    assert_eq!(
        serde_json::from_slice::<Value>(&empty_body).unwrap(),
        json!({"proxies": null})
    );

    let mut missing_toxic = client
        .post(&format!("{base}/proxies/nope/toxics"))
        .unwrap()
        .json(&json!({"name":"t","type":"latency","stream":"downstream"}))
        .unwrap()
        .send()
        .await
        .unwrap();
    let missing_body = missing_toxic.bytes().await.unwrap();
    assert_eq!(missing_toxic.status().as_u16(), 404);
    assert_eq!(
        serde_json::from_slice::<Value>(&missing_body).unwrap(),
        json!({"error": "proxy not found", "status": 404})
    );

    handle.shutdown();
    handle.wait().await;
}

#[tokio::test]
async fn compatibility_http_reset_clears_and_reenables() {
    let adapter = ToxiproxyAdapter::new(ControlState::default());
    let handle = ToxiproxyHttp::start("127.0.0.1:0".parse().unwrap(), adapter)
        .await
        .unwrap();
    let client = eggfetch_core::Client::builder().build();
    let base = format!("http://{}", handle.local_addr());
    client
        .post(&format!("{base}/proxies"))
        .unwrap()
        .json(&json!({"name":"r","listen":"127.0.0.1:0","upstream":"127.0.0.1:1"}))
        .unwrap()
        .send()
        .await
        .unwrap();
    client
        .post(&format!("{base}/proxies/r/toxics"))
        .unwrap()
        .json(&json!({"name":"t","type":"latency","stream":"downstream"}))
        .unwrap()
        .send()
        .await
        .unwrap();
    client
        .post(&format!("{base}/proxies/r"))
        .unwrap()
        .json(&json!({"enabled": false}))
        .unwrap()
        .send()
        .await
        .unwrap();
    let reset = client
        .post(&format!("{base}/reset"))
        .unwrap()
        .send()
        .await
        .unwrap();
    assert_eq!(reset.status().as_u16(), 204);
    let mut view = client
        .get(&format!("{base}/proxies/r"))
        .unwrap()
        .send()
        .await
        .unwrap();
    let body: Value = serde_json::from_slice(&view.bytes().await.unwrap()).unwrap();
    assert_eq!(body["enabled"], json!(true));
    assert_eq!(body["toxics"], json!([]));
    handle.shutdown();
    handle.wait().await;
}
