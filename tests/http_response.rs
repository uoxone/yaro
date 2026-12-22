//! HTTP response serialization tests.

use yaro::http::Response;

#[test]
fn serialize_text_response() {
    let res = Response::text(200, "hello");
    let mut buf = Vec::new();
    res.write_to(&mut buf).unwrap();
    let s = String::from_utf8(buf).unwrap();
    assert!(s.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(s.contains("Content-Type: text/plain; charset=utf-8\r\n"));
    assert!(s.contains("Content-Length: 5\r\n"));
    assert!(s.contains("Server: Yaro\r\n"));
    assert!(s.ends_with("\r\n\r\nhello"));
}

#[test]
fn not_found_status() {
    let res = Response::not_found();
    assert_eq!(res.status, 404);
    let body = String::from_utf8_lossy(&res.body);
    assert!(body.contains("404"));
    assert!(body.contains("Yaro"));
}

#[test]
fn forbidden_and_internal_error_pages() {
    let forbidden = Response::forbidden();
    assert_eq!(forbidden.status, 403);
    assert!(String::from_utf8_lossy(&forbidden.body).contains("403"));

    let err = Response::internal_error();
    assert_eq!(err.status, 500);
    assert!(String::from_utf8_lossy(&err.body).contains("500"));
}
