//! Template engine tests: variables, includes, extends/block.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use yaro::template::Engine;

fn tmp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("yaro_tpl_{}_{}", label, nanos));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn render_variables_escaped() {
    let engine = Engine::new(".");
    let mut ctx = HashMap::new();
    ctx.insert("name".into(), "<b>Yaro</b>".into());
    let out = engine
        .render_string("<h1>Hello {{ name }}</h1>", &ctx)
        .unwrap();
    assert_eq!(out, "<h1>Hello &lt;b&gt;Yaro&lt;/b&gt;</h1>");
}

#[test]
fn preserves_utf8_literals_and_variables() {
    let engine = Engine::new(".");
    let mut ctx = HashMap::new();
    ctx.insert("name".into(), "太郎".into());
    let out = engine
        .render_string("<h1>こんにちは {{ name }}</h1>", &ctx)
        .unwrap();
    assert_eq!(out, "<h1>こんにちは 太郎</h1>");
    // Regression: byte-as-char compile turned UTF-8 into Latin-1 mojibake.
    assert!(!out.contains('Ø'));
}

#[test]
fn render_raw_variable() {
    let engine = Engine::new(".");
    let mut ctx = HashMap::new();
    ctx.insert("html".into(), "<b>ok</b>".into());
    let out = engine.render_string("{{{ html }}}", &ctx).unwrap();
    assert_eq!(out, "<b>ok</b>");
}

#[test]
fn missing_variable_is_empty() {
    let engine = Engine::new(".");
    let out = engine
        .render_string("x={{ missing }}y", &HashMap::new())
        .unwrap();
    assert_eq!(out, "x=y");
}

#[test]
fn include_and_cache() {
    let dir = tmp_dir("inc");
    fs::write(dir.join("base.html"), "A {% include \"part.html\" %} B").unwrap();
    fs::write(dir.join("part.html"), "PART {{ name }}").unwrap();

    let engine = Engine::new(&dir);
    let mut ctx = HashMap::new();
    ctx.insert("name".into(), "X".into());
    let out = engine.render("base.html", &ctx).unwrap();
    assert_eq!(out, "A PART X B");
    let out2 = engine.render("base.html", &ctx).unwrap();
    assert_eq!(out2, "A PART X B");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn extends_and_block_override() {
    let dir = tmp_dir("ext");
    fs::write(
        dir.join("base.html"),
        "<html>{% block title %}Default{% endblock %}{% block body %}{% endblock %}</html>",
    )
    .unwrap();
    fs::write(
        dir.join("home.html"),
        "{% extends \"base.html\" %}\n{% block title %}Home{% endblock %}\n{% block body %}Hi {{ name }}{% endblock %}",
    )
    .unwrap();

    let engine = Engine::new(&dir);
    let mut ctx = HashMap::new();
    ctx.insert("name".into(), "Yaro".into());
    let out = engine.render("home.html", &ctx).unwrap();
    assert_eq!(out, "<html>HomeHi Yaro</html>");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn nested_extends_child_wins() {
    let dir = tmp_dir("nest");
    fs::write(
        dir.join("base.html"),
        "[{% block content %}base{% endblock %}]",
    )
    .unwrap();
    fs::write(
        dir.join("mid.html"),
        "{% extends \"base.html\" %}{% block content %}mid{% endblock %}",
    )
    .unwrap();
    fs::write(
        dir.join("leaf.html"),
        "{% extends \"mid.html\" %}{% block content %}leaf{% endblock %}",
    )
    .unwrap();

    let engine = Engine::new(&dir);
    let out = engine.render("leaf.html", &HashMap::new()).unwrap();
    assert_eq!(out, "[leaf]");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn block_default_when_not_overridden() {
    let dir = tmp_dir("def");
    fs::write(
        dir.join("base.html"),
        "{% block a %}A{% endblock %}-{% block b %}B{% endblock %}",
    )
    .unwrap();
    fs::write(
        dir.join("child.html"),
        "{% extends \"base.html\" %}{% block a %}X{% endblock %}",
    )
    .unwrap();

    let engine = Engine::new(&dir);
    let out = engine.render("child.html", &HashMap::new()).unwrap();
    assert_eq!(out, "X-B");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn endblock_named_and_nested_block() {
    let src = "{% block outer %}O{% block inner %}I{% endblock inner %}{% endblock outer %}";
    let engine = Engine::new(".");
    let out = engine.render_string(src, &HashMap::new()).unwrap();
    assert_eq!(out, "OI");
}

#[test]
fn extends_cycle_errors() {
    let dir = tmp_dir("cycle");
    fs::write(
        dir.join("a.html"),
        "{% extends \"b.html\" %}{% block x %}{% endblock %}",
    )
    .unwrap();
    fs::write(
        dir.join("b.html"),
        "{% extends \"a.html\" %}{% block x %}{% endblock %}",
    )
    .unwrap();
    let engine = Engine::new(&dir);
    let err = engine.render("a.html", &HashMap::new()).unwrap_err();
    assert!(err.message.contains("cycle"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn extends_not_first_errors() {
    let err = Engine::compile("hi {% extends \"b.html\" %}").unwrap_err();
    assert!(err.message.contains("first"));
}

#[test]
fn unclosed_block_errors() {
    let err = Engine::compile("{% block a %}oops").unwrap_err();
    assert!(err.message.contains("unclosed block"));
}

#[test]
fn endblock_name_mismatch_errors() {
    let err = Engine::compile("{% block a %}x{% endblock b %}").unwrap_err();
    assert!(err.message.contains("does not match"));
}

#[test]
fn reject_path_traversal() {
    let dir = tmp_dir("trav");
    let engine = Engine::new(&dir);
    let err = engine.render("../secret.html", &HashMap::new()).unwrap_err();
    assert!(err.message.contains("illegal") || err.message.contains("traversal"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn extends_path_traversal_denied() {
    let dir = tmp_dir("exttrav");
    fs::write(
        dir.join("child.html"),
        "{% extends \"../secret.html\" %}{% block a %}{% endblock %}",
    )
    .unwrap();
    let engine = Engine::new(&dir);
    let err = engine.render("child.html", &HashMap::new()).unwrap_err();
    assert!(
        err.message.contains("illegal")
            || err.message.contains("traversal")
            || err.message.contains("not found")
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn unclosed_variable_errors() {
    let err = Engine::compile("hello {{ name").unwrap_err();
    assert!(err.message.contains("unclosed"));
}
