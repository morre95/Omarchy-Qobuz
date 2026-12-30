use serde::Serialize;
use serde_json::json;
use std::{
    net::{Ipv4Addr, SocketAddr},
    process::Command,
    sync::Arc,
    time::Duration,
};
use tokio::{task::JoinSet, time::timeout};

use super::wire::{PLATFORM, Pin, RECEIVER, Wire};
use crate::{Result, decode::clean, library::key};

#[derive(Clone, Serialize, PartialEq, Eq)]
pub(crate) struct Receiver {
    pub id: String,
    pub name: String,
    pub model: String,
    pub online: bool,
}

#[derive(Clone)]
pub(super) struct Device {
    pub public: Receiver,
    pub addr: SocketAddr,
    pub pin: Arc<Pin>,
}

// avahi-browse --parsable escapes the service name. Only consume resolved
// IPv4 records for individual receivers on the standard port.
fn parse(line: &str) -> Option<Device> {
    let fields: Vec<_> = line.splitn(10, ';').collect();
    let [
        "=",
        _,
        "IPv4",
        _,
        "_googlecast._tcp",
        "local",
        _,
        ip,
        "8009",
        txt,
    ] = fields.as_slice()
    else {
        return None;
    };
    let ip = ip.parse::<Ipv4Addr>().ok()?;
    if !ip.is_private() {
        return None;
    }
    let field = |name: &str| txt.split('"').find_map(|s| s.strip_prefix(name));
    let id = field("id=")?;
    if id.len() != 32 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let label = |s: &str| clean(s).chars().take(64).collect::<String>();
    let model = label(field("md=").unwrap_or("Google Cast"));
    let name = label(field("fn=").unwrap_or(&model));
    if name.is_empty() {
        return None;
    }
    Some(Device {
        public: Receiver {
            id: key(id),
            name,
            model,
            online: false,
        },
        addr: (ip, 8009).into(),
        pin: Arc::default(),
    })
}

fn browse() -> Result<Vec<Device>> {
    let output = Command::new("timeout")
        .args(["6s", "avahi-browse", "-prt", "_googlecast._tcp"])
        .output()?;
    if !output.status.success() && output.status.code() != Some(124) {
        return Err("Avahi unavailable".into());
    }
    let mut devices = Vec::new();
    for d in String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(parse)
    {
        if !devices
            .iter()
            .any(|other: &Device| other.public.id == d.public.id || other.addr == d.addr)
        {
            devices.push(d);
            if devices.len() >= 16 {
                break;
            }
        }
    }
    Ok(devices)
}

async fn probe(d: &Device) -> Result<bool> {
    let mut wire = Wire::connect(d.addr, d.pin.clone()).await?;
    let status = wire
        .response(PLATFORM, RECEIVER, json!({"type":"GET_STATUS"}))
        .await?;
    Ok(status["type"] == "RECEIVER_STATUS")
}

pub(super) async fn scan() -> Result<Vec<Device>> {
    let mut tasks = JoinSet::new();
    for mut d in tokio::task::spawn_blocking(browse).await?? {
        tasks.spawn(async move {
            d.public.online = matches!(
                timeout(Duration::from_secs(4), probe(&d)).await,
                Ok(Ok(true))
            );
            d
        });
    }
    let mut devices = Vec::new();
    while let Some(d) = tasks.join_next().await {
        devices.push(d?)
    }
    devices.sort_by(|a, b| a.public.name.cmp(&b.public.name));
    Ok(devices)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_standard_private_ipv4_receivers_and_public_labels() {
        let line = r#"=;eth0;IPv4;TV;_googlecast._tcp;local;tv.local;192.168.1.5;8009;"id=0123456789abcdef0123456789abcdef" "fn=TV ; 2" "md=SHIELD Android TV""#;
        let d = parse(line).unwrap();
        assert_eq!(d.public.name, "TV ; 2");
        assert_eq!(d.public.model, "SHIELD Android TV");
        let text = serde_json::to_string(&d.public).unwrap();
        assert!(!text.contains("192.168") && !text.contains("abcdef0123456789"));
        for bad in ["127.0.0.1", "169.254.169.254", "8.8.8.8", "::1"] {
            assert!(parse(&line.replace("192.168.1.5", bad)).is_none());
        }
        assert!(parse(&line.replace("8009", "8008")).is_none());
        assert!(parse(&line.replace("id=", "other=")).is_none());
    }
}
