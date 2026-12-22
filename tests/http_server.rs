//! HTTP server accept/serve tests.

use yaro::http::{Handler, Response, Server};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

fn free_addr() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    format!("127.0.0.1:{}", port)
}

#[test]
fn serve_get_and_stop() {
    let addr = free_addr();
    let handler: Handler =
        Arc::new(|req| Response::text(200, format!("{} {}", req.method, req.path)));
    let server = Arc::new(Server::new(addr.clone(), handler));
    let handle = server.spawn();

    let mut connected = false;
    for _ in 0..50 {
        if TcpStream::connect(&addr).is_ok() {
            connected = true;
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert!(connected, "server did not start");

    let mut stream = TcpStream::connect(&addr).unwrap();
    stream
        .write_all(b"GET /ping HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).unwrap();
    let body = String::from_utf8_lossy(&buf);
    assert!(body.contains("200 OK"));
    assert!(body.contains("GET /ping"));

    server.stop();
    let _ = handle.join();
}

#[test]
fn http11_keep_alive_two_requests() {
    let addr = free_addr();
    let handler: Handler = Arc::new(|req| Response::text(200, req.path.clone()));
    let server = Arc::new(Server::new(addr.clone(), handler));
    let handle = server.spawn();

    for _ in 0..50 {
        if TcpStream::connect(&addr).is_ok() {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }

    let mut stream = TcpStream::connect(&addr).unwrap();
    stream
        .write_all(
            b"GET /one HTTP/1.1\r\nHost: localhost\r\n\r\nGET /two HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).unwrap();
    let body = String::from_utf8_lossy(&buf);
    assert!(body.contains("/one"), "first response missing: {}", body);
    assert!(body.contains("/two"), "second response missing: {}", body);
    assert!(body.contains("keep-alive") || body.matches("HTTP/1.1 200 OK").count() == 2);

    server.stop();
    let _ = handle.join();
}

#[test]
fn chunked_post_body_reaches_handler() {
    let addr = free_addr();
    let handler: Handler = Arc::new(|req| Response::text(200, String::from_utf8_lossy(&req.body)));
    let server = Arc::new(Server::new(addr.clone(), handler));
    let handle = server.spawn();

    for _ in 0..50 {
        if TcpStream::connect(&addr).is_ok() {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }

    let mut stream = TcpStream::connect(&addr).unwrap();
    stream
        .write_all(
            b"POST / HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n5\r\nhello\r\n0\r\n\r\n",
        )
        .unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).unwrap();
    let body = String::from_utf8_lossy(&buf);
    assert!(body.contains("200 OK"), "chunked response: {}", body);
    assert!(body.contains("hello"), "chunked body missing: {}", body);

    server.stop();
    let _ = handle.join();
}
