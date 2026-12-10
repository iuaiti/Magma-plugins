import struct
import sys
import zlib

MIN_Y = -64
HEIGHT = 384


def read_nbt(data):
    position = 0

    def take(size):
        nonlocal position
        chunk = data[position : position + size]
        position += size
        return chunk

    def text():
        (length,) = struct.unpack(">H", take(2))
        return take(length).decode("utf-8", "replace")

    def payload(kind):
        if kind == 1:
            return struct.unpack(">b", take(1))[0]
        if kind == 2:
            return struct.unpack(">h", take(2))[0]
        if kind == 3:
            return struct.unpack(">i", take(4))[0]
        if kind == 4:
            return struct.unpack(">q", take(8))[0]
        if kind == 5:
            return struct.unpack(">f", take(4))[0]
        if kind == 6:
            return struct.unpack(">d", take(8))[0]
        if kind == 7:
            (length,) = struct.unpack(">i", take(4))
            return take(length)
        if kind == 8:
            return text()
        if kind == 9:
            inner, length = struct.unpack(">bi", take(5))
            return [payload(inner) for _ in range(length)]
        if kind == 10:
            compound = {}
            while True:
                (inner,) = struct.unpack(">b", take(1))
                if inner == 0:
                    return compound
                name = text()
                compound[name] = payload(inner)
        if kind == 11:
            (length,) = struct.unpack(">i", take(4))
            return list(struct.unpack(f">{length}i", take(4 * length)))
        if kind == 12:
            (length,) = struct.unpack(">i", take(4))
            return list(struct.unpack(f">{length}q", take(8 * length)))
        raise ValueError(f"unknown NBT tag {kind}")

    (kind,) = struct.unpack(">b", take(1))
    text()
    return payload(kind)


def chunks(region):
    data = region.read_bytes()
    for index in range(1024):
        (entry,) = struct.unpack(">I", data[index * 4 : index * 4 + 4])
        if entry == 0:
            continue
        start = (entry >> 8) * 4096
        length, compression = struct.unpack(">IB", data[start : start + 5])
        if compression != 2:
            sys.exit(f"chunk {index} uses compression {compression}, only zlib is read")
        yield index % 32, index // 32, read_nbt(zlib.decompress(data[start + 5 : start + 4 + length]))


def unpack(longs, bits, count):
    per_long = 64 // bits
    mask = (1 << bits) - 1
    values = []
    for value in longs:
        value &= (1 << 64) - 1
        for slot in range(per_long):
            values.append((value >> (slot * bits)) & mask)
    return values[:count]


def block_name(entry):
    if isinstance(entry, dict) and "" in entry:
        entry = entry[""]
    name = entry if isinstance(entry, str) else entry.get("id") or entry["Name"]
    return name.removeprefix("minecraft:")


def column_blocks(chunk):
    sections = {}
    for section in chunk["sections"]:
        states = section.get("block_states")
        if not states:
            continue
        palette = [block_name(entry) for entry in states["palette"]]
        if "data" in states:
            bits = max(4, (len(palette) - 1).bit_length())
            indices = unpack(states["data"], bits, 4096)
        else:
            indices = [0] * 4096
        sections[section["Y"]] = (palette, indices)

    def block(x, y, z):
        found = sections.get(y >> 4)
        if found is None:
            return "air"
        palette, indices = found
        return palette[indices[((y & 15) * 16 + z) * 16 + x]]

    return block


def block_state(entry):
    if isinstance(entry, dict) and "" in entry:
        entry = entry[""]
    if isinstance(entry, str):
        return entry.removeprefix("minecraft:"), {}
    name = entry.get("id") or entry["Name"]
    properties = entry.get("properties") or entry.get("Properties") or {}
    return name.removeprefix("minecraft:"), properties


def sections_of(chunk):
    found = {}
    for section in chunk["sections"]:
        states = section.get("block_states")
        if not states:
            continue
        palette = [block_state(entry) for entry in states["palette"]]
        if "data" in states:
            indices = unpack(states["data"], max(4, (len(palette) - 1).bit_length()), 4096)
        else:
            indices = [0] * 4096
        biomes = section.get("biomes", {})
        biome_palette = [name.removeprefix("minecraft:") for name in biomes.get("palette", ["plains"])]
        if "data" in biomes:
            biome_indices = unpack(biomes["data"], max(1, (len(biome_palette) - 1).bit_length()), 64)
        else:
            biome_indices = [0] * 64
        found[section["Y"]] = (palette, indices, biome_palette, biome_indices)
    return found
