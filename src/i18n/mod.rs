//! Internationalization (i18n): YAML locale catalogs and message lookup.
//!
//! Locale files live under `locale/<code>.yml` (optional). Nested YAML keys flatten with
//! dots (`nav.home`). Messages may interpolate `{name}` from the template context.
//!
//! URL locale uses a path prefix (Google-recommended): `/fa`, `/en/about`.
//! A `lang` cookie remembers the last prefix so bare `/` can redirect back.

use crate::yaml::{self, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Error {
    pub message: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "i18n error: {}", self.message)
    }
}

impl std::error::Error for Error {}

impl From<yaml::Error> for Error {
    fn from(e: yaml::Error) -> Self {
        Error {
            message: e.to_string(),
        }
    }
}

/// Loaded translation catalogs keyed by locale code (e.g. `en`, `fa`).
#[derive(Debug, Clone)]
pub struct Catalog {
    default: String,
    messages: HashMap<String, HashMap<String, String>>,
}

impl Catalog {
    pub fn empty(default: impl Into<String>) -> Self {
        let default = default.into();
        Self {
            default,
            messages: HashMap::new(),
        }
    }

    /// Load every `*.yml` / `*.yaml` file in `dir`. Missing directory → empty catalog.
    pub fn load(dir: impl AsRef<Path>, default: impl Into<String>) -> Result<Self, Error> {
        let default = default.into();
        if !is_safe_locale(&default) {
            return Err(Error {
                message: format!("invalid default locale: {}", default),
            });
        }
        let dir = dir.as_ref();
        if !dir.exists() {
            return Ok(Self::empty(default));
        }
        if !dir.is_dir() {
            return Err(Error {
                message: format!("locale path is not a directory: {}", dir.display()),
            });
        }

        let mut messages = HashMap::new();
        let entries = fs::read_dir(dir).map_err(|e| Error {
            message: format!("cannot read {}: {}", dir.display(), e),
        })?;

        for entry in entries {
            let entry = entry.map_err(|e| Error {
                message: format!("cannot read locale entry: {}", e),
            })?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
                continue;
            };
            if ext != "yml" && ext != "yaml" {
                continue;
            }
            if !is_safe_locale(stem) {
                return Err(Error {
                    message: format!("invalid locale file name: {}", path.display()),
                });
            }
            let source = fs::read_to_string(&path).map_err(|e| Error {
                message: format!("cannot read {}: {}", path.display(), e),
            })?;
            let value = yaml::parse(&source)?;
            let mut flat = HashMap::new();
            flatten("", &value, &mut flat)?;
            messages.insert(stem.to_ascii_lowercase(), flat);
        }

        Ok(Self { default, messages })
    }

    pub fn default_locale(&self) -> &str {
        &self.default
    }

    pub fn locales(&self) -> Vec<&str> {
        let mut keys: Vec<&str> = self.messages.keys().map(|s| s.as_str()).collect();
        keys.sort_unstable();
        keys
    }

    /// Map a raw language tag to an available locale code, if any.
    pub fn try_locale(&self, code: &str) -> Option<String> {
        self.normalize_available(code)
    }

    /// Split `/fa/about` → (`Some("fa")`, `/about`). Empty catalog → (`None`, path).
    pub fn split_path<'a>(&self, path: &'a str) -> (Option<String>, &'a str) {
        if self.messages.is_empty() || !path.starts_with('/') {
            return (None, path);
        }
        let rest = &path[1..];
        if rest.is_empty() {
            return (None, path);
        }
        let (seg, after) = match rest.find('/') {
            Some(i) => (&rest[..i], &path[1 + i..]),
            None => (rest, "/"),
        };
        match self.try_locale(seg) {
            Some(loc) => (Some(loc), if after.is_empty() { "/" } else { after }),
            None => (None, path),
        }
    }

    /// Look up a key; fall back to default locale, then the key itself.
    pub fn get<'a>(&'a self, locale: &str, key: &'a str) -> &'a str {
        let loc = locale.to_ascii_lowercase();
        if let Some(msg) = self.messages.get(&loc).and_then(|m| m.get(key)) {
            return msg.as_str();
        }
        if !loc.eq_ignore_ascii_case(&self.default) {
            if let Some(msg) = self.messages.get(&self.default).and_then(|m| m.get(key)) {
                return msg.as_str();
            }
        }
        key
    }

    /// Translate and interpolate `{name}` placeholders from `ctx`.
    pub fn translate(&self, locale: &str, key: &str, ctx: &HashMap<String, String>) -> String {
        interpolate(self.get(locale, key), ctx)
    }

    fn normalize_available(&self, code: &str) -> Option<String> {
        let code = code.trim();
        if self.messages.is_empty() || !is_safe_locale(code) {
            return None;
        }
        let lower = code.to_ascii_lowercase();
        if self.messages.contains_key(&lower) {
            return Some(lower);
        }
        if let Some((base, _)) = lower.split_once('-') {
            if self.messages.contains_key(base) {
                return Some(base.to_string());
            }
        }
        None
    }
}

/// `ltr` or `rtl` for common RTL language tags.
pub fn text_direction(locale: &str) -> &'static str {
    let base = locale
        .split(|c| c == '-' || c == '_')
        .next()
        .unwrap_or(locale)
        .to_ascii_lowercase();
    match base.as_str() {
        "ar" | "fa" | "he" | "ur" | "ps" | "sd" | "yi" => "rtl",
        _ => "ltr",
    }
}

pub fn is_safe_locale(code: &str) -> bool {
    if code.is_empty() || code.len() > 16 {
        return false;
    }
    let mut chars = code.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphabetic() {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn flatten(prefix: &str, value: &Value, out: &mut HashMap<String, String>) -> Result<(), Error> {
    match value {
        Value::Map(map) => {
            for (k, v) in map {
                if k.is_empty() || k.contains('.') {
                    return Err(Error {
                        message: format!("invalid locale key: {}", k),
                    });
                }
                let next = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{}.{}", prefix, k)
                };
                flatten(&next, v, out)?;
            }
            Ok(())
        }
        Value::String(s) => {
            if prefix.is_empty() {
                return Err(Error {
                    message: "locale root must be a map".into(),
                });
            }
            out.insert(prefix.to_string(), s.clone());
            Ok(())
        }
        Value::Int(n) => {
            if prefix.is_empty() {
                return Err(Error {
                    message: "locale root must be a map".into(),
                });
            }
            out.insert(prefix.to_string(), n.to_string());
            Ok(())
        }
        Value::Float(n) => {
            if prefix.is_empty() {
                return Err(Error {
                    message: "locale root must be a map".into(),
                });
            }
            out.insert(prefix.to_string(), n.to_string());
            Ok(())
        }
        Value::Bool(b) => {
            if prefix.is_empty() {
                return Err(Error {
                    message: "locale root must be a map".into(),
                });
            }
            out.insert(prefix.to_string(), b.to_string());
            Ok(())
        }
        Value::Null => Ok(()),
        Value::List(_) => Err(Error {
            message: format!("lists are not supported in locale files (at {})", prefix),
        }),
    }
}

fn interpolate(template: &str, ctx: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(template.len());
    let bytes = template.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            if let Some(end) = template[i + 1..].find('}') {
                let name = template[i + 1..i + 1 + end].trim();
                if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    if let Some(val) = ctx.get(name) {
                        out.push_str(val);
                    }
                    i = i + 1 + end + 1;
                    continue;
                }
            }
        }
        let ch = template[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Configured i18n roots (always present; catalog may be empty).
#[derive(Debug, Clone)]
pub struct I18nConfig {
    pub dir: PathBuf,
    pub default: String,
}
