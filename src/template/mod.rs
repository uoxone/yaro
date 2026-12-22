//! HTML template engine: variables, includes, i18n, and Django-style inheritance.
//!
//! Syntax:
//! - `{{ name }}` — HTML-escaped variable
//! - `{{{ name }}}` — raw (unescaped) variable
//! - `{% include "file.html" %}` — include another template
//! - `{% extends "base.html" %}` — inherit from a parent (must be first tag)
//! - `{% block name %}…{% endblock %}` — overridable region
//! - `{% t "key" %}` — HTML-escaped translation for the active locale

use crate::i18n::Catalog;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

#[derive(Debug, Clone)]
pub struct Error {
    pub message: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "template error: {}", self.message)
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone)]
enum Part {
    Lit(String),
    Var { name: String, raw: bool },
    Include(String),
    Block { name: String, body: Vec<Part> },
    Trans(String),
}

#[derive(Debug, Clone)]
pub struct Compiled {
    extends: Option<String>,
    parts: Vec<Part>,
}

impl Compiled {
    fn collect_blocks(&self, into: &mut HashMap<String, Vec<Part>>) {
        collect_blocks(&self.parts, into);
    }
}

/// Template engine with an on-disk root and in-memory compiled cache.
#[derive(Debug)]
pub struct Engine {
    root: PathBuf,
    cache: RwLock<HashMap<String, Arc<Compiled>>>,
    catalog: Arc<Catalog>,
}

impl Engine {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            cache: RwLock::new(HashMap::new()),
            catalog: Arc::new(Catalog::empty("en")),
        }
    }

    pub fn with_catalog(mut self, catalog: Catalog) -> Self {
        self.catalog = Arc::new(catalog);
        self
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    pub fn compile(source: &str) -> Result<Compiled, Error> {
        compile_source(source)
    }

    pub fn get(&self, name: &str) -> Result<Arc<Compiled>, Error> {
        if let Ok(cache) = self.cache.read() {
            if let Some(c) = cache.get(name) {
                return Ok(Arc::clone(c));
            }
        }
        let path = safe_template_path(&self.root, name)?;
        let source = fs::read_to_string(&path).map_err(|e| Error {
            message: format!("cannot read {}: {}", path.display(), e),
        })?;
        let compiled = Arc::new(compile_source(&source)?);
        if let Ok(mut cache) = self.cache.write() {
            cache.insert(name.to_string(), Arc::clone(&compiled));
        }
        Ok(compiled)
    }

    pub fn render(&self, name: &str, ctx: &HashMap<String, String>) -> Result<String, Error> {
        self.render_in(name, ctx, self.catalog.default_locale())
    }

    pub fn render_in(
        &self,
        name: &str,
        ctx: &HashMap<String, String>,
        locale: &str,
    ) -> Result<String, Error> {
        self.render_chain(name, ctx, locale, HashMap::new(), &mut Vec::new())
    }

    pub fn render_string(
        &self,
        source: &str,
        ctx: &HashMap<String, String>,
    ) -> Result<String, Error> {
        self.render_string_in(source, ctx, self.catalog.default_locale())
    }

    pub fn render_string_in(
        &self,
        source: &str,
        ctx: &HashMap<String, String>,
        locale: &str,
    ) -> Result<String, Error> {
        let compiled = compile_source(source)?;
        let mut blocks = HashMap::new();
        compiled.collect_blocks(&mut blocks);
        match &compiled.extends {
            Some(parent) => self.render_chain(parent, ctx, locale, blocks, &mut Vec::new()),
            None => render_parts(&compiled.parts, ctx, self, &blocks, locale),
        }
    }

    fn render_chain(
        &self,
        name: &str,
        ctx: &HashMap<String, String>,
        locale: &str,
        mut blocks: HashMap<String, Vec<Part>>,
        stack: &mut Vec<String>,
    ) -> Result<String, Error> {
        if stack.iter().any(|s| s == name) {
            return Err(Error {
                message: format!("extends cycle involving '{}'", name),
            });
        }
        stack.push(name.to_string());
        let compiled = self.get(name)?;
        compiled.collect_blocks(&mut blocks);
        match &compiled.extends {
            Some(parent) => self.render_chain(parent, ctx, locale, blocks, stack),
            None => render_parts(&compiled.parts, ctx, self, &blocks, locale),
        }
    }
}

