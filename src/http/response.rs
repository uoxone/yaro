//! HTTP response builder and serializer.

use std::fmt;
use std::io::{self, Write};

#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub reason: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn new(status: u16) -> Self {
        Self {
            status,
            reason: reason_phrase(status).to_string(),
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    pub fn ok() -> Self {
        Self::new(200)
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
        let name = name.into();
        // Replace existing Content-Length / type if set via helpers later
        self.headers.push((name, value.into()));
        self
    }

    pub fn set_body(&mut self, body: Vec<u8>) {
        self.headers
            .retain(|(k, _)| !k.eq_ignore_ascii_case("Content-Length"));
        self.headers
            .push(("Content-Length".into(), body.len().to_string()));
        self.body = body;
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

    pub fn write_to<W: Write>(&self, writer: &mut W) -> io::Result<()> {
        write!(writer, "HTTP/1.1 {} {}\r\n", self.status, self.reason)?;
        let mut has_connection = false;
        let mut has_server = false;
        let mut has_content_length = false;
        for (k, v) in &self.headers {
            if k.eq_ignore_ascii_case("Connection") {
                has_connection = true;
            }
            if k.eq_ignore_ascii_case("Server") {
                has_server = true;
            }
            if k.eq_ignore_ascii_case("Content-Length") {
                has_content_length = true;
            }
            write!(writer, "{}: {}\r\n", k, v)?;
        }
        if !has_content_length {
            write!(writer, "Content-Length: {}\r\n", self.body.len())?;
        }
        if !has_server {
            write!(writer, "Server: Yaro\r\n")?;
        }
        if !has_connection {
            write!(writer, "Connection: close\r\n")?;
        }
        write!(writer, "\r\n")?;
        writer.write_all(&self.body)?;
        writer.flush()?;
        Ok(())
    }
}

impl fmt::Display for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.status, self.reason)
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
