//! Yaro — full-stack web framework for Rust.
//!
//! YAML routes and views, HTML templates, static files, i18n, and a
//! `create` / `run` / `build` CLI. HTTP/1.1 is served with hyper on Tokio.

pub mod app;
pub mod cli;
pub mod config;
pub mod http;
pub mod i18n;
pub mod router;
pub mod static_files;
pub mod template;
pub mod view;
pub mod yaml;

pub use app::App;
pub use config::Config;
pub use http::{Method, Request, Response, Server};
pub use i18n::{Catalog, I18nConfig};
pub use router::Router;
pub use yaml::{Value, parse as parse_yaml};
