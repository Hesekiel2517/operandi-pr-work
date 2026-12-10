"""Read the shared recording with Python's standard library before binding work."""
import json
from pathlib import Path

recording = json.loads(Path(__file__).with_name("exchanges.json").read_text(encoding="utf-8"))
assert recording["schema"] == 1
for exchange in recording["exchanges"]:
    request, reply = exchange["request"], exchange["reply"]
    assert request["stamp"] == reply["stamp"]
    assert request["stamp"]["document"] == request["basis"]["document"]
    assert request["target"]["kind"] == reply["body"]["kind"]
    if reply["body"]["kind"] == "echo":
        assert reply["body"]["value"] == request
