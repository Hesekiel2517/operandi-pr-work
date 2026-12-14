"""Small Kit API 4 example. The host draws the guides and applies edits."""

picked = None
height = 0.0


def channel_edit(request, value):
    return {
        "basis": request["basis"],
        "channel": {"item": picked["source"]["basis"]["item"], "key": "pos.Y"},
        "value": {"type": "number", "value": value},
    }


def tool(request):
    global picked, height
    event = request["input"]
    edit = None
    if event["kind"] == "picked_press":
        hit = event["pick"]
        picked = hit if hit["kind"] == "hit" and hit.get("source") else None
    elif event["kind"] == "release" and picked:
        height = max(-2.0, min(2.0, (120.0 - event["point"][1]) / 120.0))
        edit = channel_edit(request, height)
    draw = []
    if picked:
        draw.append({
            "space": "world_metres", "depth": "tested", "role": "guide",
            "handle": None, "primitive": {
                "kind": "point", "position": picked["position"],
            },
        })
    return {"kind": "tool", "pick": {"kind": "miss"}, "draw": draw, "edit": edit}


def widget(request):
    global height
    event = request["input"]
    edit = None
    if picked and event["kind"] == "release":
        height = max(-2.0, min(2.0, (120.0 - event["point"][1]) / 120.0))
        edit = channel_edit(request, height)
    form = [{
        "kind": "label",
        "text": f"Height {height:.2f} m" if picked else "Pick a mesh with the kit tool first",
    }]
    return {"kind": "widget", "form": form, "draw": [], "edit": edit}


def callback(request):
    global picked
    kind = request["target"]["kind"]
    if kind == "echo":
        return {"kind": "echo", "value": request}
    if kind == "observe":
        events = request["input"]["batch"]["events"]
        if any(event["kind"] in ("scene_loaded", "item_removed", "resync") for event in events):
            picked = None
        return {"kind": "observed"}
    if kind == "tool":
        return tool(request)
    return widget(request)
