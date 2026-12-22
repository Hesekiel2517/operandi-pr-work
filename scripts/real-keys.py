#!/usr/bin/env python3
"""Real key presses in the real Operandi app (Jason, 2026-12-22).

The wiring sweep and the field sweep press everything inside a pretend app
with no window, so they never meet the Mac menu bar. Bug #1990 lived
there: the menu bar caught Cmd+D for Duplicate Hierarchy before the app's
own shortcut rules ran. This test launches the real app and presses real
keys in it.

For each case in scripts/real-keys-cases.json it:
  1. starts its own copy of Operandi with a throwaway data folder
     (OPERANDI_DEV_DATA) and its own MCP socket, so Jason's settings,
     scenes and any Operandi he left open are never touched;
  2. sets the scene up through the MCP bridge (or app command lines);
  3. presses keys with the Key Tester helper (tools/real-keys/), which sends
     them to that copy's process only, and refuses if anything else is in
     front;
  4. reads the result back through the bridge (scene_info) and quits.

It skips the run when someone has used the Mac in the last --min-idle
seconds, and stops at once if they touch the keyboard or mouse during it.

  scripts/real-keys.py --binary target/debug/operandi-app \
      --tester ".../Operandi Key Tester.app" --out DIR

Exit codes: 0 all passed, 3 a case failed, 4 skipped or could not run
(the reason is in DIR/REPORT.md). Standard library only.
"""
import argparse
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import subprocess
import sys
import time

PASSED, FAILED, SKIPPED = 0, 3, 4
# How long the app may take to open its bridge (a debug build is slow).
LAUNCH_TIMEOUT = 120
# How long a key press may take to show in the scene.
SETTLE_TIMEOUT = 5.0
POLL_EVERY = 0.2
# How long the Key Tester may take to write its answer.
ANSWER_TIMEOUT = 15
# Update check off: no network and no Update Available prompt in front.
UPDATE_PREFS = {"version": 1, "channel": "Release", "check_on_launch": False,
                "install": False, "skipped": ""}


class Skip(Exception):
    """The run can't go on for a reason that isn't an app bug."""


class Bridge:
    """A JSON-RPC line connection to one copy's MCP socket."""

    def __init__(self, path):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.settimeout(30)
        self.sock.connect(str(path))
        self.reader = self.sock.makefile("r", encoding="utf-8")
        self.next_id = 0
        self.request("initialize", {"protocolVersion": "2024-11-05", "capabilities": {},
                                    "clientInfo": {"name": "real-keys", "version": "1"}})

    def request(self, method, params):
        self.next_id += 1
        line = json.dumps({"jsonrpc": "2.0", "id": self.next_id, "method": method,
                           "params": params})
        self.sock.sendall(line.encode() + b"\n")
        while True:
            reply = json.loads(self.reader.readline())
            if reply.get("id") == self.next_id:
                break
        if "error" in reply:
            raise RuntimeError(f"{method}: {reply['error'].get('message')}")
        return reply["result"]

    def call(self, tool, args=None):
        result = self.request("tools/call", {"name": tool, "arguments": args or {}})
        text = result["content"][0]["text"]
        if result.get("isError"):
            raise RuntimeError(f"{tool}: {text}")
        return result.get("structuredContent") or json.loads(text)

    def close(self):
        try:
            self.sock.close()
        except OSError:
            pass


class Tester:
    """The Key Tester helper app, started with `open` so macOS treats it as
    its own app (its own Accessibility permission)."""

    def __init__(self, app, scratch):
        self.app = app
        self.scratch = scratch

    def run(self, *args):
        out = self.scratch / "tester.json"
        if out.exists():
            out.unlink()
        subprocess.run(["open", "-n", "-W", str(self.app), "--args", *args, "--out", str(out)],
                       check=True, timeout=60)
        # `open -W` can return before the helper has written its answer
        # ("Unable to block on application"), so wait for the file.
        deadline = time.time() + ANSWER_TIMEOUT
        while time.time() < deadline:
            try:
                return json.loads(out.read_text())
            except (OSError, ValueError):
                time.sleep(POLL_EVERY)
        raise Skip("the Key Tester helper gave no answer")


def scene(bridge):
    return bridge.call("scene_info")


def check_expect(expect, before, now):
    """The first unmet expectation, as text, or None when all hold."""
    undo = now.get("undo", [])
    for key, want in expect.items():
        if key == "live_tool" and now.get("live_tool") != want:
            return f"active tool is {now.get('live_tool')!r}, expected {want!r}"
        if key == "last_undo" and (undo[-1] if undo else None) != want:
            return f"last undo step is {undo[-1] if undo else None!r}, expected {want!r}"
        if key == "no_undo" and want in undo[len(before.get("undo", [])):]:
            return f"{want!r} ran (new undo step)"
        if key == "items_added" and len(now["items"]) - len(before["items"]) != want:
            return f"{len(now['items']) - len(before['items'])} item(s) added, expected {want}"
        if key == "undo_delta" and len(undo) - len(before.get("undo", [])) != want:
            return f"undo history changed by {len(undo) - len(before.get('undo', []))}, expected {want}"
    return None


