//! HTTP response builder tests.

use yaro::http::Response;

#[test]
fn text_response_fields() {
    let res = Response::text(200, "hello");
    assert_eq!(res.status, 200);
    assert_eq!(res.body, b"hello");
    assert!(
        res.headers
            .iter()
            .any(|(k, v)| k == "Content-Type" && v == "text/plain; charset=utf-8")
    );
    assert!(
        res.headers
            .iter()
            .any(|(k, v)| k == "Content-Length" && v == "5")
    );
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
