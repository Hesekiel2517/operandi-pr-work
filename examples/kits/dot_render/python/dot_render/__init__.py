# SPDX-License-Identifier: GPL-3.0-or-later
"""Draws every point of the scene as a dot. Where this kit draws, yours
sends the scene to its renderer and waits for the picture."""
import array
import math
import struct
import threading

import operandi

DOTS = "dot_render.dots"
SETTING = "operandi.render.rendererSetting"


def start(kit):
    """Runs when the kit is turned on."""
    operandi.on("render_settings_changed", _rows_changed)
    operandi.on("scene_loaded", lambda event: readPalette())
    readPalette()


def _rows_changed(event):
    if "palette" in event["settings"].get(DOTS, []):
        readPalette()


def readPalette():
    """Lists the palette's colors in Dot Color. The scene keeps its color
    whether or not this palette has it."""
    path = operandi.query(SETTING, renderer=DOTS, key="palette")
    white = {"value": "", "label": "White"}
    operandi.renderer_choices("color", [white] + list(_palette(path)), renderer="dots")


def defaults():
    """One undo step, as everything one command does is."""
    for setting in operandi.query(SETTING, renderer=DOTS):
        operandi.run(SETTING, renderer=DOTS, key=setting["key"], value=setting["default"])


def _palette(path):
    """The colors in a palette file, by name; none if it can't be read."""
    colors = {}
    try:
        with open(str(path), encoding="utf-8") as f:
            for line in f:
                name, *rgb = line.rsplit(None, 3)
                colors[name] = [float(c) for c in rgb]
    except (OSError, ValueError):
        pass
    return colors


def renderFrame(job):
    """Starts one frame and returns at once: Operandi waits for this
    function, but not for the frame."""
    job = operandi.render_job(job)
    if job.camera["projection"] != "perspective":
        raise operandi.CommandError("Dots needs a perspective camera")
    # Operandi's functions work here, not in the thread below. This is the
    # scene as it was when the frame started, whatever changes from now on.
    scene = job.scene_snapshot(geometry="all")
    threading.Thread(target=_draw, args=(job, scene), daemon=True).start()


def _draw(job, scene):
    try:
        picture = _dots(job, scene)
        _write_exr(job.picture(), job.width, job.height, picture)
        job.done()
    except Exception as e:
        # Always end the frame, or Operandi waits until the time limit.
        job.fail("{}: {}".format(type(e).__name__, e))


def _dots(job, scene):
    """RGBA floats, linear, top row first."""
    w, h = job.width, job.height
    picture = array.array("f", bytes(w * h * 16))
    meshes = [m for m in scene["meshes"] if m["visible"] and m.get("points")]
    size, fade = job.settings["size"], None
    if job.settings["look"] == "depth":
        fade = job.settings["fade"]
    job.status("Drawing {} meshes".format(len(meshes)))
    drawn = 0
    for n, mesh in enumerate(meshes):
        if job.cancelled:
            break  # What is drawn so far is kept.
        for point in _in_world(mesh):
            at = _on_picture(job, point)
            if at is None:
                continue
            drawn += 1
            light = math.exp(-at[2] / fade) if fade else 1.0
            for y in range(max(0, at[1] - size // 2), min(h, at[1] - size // 2 + size)):
                for x in range(max(0, at[0] - size // 2), min(w, at[0] - size // 2 + size)):
                    i = (y * w + x) * 4
                    if light >= picture[i]:
                        picture[i:i + 4] = array.array("f", (light, light, light, 1.0))
        job.progress((n + 1) / len(meshes))
    color = _palette(job.settings["palette"]).get(job.settings["color"])
    for channel, amount in enumerate(color or ()):
        tinted = (light * amount for light in picture[channel::4])
        picture[channel::4] = array.array("f", tinted)
    job.note("Drew {} dots".format(drawn))
    return picture


def _in_world(mesh):
    x, y, z, origin = mesh["world"]
    for p in mesh["points"]:
        yield [p[0] * x[k] + p[1] * y[k] + p[2] * z[k] + origin[k] for k in range(3)]


def _on_picture(job, point):
    """The pixel a point falls on and its distance, or None behind the
    camera. The camera looks down its own -Z; its transform is three rows
    of four numbers, the axes in the first three columns."""
    t = job.camera["transform"]
    d = [point[k] - t[k * 4 + 3] for k in range(3)]
    right, up, back = (sum(d[k] * t[k * 4 + c] for k in range(3)) for c in range(3))
    if back >= -1e-6:
        return None
    half = math.tan(math.radians(job.camera["fov_degrees"]) / 2)
    y = up / -back / half
    x = right / -back / half * job.height / job.width
    # Where the camera's film offset moves the middle to.
    shift = job.camera["film_shift"]
    return (int((x - shift[0] + 1) / 2 * job.width),
            int((1 - y + shift[1]) / 2 * job.height), -back)


def _write_exr(path, w, h, rgba):
    """A plain OpenEXR file: one part, 32-bit floats, no compression."""
    def attribute(name, kind, data):
        return name + b"\0" + kind + b"\0" + struct.pack("<i", len(data)) + data

    names = b"ABGR"  # OpenEXR keeps channels in this order.
    channels = b"".join(struct.pack("<2s4i", bytes([c]) + b"\0", 2, 0, 1, 1)
                        for c in names) + b"\0"
    window = struct.pack("<4i", 0, 0, w - 1, h - 1)
    head = struct.pack("<2i", 20000630, 2) + b"".join((
        attribute(b"channels", b"chlist", channels),
        attribute(b"compression", b"compression", b"\0"),
        attribute(b"dataWindow", b"box2i", window),
        attribute(b"displayWindow", b"box2i", window),
        attribute(b"lineOrder", b"lineOrder", b"\0"),
        attribute(b"pixelAspectRatio", b"float", struct.pack("<f", 1)),
        attribute(b"screenWindowCenter", b"v2f", struct.pack("<2f", 0, 0)),
        attribute(b"screenWindowWidth", b"float", struct.pack("<f", 1)),
    )) + b"\0"
    row = w * 16
    first = len(head) + h * 8
    with open(path, "wb") as f:
        f.write(head)
        for y in range(h):
            f.write(struct.pack("<Q", first + y * (row + 8)))
        for y in range(h):
            f.write(struct.pack("<2i", y, row))
            line = rgba[y * w * 4:(y + 1) * w * 4]
            for c in (3, 2, 1, 0):
                f.write(line[c::4].tobytes())
