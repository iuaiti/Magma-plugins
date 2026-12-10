import random
import sys
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
OUT = HERE.parent / "images"
TEXELS = 8
REQUIRED = ("seed", "palette", "island", "render", "mark", "icons", "map", "scene", "shots", "patterns")
SCENE_KEYS = (
    "client_jar", "area", "floor", "ocean", "water_surface", "water_fade", "water_darkest", "water_clear", "see_through", "water_blocks", "samples", "quality", "sun", "sun_strength", "sun_softness",
    "sky_strength", "view", "look", "exposure", "haze", "haze_colour", "tints",
)
SHOT_KEYS = ("name", "camera", "target", "lens", "sun", "size")
ISLAND_KEYS = ("radius", "depth", "taper", "ragged", "surface", "soil", "water", "ore", "trees")
RENDER_KEYS = (
    "island_width", "samples", "quality", "margin", "camera_elevation", "sun_elevation", "sun_azimuth", "sun",
    "sun_strength", "sun_softness", "sky", "sky_strength", "roughness", "water_roughness", "water_height",
)


def need(table, keys, where):
    missing = [key for key in keys if key not in table]
    if missing:
        sys.exit(f"art.toml {where} is missing {', '.join(missing)}")


def load():
    with open(HERE / "art.toml", "rb") as file:
        config = tomllib.load(file)
    need(config, REQUIRED, "")
    need(config["island"], ISLAND_KEYS, "[island]")
    need(config["render"], RENDER_KEYS, "[render]")
    need(config["map"], ("relief", "water_fade", "water_darkest", "water_blocks", "colours"), "[map]")
    need(config["map"]["colours"], ("other",), "[map.colours]")
    need(config["mark"], ("colour", "sign", "size", "corner", "tilt", "bars"), "[mark]")
    for spec in config["patterns"]:
        need(spec, ("name", "shape", "edge", "left", "right"), f"pattern {spec.get('name', '?')}")
        if spec["shape"] not in ("blocks", "folds"):
            sys.exit(f"pattern {spec['name']} has an unknown shape: {spec['shape']}")
    need(config["scene"], SCENE_KEYS, "[scene]")
    need(config["scene"]["tints"], ("grass", "foliage", "swamp_grass", "fixed"), "[scene.tints]")
    for shot in config["shots"]:
        need(shot, SHOT_KEYS, f"shot {shot.get('name', '?')}")
    colours = {**config["palette"], **config["map"]["colours"], **config["scene"]["tints"]["fixed"]}
    colours.update({f"mark {key}": config["mark"][key] for key in ("colour", "sign")})
    colours.update(sun=config["scene"]["sun"], haze=config["scene"]["haze_colour"], swamp=config["scene"]["tints"]["swamp_grass"])
    for name, value in colours.items():
        if not (value.startswith("#") and len(value) == 7):
            sys.exit(f"colour {name} is not #rrggbb: {value}")
    return config


def rgb(hex_colour):
    return tuple(int(hex_colour[i : i + 2], 16) for i in (1, 3, 5))


def scaled(colour, factor):
    return tuple(max(0, min(255, round(channel * factor))) for channel in colour)


class Textures:
    def __init__(self, palette):
        self.colour = {name: rgb(value) for name, value in palette.items()}

    def noise(self, rng, base, dark, chance):
        grid = []
        for _ in range(TEXELS):
            row = []
            for _ in range(TEXELS):
                colour = self.colour[dark] if rng.random() < chance else self.colour[base]
                row.append(scaled(colour, 1 + rng.uniform(-0.05, 0.05)))
            grid.append(row)
        return grid

    def face(self, kind, side, rng):
        if kind == "grass":
            if side == "top":
                return self.noise(rng, kind, f"{kind}_dark", 0.3)
            grid = self.noise(rng, "dirt", "dirt_dark", 0.3)
            cover = self.noise(rng, kind, f"{kind}_dark", 0.3)
            for column in range(TEXELS):
                fringe = 2 + (rng.random() < 0.5) + (rng.random() < 0.2)
                for row in range(fringe):
                    grid[row][column] = cover[row][column]
            return grid
        if kind == "dirt":
            return self.noise(rng, "dirt", "dirt_dark", 0.3)
        if kind == "stone":
            return self.noise(rng, "stone", "stone_dark", 0.35)
        if kind == "ore":
            grid = self.noise(rng, "stone", "stone_dark", 0.35)
            for _ in range(3):
                row, column = rng.randrange(1, TEXELS - 2), rng.randrange(1, TEXELS - 2)
                for dr, dc in ((0, 0), (0, 1), (1, 0), (1, 1)):
                    if rng.random() < 0.8:
                        grid[row + dr][column + dc] = scaled(self.colour["ore"], 1 + rng.uniform(-0.08, 0.08))
            return grid
        if kind == "log":
            if side == "top":
                grid = self.noise(rng, "log_dark", "log", 0.2)
                for row in range(2, 6):
                    for column in range(2, 6):
                        grid[row][column] = scaled(self.colour["log_core"], 1 + rng.uniform(-0.05, 0.05))
                return grid
            grid = self.noise(rng, "log", "log_dark", 0.15)
            for row in range(TEXELS):
                for column in (1, 4, 6):
                    grid[row][column] = scaled(self.colour["log_dark"], 1 + rng.uniform(-0.05, 0.05))
            return grid
        if kind == "leaves":
            return self.noise(rng, "leaves", "leaves_dark", 0.45)
        if kind == "water":
            return self.noise(rng, "water", "water_light", 0.25)
        raise ValueError(f"no texture for {kind}")


