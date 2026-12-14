use std::time::Duration;

use axum::body::Body;
use axum::extract::ws::{Message, WebSocketUpgrade};
use axum::extract::{FromRequestParts, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use futures::{SinkExt, StreamExt};

use crate::plugins::{ExternalProxyTarget, PluginApiError};
use crate::state::AppState;

const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(30);
const HOP_BY_HOP: &[&str] = &[
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "trailers",
    "transfer-encoding",
    "upgrade",
];

struct ExtPath {
    plugin_id: String,
    rest_raw: String,
    query: Option<String>,
}

pub async fn proxy(State(state): State<AppState>, request: Request) -> Response {
    match dispatch(state, request).await {
        Ok(response) => response,
        Err(response) => response,
    }
}

async fn dispatch(state: AppState, request: Request) -> Result<Response, Response> {
    let path = parse_ext_path(request.uri()).map_err(|message| bad_request(&message))?;
    let websocket = is_websocket_upgrade(request.headers());
    if websocket && !origin_allowed(&state, request.headers()).await {
        return Err((StatusCode::FORBIDDEN, "same-origin connection required").into_response());
    }
    let target = state
        .plugins
        .resolve_external_target(&path.plugin_id)
        .await
        .map_err(IntoResponse::into_response)?;
    if websocket {
        handle_ws(state, request, path, target).await
    } else {
        handle_http(request, path, target).await
    }
}

async fn origin_allowed(state: &AppState, headers: &HeaderMap) -> bool {
    let base_url = state.settings.read().await.base_url.clone();
    crate::design::same_origin(headers, (!base_url.is_empty()).then_some(base_url.as_str()))
}

fn parse_ext_path(uri: &axum::http::Uri) -> Result<ExtPath, String> {
    let rest = uri
        .path()
        .strip_prefix("/ext/")
        .ok_or_else(|| "invalid plugin path".to_string())?;
    let (plugin_id, rest_raw) = rest
        .split_once('/')
        .ok_or_else(|| "invalid plugin path".to_string())?;
    if !valid_slug(plugin_id) {
        return Err("invalid plugin id".to_string());
    }
    validate_rest(rest_raw)?;
    Ok(ExtPath {
        plugin_id: plugin_id.to_string(),
        rest_raw: rest_raw.to_string(),
        query: uri.query().map(str::to_string),
    })
}

fn valid_slug(id: &str) -> bool {
    let mut chars = id.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    id.len() <= 64
        && (first.is_ascii_lowercase() || first.is_ascii_digit())
        && chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
}

fn validate_rest(raw: &str) -> Result<(), String> {
    let bytes = raw.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let value = percent_byte(bytes, index)?;
            if value == 0 {
                return Err("invalid plugin path".to_string());
            }
            decoded.push(value);
            index += 3;
        } else {
            if bytes[index] == 0 {
                return Err("invalid plugin path".to_string());
            }
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    let text = std::str::from_utf8(&decoded).map_err(|_| "invalid plugin path".to_string())?;
    if text.split('/').any(|segment| segment == "..") {
        return Err("invalid plugin path".to_string());
    }
    Ok(())
}

fn percent_byte(bytes: &[u8], index: usize) -> Result<u8, String> {
    if index + 2 >= bytes.len() {
        return Err("invalid plugin path".to_string());
    }
    let high = hex_digit(bytes[index + 1]).ok_or_else(|| "invalid plugin path".to_string())?;
    let low = hex_digit(bytes[index + 2]).ok_or_else(|| "invalid plugin path".to_string())?;
    Ok((high << 4) | low)
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn is_websocket_upgrade(headers: &HeaderMap) -> bool {
    headers
        .get("upgrade")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.eq_ignore_ascii_case("websocket"))
}

fn bad_request(message: &str) -> Response {
    PluginApiError::BadRequest(message.to_string()).into_response()
}

fn should_strip_inbound(name: &str) -> bool {
    matches!(
        name,
        "cookie" | "authorization" | "x-wick-plugin-token" | "x-wick-plugin-prefix" | "host"
    ) || HOP_BY_HOP.contains(&name)
}

fn should_strip_outbound(name: &str) -> bool {
    name == "set-cookie" || HOP_BY_HOP.contains(&name)
}

fn upstream_url(base: &str, rest_raw: &str, query: Option<&str>) -> Result<String, String> {
    let base = base.trim_end_matches('/');
    let mut url = format!("{base}/{rest_raw}");
    if let Some(query) = query {
        url.push('?');
        url.push_str(query);
    }
    Ok(url)
}

fn host_authority(base: &str) -> Result<String, String> {
    let parsed =
        reqwest::Url::parse(base).map_err(|error| format!("invalid upstream URL: {error}"))?;
    let host = parsed
        .host_str()
        .ok_or_else(|| "upstream URL has no host".to_string())?;
    let port = parsed
        .port_or_known_default()
        .ok_or_else(|| "upstream URL has no port".to_string())?;
    Ok(format!("{host}:{port}"))
}

fn rewrite_location(value: &str, prefix: &str) -> Option<String> {
    if value.starts_with('/') && !value.starts_with("//") {
        Some(format!("{prefix}{value}"))
    } else {
        None
    }
}

async fn handle_http(
    request: Request,
    path: ExtPath,
    target: ExternalProxyTarget,
) -> Result<Response, Response> {
    let (parts, body) = request.into_parts();
    let ExtPath {
        plugin_id,
        rest_raw,
        query,
    } = path;
    let ExternalProxyTarget {
        upstream_base,
        token,
        prefix,
        guard,
        ..
    } = target;
    let url = upstream_url(&upstream_base, &rest_raw, query.as_deref())
        .map_err(|message| PluginApiError::BadGateway(message).into_response())?;
    let authority = host_authority(&upstream_base)
        .map_err(|message| PluginApiError::BadGateway(message).into_response())?;
    let client = reqwest::Client::builder()
        .connect_timeout(UPSTREAM_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .build()
        .map_err(|error| PluginApiError::Internal(error.to_string()).into_response())?;
    let method = reqwest::Method::from_bytes(parts.method.as_str().as_bytes())
        .map_err(|error| PluginApiError::BadRequest(error.to_string()).into_response())?;
    let mut builder = client.request(method, url);
    builder = builder
        .header(reqwest::header::HOST, authority)
        .header("x-wick-plugin-prefix", prefix.as_str());
    if let Some(token) = token.as_deref() {
        builder = builder.header("x-wick-plugin-token", token);
    }
    for (name, value) in parts.headers.iter() {
        if should_strip_inbound(name.as_str()) {
            continue;
        }
        let header_name = reqwest::header::HeaderName::from_bytes(name.as_str().as_bytes())
            .map_err(|error| PluginApiError::BadRequest(error.to_string()).into_response())?;
        let header_value = reqwest::header::HeaderValue::from_bytes(value.as_bytes())
            .map_err(|error| PluginApiError::BadRequest(error.to_string()).into_response())?;
        builder = builder.header(header_name, header_value);
    }
    let request_body = reqwest::Body::wrap_stream(body.into_data_stream());
    let sent = tokio::time::timeout(UPSTREAM_TIMEOUT, builder.body(request_body).send()).await;
    let upstream = match sent {
        Err(_) => {
            return Err(PluginApiError::Unavailable(format!(
                "plugin '{plugin_id}' upstream timed out"
            ))
            .into_response());
        }
        Ok(Err(error)) => {
            return Err(
                PluginApiError::BadGateway(format!("plugin upstream error: {error}"))
                    .into_response(),
            );
        }
        Ok(Ok(response)) => response,
    };
    Ok(build_http_response(upstream, &prefix, guard))
}

fn build_http_response(
    upstream: reqwest::Response,
    prefix: &str,
    guard: crate::plugins::ActiveRequestGuard,
) -> Response {
    let status = upstream.status();
    let mut headers = HeaderMap::new();
    for (name, value) in upstream.headers() {
        if should_strip_outbound(name.as_str()) {
            continue;
        }
        let Some(header_name) = axum_header_name(name.as_str()) else {
            continue;
        };
        let mut header_value = value.as_bytes().to_vec();
        if name.as_str() == "location" {
            if let Ok(location) = value.to_str() {
                if let Some(rewritten) = rewrite_location(location, prefix) {
                    header_value = rewritten.into_bytes();
                }
            }
        }
        if let Ok(header_value) = HeaderValue::from_bytes(&header_value) {
            headers.append(header_name, header_value);
        }
    }
    headers.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    let stream = upstream.bytes_stream().map(move |item| {
        let _guard = &guard;
        item
    });
    let mut response = Response::new(Body::from_stream(stream));
    *response.status_mut() = status;
    *response.headers_mut() = headers;
    response
}

fn axum_header_name(name: &str) -> Option<HeaderName> {
    HeaderName::from_bytes(name.as_bytes()).ok()
}

fn ws_upstream_url(base: &str, rest_raw: &str, query: Option<&str>) -> Result<String, String> {
    let trimmed = base.trim_end_matches('/');
    let ws_base = if let Some(rest) = trimmed.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("ws://{rest}")
    } else if trimmed.starts_with("ws://") || trimmed.starts_with("wss://") {
        trimmed.to_string()
    } else {
        return Err("invalid upstream websocket URL".to_string());
    };
    upstream_url(&ws_base, rest_raw, query)
}

async fn handle_ws(
    state: AppState,
    request: Request,
    path: ExtPath,
    target: ExternalProxyTarget,
) -> Result<Response, Response> {
    let (mut parts, _body) = request.into_parts();
    let ws = WebSocketUpgrade::from_request_parts(&mut parts, &state)
        .await
        .map_err(IntoResponse::into_response)?;
    let ExtPath {
        plugin_id,
        rest_raw,
        query,
    } = path;
    let ExternalProxyTarget {
        upstream_base,
        token,
        prefix,
        max_ws_bytes,
        guard,
    } = target;
    let url = ws_upstream_url(&upstream_base, &rest_raw, query.as_deref())
        .map_err(|message| PluginApiError::BadGateway(message).into_response())?;
    let authority = host_authority(&upstream_base)
        .map_err(|message| PluginApiError::BadGateway(message).into_response())?;
    let upstream_request =
        build_ws_request(&url, &parts.headers, &authority, &prefix, token.as_deref())
            .map_err(|message| PluginApiError::BadGateway(message).into_response())?;
    let config = tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
        .max_message_size(Some(max_ws_bytes))
        .max_frame_size(Some(max_ws_bytes));
    let connected = tokio::time::timeout(
        UPSTREAM_TIMEOUT,
        tokio_tungstenite::connect_async_with_config(upstream_request, Some(config), false),
    )
    .await;
    let (upstream, upstream_response) = match connected {
        Err(_) => {
            return Err(PluginApiError::Unavailable(format!(
                "plugin '{plugin_id}' upstream timed out"
            ))
            .into_response());
        }
        Ok(Err(error)) => {
            return Err(PluginApiError::BadGateway(format!(
                "plugin upstream websocket error: {error}"
            ))
            .into_response());
        }
        Ok(Ok(pair)) => pair,
    };
    let selected = upstream_response
        .headers()
        .get("sec-websocket-protocol")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let mut ws = ws
        .max_message_size(max_ws_bytes)
        .max_frame_size(max_ws_bytes);
    if let Some(protocol) = selected {
        ws = ws.protocols([protocol]);
    }
    Ok(ws.on_upgrade(move |browser| async move {
        let _guard = guard;
        relay_ws(browser, upstream).await;
    }))
}

fn build_ws_request(
    url: &str,
    inbound: &HeaderMap,
    authority: &str,
    prefix: &str,
    token: Option<&str>,
) -> Result<tokio_tungstenite::tungstenite::handshake::client::Request, String> {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let mut request = url
        .into_client_request()
        .map_err(|error| format!("invalid upstream websocket request: {error}"))?;
    for (name, value) in inbound.iter() {
        let header = name.as_str();
        if should_strip_inbound(header) || ws_client_managed_header(header) {
            continue;
        }
        request.headers_mut().append(name.clone(), value.clone());
    }
    let host = HeaderValue::from_str(authority)
        .map_err(|error| format!("invalid upstream host header: {error}"))?;
    request.headers_mut().insert("host", host);
    let prefix_value = HeaderValue::from_str(prefix)
        .map_err(|error| format!("invalid plugin prefix header: {error}"))?;
    request
        .headers_mut()
        .insert("x-wick-plugin-prefix", prefix_value);
    if let Some(token) = token {
        let token_value = HeaderValue::from_str(token)
            .map_err(|error| format!("invalid plugin token header: {error}"))?;
        request
            .headers_mut()
            .insert("x-wick-plugin-token", token_value);
    }
    if let Some(protocol) = inbound.get("sec-websocket-protocol") {
        request
            .headers_mut()
            .insert("sec-websocket-protocol", protocol.clone());
    }
    Ok(request)
}

fn ws_client_managed_header(name: &str) -> bool {
    matches!(
        name,
        "sec-websocket-key"
            | "sec-websocket-version"
            | "sec-websocket-protocol"
            | "sec-websocket-extensions"
            | "content-length"
    )
}

async fn relay_ws(
    browser: axum::extract::ws::WebSocket,
    upstream: tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
) {
    let (mut browser_out, mut browser_in) = browser.split();
    let (mut server_out, mut server_in) = upstream.split();
    let send = async {
        while let Some(next) = browser_in.next().await {
            let message = match next {
                Ok(message) => message,
                Err(error) => {
                    tracing::warn!(%error, "plugin browser socket failed");
                    break;
                }
            };
            if server_out.send(to_upstream(message)).await.is_err() {
                break;
            }
        }
    };
    let receive = async {
        while let Some(next) = server_in.next().await {
            let message = match next {
                Ok(message) => message,
                Err(error) => {
                    tracing::warn!(%error, "plugin upstream socket failed");
                    break;
                }
            };
            if let Some(message) = to_browser(message) {
                if browser_out.send(message).await.is_err() {
                    break;
                }
            }
        }
    };
    tokio::select! {
        () = send => {}
        () = receive => {}
    }
}

fn to_upstream(message: Message) -> tokio_tungstenite::tungstenite::Message {
    use tokio_tungstenite::tungstenite::Message as UpstreamMessage;
    match message {
        Message::Text(text) => UpstreamMessage::Text(text.to_string().into()),
        Message::Binary(bytes) => UpstreamMessage::Binary(bytes),
        Message::Ping(bytes) => UpstreamMessage::Ping(bytes),
        Message::Pong(bytes) => UpstreamMessage::Pong(bytes),
        Message::Close(_) => UpstreamMessage::Close(None),
    }
}

fn to_browser(message: tokio_tungstenite::tungstenite::Message) -> Option<Message> {
    use tokio_tungstenite::tungstenite::Message as UpstreamMessage;
    match message {
        UpstreamMessage::Text(text) => Some(Message::Text(text.to_string().into())),
        UpstreamMessage::Binary(bytes) => Some(Message::Binary(bytes)),
        UpstreamMessage::Ping(bytes) => Some(Message::Ping(bytes)),
        UpstreamMessage::Pong(bytes) => Some(Message::Pong(bytes)),
        UpstreamMessage::Close(_) => Some(Message::Close(None)),
        UpstreamMessage::Frame(_) => None,
    }
}
