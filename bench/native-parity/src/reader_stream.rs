//! tokio-util 0.7.20 `ReaderStream::with_capacity` against
//! `bruhs_stream::read_chunks`: the exact chunk sequence (sizes and bytes),
//! errors and end of stream, over scripted readers that return random-size
//! reads, stall (Pending) and fail, and over real files read the way the
//! backup routes read them.

use crate::common::{Rng, Tally};
use futures_util::StreamExt as _;
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncReadExt as _, ReadBuf};

/// Plays back a script: each step is a read limit, a stall or a failure.
#[derive(Clone)]
struct Scripted {
    data: Vec<u8>,
    steps: Vec<Step>,
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Read(usize),
    Stall,
    Fail,
}

impl AsyncRead for Scripted {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let step = if self.steps.is_empty() { Step::Read(usize::MAX) } else { self.steps.remove(0) };
        match step {
            Step::Stall => {
                cx.waker().wake_by_ref();
                Poll::Pending
            }
            Step::Fail => Poll::Ready(Err(io::Error::other("scripted failure"))),
            Step::Read(limit) => {
                let take = limit.min(buf.remaining()).min(self.data.len());
                let rest = self.data.split_off(take);
                buf.put_slice(&self.data);
                self.data = rest;
                Poll::Ready(Ok(()))
            }
        }
    }
}

type Outcome = Vec<Result<Vec<u8>, String>>;

async fn drain<S: futures_core::Stream<Item = io::Result<bytes::Bytes>> + Unpin>(mut stream: S) -> Outcome {
    let mut out = Vec::new();
    while let Some(item) = stream.next().await {
        out.push(item.map(|b| b.to_vec()).map_err(|e| format!("{:?} {e}", e.kind())));
    }
    // Polling after the end stays at the end.
    if stream.next().await.is_some() {
        out.push(Err("item after end".into()));
    }
    out
}

pub fn run() -> Vec<Tally> {
    let mut scripted = Tally::new("scripted readers: chunks, stalls, errors, end");
    let mut files = Tally::new("files via File::take as the backup routes read");
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let mut gen = Rng(0x5713_ea11);

    runtime.block_on(async {
        for _ in 0..100_000 {
            let len = gen.below(5_000);
            let data = gen.bytes(len);
            let capacity = 1 + gen.below(700);
            let steps: Vec<Step> = (0..gen.below(40))
                .map(|_| match gen.below(10) {
                    0 => Step::Stall,
                    1 if gen.chance(20) => Step::Fail,
                    _ => Step::Read(gen.below(900)),
                })
                .collect();
            let reader = Scripted { data, steps: steps.clone() };
            let theirs = drain(tokio_util::io::ReaderStream::with_capacity(reader.clone(), capacity)).await;
            let ours = drain(bruhs_stream::read_chunks(reader, capacity)).await;
            let sizes = |o: &Outcome| -> Vec<Result<usize, String>> {
                o.iter().map(|c| c.as_ref().map(Vec::len).map_err(Clone::clone)).collect()
            };
            scripted.check(theirs == ours, || {
                format!("capacity {capacity} {steps:?}: original {:?}, ours {:?}", sizes(&theirs), sizes(&ours))
            });
        }

        let dir = std::env::temp_dir().join(format!("bruhs-reader-parity-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for round in 0..60 {
            let len = [0, 1, 4095, 4096, 262_143, 262_144, 262_145, 3 << 20][round % 8] + gen.below(3);
            let path = dir.join("payload");
            std::fs::write(&path, gen.bytes(len)).unwrap();
            let take = if gen.chance(30) { gen.below(len + 1) as u64 } else { len as u64 };
            let capacity = if gen.chance(50) { 256 << 10 } else { 4096 };
            let open = || tokio::fs::File::from_std(std::fs::File::open(&path).unwrap()).take(take);
            let theirs = drain(tokio_util::io::ReaderStream::with_capacity(open(), capacity)).await;
            let ours = drain(bruhs_stream::read_chunks(open(), capacity)).await;
            files.check(theirs == ours, || {
                format!(
                    "{len} bytes take {take} capacity {capacity}: original {:?}, ours {:?}",
                    theirs.iter().map(|c| c.as_ref().map(Vec::len)).collect::<Vec<_>>(),
                    ours.iter().map(|c| c.as_ref().map(Vec::len)).collect::<Vec<_>>()
                )
            });
        }
        std::fs::remove_dir_all(&dir).unwrap();
    });
    vec![scripted, files]
}
