//! i18n catalog, path-prefix locale, and template `{% t %}` tests.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use yaro::http::{Method, Request};
use yaro::i18n::{text_direction, Catalog};
use yaro::template::Engine;
use yaro::App;

fn tmp(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("yaro_i18n_{}_{}", label, nanos));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn demo_i18n_project() -> PathBuf {
    let root = tmp("app");
    fs::create_dir_all(root.join("template")).unwrap();
    fs::create_dir_all(root.join("public/css")).unwrap();
    fs::create_dir_all(root.join("locale")).unwrap();
    fs::write(
        root.join("config.yml"),
        r#"
server:
  host: "127.0.0.1"
  port: 8000
static:
  dir: "public"
  url: "/public/"
template:
  dir: "template"
i18n:
  default: "en"
  dir: "locale"
"#,
    )
    .unwrap();
    fs::write(
        root.join("urls.yml"),
        "routes:\n  - path: \"/\"\n    view: \"home\"\n  - path: \"/about\"\n    view: \"about\"\n",
    )
    .unwrap();
    fs::write(
        root.join("view.yml"),
        "home:\n  template: \"home.html\"\nabout:\n  template: \"about.html\"\n",
    )
    .unwrap();
    fs::write(
        root.join("template/home.html"),
        r#"<html lang="{{ locale }}" dir="{{ dir }}"><body>{% t "welcome" %} {{ locale_prefix }}</body></html>"#,
    )
    .unwrap();
    fs::write(
        root.join("template/about.html"),
        r#"<body>{% t "about" %} path={{ path }}</body>"#,
    )
    .unwrap();
    fs::write(root.join("locale/en.yml"), "welcome: Welcome\nabout: About\n").unwrap();
    fs::write(
        root.join("locale/fa.yml"),
        "welcome: خوش آمدید\nabout: درباره\n",
    )
    .unwrap();
    fs::write(root.join("public/css/style.css"), "body{}").unwrap();
    root
}

