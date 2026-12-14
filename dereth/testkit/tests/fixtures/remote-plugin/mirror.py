"""A plugin in mirror mode: it keeps its own small copy of the game from the raw messages (the
player and the objects the server created and removed), asks for one action (selecting an object
of its copy) and tells, once it is carried out, what it found. It also tells each game error it
reads, with the chat lines the client printed in the same frame, which come after the frame's
messages, and the area its own windows are drawn in, which it hears without subscribing.
Python's standard library alone.
"""

import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
# The reference plugin's library, in the plugin docs' examples.
sys.path.insert(0, os.path.join(HERE, "..", "..", "..", "..", "..", "docs", "plugins", "examples", "remote-python"))

from remote_plugin import Plugin  # noqa: E402

OBJECT_CREATE = 0xF745
PLAYER_CREATE = 0xF746
OBJECT_DELETE = 0xF747
ORDERED_EVENT = 0xF7B0
WEENIE_ERROR = 0x028A

plugin = Plugin(mode="mirror",
                manifest={"id": "test.mirror", "name": "Mirror", "version": "1.0.0", "api": "0.8"},
                feeds=["messages.raw", "frame.facts", "chat.lines"], pace="lockstep")

player = None
objects = set()
ordered = 0
action = None
target = None
completed = False
told = False
screen_told = False


def dword(b, at):
    return struct.unpack_from("<I", b, at)[0]


for frame in plugin.frames():
    errors = []
    for m in frame["messages"]:
        b = m["data"]
        if m["dir"] != "received" or len(b) < 8:
            continue
        kind = dword(b, 0)
        if kind == OBJECT_CREATE:
            objects.add(dword(b, 4))
        elif kind == OBJECT_DELETE:
            objects.discard(dword(b, 4))
        elif kind == PLAYER_CREATE:
            player = dword(b, 4)
        elif kind == ORDERED_EVENT:
            ordered += 1
            if len(b) >= 20 and dword(b, 12) == WEENIE_ERROR:
                errors.append(dword(b, 16))
        elif kind == WEENIE_ERROR:
            errors.append(dword(b, 4))
    for e in frame["events"]:
        if e["event"] == "action.completed" and e["data"]["id"] == action:
            completed = True
        if e["event"] == "ui.immediate.screen" and not screen_told:
            plugin.mirror_call("console.print", text="screen %gx%g, unasked"
                               % (e["data"]["width"], e["data"]["height"]))
            screen_told = True

    lines = [e["data"]["text"] for e in frame["events"] if e["event"] == "chat.line"]
    for code in errors:
        plugin.mirror_call("console.print",
                           text="error 0x%04X; the frame's lines: %s" % (code, " | ".join(lines)))
    facts = frame["facts"]
    if action is None and player in objects and facts.get("player_place") and len(objects) > 10:
        target = min(o for o in objects if o != player)
        action = plugin.mirror_call("act.request", action="act.select", args={"id": target})
    if completed and not told and facts.get("selection") == target:
        plugin.mirror_call("console.print",
                           text="replica: player 0x%08X among %d objects, %s ordered events; "
                                "selected 0x%08X, which the host carried out and the facts show"
                                % (player, len(objects), "some" if ordered else "no", target))
        told = True
    plugin.frame_done(frame["n"])
