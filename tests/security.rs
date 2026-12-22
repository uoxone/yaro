//! Security tests: path traversal, malformed HTTP, header limits.

use yaro::App;
use yaro::http::{Request, Server};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn wait_for(addr: &str) {
    for _ in 0..100 {
        if TcpStream::connect(addr).is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("server did not start");
}

fn raw_exchange(addr: &str, raw: &[u8]) -> String {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream.write_all(raw).unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).unwrap();
    String::from_utf8_lossy(&buf).into_owned()
}

fn spawn_demo() -> (
    String,
    Arc<Server>,
    thread::JoinHandle<Result<(), std::io::Error>>,
) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/demo");
    let app = App::load(&root).unwrap();
    let port = free_port();
    let addr = format!("127.0.0.1:{}", port);
    let app_c = Arc::clone(&app);
    let handler = Arc::new(move |req: Request| app_c.handle(req));
    let server = Arc::new(Server::new(addr.clone(), handler));
    let handle = server.spawn();
    wait_for(&addr);
    (addr, server, handle)
}

#[test]
fn rejects_static_path_traversal() {
    let (addr, server, handle) = spawn_demo();

    for path in [
        "/public/../config.yml",
        "/public/../../Cargo.toml",
        "/public/%2e%2e/config.yml",
        "/public/%2e%2e/%2e%2e/Cargo.toml",
        "/public/css/../../config.yml",
    ] {
        let res = raw_exchange(
            &addr,
            format!(
                "GET {} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
                path
            )
            .as_bytes(),
        );
        assert!(
            res.contains("403") || res.contains("400") || res.contains("404"),
            "expected deny for {}, got: {}",
            path,
            &res[..res.len().min(200)]
        );
        assert!(
            !res.contains("host:"),
            "must not leak config.yml contents for {}",
            path
        );
    }

    server.stop();
    let _ = handle.join();
}

#[test]
fn rejects_malformed_and_oversized_requests() {
    let (addr, server, handle) = spawn_demo();

    let bad_line = raw_exchange(&addr, b"GARBAGE\r\n\r\n");
    assert!(bad_line.contains("400"));

    let null_uri = raw_exchange(
        &addr,
        b"GET /x\x00y HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert!(null_uri.contains("400"));

    let mut huge = String::from("GET / HTTP/1.1\r\nHost: x\r\n");
    for i in 0..120 {
        huge.push_str(&format!("X-H{}: v\r\n", i));
    }
    huge.push_str("\r\n");
    let many_headers = raw_exchange(&addr, huge.as_bytes());
    assert!(many_headers.contains("431") || many_headers.contains("400"));

    server.stop();
    let _ = handle.join();
}

#[test]
fn response_includes_server_header_not_stack_trace() {
    let (addr, server, handle) = spawn_demo();
    let res = raw_exchange(
        &addr,
        b"GET /no-such HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert!(res.contains("404"));
    assert!(res.to_ascii_lowercase().contains("server: yaro"));
    assert!(!res.to_lowercase().contains("panic"));
    assert!(!res.contains("unwrap"));
    server.stop();
    let _ = handle.join();
}

#[test]
fn unsupported_method_is_405() {
    let (addr, server, handle) = spawn_demo();
    // TRACE is rejected at parse time as unsupported method
    let res = raw_exchange(
        &addr,
        b"TRACE / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert!(res.contains("405"));
    server.stop();
    let _ = handle.join();
}
