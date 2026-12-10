import array
import collections
import io
import json
import math
import os
import sys
import zipfile
from pathlib import Path

from PIL import Image, ImageChops

sys.dont_write_bytecode = True
import art
from region import chunks, sections_of

CACHE = art.HERE / ".cache"
GENERATED = art.HERE.parent.parent / ".vanilla" / "26.3" / "generated"
BIOMES = GENERATED / "data" / "minecraft" / "worldgen" / "biome"
TILE = 16
INSET = 0.02
AIR = {"air", "cave_air", "void_air"}
FACES = {
    "down": ((0, -1, 0), lambda f, t: [(f[0], f[1], t[2]), (t[0], f[1], t[2]), (t[0], f[1], f[2]), (f[0], f[1], f[2])], lambda f, t: [f[0], 16 - t[2], t[0], 16 - f[2]]),
    "up": ((0, 1, 0), lambda f, t: [(f[0], t[1], f[2]), (t[0], t[1], f[2]), (t[0], t[1], t[2]), (f[0], t[1], t[2])], lambda f, t: [f[0], f[2], t[0], t[2]]),
    "north": ((0, 0, -1), lambda f, t: [(t[0], t[1], f[2]), (f[0], t[1], f[2]), (f[0], f[1], f[2]), (t[0], f[1], f[2])], lambda f, t: [16 - t[0], 16 - t[1], 16 - f[0], 16 - f[1]]),
    "south": ((0, 0, 1), lambda f, t: [(f[0], t[1], t[2]), (t[0], t[1], t[2]), (t[0], f[1], t[2]), (f[0], f[1], t[2])], lambda f, t: [f[0], 16 - t[1], t[0], 16 - f[1]]),
    "west": ((-1, 0, 0), lambda f, t: [(f[0], t[1], f[2]), (f[0], t[1], t[2]), (f[0], f[1], t[2]), (f[0], f[1], f[2])], lambda f, t: [f[2], 16 - t[1], t[2], 16 - f[1]]),
    "east": ((1, 0, 0), lambda f, t: [(t[0], t[1], t[2]), (t[0], t[1], f[2]), (t[0], f[1], f[2]), (t[0], f[1], t[2])], lambda f, t: [16 - t[2], 16 - t[1], 16 - f[2], 16 - f[1]]),
}
SIDES = {name: direction for name, (direction, _, _) in FACES.items()}


def rotate(point, x_degrees, y_degrees, centre=(8, 8, 8)):
    px, py, pz = (point[i] - centre[i] for i in range(3))
    a = math.radians(-x_degrees)
    py, pz = py * math.cos(a) - pz * math.sin(a), py * math.sin(a) + pz * math.cos(a)
    b = math.radians(-y_degrees)
    px, pz = px * math.cos(b) + pz * math.sin(b), -px * math.sin(b) + pz * math.cos(b)
    return (px + centre[0], py + centre[1], pz + centre[2])


def rotate_element(point, rotation):
    axis = rotation["axis"]
    angle = math.radians(rotation["angle"])
    origin = rotation["origin"]
    p = [point[i] - origin[i] for i in range(3)]
    i, j = {"x": (1, 2), "y": (2, 0), "z": (0, 1)}[axis]
    p[i], p[j] = p[i] * math.cos(angle) - p[j] * math.sin(angle), p[i] * math.sin(angle) + p[j] * math.cos(angle)
    if rotation.get("rescale"):
        scale = 1 / math.cos(math.radians(45 if abs(rotation["angle"]) == 45 else 22.5))
        p[i] *= scale
        p[j] *= scale
    return tuple(p[k] + origin[k] for k in range(3))


class Assets:
    def __init__(self, jar):
        self.zip = zipfile.ZipFile(jar)
        self.cache = {}

    def json(self, path):
        if path not in self.cache:
            try:
                self.cache[path] = json.loads(self.zip.read(f"assets/minecraft/{path}"))
            except KeyError:
                self.cache[path] = None
        return self.cache[path]

    def texture(self, name):
        image = Image.open(io.BytesIO(self.zip.read(f"assets/minecraft/textures/{name}.png"))).convert("RGBA")
        return image.crop((0, 0, image.width, image.width)).resize((TILE, TILE), Image.NEAREST)

    def model(self, name):
        key = ("model", name)
        if key in self.cache:
            return self.cache[key]
        chain = []
        current = name
        while current:
            data = self.json(f"models/{current.removeprefix('minecraft:')}.json")
            if data is None:
                break
            chain.append(data)
            current = data.get("parent")
        textures = {}
        elements = []
        for data in reversed(chain):
            textures.update(data.get("textures", {}))
            if "elements" in data:
                elements = data["elements"]

        def resolve(reference):
            seen = 0
            while reference and reference.startswith("#") and seen < 8:
                reference = textures.get(reference[1:])
                seen += 1
            return reference.removeprefix("minecraft:") if reference else None

        model = {"elements": elements, "resolve": resolve}
        self.cache[key] = model
        return model

    def parts(self, name, properties):
        states = self.json(f"blockstates/{name}.json")
        if states is None:
            return []
        if "variants" in states:
            for key, value in states["variants"].items():
                if all(pair == "" or properties.get(pair.split("=")[0]) == pair.split("=")[1] for pair in key.split(",")):
                    return [value if isinstance(value, list) else [value]]
            return []
        return [part["apply"] if isinstance(part["apply"], list) else [part["apply"]] for part in states["multipart"] if "when" not in part or matches(part["when"], properties)]


