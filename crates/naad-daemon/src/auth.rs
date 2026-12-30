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
