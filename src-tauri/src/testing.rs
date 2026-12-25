//! Stand-ins for the servers OpenDictate talks to.

use std::time::Duration;

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

/// How long to wait for something that is bound to happen. The computer may be busy with
/// something else, so that a test takes twenty times as long as usual.
pub const PATIENCE: Duration = Duration::from_secs(180);

/// Status, content type and body. With status 0 it hangs up without a word.
pub type Answer = (u16, &'static str, String);

/// A small HTTP server on this computer. `route` gets the head and the body of every request.
pub async fn serve(route: impl Fn(&str, &[u8]) -> Answer + Send + Sync + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let route = std::sync::Arc::new(route);
    // Outlives a test's own runtime, like a real server would.
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let route = route.clone();
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut chunk = [0u8; 64 * 1024];
                let mut end = None;
                let (head, body) = loop {
                    let n = stream.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    request.extend_from_slice(&chunk[..n]);
                    end = end.or_else(|| request.windows(4).position(|w| w == b"\r\n\r\n"));
                    let Some(end) = end else { continue };
                    let head = String::from_utf8_lossy(&request[..end]).into_owned();
                    let length = |l: &str| l.to_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok());
                    let wanted = head.lines().find_map(length).unwrap_or(0);
                    if request.len() - end - 4 >= wanted {
                        break (head, request[end + 4..].to_vec());
                    }
                };
                let (status, kind, answer) = route(&head, &body);
                if status == 0 {
                    return;
                }
                let response = format!("HTTP/1.1 {status} X\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len());
                let _ = stream.write_all(response.as_bytes()).await;
            });
        }
    });
    base
}

/// Prints what is logged, for tests that somebody watches.
pub fn speak_up() {
    struct Out;
    impl log::Log for Out {
        fn enabled(&self, m: &log::Metadata) -> bool {
            m.target().starts_with("opendictate")
        }
        fn log(&self, r: &log::Record) {
            if self.enabled(r.metadata()) {
                println!("   {}: {}", r.level(), r.args());
            }
        }
        fn flush(&self) {}
    }
    if log::set_logger(&Out).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
}
