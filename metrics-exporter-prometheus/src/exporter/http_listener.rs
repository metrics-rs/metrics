use std::{future::Future, io, net::SocketAddr, time::Duration};

use http_body_util::Full;
#[cfg(feature = "protobuf")]
use hyper::header::ACCEPT;
use hyper::{
    body::{Bytes, Incoming},
    header::{HeaderValue, CONTENT_TYPE},
    server::conn::http1::Builder as HyperHttpBuilder,
    service::service_fn,
    Request, Response, StatusCode,
};
use hyper_util::rt::TokioIo;
use ipnet::IpNet;
#[cfg(feature = "uds-listener")]
use std::path::PathBuf;
use tokio::net::{TcpListener, TcpStream};
#[cfg(feature = "uds-listener")]
use tokio::net::{UnixListener, UnixStream};
use tracing::warn;

use crate::{common::BuildError, ExporterFuture, PrometheusHandle};

struct HttpListeningExporter {
    handle: PrometheusHandle,
    allowed_addresses: Option<Vec<IpNet>>,
    listener_type: ListenerType,
}

enum ListenerType {
    Tcp(TcpListener),
    #[cfg(feature = "uds-listener")]
    Uds(UnixListener),
}

/// How long to wait before accepting again when the listener itself is failing.
const ACCEPT_ERROR_BACKOFF: Duration = Duration::from_secs(1);

/// Error type for HTTP listening.
#[derive(Debug)]
pub enum HttpListeningError {
    Hyper(hyper::Error),
    Io(std::io::Error),
}

impl HttpListeningExporter {
    pub async fn serve(&self) -> Result<(), HttpListeningError> {
        match &self.listener_type {
            ListenerType::Tcp(listener) => {
                self.serve_tcp(listener).await.map_err(HttpListeningError::Hyper)
            }
            #[cfg(feature = "uds-listener")]
            ListenerType::Uds(listener) => {
                self.serve_uds(listener).await.map_err(HttpListeningError::Io)
            }
        }
    }

    async fn serve_tcp(&self, listener: &TcpListener) -> Result<(), hyper::Error> {
        loop {
            let stream =
                next_connection(|| async { listener.accept().await.map(|(stream, _)| stream) })
                    .await;
            self.process_tcp_stream(stream);
        }
    }

    fn process_tcp_stream(&self, stream: TcpStream) {
        let is_allowed = self.check_tcp_allowed(&stream);
        let handle = self.handle.clone();
        let service =
            service_fn(move |req| Self::handle_http_request(is_allowed, handle.clone(), req));

        tokio::spawn(async move {
            if let Err(err) =
                HyperHttpBuilder::new().serve_connection(TokioIo::new(stream), service).await
            {
                warn!(error = ?err, "Error serving connection.");
            }
        });
    }

    fn check_tcp_allowed(&self, stream: &TcpStream) -> bool {
        let Some(addrs) = &self.allowed_addresses else {
            // No allowed addresses specified, so everything is allowed
            return true;
        };
        stream.peer_addr().map_or_else(
            |e| {
                warn!(error = ?e, "Error obtaining remote address.");
                false
            },
            |peer_addr| {
                let remote_ip = peer_addr.ip();
                addrs.iter().any(|addr| addr.contains(&remote_ip))
            },
        )
    }

    #[cfg(feature = "uds-listener")]
    async fn serve_uds(&self, listener: &UnixListener) -> Result<(), std::io::Error> {
        loop {
            let stream =
                next_connection(|| async { listener.accept().await.map(|(stream, _)| stream) })
                    .await;
            self.process_uds_stream(stream);
        }
    }

    #[cfg(feature = "uds-listener")]
    fn process_uds_stream(&self, stream: UnixStream) {
        let handle = self.handle.clone();
        let service = service_fn(move |req| Self::handle_http_request(true, handle.clone(), req));

        tokio::spawn(async move {
            if let Err(err) =
                HyperHttpBuilder::new().serve_connection(TokioIo::new(stream), service).await
            {
                warn!(error = ?err, "Error serving connection.");
            }
        });
    }

    async fn handle_http_request(
        is_allowed: bool,
        handle: PrometheusHandle,
        req: Request<Incoming>,
    ) -> Result<Response<Full<Bytes>>, hyper::Error> {
        if !is_allowed {
            return Ok(Response::builder()
                .status(StatusCode::FORBIDDEN)
                .body(Full::<Bytes>::default())
                .unwrap());
        }

        if req.uri().path() == "/health" {
            let mut response = Response::new("OK".into());
            response.headers_mut().append(CONTENT_TYPE, HeaderValue::from_static("text/plain"));
            return Ok(response);
        }

        // Check content negotiation for metrics endpoint
        let response_format = Self::negotiate_content_type(&req);
        let (body, content_type) = match response_format {
            #[cfg(feature = "protobuf")]
            ResponseFormat::Protobuf => {
                let data =
                    tokio::task::spawn_blocking(move || handle.render_protobuf()).await.unwrap();
                (data.into(), crate::protobuf::PROTOBUF_CONTENT_TYPE)
            }
            ResponseFormat::Text => {
                let data = tokio::task::spawn_blocking(move || handle.render()).await.unwrap();
                (data.into(), "text/plain")
            }
        };

        let mut response = Response::new(body);
        response.headers_mut().append(CONTENT_TYPE, HeaderValue::from_static(content_type));
        Ok(response)
    }

