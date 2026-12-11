//! Streams written as async code.
//!
//! [`generate`] runs an async block that hands items out through an
//! [`Emitter`], and polls it as a [`Stream`]:
//!
//! ```
//! # tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(async {
//! use futures_util::StreamExt as _;
//!
//! let numbers = bruhs_stream::generate(|out| async move {
//!     for n in 1..=3 {
//!         out.emit(n).await;
//!     }
//! });
//! assert_eq!(numbers.collect::<Vec<_>>().await, [1, 2, 3]);
//! # });
//! ```
//!
//! The stream behaves like one built with `async-stream`'s `stream!`, which
//! it replaced:
//!
//! - **Lazy.** The body does not start until the stream is first polled.
//! - **One item at a time.** `emit(item).await` hands `item` to the poll
//!   that is running and suspends the body until the stream is polled again,
//!   so the body never runs ahead of its consumer.
//! - **Cancelled on drop.** Dropping the stream drops the body where it is
//!   suspended, with its locals; nothing keeps running in the background.
//! - **Ends with the body.** When the body returns (or falls off its end)
//!   the stream yields `None`, and keeps yielding `None` after that.
//!
//! A stream of `Result`s that ends at the first error (`try_stream!` with
//! `?`) is an `emit(Err(error)).await` followed by `return`.
//!
//! The [`Emitter`] belongs to the body: emitting from another task, or from
//! two futures the body polls at once, is not supported (the second item
//! waits until the first is taken).

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};

use futures_core::{FusedStream, Stream};

/// A [`Stream`] of the items `body` emits; see the [crate docs](crate).
///
/// `body` is called right away to build its future, so write it as
/// `|out| async move { … }` and keep the work inside the async block, where
/// it waits for the first poll.
pub fn generate<T, F, Fut>(body: F) -> Generator<T, Fut>
where
    F: FnOnce(Emitter<T>) -> Fut,
    Fut: Future<Output = ()>,
{
    let slot = Arc::new(Slot(Mutex::new(None)));
    let body = body(Emitter { slot: slot.clone() });
    Generator {
        slot,
        body: Some(Box::pin(body)),
    }
}

/// Hands items from a [`generate`] body to its stream.
pub struct Emitter<T> {
    slot: Arc<Slot<T>>,
}

impl<T> Emitter<T> {
    /// Yields `item` from the stream. Completes once the stream has handed
    /// `item` out and is polled again; the body is dropped instead if the
    /// stream is.
    pub fn emit(&self, item: T) -> Emit<'_, T> {
        Emit {
            slot: &self.slot,
            item: Some(item),
        }
    }
}

impl<T> std::fmt::Debug for Emitter<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Emitter").finish_non_exhaustive()
    }
}

/// The future [`Emitter::emit`] returns.
#[must_use = "an item is emitted only when this future is awaited"]
pub struct Emit<'a, T> {
    slot: &'a Slot<T>,
    item: Option<T>,
}

// `Emit` never pins `item` (it is only moved out), so it can be `Unpin`
// whatever `T` is.
impl<T> Unpin for Emit<'_, T> {}

impl<T> Future for Emit<'_, T> {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<()> {
        let Some(item) = self.item.take() else {
            // Handed out on an earlier poll; the stream has been polled
            // again since, so the body carries on.
            return Poll::Ready(());
        };
        // The stream returns `Ready(Some(item))` from this very poll, so no
        // wakeup is needed: its consumer polls again when it wants more.
        if let Some(item) = self.slot.put(item) {
            // The slot still holds an item from another emit in this poll;
            // try again on the next one.
            self.item = Some(item);
        }
        Poll::Pending
    }
}

/// The stream [`generate`] returns.
#[must_use = "streams do nothing unless polled"]
pub struct Generator<T, Fut> {
    slot: Arc<Slot<T>>,
    /// `None` once the body has finished.
    body: Option<Pin<Box<Fut>>>,
}

impl<T, Fut> std::fmt::Debug for Generator<T, Fut> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Generator")
            .field("finished", &self.body.is_none())
            .finish_non_exhaustive()
    }
}

impl<T, Fut: Future<Output = ()>> Stream for Generator<T, Fut> {
    type Item = T;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<T>> {
        let Some(body) = self.body.as_mut() else {
            return Poll::Ready(None);
        };
        let finished = body.as_mut().poll(cx).is_ready();
        if finished {
            self.body = None;
        }
        if let Some(item) = self.slot.take() {
            Poll::Ready(Some(item))
        } else if finished {
            Poll::Ready(None)
        } else {
            Poll::Pending
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        if self.body.is_none() {
            (0, Some(0))
        } else {
            (0, None)
        }
    }
}

impl<T, Fut: Future<Output = ()>> FusedStream for Generator<T, Fut> {
    fn is_terminated(&self) -> bool {
        self.body.is_none()
    }
}

/// The one item in flight between an [`Emit`] and the stream's poll.
struct Slot<T>(Mutex<Option<T>>);

impl<T> Slot<T> {
    /// Stores `item`, or gives it back if the slot is taken.
    fn put(&self, item: T) -> Option<T> {
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.is_some() {
            return Some(item);
        }
        *slot = Some(item);
        None
    }

    fn take(&self) -> Option<T> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

#[cfg(feature = "tokio-io")]
mod read_chunks;
#[cfg(feature = "tokio-io")]
pub use read_chunks::read_chunks;

#[cfg(test)]
mod tests;
