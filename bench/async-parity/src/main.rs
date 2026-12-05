//! Empirical parity check: `bruhs_stream::generate` against `async-stream`
//! 0.3.6, and the `futures-util` stand-ins against `tokio-stream` 0.1.19, the
//! crates they replaced. See README.md.
//!
//! `cargo run --release` runs every category and exits nonzero on any
//! mismatch.

use std::collections::VecDeque;
use std::fmt::Debug;
use std::future::Future;
use std::pin::Pin;
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake, Waker};
use std::time::Instant;

use futures_core::{FusedStream, Stream};
use tokio::sync::{broadcast, mpsc, watch};

// ── Harness ──────────────────────────────────────────────────────────────────

/// Deterministic splitmix64.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn byte(&mut self) -> u8 {
        self.next() as u8
    }
}

/// Counts wakeups, so a stream that forgets (or adds) one shows up.
#[derive(Default)]
struct CountingWaker(AtomicUsize);

impl Wake for CountingWaker {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
    fn wake_by_ref(self: &Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// A shared event log: what a body did, what each poll returned, and when
/// things were dropped.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);

impl Log {
    fn push(&self, entry: impl Into<String>) {
        self.0.lock().unwrap().push(entry.into());
    }
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

/// Logs its drop.
struct Guard(Log, &'static str);

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.push(format!("drop {}", self.1));
    }
}

/// Pending once (waking itself), then ready: a body awaiting something.
#[derive(Default)]
struct YieldOnce(bool);

impl Future for YieldOnce {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            Poll::Ready(())
        } else {
            self.0 = true;
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    }
}

/// Polls `stream` once and logs the result, the wakeups it caused, and what
/// the stream says about itself afterwards.
fn poll_logged<S>(stream: &mut Pin<Box<S>>, waker: &Arc<CountingWaker>, log: &Log)
where
    S: Stream + ?Sized,
    S::Item: Debug,
{
    let before = waker.0.load(Ordering::SeqCst);
    let result = stream
        .as_mut()
        .poll_next(&mut Context::from_waker(&Waker::from(waker.clone())));
    let woke = waker.0.load(Ordering::SeqCst) - before;
    log.push(format!(
        "poll -> {result:?} woke={woke} size_hint={:?}",
        stream.size_hint()
    ));
}

/// One category's tally.
struct Tally {
    name: &'static str,
    cases: u64,
    mismatches: u64,
    examples: Vec<String>,
}

impl Tally {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            cases: 0,
            mismatches: 0,
            examples: Vec::new(),
        }
    }

    fn check<T: PartialEq + Debug>(&mut self, what: impl Fn() -> String, old: T, new: T) {
        self.cases += 1;
        if old != new {
            self.mismatches += 1;
            if self.examples.len() < 8 {
                self.examples
                    .push(format!("{}\n  old: {old:?}\n  new: {new:?}", what()));
            }
        }
    }
}

// ── generate vs stream! / try_stream! ────────────────────────────────────────

#[derive(Clone, Copy, Debug)]
enum Op {
    Emit(u8),
    /// Await something that is pending once.
    Pend,
    /// `return` from the body.
    Return,
    /// `Err(e)?` in `try_stream!`; `emit(Err(e)).await; return` in `generate`.
    Fail(u8),
}

fn random_script(rng: &mut Rng, with_fail: bool) -> Vec<Op> {
    let len = rng.below(9);
    (0..len)
        .map(|_| match rng.below(if with_fail { 10 } else { 9 }) {
            0..=4 => Op::Emit(rng.byte()),
            5..=7 => Op::Pend,
            8 => Op::Return,
            _ => Op::Fail(rng.byte()),
        })
        .collect()
}

fn old_plain(script: Vec<Op>, log: Log, captured: Guard) -> impl FusedStream<Item = u8> {
    async_stream::stream! {
        let _captured = captured;
        let _local = Guard(log.clone(), "body local");
        log.push("start");
        for op in script {
            match op {
                Op::Emit(n) => {
                    log.push(format!("emit {n}"));
                    yield n;
                    log.push(format!("resumed {n}"));
                }
                Op::Pend => {
                    log.push("pend");
                    YieldOnce::default().await;
                    log.push("woke");
                }
                Op::Return | Op::Fail(_) => {
                    log.push("return");
                    return;
                }
            }
        }
        log.push("end");
    }
}

