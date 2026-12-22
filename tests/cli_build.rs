//! CLI create + build integration tests.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use yaro::cli::build_project;

fn yaro_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_yaro"))
}

#[test]
fn validate_rejects_incomplete() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("yaro_build_bad_{}", nanos));
    fs::create_dir_all(&root).unwrap();
    let err = build_project(&root).unwrap_err();
    assert!(err.message.contains("missing"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn create_and_build_package() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let workspace = std::env::temp_dir().join(format!("yaro_cli_{}", nanos));
    fs::create_dir_all(&workspace).unwrap();

    let name = format!("app_{}", nanos);
    let status = Command::new(yaro_bin())
        .current_dir(&workspace)
        .args(["create", "project", &name])
        .status()
        .unwrap();
    assert!(status.success());

    let project = workspace.join(&name);
    assert!(project.join("config.yml").is_file());
    assert!(project.join("template/home.html").is_file());
    assert!(project.join("public/css/style.css").is_file());

    // Use the test binary as the packaged runtime to avoid a nested release build.
    let output = Command::new(yaro_bin())
        .current_dir(&project)
        .env("YARO_RUNTIME_BIN", yaro_bin())
        .args(["build"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains(&format!("Build succeeded → build/{}", name)),
        "unexpected build message: {stdout}"
    );

    let package = project.join("build").join(&name);
    assert!(package.join(&name).is_file());
    assert!(package.join("config.yml").is_file());
    assert!(package.join("urls.yml").is_file());
    assert!(package.join("view.yml").is_file());
    assert!(package.join("template/home.html").is_file());
    assert!(package.join("public/css/style.css").is_file());
    assert!(!package.join("locale").exists());
    assert!(package.join("README.txt").is_file());

    // Package directory name is the project name; executable shares that name.
    assert_ne!(package, package.join(&name));
    assert!(package.is_dir());
    assert!(package.join(&name).is_file());

    let _ = fs::remove_dir_all(&workspace);
}
