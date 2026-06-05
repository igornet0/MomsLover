use crate::body_sniffer::BodySniffer;
use crate::client_ip::resolve_client_ip_incoming;
use crate::config::UPSTREAM_TIMEOUT;
use crate::logger::{format_body_for_log, Logger};
use http_body_util::{BodyExt, Empty};
use hyper::body::Incoming;
use hyper::{Request, Response, StatusCode, Uri};
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::time::timeout;

pub type HttpClient = Client<HttpConnector, Incoming>;
pub type ProxyBody = BodySniffer<http_body_util::combinators::BoxBody<bytes::Bytes, hyper::Error>>;

pub struct ProxyState {
    pub client: HttpClient,
    pub upstream_base: Uri,
    pub logger: Arc<Logger>,
    pub trust_forwarded: bool,
}

pub async fn handle_request(
    state: Arc<ProxyState>,
    req: Request<Incoming>,
    client_addr: SocketAddr,
) -> Response<ProxyBody> {
    let client_ip =
        resolve_client_ip_incoming(&req, client_addr, state.trust_forwarded);
    let method = req.method().to_string();
    let path = req
        .uri()
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or("/")
        .to_string();

    state.logger.log_request(&client_ip, &method, &path).await;

    match forward_request(&state, req).await {
        Ok(response) => {
            let status = response.status().as_u16();
            let content_type = response
                .headers()
                .get(http::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string);

            let (parts, body) = response.into_parts();
            let body = body.boxed();
            let (sniffer_body, complete_rx) = BodySniffer::new(body);

            let logger = state.logger.clone();
            let ip = client_ip;
            let method_log = method;
            let path_log = path;

            // Вторая строка лога — всегда (даже при обрыве клиента / пустом теле).
            tokio::spawn(async move {
                let snippet = match complete_rx.await {
                    Ok(buf) => format_body_for_log(content_type.as_deref(), &buf.snapshot()),
                    Err(_) => "<empty>".to_string(),
                };
                logger
                    .log_response(&ip, &method_log, &path_log, Some(&snippet), status)
                    .await;
            });

            Response::from_parts(parts, sniffer_body)
        }
        Err(status) => {
            state
                .logger
                .log_response(&client_ip, &method, &path, None, status.as_u16())
                .await;
            error_response(status)
        }
    }
}

async fn forward_request(
    state: &ProxyState,
    req: Request<Incoming>,
) -> Result<Response<Incoming>, StatusCode> {
    let upstream_uri = build_upstream_uri(&state.upstream_base, req.uri())?;

    let (mut parts, body) = req.into_parts();
    parts.uri = upstream_uri;
    strip_hop_by_hop_headers(&mut parts.headers);
    ensure_host_header(&mut parts.headers, &state.upstream_base);

    let upstream_req = Request::from_parts(parts, body);

    match timeout(UPSTREAM_TIMEOUT, state.client.request(upstream_req)).await {
        Ok(Ok(resp)) => Ok(resp),
        Ok(Err(_)) => Err(StatusCode::BAD_GATEWAY),
        Err(_) => Err(StatusCode::GATEWAY_TIMEOUT),
    }
}

fn build_upstream_uri(base: &Uri, original: &Uri) -> Result<Uri, StatusCode> {
    let base_str = base.to_string();
    let path_and_query = original
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or("/");

    let joined = if base_str.ends_with('/') && path_and_query.starts_with('/') {
        format!("{}{}", base_str.trim_end_matches('/'), path_and_query)
    } else if !base_str.ends_with('/') && !path_and_query.starts_with('/') {
        format!("{base_str}/{path_and_query}")
    } else {
        format!("{base_str}{path_and_query}")
    };

    joined.parse().map_err(|_| StatusCode::BAD_GATEWAY)
}

fn ensure_host_header(headers: &mut http::HeaderMap, upstream: &Uri) {
    if headers.contains_key(http::header::HOST) {
        return;
    }
    if let Ok(value) = host_header_value(upstream) {
        headers.insert(http::header::HOST, value);
    }
}

fn host_header_value(upstream: &Uri) -> Result<http::HeaderValue, http::header::InvalidHeaderValue> {
    let authority = upstream
        .authority()
        .map(|a| a.as_str())
        .unwrap_or("localhost");

    http::HeaderValue::from_str(authority)
}

#[cfg(test)]
mod host_tests {
    use super::*;
    use http::Request;

    #[test]
    fn preserves_client_host() {
        let mut req = Request::get("/").body(()).unwrap();
        req.headers_mut()
            .insert(http::header::HOST, "example.com".parse().unwrap());
        let (mut parts, _) = req.into_parts();
        ensure_host_header(&mut parts.headers, &"http://127.0.0.1:8080".parse().unwrap());
        assert_eq!(
            parts.headers.get(http::header::HOST).unwrap(),
            "example.com"
        );
    }

    #[test]
    fn sets_upstream_host_when_missing() {
        let req = Request::get("/").body(()).unwrap();
        let (mut parts, _) = req.into_parts();
        let upstream: Uri = "http://127.0.0.1:8080".parse().unwrap();
        ensure_host_header(&mut parts.headers, &upstream);
        assert_eq!(
            parts.headers.get(http::header::HOST).unwrap(),
            "127.0.0.1:8080"
        );
    }
}

fn strip_hop_by_hop_headers(headers: &mut http::HeaderMap) {
    let hop_by_hop = [
        http::header::CONNECTION,
        http::header::TRANSFER_ENCODING,
        http::header::UPGRADE,
        http::header::TE,
    ];

    for header in hop_by_hop {
        headers.remove(header);
    }

    if let Some(connection) = headers
        .get(http::header::CONNECTION)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
    {
        for name in connection.split(',') {
            if let Ok(header_name) = http::HeaderName::from_bytes(name.trim().as_bytes()) {
                headers.remove(header_name);
            }
        }
    }
}

fn error_response(status: StatusCode) -> Response<ProxyBody> {
    let empty = Empty::<bytes::Bytes>::new()
        .map_err(|never| match never {})
        .boxed();
    let (sniffer_body, _) = BodySniffer::new(empty);
    Response::builder()
        .status(status)
        .body(sniffer_body)
        .unwrap()
}

pub fn build_http_client() -> HttpClient {
    Client::builder(TokioExecutor::new()).build(HttpConnector::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_upstream_uri_with_query() {
        let base: Uri = "http://127.0.0.1:8081".parse().unwrap();
        let original: Uri = "/api/users?page=1".parse().unwrap();
        let result = build_upstream_uri(&base, &original).unwrap();
        assert_eq!(result.to_string(), "http://127.0.0.1:8081/api/users?page=1");
    }
}
