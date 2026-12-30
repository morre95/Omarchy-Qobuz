// The fixture can use only this test session's synthetic loopback server.
use std::sync::atomic::{AtomicUsize, Ordering};

use omarchy_qobuz_player::{NetworkInput, Options, Result, run};

#[tokio::main(worker_threads = 2)]
async fn main() -> Result<()> {
    std::env::var("QOBUZ_TEST_SESSION").map_err(|_| "run inside with-session.sh")?;
    let port: u16 = std::env::args()
        .nth(1)
        .ok_or("missing fixture port")?
        .parse()?;
    let grants = AtomicUsize::new(0);
    let source = NetworkInput::new("FLAC probe", move || {
        let grant = grants.fetch_add(1, Ordering::Relaxed);
        async move { Ok(format!("http://127.0.0.1:{port}/probe.flac?grant={grant}").parse()?) }
    });
    run(
        vec![Box::new(source)],
        Options {
            paused: true,
            exit_after_queue: true,
        },
    )
    .await
}
