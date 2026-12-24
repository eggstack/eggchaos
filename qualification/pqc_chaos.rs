//! Staging-only local qualification supplied to the adapter's integration tests.
use std::sync::Arc;
use std::time::Duration;

use eggchaos_eggfetch::{ChaosDialer, RecordingObserver};
use eggfetch_core::{Client, HttpVersionPolicy, PqcPolicy, TlsConfig};
use rustls::{pki_types::PrivatePkcs8KeyDer, NamedGroup, ServerConfig};
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::TcpListener};
use tokio_rustls::TlsAcceptor;

fn configs(policy: Option<PqcPolicy>, classical: bool) -> (TlsConfig, ServerConfig) {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let cert = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    let mut provider = rustls::crypto::aws_lc_rs::default_provider();
    if classical {
        provider.kx_groups = vec![rustls::crypto::aws_lc_rs::kx_group::X25519];
    }
    let mut server = ServerConfig::builder_with_provider(Arc::new(provider))
        .with_protocol_versions(&[&rustls::version::TLS13]).unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert.cert.der().clone()],
           PrivatePkcs8KeyDer::from(cert.signing_key.serialize_der()).into()).unwrap();
    server.alpn_protocols = vec![b"http/1.1".to_vec()];
    let builder = TlsConfig::builder().ca_certificate_der(vec![cert.cert.der().to_vec()]).unwrap();
    let builder = match policy {
        Some(policy) => builder.pqc_policy(policy),
        None => builder,
    };
    (builder.build(), server)
}

async fn get(policy: Option<PqcPolicy>, classical: bool, expected: Option<NamedGroup>) {
    let (tls, server) = configs(policy, classical);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let acceptor = TlsAcceptor::from(Arc::new(server));
    let peer = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut stream = acceptor.accept(stream).await.ok()?;
        let group = stream.get_ref().1.negotiated_key_exchange_group().unwrap().name();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") && head.len() < 4096 {
            head.push(stream.read_u8().await.unwrap());
        }
        assert!(head.starts_with(b"GET / HTTP/1.1\r\n"));
        stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok").await.unwrap();
        stream.shutdown().await.unwrap();
        Some(group)
    });
    let observer = Arc::new(RecordingObserver::new(4));
    let client = Client::builder()
        .dialer(ChaosDialer::new(7, "local-pqc").with_observer(observer.clone()))
        .tls_config(tls)
        .http_version_policy(HttpVersionPolicy::Http1Only).build();
    let result = client.get(&format!("https://{address}/")).unwrap().send().await;
    assert_eq!(peer.await.unwrap(), expected);
    match expected {
        Some(_) => {
            let mut response = result.unwrap();
            assert_eq!(response.status().as_u16(), 200);
            assert_eq!(response.text().await.unwrap(), "ok");
        }
        None => assert!(result.is_err()),
    }
    assert_eq!(observer.len(), 1, "one physical adapter-owned dial");
}

#[tokio::test]
async fn hybrid_policy_survives_chaos_adapter() {
    tokio::time::timeout(Duration::from_secs(30), async {
        get(None, false, Some(NamedGroup::X25519MLKEM768)).await;
        get(None, true, Some(NamedGroup::X25519)).await;
        get(Some(PqcPolicy::RequireHybrid), false, Some(NamedGroup::X25519MLKEM768)).await;
        get(Some(PqcPolicy::RequireHybrid), true, None).await;
    }).await.unwrap();
}

#[tokio::test]
async fn cancelled_tls_body_releases_physical_http1_connection() {
    tokio::time::timeout(Duration::from_secs(20), async {
        let (tls, server) = configs(Some(PqcPolicy::RequireHybrid), false);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let acceptor = TlsAcceptor::from(Arc::new(server));
        let peer = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut stream = acceptor.accept(stream).await.unwrap();
            assert_eq!(stream.get_ref().1.negotiated_key_exchange_group().unwrap().name(),
                       NamedGroup::X25519MLKEM768);
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") && head.len() < 4096 {
                head.push(stream.read_u8().await.unwrap());
            }
            assert!(head.starts_with(b"GET / HTTP/1.1\r\n"));
            // Successful response head but intentionally unfinished local body.
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\n\r\na").await.unwrap();
            stream.flush().await.unwrap();
            let closed = tokio::time::timeout(Duration::from_secs(8), stream.read_u8()).await
                .expect("dropping an unfinished H1 body must retire its connection");
            match closed {
                Ok(_) => panic!("unexpected application data on retired connection"),
                Err(e) => assert!(matches!(e.kind(), std::io::ErrorKind::UnexpectedEof |
                             std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted)),
            }
        });
        let observer = Arc::new(RecordingObserver::new(4));
        let client = Client::builder()
            .dialer(ChaosDialer::new(7, "local-cancellation").with_observer(observer.clone()))
            .tls_config(tls).http_version_policy(HttpVersionPolicy::Http1Only).build();
        let mut response = client.get(&format!("https://{address}/")).unwrap().send().await.unwrap();
        assert_eq!(response.status().as_u16(), 200);
        let body = response.bytes_stream().unwrap();
        drop(body);
        drop(response);
        peer.await.unwrap();
        assert_eq!(observer.len(), 1);
        // Independently prove a fresh strictly verified connection remains usable.
        get(Some(PqcPolicy::RequireHybrid), false, Some(NamedGroup::X25519MLKEM768)).await;
    }).await.unwrap();
}
