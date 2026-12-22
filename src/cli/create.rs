//! `yaro create project <name>` — scaffold a new Yaro project.

use super::{validate_project_name, Error};
use std::fs;
use std::path::{Path, PathBuf};

const CONFIG_YML: &str = r#"server:
  host: "127.0.0.1"
  port: 8000

static:
  dir: "public"
  url: "/public/"

template:
  dir: "template"
"#;

const URLS_YML: &str = r#"routes:
  - path: "/"
    view: "home"
"#;

const VIEW_YML: &str = r#"home:
  template: "home.html"
"#;

const HOME_HTML: &str = r#"<!DOCTYPE html>
<html>
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>Yaro</title>
    <link rel="stylesheet" href="/public/css/style.css">
</head>
<body>
    <h1>Welcome to Yaro</h1>
    <p>Edit template/home.html to get started.</p>
</body>
</html>
"#;

const STYLE_CSS: &str = r#"body {
  font-family: system-ui, sans-serif;
  margin: 2rem;
}
"#;

/// Create a new project directory with the standard Yaro layout.
pub fn create_project(name: &str) -> Result<PathBuf, Error> {
    validate_project_name(name)?;
    let root = PathBuf::from(name);
    if root.exists() {
        return Err(Error {
            message: format!("path already exists: {}", root.display()),
        });
    }
    write_scaffold(&root)?;
    Ok(root)
}

/// Write scaffold files into an existing empty-or-new directory (used by tests).
pub fn write_scaffold(root: &Path) -> Result<(), Error> {
    mkdir(root)?;
    mkdir(&root.join("template"))?;
    mkdir(&root.join("public/css"))?;

    write(root.join("config.yml"), CONFIG_YML)?;
    write(root.join("urls.yml"), URLS_YML)?;
    write(root.join("view.yml"), VIEW_YML)?;
    write(root.join("template/home.html"), HOME_HTML)?;
    write(root.join("public/css/style.css"), STYLE_CSS)?;
    Ok(())
}

fn mkdir(path: &Path) -> Result<(), Error> {
    fs::create_dir_all(path).map_err(|e| Error {
        message: format!("cannot create {}: {}", path.display(), e),
    })
}

fn write(path: PathBuf, contents: &str) -> Result<(), Error> {
    fs::write(&path, contents).map_err(|e| Error {
        message: format!("cannot write {}: {}", path.display(), e),
    })
}
