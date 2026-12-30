//! Google Cast v2 uses big-endian length-prefixed protobufs over TLS.
//! This socket is only for a discovered receiver, never provider traffic.
use std::{
    net::SocketAddr,
    sync::{Arc, OnceLock},
    time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use prost::Message;
use serde_json::{Value, json};
use tokio::{net::TcpStream, time::timeout};
use tokio_rustls::{
    TlsConnector,
    client::TlsStream,
    rustls::{
        self, ClientConfig, DigitallySignedStruct, Error, SignatureScheme,
        client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
        crypto::{self, ring},
        pki_types::{CertificateDer, ServerName, UnixTime},
    },
};
use tokio_util::codec::{Framed, LengthDelimitedCodec};

use crate::Result;

pub(super) const PLATFORM: &str = "receiver-0";
pub(super) const RECEIVER: &str = "urn:x-cast:com.google.cast.receiver";
pub(super) const MEDIA: &str = "urn:x-cast:com.google.cast.media";
const HEARTBEAT: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
const CONNECTION: &str = "urn:x-cast:com.google.cast.tp.connection";

// Cast endpoints present device certificates outside the web PKI. Bind each
// discovery result to the exact certificate seen during its status probe.
// This relies on a trusted LAN at discovery. Never carry trust across scans.
#[derive(Debug, Default)]
pub(super) struct Pin(OnceLock<CertificateDer<'static>>);

impl ServerCertVerifier for Pin {
    fn verify_server_cert(
        &self,
        leaf: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> ResultTls<ServerCertVerified> {
        if self.0.get_or_init(|| leaf.clone().into_owned()).as_ref() != leaf.as_ref() {
            return Err(Error::InvalidCertificate(
                rustls::CertificateError::ApplicationVerificationFailure,
            ));
        }
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        msg: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> ResultTls<HandshakeSignatureValid> {
        crypto::verify_tls12_signature(
            msg,
            cert,
            dss,
            &ring::default_provider().signature_verification_algorithms,
        )
    }
    fn verify_tls13_signature(
        &self,
        msg: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> ResultTls<HandshakeSignatureValid> {
        crypto::verify_tls13_signature(
            msg,
            cert,
            dss,
            &ring::default_provider().signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        ring::default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}
type ResultTls<T> = std::result::Result<T, Error>;

#[derive(Clone, PartialEq, Message)]
struct Envelope {
    #[prost(int32, required, tag = "1")]
    protocol: i32,
    #[prost(string, required, tag = "2")]
    source: String,
    #[prost(string, required, tag = "3")]
    destination: String,
    #[prost(string, required, tag = "4")]
    namespace: String,
    #[prost(int32, required, tag = "5")]
    kind: i32,
    #[prost(string, optional, tag = "6")]
    payload: Option<String>,
}

pub(super) struct Wire {
    sender: String,
    stream: Framed<TlsStream<TcpStream>, LengthDelimitedCodec>,
    pub local: SocketAddr,
    request: u32,
}

impl Wire {
    pub async fn connect(addr: SocketAddr, pin: Arc<Pin>) -> Result<Self> {
        let config = ClientConfig::builder_with_provider(Arc::new(ring::default_provider()))
            .with_safe_default_protocol_versions()?
            .dangerous()
            .with_custom_certificate_verifier(pin)
            .with_no_client_auth();
        let tcp = TcpStream::connect(addr).await?;
        tcp.set_nodelay(true)?;
        let local = tcp.local_addr()?;
        let tls = TlsConnector::from(Arc::new(config))
            .connect(addr.ip().into(), tcp)
            .await?;
        let mut wire = Self {
            sender: format!("sender-{}", super::token()?),
            stream: LengthDelimitedCodec::builder()
                .max_frame_length(64 * 1024)
                .new_framed(tls),
            local,
            request: 0,
        };
        wire.join(PLATFORM).await?;
        Ok(wire)
    }

    async fn send(&mut self, to: &str, namespace: &str, payload: Value) -> Result<()> {
        let message = Envelope {
            protocol: 0,
            source: self.sender.clone(),
            destination: to.into(),
            namespace: namespace.into(),
            kind: 0,
            payload: Some(payload.to_string()),
        };
        timeout(
            Duration::from_secs(3),
            self.stream
                .send(tokio_util::bytes::Bytes::from(message.encode_to_vec())),
        )
        .await??;
        Ok(())
    }
    pub async fn join(&mut self, to: &str) -> Result<()> {
        self.send(
            to,
            CONNECTION,
            json!({"type":"CONNECT","origin":{},"userAgent":"Omarchy Qobuz","connType":0}),
        )
        .await
    }
    pub async fn ping(&mut self) -> Result<()> {
        self.send(PLATFORM, HEARTBEAT, json!({"type":"PING"})).await
    }
    pub async fn request(&mut self, to: &str, ns: &str, mut msg: Value) -> Result<u32> {
        self.request += 1;
        msg["requestId"] = self.request.into();
        self.send(to, ns, msg).await?;
        Ok(self.request)
    }

    // Framed retains partial reads when a control or timer wins select!.
    pub async fn read(&mut self) -> Result<(String, String, Value)> {
        loop {
            let frame = self.stream.next().await.ok_or("Cast closed")??;
            let msg = Envelope::decode(frame)?;
            if msg.kind != 0
                || msg.protocol != 0
                || (msg.destination != self.sender && msg.destination != "*")
            {
                continue;
            }
            let Some(payload) = msg.payload else { continue };
            let body: Value = serde_json::from_str(&payload)?;
            if msg.namespace == HEARTBEAT && body["type"] == "PING" {
                self.send(&msg.source, HEARTBEAT, json!({"type":"PONG"}))
                    .await?;
            }
            if msg.namespace == CONNECTION && body["type"] == "CLOSE" {
                return Err("Cast closed".into());
            }
            return Ok((msg.source, msg.namespace, body));
        }
    }

    pub async fn response(&mut self, to: &str, ns: &str, body: Value) -> Result<Value> {
        let id = self.request(to, ns, body).await?;
        loop {
            let (src, channel, msg) = self.read().await?;
            if src == to && ns == channel && msg["requestId"] == id {
                return Ok(msg);
            }
        }
    }
}

#[cfg(test)]
#[path = "simulation.rs"]
mod simulation;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn proto2_required_zeroes_are_on_the_wire() {
        let data = Envelope::default().encode_to_vec();
        assert_eq!(data, [8, 0, 18, 0, 26, 0, 34, 0, 40, 0]);
    }
    #[test]
    fn probe_binds_the_session_to_one_cert() {
        let pin = Pin::default();
        let verify = |b| {
            pin.verify_server_cert(
                &CertificateDer::from(vec![b]),
                &[],
                &ServerName::try_from("test").unwrap(),
                &[],
                UnixTime::now(),
            )
        };
        assert!(verify(1).is_ok());
        assert!(verify(1).is_ok());
        assert!(verify(2).is_err());
    }
}
