//! A single sender owns a media session. The receiver is never stopped or
//! muted globally. Only the media session ID confirmed by our LOAD is used.
use super::{
    discovery::Device,
    http::{Lease, Media},
    wire::{MEDIA, PLATFORM, RECEIVER, Wire},
};
use crate::{Result, decode::Info};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio::{
    net::TcpListener,
    sync::{mpsc, oneshot, watch},
    time::{Instant, interval, timeout},
};

const APP: &str = "CC1AD845";
// One LAN-only port for narrowly scoped firewall rules. Tests use an
// ephemeral loopback port and never depend on the machine's firewall.
const PORT: u16 = if cfg!(test) { 0 } else { 27638 };
const TIMEOUT: Duration = Duration::from_secs(12);

pub(super) struct Load {
    pub generation: u64,
    pub media: Media,
    pub info: Arc<Info>,
    pub paused: bool,
    pub position: i64,
}

pub(super) enum Action {
    Load(Load),
    Pause(bool),
    Seek(i64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Event {
    Loading,
    Status {
        generation: u64,
        paused: bool,
        position: i64,
    },
    Finished(u64),
    Failed(&'static str),
    Stopped,
}

pub(super) struct Worker {
    pub tx: mpsc::Sender<Action>,
    pub rx: watch::Receiver<Event>,
    cancel: Option<oneshot::Sender<()>>,
    task: tokio::task::JoinHandle<()>,
}
impl Worker {
    pub fn spawn(device: Device) -> Self {
        let (tx, commands) = mpsc::channel(24);
        let (updates, rx) = watch::channel(Event::Loading);
        let (cancel, stop) = oneshot::channel();
        let task = tokio::spawn(async move {
            let result = run(device, commands, stop, &updates).await;
            updates.send_replace(match result {
                Ok(()) => Event::Stopped,
                Err(code) => Event::Failed(code),
            });
        });
        Self {
            tx,
            rx,
            cancel: Some(cancel),
            task,
        }
    }

    pub fn shutdown(mut self, quitting: bool) {
        self.cancel.take();
        // Keep the runtime alive long enough to flush a scoped STOP at Quit.
        if quitting {
            tokio::runtime::Handle::current().block_on(async {
                let _ = timeout(Duration::from_secs(2), self.task).await;
            });
        }
    }
}

fn receiver_app(status: &Value) -> Result<Option<String>> {
    if status["type"] != "RECEIVER_STATUS" || !status["status"].is_object() {
        return Err("unexpected status".into());
    }
    if let Some(apps) = status["status"]["applications"].as_array() {
        for app in apps {
            if app["appId"] == APP {
                return Ok(Some(
                    app["transportId"]
                        .as_str()
                        .ok_or("missing transport")?
                        .to_owned(),
                ));
            }
            if app["isIdleScreen"] != true && app["appId"] != "E8C28D3C" {
                return Err("busy".into());
            }
        }
    }
    Ok(None)
}

async fn connect(d: &Device) -> Result<(Wire, String)> {
    let mut wire = Wire::connect(d.addr, d.pin.clone()).await?;
    let status = wire
        .response(PLATFORM, RECEIVER, json!({"type":"GET_STATUS"}))
        .await?;
    let transport = match receiver_app(&status)? {
        Some(id) => id,
        None => {
            let launched = wire
                .response(PLATFORM, RECEIVER, json!({"type":"LAUNCH","appId":APP}))
                .await?;
            receiver_app(&launched)?.ok_or("launch failed")?
        }
    };
    wire.join(&transport).await?;
    let state = wire
        .response(&transport, MEDIA, json!({"type":"GET_STATUS"}))
        .await?;
    if state["type"] != "MEDIA_STATUS" || !state["status"].is_array() {
        return Err("no media receiver".into());
    }
    if state["status"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["playerState"] != "IDLE")
    {
        return Err("busy".into());
    }
    Ok((wire, transport))
}

struct Playing {
    lease: Lease,
    generation: u64,
    session: u64,
    last: Instant,
    buffering: Option<Instant>,
}

impl Playing {
    fn status(&mut self, msg: &Value) -> Result<Event> {
        let s = &msg["status"][0];
        if s["mediaSessionId"] != self.session
            || s["media"]["contentId"]
                .as_str()
                .is_some_and(|url| url != self.lease.url)
        {
            return Ok(Event::Stopped);
        }
        self.last = Instant::now();
        match s["playerState"].as_str() {
            Some("IDLE") => match s["idleReason"].as_str() {
                Some("FINISHED") => Ok(Event::Finished(self.generation)),
                Some("ERROR") => Err("media error".into()),
                _ => Ok(Event::Stopped),
            },
            Some("PLAYING" | "PAUSED") => {
                self.buffering = None;
                Ok(Event::Status {
                    generation: self.generation,
                    paused: s["playerState"] == "PAUSED",
                    position: (s["currentTime"].as_f64().unwrap_or(0.0).max(0.0) * 1e6) as i64,
                })
            }
            Some("BUFFERING" | "LOADING") => {
                self.buffering.get_or_insert_with(Instant::now);
                Ok(Event::Loading)
            }
            _ => Err("unexpected media state".into()),
        }
    }

    async fn start(
        wire: &mut Wire,
        transport: &str,
        device: &Device,
        listener: Arc<TcpListener>,
        track: Load,
    ) -> Result<(Self, Value)> {
        let info = track.info;
        let mime = track.media.mime;
        let lease = Lease::serve(listener, device.addr.ip(), track.media)?;
        let mut media = json!({"contentId":lease.url,"contentType":mime,"streamType":"BUFFERED",
            "metadata":{"metadataType":3,"title":info.title,"artist":info.artists.join(", "),"albumName":info.album}});
        if let Some(length) = info.length_us {
            media["duration"] = json!(length as f64 / 1e6)
        }
        let msg = wire
            .response(
                transport,
                MEDIA,
                json!({"type":"LOAD","media":media,
            "autoplay":!track.paused,"currentTime":track.position as f64/1e6}),
            )
            .await?;
        if msg["type"] != "MEDIA_STATUS" {
            return Err("load rejected".into());
        }
        let session = msg["status"][0]["mediaSessionId"]
            .as_u64()
            .ok_or("missing media session")?;
        Ok((
            Self {
                lease,
                session,
                generation: track.generation,
                last: Instant::now(),
                buffering: None,
            },
            msg,
        ))
    }
}

async fn run(
    device: Device,
    mut commands: mpsc::Receiver<Action>,
    mut stop: oneshot::Receiver<()>,
    updates: &watch::Sender<Event>,
) -> std::result::Result<(), &'static str> {
    let (mut wire, transport) = tokio::select! {
        biased;
        _ = &mut stop => return Ok(()),
        result = timeout(TIMEOUT, connect(&device)) => match result {
            Ok(Ok(pair)) => pair,
            Ok(Err(e)) if e.to_string() == "busy" => return Err("castBusy"),
            _ => return Err("castNetwork"),
        }
    };
    let listener = Arc::new(
        TcpListener::bind((wire.local.ip(), PORT))
            .await
            .map_err(|_| "castPort")?,
    );
    let mut playing: Option<Playing> = None;
    let mut tick = interval(Duration::from_secs(1));
    let mut ping = Instant::now();
    loop {
        let msg = tokio::select! {
            biased;
            _ = &mut stop => {
                if let Some(p) = playing.take() {
                    let body = json!({"type": "STOP", "mediaSessionId": p.session});
                    drop(p);
                    let _ = wire.request(&transport, MEDIA, body).await;
                }
                return Ok(())
            },
            action = commands.recv() => match action {
                None => return Ok(()),
                Some(Action::Load(track)) => {
                    // Revoke the old URL before sharing another track.
                    drop(playing.take());
                    let load = Playing::start(&mut wire, &transport, &device, listener.clone(), track);
                    let (next, msg) = tokio::select! {
                        biased;
                        _ = &mut stop => return Ok(()),
                        result = timeout(TIMEOUT, load) => result
                            .map_err(|_| "castLoad")?
                            .map_err(|_| "castLoad")?,
                    };
                    playing = Some(next);
                    msg
                }
                Some(action) => {
                    let Some(p) = &playing else { continue };
                    let mut body = match action {
                        Action::Pause(pause) => json!({"type": if pause { "PAUSE" } else { "PLAY" }}),
                        Action::Seek(us) => json!({"type": "SEEK", "currentTime": us as f64 / 1e6}),
                        Action::Load(_) => unreachable!(),
                    };
                    body["mediaSessionId"] = p.session.into();
                    wire.request(&transport, MEDIA, body).await.map_err(|_| "castNetwork")?;
                    continue
                }
            },
            _ = tick.tick() => {
                if ping.elapsed() >= Duration::from_secs(5) {
                    wire.ping().await.map_err(|_| "castNetwork")?;
                    ping = Instant::now();
                }
                if let Some(p) = &playing {
                    if p.last.elapsed() > TIMEOUT {
                        return Err("castNetwork")
                    }
                    if p.buffering.is_some_and(|t| t.elapsed() > Duration::from_secs(20)) {
                        return Err("castLoad")
                    }
                    let body = json!({"type": "GET_STATUS", "mediaSessionId": p.session});
                    wire.request(&transport, MEDIA, body).await.map_err(|_| "castNetwork")?;
                }
                continue
            }
            event = wire.read() => {
                let (src, ns, msg) = event.map_err(|_| "castNetwork")?;
                if src == PLATFORM && ns == RECEIVER && msg["type"] == "RECEIVER_STATUS"
                    && receiver_app(&msg).ok().flatten().as_deref() != Some(&transport)
                {
                    return Ok(())
                }
                if src != transport || ns != MEDIA { continue }
                if matches!(msg["type"].as_str(), Some("INVALID_REQUEST" | "LOAD_FAILED" |
                    "LOAD_CANCELLED" | "INVALID_PLAYER_STATE")) {
                    return Err("castLoad")
                }
                if msg["type"] != "MEDIA_STATUS" { continue }
                msg
            }
        };
        let Some(p) = &mut playing else { continue };
        let event = p.status(&msg).map_err(|_| "castLoad")?;
        match event {
            Event::Finished(_) => playing = None,
            Event::Stopped => return Ok(()),
            _ => {}
        }
        updates.send_replace(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuses_to_replace_another_app() {
        let status = |app| json!({"type":"RECEIVER_STATUS","status":{"applications":[app]}});
        assert!(receiver_app(&status(json!({"appId":"another"}))).is_err());
        assert_eq!(
            receiver_app(&status(json!({"isIdleScreen":true}))).unwrap(),
            None
        );
        assert_eq!(
            receiver_app(&status(json!({"appId":APP,"transportId":"tv"})))
                .unwrap()
                .as_deref(),
            Some("tv")
        );
    }
}