fn new_plain(script: Vec<Op>, log: Log, captured: Guard) -> impl FusedStream<Item = u8> {
    bruhs_stream::generate(|out| async move {
        let _captured = captured;
        let _local = Guard(log.clone(), "body local");
        log.push("start");
        for op in script {
            match op {
                Op::Emit(n) => {
                    log.push(format!("emit {n}"));
                    out.emit(n).await;
                    log.push(format!("resumed {n}"));
                }
                Op::Pend => {
                    log.push("pend");
                    YieldOnce::default().await;
                    log.push("woke");
                }
                Op::Return | Op::Fail(_) => {
                    log.push("return");
                    return;
                }
            }
        }
        log.push("end");
    })
}

fn old_try(script: Vec<Op>, log: Log, captured: Guard) -> impl FusedStream<Item = Result<u8, u8>> {
    async_stream::try_stream! {
        let _captured = captured;
        let _local = Guard(log.clone(), "body local");
        log.push("start");
        for op in script {
            match op {
                Op::Emit(n) => {
                    log.push(format!("emit {n}"));
                    yield n;
                    log.push(format!("resumed {n}"));
                }
                Op::Pend => {
                    log.push("pend");
                    YieldOnce::default().await;
                    log.push("woke");
                }
                Op::Return => {
                    log.push("return");
                    return;
                }
                Op::Fail(e) => {
                    log.push(format!("fail {e}"));
                    Err::<(), u8>(e)?;
                }
            }
        }
        log.push("end");
    }
}

/// The rich-response export's conversion: each `?` became an explicit match
/// that emits the error and returns.
fn new_try(script: Vec<Op>, log: Log, captured: Guard) -> impl FusedStream<Item = Result<u8, u8>> {
    bruhs_stream::generate(|out| async move {
        let _captured = captured;
        let _local = Guard(log.clone(), "body local");
        log.push("start");
        for op in script {
            match op {
                Op::Emit(n) => {
                    log.push(format!("emit {n}"));
                    out.emit(Ok(n)).await;
                    log.push(format!("resumed {n}"));
                }
                Op::Pend => {
                    log.push("pend");
                    YieldOnce::default().await;
                    log.push("woke");
                }
                Op::Return => {
                    log.push("return");
                    return;
                }
                Op::Fail(e) => {
                    log.push(format!("fail {e}"));
                    match Err::<(), u8>(e) {
                        Ok(()) => {}
                        Err(error) => return out.emit(Err(error)).await,
                    }
                }
            }
        }
        log.push("end");
    })
}

/// Builds a stream with `make`, polls it `polls` times, then drops it, and
/// returns everything that happened, in order. Also logs `is_terminated`.
fn trace<S>(make: impl FnOnce(Log, Guard) -> S, polls: usize) -> Vec<String>
where
    S: Stream + FusedStream,
    S::Item: Debug,
{
    let log = Log::default();
    let waker = Arc::new(CountingWaker::default());
    let mut stream = Box::pin(make(log.clone(), Guard(log.clone(), "captured")));
    log.push(format!(
        "built size_hint={:?} terminated={}",
        stream.size_hint(),
        stream.is_terminated()
    ));
    for _ in 0..polls {
        poll_logged(&mut stream, &waker, &log);
        log.push(format!("terminated={}", stream.is_terminated()));
    }
    log.push("dropping stream");
    drop(stream);
    log.push("dropped");
    log.take()
}

