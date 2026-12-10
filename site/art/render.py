import json
import math
import sys
from pathlib import Path

import bpy
import numpy as np
from mathutils import Vector

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.dont_write_bytecode = True
import art

CACHE = HERE / ".cache"
OUT = HERE.parent / "images"
ARGS = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
PREVIEW = "--preview" in ARGS
ONLY = [arg for arg in ARGS if not arg.startswith("--")]


def linear(colour):
    return [(channel / 255) ** 2.2 for channel in colour]


def pick(enum_items, *wanted):
    names = [item.identifier for item in enum_items]
    for want in wanted:
        for name in names:
            if want in name:
                return name
    return names[0]


def use_gpu(scene):
    preferences = bpy.context.preferences.addons["cycles"].preferences
    for kind in ("OPTIX", "CUDA", "HIP", "ONEAPI", "METAL"):
        try:
            preferences.compute_device_type = kind
        except TypeError:
            continue
        preferences.get_devices()
        devices = [device for device in preferences.devices if device.type == kind]
        if devices:
            for device in devices:
                device.use = True
            scene.cycles.device = "GPU"
            return kind
    return "CPU"


def stage(spec):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    device = use_gpu(scene)
    scene.cycles.samples = 16 if PREVIEW else spec["samples"]
    scene.cycles.use_denoising = True
    scene.cycles.max_bounces = 6
    scene.view_settings.view_transform = spec["view"]
    scene.view_settings.look = spec["look"]
    scene.view_settings.exposure = spec["exposure"]
    scene.render.image_settings.file_format = "WEBP"
    scene.render.image_settings.quality = spec["quality"]
    scene.render.resolution_percentage = 40 if PREVIEW else 100

    light = bpy.data.lights.new("sun", "SUN")
    light.color = linear(art.rgb(spec["sun"]))
    light.energy = spec["sun_strength"]
    light.angle = math.radians(spec["sun_softness"])
    sun = bpy.data.objects.new("sun", light)
    scene.collection.objects.link(sun)

    scene.world = bpy.data.worlds.new("sky")
    tree = scene.world.node_tree
    background = next(node for node in tree.nodes if node.type == "BACKGROUND")
    sky = tree.nodes.new("ShaderNodeTexSky")
    sky.sky_type = pick(sky.bl_rna.properties["sky_type"].enum_items, "MULTIPLE", "NISHITA", "SINGLE", "HOSEK")
    if hasattr(sky, "sun_disc"):
        sky.sun_disc = False
    tree.links.new(sky.outputs["Color"], background.inputs["Color"])
    background.inputs["Strength"].default_value = spec["sky_strength"]

    camera = bpy.data.cameras.new("camera")
    camera.clip_end = 20000
    camera_object = bpy.data.objects.new("camera", camera)
    scene.collection.objects.link(camera_object)
    scene.camera = camera_object
    return scene, sun, sky, device


def aim(scene, sun, sky, meta, shot):
    elevation, bearing = (math.radians(angle) for angle in shot["sun"])
    toward_sun = Vector((math.sin(bearing) * math.cos(elevation), math.cos(bearing) * math.cos(elevation), math.sin(elevation)))
    sun.rotation_euler = toward_sun.to_track_quat("Z", "Y").to_euler()
    sky.sun_elevation = elevation
    sky.sun_rotation = math.pi / 2 - bearing
    x0, z0 = meta["origin"]

    def place(point):
        x, y, z = point
        return Vector((x - x0, -(z - z0), y))

    scene.camera.data.lens = shot["lens"]
    scene.camera.location = place(shot["camera"])
    scene.camera.rotation_euler = (place(shot["target"]) - scene.camera.location).to_track_quat("-Z", "Y").to_euler()
    scene.render.resolution_x, scene.render.resolution_y = shot["size"]


def hazed(tree, shader, spec):
    camera = tree.nodes.new("ShaderNodeCameraData")
    path = tree.nodes.new("ShaderNodeLightPath")
    scaled = tree.nodes.new("ShaderNodeMath")
    scaled.operation = "MULTIPLY"
    scaled.inputs[1].default_value = -spec["haze"]
    tree.links.new(camera.outputs["View Distance"], scaled.inputs[0])
    clear = tree.nodes.new("ShaderNodeMath")
    clear.operation = "EXPONENT"
    tree.links.new(scaled.outputs[0], clear.inputs[0])
    thick = tree.nodes.new("ShaderNodeMath")
    thick.operation = "SUBTRACT"
    thick.inputs[0].default_value = 1
    tree.links.new(clear.outputs[0], thick.inputs[1])
    only_camera = tree.nodes.new("ShaderNodeMath")
    only_camera.operation = "MULTIPLY"
    tree.links.new(thick.outputs[0], only_camera.inputs[0])
    tree.links.new(path.outputs["Is Camera Ray"], only_camera.inputs[1])
    glow = tree.nodes.new("ShaderNodeEmission")
    glow.inputs["Color"].default_value = linear(art.rgb(spec["haze_colour"])) + [1]
    glow.inputs["Strength"].default_value = spec["sky_strength"]
    mix = tree.nodes.new("ShaderNodeMixShader")
    tree.links.new(only_camera.outputs[0], mix.inputs[0])
    tree.links.new(shader, mix.inputs[1])
    tree.links.new(glow.outputs[0], mix.inputs[2])
    return mix.outputs[0]


