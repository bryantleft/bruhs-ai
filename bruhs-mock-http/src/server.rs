//! The HTTP side: a thread with its own runtime accepting connections
//! (HTTP/1 and HTTP/2) until the `MockServer` drops.

use crate::{lock, Request, State};
use http_body_util::Full;
use hyper::body::Bytes;
use hyper::service::service_fn;
use hyper_util::rt::{TokioExecutor, TokioIo};
use std::convert::Infallible;
use std::sync::{Arc, Mutex};
use tokio::sync::watch;

pub(crate) fn spawn(
    listener: std::net::TcpListener,
    state: Arc<Mutex<State>>,
    stopped: watch::Receiver<()>,
) {
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("Cannot build local tokio runtime");
        runtime.block_on(serve(listener, state, stopped));
    });
}

async fn serve(
    listener: std::net::TcpListener,
    state: Arc<Mutex<State>>,
    mut stopped: watch::Receiver<()>,
) {
    listener
        .set_nonblocking(true)
        .expect("Cannot set non-blocking mode on TcpListener");
    let listener = tokio::net::TcpListener::from_std(listener).expect("Cannot upgrade TcpListener");
    loop {
        let stream = tokio::select! {
            biased;
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => stream,
                Err(_) => break,
            },
            _ = stopped.changed() => break,
        };
        let state = Arc::clone(&state);
        let mut stopped = stopped.clone();
        tokio::spawn(async move {
            let handler = service_fn(move |request| answer(Arc::clone(&state), request));
            let builder = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new());
            let connection = builder.serve_connection_with_upgrades(TokioIo::new(stream), handler);
            tokio::pin!(connection);
            tokio::select! {
                _ = connection.as_mut() => return,
                _ = stopped.changed() => connection.as_mut().graceful_shutdown(),
            }
            let _ = connection.await;
        });
    }
}

async fn answer(
    state: Arc<Mutex<State>>,
    request: hyper::Request<hyper::body::Incoming>,
) -> Result<hyper::Response<Full<Bytes>>, Infallible> {
    let request = Request::from_hyper(request).await;
    let template = lock(&state).handle(request);
    let response = template.response();
    if let Some(delay) = template.delay() {
        tokio::time::sleep(delay).await;
    }
    Ok(response)
}
