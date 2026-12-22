"""Run from repo root with the DB-IP City Lite CSV gzip and Natural Earth 50m admin-0 countries GeoJSON."""
import csv
import gzip
import hashlib
import io
import json
import socket
import struct
import sys
from collections import Counter
from pathlib import Path
from PIL import Image, ImageDraw

assets = Path("app/src/main/assets")
web = Path("windows/web")
# First address and absolute file offset per independently compressed block.
index = bytearray()
keys = bytearray()
references = bytearray()
places = bytearray()
offsets = {}

def flush(data):
    # Keep similar bytes together so repeated prefixes and repeated places compress well.
    raw = struct.pack(">H", len(references)//4) + keys + references
    data.write(gzip.compress(raw, compresslevel=6, mtime=0))
    keys.clear()
    references.clear()

centres = {}
previous = None
with gzip.open(sys.argv[1]) as source:
    assert hashlib.file_digest(source, "sha1").hexdigest() == "34c215775b442c5e292d0fcf30444ba6aa3b9046"
with gzip.open(sys.argv[1], "rt", encoding="utf8", newline="") as source, io.BytesIO() as data:
    for n, (start, end, _, code, _, city, lat, lon) in enumerate(csv.reader(source)):
        ipv6 = ":" in start
        family = socket.AF_INET6 if ipv6 else socket.AF_INET
        key = bytes([6 if ipv6 else 4]) + socket.inet_pton(family, start).rjust(16, b"\0")
        if previous is not None and key[0] == previous[0]:
            assert int.from_bytes(key) == int.from_bytes(previous) + 1
        previous = key[:1] + socket.inet_pton(family, end).rjust(16, b"\0")
        if n % 2048 == 0:
            if keys:
                flush(data)
            index.extend(key + struct.pack(">I", data.tell()))
        x, y = round(float(lon), 2), round(float(lat), 2)
        centres.setdefault(code, Counter())[round(x), round(y)] += 1
        place = f"{code}\t{x}\t{y}\t{city.strip()}".encode()
        if place not in offsets:
            offsets[place] = len(places)
            places.extend(struct.pack(">H", len(place)) + place)
        keys.extend(key)
        references.extend(struct.pack(">I", offsets[place]))
    flush(data)
    (assets / "places.bin").write_bytes(places)
    (assets / "cities.idx").write_bytes(index)
    (assets / "cities.bin").write_bytes(data.getbuffer())
    print(n+1, data.tell())

# Use the most common one-degree cell as a representative country marker.
markers = {code: counts.most_common(1)[0][0] for code, counts in centres.items() if code != "ZZ"}
mask = Image.new("1", (1440, 720))
draw = ImageDraw.Draw(mask)
borders = {}
aliases = {"Northern Cyprus": "CY", "Somaliland": "SO"}
for feature in json.loads(Path(sys.argv[2]).read_text(encoding="utf8"))["features"]:
    props = feature["properties"]
    code = aliases.get(props["ADMIN"], props["ISO_A2_EH"])
    if code == "AQ":
        continue
    geo = feature["geometry"]
    polygons = [geo["coordinates"]] if geo["type"] == "Polygon" else geo["coordinates"]
    for polygon in polygons:
        for i, ring in enumerate(polygon):
            draw.polygon([((x+180)*4, (90-y)*4) for x, y in ring], fill=int(i == 0))
            points = []
            for x, y in ring:
                point = [round(x*2)/2, round(y*2)/2]
                if not points or point != points[-1]:
                    points.append(point)
            if len(points) >= 4:
                borders.setdefault(code, []).append(points)
dots = [[x,y] for y in range(-56,85,2) for x in range(-180,180,2) if mask.getpixel(((x+180)*4,(90-y)*4))]
(web / "atlas.json").write_text(json.dumps(dict(dots=dots, markers=markers, borders=borders), separators=(",",":")))
