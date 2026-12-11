//! A reader's bytes as a stream of chunks, for streaming HTTP bodies.

use crate::{generate, Generator};
use bytes::Bytes;
use std::future::Future;
use std::io;
use tokio::io::{AsyncRead, AsyncReadExt as _};

/// Reads `reader` to its end as a stream of [`Bytes`] chunks.
///
/// This is `tokio_util::io::ReaderStream::with_capacity`, which it replaced,
/// chunk for chunk:
///
/// - Each poll makes one read into the unused part of a `capacity`-byte
///   buffer and yields what that read returned. A short read leaves the
///   rest of the buffer for the next read, so the following chunk is at most
///   that big; once the buffer is used up, a fresh one of `capacity` bytes
///   starts.
/// - A read of 0 bytes ends the stream.
/// - A read error is yielded once, then the stream ends.
/// - Nothing is read until the stream is polled, and dropping it drops the
///   reader.
///
/// # Panics
///
/// When `capacity` is 0.
pub fn read_chunks<R>(
    mut reader: R,
    capacity: usize,
) -> Generator<io::Result<Bytes>, impl Future<Output = ()>>
where
    R: AsyncRead + Unpin,
{
    assert!(capacity > 0, "read_chunks needs a nonzero capacity");
    generate(move |out| async move {
        let mut room = capacity;
        loop {
            let mut chunk = Vec::with_capacity(room);
            match reader.read_buf(&mut chunk).await {
                Ok(0) => return,
                Ok(read) => {
                    room -= read;
                    if room == 0 {
                        room = capacity;
                    }
                    out.emit(Ok(Bytes::from(chunk))).await;
                }
                Err(error) => {
                    out.emit(Err(error)).await;
                    return;
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::StreamExt as _;
    use std::pin::Pin;
    use std::task::{Context, Poll};
    use tokio::io::ReadBuf;

    /// Returns at most the next scripted count per read, then an error or EOF.
    struct Scripted {
        data: Vec<u8>,
        reads: Vec<usize>,
        fail_at_end: bool,
    }

    impl AsyncRead for Scripted {
        fn poll_read(
            mut self: Pin<&mut Self>,
            _: &mut Context<'_>,
            buf: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            if self.data.is_empty() && self.fail_at_end {
                return Poll::Ready(Err(io::Error::other("disk gone")));
            }
            let limit = if self.reads.is_empty() {
                usize::MAX
            } else {
                self.reads.remove(0)
            };
            let take = limit.min(buf.remaining()).min(self.data.len());
            let rest = self.data.split_off(take);
            buf.put_slice(&self.data);
            self.data = rest;
            Poll::Ready(Ok(()))
        }
    }

    fn sizes(chunks: &[io::Result<Bytes>]) -> Vec<Result<usize, String>> {
        chunks
            .iter()
            .map(|c| c.as_ref().map(Bytes::len).map_err(ToString::to_string))
            .collect()
    }

    #[tokio::test]
    async fn short_reads_shrink_the_next_chunk_until_the_buffer_is_used() {
        let reader = Scripted {
            data: (0..=255).collect(),
            reads: vec![3, 100, 100, 100],
            fail_at_end: false,
        };
        let chunks: Vec<_> = read_chunks(reader, 10).collect().await;
        // 3, then the remaining 7 of the first buffer, then fresh buffers.
        assert_eq!(sizes(&chunks)[..4], [Ok(3), Ok(7), Ok(10), Ok(10)]);
        let all: Vec<u8> = chunks
            .into_iter()
            .flat_map(|c| c.unwrap().to_vec())
            .collect();
        assert_eq!(all, (0..=255).collect::<Vec<u8>>());
    }

    #[tokio::test]
    async fn an_error_is_yielded_once_then_the_stream_ends() {
        let reader = Scripted {
            data: vec![1; 5],
            reads: vec![],
            fail_at_end: true,
        };
        let mut stream = read_chunks(reader, 4);
        let mut seen = Vec::new();
        while let Some(chunk) = stream.next().await {
            seen.push(chunk);
        }
        assert_eq!(sizes(&seen), [Ok(4), Ok(1), Err("disk gone".into())]);
        assert!(stream.next().await.is_none());
    }
}
