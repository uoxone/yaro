//! Static file serving with MIME detection and path-traversal protection.

use crate::http::Response;
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Error {
    pub message: String,
    pub status: u16,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone)]
pub struct StaticServer {
    root: PathBuf,
    url_prefix: String,
}

impl StaticServer {
    pub fn new(root: impl Into<PathBuf>, url_prefix: impl Into<String>) -> Self {
        let mut url_prefix = url_prefix.into();
        if !url_prefix.starts_with('/') {
            url_prefix.insert(0, '/');
        }
        if !url_prefix.ends_with('/') {
            url_prefix.push('/');
        }
        Self {
            root: root.into(),
            url_prefix,
        }
    }

    pub fn matches(&self, path: &str) -> bool {
        path.starts_with(&self.url_prefix) || path == self.url_prefix.trim_end_matches('/')
    }

    /// Map a request path to a file response, or an error status.
    pub fn serve(&self, request_path: &str) -> Result<Response, Error> {
        let rel = self.strip_prefix(request_path)?;
        if rel.is_empty() || rel.ends_with('/') {
            return Err(Error {
                message: "not found".into(),
                status: 404,
            });
        }

        let decoded = percent_decode(rel)?;
        let file_path = safe_join(&self.root, &decoded)?;
        let meta = fs::metadata(&file_path).map_err(|_| Error {
            message: "not found".into(),
            status: 404,
        })?;
        if !meta.is_file() {
            return Err(Error {
                message: "not found".into(),
                status: 404,
            });
        }

        let data = fs::read(&file_path).map_err(|e| Error {
            message: format!("read error: {}", e),
            status: 500,
        })?;
        let mime = mime_from_path(&file_path);
        Ok(Response::bytes(200, mime, data))
    }

    fn strip_prefix<'a>(&self, path: &'a str) -> Result<&'a str, Error> {
        if let Some(rest) = path.strip_prefix(&self.url_prefix) {
            return Ok(rest);
        }
        let trimmed = self.url_prefix.trim_end_matches('/');
        if path == trimmed {
            return Ok("");
        }
        Err(Error {
            message: "not a static path".into(),
            status: 404,
        })
    }
}

/// Join `root` / `relative` ensuring the result stays under `root`.
pub fn safe_join(root: &Path, relative: &str) -> Result<PathBuf, Error> {
    if relative.is_empty() || relative.contains('\0') {
        return Err(Error {
            message: "invalid path".into(),
            status: 400,
        });
    }

    let rel = Path::new(relative);
    if rel.is_absolute() {
        return Err(Error {
            message: "absolute paths denied".into(),
            status: 400,
        });
    }

    for comp in rel.components() {
        match comp {
            Component::Normal(s) => {
                let s = s.to_string_lossy();
                if s == ".." || s.contains('\\') {
                    return Err(Error {
                        message: "path traversal denied".into(),
                        status: 403,
                    });
                }
            }
            Component::CurDir => {}
            Component::ParentDir => {
                return Err(Error {
                    message: "path traversal denied".into(),
                    status: 403,
                });
            }
            _ => {
                return Err(Error {
                    message: "illegal path".into(),
                    status: 400,
                });
            }
        }
    }

    let root = match root.canonicalize() {
        Ok(p) => p,
        Err(_) => {
            return Err(Error {
                message: "not found".into(),
                status: 404,
            });
        }
    };

    let candidate = root.join(rel);
    // If the file does not exist yet, canonicalize fails — check parent + name.
    let canon = match candidate.canonicalize() {
        Ok(p) => p,
        Err(_) => {
            return Err(Error {
                message: "not found".into(),
                status: 404,
            });
        }
    };

    if !canon.starts_with(&root) {
        return Err(Error {
            message: "path traversal denied".into(),
            status: 403,
        });
    }
    Ok(canon)
}

fn percent_decode(input: &str) -> Result<String, Error> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let h = hex_val(bytes[i + 1]);
                let l = hex_val(bytes[i + 2]);
                match (h, l) {
                    (Some(h), Some(l)) => {
                        let b = (h << 4) | l;
                        if b == 0 {
                            return Err(Error {
                                message: "invalid path".into(),
                                status: 400,
                            });
                        }
                        out.push(b);
                        i += 3;
                    }
                    _ => {
                        return Err(Error {
                            message: "invalid percent-encoding".into(),
                            status: 400,
                        });
                    }
                }
            }
            b'+' => {
                out.push(b'+');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| Error {
        message: "invalid UTF-8 in path".into(),
        status: 400,
    })
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn mime_from_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "txt" => "text/plain; charset=utf-8",
        "xml" => "application/xml; charset=utf-8",
        "pdf" => "application/pdf",
        "map" => "application/json",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}
