//! Integration tests for HTTP routing, views, and static files.

use yaro::App;
use yaro::http::{Request, Response, Server};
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
    panic!("server at {} did not start", addr);
}

fn http_get(addr: &str, path: &str) -> String {
    let mut stream = TcpStream::connect(addr).unwrap();
    let req = format!(
        "GET {} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        path
    );
    stream.write_all(req.as_bytes()).unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).unwrap();
    String::from_utf8_lossy(&buf).into_owned()
}

#[test]
fn demo_project_home_static_and_404() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/demo");
    let app = App::load(&root).unwrap();

    // Override listen via a dedicated server wrapping App::handle
    let port = free_port();
    let addr = format!("127.0.0.1:{}", port);
    let app_clone = Arc::clone(&app);
    let handler = Arc::new(move |req: Request| -> Response { app_clone.handle(req) });
    let server = Arc::new(Server::new(addr.clone(), handler));
    let handle = server.spawn();
    wait_for(&addr);

    let home = http_get(&addr, "/");
    assert!(home.contains("200 OK"));
    assert!(
        home.to_ascii_lowercase()
            .contains("content-type: text/html; charset=utf-8")
    );
    assert!(home.contains("<title>Yaro</title>"));
    assert!(home.contains("<h1>"));
    assert!(!home.contains('Ø'));

    let css = http_get(&addr, "/public/css/style.css");
    assert!(css.contains("200 OK"));
    assert!(css.contains("font-family"));

    let missing = http_get(&addr, "/nope");
    assert!(missing.contains("404 Not Found"));

    let trav = http_get(&addr, "/public/../config.yml");
    assert!(trav.contains("403") || trav.contains("400") || trav.contains("404"));

    server.stop();
    let _ = handle.join();
}

#[test]
fn post_reaches_handler() {
    let port = free_port();
    let addr = format!("127.0.0.1:{}", port);

    let handler = Arc::new(|req: Request| -> Response {
        Response::text(
            200,
            format!("{}:{}", req.method, String::from_utf8_lossy(&req.body)),
        )
    });
    let server = Arc::new(Server::new(addr.clone(), handler));
    let handle = server.spawn();
    wait_for(&addr);

    let mut stream = TcpStream::connect(&addr).unwrap();
    stream
        .write_all(
            b"POST / HTTP/1.1\r\nHost: localhost\r\nContent-Length: 4\r\nConnection: close\r\n\r\ndata",
        )
        .unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).unwrap();
    let body = String::from_utf8_lossy(&buf);
    assert!(body.contains("200 OK"));
    assert!(body.contains("POST:data"));

    server.stop();
    let _ = handle.join();
}
