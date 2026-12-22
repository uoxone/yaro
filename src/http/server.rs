//! HTTP/1.1 server on hyper + tokio.

use super::request::{
    Error as RequestError, MAX_BODY_SIZE, MAX_HEADER_SIZE, MAX_HEADERS, MAX_URI_LEN, Method,
    Request,
};
use super::response::Response;
use http_body_util::{BodyExt, Full, LengthLimitError, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;
use tokio::net::TcpListener;

pub type Handler = Arc<dyn Fn(Request) -> Response + Send + Sync + 'static>;

pub struct Server {
    addr: String,
    handler: Handler,
    running: Arc<AtomicBool>,
    active: Arc<AtomicUsize>,
}

impl Server {
    pub fn new(addr: impl Into<String>, handler: Handler) -> Self {
        Self {
            addr: addr.into(),
            handler,
            running: Arc::new(AtomicBool::new(false)),
            active: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub fn addr(&self) -> &str {
        self.addr.as_str()
    }

    /// Bind and serve until [`Server::stop`] is called or the listener fails.
    pub fn serve(&self) -> Result<(), std::io::Error> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_io()
            .enable_time()
            .build()?;
        runtime.block_on(self.serve_async())
    }

    async fn serve_async(&self) -> Result<(), std::io::Error> {
        let listener = TcpListener::bind(&self.addr).await?;
        self.running.store(true, Ordering::SeqCst);

        while self.running.load(Ordering::SeqCst) {
            match tokio::time::timeout(Duration::from_millis(100), listener.accept()).await {
                Ok(Ok((stream, _))) => {
                    let handler = Arc::clone(&self.handler);
                    let active = Arc::clone(&self.active);
                    active.fetch_add(1, Ordering::SeqCst);
                    tokio::spawn(async move {
                        let io = TokioIo::new(stream);
                        let service = service_fn(move |req| {
                            let handler = Arc::clone(&handler);
                            async move { Ok::<_, Infallible>(serve_request(req, handler).await) }
                        });
                        let conn = http1::Builder::new()
                            .max_headers(MAX_HEADERS)
                            .serve_connection(io, service);
                        let _ = conn.await;
                        active.fetch_sub(1, Ordering::SeqCst);
                    });
                }
                Ok(Err(e)) => {
                    if self.running.load(Ordering::SeqCst) {
                        return Err(e);
                    }
                    break;
                }
                Err(_) => {}
            }
        }
        Ok(())
    }

    /// Serve in a background thread. Returns a handle to stop the server.
    pub fn spawn(self: &Arc<Self>) -> thread::JoinHandle<Result<(), std::io::Error>> {
        let server = Arc::clone(self);
        thread::spawn(move || server.serve())
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn active_connections(&self) -> usize {
        self.active.load(Ordering::SeqCst)
    }
}

async fn serve_request(
    req: hyper::Request<Incoming>,
    handler: Handler,
) -> hyper::Response<Full<Bytes>> {
    match to_yaro_request(req).await {
        Ok(req) => {
            let keep = req.keep_alive();
            let mut response = match tokio::task::spawn_blocking(move || {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handler(req)))
                    .unwrap_or_else(|_| Response::internal_error())
            })
            .await
            {
                Ok(res) => res,
                Err(_) => Response::internal_error(),
            };
            response.set_connection(keep);
            to_hyper_response(response)
        }
        Err(err) => {
            let mut res = super::error_page::html(err.status);
            res.set_connection(false);
            to_hyper_response(res)
        }
    }
}

async fn to_yaro_request(req: hyper::Request<Incoming>) -> Result<Request, RequestError> {
    let method = Method::parse(req.method().as_str()).ok_or_else(|| RequestError {
        message: format!("unsupported method: {}", req.method()),
        status: 405,
    })?;

    let path = req.uri().path().to_string();
    let query = req.uri().query().unwrap_or("").to_string();
    if path.len() + query.len() > MAX_URI_LEN {
        return Err(RequestError {
            message: "URI too long".into(),
            status: 414,
        });
    }
    if path.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err(RequestError {
            message: "invalid characters in URI".into(),
            status: 400,
        });
    }

    let version = match req.version() {
        hyper::Version::HTTP_10 => "HTTP/1.0",
        hyper::Version::HTTP_11 => "HTTP/1.1",
        _ => "HTTP/1.1",
    }
    .to_string();

    let mut headers = HashMap::new();
    let mut header_bytes = 0usize;
    for (name, value) in req.headers() {
        if headers.len() >= MAX_HEADERS {
            return Err(RequestError {
                message: "too many headers".into(),
                status: 431,
            });
        }
        let value = value.to_str().map_err(|_| RequestError {
            message: "malformed header".into(),
            status: 400,
        })?;
        header_bytes += name.as_str().len() + value.len();
        if header_bytes > MAX_HEADER_SIZE {
            return Err(RequestError {
                message: "headers too large".into(),
                status: 431,
            });
        }
        headers.insert(name.as_str().to_string(), value.to_string());
    }

    let collected = Limited::new(req.into_body(), MAX_BODY_SIZE)
        .collect()
        .await
        .map_err(|e| {
            if e.downcast_ref::<LengthLimitError>().is_some() {
                RequestError {
                    message: "body too large".into(),
                    status: 413,
                }
            } else {
                RequestError {
                    message: format!("failed to read body: {}", e),
                    status: 400,
                }
            }
        })?;

    Ok(Request {
        method,
        path,
        query,
        version,
        headers,
        body: collected.to_bytes().to_vec(),
    })
}

fn to_hyper_response(res: Response) -> hyper::Response<Full<Bytes>> {
    let mut builder = hyper::Response::builder().status(res.status);
    let mut has_server = false;
    let mut has_length = false;
    for (name, value) in &res.headers {
        if name.eq_ignore_ascii_case("Server") {
            has_server = true;
        }
        if name.eq_ignore_ascii_case("Content-Length") {
            has_length = true;
        }
        builder = builder.header(name.as_str(), value.as_str());
    }
    if !has_length {
        builder = builder.header("Content-Length", res.body.len().to_string());
    }
    if !has_server {
        builder = builder.header("Server", "Yaro");
    }
    builder
        .body(Full::new(Bytes::from(res.body)))
        .unwrap_or_else(|_| {
            hyper::Response::builder()
                .status(500)
                .header("Server", "Yaro")
                .body(Full::new(Bytes::from_static(b"Internal Server Error")))
                .expect("static 500 response")
        })
}
