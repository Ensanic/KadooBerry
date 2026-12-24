"""The compact offline city database that Android and desktop both read.

cities.idx  One row per page: a family byte (4 or 6), the first address padded to 16 bytes,
            and the page's big-endian offset in cities.bin.
cities.bin  zlib pages of up to 2048 ranges from one family. A range ends where the next begins.
            u16 range count, then for each later range the trailing zero bits of its distance
            from the previous start (one byte each) and that distance without them (varints).
            u16 count of distinct places, then their ascending ids as varint differences.
            Last, one position in that list per range: all high bytes, then all low bytes.
places.idx  A big-endian offset in places.bin for every page of 1024 places.
places.bin  zlib pages: u16 count, four byte planes (longitude + 180 and latitude + 90 in
            hundredths, high byte first), then a UTF-8 line for each country code and city.
"""
import struct
import zlib
from collections import Counter

RANGES = 2048
PLACES = 1024


def varint(value):
    out = bytearray()
    while value > 127:
        out.append(value & 127 | 128)
        value >>= 7
    out.append(value)
    return out


def planes(values):
    return bytes(v >> 8 for v in values) + bytes(v & 255 for v in values)


def write(assets, ranges):
    """Save (family, start address as int, (code, longitude, latitude, city)) rows in address order."""
    rows = []
    for row in ranges:
        # A range that continues in the same place needs no row of its own.
        if not rows or rows[-1][0] != row[0] or rows[-1][2] != row[2]:
            rows.append(row)
    # Common cities of a country sit together, so the ids within a page stay close.
    uses = Counter(place for _, _, place in rows)
    places = sorted(uses, key=lambda p: (p[0], -uses[p], p))
    ids = {place: i for i, place in enumerate(places)}

    index, data = bytearray(), bytearray()
    at = 0
    while at < len(rows):
        family = rows[at][0]
        page = [row for row in rows[at:at + RANGES] if row[0] == family]
        at += len(page)
        index += struct.pack(">B16sI", family, page[0][1].to_bytes(16, "big"), len(data))
        gaps = [b[1] - a[1] for a, b in zip(page, page[1:])]
        assert all(gap > 0 for gap in gaps)
        zeros = [(gap & -gap).bit_length() - 1 for gap in gaps]
        local = sorted({ids[row[2]] for row in page})
        position = {i: n for n, i in enumerate(local)}
        raw = struct.pack(">H", len(page)) + bytes(zeros)
        raw += b"".join(varint(gap >> zero) for gap, zero in zip(gaps, zeros))
        raw += struct.pack(">H", len(local))
        raw += b"".join(varint(b - a) for a, b in zip([0] + local, local))
        raw += planes([position[ids[row[2]]] for row in page])
        data += zlib.compress(raw, 9)
    (assets / "cities.idx").write_bytes(index)
    (assets / "cities.bin").write_bytes(data)

    index, data = bytearray(), bytearray()
    for start in range(0, len(places), PLACES):
        page = places[start:start + PLACES]
        index += struct.pack(">I", len(data))
        raw = struct.pack(">H", len(page))
        raw += planes([round((x + 180) * 100) for _, x, _, _ in page])
        raw += planes([round((y + 90) * 100) for _, _, y, _ in page])
        raw += "".join(f"{code}{city}\n" for code, _, _, city in page).encode()
        data += zlib.compress(raw, 9)
    (assets / "places.idx").write_bytes(index)
    (assets / "places.bin").write_bytes(data)
    return len(rows), len(places)