    fn negotiate_content_type(req: &Request<Incoming>) -> ResponseFormat {
        #[cfg(feature = "protobuf")]
        {
            let accept_header =
                req.headers().get(ACCEPT).and_then(|value| value.to_str().ok()).unwrap_or("");

            for mime_type in mime::MimeIter::new(accept_header).flatten() {
                if mime_type.type_() == "application"
                    && (mime_type.subtype() == "vnd.google.protobuf"
                        || mime_type.subtype() == "x-protobuf")
                {
                    return ResponseFormat::Protobuf;
                }
            }
        }

        #[cfg(not(feature = "protobuf"))]
        let _ = req;

        ResponseFormat::Text
    }
}

/// Waits for the next connection, retrying when accepting one fails.
///
/// Errors that concern a single connection are retried right away. Anything else, such as running
/// out of file descriptors, leaves the pending connection queued: the listener stays readable and
/// accepting fails again at once, so those are only retried after [`ACCEPT_ERROR_BACKOFF`].
async fn next_connection<S, Fut>(mut accept: impl FnMut() -> Fut) -> S
where
    Fut: Future<Output = io::Result<S>>,
{
    loop {
        match accept().await {
            Ok(stream) => return stream,
            Err(e) if is_connection_error(&e) => {
                warn!(error = ?e, "Error accepting connection. Ignoring request.");
            }
            Err(e) => {
                warn!(error = ?e, "Error accepting connection. Retrying in {:?}.", ACCEPT_ERROR_BACKOFF);
                tokio::time::sleep(ACCEPT_ERROR_BACKOFF).await;
            }
        }
    }
}

fn is_connection_error(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::ConnectionAborted
            | io::ErrorKind::ConnectionRefused
            | io::ErrorKind::ConnectionReset
    )
}

#[derive(Debug, Clone, Copy)]
enum ResponseFormat {
    Text,
    #[cfg(feature = "protobuf")]
    Protobuf,
}

/// Creates an `ExporterFuture` implementing a http listener that serves prometheus metrics.
///
/// # Errors
/// Will return Err if it cannot bind to the listen address
pub(crate) fn new_http_listener(
    handle: PrometheusHandle,
    listen_address: SocketAddr,
    allowed_addresses: Option<Vec<IpNet>>,
) -> Result<ExporterFuture, BuildError> {
    let listener = std::net::TcpListener::bind(listen_address)
        .and_then(|listener| {
            listener.set_nonblocking(true)?;
            Ok(listener)
        })
        .map_err(|e| BuildError::FailedToCreateHTTPListener(e.to_string()))?;
    let listener = TcpListener::from_std(listener).unwrap();

    let exporter = HttpListeningExporter {
        handle,
        allowed_addresses,
        listener_type: ListenerType::Tcp(listener),
    };

    Ok(Box::pin(async move { exporter.serve().await.map_err(super::ExporterError::HttpListener) }))
}

/// Creates an `ExporterFuture` implementing a http listener that serves prometheus metrics.
/// Binds a Unix Domain socket on the specified `listen_path`
///
/// # Errors
/// Will return Err if it cannot bind to the listen path
#[cfg(feature = "uds-listener")]
pub(crate) fn new_http_uds_listener(
    handle: PrometheusHandle,
    listen_path: PathBuf,
) -> Result<ExporterFuture, BuildError> {
    if listen_path.exists() {
        std::fs::remove_file(&listen_path)
            .map_err(|e| BuildError::FailedToCreateHTTPListener(e.to_string()))?;
    }
    let listener = UnixListener::bind(listen_path)
        .map_err(|e| BuildError::FailedToCreateHTTPListener(e.to_string()))?;
    let exporter = HttpListeningExporter {
        handle,
        allowed_addresses: None,
        listener_type: ListenerType::Uds(listener),
    };

    Ok(Box::pin(async move { exporter.serve().await.map_err(super::ExporterError::HttpListener) }))
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, collections::VecDeque, time::Instant};

    use super::*;

    /// Runs `next_connection` against a listener that gives `results` in order, and returns the
    /// accepted connection, how many times it was asked for one, and how long that took.
    fn accept_from(results: Vec<io::Result<u8>>) -> (u8, usize, Duration) {
        let total = results.len();
        let results = RefCell::new(VecDeque::from(results));
        let runtime = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();

        let started = Instant::now();
        let accepted = runtime.block_on(next_connection(|| {
            let result = results.borrow_mut().pop_front().expect("accepted after a success");
            async move { result }
        }));
        let attempts = total - results.borrow().len();

        (accepted, attempts, started.elapsed())
    }

    #[test]
    fn connection_errors_are_retried_immediately() {
        let (accepted, attempts, elapsed) = accept_from(vec![
            Err(io::ErrorKind::ConnectionAborted.into()),
            Err(io::ErrorKind::ConnectionRefused.into()),
            Err(io::ErrorKind::ConnectionReset.into()),
            Ok(1),
        ]);

        assert_eq!((accepted, attempts), (1, 4));
        assert!(elapsed < ACCEPT_ERROR_BACKOFF, "backed off for {:?}", elapsed);
    }

    #[test]
    fn listener_errors_are_retried_after_a_backoff() {
        // What `accept` keeps returning while the process is out of file descriptors.
        let (accepted, attempts, elapsed) =
            accept_from(vec![Err(io::Error::other("too many open files")), Ok(1), Ok(2)]);

        assert_eq!((accepted, attempts), (1, 2));
        assert!(elapsed >= ACCEPT_ERROR_BACKOFF, "only waited {:?}", elapsed);
    }
}
