"""Convert bsdiff output into a single gzip stream for sequential readers."""
import argparse
import bz2
import gzip
import hashlib
import struct
from pathlib import Path


def signed_magnitude(data):
    if len(data) != 8:
        raise ValueError("Incomplete bsdiff integer")
    value = int.from_bytes(data, "little")
    return -(value & ((1 << 63) - 1)) if value >> 63 else value


def pack(base, patch, output):
    raw = patch.read_bytes()
    if raw[:8] != b"BSDIFF40":
        raise ValueError("Invalid bsdiff header")
    control_size = signed_magnitude(raw[8:16])
    diff_size = signed_magnitude(raw[16:24])
    size = signed_magnitude(raw[24:32])
    cut = 32 + control_size
    controls = bz2.decompress(raw[32:cut])
    diffs = bz2.decompress(raw[cut:cut + diff_size])
    extras = bz2.decompress(raw[cut + diff_size:])
    diff_offset = extra_offset = 0
    with base.open("rb") as source:
        digest = hashlib.file_digest(source, "sha256").digest()
    with output.open("wb") as file, gzip.GzipFile(fileobj=file, mode="wb", mtime=0) as out:
        out.write(b"KDP1" + digest + struct.pack(">q", size))
        for i in range(0, len(controls), 24):
            add, copy, seek = (signed_magnitude(controls[j:j + 8]) for j in range(i, i + 24, 8))
            if add < 0 or copy < 0:
                raise ValueError("Negative delta length")
            out.write(struct.pack(">qqq", add, copy, seek))
            out.write(diffs[diff_offset:diff_offset + add])
            out.write(extras[extra_offset:extra_offset + copy])
            diff_offset += add
            extra_offset += copy
        if diff_offset + extra_offset != size or diff_offset != len(diffs) or extra_offset != len(extras):
            raise ValueError("Invalid delta lengths")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("base", "patch", "output"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    pack(args.base, args.patch, args.output)
