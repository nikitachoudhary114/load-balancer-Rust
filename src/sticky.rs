use crate::backend::SharedBackend;

pub const STICKY_COOKIE_PREFIX: &str = "LB_SESSION=";

pub fn extract_sticky_backend(cookie_header: Option<&str>, cookie_name: &str) -> Option<String> {
    let header = cookie_header?;
    let prefix = format!("{cookie_name}=");
    for part in header.split(';') {
        let trimmed = part.trim();
        if let Some(value) = trimmed.strip_prefix(&prefix) {
            return Some(value.to_string());
        }
    }
    None
}

pub fn build_set_cookie(backend: &SharedBackend, cookie_name: &str) -> String {
    format!(
        "{cookie_name}={}; Path=/; HttpOnly; SameSite=Lax",
        backend.id
    )
}

pub fn append_sticky_cookie(
    response_headers: &mut http::HeaderMap,
    backend: &SharedBackend,
    cookie_name: &str,
) {
    let cookie = build_set_cookie(backend, cookie_name);
    if let Ok(val) = http::HeaderValue::from_str(&cookie) {
        response_headers.append(http::header::SET_COOKIE, val);
    }
}
