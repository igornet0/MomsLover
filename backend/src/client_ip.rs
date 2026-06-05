use http::header::FORWARDED;
use http::header::HeaderName;
use http::Request;
use hyper::body::Incoming;
use std::net::SocketAddr;

static X_FORWARDED_FOR: HeaderName = HeaderName::from_static("x-forwarded-for");
static X_REAL_IP: HeaderName = HeaderName::from_static("x-real-ip");

/// IP клиента: сначала proxy-заголовки (если trust_forwarded), иначе TCP peer.
pub fn resolve_client_ip<B>(req: &Request<B>, peer: SocketAddr, trust_forwarded: bool) -> String {
    if trust_forwarded {
        if let Some(ip) = header_first_ip(req, &X_FORWARDED_FOR) {
            return ip;
        }
        if let Some(ip) = header_first_ip(req, &X_REAL_IP) {
            return ip;
        }
        if let Some(ip) = parse_forwarded(req) {
            return ip;
        }
    }

    peer.ip().to_string()
}

fn header_first_ip<B>(req: &Request<B>, name: &HeaderName) -> Option<String> {
    let value = req.headers().get(name)?.to_str().ok()?;
    value
        .split(',')
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// RFC 7239: Forwarded: for=1.2.3.4;proto=http
fn parse_forwarded<B>(req: &Request<B>) -> Option<String> {
    let raw = req.headers().get(FORWARDED)?.to_str().ok()?;
    for part in raw.split(',') {
        for param in part.split(';') {
            let param = param.trim();
            if let Some(rest) = param.strip_prefix("for=") {
                let host = rest.trim().trim_matches('"');
                let host = host.strip_prefix('[').unwrap_or(host);
                let host = host.split(']').next().unwrap_or(host);
                let host = host.split(':').next().unwrap_or(host);
                if !host.is_empty() {
                    return Some(host.to_string());
                }
            }
        }
    }
    None
}

pub fn resolve_client_ip_incoming(
    req: &Request<Incoming>,
    peer: SocketAddr,
    trust_forwarded: bool,
) -> String {
    resolve_client_ip(req, peer, trust_forwarded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use http::Request;

    #[test]
    fn uses_socket_without_headers() {
        let req = Request::get("/").body(()).unwrap();
        let peer = "203.0.113.5:1234".parse().unwrap();
        assert_eq!(resolve_client_ip(&req, peer, true), "203.0.113.5");
    }

    #[test]
    fn uses_x_forwarded_for() {
        let mut req = Request::get("/").body(()).unwrap();
        req.headers_mut()
            .insert(X_FORWARDED_FOR.clone(), "198.51.100.1, 10.0.0.1".parse().unwrap());
        let peer = "127.0.0.1:8080".parse().unwrap();
        assert_eq!(resolve_client_ip(&req, peer, true), "198.51.100.1");
    }

    #[test]
    fn ignores_forwarded_when_disabled() {
        let mut req = Request::get("/").body(()).unwrap();
        req.headers_mut()
            .insert(X_FORWARDED_FOR.clone(), "198.51.100.1".parse().unwrap());
        let peer = "127.0.0.1:8080".parse().unwrap();
        assert_eq!(resolve_client_ip(&req, peer, false), "127.0.0.1");
    }
}