fn generator_parity(rng: &mut Rng, tallies: &mut Vec<Tally>) {
    let mut plain = Tally::new("generate vs stream! (lazy, order, drop at every poll)");
    let mut tried = Tally::new("generate vs try_stream! (errors end the stream)");
    for _ in 0..20_000 {
        let script = random_script(rng, false);
        let max = script.len() * 2 + 3;
        for polls in 0..=max {
            let s = script.clone();
            let old = trace(|log, guard| old_plain(s.clone(), log, guard), polls);
            let new = trace(|log, guard| new_plain(s, log, guard), polls);
            plain.check(|| format!("{script:?}, {polls} polls"), old, new);
        }
        let script = random_script(rng, true);
        let max = script.len() * 2 + 3;
        for polls in 0..=max {
            let s = script.clone();
            let old = trace(|log, guard| old_try(s.clone(), log, guard), polls);
            let new = trace(|log, guard| new_try(s, log, guard), polls);
            tried.check(|| format!("{script:?}, {polls} polls"), old, new);
        }
    }
    tallies.push(plain);
    tallies.push(tried);
}

// ── The app's stream! shapes over real tokio channels ────────────────────────

/// A step a test takes between polls.
#[derive(Clone, Copy, Debug)]
enum Step {
    Send(u8),
    Poll,
    CloseSender,
    DropStream,
}

fn random_steps(rng: &mut Rng) -> Vec<Step> {
    let len = 1 + rng.below(24);
    (0..len)
        .map(|_| match rng.below(12) {
            0..=4 => Step::Send(rng.byte()),
            5..=9 => Step::Poll,
            10 => Step::CloseSender,
            _ => Step::DropStream,
        })
        .collect()
}

