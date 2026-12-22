//! View renderer tests.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use yaro::config::{RouteConfig, ServerConfig, StaticConfig, TemplateConfig, ViewConfig};
use yaro::i18n::I18nConfig;
use yaro::view::ViewRenderer;
use yaro::Config;

fn project() -> (PathBuf, Arc<Config>) {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("yaro_view_{}", nanos));
    fs::create_dir_all(root.join("template")).unwrap();
    fs::write(
        root.join("template/home.html"),
        "<h1>Welcome {{ title }}</h1>",
    )
    .unwrap();

    let mut views = HashMap::new();
    views.insert(
        "home".into(),
        ViewConfig {
            template: "home.html".into(),
        },
    );

    let cfg = Arc::new(Config {
        root: root.clone(),
        server: ServerConfig {
            host: "127.0.0.1".into(),
            port: 8000,
        },
        static_files: StaticConfig {
            dir: root.join("public"),
            url: "/public/".into(),
        },
        template: TemplateConfig {
            dir: root.join("template"),
        },
        i18n: I18nConfig {
            dir: root.join("locale"),
            default: "en".into(),
        },
        routes: vec![RouteConfig {
            path: "/".into(),
            view: "home".into(),
        }],
        views,
    });
    (root, cfg)
}

#[test]
fn render_view_with_context() {
    let (root, cfg) = project();
    let views = ViewRenderer::new(cfg).unwrap();
    let mut ctx = HashMap::new();
    ctx.insert("title".into(), "Yaro".into());
    let res = views.render("home", &ctx, "en").unwrap();
    assert_eq!(res.status, 200);
    assert_eq!(String::from_utf8_lossy(&res.body), "<h1>Welcome Yaro</h1>");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn unknown_view_500() {
    let (root, cfg) = project();
    let views = ViewRenderer::new(cfg).unwrap();
    let err = views.render_default("missing").unwrap_err();
    assert_eq!(err.status, 500);
    let _ = fs::remove_dir_all(&root);
}
