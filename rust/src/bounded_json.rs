//! Bound decoded body bytes before JSON parsing; never expose provider payloads.
use serde::de::DeserializeOwned;
use std::time::Duration;
pub(crate) const MARKET_BYTES: usize = 2 * 1024 * 1024;
pub(crate) const GENESIS_BYTES: usize = 16 * 1024;
pub(crate) const READER_BYTES: usize = 8 * 1024 * 1024;
pub(crate) const ERROR_BYTES: usize = 8 * 1024;
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    TooLarge,
    Transport,
    Malformed,
    Timeout,
}
pub(crate) async fn read<T: DeserializeOwned>(
    response: reqwest::Response,
    limit: usize,
) -> Result<T, Failure> {
    read_for(response, limit, Duration::from_secs(10)).await
}
async fn read_for<T: DeserializeOwned>(
    mut response: reqwest::Response,
    limit: usize,
    budget: Duration,
) -> Result<T, Failure> {
    tokio::time::timeout(budget, async move {
        if response
            .content_length()
            .is_some_and(|len| len > limit as u64)
        {
            return Err(Failure::TooLarge);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| Failure::Transport)? {
            if chunk.len() > limit.saturating_sub(bytes.len()) {
                return Err(Failure::TooLarge);
            }
            bytes.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&bytes).map_err(|_| Failure::Malformed)
    })
    .await
    .map_err(|_| Failure::Timeout)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    fn response(
        headers: &str,
        body: Vec<u8>,
        stall: bool,
    ) -> (String, std::thread::JoinHandle<()>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let headers = headers.to_owned();
        let task = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(1)))
                .unwrap();
            let _ = socket.read(&mut [0u8; 4096]);
            let _ = write!(
                socket,
                "HTTP/1.1 200 OK\r\nConnection: close\r\n{headers}\r\n"
            );
            if stall {
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = socket.write_all(&body);
        });
        (url, task)
    }
    async fn check(
        headers: &str,
        body: Vec<u8>,
        limit: usize,
    ) -> Result<serde_json::Value, Failure> {
        let (url, task) = response(headers, body, false);
        let response = reqwest::Client::new().get(url).send().await.unwrap();
        let result = read(response, limit).await;
        task.join().unwrap();
        result
    }
    #[tokio::test]
    async fn byte_cap_accepts_exact_boundary_and_rejects_one_over() {
        let body = format!(r#"{{"x":"{}"}}"#, "a".repeat(56)).into_bytes();
        assert_eq!(body.len(), 64);
        assert!(
            check("Content-Length: 64\r\n", body.clone(), 64)
                .await
                .is_ok()
        );
        assert_eq!(
            check("Content-Length: 64\r\n", body, 63).await,
            Err(Failure::TooLarge)
        );
    }
    #[tokio::test]
    async fn missing_length_and_chunked_bodies_cannot_evade_cap() {
        let body = format!(r#"{{"x":"{}"}}"#, "a".repeat(70)).into_bytes();
        assert_eq!(check("", body.clone(), 64).await, Err(Failure::TooLarge));
        let mut chunked = Vec::new();
        for piece in body.chunks(7) {
            write!(&mut chunked, "{:x}\r\n", piece.len()).unwrap();
            chunked.extend_from_slice(piece);
            chunked.extend_from_slice(b"\r\n");
        }
        chunked.extend_from_slice(b"0\r\n\r\n");
        assert_eq!(
            check("Transfer-Encoding: chunked\r\n", chunked, 64).await,
            Err(Failure::TooLarge)
        );
    }
    #[tokio::test]
    async fn malformed_or_truncated_bodies_fail_closed() {
        assert_eq!(
            check("Content-Length: 1\r\n", b"{".to_vec(), 64).await,
            Err(Failure::Malformed)
        );
        assert_eq!(
            check("Content-Length: 20\r\n", b"{".to_vec(), 64).await,
            Err(Failure::Transport)
        );
    }
    #[tokio::test]
    async fn stalled_body_has_its_own_deadline() {
        let (url, task) = response("Content-Length: 2\r\n", b"{}".to_vec(), true);
        let response = reqwest::Client::new().get(url).send().await.unwrap();
        let result = read_for::<serde_json::Value>(response, 64, Duration::from_millis(15)).await;
        assert_eq!(result, Err(Failure::Timeout));
        task.join().unwrap();
    }
}