fn collect_blocks(parts: &[Part], into: &mut HashMap<String, Vec<Part>>) {
    for part in parts {
        if let Part::Block { name, body } = part {
            into.entry(name.clone()).or_insert_with(|| body.clone());
            collect_blocks(body, into);
        }
    }
}

fn render_parts(
    parts: &[Part],
    ctx: &HashMap<String, String>,
    engine: &Engine,
    blocks: &HashMap<String, Vec<Part>>,
    locale: &str,
) -> Result<String, Error> {
    let mut out = String::new();
    for part in parts {
        match part {
            Part::Lit(s) => out.push_str(s),
            Part::Var { name, raw } => {
                let val = ctx.get(name).map(|s| s.as_str()).unwrap_or("");
                if *raw {
                    out.push_str(val);
                } else {
                    out.push_str(&html_escape(val));
                }
            }
            Part::Include(name) => {
                out.push_str(&engine.render_in(name, ctx, locale)?);
            }
            Part::Block { name, body } => {
                let use_body = blocks.get(name).map(|b| b.as_slice()).unwrap_or(body);
                out.push_str(&render_parts(use_body, ctx, engine, blocks, locale)?);
            }
            Part::Trans(key) => {
                let msg = engine.catalog.translate(locale, key, ctx);
                out.push_str(&html_escape(&msg));
            }
        }
    }
    Ok(out)
}

fn safe_template_path(root: &Path, name: &str) -> Result<PathBuf, Error> {
    if name.is_empty() || name.contains('\0') {
        return Err(Error {
            message: "invalid template name".into(),
        });
    }
    let path = Path::new(name);
    if path.is_absolute() {
        return Err(Error {
            message: "absolute template paths are not allowed".into(),
        });
    }
    for comp in path.components() {
        match comp {
            std::path::Component::Normal(_) => {}
            std::path::Component::CurDir => {}
            _ => {
                return Err(Error {
                    message: format!("illegal template path: {}", name),
                });
            }
        }
    }

    let root = root.canonicalize().map_err(|e| Error {
        message: format!("template root {}: {}", root.display(), e),
    })?;
    let full = root.join(name);
    let canon = full.canonicalize().map_err(|e| Error {
        message: format!("template not found {}: {}", name, e),
    })?;
    if !canon.starts_with(&root) {
        return Err(Error {
            message: "path traversal denied".into(),
        });
    }
    Ok(canon)
}

fn compile_source(source: &str) -> Result<Compiled, Error> {
    let bytes = source.as_bytes();
    let mut i = 0;
    let mut extends: Option<String> = None;
    let mut stack: Vec<(Option<String>, Vec<Part>)> = vec![(None, Vec::new())];
    let mut lit = String::new();
    let mut seen_tag = false;

    while i < bytes.len() {
        if bytes[i] == b'{' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'{' {
                flush_lit(&mut lit, &mut stack);
                let raw = i + 2 < bytes.len() && bytes[i + 2] == b'{';
                let start = if raw { i + 3 } else { i + 2 };
                let close = if raw { "}}}" } else { "}}" };
                let rel =
                    find_subslice(&bytes[start..], close.as_bytes()).ok_or_else(|| Error {
                        message: "unclosed template variable".into(),
                    })?;
                let name = std::str::from_utf8(&bytes[start..start + rel])
                    .map_err(|_| Error {
                        message: "invalid UTF-8 in template variable".into(),
                    })?
                    .trim()
                    .to_string();
                if name.is_empty() {
                    return Err(Error {
                        message: "empty template variable".into(),
                    });
                }
                push_part(&mut stack, Part::Var { name, raw });
                i = start + rel + close.len();
                continue;
            }
            if bytes[i + 1] == b'%' {
                flush_lit(&mut lit, &mut stack);
                let start = i + 2;
                let rel = find_subslice(&bytes[start..], b"%}").ok_or_else(|| Error {
                    message: "unclosed template tag".into(),
                })?;
                let tag = std::str::from_utf8(&bytes[start..start + rel])
                    .map_err(|_| Error {
                        message: "invalid UTF-8 in template tag".into(),
                    })?
                    .trim();
                parse_tag(tag, &mut extends, &mut stack, &mut seen_tag)?;
                i = start + rel + 2;
                continue;
            }
        }
        let ch = source[i..].chars().next().unwrap();
        lit.push(ch);
        i += ch.len_utf8();
    }

    flush_lit(&mut lit, &mut stack);

    if stack.len() != 1 {
        let open = stack.last().and_then(|(n, _)| n.as_deref()).unwrap_or("?");
        return Err(Error {
            message: format!("unclosed block '{}'", open),
        });
    }

    let (_, parts) = stack.pop().unwrap();
    Ok(Compiled { extends, parts })
}

