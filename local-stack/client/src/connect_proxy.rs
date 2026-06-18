//! HTTP CONNECT helpers for local board proxy.

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// Read HTTP response headers until `\r\n\r\n`; require status line containing `200`.
pub async fn read_connect_ok(stream: &mut TcpStream) -> Result<(), Box<dyn std::error::Error>> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    loop {
        let n = stream.read(&mut tmp).await?;
        if n == 0 {
            return Err("proxy closed before CONNECT response".into());
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let header = std::str::from_utf8(&buf[..end])?;
            if header.lines().next().map(|l| l.contains("200")).unwrap_or(false) {
                return Ok(());
            }
            return Err(format!(
                "CONNECT failed: {}",
                header.lines().next().unwrap_or("")
            )
            .into());
        }
        if buf.len() > 16 * 1024 {
            return Err("CONNECT response too large".into());
        }
    }
}

/// Open a TCP stream tunneled via `CONNECT host:port` through the local board proxy.
pub async fn open_connect_tunnel(
    board_proxy: &str,
    host: &str,
    port: u16,
) -> Result<TcpStream, String> {
    let mut stream = TcpStream::connect(board_proxy)
        .await
        .map_err(|e| e.to_string())?;
    let req = format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n\r\n");
    stream
        .write_all(req.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    read_connect_ok(&mut stream)
        .await
        .map_err(|e| e.to_string())?;
    Ok(stream)
}
