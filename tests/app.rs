//! App request handling tests.

use std::collections::HashMap;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};
use yaro::http::{Method, Request};
use yaro::App;

fn demo_project() -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("yaro_app_{}", nanos));
    fs::create_dir_all(root.join("template")).unwrap();
    fs::create_dir_all(root.join("public/css")).unwrap();
    fs::write(
        root.join("config.yml"),
        r#"
server:
  host: "127.0.0.1"
  port: 8000
static:
  dir: "public"
  url: "/public/"
template:
  dir: "template"
"#,
    )
    .unwrap();
    fs::write(
        root.join("urls.yml"),
        "routes:\n  - path: \"/\"\n    view: \"home\"\n",
    )
    .unwrap();
    fs::write(root.join("view.yml"), "home:\n  template: \"home.html\"\n").unwrap();
    fs::write(
        root.join("template/home.html"),
        "<!DOCTYPE html><html><body><h1>Welcome to Yaro</h1><p>{{ path }}</p></body></html>",
    )
    .unwrap();
    fs::write(root.join("public/css/style.css"), "body{color:red}").unwrap();
    root
}

#[test]
fn app_renders_home_and_static() {
    let root = demo_project();
    let app = App::load(&root).unwrap();

    let home = app.handle(Request {
        method: Method::Get,
        path: "/".into(),
        query: String::new(),
        version: "HTTP/1.1".into(),
        headers: HashMap::new(),
        body: Vec::new(),
    });
    assert_eq!(home.status, 200);
    let body = String::from_utf8_lossy(&home.body);
    assert!(body.contains("Welcome to Yaro"));
    assert!(body.contains("<p>/</p>"));

    let css = app.handle(Request {
        method: Method::Get,
        path: "/public/css/style.css".into(),
        query: String::new(),
        version: "HTTP/1.1".into(),
        headers: HashMap::new(),
        body: Vec::new(),
    });
    assert_eq!(css.status, 200);
    assert_eq!(css.body, b"body{color:red}");

    let missing = app.handle(Request {
        method: Method::Get,
        path: "/nope".into(),
        query: String::new(),
        version: "HTTP/1.1".into(),
        headers: HashMap::new(),
        body: Vec::new(),
    });
    assert_eq!(missing.status, 404);

    let _ = fs::remove_dir_all(&root);
}
