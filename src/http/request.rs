//! Parse one HTTP/1.1 request from a buffered reader.

use std::collections::HashMap;
use std::fmt;
use std::io::{self, BufRead, BufReader};
use std::net::TcpStream;

pub(crate) const MAX_HEADER_SIZE: usize = 64 * 1024;
pub(crate) const MAX_HEADERS: usize = 100;
pub(crate) const MAX_BODY_SIZE: usize = 10 * 1024 * 1024;
pub(crate) const MAX_URI_LEN: usize = 8192;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Head,
    Put,
    Delete,
    Options,
    Patch,
}

impl Method {
    pub fn parse(s: &str) -> Option<Method> {
        match s {
            "GET" => Some(Method::Get),
            "POST" => Some(Method::Post),
            "HEAD" => Some(Method::Head),
            "PUT" => Some(Method::Put),
            "DELETE" => Some(Method::Delete),
            "OPTIONS" => Some(Method::Options),
            "PATCH" => Some(Method::Patch),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Head => "HEAD",
            Method::Put => "PUT",
            Method::Delete => "DELETE",
            Method::Options => "OPTIONS",
            Method::Patch => "PATCH",
        }
    }
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone)]
pub struct Request {
    pub method: Method,
    pub path: String,
    pub query: String,
    pub version: String,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub message: String,
    pub status: u16,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for Error {}

fn err(message: impl Into<String>, status: u16) -> Error {
    Error {
        message: message.into(),
        status,
    }
}

impl Request {
    pub fn from_stream(stream: &TcpStream) -> Result<Request, Error> {
        let mut reader = BufReader::new(stream);
        Self::from_reader(&mut reader)
    }

    pub fn from_reader<R: BufRead>(reader: &mut R) -> Result<Request, Error> {
        let mut scratch = Vec::with_capacity(512);
        Self::from_reader_buf(reader, &mut scratch)?.ok_or_else(|| err("empty request", 400))
    }

    /// `Ok(None)` means the peer closed before sending a request.
    pub(crate) fn from_reader_buf<R: BufRead>(
        reader: &mut R,
        scratch: &mut Vec<u8>,
    ) -> Result<Option<Request>, Error> {
        if !read_headers(reader, scratch, MAX_HEADER_SIZE)? {
            return Ok(None);
        }

        let line_end = find_line_end(scratch).ok_or_else(|| err("empty request", 400))?;
        let request_line = &scratch[..line_end];
        let rest = skip_eol(&scratch[line_end..]);

        let (method, target, version) = parse_request_line(request_line)?;
        let (path, query) = split_target(target)?;
        let headers = parse_headers(rest)?;

        if let Some(te) = headers.get("transfer-encoding") {
            if !te.eq_ignore_ascii_case("identity") {
                return Err(err(
                    "transfer encodings other than identity are not supported",
                    501,
                ));
            }
        }

        let body = read_body(reader, &headers)?;
        Ok(Some(Request {
            method,
            path,
            query,
            version,
            headers,
            body,
        }))
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(|s| s.as_str())
    }

    /// First value for `name` in the query string (`a=1&b=2`).
    pub fn query_param(&self, name: &str) -> Option<String> {
        if self.query.is_empty() || name.is_empty() {
            return None;
        }
        for pair in self.query.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (k, v) = match pair.split_once('=') {
                Some((k, v)) => (k, v),
                None => (pair, ""),
            };
            if percent_decode_to_string(k).as_deref() == Some(name) {
                return percent_decode_to_string(v);
            }
        }
        None
    }

    /// Value of a cookie from the `Cookie` header.
    pub fn cookie(&self, name: &str) -> Option<&str> {
        let header = self.header("cookie")?;
        for part in header.split(';') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            let (k, v) = match part.split_once('=') {
                Some((k, v)) => (k.trim(), v.trim()),
                None => continue,
            };
            if k == name {
                return Some(v);
            }
        }
        None
    }

    pub fn keep_alive(&self) -> bool {
        match self.header("connection") {
            Some(v) if v.eq_ignore_ascii_case("close") => false,
            Some(v) if v.eq_ignore_ascii_case("keep-alive") => true,
            _ => self.version == "HTTP/1.1",
        }
    }
}

/// Read until the blank line that ends the header block.
/// `Ok(false)` means the peer closed before sending any bytes.
fn read_headers<R: BufRead>(reader: &mut R, buf: &mut Vec<u8>, max: usize) -> Result<bool, Error> {
    buf.clear();
    loop {
        let n = reader
            .read_until(b'\n', buf)
            .map_err(|e| err(format!("read error: {}", e), 400))?;
        if n == 0 {
            return if buf.is_empty() {
                Ok(false)
            } else {
                Err(err("unexpected eof", 400))
            };
        }
        if buf.len() > max {
            return Err(err("headers too large", 431));
        }
        if buf.ends_with(b"\r\n\r\n") || buf.ends_with(b"\n\n") {
            return Ok(true);
        }
    }
}

