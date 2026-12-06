#!/usr/bin/env python3
"""Render packaging/bitfrost.svg to packaging/bitfrost.png (256x256).

The icon uses only <rect> and <path> (M/C commands) elements, which are
drawn through ImageMagick's -draw primitives, so no SVG library is needed
(ImageMagick's internal SVG reader does not draw strokes reliably).

Usage: packaging/render-icon.py   (needs `magick`, ImageMagick 7)
"""

import re
import subprocess
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

HERE = Path(__file__).resolve().parent
SVG = HERE / "bitfrost.svg"
PNG = HERE / "bitfrost.png"
NS = "{http://www.w3.org/2000/svg}"


def main() -> int:
    root = ET.parse(SVG).getroot()
    width, height = root.get("width"), root.get("height")
    args = ["magick", "-size", f"{width}x{height}", "xc:none"]
    for el in root:
        tag = el.tag.replace(NS, "")
        if tag == "rect":
            x, y = float(el.get("x")), float(el.get("y"))
            w, h = float(el.get("width")), float(el.get("height"))
            rx = float(el.get("rx", 0))
            ry = float(el.get("ry", rx))
            fill = el.get("fill", "#000")
            opacity = el.get("fill-opacity", "1")
            args += [
                "-stroke", "none",
                "-fill", fill,
                "-draw",
                f"fill-opacity {opacity} roundrectangle {x},{y} {x + w},{y + h} {rx},{ry}",
            ]
        elif tag == "path":
            d = re.sub(r"\s+", " ", el.get("d")).strip()
            args += [
                "-fill", "none",
                "-stroke", el.get("stroke", "#000"),
                "-strokewidth", el.get("stroke-width", "1"),
                "-draw",
                f"stroke-linecap {el.get('stroke-linecap', 'butt')} path '{d}'",
            ]
        else:
            print(f"unsupported element <{tag}>", file=sys.stderr)
            return 1
    args += [f"PNG32:{PNG}"]
    subprocess.run(args, check=True)
    print(f"wrote {PNG}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
