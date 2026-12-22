//! Application wiring: config + router + views + static files + i18n.

use crate::config::Config;
use crate::http::error_page;
use crate::http::{Method, Request, Response, Server};
use crate::i18n::text_direction;
use crate::router::Router;
use crate::static_files::StaticServer;
use crate::view::ViewRenderer;
use std::collections::HashMap;
use std::sync::Arc;

const LANG_COOKIE_MAX_AGE: &str = "31536000"; // 1 year

pub struct App {
    pub config: Arc<Config>,
    pub router: Arc<Router>,
    pub views: Arc<ViewRenderer>,
    pub static_files: Arc<StaticServer>,
}

impl App {
    pub fn load(root: impl AsRef<std::path::Path>) -> Result<Arc<App>, crate::config::Error> {
        let config = Config::load(root)?;
        let router = Arc::new(Router::from_configs(&config.routes));
        let views = Arc::new(ViewRenderer::new(Arc::clone(&config))?);
        let static_files = Arc::new(StaticServer::new(
            config.static_files.dir.clone(),
            config.static_files.url.clone(),
        ));
        Ok(Arc::new(App {
            config,
            router,
            views,
            static_files,
        }))
    }

    pub fn handle(&self, req: Request) -> Response {
        match req.method {
            Method::Get | Method::Head | Method::Post => {}
            _ => {
                return error_page::render(self.views.engine(), 405, "")
                    .header("Allow", "GET, HEAD, POST");
            }
        }

        if self.static_files.matches(&req.path) {
            return match self.static_files.serve(&req.path) {
                Ok(mut res) => {
                    if req.method == Method::Head {
                        clear_body(&mut res);
                    }
                    res
                }
                Err(e) => error_page::render(self.views.engine(), e.status, &e.message),
            };
        }

        let catalog = self.views.catalog();
        let (path_locale, logical) = catalog.split_path(&req.path);

        // Remembered preference: bare `/` → `/fa` when cookie says fa.
        if path_locale.is_none() && !catalog.locales().is_empty() {
            if let Some(saved) = req.cookie("lang").and_then(|c| catalog.try_locale(c)) {
                return redirect(&locale_url(&saved, logical));
            }
        }

        let locale = path_locale.unwrap_or_else(|| catalog.default_locale().to_string());

        match self.router.resolve(logical) {
            Some(view_name) => {
                let ctx = build_context(&req, logical, &locale, catalog.locales().is_empty());
                match self.views.render(view_name, &ctx, &locale) {
                    Ok(mut res) => {
                        res = res.header("Content-Language", locale.clone());
                        if !catalog.locales().is_empty() {
                            res = res.header(
                                "Set-Cookie",
                                format!(
                                    "lang={}; Path=/; SameSite=Lax; Max-Age={}",
                                    locale, LANG_COOKIE_MAX_AGE
                                ),
                            );
                        }
                        if req.method == Method::Head {
                            clear_body(&mut res);
                        }
                        res
                    }
                    Err(err_res) => err_res,
                }
            }
            None => error_page::render(self.views.engine(), 404, ""),
        }
    }

    pub fn listen_addr(&self) -> String {
        self.config.listen_addr()
    }

    pub fn serve(self: &Arc<Self>) -> Result<(), std::io::Error> {
        let app = Arc::clone(self);
        let handler = Arc::new(move |req: Request| app.handle(req));
        let server = Server::new(self.listen_addr(), handler);
        println!("Yaro listening on http://{}", self.listen_addr());
        server.serve()
    }
}

fn locale_url(locale: &str, logical: &str) -> String {
    if logical == "/" {
        format!("/{}", locale)
    } else {
        format!("/{}{}", locale, logical)
    }
}

fn redirect(to: &str) -> Response {
    Response::new(302)
        .header("Location", to)
        .header("Content-Length", "0")
}

fn clear_body(res: &mut Response) {
    let len = res.body.len();
    res.body.clear();
    res.headers
        .retain(|(k, _)| !k.eq_ignore_ascii_case("Content-Length"));
    res.headers
        .push(("Content-Length".into(), len.to_string()));
}

fn build_context(
    req: &Request,
    logical_path: &str,
    locale: &str,
    no_catalog: bool,
) -> HashMap<String, String> {
    let mut ctx = HashMap::new();
    ctx.insert("path".into(), logical_path.to_string());
    ctx.insert("method".into(), req.method.to_string());
    ctx.insert("query".into(), req.query.clone());
    ctx.insert("locale".into(), locale.to_string());
    ctx.insert("lang".into(), locale.to_string());
    ctx.insert("dir".into(), text_direction(locale).to_string());
    let prefix = if no_catalog {
        String::new()
    } else {
        format!("/{}", locale)
    };
    ctx.insert("locale_prefix".into(), prefix);
    ctx
}
