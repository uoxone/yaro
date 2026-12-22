//! `yaro build` — produce a standalone deployable package.
//!
//! Output layout:
//! ```text
//! build/<project_name>/
//!   <project_name>    # executable binary (no Rust required at runtime)
//!   config.yml
//!   urls.yml
//!   view.yml
//!   template/
//!   public/
//!   locale/          # optional i18n catalogs
//! ```
//!
//! Deploy by copying `build/<project_name>/` to the server and running:
//! ```bash
//! ./<project_name>
//! ```

use super::Error;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Build a production package for the Yaro project at `root`.
///
/// Returns the path to the package directory `build/<name>/`.
pub fn build_project(root: &Path) -> Result<PathBuf, Error> {
    let root = root
        .canonicalize()
        .map_err(|e| Error {
            message: format!("cannot open project {}: {}", root.display(), e),
        })?;

    validate_project(&root)?;

    let name = project_name(&root);
    let package_dir = root.join("build").join(&name);

    if package_dir.exists() {
        fs::remove_dir_all(&package_dir).map_err(|e| Error {
            message: format!("cannot clean {}: {}", package_dir.display(), e),
        })?;
    }
    fs::create_dir_all(&package_dir).map_err(|e| Error {
        message: format!("cannot create {}: {}", package_dir.display(), e),
    })?;

    copy_file(&root.join("config.yml"), &package_dir.join("config.yml"))?;
    copy_file(&root.join("urls.yml"), &package_dir.join("urls.yml"))?;
    copy_file(&root.join("view.yml"), &package_dir.join("view.yml"))?;
    copy_dir(&root.join("template"), &package_dir.join("template"))?;
    copy_dir(&root.join("public"), &package_dir.join("public"))?;
    let locale_src = root.join("locale");
    if locale_src.is_dir() {
        copy_dir(&locale_src, &package_dir.join("locale"))?;
    }

    let binary_src = resolve_runtime_binary()?;
    let binary_dst = package_dir.join(&name);
    copy_file(&binary_src, &binary_dst)?;
    set_executable(&binary_dst)?;

    // Write a short deploy note (not required at runtime)
    let readme = format!(
        "Yaro production package: {name}\n\n\
         This directory is self-contained. No Rust toolchain is required.\n\n\
         Run:\n  ./{name}\n\n\
         Contents:\n\
           {name}       executable\n\
           config.yml   server settings\n\
           urls.yml     routes\n\
           view.yml     view → template map\n\
           template/    HTML templates\n\
           public/      static assets\n\
           locale/      i18n catalogs (if present)\n"
    );
    fs::write(package_dir.join("README.txt"), readme).map_err(|e| Error {
        message: format!("cannot write README.txt: {}", e),
    })?;

    Ok(package_dir)
}

fn validate_project(root: &Path) -> Result<(), Error> {
    for required in ["config.yml", "urls.yml", "view.yml", "template", "public"] {
        let p = root.join(required);
        if !p.exists() {
            return Err(Error {
                message: format!("missing {} in {}", required, root.display()),
            });
        }
    }
    // Ensure config parses
    crate::Config::load(root).map_err(|e| Error {
        message: format!("invalid project config: {}", e),
    })?;
    Ok(())
}

fn project_name(root: &Path) -> String {
    root.file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty() && *s != "/" && *s != ".")
        .unwrap_or("yaro_app")
        .to_string()
}

/// Locate the Yaro runtime binary to ship with the package.
///
/// Order:
/// 1. `YARO_RUNTIME_BIN` env override (tests / custom packaging)
/// 2. Existing `target/release/yaro` next to this crate
/// 3. `cargo build --release` then use the produced binary
/// 4. The currently running executable
fn resolve_runtime_binary() -> Result<PathBuf, Error> {
    if let Ok(path) = env::var("YARO_RUNTIME_BIN") {
        let p = PathBuf::from(path);
        if p.is_file() {
            return Ok(p);
        }
    }

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let release_bin = manifest_dir.join("target/release/yaro");
    if release_bin.is_file() {
        return Ok(release_bin);
    }

    if let Ok(path) = try_build_release(&manifest_dir) {
        return Ok(path);
    }

    env::current_exe().map_err(|e| Error {
        message: format!("cannot locate current executable: {}", e),
    })
}

fn try_build_release(manifest_dir: &Path) -> Result<PathBuf, Error> {
    let status = Command::new("cargo")
        .arg("build")
        .arg("--release")
        .arg("--manifest-path")
        .arg(manifest_dir.join("Cargo.toml"))
        .status()
        .map_err(|e| Error {
            message: format!("failed to invoke cargo: {}", e),
        })?;

    if !status.success() {
        return Err(Error {
            message: "cargo build --release failed".into(),
        });
    }

    let bin = manifest_dir.join("target/release/yaro");
    if !bin.is_file() {
        return Err(Error {
            message: format!("release binary not found at {}", bin.display()),
        });
    }
    Ok(bin)
}

fn copy_file(src: &Path, dst: &Path) -> Result<(), Error> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| Error {
            message: format!("cannot create {}: {}", parent.display(), e),
        })?;
    }
    fs::copy(src, dst).map_err(|e| Error {
        message: format!("cannot copy {} → {}: {}", src.display(), dst.display(), e),
    })?;
    Ok(())
}

fn copy_dir(src: &Path, dst: &Path) -> Result<(), Error> {
    if !src.is_dir() {
        return Err(Error {
            message: format!("not a directory: {}", src.display()),
        });
    }
    fs::create_dir_all(dst).map_err(|e| Error {
        message: format!("cannot create {}: {}", dst.display(), e),
    })?;

    for entry in fs::read_dir(src).map_err(|e| Error {
        message: format!("cannot read {}: {}", src.display(), e),
    })? {
        let entry = entry.map_err(|e| Error {
            message: format!("cannot read entry in {}: {}", src.display(), e),
        })?;
        let file_type = entry.file_type().map_err(|e| Error {
            message: format!("cannot stat {}: {}", entry.path().display(), e),
        })?;
        let target = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else if file_type.is_file() {
            copy_file(&entry.path(), &target)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn set_executable(path: &Path) -> Result<(), Error> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = fs::metadata(path)
        .map_err(|e| Error {
            message: format!("cannot stat {}: {}", path.display(), e),
        })?
        .permissions();
    perms.set_mode(perms.mode() | 0o755);
    fs::set_permissions(path, perms).map_err(|e| Error {
        message: format!("cannot set executable bit on {}: {}", path.display(), e),
    })
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) -> Result<(), Error> {
    Ok(())
}
