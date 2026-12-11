"""The running bruhs-server's per-launch owner token (BNLE-91).

Owner-only routes (`/api/agent`, `/api/agent/approve`, `/api/agent/second-opinion`,
vault, backup, import, apps) need the `X-Bruhs-Owner` header. The server
writes the token to a 0600 file at launch: `BRUHS_SERVER_TOKEN_FILE` when
set, otherwise `server-<port>` in the app data folder's `owner` folder.

usage:
  owner.py header PORT   prints `X-Bruhs-Owner: <token>` (for curl -H)
"""

from __future__ import annotations

import os
import sys
from collections.abc import Mapping
from pathlib import Path

HEADER = "X-Bruhs-Owner"


def token_file(port: int, env: Mapping[str, str] = os.environ) -> Path:
    """Where the server on `port` wrote its owner token."""
    override = env.get("BRUHS_SERVER_TOKEN_FILE")
    if override:
        return Path(override)
    home = Path(env.get("HOME") or Path.home())
    if sys.platform == "darwin":
        data = home / "Library/Application Support/dev.bruhs.bruhs-ai"
    else:
        data = Path(env.get("XDG_DATA_HOME") or home / ".local/share") / "bruhs-ai"
    return data / "owner" / f"server-{port}"


def token(port: int, env: Mapping[str, str] = os.environ) -> str:
    """The token, read again on each call: a restarted server writes a new one."""
    return token_file(port, env).read_text(encoding="utf-8").strip()


def headers(port: int, env: Mapping[str, str] = os.environ) -> dict[str, str]:
    """The owner header for a request to the server on `port`."""
    return {HEADER: token(port, env)}


def curl_args(port: int, env: Mapping[str, str] = os.environ) -> list[str]:
    """`-H` arguments for curl. The token is in the argument list, which other
    processes of the same user can read; bench servers are throwaway."""
    return ["-H", f"{HEADER}: {token(port, env)}"]


if __name__ == "__main__":
    if len(sys.argv) != 3 or sys.argv[1] != "header":
        sys.exit(__doc__)
    print(f"{HEADER}: {token(int(sys.argv[2]))}")
