//! The HTTP responses kagami sends, in one place so every route answers alike.

use bytes::Bytes;
use http::{StatusCode, header};
use http_body_util::Full;

pub type Response = http::Response<Full<Bytes>>;

pub const TEXT: &str = "text/plain; charset=utf-8";
pub const JSON: &str = "application/json";
pub const BINARY: &str = "application/octet-stream";

pub fn ok(content_type: &'static str, body: impl Into<Bytes>) -> Response {
    build(StatusCode::OK, content_type, body.into())
}

pub fn ok_tagged(content_type: &'static str, etag: &str, body: Bytes) -> Response {
    let mut response = build(StatusCode::OK, content_type, body);
    insert_etag(&mut response, etag);
    response
}

pub fn not_modified(etag: &str) -> Response {
    let mut response = build(StatusCode::NOT_MODIFIED, TEXT, Bytes::new());
    insert_etag(&mut response, etag);
    response
}

pub fn error(status: StatusCode, message: impl Into<String>) -> Response {
    build(status, TEXT, Bytes::from(message.into() + "\n"))
}

fn build(status: StatusCode, content_type: &'static str, body: Bytes) -> Response {
    let mut response = http::Response::new(Full::new(body));
    *response.status_mut() = status;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static(content_type),
    );
    response
}

fn insert_etag(response: &mut Response, etag: &str) {
    let value = header::HeaderValue::from_str(etag).expect("etags are quoted hex");
    response.headers_mut().insert(header::ETAG, value);
}
