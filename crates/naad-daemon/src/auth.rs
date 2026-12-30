use axum::http::{header, HeaderMap};

pub fn token_matches(expected: &str, headers: &HeaderMap) -> bool {
    if let Some(value) = headers.get("x-naad-token") {
        if value.to_str().ok() == Some(expected) {
            return true;
        }
    }
    if let Some(value) = headers.get(header::AUTHORIZATION) {
        if let Ok(s) = value.to_str() {
            if let Some(token) = s.strip_prefix("Bearer ") {
                if token == expected {
                    return true;
                }
            }
        }
    }
    false
}

/// True when the HTTP Host is a loopback address (mitigates DNS rebinding against setup bootstrap).
pub fn is_loopback_host(headers: &HeaderMap) -> bool {
    let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let host_lower = host.to_ascii_lowercase();
    host_lower.starts_with("127.0.0.1:")
        || host_lower.starts_with("localhost:")
        || host_lower.starts_with("[::1]:")
}