fn flush_lit(lit: &mut String, stack: &mut Vec<(Option<String>, Vec<Part>)>) {
    if !lit.is_empty() {
        push_part(stack, Part::Lit(std::mem::take(lit)));
    }
}

fn push_part(stack: &mut Vec<(Option<String>, Vec<Part>)>, part: Part) {
    stack.last_mut().unwrap().1.push(part);
}

fn only_whitespace(parts: &[Part]) -> bool {
    parts.iter().all(|p| match p {
        Part::Lit(s) => s.chars().all(char::is_whitespace),
        _ => false,
    })
}

fn parse_tag(
    tag: &str,
    extends: &mut Option<String>,
    stack: &mut Vec<(Option<String>, Vec<Part>)>,
    seen_tag: &mut bool,
) -> Result<(), Error> {
    let mut words = tag.split_whitespace();
    let cmd = words.next().unwrap_or("");
    match cmd {
        "extends" => {
            if *seen_tag || extends.is_some() {
                return Err(Error {
                    message: "extends must be the first tag and appear once".into(),
                });
            }
            let root = &stack[0].1;
            if stack.len() != 1 || !only_whitespace(root) {
                return Err(Error {
                    message: "extends must be the first tag".into(),
                });
            }
            // Drop leading whitespace so parent starts clean.
            stack[0].1.clear();
            let arg = words.next().ok_or_else(|| Error {
                message: "extends requires a file name".into(),
            })?;
            if words.next().is_some() {
                return Err(Error {
                    message: "extends takes exactly one argument".into(),
                });
            }
            let name = strip_quotes(arg).ok_or_else(|| Error {
                message: "extends path must be a quoted string".into(),
            })?;
            *extends = Some(name.to_string());
            *seen_tag = true;
            Ok(())
        }
        "block" => {
            let name = words.next().ok_or_else(|| Error {
                message: "block requires a name".into(),
            })?;
            if words.next().is_some() {
                return Err(Error {
                    message: "block takes exactly one name".into(),
                });
            }
            if name.is_empty() {
                return Err(Error {
                    message: "empty block name".into(),
                });
            }
            *seen_tag = true;
            stack.push((Some(name.to_string()), Vec::new()));
            Ok(())
        }
        "endblock" => {
            let optional = words.next();
            if words.next().is_some() {
                return Err(Error {
                    message: "endblock takes at most one name".into(),
                });
            }
            if stack.len() == 1 {
                return Err(Error {
                    message: "endblock without open block".into(),
                });
            }
            let (open_name, body) = stack.pop().unwrap();
            let open_name = open_name.expect("block frame");
            if let Some(n) = optional {
                if n != open_name {
                    return Err(Error {
                        message: format!(
                            "endblock name '{}' does not match block '{}'",
                            n, open_name
                        ),
                    });
                }
            }
            *seen_tag = true;
            push_part(
                stack,
                Part::Block {
                    name: open_name,
                    body,
                },
            );
            Ok(())
        }
        "include" => {
            let arg = words.next().ok_or_else(|| Error {
                message: "include requires a file name".into(),
            })?;
            if words.next().is_some() {
                return Err(Error {
                    message: "include takes exactly one argument".into(),
                });
            }
            let name = strip_quotes(arg).ok_or_else(|| Error {
                message: "include path must be a quoted string".into(),
            })?;
            *seen_tag = true;
            push_part(stack, Part::Include(name.to_string()));
            Ok(())
        }
        "t" => {
            let arg = words.next().ok_or_else(|| Error {
                message: "t requires a message key".into(),
            })?;
            if words.next().is_some() {
                return Err(Error {
                    message: "t takes exactly one argument".into(),
                });
            }
            let key = strip_quotes(arg).ok_or_else(|| Error {
                message: "t key must be a quoted string".into(),
            })?;
            if key.is_empty() {
                return Err(Error {
                    message: "empty translation key".into(),
                });
            }
            *seen_tag = true;
            push_part(stack, Part::Trans(key.to_string()));
            Ok(())
        }
        other => Err(Error {
            message: format!("unknown template tag: {}", other),
        }),
    }
}

fn strip_quotes(s: &str) -> Option<&str> {
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        Some(&s[1..s.len() - 1])
    } else {
        None
    }
}

fn find_subslice(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

pub fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}
