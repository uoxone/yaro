//! HTTP/1.1 server on `hyper` + Tokio.
//!
//! Flow for each connection:
//! 1. Tokio accepts the TCP socket
//! 2. `hyper` parses HTTP/1.1 and writes the response
//! 3. Yaro maps that into `Request`, runs the sync handler, maps `Response` back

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
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;
use tokio::net::TcpListener;

pub type Handler = Arc<dyn Fn(Request) -> Response + Send + Sync + 'static>;

pub struct Server {
    addr: String,
    handler: Handler,
    running: Arc<AtomicBool>,
}

impl Server {
    pub fn new(addr: impl Into<String>, handler: Handler) -> Self {
        Self {
            addr: addr.into(),
            handler,
            running: Arc::new(AtomicBool::new(false)),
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
        runtime.block_on(self.accept_loop())
    }

    async fn accept_loop(&self) -> Result<(), std::io::Error> {
        let listener = TcpListener::bind(&self.addr).await?;
        self.running.store(true, Ordering::SeqCst);

        while self.running.load(Ordering::SeqCst) {
            // Short timeout so `stop()` is noticed without a busy loop.
            match tokio::time::timeout(Duration::from_millis(100), listener.accept()).await {
                Ok(Ok((stream, _))) => self.spawn_connection(stream),
                Ok(Err(e)) if self.running.load(Ordering::SeqCst) => return Err(e),
                Ok(Err(_)) => break,
                Err(_) => {}
            }
        }
        Ok(())
    }

    /// One Tokio task per connection. `hyper` owns keep-alive on that socket.
    fn spawn_connection(&self, stream: tokio::net::TcpStream) {
        let handler = Arc::clone(&self.handler);
        tokio::spawn(async move {
            let io = TokioIo::new(stream);
            let service = service_fn(move |req| {
                let handler = Arc::clone(&handler);
                async move { Ok::<_, Infallible>(serve_request(req, handler).await) }
            });
            let _ = http1::Builder::new()
                .max_headers(MAX_HEADERS)
                .serve_connection(io, service)
                .await;
        });
    }

    /// Serve in a background thread. Returns a handle to stop the server.
    pub fn spawn(self: &Arc<Self>) -> thread::JoinHandle<Result<(), std::io::Error>> {
        let server = Arc::clone(self);
        thread::spawn(move || server.serve())
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
    }
}

/// Parse with `hyper`, run the Yaro handler, write the Yaro response.
async fn serve_request(
    req: hyper::Request<Incoming>,
    handler: Handler,
) -> hyper::Response<Full<Bytes>> {
    let req = match read_request(req).await {
        Ok(req) => req,
        Err(err) => {
            let mut res = super::error_page::html(err.status);
            res.set_connection(false);
            return write_response(res);
        }
    };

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
    write_response(response)
}

/// Copy a parsed `hyper` request into Yaro's `Request`, applying size limits.
async fn read_request(req: hyper::Request<Incoming>) -> Result<Request, RequestError> {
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
        _ => "HTTP/1.1",
    }
    .to_string();

    let headers = copy_headers(req.headers())?;
    let body = Limited::new(req.into_body(), MAX_BODY_SIZE)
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
        })?
        .to_bytes()
        .to_vec();

    Ok(Request {
        method,
        path,
        query,
        version,
        headers,
        body,
    })
}

fn copy_headers(src: &hyper::HeaderMap) -> Result<HashMap<String, String>, RequestError> {
    let mut headers = HashMap::new();
    let mut bytes = 0usize;
    for (name, value) in src {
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
        bytes += name.as_str().len() + value.len();
        if bytes > MAX_HEADER_SIZE {
            return Err(RequestError {
                message: "headers too large".into(),
                status: 431,
            });
        }
        // `hyper` already lowercases header names.
        headers.insert(name.as_str().to_string(), value.to_string());
    }
    Ok(headers)
}

fn write_response(res: Response) -> hyper::Response<Full<Bytes>> {
    let mut builder = hyper::Response::builder()
        .status(res.status)
        .header("Content-Length", res.body.len())
        .header("Server", "Yaro");
    for (name, value) in &res.headers {
        if name.eq_ignore_ascii_case("Content-Length") || name.eq_ignore_ascii_case("Server") {
            continue;
        }
        builder = builder.header(name.as_str(), value.as_str());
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