class Run:
    def __init__(self, args):
        self.args = args
        self.out = Path(args.out)
        self.scratch = self.out / "scratch"
        shutil.rmtree(self.scratch, ignore_errors=True)
        self.scratch.mkdir(parents=True)
        self.tester = Tester(args.tester, self.scratch)
        self.started = time.time()

    def guard_idle(self):
        """Stop if someone touched the Mac since the run started."""
        state = self.tester.run("check")
        if 0 <= state["idle"] < time.time() - self.started:
            raise Skip("someone started using the Mac, so the test stopped and closed its copy")
        return state

    def launch(self, name):
        data = self.scratch / name / "data"
        data.mkdir(parents=True)
        (data / "update-preferences.json").write_text(json.dumps(UPDATE_PREFS))
        sock = self.scratch / name / "mcp.sock"
        env = dict(os.environ, OPERANDI_DEV_DATA=str(data), OPERANDI_MCP="1",
                   OPERANDI_MCP_SOCKET=str(sock), OPERANDI_DEV_TITLE=f"Operandi key test: {name}")
        log = open(self.scratch / name / "app.log", "w")
        proc = subprocess.Popen([self.args.binary], env=env, stdout=log, stderr=subprocess.STDOUT,
                                start_new_session=True)
        deadline = time.time() + LAUNCH_TIMEOUT
        while time.time() < deadline:
            if proc.poll() is not None:
                raise RuntimeError(f"the app quit at launch (code {proc.returncode})")
            if sock.exists():
                try:
                    return proc, Bridge(sock)
                except OSError:
                    pass
            time.sleep(0.5)
        proc.kill()
        raise RuntimeError("the app's MCP bridge never came up")

    def step(self, proc, bridge, step, state):
        if "mcp" in step:
            bridge.call(step["mcp"], step.get("args"))
        elif "line" in step:
            bridge.call("app_command", {"line": step["line"]})
        elif "keys" in step:
            self.guard_idle()
            state["before"] = scene(bridge)
            answer = self.tester.run("press", "--pid", str(proc.pid), *step["keys"])
            if not answer.get("ok"):
                if answer.get("error") in ("not_frontmost", "lost_front"):
                    raise Skip("the test's Operandi couldn't stay in front "
                               "(screen locked, or another app took over), so no keys were sent")
                if answer.get("error") == "no_permission":
                    raise Skip("Operandi Key Tester doesn't have permission to send keys")
                raise RuntimeError(f"Key Tester: {answer}")
        elif "expect" in step:
            deadline = time.time() + SETTLE_TIMEOUT
            while True:
                if proc.poll() is not None:
                    return f"the app crashed (code {proc.returncode})"
                problem = check_expect(step["expect"], state.get("before", {}), scene(bridge))
                if problem is None or time.time() > deadline:
                    return problem
                time.sleep(POLL_EVERY)
        return None

    def case(self, case):
        name = case["name"]
        proc, bridge = self.launch(name)
        state = {}
        try:
            for number, step in enumerate(case["steps"], 1):
                problem = self.step(proc, bridge, step, state)
                if problem:
                    return f"step {number}: {problem}"
            return None
        finally:
            bridge.close()
            quit_app(proc)


def quit_app(proc):
    if proc.poll() is None:
        os.killpg(proc.pid, signal.SIGTERM)
        try:
            proc.wait(timeout=10)
        except subprocess.TimeoutExpired:
            os.killpg(proc.pid, signal.SIGKILL)
            proc.wait()


def report(out, results, note):
    failed = [r for r in results if r["result"] == "fail"]
    lines = ["# Real-key test " + time.strftime("%Y-%m-%d"), ""]
    if note:
        lines += [f"**Not finished:** {note}", ""]
    lines += [f"{len(results) - len(failed)} of {len(results)} case(s) passed.", "",
              "| Case | Keys | Result |", "|---|---|---|"]
    for r in results:
        detail = "pass" if r["result"] == "pass" else f"**FAIL**: {r['problem']}"
        lines.append(f"| {r['name']} | {r['keys']} | {detail} |")
    lines += ["", "Cases: `scripts/real-keys-cases.json`. App logs: `scratch/<case>/app.log`."]
    (out / "REPORT.md").write_text("\n".join(lines) + "\n")
    (out / "results.json").write_text(json.dumps({"note": note, "cases": results}, indent=1))


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("--binary", required=True)
    p.add_argument("--tester", required=True)
    p.add_argument("--out", required=True)
    p.add_argument("--cases", default=str(Path(__file__).with_name("real-keys-cases.json")))
    p.add_argument("--min-idle", type=float, default=600,
                   help="skip when the Mac was used less than this many seconds ago")
    p.add_argument("--only", help="run only the case with this name")
    args = p.parse_args()
    run = Run(args)
    cases = json.loads(Path(args.cases).read_text())["cases"]
    if args.only:
        cases = [c for c in cases if c["name"] == args.only]
    results, note = [], None
    try:
        state = run.tester.run("check")
        if not state["allowed"]:
            raise Skip("Operandi Key Tester doesn't have permission to send keys "
                       "(run scripts/nightly-real-keys.sh --grant once)")
        if 0 <= state["idle"] < args.min_idle:
            raise Skip(f"the Mac was in use {state['idle']:.0f} s ago")
        for case in cases:
            keys = ", ".join(k for s in case["steps"] for k in s.get("keys", []))
            try:
                problem = run.case(case)
            except RuntimeError as e:
                problem = str(e)
            results.append({"name": case["name"], "keys": keys,
                            "result": "fail" if problem else "pass", "problem": problem})
    except Skip as e:
        note = str(e)
    report(run.out, results, note)
    print((run.out / "REPORT.md").read_text())
    if note:
        return SKIPPED
    return FAILED if any(r["result"] == "fail" for r in results) else PASSED


if __name__ == "__main__":
    sys.exit(main())
