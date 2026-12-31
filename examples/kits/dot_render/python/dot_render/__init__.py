# SPDX-License-Identifier: GPL-3.0-or-later
"""Draws every point of the scene as a dot. Where this kit draws, yours
sends the scene to its renderer and waits for the picture."""
import array
import math
import struct
import threading

import operandi

FAR = 3.4028234663852886e38  # The largest 32-bit float: nothing drawn here.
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


def drawLive(session):
    """Starts a live picture and returns at once, as renderFrame does."""
    live = operandi.live_session(session)
    threading.Thread(target=_follow, args=(live,), daemon=True).start()


def _follow(live):
    """Draws the newest view of the newest scene whenever either changes."""
    try:
        scene = None
        while not live.ended:
            orders = live.orders(wait=0.25)
            if any(o["cmd"] == "scene" for o in orders):
                scene = live.scene_snapshot(geometry="all")
            if orders and scene and live.view and not live.paused:
                _show(live, scene)
    except Exception as e:
        live.fail("{}: {}".format(type(e).__name__, e))


def _show(live, scene):
    view = live.view
    w, h = view["width"], view["height"]
    size, fade = _look(live.settings)
    color = _color(live.settings)
    picture = bytearray(w * h * 4)
    depth = array.array("f", [FAR]) * (w * h)
    for mesh in _drawable(scene):
        for point in _in_world(mesh):
            at = _in_view(view, point)
            if at is None:
                continue
            light = _light(at[2], fade)
            pixel = bytes([_srgb(light * c) for c in color] + [255])
            for i in _dot(at, size, w, h):
                if at[2] < depth[i]:
                    depth[i] = at[2]
                    picture[i * 4:i * 4 + 4] = pixel
    live.show(w, h, picture, depth, finished=True)


def _in_view(view, point):
    """The pixel a point falls on in a live view and its distance."""
    d = [point[k] - view["eye"][k] for k in range(3)]
    x, y, away = (sum(d[k] * view[axis][k] for k in range(3))
                  for axis in ("right", "up", "forward"))
    if away <= view["near"]:
        return None
    if not view["orthographic"]:
        x, y = x / away, y / away
    return (int((x / view["half"][0] + 1) / 2 * view["width"]),
            int((1 - y / view["half"][1]) / 2 * view["height"]), away)


def _srgb(v):
    v = min(max(v, 0.0), 1.0)
    return round(255 * (v * 12.92 if v <= 0.0031308 else 1.055 * v ** (1 / 2.4) - 0.055))


def _look(settings):
    """The dots' size, and the distance they fade over or None."""
    return settings["size"], settings["fade"] if settings["look"] == "depth" else None


def _color(settings):
    """Dot Color's red, green and blue, linear; white without a palette."""
    return _palette(settings["palette"]).get(settings["color"], (1.0, 1.0, 1.0))


def _light(away, fade):
    return math.exp(-away / fade) if fade else 1.0


def _drawable(scene):
    return [m for m in scene["meshes"] if m["visible"] and m.get("points")]


def _dot(at, size, w, h):
    """The numbers of the pixels a dot covers."""
    left, top = at[0] - size // 2, at[1] - size // 2
    for y in range(max(0, top), min(h, top + size)):
        for x in range(max(0, left), min(w, left + size)):
            yield y * w + x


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
    meshes = _drawable(scene)
    size, fade = _look(job.settings)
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
            light = _light(at[2], fade)
            for i in _dot(at, size, w, h):
                if light >= picture[i * 4]:
                    picture[i * 4:i * 4 + 4] = array.array("f", (light, light, light, 1.0))
        job.progress((n + 1) / len(meshes))
    for channel, amount in enumerate(_color(job.settings)):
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
