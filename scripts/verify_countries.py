"""Independently decode every Xray GeoIPList record, then compare to DB-IP CSV ranges."""
import gzip
import json
from pathlib import Path
import sys
from ipaddress import ip_address
from collections import defaultdict, Counter

ROOT = Path(__file__).resolve().parents[1] / "app/src/main/assets"


def varint(data, i):
    value = 0
    shift = 0
    while True:
        byte = data[i]
        i += 1
        value |= (byte & 127) << shift
        if byte < 128:
            return value, i
        shift += 7


def field(data, i, tag):
    assert data[i] == tag
    size, start = varint(data, i + 1)
    return data[start:start + size], start + size


def main(csv):
    counts = {c["code"]: c["prefixes"] for c in json.loads(
        (ROOT / "countries.json").read_text(encoding="utf-8")
    )}
    assert len(counts) == 250 and "DE" in counts and "ZZ" not in counts
    data = memoryview((ROOT / "geoip.dat").read_bytes())
    rows = defaultdict(list)
    i = 0
    found = Counter()
    while i < len(data):
        record, i = field(data, i, 10)
        label, j = field(record, 0, 10)
        code = bytes(label).decode()
        if code == "PRIVATE":
            continue
        while j < len(record):
            cidr, j = field(record, j, 18)
            address, k = field(cidr, 0, 10)
            assert cidr[k] == 16 and len(address) in (4, 16)
            prefix, end = varint(cidr, k + 1)
            assert end == len(cidr)
            first = int.from_bytes(address, "big")
            size = 1 << (len(address) * 8 - prefix)
            assert not first % size
            rows[code].append((len(address), first, first + size - 1))
            found[code] += 1
    assert found == counts
    for entries in rows.values():
        entries.reverse()
    with gzip.open(csv, "rt") as source:
        for line in source:
            lo, hi, code = line.strip().split(",")
            if code == "ZZ":
                continue
            address = ip_address(lo)
            expected = int(address)
            end = int(ip_address(hi))
            while expected <= end:
                length, first, last = rows[code].pop()
                assert length == len(address.packed) and first == expected and last <= end
                expected = last + 1
    assert not any(rows.values())
    print(f"Verified {sum(found.values()):,} prefixes for {len(found)} countries and territories.")


if __name__ == "__main__":
    main(sys.argv[1])
