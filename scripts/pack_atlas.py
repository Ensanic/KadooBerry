"""Run from repo root with the DB-IP City Lite CSV gzip and Natural Earth 50m admin-0 countries GeoJSON."""
import csv
import gzip
import hashlib
import json
import socket
import sys
from collections import Counter
from pathlib import Path
from PIL import Image, ImageDraw

import atlas_format

assets = Path("app/src/main/assets")
web = Path("windows/web")
centres = {}
with gzip.open(sys.argv[1]) as source:
    assert hashlib.file_digest(source, "sha1").hexdigest() == "34c215775b442c5e292d0fcf30444ba6aa3b9046"
def ranges(source):
    """Yield each address range and check that the database has no gaps."""
    previous = None
    for start, end, _, code, _, city, lat, lon in csv.reader(source):
        ipv6 = ":" in start
        family = socket.AF_INET6 if ipv6 else socket.AF_INET
        first, last = (int.from_bytes(socket.inet_pton(family, ip)) for ip in (start, end))
        if previous is not None and previous[0] == ipv6:
            assert first == previous[1] + 1
        previous = ipv6, last
        x, y = round(float(lon), 2), round(float(lat), 2)
        centres.setdefault(code, Counter())[round(x), round(y)] += 1
        yield 6 if ipv6 else 4, first, (code, x, y, city.strip())


with gzip.open(sys.argv[1], "rt", encoding="utf8", newline="") as source:
    print(*atlas_format.write(assets, ranges(source)))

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
