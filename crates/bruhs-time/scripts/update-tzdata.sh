#!/usr/bin/env bash
# Regenerate crates/bruhs-time/data/tzdb.bin from an official IANA tz release.
#
#   crates/bruhs-time/scripts/update-tzdata.sh
#
# Downloads the pinned tzdata and tzcode tarballs from data.iana.org, checks
# their SHA-256, builds that release's own `zic`, compiles every zone and
# link (the same source files chrono-tz embeds: no `backzone`, no `factory`)
# to TZif with `-b slim`, and packs them with pack-tzdata.py.
#
# To move to a newer release: set VERSION and both hashes below (compute them
# with `shasum -a 256` over the downloaded tarballs after checking the
# release's .asc signatures), run this script, update `TZDATA_VERSION` in
# src/zone/db.rs, run `cargo test -p bruhs-time`, then commit the new
# data/tzdb.bin. bench/time-parity compares against chrono-tz's embedded
# release, so it only reports 0 mismatches while both use the same one.
set -euo pipefail

VERSION=2025b
TZDATA_SHA256=11810413345fc7805017e27ea9fa4885fd74cd61b2911711ad038f5d28d71474
TZCODE_SHA256=05f8fedb3525ee70d49c87d3fae78a8a0dbae4fe87aa565c65cda9948ae135ec
SOURCES=(africa antarctica asia australasia europe northamerica southamerica etcetera backward)

crate="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

sha256() {
    if command -v sha256sum >/dev/null; then
        sha256sum "$1" | cut -d' ' -f1
    else
        shasum -a 256 "$1" | cut -d' ' -f1
    fi
}

fetch() {
    local name="$1" expected="$2"
    curl -fsSL -o "$work/$name" "https://data.iana.org/time-zones/releases/$name"
    local actual
    actual="$(sha256 "$work/$name")"
    if [[ "$actual" != "$expected" ]]; then
        echo "$name: SHA-256 $actual, expected $expected" >&2
        exit 1
    fi
}

fetch "tzdata$VERSION.tar.gz" "$TZDATA_SHA256"
fetch "tzcode$VERSION.tar.gz" "$TZCODE_SHA256"

mkdir "$work/tzdb"
tar -xzf "$work/tzdata$VERSION.tar.gz" -C "$work/tzdb"
tar -xzf "$work/tzcode$VERSION.tar.gz" -C "$work/tzdb"
if [[ "$(cat "$work/tzdb/version")" != "$VERSION" ]]; then
    echo "the tarballs are not release $VERSION" >&2
    exit 1
fi

make -s -C "$work/tzdb" zic >/dev/null
(cd "$work/tzdb" && ./zic -b slim -d "$work/zoneinfo" "${SOURCES[@]}")

python3 -I "$crate/scripts/pack-tzdata.py" "$work/zoneinfo" "$VERSION" "$crate/data/tzdb.bin"
