#!/usr/bin/env bash
#
# Launch the full bruhs dev stack — capture daemon, API server, desktop app —
# in one terminal with unified logs and clean teardown on Ctrl-C.
#
# Everything stays on loopback: the server and the desktop app talk to the
# capture daemon with the bearer token it writes at launch. Bind ports honor
# BRUHS_{CAPTURE,SERVER}_PORT.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

SERVER_PORT="${BRUHS_SERVER_PORT:-3001}"
CAPTURE_PORT="${BRUHS_CAPTURE_PORT:-3002}"
CAPTURE_URL="http://127.0.0.1:$CAPTURE_PORT"

pids=()
names=()
cleanup() {
  # Idempotent: the INT/TERM handlers call `exit`, which fires the EXIT trap.
  trap - INT TERM EXIT
  echo ""
  echo "→ shutting down bruhs dev stack…"
  # `${arr[@]+"${arr[@]}"}` keeps an empty array safe under `set -u` on bash 3.2.
  for pid in ${pids[@]+"${pids[@]}"}; do kill "$pid" 2>/dev/null || true; done
  wait 2>/dev/null || true
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

start() { # start <name> <command…>: run in the background and remember the pid
  local name="$1"
  shift
  "$@" &
  pids+=("$!")
  names+=("$name")
}

echo "→ capture daemon  :$CAPTURE_PORT"
BRUHS_CAPTURE_PORT="$CAPTURE_PORT" start capture cargo run -p bruhs-capture

echo "→ api server      :$SERVER_PORT  (daemon at :$CAPTURE_PORT)"
BRUHS_SERVER_PORT="$SERVER_PORT" \
  BRUHS_CAPTURE_URL="$CAPTURE_URL" \
  start server cargo run -p bruhs-server

echo "→ desktop app"
BRUHS_SERVER_URL="http://127.0.0.1:$SERVER_PORT" \
  BRUHS_CAPTURE_URL="$CAPTURE_URL" \
  start desktop cargo run -p bruhs-desktop

echo ""
echo "→ Ctrl-C stops all three"

# Supervise the stack: all three are long-running, so any of them exiting
# (even with status 0) means the stack is broken. Report which one died, tear
# the rest down via the EXIT trap, and exit non-zero.
status=0
dead=""
# `wait -n` needs bash 4.3+; macOS ships bash 3.2, so poll `kill -0` there.
if ((BASH_VERSINFO[0] > 4 || (BASH_VERSINFO[0] == 4 && BASH_VERSINFO[1] >= 3))); then
  wait -n || status=$?
  for i in "${!pids[@]}"; do
    if ! kill -0 "${pids[$i]}" 2>/dev/null; then
      dead="${names[$i]}"
      break
    fi
  done
else
  while [ -z "$dead" ]; do
    for i in "${!pids[@]}"; do
      if ! kill -0 "${pids[$i]}" 2>/dev/null; then
        dead="${names[$i]}"
        wait "${pids[$i]}" || status=$?
        break
      fi
    done
    [ -n "$dead" ] || sleep 1
  done
fi

echo "✗ ${dead:-a service} exited (status $status); stopping the rest of the stack" >&2
if [ "$status" -eq 0 ]; then status=1; fi
exit "$status"
