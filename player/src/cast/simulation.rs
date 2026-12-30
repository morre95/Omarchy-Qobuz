//! Exercise the actual TLS sender and HTTP server, exclusively on loopback.
use super::*;
use crate::{
    cast::{Device, Output, Receiver, token},
    decode::Reader,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    time::sleep,
};
use tokio_rustls::{
    TlsAcceptor,
    rustls::{ServerConfig, pki_types::PrivatePkcs8KeyDer},
};
use tokio_util::bytes::Bytes;

async fn fetch(url: &str, method: &str, range: &str) -> String {
    let (host, path) = url
        .strip_prefix("http://")
        .unwrap()
        .split_once('/')
        .unwrap();
    assert!(host.starts_with("127.0.0.1:"));
    let mut socket = TcpStream::connect(host).await.unwrap();
    let request = format!("{method} /{path} HTTP/1.1\r\nHost: {host}\r\n{range}\r\n");
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut response = Vec::new();
    socket.read_to_end(&mut response).await.unwrap();
    String::from_utf8_lossy(&response).into_owned()
}

async fn simulated_receiver(listener: TcpListener) -> String {
    let key = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).unwrap();
    let server = ServerConfig::builder_with_provider(Arc::new(ring::default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![key.cert.into()],
            PrivatePkcs8KeyDer::from(key.signing_key.serialize_der()).into(),
        )
        .unwrap();
    let (tcp, _) = listener.accept().await.unwrap();
    let tls = TlsAcceptor::from(Arc::new(server))
        .accept(tcp)
        .await
        .unwrap();
    let mut socket = Framed::new(tls, LengthDelimitedCodec::new());
    let mut status = json!([]);
    let mut url = String::new();
    let mut session = 0;
    while let Some(Ok(frame)) = socket.next().await {
        let msg = Envelope::decode(frame).unwrap();
        let body: Value = serde_json::from_str(msg.payload.as_ref().unwrap()).unwrap();
        let kind = body["type"].as_str().unwrap();
        let mut reply = match (msg.namespace.as_str(), kind) {
            (CONNECTION, "CONNECT") => continue,
            (HEARTBEAT, "PING") => json!({"type":"PONG"}),
            (RECEIVER, "GET_STATUS") => {
                json!({"type":"RECEIVER_STATUS","status":{"applications":[]}})
            }
            (RECEIVER, "LAUNCH") => {
                assert_eq!(body["appId"], "CC1AD845");
                json!({"type":"RECEIVER_STATUS","status":{"applications":[{"transportId":"tv","appId":"CC1AD845"}]}})
            }
            (MEDIA, kind) => {
                assert_eq!(msg.destination, "tv");
                if kind != "GET_STATUS" && kind != "LOAD" {
                    assert_eq!(body["mediaSessionId"], session)
                }
                match kind {
                    "GET_STATUS" => {}
                    "LOAD" => {
                        session += 1;
                        assert_eq!(body["media"]["contentType"], "audio/wav");
                        assert_eq!(body["media"]["metadata"]["title"], "Test");
                        let next = body["media"]["contentId"].as_str().unwrap();
                        assert_ne!(next, url);
                        if !url.is_empty() {
                            assert!(fetch(&url, "GET", "").await.starts_with("HTTP/1.1 404"));
                        }
                        url = next.to_owned();
                        assert!(!url.contains("wav"));
                        assert!(fetch(&url, "HEAD", "").await.ends_with("\r\n\r\n"));
                        let part = fetch(&url, "GET", "Range: bytes=0-3\r\n").await;
                        assert!(part.starts_with("HTTP/1.1 206") && part.ends_with("\r\n\r\nRIFF"));
                        assert!(
                            fetch(&url, "GET", "Range: bytes=990000-\r\n")
                                .await
                                .starts_with("HTTP/1.1 416")
                        );
                        assert!(
                            fetch(&format!("{url}/extra"), "GET", "")
                                .await
                                .starts_with("HTTP/1.1 404")
                        );
                        let state = if body["autoplay"] == true {
                            "PLAYING"
                        } else {
                            "PAUSED"
                        };
                        status = json!([{"mediaSessionId":session,"media":body["media"],"playerState":state,"currentTime":body["currentTime"]}]);
                    }
                    "PAUSE" => status[0]["playerState"] = "PAUSED".into(),
                    "SEEK" => status[0]["currentTime"] = body["currentTime"].clone(),
                    "PLAY" => {
                        assert_eq!(status[0]["playerState"], "PAUSED");
                        assert_eq!(status[0]["currentTime"], 0.5);
                        status[0]["playerState"] = "IDLE".into();
                        status[0]["idleReason"] = "FINISHED".into();
                    }
                    "STOP" => {
                        assert_eq!(session, 2);
                        return url;
                    }
                    _ => panic!("unexpected media command {kind}"),
                }
                json!({"type":"MEDIA_STATUS","status":status})
            }
            _ => panic!("unexpected command {kind}"),
        };
        reply["requestId"] = body["requestId"].clone();
        let reply = Envelope {
            source: msg.destination,
            destination: msg.source,
            namespace: msg.namespace,
            payload: Some(reply.to_string()),
            ..Default::default()
        };
        socket
            .send(Bytes::from(reply.encode_to_vec()))
            .await
            .unwrap();
    }
    panic!("expected scoped STOP")
}

async fn wait_for(output: &mut Output, test: impl Fn(&Output, bool) -> bool) {
    loop {
        let finished = output.poll();
        assert_eq!(output.status.error, None);
        if test(output, finished) {
            return;
        }
        sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn cast_two_tracks_and_revoke_the_url() {
    timeout(Duration::from_secs(8), exercise()).await.unwrap();
}

async fn exercise() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let device = Device {
        addr: listener.local_addr().unwrap(),
        pin: Arc::default(),
        public: Receiver {
            id: "dev".into(),
            online: true,
            name: "Room".into(),
            model: "Audio".into(),
        },
    };
    let mock = tokio::spawn(simulated_receiver(listener));
    let path = std::env::temp_dir().join(format!("{}.wav", token().unwrap()));
    // 1 second of silence, mono PCM at 8 kHz.
    let mut wav=b"RIFF\xa4\x3e\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x80\x3e\0\0".to_vec();
    wav.resize(16044, 0);
    std::fs::write(&path, wav).unwrap();
    let mut info = Reader::open(&path).unwrap().info;
    Arc::get_mut(&mut info).unwrap().title = "Test".into();
    let mut output = Output {
        devices: vec![device],
        ..Default::default()
    };
    assert!(output.select("127.0.0.1").is_err());
    output.select("dev").unwrap();
    output.load(&path, info.clone(), 1, false, 0).unwrap();
    wait_for(&mut output, |o, _| !o.loading()).await;
    output.pause(true).unwrap();
    output.seek(500000).unwrap();
    output.pause(false).unwrap();
    wait_for(&mut output, |_, finished| finished).await;
    output.load(&path, info, 2, true, 100000).unwrap();
    wait_for(&mut output, |o, _| !o.loading()).await;
    let t = output.track.as_ref().unwrap();
    assert!(t.paused);
    assert_eq!(t.position(), 100000);
    output.select("").unwrap();
    let url = mock.await.unwrap();
    sleep(Duration::from_millis(20)).await;
    let (host, _) = url
        .strip_prefix("http://")
        .unwrap()
        .split_once('/')
        .unwrap();
    assert!(TcpStream::connect(host).await.is_err());
    std::fs::remove_file(path).unwrap();
}
