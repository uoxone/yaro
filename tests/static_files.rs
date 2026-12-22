//! Static file serving tests.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use yaro::static_files::{mime_from_path, StaticServer};

fn fixture() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("yaro_static_{}", nanos));
    fs::create_dir_all(dir.join("css")).unwrap();
    fs::write(dir.join("css/app.css"), "body{}").unwrap();
    fs::write(dir.join("ok.txt"), "hello").unwrap();
    dir
}

#[test]
fn serve_css_with_mime() {
    let dir = fixture();
    let server = StaticServer::new(&dir, "/public/");
    let res = server.serve("/public/css/app.css").unwrap();
    assert_eq!(res.status, 200);
    assert_eq!(res.body, b"body{}");
    let ct = res
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("Content-Type"))
        .unwrap();
    assert!(ct.1.starts_with("text/css"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn block_traversal() {
    let dir = fixture();
    let server = StaticServer::new(&dir, "/public/");
    let err = server.serve("/public/../ok.txt").unwrap_err();
    assert!(err.status == 403 || err.status == 400);
    let err2 = server.serve("/public/%2e%2e/ok.txt").unwrap_err();
    assert_eq!(err2.status, 403);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn missing_file_404() {
    let dir = fixture();
    let server = StaticServer::new(&dir, "/public/");
    let err = server.serve("/public/nope.js").unwrap_err();
    assert_eq!(err.status, 404);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn mime_detection() {
    assert!(mime_from_path(Path::new("a.js")).contains("javascript"));
    assert!(mime_from_path(Path::new("a.PNG")).contains("png"));
    assert_eq!(mime_from_path(Path::new("a.bin")), "application/octet-stream");
}
