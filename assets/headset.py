"""Turntable sheet of the Logitech G435 from Logitech's own AR model.

Usage: blender -b --factory-startup -P headset.py -- MODEL.glb OUT.png [SIZE] [FRAMES] [COLUMNS]
"""
import math, os, sys, tempfile
import bpy
import numpy as np
from mathutils import Vector

args = sys.argv[sys.argv.index("--") + 1:]
glb, out = args[0], args[1]
size = int(args[2]) if len(args) > 2 else 240
frames = int(args[3]) if len(args) > 3 else 48
columns = int(args[4]) if len(args) > 4 else 8
# Yaw of frame 0; the product-photo three-quarter view.
start = float(os.environ.get("HEADSET_START", "140"))
# Fixed angles for test strips, comma separated degrees.
angles = os.environ.get("HEADSET_ANGLES")

bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
bpy.ops.import_scene.gltf(filepath=glb)

pivot = bpy.data.objects.new("pivot", None)
scene.collection.objects.link(pivot)
meshes = [o for o in scene.objects if o.type == "MESH"]
pts = [o.matrix_world @ Vector(c) for o in meshes for c in o.bound_box]
lo = Vector([min(p[i] for p in pts) for i in range(3)])
hi = Vector([max(p[i] for p in pts) for i in range(3)])
centre = (lo + hi) / 2
for o in scene.objects:
    if o.parent is None and o is not pivot:
        o.parent = pivot
        o.matrix_parent_inverse = pivot.matrix_world.inverted()
        o.location -= centre
height = hi.z - lo.z
width = max(hi.x - lo.x, hi.y - lo.y)

def point_at(obj, target):
    obj.rotation_euler = (Vector(target) - obj.location).to_track_quat("-Z", "Y").to_euler()

cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
cam.data.type = "ORTHO"
cam.data.ortho_scale = max(height, width) * 1.12
cam.location = (0, -1.0, 0.18)
point_at(cam, (0, 0, 0))
scene.collection.objects.link(cam)
scene.camera = cam

# Key and fill from the front, cool rims from behind so black reads on a dark panel.
for loc, energy, color, sz in [((-0.6, -0.8, 0.6), 38, (1, 0.97, 0.93), 0.5),
                               ((0.8, -0.5, 0.0), 20, (0.85, 0.88, 1.0), 0.5),
                               ((0.6, 0.7, 0.5), 90, (0.70, 0.75, 1.0), 0.25),
                               ((-0.7, 0.6, 0.1), 70, (0.70, 0.75, 1.0), 0.25),
                               ((0, 0.2, 0.9), 30, (1, 1, 1), 0.4)]:
    light = bpy.data.lights.new("l", "AREA")
    light.energy, light.color, light.size = energy, color, sz
    o = bpy.data.objects.new("l", light)
    o.location = loc
    point_at(o, (0, 0, 0))
    scene.collection.objects.link(o)

world = bpy.data.worlds.new("w")
world.use_nodes = True
world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.07, 0.07, 0.085, 1)
scene.world = world
scene.render.engine = "CYCLES"
scene.cycles.samples = 64
scene.cycles.use_denoising = True
scene.view_settings.view_transform = "Standard"
scene.render.film_transparent = True
scene.render.resolution_x = scene.render.resolution_y = size
scene.render.image_settings.color_mode = "RGBA"

yaws = [float(a) for a in angles.split(",")] if angles else [start + 360 * i / frames for i in range(frames)]
rows = math.ceil(len(yaws) / columns)
sheet = np.zeros((rows * size, columns * size, 4), dtype=np.float32)
tmp = tempfile.mkdtemp()
for i, yaw in enumerate(yaws):
    pivot.rotation_euler = (0, 0, math.radians(yaw))
    path = os.path.join(tmp, f"{i:02d}.png")
    scene.render.filepath = path
    bpy.ops.render.render(write_still=True)
    img = bpy.data.images.load(path)
    px = np.array(img.pixels[:], dtype=np.float32).reshape(size, size, 4)
    bpy.data.images.remove(img)
    os.remove(path)
    r, c = divmod(i, columns)
    # Blender pixel rows run bottom-up.
    y0 = (rows - 1 - r) * size
    sheet[y0:y0 + size, c * size:(c + 1) * size] = px
os.rmdir(tmp)
img = bpy.data.images.new("sheet", columns * size, rows * size, alpha=True)
img.pixels[:] = sheet.ravel()
img.filepath_raw = out
img.file_format = "PNG"
img.save()