fn find_line_end(buf: &[u8]) -> Option<usize> {
    buf.iter().position(|&b| b == b'\n' || b == b'\r')
}

fn skip_eol(buf: &[u8]) -> &[u8] {
    if buf.starts_with(b"\r\n") {
        &buf[2..]
    } else if buf.starts_with(b"\n") || buf.starts_with(b"\r") {
        &buf[1..]
    } else {
        buf
    }
}

fn parse_headers(mut cursor: &[u8]) -> Result<HashMap<String, String>, Error> {
    let mut headers = HashMap::new();
    loop {
        if cursor.is_empty() || cursor == b"\r\n" || cursor == b"\n" {
            break;
        }
        let eol = find_line_end(cursor).ok_or_else(|| err("malformed header", 400))?;
        let line = &cursor[..eol];
        if line.is_empty() {
            break;
        }
        if headers.len() >= MAX_HEADERS {
            return Err(err("too many headers", 431));
        }
        let (name, value) = parse_header(line)?;
        headers.insert(name, value);
        cursor = skip_eol(&cursor[eol..]);
    }
    Ok(headers)
}

fn parse_request_line(line: &[u8]) -> Result<(Method, &str, String), Error> {
    let mut it = line.split(|&b| b == b' ').filter(|p| !p.is_empty());
    let method_b = it.next().ok_or_else(|| err("missing method", 400))?;
    let target_b = it
        .next()
        .ok_or_else(|| err("missing request target", 400))?;
    let version_b = it.next().ok_or_else(|| err("missing HTTP version", 400))?;
    if it.next().is_some() {
        return Err(err("malformed request line", 400));
    }
    if !version_b.starts_with(b"HTTP/") {
        return Err(err("invalid HTTP version", 400));
    }
    let method_s = std::str::from_utf8(method_b).unwrap_or("");
    let method = Method::parse(method_s)
        .ok_or_else(|| err(format!("unsupported method: {}", method_s), 405))?;
    if target_b.len() > MAX_URI_LEN {
        return Err(err("URI too long", 414));
    }
    if target_b.iter().any(|&b| b < 0x20 || b == 0x7f) {
        return Err(err("invalid characters in URI", 400));
    }
    let target =
        std::str::from_utf8(target_b).map_err(|_| err("invalid characters in URI", 400))?;
    let version = std::str::from_utf8(version_b).map_err(|_| err("invalid HTTP version", 400))?;
    Ok((method, target, version.to_string()))
}

fn split_target(target: &str) -> Result<(String, String), Error> {
    if target.starts_with('*') {
        return Ok((target.to_string(), String::new()));
    }
    let path_and_query = if let Some(rest) = target.strip_prefix("http://") {
        rest.find('/').map(|i| &rest[i..]).unwrap_or("/")
    } else if let Some(rest) = target.strip_prefix("https://") {
        rest.find('/').map(|i| &rest[i..]).unwrap_or("/")
    } else {
        target
    };

    if let Some(q) = path_and_query.find('?') {
        Ok((
            path_and_query[..q].to_string(),
            path_and_query[q + 1..].to_string(),
        ))
    } else {
        Ok((path_and_query.to_string(), String::new()))
    }
}

fn parse_header(line: &[u8]) -> Result<(String, String), Error> {
    let colon = line
        .iter()
        .position(|&b| b == b':')
        .ok_or_else(|| err("malformed header", 400))?;
    let name = trim_ascii(&line[..colon]);
    let value = trim_ascii(&line[colon + 1..]);
    if name.is_empty()
        || name
            .iter()
            .any(|&b| !(b.is_ascii_alphanumeric() || b == b'-'))
    {
        return Err(err("invalid header name", 400));
    }
    let name = std::str::from_utf8(name).map_err(|_| err("invalid header name", 400))?;
    let value = std::str::from_utf8(value).map_err(|_| err("malformed header", 400))?;
    Ok((name.to_ascii_lowercase(), value.to_string()))
}

fn trim_ascii(s: &[u8]) -> &[u8] {
    let mut start = 0;
    let mut end = s.len();
    while start < end && s[start].is_ascii_whitespace() {
        start += 1;
    }
    while end > start && s[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    &s[start..end]
}

fn percent_decode_to_string(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let h = from_hex(bytes[i + 1])?;
                let l = from_hex(bytes[i + 2])?;
                out.push((h << 4) | l);
                i += 3;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

fn from_hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn read_body<R: BufRead>(
    reader: &mut R,
    headers: &HashMap<String, String>,
) -> Result<Vec<u8>, Error> {
    let len = match headers.get("content-length") {
        Some(v) => v
            .parse::<usize>()
            .map_err(|_| err("invalid Content-Length", 400))?,
        None => return Ok(Vec::new()),
    };
    if len > MAX_BODY_SIZE {
        return Err(err("body too large", 413));
    }
    if len == 0 {
        return Ok(Vec::new());
    }
    let mut body = vec![0u8; len];
    io::Read::read_exact(reader, &mut body)
        .map_err(|e| err(format!("failed to read body: {}", e), 400))?;
    Ok(body)
}
