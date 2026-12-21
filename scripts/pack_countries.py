"""Convert a local DB-IP Country Lite CSV into Xray GeoIPList and a small UI index.

Usage: python scripts/pack_countries.py path/to/dbip-country-lite-2026-12.csv.gz
Requires Python 3.10+ and Babel for English territory names. No network access.
"""
from collections import defaultdict
from gzip import open as gunzip
from hashlib import sha1, sha256
from ipaddress import ip_address, ip_network, summarize_address_range
import json
from pathlib import Path
import sys

from babel import Locale

# DB-IP publishes the hash of the uncompressed CSV.
EXPECTED = "54e57bdfda449e0be2dc91c3331e1a6aa6f5d7ac"
OUT = Path(__file__).resolve().parents[1] / "app/src/main/assets"


def varint(number):
    data = bytearray()
    while number > 127:
        data.append((number & 127) | 128)
        number >>= 7
    data.append(number)
    return bytes(data)


def field(tag, data):
    return bytes([tag * 8 + 2]) + varint(len(data)) + data


def cidr(network):
    return field(2, field(1, network.network_address.packed) + b"\x10" + varint(network.prefixlen))


def main(source):
    groups = defaultdict(bytearray)
    counts = defaultdict(int)
    digest = sha1()
    with gunzip(source, "rb") as rows:
        for row in rows:
            digest.update(row)
            first, last, code = row.decode("ascii").strip().split(",")
            if code == "ZZ":  # Unknown location. No country rule should match.
                continue
            for network in summarize_address_range(ip_address(first), ip_address(last)):
                groups[code].extend(cidr(network))
                counts[code] += 1
    if digest.hexdigest() != EXPECTED:
        raise ValueError("Check the original CSV hash against DB-IP before updating EXPECTED")
    names = Locale("en").territories
    countries = sorted(
        [dict(code=code, name=names[code], prefixes=n) for code, n in counts.items()],
        key=lambda item: item["name"],
    )
    for block in ("0.0.0.0/8", "10.0.0.0/8", "100.64.0.0/10", "127.0.0.0/8",
                  "169.254.0.0/16", "172.16.0.0/12", "192.168.0.0/16", "224.0.0.0/4",
                  "240.0.0.0/4", "::/128", "::1/128", "fc00::/7", "fe80::/10", "ff00::/8"):
        groups["PRIVATE"].extend(cidr(ip_network(block)))
    OUT.mkdir(exist_ok=True, parents=True)
    with (OUT / "geoip.dat").open("wb") as target:
        for code in sorted(groups):
            target.write(field(1, field(1, code.encode("ascii")) + groups[code]))
    blob = (OUT / "geoip.dat").read_bytes()
    (OUT / "geoip.version").write_text(f"{len(blob)} {sha256(blob).hexdigest()}\n", encoding="ascii")
    (OUT / "countries.json").write_text(
        json.dumps(countries, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print(len(countries), "locations,", sum(counts.values()), "prefixes,", counts["DE"], "in Germany")


if __name__ == "__main__":
    main(sys.argv[1])
