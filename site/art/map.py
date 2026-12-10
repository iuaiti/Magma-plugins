import sys
from pathlib import Path

from PIL import Image

sys.dont_write_bytecode = True
import art
from region import HEIGHT, MIN_Y, chunks, column_blocks, unpack


def colour_of(name, colours, unknown):
    if name in colours:
        return colours[name]
    for suffix in ("_leaves", "_log", "_wood", "terracotta", "_ore"):
        if name.endswith(suffix) and suffix in colours:
            return colours[suffix]
    unknown.add(name)
    return colours["other"]


def main():
    if len(sys.argv) != 2:
        sys.exit("usage: python site/art/map.py <region file r.0.0.mca>")
    config = art.load()
    spec = config["map"]
    colours = {name: art.rgb(value) for name, value in spec["colours"].items()}
    water = set(spec["water_blocks"])
    size = 512
    heights = [[MIN_Y] * size for _ in range(size)]
    tops = [["air"] * size for _ in range(size)]
    depths = [[0] * size for _ in range(size)]
    for cx, cz, chunk in chunks(Path(sys.argv[1])):
        block = column_blocks(chunk)
        surface = unpack(chunk["Heightmaps"]["MOTION_BLOCKING"], (HEIGHT).bit_length(), 256)
        for z in range(16):
            for x in range(16):
                y = surface[z * 16 + x] + MIN_Y - 1
                name = block(x, y, z)
                depth = 0
                while name in water and depth < 32:
                    depth += 1
                    name = block(x, y - depth, z)
                px, pz = cx * 16 + x, cz * 16 + z
                tops[pz][px] = "water" if depth else name
                heights[pz][px] = y
                depths[pz][px] = depth
    image = Image.new("RGB", (size, size))
    pixels = image.load()
    unknown = set()
    for z in range(size):
        for x in range(size):
            base = colour_of(tops[z][x], colours, unknown)
            if tops[z][x] == "water":
                factor = max(spec["water_darkest"], 1 - depths[z][x] * spec["water_fade"])
            else:
                north = heights[z - 1][x] if z else heights[z][x]
                rise = heights[z][x] - north
                factor = 1 + spec["relief"] if rise > 0 else 1 - spec["relief"] if rise < 0 else 1
            pixels[x, z] = art.scaled(base, factor)
    out = art.OUT / "world-map.png"
    image.save(out, optimize=True)
    print(out.name, out.stat().st_size, "unmapped blocks:", ", ".join(sorted(unknown)) or "none")


if __name__ == "__main__":
    main()