def matches(when, properties):
    if "OR" in when:
        return any(matches(option, properties) for option in when["OR"])
    if "AND" in when:
        return all(matches(option, properties) for option in when["AND"])
    return all(str(properties.get(key)) in str(value).split("|") for key, value in when.items())


class Tints:
    def __init__(self, assets, spec):
        self.spec = spec
        self.grass_map = Image.open(io.BytesIO(assets.zip.read("assets/minecraft/textures/colormap/grass.png"))).convert("RGB")
        self.foliage_map = Image.open(io.BytesIO(assets.zip.read("assets/minecraft/textures/colormap/foliage.png"))).convert("RGB")
        self.biomes = {}

    def climate(self, biome):
        if biome not in self.biomes:
            path = BIOMES / f"{biome}.json"
            self.biomes[biome] = json.loads(path.read_text(encoding="utf-8")) if path.exists() else {"temperature": 0.8, "downfall": 0.4, "effects": {}}
        return self.biomes[biome]

    def sample(self, image, data):
        temperature = min(1.0, max(0.0, data["temperature"]))
        downfall = min(1.0, max(0.0, data["downfall"])) * temperature
        return image.getpixel((int((1 - temperature) * 255), int((1 - downfall) * 255)))

    def grass(self, biome):
        data = self.climate(biome)
        effects = data.get("effects", {})
        colour = art.rgb(effects["grass_color"]) if "grass_color" in effects else self.sample(self.grass_map, data)
        modifier = effects.get("grass_color_modifier")
        if modifier == "dark_forest":
            packed = (colour[0] << 16) | (colour[1] << 8) | colour[2]
            packed = ((packed & 0xFEFEFE) + 0x28340A) >> 1
            colour = ((packed >> 16) & 255, (packed >> 8) & 255, packed & 255)
        elif modifier == "swamp":
            colour = art.rgb(self.spec["swamp_grass"])
        return colour

    def foliage(self, biome):
        data = self.climate(biome)
        effects = data.get("effects", {})
        return art.rgb(effects["foliage_color"]) if "foliage_color" in effects else self.sample(self.foliage_map, data)

    def water(self, biome):
        return art.rgb(self.climate(biome).get("effects", {}).get("water_color", "#3f76e4"))

    def of(self, name, biome):
        fixed = self.spec["fixed"]
        if name in fixed:
            return art.rgb(fixed[name])
        if name in self.spec["grass"]:
            return self.grass(biome)
        if name.endswith("_leaves") or name in self.spec["foliage"]:
            return self.foliage(biome)
        return (255, 255, 255)


def default_states():
    report = json.loads((GENERATED / "reports" / "blocks.json").read_text(encoding="utf-8"))
    return {
        name.removeprefix("minecraft:"): next(state.get("properties", {}) for state in block["states"] if state.get("default"))
        for name, block in report.items()
    }


class World:
    def __init__(self, region, area, margin):
        x0, z0, x1, z1 = area
        defaults = default_states()
        self.sections = {}
        for cx, cz, chunk in chunks(region):
            if cx * 16 + 15 < x0 - margin or cx * 16 > x1 + margin or cz * 16 + 15 < z0 - margin or cz * 16 > z1 + margin:
                continue
            for sy, (palette, indices, biome_palette, biome_indices) in sections_of(chunk).items():
                palette = [(name, {**defaults.get(name, {}), **properties}) for name, properties in palette]
                self.sections[(cx, sy, cz)] = (palette, indices, biome_palette, biome_indices)

    def state(self, x, y, z):
        found = self.sections.get((x >> 4, y >> 4, z >> 4))
        if found is None:
            return ("air", {})
        palette, indices, _, _ = found
        return palette[indices[((y & 15) * 16 + (z & 15)) * 16 + (x & 15)]]

    def biome(self, x, y, z):
        found = self.sections.get((x >> 4, y >> 4, z >> 4))
        if found is None:
            return "plains"
        _, _, palette, indices = found
        return palette[indices[(((y & 15) >> 2) * 4 + ((z & 15) >> 2)) * 4 + ((x & 15) >> 2)]]


