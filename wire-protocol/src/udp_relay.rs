//! Length-prefixed UDP datagram framing for gRPC ProxyTunnel `data` frames.

use thiserror::Error;

pub const DEFAULT_MAX_DATAGRAM: usize = 1400;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UdpRelayError {
    #[error("datagram frame too short")]
    TooShort,
    #[error("datagram payload length {len} exceeds max {max}")]
    PayloadTooLarge { len: usize, max: usize },
    #[error("incomplete datagram frame")]
    Incomplete,
}

/// Encode one UDP payload as `[u16_be len][payload]`.
pub fn encode_datagram(payload: &[u8], max: usize) -> Result<Vec<u8>, UdpRelayError> {
    if payload.len() > max {
        return Err(UdpRelayError::PayloadTooLarge {
            len: payload.len(),
            max,
        });
    }
    if payload.len() > u16::MAX as usize {
        return Err(UdpRelayError::PayloadTooLarge {
            len: payload.len(),
            max: u16::MAX as usize,
        });
    }
    let len = payload.len() as u16;
    let mut out = Vec::with_capacity(2 + payload.len());
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(payload);
    Ok(out)
}

/// Decode one frame from `buf`; returns `(consumed, payload)`.
pub fn decode_datagram(buf: &[u8], max: usize) -> Result<(usize, &[u8]), UdpRelayError> {
    if buf.len() < 2 {
        return Err(UdpRelayError::TooShort);
    }
    let len = u16::from_be_bytes([buf[0], buf[1]]) as usize;
    if len > max {
        return Err(UdpRelayError::PayloadTooLarge { len, max });
    }
    if buf.len() < 2 + len {
        return Err(UdpRelayError::Incomplete);
    }
    Ok((2 + len, &buf[2..2 + len]))
}

/// Parse SOCKS5 UDP request header; returns `(host, port, payload, consumed)`.
pub fn parse_socks5_udp_header(buf: &[u8]) -> Result<(String, u16, &[u8], usize), UdpRelayError> {
    if buf.len() < 4 {
        return Err(UdpRelayError::TooShort);
    }
    if buf[2] != 0 {
        return Err(UdpRelayError::TooShort);
    }
    let (host, off, port) = read_socks_addr(buf, 3)?;
    if off > buf.len() {
        return Err(UdpRelayError::TooShort);
    }
    Ok((host, port, &buf[off..], off))
}

/// Build SOCKS5 UDP response header wrapping `payload`.
pub fn build_socks5_udp_header(host: &str, port: u16, payload: &[u8]) -> Result<Vec<u8>, UdpRelayError> {
    let mut out = Vec::with_capacity(10 + payload.len());
    out.extend_from_slice(&[0, 0, 0]);
    if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        out.push(1);
        out.extend_from_slice(&ip.octets());
    } else if let Ok(ip) = host.parse::<std::net::Ipv6Addr>() {
        out.push(4);
        out.extend_from_slice(&ip.octets());
    } else {
        let b = host.as_bytes();
        if b.len() > 255 {
            return Err(UdpRelayError::PayloadTooLarge {
                len: b.len(),
                max: 255,
            });
        }
        out.push(3);
        out.push(b.len() as u8);
        out.extend_from_slice(b);
    }
    out.extend_from_slice(&port.to_be_bytes());
    out.extend_from_slice(payload);
    Ok(out)
}

fn read_socks_addr(buf: &[u8], off: usize) -> Result<(String, usize, u16), UdpRelayError> {
    if off >= buf.len() {
        return Err(UdpRelayError::TooShort);
    }
    match buf[off] {
        1 => {
            if buf.len() < off + 7 {
                return Err(UdpRelayError::TooShort);
            }
            let ip = format!(
                "{}.{}.{}.{}",
                buf[off + 1],
                buf[off + 2],
                buf[off + 3],
                buf[off + 4]
            );
            let port = u16::from_be_bytes([buf[off + 5], buf[off + 6]]);
            Ok((ip, off + 7, port))
        }
        3 => {
            let n = *buf.get(off + 1).ok_or(UdpRelayError::TooShort)? as usize;
            if buf.len() < off + 2 + n + 2 {
                return Err(UdpRelayError::TooShort);
            }
            let host = String::from_utf8_lossy(&buf[off + 2..off + 2 + n]).to_string();
            let port = u16::from_be_bytes([buf[off + 2 + n], buf[off + 2 + n + 1]]);
            Ok((host, off + 2 + n + 2, port))
        }
        4 => {
            if buf.len() < off + 19 {
                return Err(UdpRelayError::TooShort);
            }
            let mut a = [0u8; 16];
            a.copy_from_slice(&buf[off + 1..off + 17]);
            let ip = std::net::Ipv6Addr::from(a);
            let port = u16::from_be_bytes([buf[off + 17], buf[off + 18]]);
            Ok((format!("{ip}"), off + 19, port))
        }
        _ => Err(UdpRelayError::TooShort),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_decode_roundtrip() {
        let payload = b"hello-udp";
        let enc = encode_datagram(payload, DEFAULT_MAX_DATAGRAM).unwrap();
        let (n, dec) = decode_datagram(&enc, DEFAULT_MAX_DATAGRAM).unwrap();
        assert_eq!(n, enc.len());
        assert_eq!(dec, payload);
    }

    #[test]
    fn rejects_oversized() {
        let big = vec![0u8; DEFAULT_MAX_DATAGRAM + 1];
        assert!(matches!(
            encode_datagram(&big, DEFAULT_MAX_DATAGRAM),
            Err(UdpRelayError::PayloadTooLarge { .. })
        ));
    }

    #[test]
    fn socks5_udp_header_ipv4() {
        let mut buf = vec![0, 0, 0, 1, 1, 2, 3, 4, 0x01, 0xbb];
        buf.extend_from_slice(b"data");
        let (host, port, payload, n) = parse_socks5_udp_header(&buf).unwrap();
        assert_eq!(host, "1.2.3.4");
        assert_eq!(port, 443);
        assert_eq!(payload, b"data");
        assert_eq!(n, 10);
        let rebuilt = build_socks5_udp_header(&host, port, payload).unwrap();
        assert_eq!(rebuilt, buf);
    }
}
