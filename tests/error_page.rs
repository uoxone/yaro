//! Built-in and custom error page tests.

use std::collections::HashMap;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};
use yaro::http::error_page;
use yaro::http::{Method, Request};
use yaro::template::Engine;
use yaro::App;

fn temp_root(tag: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("yaro_err_{}_{}", tag, nanos))
}

fn write_project(root: &std::path::Path) {
    fs::create_dir_all(root.join("template")).unwrap();
    fs::create_dir_all(root.join("public")).unwrap();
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
        "<!DOCTYPE html><html><body>ok</body></html>",
    )
    .unwrap();
}

#[test]
fn default_pages_render_error_html_file() {
    for status in [400, 403, 404, 405, 500] {
        let html = error_page::default_html(status);
        assert!(html.contains(&status.to_string()));
        assert!(!html.contains("{{ status }}"));
        assert!(!html.contains("{{ reason }}"));
        assert!(!html.contains("{{ hint }}"));
        assert!(html.contains("Archivo Black"));
        assert!(html.contains("IBM Plex Mono"));
        assert!(html.contains("class=\"mark\">Yaro"));
        assert!(html.contains("--accent: #d6ff3f") || html.contains("--accent:#d6ff3f"));
        let res = error_page::html(status);
        assert_eq!(res.status, status);
    }
}

#[test]
fn custom_errors_folder_overrides_builtin() {
    let root = temp_root("custom");
    write_project(&root);
    fs::create_dir_all(root.join("template/errors")).unwrap();
    fs::write(
        root.join("template/errors/404.html"),
        "<html><body>CUSTOM {{ status }} {{ reason }}</body></html>",
    )
    .unwrap();
    fs::write(
        root.join("template/errors/403.html"),
        "<html><body>NOPE {{ message }}</body></html>",
    )
    .unwrap();

    let app = App::load(&root).unwrap();
    let missing = app.handle(Request {
        method: Method::Get,
        path: "/missing-path".into(),
        query: String::new(),
        version: "HTTP/1.1".into(),
        headers: HashMap::new(),
        body: Vec::new(),
    });
    assert_eq!(missing.status, 404);
    let body = String::from_utf8_lossy(&missing.body);
    assert!(body.contains("CUSTOM 404 Not Found"));

    let trav = app.handle(Request {
        method: Method::Get,
        path: "/public/../config.yml".into(),
        query: String::new(),
        version: "HTTP/1.1".into(),
        headers: HashMap::new(),
        body: Vec::new(),
    });
    assert!(trav.status == 403 || trav.status == 400 || trav.status == 404);
    if trav.status == 403 {
        assert!(String::from_utf8_lossy(&trav.body).contains("NOPE"));
    }

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn missing_custom_falls_back_to_builtin() {
    let dir = temp_root("engine");
    fs::create_dir_all(dir.join("template")).unwrap();
    let engine = Engine::new(dir.join("template"));
    let res = error_page::render(&engine, 404, "");
    assert_eq!(res.status, 404);
    assert!(String::from_utf8_lossy(&res.body).contains("Archivo Black"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn app_default_404_is_html_page() {
    let root = temp_root("app404");
    write_project(&root);
    let app = App::load(&root).unwrap();
    let res = app.handle(Request {
        method: Method::Get,
        path: "/qweqwe".into(),
        query: String::new(),
        version: "HTTP/1.1".into(),
        headers: HashMap::new(),
        body: Vec::new(),
    });
    assert_eq!(res.status, 404);
    let body = String::from_utf8_lossy(&res.body);
    assert!(body.contains("<!DOCTYPE html>"));
    assert!(body.contains("404"));
    assert!(body.contains("Not Found"));
    let _ = fs::remove_dir_all(&root);
}
