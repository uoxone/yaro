//! Minimal YAML subset parser for Yaro configuration files.
//!
//! Supports: maps, lists, scalars (string / int / float / bool / null),
//! quoted strings, nested indentation, and `#` comments.

use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
    List(Vec<Value>),
    Map(BTreeMap<String, Value>),
}

impl Value {
    pub fn as_map(&self) -> Option<&BTreeMap<String, Value>> {
        match self {
            Value::Map(m) => Some(m),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[Value]> {
        match self {
            Value::List(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Int(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.as_map()?.get(key)
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_str()
    }

    pub fn get_i64(&self, key: &str) -> Option<i64> {
        self.get(key)?.as_i64()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub message: String,
    pub line: usize,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "YAML error at line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for Error {}

struct Line {
    number: usize,
    indent: usize,
    content: String,
}

/// Parse a YAML document string into a [`Value`].
pub fn parse(input: &str) -> Result<Value, Error> {
    let lines = preprocess(input);
    if lines.is_empty() {
        return Ok(Value::Null);
    }
    let mut idx = 0;
    parse_block(&lines, &mut idx, 0)
}

fn preprocess(input: &str) -> Vec<Line> {
    let mut out = Vec::new();
    for (i, raw) in input.lines().enumerate() {
        let number = i + 1;
        let trimmed_end = raw.trim_end();
        if trimmed_end.is_empty() {
            continue;
        }
        let indent = trimmed_end
            .chars()
            .take_while(|c| *c == ' ')
            .count();
        let content = trimmed_end[indent..].to_string();
        if content.starts_with('#') {
            continue;
        }
        // Strip inline comments outside quotes
        let content = strip_inline_comment(&content);
        if content.is_empty() {
            continue;
        }
        out.push(Line {
            number,
            indent,
            content,
        });
    }
    out
}

fn strip_inline_comment(s: &str) -> String {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (i, ch) in s.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_double => escaped = true,
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '#' if !in_single && !in_double => {
                return s[..i].trim_end().to_string();
            }
            _ => {}
        }
    }
    s.to_string()
}

fn parse_block(lines: &[Line], idx: &mut usize, min_indent: usize) -> Result<Value, Error> {
    if *idx >= lines.len() {
        return Ok(Value::Null);
    }
    let line = &lines[*idx];
    if line.indent < min_indent {
        return Ok(Value::Null);
    }

    if line.content.starts_with("- ") || line.content == "-" {
        return parse_list(lines, idx, line.indent);
    }

    if line.content.contains(':') {
        return parse_map(lines, idx, line.indent);
    }

    let val = parse_scalar(&line.content, line.number)?;
    *idx += 1;
    Ok(val)
}

fn parse_map(lines: &[Line], idx: &mut usize, indent: usize) -> Result<Value, Error> {
    let mut map = BTreeMap::new();

    while *idx < lines.len() {
        let line = &lines[*idx];
        if line.indent < indent {
            break;
        }
        if line.indent > indent {
            return Err(Error {
                message: format!("unexpected indentation at `{}`", line.content),
                line: line.number,
            });
        }
        if line.content.starts_with("- ") || line.content == "-" {
            break;
        }

        let (key, rest) = split_key_value(&line.content, line.number)?;
        *idx += 1;

        let value = if rest.is_empty() {
            if *idx < lines.len() && lines[*idx].indent > indent {
                let child_indent = lines[*idx].indent;
                parse_block(lines, idx, child_indent)?
            } else {
                Value::Null
            }
        } else {
            parse_scalar(rest, line.number)?
        };

        map.insert(key, value);
    }

    Ok(Value::Map(map))
}

fn parse_list(lines: &[Line], idx: &mut usize, indent: usize) -> Result<Value, Error> {
    let mut list = Vec::new();

    while *idx < lines.len() {
        let line = &lines[*idx];
        if line.indent < indent {
            break;
        }
        if line.indent > indent {
            return Err(Error {
                message: format!("unexpected indentation in list at `{}`", line.content),
                line: line.number,
            });
        }
        if !(line.content.starts_with("- ") || line.content == "-") {
            break;
        }

        let item_body = if line.content == "-" {
            ""
        } else {
            &line.content[2..]
        };
        *idx += 1;

        let value = if item_body.is_empty() {
            if *idx < lines.len() && lines[*idx].indent > indent {
                let child_indent = lines[*idx].indent;
                parse_block(lines, idx, child_indent)?
            } else {
                Value::Null
            }
        } else if item_body.contains(':') && !is_quoted(item_body) {
            // Inline map start: `- path: "/"` then possibly more keys at greater indent
            let (key, rest) = split_key_value(item_body, line.number)?;
            let mut map = BTreeMap::new();
            let first = if rest.is_empty() {
                Value::Null
            } else {
                parse_scalar(rest, line.number)?
            };
            map.insert(key, first);

            while *idx < lines.len() && lines[*idx].indent > indent {
                let child = &lines[*idx];
                if child.content.starts_with("- ") || child.content == "-" {
                    break;
                }
                let (k, r) = split_key_value(&child.content, child.number)?;
                *idx += 1;
                let v = if r.is_empty() {
                    if *idx < lines.len() && lines[*idx].indent > child.indent {
                        let nested = lines[*idx].indent;
                        parse_block(lines, idx, nested)?
                    } else {
                        Value::Null
                    }
                } else {
                    parse_scalar(r, child.number)?
                };
                map.insert(k, v);
            }
            Value::Map(map)
        } else {
            parse_scalar(item_body, line.number)?
        };

        list.push(value);
    }

    Ok(Value::List(list))
}

fn split_key_value(content: &str, line: usize) -> Result<(String, &str), Error> {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    for (i, ch) in content.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_double => escaped = true,
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            ':' if !in_single && !in_double => {
                let key = content[..i].trim();
                if key.is_empty() {
                    return Err(Error {
                        message: "empty key".into(),
                        line,
                    });
                }
                let rest = content[i + 1..].trim();
                return Ok((unquote_key(key), rest));
            }
            _ => {}
        }
    }

    Err(Error {
        message: format!("expected key: value in `{}`", content),
        line,
    })
}

fn unquote_key(key: &str) -> String {
    if (key.starts_with('"') && key.ends_with('"') && key.len() >= 2)
        || (key.starts_with('\'') && key.ends_with('\'') && key.len() >= 2)
    {
        key[1..key.len() - 1].to_string()
    } else {
        key.to_string()
    }
}

fn is_quoted(s: &str) -> bool {
    (s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\''))
}

fn parse_scalar(raw: &str, line: usize) -> Result<Value, Error> {
    let s = raw.trim();
    if s.is_empty() {
        return Ok(Value::Null);
    }

    if (s.starts_with('"') && s.ends_with('"') && s.len() >= 2)
        || (s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2)
    {
        return Ok(Value::String(unescape(&s[1..s.len() - 1])));
    }

    match s {
        "null" | "~" | "Null" | "NULL" => return Ok(Value::Null),
        "true" | "True" | "TRUE" => return Ok(Value::Bool(true)),
        "false" | "False" | "FALSE" => return Ok(Value::Bool(false)),
        _ => {}
    }

    if let Ok(n) = s.parse::<i64>() {
        return Ok(Value::Int(n));
    }

    if looks_like_float(s) {
        if let Ok(n) = s.parse::<f64>() {
            return Ok(Value::Float(n));
        }
    }

    if s.contains(':') && !s.contains(' ') {
        // Reject ambiguous bare tokens that look like unfinished maps
        return Err(Error {
            message: format!("invalid scalar `{}`", s),
            line,
        });
    }

    Ok(Value::String(s.to_string()))
}

fn looks_like_float(s: &str) -> bool {
    let mut has_dot = false;
    let mut digits = false;
    for (i, ch) in s.chars().enumerate() {
        match ch {
            '+' | '-' if i == 0 => {}
            '.' if !has_dot => has_dot = true,
            '0'..='9' => digits = true,
            _ => return false,
        }
    }
    has_dot && digits
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some('\'') => out.push('\''),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}
