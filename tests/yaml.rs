//! YAML parser tests.

use yaro::yaml::{parse, Value};

#[test]
fn parse_simple_map() {
    let v = parse("host: \"127.0.0.1\"\nport: 8000\n").unwrap();
    assert_eq!(v.get_str("host"), Some("127.0.0.1"));
    assert_eq!(v.get_i64("port"), Some(8000));
}

#[test]
fn parse_nested_config() {
    let input = r#"
server:
  host: "127.0.0.1"
  port: 8000

static:
  dir: "public"
  url: "/public/"

template:
  dir: "template"
"#;
    let v = parse(input).unwrap();
    assert_eq!(v.get("server").unwrap().get_str("host"), Some("127.0.0.1"));
    assert_eq!(v.get("server").unwrap().get_i64("port"), Some(8000));
    assert_eq!(v.get("static").unwrap().get_str("dir"), Some("public"));
    assert_eq!(v.get("template").unwrap().get_str("dir"), Some("template"));
}

#[test]
fn parse_routes_list() {
    let input = r#"
routes:
  - path: "/"
    view: "home"
  - path: "/about"
    view: "about"
"#;
    let v = parse(input).unwrap();
    let routes = v.get("routes").unwrap().as_list().unwrap();
    assert_eq!(routes.len(), 2);
    assert_eq!(routes[0].get_str("path"), Some("/"));
    assert_eq!(routes[0].get_str("view"), Some("home"));
    assert_eq!(routes[1].get_str("path"), Some("/about"));
}

#[test]
fn parse_comments_and_bools() {
    let v = parse("# comment\nenabled: true\n# more\nflag: false\n").unwrap();
    assert_eq!(v.get("enabled").unwrap().as_bool(), Some(true));
    assert_eq!(v.get("flag").unwrap().as_bool(), Some(false));
}

#[test]
fn parse_inline_comment() {
    let v = parse("port: 8000 # listen port\n").unwrap();
    assert_eq!(v.get_i64("port"), Some(8000));
}

#[test]
fn reject_bad_indent() {
    let err = parse("a: 1\n   b: 2\nc: 3\n").unwrap_err();
    assert!(err.message.contains("indent") || err.line > 0);
}

#[test]
fn empty_document() {
    assert_eq!(parse("").unwrap(), Value::Null);
    assert_eq!(parse("   \n# only\n").unwrap(), Value::Null);
}

#[test]
fn quoted_string_with_colon() {
    let v = parse("msg: \"a: b\"\n").unwrap();
    assert_eq!(v.get_str("msg"), Some("a: b"));
}
