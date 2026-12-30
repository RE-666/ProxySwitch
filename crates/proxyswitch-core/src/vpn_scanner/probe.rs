use super::*;
const PROBE_CONNECT_TIMEOUT_MS: u64 = 180;
const PROBE_IO_TIMEOUT_MS: u64 = 220;

fn connect_loopback(port: u16) -> Option<TcpStream> {
    let timeout = Duration::from_millis(PROBE_CONNECT_TIMEOUT_MS);
    let io_timeout = Some(Duration::from_millis(PROBE_IO_TIMEOUT_MS));
    let v4 = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    if let Ok(stream) = TcpStream::connect_timeout(&v4, timeout) {
        let _ = stream.set_read_timeout(io_timeout);
        let _ = stream.set_write_timeout(io_timeout);
        return Some(stream);
    }
    let v6 = SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), port);
    if let Ok(stream) = TcpStream::connect_timeout(&v6, timeout) {
        let _ = stream.set_read_timeout(io_timeout);
        let _ = stream.set_write_timeout(io_timeout);
        return Some(stream);
    }
    None
}

fn probe_socks5(port: u16) -> bool {
    let Some(mut stream) = connect_loopback(port) else {
        return false;
    };
    if stream.write_all(&[0x05, 0x01, 0x00]).is_err() {
        return false;
    }
    let mut buf = [0u8; 2];
    if stream.read_exact(&mut buf).is_err() {
        return false;
    }
    buf[0] == 0x05 && (buf[1] == 0x00 || buf[1] == 0x02)
}

fn parse_http_status_and_body(raw: &[u8]) -> Option<(u16, String)> {
    let text = String::from_utf8_lossy(raw);
    let first_line = text.lines().next()?.trim();
    if !first_line.starts_with("HTTP/") {
        return None;
    }
    let code_str = first_line.split_whitespace().nth(1)?;
    let code = code_str.parse::<u16>().ok()?;
    Some((code, text.to_string()))
}

fn send_http_request(port: u16, req: &[u8]) -> Option<(u16, String)> {
    let mut stream = connect_loopback(port)?;
    if stream.write_all(req).is_err() {
        return None;
    }
    let mut buf = [0u8; 512];
    let n = stream.read(&mut buf).ok()?;
    if n == 0 {
        return None;
    }
    parse_http_status_and_body(&buf[..n])
}

fn looks_like_clash_or_web_api(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    lower.contains("\"hello\":\"clash\"")
        || lower.contains("\"hello\":\"mihomo\"")
        || lower.contains("\"message\":\"unauthorized\"")
        || lower.contains("<!doctype html")
        || lower.contains("<html")
        || lower.contains("state param")
        || lower.contains("missing state")
        || lower.contains("authorization failed")
        || lower.contains("invalid_request")
        || lower.contains("oauth")
        || lower.contains("callback")
}

fn probe_http_proxy(port: u16, known_http_tool: bool, already_socks5: bool) -> bool {
    let connect_req =
        b"CONNECT 127.0.0.1:0 HTTP/1.1\r\nHost: 127.0.0.1:0\r\nProxy-Connection: close\r\n\r\n";
    let Some((code, body)) = send_http_request(port, connect_req) else {
        return false;
    };

    if matches!(code, 404 | 405 | 501) || looks_like_clash_or_web_api(&body) {
        return false;
    }

    if !matches!(code, 200 | 400 | 403 | 407 | 500 | 502 | 503) {
        return false;
    }

    // Require a valid follow-up GET / response for unknown non-SOCKS5 listeners so
    // one-shot OAuth callback servers that close after CONNECT are never misclassified.
    if !already_socks5 && !known_http_tool {
        let Some((get_code, get_body)) =
            send_http_request(port, b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        else {
            return false;
        };
        if matches!(get_code, 200 | 301 | 302 | 303 | 307 | 308 | 401 | 404)
            || looks_like_clash_or_web_api(&get_body)
        {
            return false;
        }
    }

    true
}

/// Probe a local listening port to identify whether it speaks HTTP proxy, SOCKS5, or Mixed.
pub fn probe_proxy_protocol(port: u16, known_http_tool: bool) -> Option<ProbedPortKind> {
    let is_socks5 = probe_socks5(port);
    let is_http = probe_http_proxy(port, known_http_tool, is_socks5);
    match (is_http, is_socks5) {
        (true, true) => Some(ProbedPortKind::Mixed),
        (true, false) => Some(ProbedPortKind::Http),
        (false, true) => Some(ProbedPortKind::Socks5),
        (false, false) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    #[test]
    fn probe_mock_socks5_http_and_reject_web_api() {
        // 1. Mock SOCKS5 server
        let socks_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let socks_port = socks_listener.local_addr().unwrap().port();
        let socks_handle = std::thread::spawn(move || {
            for stream in socks_listener.incoming().take(2) {
                let Ok(mut s) = stream else { break };
                let mut buf = [0u8; 16];
                let n = s.read(&mut buf).unwrap_or(0);
                if n >= 2 && buf[0] == 0x05 {
                    let _ = s.write_all(&[0x05, 0x00]);
                }
            }
        });
        assert_eq!(
            probe_proxy_protocol(socks_port, false),
            Some(ProbedPortKind::Socks5)
        );
        let _ = socks_handle.join();

        // 2. Mock HTTP proxy server (502 on CONNECT, 400 on GET /)
        let http_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let http_port = http_listener.local_addr().unwrap().port();
        let http_handle = std::thread::spawn(move || {
            for stream in http_listener.incoming().take(3) {
                let Ok(mut s) = stream else { break };
                let mut buf = [0u8; 256];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.starts_with("CONNECT ") {
                    let _ = s.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n");
                } else if req.starts_with("GET ") {
                    let _ = s.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n");
                }
            }
        });
        assert_eq!(
            probe_proxy_protocol(http_port, false),
            Some(ProbedPortKind::Http)
        );
        let _ = http_handle.join();

        // 3. Mock Clash external-controller API (404 on CONNECT, 200 {"hello":"mihomo"} on GET /)
        let api_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let api_port = api_listener.local_addr().unwrap().port();
        let api_handle = std::thread::spawn(move || {
            for stream in api_listener.incoming().take(2) {
                let Ok(mut s) = stream else { break };
                let mut buf = [0u8; 256];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.starts_with("CONNECT ") {
                    let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                } else {
                    let _ = s.write_all(b"HTTP/1.1 200 OK\r\n\r\n{\"hello\":\"mihomo\"}");
                }
            }
        });
        assert_eq!(probe_proxy_protocol(api_port, false), None);
        let _ = api_handle.join();

        // 4. Mock one-shot OAuth callback server returning 400 missing state param then closing.
        let oauth_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let oauth_port = oauth_listener.local_addr().unwrap().port();
        let oauth_handle = std::thread::spawn(move || {
            if let Ok(mut s) = oauth_listener.incoming().next().unwrap() {
                let mut buf = [0u8; 256];
                let _ = s.read(&mut buf);
                let _ = s.write_all(
                    b"HTTP/1.1 400 Bad Request\r\nContent-Type: text/plain\r\n\r\nAuthorization failed: missing state param",
                );
            }
        });
        assert_eq!(probe_proxy_protocol(oauth_port, false), None);
        let _ = oauth_handle.join();
    }
}