def material(name, image, spec, kind):
    mat = bpy.data.materials.new(name)
    tree = mat.node_tree
    bsdf = next(node for node in tree.nodes if node.type == "BSDF_PRINCIPLED")
    output = next(node for node in tree.nodes if node.type == "OUTPUT_MATERIAL")
    texture = tree.nodes.new("ShaderNodeTexImage")
    texture.image = image
    texture.interpolation = "Closest"
    tint = tree.nodes.new("ShaderNodeAttribute")
    tint.attribute_name = "tint"
    colour = tree.nodes.new("ShaderNodeMix")
    colour.data_type = "RGBA"
    colour.blend_type = "MULTIPLY"
    colour.inputs[0].default_value = 1
    tree.links.new(texture.outputs["Color"], colour.inputs[6])
    tree.links.new(tint.outputs["Color"], colour.inputs[7])
    tree.links.new(colour.outputs[2], bsdf.inputs["Base Color"])
    if kind == "water":
        bsdf.inputs["Roughness"].default_value = 0.06
        bsdf.inputs["IOR"].default_value = 1.33
        bsdf.inputs["Alpha"].default_value = 1 - spec["water_clear"]
    else:
        bsdf.inputs["Roughness"].default_value = 0.9
        cut = tree.nodes.new("ShaderNodeMath")
        cut.operation = "GREATER_THAN"
        cut.inputs[1].default_value = 0.5
        tree.links.new(texture.outputs["Alpha"], cut.inputs[0])
        tree.links.new(cut.outputs[0], bsdf.inputs["Alpha"])
    if kind == "glow":
        tree.links.new(colour.outputs[2], bsdf.inputs["Emission Color"])
        bsdf.inputs["Emission Strength"].default_value = 4
    tree.links.new(hazed(tree, bsdf.outputs[0], spec), output.inputs["Surface"])
    return mat


def build(spec):
    meta = json.loads((CACHE / "meta.json").read_text(encoding="utf-8"))
    faces = meta["faces"]
    verts = np.frombuffer((CACHE / "verts.bin").read_bytes(), dtype=np.float32)
    uvs = np.frombuffer((CACHE / "uvs.bin").read_bytes(), dtype=np.float32).reshape(-1, 3)
    tints = np.frombuffer((CACHE / "tint.bin").read_bytes(), dtype=np.float32).reshape(-1, 3)
    kinds = np.frombuffer((CACHE / "kinds.bin").read_bytes(), dtype=np.uint8).astype(np.int32)

    mesh = bpy.data.meshes.new("world")
    mesh.vertices.add(faces * 4)
    mesh.vertices.foreach_set("co", verts)
    mesh.loops.add(faces * 4)
    mesh.loops.foreach_set("vertex_index", np.arange(faces * 4, dtype=np.int32))
    mesh.polygons.add(faces)
    mesh.polygons.foreach_set("loop_start", np.arange(0, faces * 4, 4, dtype=np.int32))
    mesh.update(calc_edges=True)

    per_row, tile = meta["per_row"], meta["tile"]
    size = per_row * tile
    index = uvs[:, 0].astype(np.int32)
    u = ((index % per_row) * tile + uvs[:, 1]) / size
    v = 1 - ((index // per_row) * tile + uvs[:, 2]) / size
    mesh.uv_layers.new(name="atlas").data.foreach_set("uv", np.stack([u, v], axis=1).astype(np.float32).ravel())
    rgba = np.concatenate([np.power(tints, 2.2), np.ones((faces, 1), dtype=np.float32)], axis=1)
    mesh.attributes.new("tint", "FLOAT_COLOR", "FACE").data.foreach_set("color", rgba.astype(np.float32).ravel())

    image = bpy.data.images.load(str(CACHE / "atlas.png"))
    for kind in ("block", "glow", "water"):
        mesh.materials.append(material(f"world {kind}", image, spec, kind))
    mesh.polygons.foreach_set("material_index", kinds)
    bpy.context.scene.collection.objects.link(bpy.data.objects.new("world", mesh))
    return meta


def main():
    config = art.load()
    spec = config["scene"]
    if not (CACHE / "meta.json").exists():
        sys.exit("no world geometry; run site/art/scene.py first")
    scene, sun, sky, device = stage(spec)
    meta = build(spec)
    for shot in config["shots"]:
        if ONLY and shot["name"] not in ONLY:
            continue
        aim(scene, sun, sky, meta, shot)
        path = CACHE / f"preview-{shot['name']}.webp" if PREVIEW else OUT / f"scene-{shot['name']}.webp"
        scene.render.filepath = str(path)
        bpy.ops.render.render(write_still=True)
        print(shot["name"], device, path)


main()
