"""Static SPA + loopback fake API for landing-page screenshots.

Usage: python3 fake-api.py <dist> <port> <seed.json>
Never proxies anywhere; CSP connect-src 'self' keeps the page on loopback.
Every /api request is logged to /__log (GET) so unknown routes are visible.
"""
import json, sys, threading, time
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer

DIST, PORT, SEED = sys.argv[1], int(sys.argv[2]), sys.argv[3]
seed = json.load(open(SEED))
MEETINGS = {m["id"]: m for m in seed["meetings"]}
SEGMENTS = {}
for s in seed["segments"]:
    SEGMENTS.setdefault(s["meeting_id"], []).append(s)
PEOPLE = {p["id"]: p for p in seed["people"]}
LOG, LOCK = [], threading.Lock()

AUTH = {"authenticated": True, "user": "alex@bruhs.dev", "subscription_type": "max", "auth_method": "oauth"}
CAPTURE = {"running": True, "recording": False, "meeting_id": None, "started_at_ms": None}
FIXED_EPOCH_S = 1793812800  # 2026-11-04T11:20:00-06:00
REACTIVE_EMPTY = {
    "agents": [],
    "sources": [],
    "subscriptions": [],
    "events": [],
    "runs": [],
    "proposals": [],
    "protocol": 7,
    "bruhs": [
        {
            "agent_id": "bruh-ci",
            "name": "CI Watch",
            "look": {"look": "right", "face": "pandan", "mouth": "bruh"},
            "access": {"level": "ask", "send_as_me": False, "can_deliver": False},
            "status": "working",
            "next_wake_ms": None,
            "unread": 0,
            "computer": False,
        },
        {
            "agent_id": "bruh-inbox",
            "name": "Inbox Triage",
            "look": {"look": "front", "face": "blueberry", "mouth": "bruh"},
            "access": {"level": "read_only", "send_as_me": False, "can_deliver": False},
            "status": "asleep",
            "next_wake_ms": (FIXED_EPOCH_S + 2400) * 1000,
            "unread": 1,
            "computer": False,
        },
    ],
    "rooms": [],
}
UPDATES_REPORT = {
    "checked_at": FIXED_EPOCH_S * 1000,
    "online": True,
    "providers": [],
    "app": {"state": "up_to_date"},
    "runs": [],
}
USAGE_SNAPSHOT = {
    "by_model": {
        "claude-opus-4-6": {
            "turns": 42,
            "unpriced_turns": 0,
            "input": 412000,
            "output": 98400,
            "cache_read": 2180000,
            "cache_write": 146000,
            "estimated_usd": 19.56,
            "priced_usd": 19.56,
        },
        "gpt-5.4": {
            "turns": 29,
            "unpriced_turns": 0,
            "input": 265000,
            "output": 71200,
            "cache_read": 640000,
            "cache_write": 0,
            "estimated_usd": 2.17,
            "priced_usd": 2.17,
        },
        "claude-sonnet-4-6": {
            "turns": 18,
            "unpriced_turns": 0,
            "input": 184000,
            "output": 42000,
            "cache_read": 520000,
            "cache_write": 38000,
            "estimated_usd": 1.48,
            "priced_usd": 1.48,
        },
    },
    "by_project": {
        "bruhs-core": {
            "turns": 51,
            "unpriced_turns": 0,
            "input": 502000,
            "output": 124000,
            "cache_read": 2050000,
            "cache_write": 120000,
            "estimated_usd": 14.82,
            "priced_usd": 14.82,
        },
        "bruhs-web": {
            "turns": 26,
            "unpriced_turns": 0,
            "input": 248000,
            "output": 58600,
            "cache_read": 940000,
            "cache_write": 64000,
            "estimated_usd": 6.12,
            "priced_usd": 6.12,
        },
        "bruhs-site": {
            "turns": 12,
            "unpriced_turns": 0,
            "input": 111000,
            "output": 29000,
            "cache_read": 350000,
            "cache_write": 0,
            "estimated_usd": 2.27,
            "priced_usd": 2.27,
        },
    },
    "by_day": {
        "2026-11-01": {"turns": 14, "unpriced_turns": 0, "input": 128000, "output": 31000, "cache_read": 420000, "cache_write": 22000, "estimated_usd": 3.45, "priced_usd": 3.45},
        "2026-11-02": {"turns": 24, "unpriced_turns": 0, "input": 242000, "output": 61200, "cache_read": 880000, "cache_write": 54000, "estimated_usd": 6.84, "priced_usd": 6.84},
        "2026-11-03": {"turns": 31, "unpriced_turns": 0, "input": 315000, "output": 76400, "cache_read": 1280000, "cache_write": 72000, "estimated_usd": 8.42, "priced_usd": 8.42},
        "2026-11-04": {"turns": 20, "unpriced_turns": 0, "input": 176000, "output": 43000, "cache_read": 760000, "cache_write": 36000, "estimated_usd": 4.50, "priced_usd": 4.50},
    },
    "by_hour": {},
    "limits": [],
    "errors": [],
    "imported": {
        "by_model": {},
        "by_project": {},
        "by_day": {},
        "records": 0,
        "imported_at": None,
    },
    "breakdown": {
        "by_day_provider": {},
        "by_hour_provider": {},
        "sessions_by_provider": {"claude": 14, "codex": 9},
        "cache_savings": {"estimated_usd": 11.40, "priced_tokens": 3340000},
        "cost_by_type": {"input": 7.42, "output": 9.88, "cache_read": 3.91, "cache_write": 2.00},
        "cost_by_speed": {},
        "fast_pricing": {"tier_priced_turns": 0, "standard_fallback_turns": 0, "unpriced_turns": 0, "premium_usd": 0.0, "includes_legacy_report": False},
        "cli_costs": {},
    },
}
USAGE_POOLS = {
    "environments": ["This computer"],
    "providers": ["Claude", "Codex"],
    "accounts": [
        {
            "provider": "Claude",
            "label": "alex@bruhs.dev",
            "email": "alex@bruhs.dev",
            "workspace": "Personal",
            "on_device": True,
            "via": [],
            "zero_spend_cap": False,
            "plan": "Max 20x",
            "sources": ["This computer"],
            "windows": [
                {"provider": "claude", "account": "alex@bruhs.dev", "name": "five_hour", "used_percent": 28.0, "duration_minutes": 300, "resets_at": FIXED_EPOCH_S + 10800, "observed_at": FIXED_EPOCH_S},
                {"provider": "claude", "account": "alex@bruhs.dev", "name": "seven_day", "used_percent": 41.0, "duration_minutes": 10080, "resets_at": FIXED_EPOCH_S + 259200, "observed_at": FIXED_EPOCH_S},
            ],
            "credits": 2,
            "reset": None,
        },
        {
            "provider": "Codex",
            "label": "alex@bruhs.dev",
            "email": "alex@bruhs.dev",
            "workspace": "Core",
            "on_device": True,
            "via": [],
            "zero_spend_cap": False,
            "plan": "Pro",
            "sources": ["This computer"],
            "windows": [
                {"provider": "codex", "account": "alex@bruhs.dev", "name": "five_hour", "used_percent": 19.0, "duration_minutes": 300, "resets_at": FIXED_EPOCH_S + 12600, "observed_at": FIXED_EPOCH_S},
                {"provider": "codex", "account": "alex@bruhs.dev", "name": "seven_day", "used_percent": 34.0, "duration_minutes": 10080, "resets_at": FIXED_EPOCH_S + 345600, "observed_at": FIXED_EPOCH_S},
            ],
            "credits": 0,
            "reset": None,
        },
    ],
    "notices": [],
    "external": [],
}
USAGE_MODEL_PRICES = {
    "claude-opus-4-6": {"price": {"input_per_million": 15.0, "output_per_million": 75.0, "cache_read_per_million": 1.5, "cache_write_per_million": 18.75}, "alias": None},
    "gpt-5.4": {"price": {"input_per_million": 2.5, "output_per_million": 10.0, "cache_read_per_million": 1.25, "cache_write_per_million": 0.0}, "alias": "gpt-5-latest"},
}