class Builder:
    def __init__(self, assets, world, tints, spec):
        self.assets = assets
        self.world = world
        self.tints = tints
        self.spec = spec
        self.see_through = spec["see_through"]
        self.wet = set(spec["water_blocks"])
        self.occluding = {}
        self.tiles = {}
        self.verts = array.array("f")
        self.uvs = array.array("f")
        self.tint = array.array("f")
        self.kinds = array.array("B")

    def transparent(self, name):
        return name in self.see_through or any(name.endswith(suffix) for suffix in self.see_through if suffix.startswith("_"))

    def occludes(self, state):
        name, properties = state
        key = (name, tuple(sorted(properties.items())))
        if key not in self.occluding:
            full = False
            if name not in AIR and not self.transparent(name):
                parts = self.assets.parts(name, properties)
                if len(parts) == 1:
                    elements = self.assets.model(parts[0][0]["model"])["elements"]
                    full = len(elements) == 1 and elements[0]["from"] == [0, 0, 0] and elements[0]["to"] == [16, 16, 16]
            self.occluding[key] = full
        return self.occluding[key]

    def watery(self, state):
        name, properties = state
        return name in self.wet or properties.get("waterlogged") == "true"

    def tile(self, texture, overlay=None):
        key = (texture, overlay)
        if key not in self.tiles:
            self.tiles[key] = len(self.tiles)
        return self.tiles[key]

    def quad(self, corners, uv, rotation, tile, tint, kind, offset):
        u1, v1, u2, v2 = uv
        corner_uvs = [(u1, v1), (u2, v1), (u2, v2), (u1, v2)]
        shift = (rotation // 90) % 4
        corner_uvs = corner_uvs[shift:] + corner_uvs[:shift]
        ox, oy, oz = offset
        for (px, py, pz), (u, v) in zip(corners, corner_uvs):
            x, y, z = ox + px / 16, oy + py / 16, oz + pz / 16
            self.verts.extend((x, -z, y))
            self.uvs.extend((tile, min(16 - INSET, max(INSET, u)), min(16 - INSET, max(INSET, v))))
        self.tint.extend(c / 255 for c in tint)
        self.kinds.append(kind)

    def block(self, x, y, z, origin):
        state = self.world.state(x, y, z)
        name, properties = state
        if name in AIR:
            return
        offset = (x - origin[0], y, z - origin[1])
        if self.watery(state):
            self.water(x, y, z, offset)
        if name in self.wet and name not in ("kelp", "kelp_plant", "seagrass", "tall_seagrass"):
            return
        biome = None
        for options in self.assets.parts(name, properties):
            variant = options[(x * 3129871 ^ z * 116129781 ^ y) % len(options)]
            model = self.assets.model(variant["model"])
            rx, ry = variant.get("x", 0), variant.get("y", 0)
            for element in model["elements"]:
                start, end = element["from"], element["to"]
                for face_name, face in element["faces"].items():
                    if "cullface" in face:
                        direction = rotate(SIDES[face["cullface"]], rx, ry, (0, 0, 0))
                        dx, dy, dz = (round(c) for c in direction)
                        neighbour = self.world.state(x + dx, y + dy, z + dz)
                        if self.occludes(neighbour) or (neighbour[0] == name and self.transparent(name) and not name.endswith("_leaves")):
                            continue
                    texture = model["resolve"](face["texture"])
                    if texture is None or texture == "block/grass_block_side_overlay":
                        continue
                    if biome is None:
                        biome = self.world.biome(x, y, z)
                    tint = self.tints.of(name, biome) if "tintindex" in face else (255, 255, 255)
                    if texture == "block/grass_block_side":
                        tile = self.tile(texture, self.tints.grass(biome))
                        tint = (255, 255, 255)
                    else:
                        tile = self.tile(texture)
                    corners = FACES[face_name][1](start, end)
                    if "rotation" in element:
                        corners = [rotate_element(c, element["rotation"]) for c in corners]
                    corners = [rotate(c, rx, ry) for c in corners]
                    uv = face.get("uv") or FACES[face_name][2](start, end)
                    self.quad(corners, uv, face.get("rotation", 0), tile, tint, 1 if name == "lava" else 0, offset)

    def deep(self, colour, depth):
        shade = max(self.spec["water_darkest"], 1 - depth * self.spec["water_fade"])
        return tuple(round(channel * shade) for channel in colour)

    def water(self, x, y, z, offset):
        biome = self.world.biome(x, y, z)
        tint = self.tints.water(biome)
        tile = self.tile("block/water_still")
        above = self.world.state(x, y + 1, z)
        top = 16 if self.watery(above) else self.spec["water_surface"] * 16
        for face_name, (direction, corners_of, uv_of) in FACES.items():
            dx, dy, dz = direction
            neighbour = self.world.state(x + dx, y + dy, z + dz)
            if self.watery(neighbour) or self.occludes(neighbour):
                continue
            if face_name == "down" and neighbour[0] not in AIR:
                continue
            shade = tint
            if face_name == "up":
                depth = 0
                while depth < 32 and self.watery(self.world.state(x, y - depth - 1, z)):
                    depth += 1
                shade = self.deep(tint, depth)
            start, end = (0, 0, 0), (16, top, 16)
            self.quad(corners_of(start, end), uv_of(start, end), 0, tile, shade, 2, offset)

    def sea(self, area, reach):
        x0, z0, x1, z1 = area
        levels = collections.Counter()
        for x in range(x0, x1 + 1):
            for z in (z0, z1):
                for y in range(120, self.spec["floor"], -1):
                    if self.watery(self.world.state(x, y, z)):
                        levels[y] += 1
                        break
        level = levels.most_common(1)[0][0]
        top = level + self.spec["water_surface"]
        tile = self.tile("block/water_still")
        for x in range(x0 - reach, x1 + reach + 1):
            for z in range(z0 - reach, z1 + reach + 1):
                if x0 <= x <= x1 and z0 <= z <= z1:
                    continue
                edge = (min(x1, max(x0, x)), level, min(z1, max(z0, z)))
                tint = self.deep(self.tints.water(self.world.biome(*edge)), 99)
                self.quad([(0, 0, 0), (16, 0, 0), (16, 0, 16), (0, 0, 16)], (0, 0, 16, 16), 0, tile, tint, 2, (x - x0, top, z - z0))
        far = 6000
        inner = (x0 - reach, z0 - reach, x1 + reach + 1, z1 + reach + 1)
        tint = self.deep(self.tints.water("ocean"), 99)
        for ax, az, bx, bz in (
            (-far, -far, far, inner[1]), (-far, inner[3], far, far), (-far, inner[1], inner[0], inner[3]), (inner[2], inner[1], far, inner[3]),
        ):
            corners = [(0, 0, 0), ((bx - ax) * 16, 0, 0), ((bx - ax) * 16, 0, (bz - az) * 16), (0, 0, (bz - az) * 16)]
            self.quad(corners, (7, 7, 9, 9), 0, tile, tint, 2, (ax - x0, top, az - z0))

    def atlas(self):
        per_row = math.ceil(math.sqrt(len(self.tiles)))
        image = Image.new("RGBA", (per_row * TILE, per_row * TILE))
        for (texture, overlay), index in self.tiles.items():
            tile = self.assets.texture(texture)
            if overlay is not None:
                mask = self.assets.texture("block/grass_block_side_overlay")
                tinted = ImageChops.multiply(mask, Image.new("RGBA", mask.size, (*overlay, 255)))
                tile.alpha_composite(tinted)
            image.paste(tile, ((index % per_row) * TILE, (index // per_row) * TILE))
        return image, per_row


def main():
    if len(sys.argv) < 2:
        sys.exit("usage: python site/art/scene.py <r.0.0.mca>")
    config = art.load()
    spec = config["scene"]
    jar = Path(os.path.expandvars(spec["client_jar"]))
    if not jar.exists():
        sys.exit(f"no Minecraft client at {jar}; set [scene] client_jar in art.toml")
    assets = Assets(jar)
    tints = Tints(assets, spec["tints"])
    area = spec["area"]
    x0, z0, x1, z1 = area
    world = World(Path(sys.argv[1]), area, 1)
    builder = Builder(assets, world, tints, spec)
    for (cx, sy, cz), (palette, indices, _, _) in world.sections.items():
        if sy * 16 + 15 < spec["floor"] or all(state[0] in AIR for state in palette):
            continue
        for index, palette_index in enumerate(indices):
            if palette[palette_index][0] in AIR:
                continue
            x, y, z = cx * 16 + (index & 15), sy * 16 + (index >> 8), cz * 16 + ((index >> 4) & 15)
            if x0 <= x <= x1 and z0 <= z <= z1 and y >= spec["floor"]:
                builder.block(x, y, z, (x0, z0))
    builder.sea(area, spec["ocean"])
    CACHE.mkdir(exist_ok=True)
    image, per_row = builder.atlas()
    image.save(CACHE / "atlas.png")
    for name in ("verts", "uvs", "tint", "kinds"):
        (CACHE / f"{name}.bin").write_bytes(getattr(builder, name).tobytes())
    meta = {"faces": len(builder.kinds), "per_row": per_row, "tile": TILE, "origin": [x0, z0]}
    (CACHE / "meta.json").write_text(json.dumps(meta), encoding="utf-8")
    print(meta["faces"], "faces,", len(builder.tiles), "textures")


if __name__ == "__main__":
    main()