/// The broadcast bridges (capture `/events`, meetings and calendar streams,
/// terminal output): a handshake, then each event, a marker on lag, and the
/// end when the channel closes. `lagged` mirrors the sites that subscribe
/// again (terminal) or resync (calendar): it is logged.
fn old_bridge(mut rx: broadcast::Receiver<u8>, log: Log) -> impl Stream<Item = String> {
    async_stream::stream! {
        let _guard = Guard(log.clone(), "bridge body");
        yield "stream_opened".to_string();
        loop {
            match rx.recv().await {
                Ok(event) => yield format!("event {event}"),
                Err(broadcast::error::RecvError::Lagged(skipped)) => {
                    log.push(format!("lagged {skipped}"));
                    yield "stream_opened".to_string();
                }
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    }
}

fn new_bridge(mut rx: broadcast::Receiver<u8>, log: Log) -> impl Stream<Item = String> {
    bruhs_stream::generate(|out| async move {
        let _guard = Guard(log.clone(), "bridge body");
        out.emit("stream_opened".to_string()).await;
        loop {
            match rx.recv().await {
                Ok(event) => out.emit(format!("event {event}")).await,
                Err(broadcast::error::RecvError::Lagged(skipped)) => {
                    log.push(format!("lagged {skipped}"));
                    out.emit("stream_opened".to_string()).await;
                }
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    })
}

/// Runs `steps` against a bridge over a two-slot broadcast channel, logging
/// each poll and the subscriber count (which shows when the body's receiver
/// is dropped).
fn run_broadcast<S, F>(make: F, steps: &[Step]) -> Vec<String>
where
    S: Stream<Item = String>,
    F: FnOnce(broadcast::Receiver<u8>, Log) -> S,
{
    let log = Log::default();
    let waker = Arc::new(CountingWaker::default());
    let (tx, rx) = broadcast::channel::<u8>(2);
    let mut tx = Some(tx);
    let mut stream = Some(Box::pin(make(rx, log.clone())));
    for step in steps {
        match *step {
            Step::Send(n) => {
                if let Some(tx) = &tx {
                    log.push(format!("send {n}: {:?}", tx.send(n).is_ok()));
                }
            }
            Step::Poll => {
                if let Some(stream) = &mut stream {
                    poll_logged(stream, &waker, &log);
                }
            }
            Step::CloseSender => {
                tx = None;
                log.push("sender closed");
            }
            Step::DropStream => {
                stream = None;
                log.push("stream dropped");
            }
        }
        if let Some(tx) = &tx {
            log.push(format!("subscribers {}", tx.receiver_count()));
        }
    }
    drop(stream);
    log.take()
}

/// The snapshot loops (tasks, coordination changes): a frame now, then one
/// per change, until the sender goes.
fn old_watch(mut rx: watch::Receiver<u8>, log: Log) -> impl Stream<Item = u8> {
    async_stream::stream! {
        let _guard = Guard(log.clone(), "watch body");
        loop {
            let value = *rx.borrow_and_update();
            yield value;
            if rx.changed().await.is_err() {
                break;
            }
        }
    }
}

fn new_watch(mut rx: watch::Receiver<u8>, log: Log) -> impl Stream<Item = u8> {
    bruhs_stream::generate(|out| async move {
        let _guard = Guard(log.clone(), "watch body");
        loop {
            let value = *rx.borrow_and_update();
            out.emit(value).await;
            if rx.changed().await.is_err() {
                break;
            }
        }
    })
}

fn run_watch<S, F>(make: F, steps: &[Step]) -> Vec<String>
where
    S: Stream<Item = u8>,
    F: FnOnce(watch::Receiver<u8>, Log) -> S,
{
    let log = Log::default();
    let waker = Arc::new(CountingWaker::default());
    let (tx, rx) = watch::channel(0_u8);
    let mut tx = Some(tx);
    let mut stream = Some(Box::pin(make(rx, log.clone())));
    for step in steps {
        match *step {
            Step::Send(n) => {
                if let Some(tx) = &tx {
                    log.push(format!("set {n}: {:?}", tx.send(n).is_ok()));
                }
            }
            Step::Poll => {
                if let Some(stream) = &mut stream {
                    poll_logged(stream, &waker, &log);
                }
            }
            Step::CloseSender => {
                tx = None;
                log.push("sender closed");
            }
            Step::DropStream => {
                stream = None;
                log.push("stream dropped");
            }
        }
        if let Some(tx) = &tx {
            log.push(format!("receivers {}", tx.receiver_count()));
        }
    }
    drop(stream);
    log.take()
}

/// The workspace relay: an attachment guard that detaches when the stream
/// goes, and each frame from an mpsc channel.
fn old_relay(mut rx: mpsc::Receiver<u8>, attachment: Guard) -> impl Stream<Item = u8> {
    async_stream::stream! {
        let _attachment = attachment;
        while let Some(frame) = rx.recv().await {
            yield frame;
        }
    }
}

fn new_relay(mut rx: mpsc::Receiver<u8>, attachment: Guard) -> impl Stream<Item = u8> {
    bruhs_stream::generate(|out| async move {
        let _attachment = attachment;
        while let Some(frame) = rx.recv().await {
            out.emit(frame).await;
        }
    })
}

/// `ReceiverStream::new(rx)` and its replacement in the pump tests.
fn old_receiver(rx: mpsc::Receiver<u8>, _: Guard) -> impl Stream<Item = u8> {
    tokio_stream::wrappers::ReceiverStream::new(rx)
}

fn new_receiver(mut rx: mpsc::Receiver<u8>, _: Guard) -> impl Stream<Item = u8> {
    futures_util::stream::poll_fn(move |cx| rx.poll_recv(cx))
}

fn run_mpsc<S, F>(make: F, steps: &[Step]) -> Vec<String>
where
    S: Stream<Item = u8>,
    F: FnOnce(mpsc::Receiver<u8>, Guard) -> S,
{
    let log = Log::default();
    let waker = Arc::new(CountingWaker::default());
    let (tx, rx) = mpsc::channel::<u8>(2);
    let mut tx = Some(tx);
    let mut stream = Some(Box::pin(make(rx, Guard(log.clone(), "attachment"))));
    log.push("built");
    for step in steps {
        match *step {
            Step::Send(n) => {
                if let Some(tx) = &tx {
                    log.push(format!(
                        "send {n}: {:?}",
                        tx.try_send(n).map_err(|e| e.to_string())
                    ));
                }
            }
            Step::Poll => {
                if let Some(stream) = &mut stream {
                    poll_logged(stream, &waker, &log);
                }
            }
            Step::CloseSender => {
                tx = None;
                log.push("sender closed");
            }
            Step::DropStream => {
                stream = None;
                log.push("stream dropped");
            }
        }
        if let Some(tx) = &tx {
            log.push(format!("receiver closed {}", tx.is_closed()));
        }
    }
    drop(stream);
    log.take()
}

/// The backup restore reply: one chunk, then the `After` guard drops once
/// the connection polls past it.
fn old_once(log: Log) -> impl Stream<Item = u8> {
    let after = Guard(log, "after");
    async_stream::stream! {
        let after = after;
        yield 1;
        drop(after);
    }
}

fn new_once(log: Log) -> impl Stream<Item = u8> {
    let after = Guard(log, "after");
    bruhs_stream::generate(|out| async move {
        let after = after;
        out.emit(1).await;
        drop(after);
    })
}

/// Reconnect loop shape (capture daemon `events`): a pending upstream,
/// payloads, then a retry; the retry's state must go with the stream.
fn old_retry(log: Log, attempts: Vec<Vec<u8>>) -> impl Stream<Item = u8> {
    async_stream::stream! {
        let _client = Guard(log.clone(), "client");
        for (attempt, payloads) in attempts.into_iter().enumerate() {
            log.push(format!("attempt {attempt}"));
            YieldOnce::default().await;
            for payload in payloads {
                yield payload;
            }
            let _timer = Guard(log.clone(), "retry timer");
            YieldOnce::default().await;
        }
    }
}

fn new_retry(log: Log, attempts: Vec<Vec<u8>>) -> impl Stream<Item = u8> {
    bruhs_stream::generate(|out| async move {
        let _client = Guard(log.clone(), "client");
        for (attempt, payloads) in attempts.into_iter().enumerate() {
            log.push(format!("attempt {attempt}"));
            YieldOnce::default().await;
            for payload in payloads {
                out.emit(payload).await;
            }
            let _timer = Guard(log.clone(), "retry timer");
            YieldOnce::default().await;
        }
    })
}

fn run_polls<S: Stream>(stream: S, polls: usize, log: &Log) -> Vec<String>
where
    S::Item: Debug,
{
    let waker = Arc::new(CountingWaker::default());
    let mut stream = Box::pin(stream);
    log.push("built");
    for _ in 0..polls {
        poll_logged(&mut stream, &waker, log);
    }
    drop(stream);
    log.push("dropped");
    log.take()
}

/// The log without the `size_hint=…` part of each poll.
fn without_hints(log: Vec<String>) -> Vec<String> {
    log.into_iter()
        .map(|line| match line.find(" size_hint=") {
            Some(at) => line[..at].to_string(),
            None => line,
        })
        .collect()
}

fn site_parity(rng: &mut Rng, tallies: &mut Vec<Tally>) {
    let mut bridge =
        Tally::new("broadcast bridges incl. lag (events, meetings, calendar, terminal)");
    let mut snapshots = Tally::new("watch snapshot loops (tasks, coordination)");
    let mut relay = Tally::new("mpsc relay + attachment drop (workspace relay)");
    let mut receiver = Tally::new("ReceiverStream vs poll_fn(poll_recv), size_hint aside");
    let mut receiver_hints = 0_u64;
    for _ in 0..20_000 {
        let steps = random_steps(rng);
        bridge.check(
            || format!("{steps:?}"),
            run_broadcast(old_bridge, &steps),
            run_broadcast(new_bridge, &steps),
        );
        snapshots.check(
            || format!("{steps:?}"),
            run_watch(old_watch, &steps),
            run_watch(new_watch, &steps),
        );
        relay.check(
            || format!("{steps:?}"),
            run_mpsc(old_relay, &steps),
            run_mpsc(new_relay, &steps),
        );
        let (old, new) = (
            run_mpsc(old_receiver, &steps),
            run_mpsc(new_receiver, &steps),
        );
        if old != new {
            receiver_hints += 1;
        }
        receiver.check(
            || format!("{steps:?}"),
            without_hints(old),
            without_hints(new),
        );
    }
    let mut once = Tally::new("single reply + guard (backup restore)");
    for polls in 0..4 {
        let log = Log::default();
        let old = run_polls(old_once(log.clone()), polls, &log);
        let new = run_polls(new_once(log.clone()), polls, &log);
        once.check(|| format!("{polls} polls"), old, new);
    }
    let mut retry = Tally::new("reconnect loop, dropped mid-retry (capture daemon)");
    for _ in 0..5_000 {
        let attempts: Vec<Vec<u8>> = (0..rng.below(4))
            .map(|_| (0..rng.below(4)).map(|_| rng.byte()).collect())
            .collect();
        for polls in 0..20 {
            let log = Log::default();
            let old = run_polls(old_retry(log.clone(), attempts.clone()), polls, &log);
            let new = run_polls(new_retry(log.clone(), attempts.clone()), polls, &log);
            retry.check(|| format!("{attempts:?}, {polls} polls"), old, new);
        }
    }
    println!("note: ReceiverStream::size_hint reports the queued count (len, None/Some); poll_fn reports (0, None). {receiver_hints} of {} receiver runs saw a different hint, nothing else. The pump that read these test streams never asks for a hint.", receiver.cases);
    tallies.extend([bridge, snapshots, relay, receiver, once, retry]);
}

// ── tokio-stream StreamExt vs futures-util ───────────────────────────────────

#[derive(Clone, Copy, Debug)]
enum Src {
    Item(u8),
    /// Pending, waking itself.
    Wake,
    /// Pending without a wakeup (something else will wake it).
    Park,
}

/// A stream that follows a script, then ends for good.
struct Scripted(VecDeque<Src>);

impl Stream for Scripted {
    type Item = u8;
    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<u8>> {
        match self.0.pop_front() {
            Some(Src::Item(n)) => Poll::Ready(Some(n)),
            Some(Src::Wake) => {
                cx.waker().wake_by_ref();
                Poll::Pending
            }
            Some(Src::Park) => Poll::Pending,
            None => Poll::Ready(None),
        }
    }
}

fn random_source(rng: &mut Rng) -> Scripted {
    let len = rng.below(8);
    Scripted(
        (0..len)
            .map(|_| match rng.below(6) {
                0..=3 => Src::Item(rng.byte()),
                4 => Src::Wake,
                _ => Src::Park,
            })
            .collect(),
    )
}

fn run_stream<S: Stream>(stream: S, polls: usize) -> Vec<String>
where
    S::Item: Debug,
{
    let log = Log::default();
    let waker = Arc::new(CountingWaker::default());
    let mut stream = Box::pin(stream);
    for _ in 0..polls {
        let before = waker.0.load(Ordering::SeqCst);
        let result = stream
            .as_mut()
            .poll_next(&mut Context::from_waker(&Waker::from(waker.clone())));
        log.push(format!(
            "{result:?} woke={}",
            waker.0.load(Ordering::SeqCst) - before
        ));
    }
    log.take()
}

fn stream_ext_parity(rng: &mut Rng, tallies: &mut Vec<Tally>) {
    use tokio_stream::StreamExt as Tokio;
    let mut merge = Tally::new("merge vs select (two sources)");
    let mut merge5 = Tally::new("5-way merge chain vs nested select (live events)");
    let mut map = Tally::new("map");
    let mut take = Tally::new("take");
    let mut next = Tally::new("next (as a future)");
    for _ in 0..50_000 {
        let (a, b) = (random_source(rng), random_source(rng));
        let polls = 24;
        let what = format!("{:?} | {:?}", a.0, b.0);
        merge.check(
            || what.clone(),
            run_stream(
                Tokio::merge(Scripted(a.0.clone()), Scripted(b.0.clone())),
                polls,
            ),
            run_stream(futures_util::stream::select(a, b), polls),
        );
        let s: Vec<Scripted> = (0..5).map(|_| random_source(rng)).collect();
        let copy = |i: usize| Scripted(s[i].0.clone());
        let old = Tokio::merge(
            Tokio::merge(
                Tokio::merge(Tokio::merge(copy(0), copy(1)), copy(2)),
                copy(3),
            ),
            copy(4),
        );
        use futures_util::stream::select;
        let new = select(
            select(select(select(copy(0), copy(1)), copy(2)), copy(3)),
            copy(4),
        );
        merge5.check(
            || format!("{:?}", s.iter().map(|s| &s.0).collect::<Vec<_>>()),
            run_stream(old, 60),
            run_stream(new, 60),
        );

        let src = random_source(rng);
        map.check(
            || format!("{:?}", src.0),
            run_stream(
                Tokio::map(Scripted(src.0.clone()), |n| u16::from(n) * 3),
                12,
            ),
            run_stream(
                futures_util::StreamExt::map(Scripted(src.0.clone()), |n| u16::from(n) * 3),
                12,
            ),
        );
        let k = rng.below(5);
        take.check(
            || format!("{:?} take {k}", src.0),
            run_stream(Tokio::take(Scripted(src.0.clone()), k), 12),
            run_stream(
                futures_util::StreamExt::take(Scripted(src.0.clone()), k),
                12,
            ),
        );
        // `next()` as a future, polled the way `select!`/`timeout` poll it.
        let poll_next_future = |fut: Pin<&mut dyn Future<Output = Option<u8>>>| {
            let waker = Arc::new(CountingWaker::default());
            let mut fut = fut;
            let mut out = Vec::new();
            for _ in 0..4 {
                let r = fut
                    .as_mut()
                    .poll(&mut Context::from_waker(&Waker::from(waker.clone())));
                out.push(format!("{r:?}"));
                if r.is_ready() {
                    break;
                }
            }
            out.push(format!("woke={}", waker.0.load(Ordering::SeqCst)));
            out
        };
        let mut old_src = Scripted(src.0.clone());
        let mut new_src = Scripted(src.0.clone());
        let old = poll_next_future(std::pin::pin!(Tokio::next(&mut old_src)));
        let new = poll_next_future(std::pin::pin!(futures_util::StreamExt::next(&mut new_src)));
        next.check(|| format!("{:?}", src.0), old, new);
    }

    // `tokio_stream::iter` / `pending` (tests only) against futures-util's.
    let mut iter = Tally::new("iter (items and end; tokio's every-32 yield aside)");
    let mut yields = 0_u64;
    for len in 0..200 {
        let items: Vec<u8> = (0..len).map(|_| rng.byte()).collect();
        // Everything but the Pending polls, up to and including the first None.
        let ready = |log: Vec<String>| -> Vec<String> {
            let mut out: Vec<String> = Vec::new();
            for line in log.into_iter().filter(|l| !l.starts_with("Pending")) {
                let end = line.starts_with("Ready(None)");
                out.push(line);
                if end {
                    break;
                }
            }
            out
        };
        let old = run_stream(tokio_stream::iter(items.clone()), len * 2 + 2);
        yields += old.iter().filter(|l| l.starts_with("Pending")).count() as u64;
        let new = run_stream(futures_util::stream::iter(items.clone()), len * 2 + 2);
        iter.check(|| format!("{len} items"), ready(old), ready(new));
    }
    let mut pending = Tally::new("pending");
    pending.check(
        || "pending".into(),
        run_stream(tokio_stream::pending::<u8>(), 16),
        run_stream(futures_util::stream::pending::<u8>(), 16),
    );
    println!("note: tokio_stream::iter returned Pending (with a wakeup) {yields} times, every 33rd poll; futures-util's iter never does (only test fixtures used it, with 1-2 items)");
    tallies.extend([merge, merge5, map, take, next, iter, pending]);
}

fn main() -> ExitCode {
    let started = Instant::now();
    let mut rng = Rng(0x5EED_A57C);
    let mut tallies = Vec::new();
    generator_parity(&mut rng, &mut tallies);
    site_parity(&mut rng, &mut tallies);
    stream_ext_parity(&mut rng, &mut tallies);

    let (mut cases, mut mismatches) = (0, 0);
    for tally in &tallies {
        println!(
            "{:<70} {:>9} cases {:>6} mismatches",
            tally.name, tally.cases, tally.mismatches
        );
        for example in &tally.examples {
            println!("  e.g. {example}");
        }
        cases += tally.cases;
        mismatches += tally.mismatches;
    }
    println!(
        "TOTAL {cases} cases, {mismatches} mismatches in {:.1}s",
        started.elapsed().as_secs_f64()
    );
    if mismatches == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
