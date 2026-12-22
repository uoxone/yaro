//! Router resolution tests.

use yaro::config::RouteConfig;
use yaro::Router;

fn sample() -> Router {
    Router::new(vec![
        RouteConfig {
            path: "/".into(),
            view: "home".into(),
        },
        RouteConfig {
            path: "/about".into(),
            view: "about".into(),
        },
    ])
}

#[test]
fn resolve_exact() {
    let r = sample();
    assert_eq!(r.resolve("/"), Some("home"));
    assert_eq!(r.resolve("/about"), Some("about"));
    assert_eq!(r.resolve("/missing"), None);
}

#[test]
fn trailing_slash_normalization() {
    let r = sample();
    assert_eq!(r.resolve("/about/"), Some("about"));
}

#[test]
fn root_not_stripped() {
    let r = sample();
    assert_eq!(r.resolve("/"), Some("home"));
}