#[test]
fn load_flatten_and_translate() {
    let dir = tmp("cat");
    fs::write(
        dir.join("en.yml"),
        "welcome: Welcome\nnav:\n  home: Home\n",
    )
    .unwrap();
    fs::write(dir.join("fa.yml"), "welcome: خوش آمدید\nnav:\n  home: خانه\n").unwrap();

    let cat = Catalog::load(&dir, "en").unwrap();
    assert_eq!(cat.get("en", "welcome"), "Welcome");
    assert_eq!(cat.get("fa", "nav.home"), "خانه");
    assert_eq!(cat.get("de", "welcome"), "Welcome");
    assert_eq!(cat.get("en", "missing"), "missing");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn interpolate_placeholders() {
    let dir = tmp("interp");
    fs::write(dir.join("en.yml"), "hello: Hello, {name}!\n").unwrap();
    let cat = Catalog::load(&dir, "en").unwrap();
    let mut ctx = HashMap::new();
    ctx.insert("name".into(), "Ada".into());
    assert_eq!(cat.translate("en", "hello", &ctx), "Hello, Ada!");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn split_path_prefix() {
    let dir = tmp("path");
    fs::write(dir.join("en.yml"), "a: A\n").unwrap();
    fs::write(dir.join("fa.yml"), "a: آ\n").unwrap();
    let cat = Catalog::load(&dir, "en").unwrap();

    assert_eq!(cat.split_path("/fa"), (Some("fa".into()), "/"));
    assert_eq!(cat.split_path("/fa/"), (Some("fa".into()), "/"));
    assert_eq!(cat.split_path("/en/about"), (Some("en".into()), "/about"));
    assert_eq!(cat.split_path("/about"), (None, "/about"));
    assert_eq!(cat.split_path("/"), (None, "/"));
    assert_eq!(cat.try_locale("en-US"), Some("en".into()));
    assert!(cat.try_locale("zz").is_none());

    let empty = Catalog::empty("en");
    assert_eq!(empty.split_path("/fa"), (None, "/fa"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn text_direction_rtl() {
    assert_eq!(text_direction("fa"), "rtl");
    assert_eq!(text_direction("en"), "ltr");
}

#[test]
fn template_t_tag_escapes_and_interpolates() {
    let dir = tmp("tpl");
    fs::write(dir.join("en.yml"), "msg: Hi <b>{name}</b>\n").unwrap();
    let cat = Catalog::load(&dir, "en").unwrap();
    let engine = Engine::new(".").with_catalog(cat);
    let mut ctx = HashMap::new();
    ctx.insert("name".into(), "Ada".into());
    let out = engine
        .render_string_in("X {% t \"msg\" %} Y", &ctx, "en")
        .unwrap();
    assert_eq!(out, "X Hi &lt;b&gt;Ada&lt;/b&gt; Y");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn app_path_prefix_locale() {
    let root = demo_i18n_project();
    let app = App::load(&root).unwrap();

    let fa = app.handle(Request {
        method: Method::Get,
        path: "/fa".into(),
        query: String::new(),
        version: "HTTP/1.1".into(),
        headers: HashMap::new(),
        body: Vec::new(),
    });
    assert_eq!(fa.status, 200);
    let body = String::from_utf8_lossy(&fa.body);
    assert!(body.contains("خوش آمدید"));
    assert!(body.contains("dir=\"rtl\""));
    assert!(body.contains("/fa"));
    assert!(fa
        .headers
        .iter()
        .any(|(k, v)| k.eq_ignore_ascii_case("Content-Language") && v == "fa"));
    assert!(fa.headers.iter().any(|(k, v)| {
        k.eq_ignore_ascii_case("Set-Cookie") && v.starts_with("lang=fa;")
    }));

    let en_about = app.handle(Request {
        method: Method::Get,
        path: "/en/about".into(),
        query: String::new(),
        version: "HTTP/1.1".into(),
        headers: HashMap::new(),
        body: Vec::new(),
    });
    assert_eq!(en_about.status, 200);
    let body = String::from_utf8_lossy(&en_about.body);
    assert!(body.contains("About"));
    assert!(body.contains("path=/about"));

    let bare = app.handle(Request {
        method: Method::Get,
        path: "/".into(),
        query: String::new(),
        version: "HTTP/1.1".into(),
        headers: HashMap::new(),
        body: Vec::new(),
    });
    assert_eq!(bare.status, 200);
    assert!(String::from_utf8_lossy(&bare.body).contains("Welcome"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn app_cookie_redirects_bare_path_to_saved_locale() {
    let root = demo_i18n_project();
    let app = App::load(&root).unwrap();

    let mut headers = HashMap::new();
    headers.insert("cookie".into(), "lang=fa".into());
    let redir = app.handle(Request {
        method: Method::Get,
        path: "/".into(),
        query: String::new(),
        version: "HTTP/1.1".into(),
        headers: headers.clone(),
        body: Vec::new(),
    });
    assert_eq!(redir.status, 302);
    assert!(redir
        .headers
        .iter()
        .any(|(k, v)| k.eq_ignore_ascii_case("Location") && v == "/fa"));

    let about = app.handle(Request {
        method: Method::Get,
        path: "/about".into(),
        query: String::new(),
        version: "HTTP/1.1".into(),
        headers,
        body: Vec::new(),
    });
    assert_eq!(about.status, 302);
    assert!(about
        .headers
        .iter()
        .any(|(k, v)| k.eq_ignore_ascii_case("Location") && v == "/fa/about"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn request_query_and_cookie_helpers() {
    let req = Request {
        method: Method::Get,
        path: "/".into(),
        query: "x=1%2B2".into(),
        version: "HTTP/1.1".into(),
        headers: {
            let mut h = HashMap::new();
            h.insert("cookie".into(), "theme=dark".into());
            h
        },
        body: Vec::new(),
    };
    assert_eq!(req.query_param("x").as_deref(), Some("1+2"));
    assert_eq!(req.cookie("theme"), Some("dark"));
}
