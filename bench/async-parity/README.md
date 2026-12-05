# async parity

Compares the code that replaced `async-stream` 0.3.6 and `tokio-stream`
0.1.19 (the versions the workspace lockfile had) with those crates, side by
side over the same inputs:

- `bruhs_stream::generate` against `async_stream::stream!` and
  `try_stream!`;
- `futures_util::stream::select` against `tokio_stream::StreamExt::merge`,
  `futures_util::StreamExt::{map, take, next}` against tokio-stream's,
  `stream::poll_fn(move |cx| rx.poll_recv(cx))` against
  `wrappers::ReceiverStream`, and `stream::{iter, pending}` against
  tokio-stream's.

It is a standalone crate with its own `[workspace]` and `Cargo.lock`, so the
old crates never re-enter the main workspace.

```sh
cd bench/async-parity
CARGO_INCREMENTAL=0 cargo run --release      # ~5 s on an M2 Max
```

It exits nonzero on any mismatch and prints up to eight examples per
category. Inputs come from a seeded splitmix64, so runs are repeatable.

## What it checks

Each case drives both implementations by hand, one poll at a time, with a
waker that counts wakeups, and records an event log: what the body did
(`start`, each emit and resume, each await), every poll's result, the
wakeups it caused, `size_hint` and `is_terminated`, and when guards held by
the body (captured values and locals) are dropped. The two logs must be
identical.

| Category | Cases |
| --- | --- |
| `generate` vs `stream!` | random bodies of emits, pending awaits and early returns; dropped after 0, 1, 2, … polls, so laziness (nothing runs before the first poll), one item per poll, and cancel-on-drop (locals dropped, nothing after the suspended emit runs) are checked at every point |
| `generate` vs `try_stream!` | the same plus `Err(e)?`, against the explicit `emit(Err(e)).await; return` the rich-response export now uses: the error is the last item and locals drop on the next poll |
| Broadcast bridges | the capture `/events`, meetings, calendar and terminal shape over a two-slot `broadcast` channel: handshake, events, lag markers, close; random sends, polls, sender close and stream drop, logging the subscriber count (the subscription goes when the stream does) |
| Watch snapshot loops | the tasks and coordination shape over `watch`: a frame now, one per change, end when the sender goes |
| mpsc relay | the workspace relay: an attachment guard that detaches when the stream drops; the sender sees the receiver close |
| Single reply + guard | the backup restore reply: the `After` guard runs only once the connection polls past the one chunk |
| Reconnect loop | the capture daemon shape: pending connects, payloads, a retry wait; dropped at every poll, the client and the retry timer go with it |
| `ReceiverStream` | the pump tests' event source |
| `merge` vs `select` | two random sources with items, self-waking pendings and parked pendings; and the five-way chain `/api/events/stream` builds |
| `map`, `take`, `next` | random sources; `next` polled as a future, as `select!` and `timeout` poll it |
| `iter`, `pending` | the test fixtures' sources |

Mutating `bruhs_stream` so that `emit` returns `Ready` right after storing
its item (letting the body run ahead) produces 407,248 mismatches across
the `generate` and site-shape categories, so the harness does see the
differences it is meant to catch.

## Last result

2026-12-04, Apple M2 Max:

```
generate vs stream! (lazy, order, drop at every poll)                     239670 cases      0 mismatches
generate vs try_stream! (errors end the stream)                           240728 cases      0 mismatches
broadcast bridges incl. lag (events, meetings, calendar, terminal)         20000 cases      0 mismatches
watch snapshot loops (tasks, coordination)                                 20000 cases      0 mismatches
mpsc relay + attachment drop (workspace relay)                             20000 cases      0 mismatches
ReceiverStream vs poll_fn(poll_recv), size_hint aside                      20000 cases      0 mismatches
single reply + guard (backup restore)                                          4 cases      0 mismatches
reconnect loop, dropped mid-retry (capture daemon)                        100000 cases      0 mismatches
merge vs select (two sources)                                              50000 cases      0 mismatches
5-way merge chain vs nested select (live events)                           50000 cases      0 mismatches
map                                                                        50000 cases      0 mismatches
take                                                                       50000 cases      0 mismatches
next (as a future)                                                         50000 cases      0 mismatches
iter (items and end; tokio's every-32 yield aside)                           200 cases      0 mismatches
pending                                                                        1 cases      0 mismatches
TOTAL 910603 cases, 0 mismatches in 5.0s
```

## Intentional differences

These are left out of the mismatch count and reported as notes.

- **`size_hint` of the stand-ins.** `ReceiverStream` reports the number of
  queued messages; `poll_fn` reports `(0, None)`. tokio-stream's `merge`
  sums its sides' hints; `select` reports `(0, None)`. Nothing that reads
  these streams (the meeting pump in tests, axum's `Sse`) asks for a hint.
  `generate` reports exactly what `async-stream` did: `(0, None)` until the
  body ends, then `(0, Some(0))`.
- **`tokio_stream::iter` yields.** Built without its `rt` feature (as the
  workspace had it), it returns `Pending` with a wakeup every 33rd poll;
  futures-util's `iter` never does. Only test fixtures with one or two
  items used it.
- **Wrong use of the emitter.** `async-stream` panics if its sender is used
  outside the stream's poll (for example, from another task).
  `bruhs_stream` keeps such an item until the next poll instead. No call
  site does this, and the harness does not exercise it.