def island(spec, seed):
    rng = random.Random(seed)
    blocks = {}
    reach = int(spec["radius"]) + 1
    for x in range(-reach, reach + 1):
        for z in range(-reach, reach + 1):
            distance = (x * x + z * z) ** 0.5
            if distance > spec["radius"]:
                continue
            blocks[(x, 0, z)] = spec["surface"]
            for layer in range(1, spec["depth"] + 1):
                limit = spec["radius"] * spec["taper"] ** layer - rng.uniform(0, spec["ragged"])
                if distance > limit:
                    break
                blocks[(x, -layer, z)] = spec["soil"] if layer <= 2 else "stone"
    for x, z in spec["water"]:
        blocks[(x, 0, z)] = "water"
    facing = sorted(
        (x, y, z)
        for (x, y, z), kind in blocks.items()
        if kind == "stone" and ((x + 1, y, z) not in blocks or (x, y, z + 1) not in blocks)
    )
    for block in rng.sample(facing, min(spec["ore"], len(facing))):
        blocks[block] = "ore"
    for x, z, trunk in spec["trees"]:
        for y in range(1, trunk + 1):
            blocks[(x, y, z)] = "log"
        for y in (trunk - 1, trunk):
            for dx in (-1, 0, 1):
                for dz in (-1, 0, 1):
                    if (dx, dz) != (0, 0) and not (abs(dx) == abs(dz) == 1 and y == trunk and rng.random() < 0.5):
                        blocks.setdefault((x + dx, y, z + dz), "leaves")
        for dx, dz in ((0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)):
            blocks.setdefault((x + dx, trunk + 1, z + dz), "leaves")
    return blocks


def logo(spec):
    half = spec["size"] / 2
    square = f'<rect x="{-half}" y="{-half}" width="{spec["size"]}" height="{spec["size"]}" rx="{spec["corner"]}" fill="{spec["colour"]}"/>'
    bars = "".join(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="0.5"/>' for x, y, w, h in spec["bars"])
    sign = f'<g transform="translate({-half} {-half}) scale({spec["size"] / 16})" fill="{spec["sign"]}">{bars}</g>'
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" role="img" aria-label="Calcite"><title>Calcite</title>'
        f'<g transform="translate(32 32) rotate({spec["tilt"]})">{square}{sign}</g></svg>\n'
    )


def pattern(spec):
    edge = spec["edge"]
    width = round(3 ** 0.5 * edge, 3)
    faces = {"left": [], "right": []}
    if spec["shape"] == "blocks":
        height = 3 * edge
        for cx, cy in ((0, 0), (width, 0), (0, height), (width, height), (width / 2, height / 2)):
            centre, bottom = (cx, cy), (cx, cy + edge)
            upper_left, upper_right = (cx - width / 2, cy - edge / 2), (cx + width / 2, cy - edge / 2)
            lower_left, lower_right = (cx - width / 2, cy + edge / 2), (cx + width / 2, cy + edge / 2)
            faces["left"].append([upper_left, centre, bottom, lower_left])
            faces["right"].append([centre, upper_right, lower_right, bottom])
    else:
        height = 2 * edge
        for dy in (-height, 0, height):
            faces["left"].append([(0, dy), (width / 2, dy + edge / 2), (width / 2, dy + 3 * edge / 2), (0, dy + edge)])
            faces["right"].append([(width / 2, dy + edge / 2), (width, dy), (width, dy + edge), (width / 2, dy + 3 * edge / 2)])
    paths = "".join(
        f'<path d="{" ".join("M" + " L".join(f"{x:g} {y:g}" for x, y in face) + "Z" for face in faces[side])}" fill-opacity="{spec[side]}"/>'
        for side in faces
        if spec[side] > 0
    )
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width:g}" height="{height:g}" viewBox="0 0 {width:g} {height:g}">'
        f"{paths}</svg>"
    )


def icon(path):
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000000" stroke-width="2" '
        f'stroke-linecap="round" stroke-linejoin="round"><path d="{path}"/></svg>\n'
    )


def main():
    config = load()
    OUT.mkdir(exist_ok=True)
    for name, path in config["icons"].items():
        (OUT / f"icon-{name}.svg").write_text(icon(path), encoding="utf-8", newline="\n")
    for spec in config["patterns"]:
        (OUT / f"pattern-{spec['name']}.svg").write_text(pattern(spec) + chr(10), encoding="utf-8", newline=chr(10))
    for name in ("logo.svg", "favicon.svg"):
        (OUT / name).write_text(logo(config["mark"]), encoding="utf-8", newline="\n")
    for path in sorted(OUT.iterdir()):
        print(path.name, path.stat().st_size)


if __name__ == "__main__":
    main()
