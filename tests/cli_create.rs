//! CLI create-project tests.

use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};
use yaro::cli::{create_project, write_scaffold};
use yaro::Config;

#[test]
fn create_full_scaffold() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let name = format!("yaro_scaffold_{}", nanos);
    let base = std::env::temp_dir().join(&name);
    write_scaffold(&base).unwrap();

    assert!(base.join("config.yml").is_file());
    assert!(base.join("urls.yml").is_file());
    assert!(base.join("view.yml").is_file());
    assert!(base.join("template/home.html").is_file());
    assert!(base.join("public/css/style.css").is_file());
    assert!(!base.join("locale").exists());

    let cfg = Config::load(&base).unwrap();
    assert_eq!(cfg.server.port, 8000);
    assert_eq!(cfg.routes[0].view, "home");
    let home = fs::read_to_string(base.join("template/home.html")).unwrap();
    assert!(home.contains("Welcome to Yaro"));
    assert!(!home.contains("lang="));
    assert!(!home.contains("{% t"));

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn refuse_existing_path() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let parent = std::env::temp_dir().join(format!("yaro_parent_{}", nanos));
    fs::create_dir_all(&parent).unwrap();
    let name = "already_here";
    fs::create_dir(parent.join(name)).unwrap();

    let prev = std::env::current_dir().unwrap();
    std::env::set_current_dir(&parent).unwrap();
    let err = create_project(name).unwrap_err();
    let _ = std::env::set_current_dir(prev);
    assert!(err.message.contains("already exists"));
    let _ = fs::remove_dir_all(&parent);
}