class Handler(SimpleHTTPRequestHandler):
    def __init__(self, *a, **k):
        super().__init__(*a, directory=DIST, **k)
    def log_message(self, *a):
        pass
    def end_headers(self):
        self.send_header("Content-Security-Policy", "connect-src 'self'")
        self.send_header("Cache-Control", "no-store")
        super().end_headers()
    def _json(self, code, body):
        data = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)
    def _body(self):
        n = int(self.headers.get("Content-Length") or 0)
        return json.loads(self.rfile.read(n) or b"{}") if n else {}
    def _log(self, method, code):
        with LOCK:
            LOG.append({"method": method, "path": self.path, "code": code})
    def do_GET(self):
        if self.path.startswith("/__log"):
            with LOCK:
                return self._json(200, LOG)
        if self.path.startswith("/api/"):
            return self.api("GET")
        return super().do_GET()
    def do_POST(self):
        return self.api("POST")
    def do_PATCH(self):
        return self.api("PATCH")
    def do_DELETE(self):
        return self.api("DELETE")

    def ok(self, method, body, code=200):
        self._log(method, code)
        return self._json(code, body)

    def api(self, method):
        path = self.path.split("?")[0]
        parts = path.strip("/").split("/")
        if (path.endswith("/stream") or path.endswith("/events")) and method == "GET":
            self._log(method, 200)
            return self.sse()
        if path == "/api/health":
            return self.ok(method, {"ok": True})
        if path == "/api/updates" and method == "GET":
            return self.ok(method, UPDATES_REPORT)
        if path in ("/api/reactive", "/api/reactive/snapshot") and method == "GET":
            return self.ok(method, REACTIVE_EMPTY)
        if path in ("/api/agent-extensions/usage", "/api/agent-extensions/usage/refresh"):
            return self.ok(method, USAGE_SNAPSHOT)
        if path == "/api/agent-extensions/usage/pools" and method == "GET":
            return self.ok(method, USAGE_POOLS)
        if path == "/api/agent-extensions/usage/model-prices" and method == "GET":
            return self.ok(method, USAGE_MODEL_PRICES)
        if path == "/api/coordination/access" and method == "GET":
            return self.ok(method, [])
        if path == "/api/relay/status":
            return self.ok(method, {"configured": False, "connected": False, "pending_webhooks": 0})
        if path == "/api/simlock/pool":
            return self.ok(method, {"hosts": [], "leases": []})
        if path == "/api/wsl/status":
            return self.ok(method, {"available": False, "distros": []})
        if path.startswith("/api/agent/auth/"):
            return self.ok(method, AUTH)
        if path == "/api/capture/status":
            return self.ok(method, CAPTURE)
        if path == "/api/people" and method == "GET":
            return self.ok(method, list(PEOPLE.values()))
        if path == "/api/people/versions":
            entries = sorted(({"id": p["id"], "updated_at": p["updated_at"]} for p in PEOPLE.values()), key=lambda e: e["id"])
            return self.ok(method, {"entries": entries, "next_after": None})
        if path == "/api/people/profiles" and method == "POST":
            ids = self._body().get("ids", [])
            return self.ok(method, [PEOPLE[i] for i in ids if i in PEOPLE])
        if len(parts) == 3 and parts[:2] == ["api", "people"] and method == "GET":
            p = PEOPLE.get(parts[2])
            return self.ok(method, p) if p else self.ok(method, {"error": "not found"}, 404)
        if path == "/api/meetings" and method == "GET":
            return self.ok(method, list(MEETINGS.values()))
        if len(parts) >= 3 and parts[:2] == ["api", "meetings"]:
            mid = parts[2]
            if len(parts) == 3 and method == "GET":
                m = MEETINGS.get(mid)
                return self.ok(method, m) if m else self.ok(method, {"error": "Meeting was not found."}, 404)
            if len(parts) == 4 and parts[3] == "segments" and method == "GET":
                return self.ok(method, SEGMENTS.get(mid, []))
            if len(parts) == 4 and parts[3] == "segment-removals" and method == "GET":
                return self.ok(method, [])
            if len(parts) == 4 and parts[3] == "generations" and method == "GET":
                return self.ok(method, None)
        if path == "/api/calendar/google/state":
            return self.ok(method, {"connection": "disconnected", "last_synced_at": None, "last_error": None, "calendars": []})
        if path == "/api/terminal/sessions" and method == "GET":
            return self.ok(method, {"sessions": []})
        if path == "/api/preview/servers" and method == "GET":
            return self.ok(method, [])
        if path == "/api/tasks" and method == "GET":
            return self.ok(method, [])
        return self.ok(method, {"error": f"No fixture route for {method} {path}"}, 404)

    def sse(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        try:
            if self.path.startswith("/api/meetings/stream"):
                self.wfile.write(b'data: {"kind":"stream_opened"}\n\n')
            self.wfile.flush()
            while True:
                time.sleep(10)
                self.wfile.write(b": heartbeat\n\n")
                self.wfile.flush()
        except (BrokenPipeError, ConnectionResetError):
            pass

ThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
