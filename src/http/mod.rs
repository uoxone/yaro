//! HTTP/1.1 server: hyper parses and writes the protocol; Yaro handlers stay sync.

pub mod error_page;
mod request;
mod response;
mod server;

pub use request::{Error as RequestError, Method, Request};
pub use response::Response;
pub use server::{Handler, Server};
