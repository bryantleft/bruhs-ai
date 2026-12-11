use super::*;
use futures_util::StreamExt as _;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Waker;

/// Polls `stream` once with a waker that does nothing.
fn poll_once<S: Stream + Unpin>(stream: &mut S) -> Poll<Option<S::Item>> {
    stream.poll_next_unpin(&mut Context::from_waker(Waker::noop()))
}

/// Sets its flag when dropped, to see when a body's locals go.
struct DropFlag(Arc<AtomicUsize>);

impl Drop for DropFlag {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[tokio::test]
async fn yields_items_in_order_then_ends_for_good() {
    let mut stream = generate(|out| async move {
        out.emit(1).await;
        out.emit(2).await;
        out.emit(3).await;
    });
    assert_eq!(stream.size_hint(), (0, None));
    assert!(!stream.is_terminated());
    assert_eq!(stream.next().await, Some(1));
    assert_eq!(stream.next().await, Some(2));
    assert_eq!(stream.next().await, Some(3));
    assert_eq!(stream.next().await, None);
    assert!(stream.is_terminated());
    assert_eq!(stream.size_hint(), (0, Some(0)));
    assert_eq!(stream.next().await, None, "fused");
}

#[test]
fn the_body_waits_for_the_first_poll() {
    let started = Arc::new(AtomicUsize::new(0));
    let seen = started.clone();
    let mut stream = generate(|out| async move {
        seen.fetch_add(1, Ordering::SeqCst);
        out.emit(()).await;
    });
    assert_eq!(started.load(Ordering::SeqCst), 0, "built, not started");
    assert_eq!(poll_once(&mut stream), Poll::Ready(Some(())));
    assert_eq!(started.load(Ordering::SeqCst), 1);
}

#[test]
fn the_body_does_not_run_ahead_of_its_consumer() {
    let steps = Arc::new(AtomicUsize::new(0));
    let seen = steps.clone();
    let mut stream = generate(|out| async move {
        for n in 0..3 {
            seen.fetch_add(1, Ordering::SeqCst);
            out.emit(n).await;
        }
        seen.fetch_add(1, Ordering::SeqCst);
    });
    for n in 0..3 {
        assert_eq!(poll_once(&mut stream), Poll::Ready(Some(n)));
        assert_eq!(steps.load(Ordering::SeqCst), n + 1, "stopped at emit {n}");
    }
    assert_eq!(poll_once(&mut stream), Poll::Ready(None));
    assert_eq!(steps.load(Ordering::SeqCst), 4);
}

#[test]
fn dropping_the_stream_drops_the_suspended_body() {
    let dropped = Arc::new(AtomicUsize::new(0));
    let after = Arc::new(AtomicUsize::new(0));
    let (flag, reached) = (DropFlag(dropped.clone()), after.clone());
    let mut stream = generate(|out| async move {
        let _flag = flag;
        out.emit(1).await;
        reached.fetch_add(1, Ordering::SeqCst);
        out.emit(2).await;
    });
    assert_eq!(poll_once(&mut stream), Poll::Ready(Some(1)));
    assert_eq!(dropped.load(Ordering::SeqCst), 0);
    drop(stream);
    assert_eq!(dropped.load(Ordering::SeqCst), 1, "locals dropped with it");
    assert_eq!(
        after.load(Ordering::SeqCst),
        0,
        "nothing ran after the emit"
    );
}

#[test]
fn dropping_an_unpolled_stream_drops_what_the_body_captured() {
    let dropped = Arc::new(AtomicUsize::new(0));
    let flag = DropFlag(dropped.clone());
    let stream = generate(|out| async move {
        let _flag = flag;
        out.emit(()).await;
    });
    drop(stream);
    assert_eq!(dropped.load(Ordering::SeqCst), 1);
}

#[test]
fn the_body_is_dropped_as_soon_as_it_finishes() {
    let dropped = Arc::new(AtomicUsize::new(0));
    let flag = DropFlag(dropped.clone());
    let mut stream = generate(|out| async move {
        let _flag = flag;
        out.emit(()).await;
    });
    assert_eq!(poll_once(&mut stream), Poll::Ready(Some(())));
    assert_eq!(dropped.load(Ordering::SeqCst), 0);
    assert_eq!(poll_once(&mut stream), Poll::Ready(None));
    assert_eq!(dropped.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_pending_body_leaves_the_stream_pending_until_woken() {
    let (send, receive) = tokio::sync::oneshot::channel::<u8>();
    let mut stream = generate(|out| async move {
        if let Ok(value) = receive.await {
            out.emit(value).await;
        }
    });
    assert_eq!(poll_once(&mut stream), Poll::Pending);
    assert!(!stream.is_terminated());
    let next = tokio::spawn(async move { (stream.next().await, stream.next().await) });
    tokio::task::yield_now().await;
    send.send(7).unwrap();
    assert_eq!(next.await.unwrap(), (Some(7), None));
}

#[tokio::test]
async fn an_early_return_ends_the_stream() {
    let stream = generate(|out| async move {
        for n in 0.. {
            if n == 2 {
                return;
            }
            out.emit(n).await;
        }
    });
    assert_eq!(stream.collect::<Vec<_>>().await, [0, 1]);
}

/// The `try_stream!` shape: the first error is the last item.
#[tokio::test]
async fn an_error_then_return_ends_after_the_error() {
    let dropped = Arc::new(AtomicUsize::new(0));
    let flag = DropFlag(dropped.clone());
    let seen = dropped.clone();
    let mut stream = generate(|out| async move {
        let _flag = flag;
        for step in [Ok(1), Ok(2), Err("broken"), Ok(3)] {
            match step {
                Ok(value) => out.emit(Ok(value)).await,
                Err(error) => {
                    out.emit(Err(error)).await;
                    return;
                }
            }
        }
    });
    assert_eq!(stream.next().await, Some(Ok(1)));
    assert_eq!(stream.next().await, Some(Ok(2)));
    assert_eq!(stream.next().await, Some(Err("broken")));
    assert_eq!(
        seen.load(Ordering::SeqCst),
        0,
        "locals live until the next poll"
    );
    assert_eq!(stream.next().await, None);
    assert_eq!(seen.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn an_empty_body_ends_at_once() {
    let mut stream = generate(|_out: Emitter<u8>| async move {});
    assert_eq!(stream.next().await, None);
}

/// Two emits polled at once (here by `join`) hand out one item per poll,
/// the second on the poll after the first.
#[test]
fn concurrent_emits_take_turns() {
    let mut stream = generate(|out| async move {
        let ((), ()) = futures_util::future::join(out.emit(1), out.emit(2)).await;
    });
    assert_eq!(poll_once(&mut stream), Poll::Ready(Some(1)));
    assert_eq!(poll_once(&mut stream), Poll::Ready(Some(2)));
    assert_eq!(poll_once(&mut stream), Poll::Ready(None));
}

#[tokio::test]
async fn runs_on_another_task() {
    fn assert_send<S: Send + 'static>(stream: S) -> S {
        stream
    }
    let (send, mut receive) = tokio::sync::mpsc::channel::<String>(1);
    let stream = assert_send(generate(|out| async move {
        while let Some(text) = receive.recv().await {
            out.emit(text).await;
        }
    }));
    let collected = tokio::spawn(stream.collect::<Vec<_>>());
    send.send("a".into()).await.unwrap();
    send.send("b".into()).await.unwrap();
    drop(send);
    assert_eq!(collected.await.unwrap(), ["a", "b"]);
}
