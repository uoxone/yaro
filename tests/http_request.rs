//! Request mapping tests against the live `hyper` server.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use yaro::http::{Handler, Method, Request, Response, Server};

fn free_addr() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    format!("127.0.0.1:{}", port)
}

fn wait_for(addr: &str) {
    for _ in 0..50 {
        if TcpStream::connect(addr).is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("server did not start");
}

fn spawn(
    handler: Handler,
) -> (
    String,
    Arc<Server>,
    thread::JoinHandle<Result<(), std::io::Error>>,
) {
    let addr = free_addr();
    let server = Arc::new(Server::new(addr.clone(), handler));
    let handle = server.spawn();
    wait_for(&addr);
    (addr, server, handle)
}

fn exchange(addr: &str, raw: &[u8]) -> String {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream.write_all(raw).unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).unwrap();
    String::from_utf8_lossy(&buf).into_owned()
}

fn stop(server: &Server, handle: thread::JoinHandle<Result<(), std::io::Error>>) {
    server.stop();
    let _ = handle.join();
}

fn echo_handler() -> Handler {
    Arc::new(|req: Request| {
        Response::text(
            200,
            format!(
                "{} {}?{} host={} body={}",
                req.method,
                req.path,
                req.query,
                req.header("host").unwrap_or(""),
                String::from_utf8_lossy(&req.body)
            ),
        )
    })
}

#[test]
fn parse_get_request() {
    let (addr, server, handle) = spawn(echo_handler());
    let res = exchange(
        &addr,
        b"GET /hello?x=1 HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
    );
    assert!(res.contains("200 OK"), "{res}");
    assert!(res.contains("GET /hello?x=1 host=localhost"), "{res}");
    stop(&server, handle);
}

#[test]
fn parse_post_with_body() {
    let (addr, server, handle) = spawn(echo_handler());
    let res = exchange(
        &addr,
        b"POST /api HTTP/1.1\r\nHost: localhost\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello",
    );
    assert!(
        res.contains("POST /api? host=localhost body=hello"),
        "{res}"
    );
    stop(&server, handle);
}

#[test]
fn reject_malformed_request_line() {
    let (addr, server, handle) = spawn(echo_handler());
    let res = exchange(&addr, b"NOTAVALIDREQUEST\r\n\r\n");
    assert!(res.contains("400") || res.is_empty(), "{res}");
    stop(&server, handle);
}

#[test]
fn reject_bad_method() {
    let (addr, server, handle) = spawn(echo_handler());
    let res = exchange(
        &addr,
        b"TRACE / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert!(res.contains("405"), "{res}");
    stop(&server, handle);
}

#[test]
fn reject_control_chars_in_uri() {
    let (addr, server, handle) = spawn(echo_handler());
    let res = exchange(
        &addr,
        b"GET /bad\x00path HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert!(res.contains("400"), "{res}");
    stop(&server, handle);
}

#[test]
fn keep_alive_two_requests_on_one_socket() {
    let (addr, server, handle) = spawn(echo_handler());
    let res = exchange(
        &addr,
        concat!(
            "GET /a HTTP/1.1\r\nHost: x\r\n\r\n",
            "GET /b HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
        )
        .as_bytes(),
    );
    assert!(res.contains("GET /a?"), "{res}");
    assert!(res.contains("GET /b?"), "{res}");
    stop(&server, handle);
}

#[test]
fn post_body_then_next_request() {
    let (addr, server, handle) = spawn(echo_handler());
    let res = exchange(
        &addr,
        concat!(
            "POST /api HTTP/1.1\r\nHost: x\r\nContent-Length: 4\r\n\r\n",
            "data",
            "GET /next HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
        )
        .as_bytes(),
    );
    assert!(res.contains("body=data"), "{res}");
    assert!(res.contains("GET /next?"), "{res}");
    stop(&server, handle);
}

#[test]
fn http11_keep_alive_default() {
    let mut headers = HashMap::new();
    let req = Request {
        method: Method::Get,
        path: "/".into(),
        query: String::new(),
        version: "HTTP/1.1".into(),
        headers: headers.clone(),
        body: Vec::new(),
    };
    assert!(req.keep_alive());

    headers.insert("connection".into(), "close".into());
    let req = Request {
        method: Method::Get,
        path: "/".into(),
        query: String::new(),
        version: "HTTP/1.1".into(),
        headers,
        body: Vec::new(),
    };
    assert!(!req.keep_alive());

    let req = Request {
        method: Method::Get,
        path: "/".into(),
        query: String::new(),
        version: "HTTP/1.0".into(),
        headers: HashMap::new(),
        body: Vec::new(),
    };
    assert!(!req.keep_alive());
}

#[test]
fn chunked_body_is_decoded() {
    let (addr, server, handle) = spawn(echo_handler());
    let res = exchange(
        &addr,
        b"POST / HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n5\r\nhello\r\n0\r\n\r\n",
    );
    assert!(res.contains("body=hello"), "{res}");
    stop(&server, handle);
}

#[test]
fn parse_split_tcp_writes() {
    let (addr, server, handle) = spawn(echo_handler());
    let mut stream = TcpStream::connect(&addr).unwrap();
    stream.write_all(b"GET /split HTTP/1.1\r\n").unwrap();
    stream
        .write_all(b"Host: localhost\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).unwrap();
    let res = String::from_utf8_lossy(&buf);
    assert!(res.contains("GET /split? host=localhost"), "{res}");
    stop(&server, handle);
}

#[test]
fn reject_truncated_headers() {
    let (addr, server, handle) = spawn(echo_handler());
    let mut stream = TcpStream::connect(&addr).unwrap();
    stream
        .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\n")
        .unwrap();
    stream.shutdown(std::net::Shutdown::Write).unwrap();
    let mut buf = Vec::new();
    let _ = stream.read_to_end(&mut buf);
    let res = String::from_utf8_lossy(&buf);
    assert!(res.contains("400") || res.is_empty(), "{res}");
    stop(&server, handle);
}

#[test]
fn reject_headers_over_64kib() {
    let (addr, server, handle) = spawn(echo_handler());
    let mut raw = String::from("GET / HTTP/1.1\r\nHost: x\r\nX-Big: ");
    raw.push_str(&"a".repeat(70 * 1024));
    raw.push_str("\r\nConnection: close\r\n\r\n");
    let res = exchange(&addr, raw.as_bytes());
    assert!(
        res.contains("431") || res.contains("400") || res.is_empty(),
        "{res}"
    );
    stop(&server, handle);
}
