//! HTTP request parsing tests.

use yaro::http::{Method, Request};
use std::io::{BufReader, Cursor, Read};

struct OneByte<'a> {
    data: &'a [u8],
}

impl Read for OneByte<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.data.is_empty() || buf.is_empty() {
            return Ok(0);
        }
        buf[0] = self.data[0];
        self.data = &self.data[1..];
        Ok(1)
    }
}

fn parse(raw: &str) -> Result<Request, yaro::http::RequestError> {
    let mut cursor = Cursor::new(raw.as_bytes());
    Request::from_reader(&mut cursor)
}

#[test]
fn parse_get_request() {
    let req = parse("GET /hello?x=1 HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
    assert_eq!(req.method, Method::Get);
    assert_eq!(req.path, "/hello");
    assert_eq!(req.query, "x=1");
    assert_eq!(req.header("host"), Some("localhost"));
}

#[test]
fn parse_post_with_body() {
    let raw = "POST /api HTTP/1.1\r\nHost: localhost\r\nContent-Length: 5\r\n\r\nhello";
    let req = parse(raw).unwrap();
    assert_eq!(req.method, Method::Post);
    assert_eq!(req.body, b"hello");
}

#[test]
fn reject_malformed_request_line() {
    let err = parse("NOTAVALIDREQUEST\r\n\r\n").unwrap_err();
    assert_eq!(err.status, 400);
}

#[test]
fn reject_bad_method() {
    let err = parse("TRACE / HTTP/1.1\r\nHost: x\r\n\r\n").unwrap_err();
    assert_eq!(err.status, 405);
}

#[test]
fn reject_control_chars_in_uri() {
    let err = parse("GET /bad\x00path HTTP/1.1\r\nHost: x\r\n\r\n").unwrap_err();
    assert_eq!(err.status, 400);
}

#[test]
fn parse_does_not_consume_next_request() {
    let raw = concat!(
        "GET /a HTTP/1.1\r\nHost: x\r\n\r\n",
        "GET /b HTTP/1.1\r\nHost: x\r\n\r\n",
    );
    let mut cursor = Cursor::new(raw.as_bytes());
    let a = Request::from_reader(&mut cursor).unwrap();
    let b = Request::from_reader(&mut cursor).unwrap();
    assert_eq!(a.path, "/a");
    assert_eq!(b.path, "/b");
}

#[test]
fn post_body_then_next_request() {
    let raw = concat!(
        "POST /api HTTP/1.1\r\nHost: x\r\nContent-Length: 4\r\n\r\n",
        "data",
        "GET /next HTTP/1.1\r\nHost: x\r\n\r\n",
    );
    let mut cursor = Cursor::new(raw.as_bytes());
    let post = Request::from_reader(&mut cursor).unwrap();
    let get = Request::from_reader(&mut cursor).unwrap();
    assert_eq!(post.body, b"data");
    assert_eq!(get.path, "/next");
}

#[test]
fn http11_keep_alive_default() {
    let req = parse("GET / HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
    assert!(req.keep_alive());
    let req = parse("GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").unwrap();
    assert!(!req.keep_alive());
    let req = parse("GET / HTTP/1.0\r\nHost: x\r\n\r\n").unwrap();
    assert!(!req.keep_alive());
}

#[test]
fn reject_chunked_transfer_encoding() {
    let err =
        parse("POST / HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n").unwrap_err();
    assert_eq!(err.status, 501);
}

#[test]
fn parse_across_one_byte_reads() {
    let raw = b"GET /split HTTP/1.1\r\nHost: localhost\r\n\r\n";
    let mut reader = BufReader::new(OneByte { data: raw });
    let req = Request::from_reader(&mut reader).unwrap();
    assert_eq!(req.path, "/split");
    assert_eq!(req.header("host"), Some("localhost"));
}

#[test]
fn parse_lf_only_headers() {
    let req = parse("GET /lf HTTP/1.1\nHost: localhost\n\n").unwrap();
    assert_eq!(req.path, "/lf");
    assert_eq!(req.header("host"), Some("localhost"));
}

#[test]
fn reject_truncated_headers() {
    let err = parse("GET / HTTP/1.1\r\nHost: localhost\r\n").unwrap_err();
    assert_eq!(err.status, 400);
}

#[test]
fn reject_headers_over_64kib() {
    let mut raw = String::from("GET / HTTP/1.1\r\nHost: x\r\nX-Big: ");
    raw.push_str(&"a".repeat(70 * 1024));
    raw.push_str("\r\n\r\n");
    let err = parse(&raw).unwrap_err();
    assert_eq!(err.status, 431);
}
