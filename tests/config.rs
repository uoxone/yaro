//! Configuration loading tests.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use yaro::Config;

fn temp_project() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("yaro_config_test_{}", nanos));
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("config.yml"),
        r#"
server:
  host: "127.0.0.1"
  port: 9000
static:
  dir: "public"
  url: "/public/"
template:
  dir: "template"
"#,
    )
    .unwrap();
    fs::write(
        dir.join("urls.yml"),
        r#"
routes:
  - path: "/"
    view: "home"
"#,
    )
    .unwrap();
    fs::write(
        dir.join("view.yml"),
        r#"
home:
  template: "home.html"
"#,
    )
    .unwrap();
    dir
}

#[test]
fn load_valid_project_config() {
    let dir = temp_project();
    let cfg = Config::load(&dir).unwrap();
    assert_eq!(cfg.server.host, "127.0.0.1");
    assert_eq!(cfg.server.port, 9000);
    assert_eq!(cfg.static_files.url, "/public/");
    assert_eq!(cfg.routes.len(), 1);
    assert_eq!(cfg.routes[0].view, "home");
    assert_eq!(cfg.views["home"].template, "home.html");
    assert_eq!(cfg.listen_addr(), "127.0.0.1:9000");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn reject_missing_config() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("yaro_config_missing_{}", nanos));
    fs::create_dir_all(&dir).unwrap();
    let err = Config::load(&dir).unwrap_err();
    assert!(err.message.contains("config.yml"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn reject_invalid_route_path() {
    let dir = temp_project();
    fs::write(
        dir.join("urls.yml"),
        r#"
routes:
  - path: "home"
    view: "home"
"#,
    )
    .unwrap();
    let err = Config::load(&dir).unwrap_err();
    assert!(err.message.contains("must start with /"));
    let _ = fs::remove_dir_all(&dir);
}
