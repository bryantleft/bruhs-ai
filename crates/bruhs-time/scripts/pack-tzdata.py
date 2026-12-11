#!/usr/bin/env python3
"""Pack a zic output directory into bruhs-time's embedded zone database.

Usage: pack-tzdata.py ZONEINFO_DIR TZDATA_VERSION OUTPUT_FILE

Format (all integers little-endian), read by `crates/bruhs-time/src/zone/db.rs`:

    magic      b"BRTZ"
    format     u8 = 1
    version    u8 length + ASCII tzdata release, e.g. "2025b"
    names      u16 count, then per name (sorted by bytes):
                   u8 length + ASCII name, u16 index of its TZif blob
    blobs      u16 count, then per blob: u32 length + the TZif file bytes

Every zone and link name zic wrote gets an entry; links that compile to the
same bytes share one blob.
"""

import os
import struct
import sys


def main() -> None:
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    root, version, output = sys.argv[1], sys.argv[2], sys.argv[3]
    names = []
    for directory, _, files in os.walk(root):
        for file in files:
            path = os.path.join(directory, file)
            name = os.path.relpath(path, root).replace(os.sep, "/")
            with open(path, "rb") as handle:
                data = handle.read()
            if not data.startswith(b"TZif"):
                sys.exit(f"{name} is not a TZif file")
            names.append((name.encode("ascii"), data))
    names.sort()
    blobs = []
    blob_index = {}
    entries = []
    for name, data in names:
        if data not in blob_index:
            blob_index[data] = len(blobs)
            blobs.append(data)
        entries.append((name, blob_index[data]))
    out = bytearray(b"BRTZ")
    out += struct.pack("<B", 1)
    out += struct.pack("<B", len(version)) + version.encode("ascii")
    out += struct.pack("<H", len(entries))
    for name, index in entries:
        out += struct.pack("<B", len(name)) + name + struct.pack("<H", index)
    out += struct.pack("<H", len(blobs))
    for data in blobs:
        out += struct.pack("<I", len(data)) + data
    with open(output, "wb") as handle:
        handle.write(out)
    print(f"{len(entries)} names, {len(blobs)} zones, {len(out)} bytes -> {output}")


if __name__ == "__main__":
    main()
