import math
import random
import sys
from pathlib import Path

import bpy
from mathutils import Euler, Vector

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.dont_write_bytecode = True
import art

OUT = HERE.parent / "images"
TEXELS = art.TEXELS
ARGS = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
PREVIEW = "--preview" in ARGS
FACES = (
    ("top", (0, 1, 0), (0, 1, 0), (1, 0, 0), (0, 0, 1)),
    ("bottom", (0, -1, 0), (0, 0, 0), (1, 0, 0), (0, 0, 1)),
    ("side", (1, 0, 0), (1, 1, 1), (0, 0, -1), (0, -1, 0)),
    ("side", (-1, 0, 0), (0, 1, 0), (0, 0, 1), (0, -1, 0)),
    ("side", (0, 0, 1), (0, 1, 1), (1, 0, 0), (0, -1, 0)),
    ("side", (0, 0, -1), (1, 1, 0), (-1, 0, 0), (0, -1, 0)),
)


def add(*vectors):
    return tuple(sum(parts) for parts in zip(*vectors))


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def to_blender(point):
    x, y, z = point
    return (x, -z, y)


def corners(blocks):
    return [to_blender((x + dx, y + dy, z + dz)) for (x, y, z) in blocks for dx in (0, 1) for dy in (0, 1) for dz in (0, 1)]


def linear(hex_colour):
    channels = [channel / 255 for channel in art.rgb(hex_colour)]
    return [c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in channels]


def visible_faces(blocks, textures, seed, water_height):
    for (x, y, z), kind in sorted(blocks.items()):
        height = water_height if kind == "water" else 1
        for side, normal, origin, across, down in FACES:
            neighbour = blocks.get(add((x, y, z), normal))
            if neighbour is not None and (neighbour != "water" or kind == "water"):
                continue
            rng = random.Random(f"{seed}:{x}:{y}:{z}:{normal}")
            texture = "dirt" if kind == "grass" and side == "bottom" else kind
            grid = textures.face(texture, "side" if side == "side" else "top", rng)
            quad = [origin, add(origin, across), add(origin, across, down), add(origin, down)]
            uvs = [(0, 1), (1, 1), (1, 0), (0, 0)]
            if sum(a * b for a, b in zip(cross(across, down), normal)) < 0:
                quad.reverse()
                uvs.reverse()
            points = [to_blender((x + cx, y + cy * height, z + cz)) for cx, cy, cz in quad]
            yield points, uvs, grid, kind == "water"


def atlas(name, grids):
    per_row = math.ceil(math.sqrt(len(grids)))
    size = per_row * TEXELS
    pixels = [0.0] * (size * size * 4)
    for index, grid in enumerate(grids):
        tx, ty = index % per_row, index // per_row
        for row in range(TEXELS):
            for column in range(TEXELS):
                px, py = tx * TEXELS + column, ty * TEXELS + TEXELS - 1 - row
                offset = (py * size + px) * 4
                pixels[offset : offset + 4] = [channel / 255 for channel in grid[row][column]] + [1.0]
    image = bpy.data.images.new(name, size, size, alpha=True)
    image.pixels.foreach_set(pixels)
    return image, per_row


def material(name, image, roughness):
    mat = bpy.data.materials.new(name)
    tree = mat.node_tree
    bsdf = next(node for node in tree.nodes if node.type == "BSDF_PRINCIPLED")
    texture = tree.nodes.new("ShaderNodeTexImage")
    texture.image = image
    texture.interpolation = "Closest"
    tree.links.new(texture.outputs["Color"], bsdf.inputs["Base Color"])
    bsdf.inputs["Roughness"].default_value = roughness
    return mat


def build(name, blocks, textures, config):
    spec = config["render"]
    faces = list(visible_faces(blocks, textures, config["seed"], spec["water_height"]))
    image, per_row = atlas(name, [grid for _, _, grid, _ in faces])
    inset = 0.001 / per_row
    verts, polygons, loop_uvs, water = [], [], [], []
    for index, (points, uvs, _, is_water) in enumerate(faces):
        tx, ty = index % per_row, index // per_row
        polygons.append(list(range(len(verts), len(verts) + 4)))
        verts.extend(points)
        for u, v in uvs:
            loop_uvs.append(((tx + u) / per_row + (inset if u == 0 else -inset), (ty + v) / per_row + (inset if v == 0 else -inset)))
        water.append(1 if is_water else 0)
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(verts, [], polygons)
    layer = mesh.uv_layers.new(name="atlas")
    for loop, uv in zip(layer.data, loop_uvs):
        loop.uv = uv
    mesh.materials.append(material(f"{name} blocks", image, spec["roughness"]))
    mesh.materials.append(material(f"{name} water", image, spec["water_roughness"]))
    mesh.polygons.foreach_set("material_index", water)
    bpy.context.scene.collection.objects.link(bpy.data.objects.new(name, mesh))


def stage(config):
    spec = config["render"]
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 16 if PREVIEW else spec["samples"]
    scene.cycles.use_denoising = True
    scene.render.film_transparent = True
    scene.render.image_settings.file_format = "WEBP"
    scene.render.image_settings.quality = spec["quality"]
    scene.render.image_settings.color_mode = "RGBA"
    scene.view_settings.view_transform = "Standard"
    scene.world = bpy.data.worlds.new("sky")
    background = next(node for node in scene.world.node_tree.nodes if node.type == "BACKGROUND")
    background.inputs["Color"].default_value = linear(spec["sky"]) + [1.0]
    background.inputs["Strength"].default_value = spec["sky_strength"]
    sun = bpy.data.lights.new("sun", "SUN")
    sun.color = linear(spec["sun"])
    sun.energy = spec["sun_strength"]
    sun.angle = math.radians(spec["sun_softness"])
    sun_object = bpy.data.objects.new("sun", sun)
    sun_object.rotation_euler = Euler((math.radians(90 - spec["sun_elevation"]), 0, math.radians(spec["sun_azimuth"])))
    scene.collection.objects.link(sun_object)
    return scene


def shoot(scene, fit, width, config, path):
    spec = config["render"]
    rotation = Euler((math.radians(90 - spec["camera_elevation"]), 0, math.radians(45)))
    matrix = rotation.to_matrix()
    right, up, forward = matrix.col[0], matrix.col[1], -matrix.col[2]
    across = [Vector(point).dot(right) for point in fit]
    upward = [Vector(point).dot(up) for point in fit]
    span_x, span_y = max(across) - min(across), max(upward) - min(upward)
    camera = bpy.data.cameras.new("camera")
    camera.type = "ORTHO"
    camera.sensor_fit = "HORIZONTAL"
    camera.ortho_scale = span_x * spec["margin"]
    camera.clip_end = 500
    centre = right * (max(across) + min(across)) / 2 + up * (max(upward) + min(upward)) / 2
    camera_object = bpy.data.objects.new("camera", camera)
    camera_object.rotation_euler = rotation
    camera_object.location = centre - forward * 100
    scene.collection.objects.link(camera_object)
    scene.camera = camera_object
    scene.render.resolution_x = width
    scene.render.resolution_y = round(width * span_y / span_x)
    scene.render.resolution_percentage = 50 if PREVIEW else 100
    scene.render.filepath = str(path)
    bpy.ops.render.render(write_still=True)


def main():
    config = art.load()
    textures = art.Textures(config["palette"])
    spec = config["render"]
    scene = stage(config)
    blocks = art.island(config["island"], config["seed"])
    build("island", blocks, textures, config)
    shoot(scene, corners(blocks), spec["island_width"], config, OUT / "island.webp")


main()
