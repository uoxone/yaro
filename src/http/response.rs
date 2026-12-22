//! HTTP response: status, headers, and body.

use std::fmt;

#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn new(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    pub fn text(status: u16, body: impl Into<String>) -> Self {
        let body = body.into().into_bytes();
        let mut res = Self::new(status);
        res.headers
            .push(("Content-Type".into(), "text/plain; charset=utf-8".into()));
        res.headers
            .push(("Content-Length".into(), body.len().to_string()));
        res.body = body;
        res
    }

    pub fn html(status: u16, body: impl Into<String>) -> Self {
        let body = body.into().into_bytes();
        let mut res = Self::new(status);
        res.headers
            .push(("Content-Type".into(), "text/html; charset=utf-8".into()));
        res.headers
            .push(("Content-Length".into(), body.len().to_string()));
        res.body = body;
        res
    }

    pub fn bytes(status: u16, content_type: &str, body: Vec<u8>) -> Self {
        let mut res = Self::new(status);
        res.headers
            .push(("Content-Type".into(), content_type.to_string()));
        res.headers
            .push(("Content-Length".into(), body.len().to_string()));
        res.body = body;
        res
    }

    pub fn not_found() -> Self {
        super::error_page::html(404)
    }

    pub fn forbidden() -> Self {
        super::error_page::html(403)
    }

    pub fn internal_error() -> Self {
        super::error_page::html(500)
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    pub fn set_connection(&mut self, keep_alive: bool) {
        self.headers
            .retain(|(k, _)| !k.eq_ignore_ascii_case("Connection"));
        self.headers.push((
            "Connection".into(),
            if keep_alive {
                "keep-alive".into()
            } else {
                "close".into()
            },
        ));
    }
}

impl fmt::Display for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.status, reason_phrase(self.status))
    }
}

pub(crate) fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        414 => "URI Too Long",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        _ => "OK",
    }
}
