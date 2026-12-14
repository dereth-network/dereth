"""A plugin's side of the local socket plugins in their own process use, with Python's standard
library alone.

A plugin in its own process connects to the endpoint the host gives it, proves its token, and then
answers the host's entries: ``init`` once, and ``deliver`` for each event it hears. Inside an entry
it calls the host's operations by name, with their arguments by name, and waits for each answer.

    plugin = Plugin()

    @plugin.on("chat.line")
    def line(host, e):
        host.print(e["kind"], e["text"])

    @plugin.command("hello", "says hello")
    def hello(host, args, words):
        host.call("chat.print", text="Hello from Python.")

    plugin.run()

A plugin in mirror mode keeps its own copy of the game instead: it reads one ``frame`` after
another (``frames``), each with the game's messages as bytes, the events it hears and the frame's
facts, and asks for actions with ``mirror_call``. ``frames_waiting`` says how many frames came in
while it waited for an answer, which ``frames`` yields next: at lockstep pace, a plugin that waits
for its answers before ``frame_done`` finds none.

See docs/plugins/remote.md for the messages and their bytes.
Runs on Python 3.11 and later.
"""

import json
import os
import socket
import struct
import traceback

PROTOCOL = 1
ENV_ENDPOINT = "REMOTE_PLUGIN_ENDPOINT"
ENV_TOKEN = "REMOTE_PLUGIN_TOKEN"

# Events that reach the plugin without subscribing.
OWNED = ("task.timer", "command", "action.completed", "action.failed")


class HostError(Exception):
    """A call the host refused or failed: ``kind`` is unknown, bad_args, failed, unavailable or
    late, and ``text`` what a Lua plugin would see raised."""

    def __init__(self, kind, text):
        Exception.__init__(self, text)
        self.kind = kind
        self.text = text


def text_of(v):
    """A value as Lua's ``tostring`` writes it, for lines a plugin prints."""
    if v is None:
        return "nil"
    if v is True:
        return "true"
    if v is False:
        return "false"
    if isinstance(v, float):
        if v == int(v) and abs(v) < 1e15:
            return str(int(v))
        return "%.14g" % v
    return str(v)


def _lower(v, blobs):
    """``v`` with each bytes value moved to ``blobs`` and named there."""
    if isinstance(v, (bytes, bytearray, memoryview)):
        blobs.append(bytes(v))
        return {"$blob": len(blobs) - 1}
    if isinstance(v, dict):
        return {k: _lower(e, blobs) for k, e in v.items()}
    if isinstance(v, (list, tuple)):
        return [_lower(e, blobs) for e in v]
    return v


def _lift(v, blobs):
    """``v`` with each attachment it names as its bytes. A key beginning with ``$`` is only ever
    a lone ``$blob`` naming an attachment by a whole number; anything else breaks the protocol."""
    if isinstance(v, dict):
        if any(k.startswith("$") for k in v):
            i = v.get("$blob")
            if len(v) != 1 or type(i) is not int or not 0 <= i < len(blobs):
                raise ValueError("a malformed attachment marker: " + json.dumps(v))
            return blobs[i]
        return {k: _lift(e, blobs) for k, e in v.items()}
    if isinstance(v, list):
        return [_lift(e, blobs) for e in v]
    return v


class Link:
    """One connection: frames of a JSON object and its byte attachments."""

    def __init__(self, endpoint):
        if not endpoint.startswith("tcp:"):
            raise ValueError("not a TCP endpoint: " + endpoint)
        host, _, port = endpoint[4:].rpartition(":")
        self.sock = socket.create_connection((host, int(port)))
        self.sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)

    def send(self, frame):
        """Write a frame. A value with no JSON form (a function) raises TypeError, and nothing is
        sent."""
        blobs = []
        body = json.dumps(_lower(frame, blobs), separators=(",", ":"), allow_nan=False)
        text = body.encode("utf-8")
        parts = [struct.pack("<II", len(text), len(blobs)), text]
        for b in blobs:
            parts.append(struct.pack("<I", len(b)))
            parts.append(b)
        self.sock.sendall(b"".join(parts))

    def _exact(self, n):
        out = bytearray()
        while len(out) < n:
            got = self.sock.recv(n - len(out))
            if not got:
                raise EOFError("the host closed the connection")
            out.extend(got)
        return bytes(out)

    def recv(self):
        json_len, count = struct.unpack("<II", self._exact(8))
        frame = json.loads(self._exact(json_len).decode("utf-8"))
        blobs = []
        for _ in range(count):
            (n,) = struct.unpack("<I", self._exact(4))
            blobs.append(self._exact(n))
        return _lift(frame, blobs)

    def close(self):
        try:
            self.sock.close()
        except OSError:
            pass


class Plugin:
    """A plugin: connects and is welcomed at once; ``run`` then answers the host's entries."""

    def __init__(self, mode="in-frame", manifest=None, feeds=(), pace="free"):
        self.link = Link(os.environ[ENV_ENDPOINT])
        hello = {"t": "hello", "protocol": [PROTOCOL], "token": os.environ[ENV_TOKEN],
                 "mode": mode, "feeds": list(feeds), "pace": pace,
                 "sdk": {"name": "remote_plugin.py", "version": "1"}}
        if manifest is not None:
            hello["plugin"] = manifest
        self.link.send(hello)
        answer = self.link.recv()
        if answer.get("t") != "welcome":
            raise HostError("failed", answer.get("reason", "the host refused the plugin"))
        self.welcome = answer
        self.handlers = {}
        self.commands = {}
        self.init_fns = []
        self._id = 0
        self._entry = None
        self._held = []

    # Registering, before ``run``.

    def init(self, fn):
        """``fn(host)`` runs in the load's entry, after the handlers are subscribed."""
        self.init_fns.append(fn)
        return fn

    def on(self, event):
        """``fn(host, data)`` handles ``event``; what it returns is the entry's value."""
        def register(fn):
            self.handlers.setdefault(event, []).append(fn)
            return fn
        return register

    def command(self, verb, help_text):
        """``fn(host, args, words)`` handles the typed ``/verb``."""
        def register(fn):
            self.commands[verb] = (help_text, fn)
            return fn
        return register

    # Inside an entry.

    def call(self, op, **args):
        """Call a host operation and answer its result; raises HostError when it fails."""
        if self._entry is None:
            raise RuntimeError("a host operation outside an entry")
        self._id += 1
        call_id = self._id
        self.link.send({"t": "call", "id": call_id, "entry": self._entry, "op": op,
                        "args": {k: v for k, v in args.items() if v is not None}})
        return self._await(call_id)

    # Mirror mode.

    def frames(self):
        """Each host frame, in order, until the host says goodbye: one the host sent as several
        ``frame`` messages (each but the last marked ``more``) is yielded as one."""
        pieces = None
        while True:
            if self._held:
                frame = self._held.pop(0)
            else:
                try:
                    frame = self.link.recv()
                except EOFError:
                    return
            t = frame.get("t")
            if t == "bye":
                self.link.close()
                return
            if t == "frame":
                if pieces is not None:
                    frame["messages"] = pieces["messages"] + frame.get("messages", [])
                    frame["events"] = pieces["events"] + frame.get("events", [])
                    pieces = None
                if frame.get("more"):
                    pieces = frame
                    continue
                yield frame

    def mirror_call(self, op, **args):
        """Call a host operation from mirror mode: answered at the host's next frame."""
        self._id += 1
        call_id = self._id
        self.link.send({"t": "call", "id": call_id, "op": op,
                        "args": {k: v for k, v in args.items() if v is not None}})
        return self._await(call_id)

    def frames_waiting(self):
        """How many host frames arrived while the plugin waited for an answer (``mirror_call``),
        held for ``frames`` to yield next."""
        return sum(1 for f in self._held if f.get("t") == "frame")

    def frame_done(self, n):
        """In lockstep, the frame ``n`` is handled: the host carries on."""
        self.link.send({"t": "frame-done", "n": n})

    def _await(self, call_id):
        while True:
            frame = self.link.recv()
            if frame.get("t") == "result" and frame.get("id") == call_id:
                if "err" in frame:
                    err = frame["err"]
                    raise HostError(err.get("kind", "failed"), err.get("text", ""))
                return frame.get("ok")
            if frame.get("t") == "over":
                raise HostError("late", "the entry ran past its time budget")
            self._held.append(frame)

    def print(self, *parts):
        """A line in the plugin's console, its parts joined by tabs as Lua's ``print`` joins them."""
        self.call("console.print", text="\t".join(text_of(p) for p in parts))

    # The loop.

    def _enter(self, frame):
        t = frame["t"]
        if t == "init":
            for event in self.handlers:
                if event not in OWNED:
                    self.call("events.subscribe", event=event)
            for verb, (help_text, _) in self.commands.items():
                self.call("commands.add", verb=verb, help=help_text)
            for fn in self.init_fns:
                fn(self)
            return None
        event, data = frame["event"], frame.get("data")
        if event == "command" and data and data.get("name") in self.commands:
            fn = self.commands[data["name"]][1]
            return fn(self, data.get("args", ""), data.get("words") or [])
        value = None
        for fn in self.handlers.get(event, []):
            value = fn(self, data)
        return value

    def run(self):
        """Answer the host's entries until it says goodbye or closes the connection."""
        while True:
            try:
                frame = self.link.recv()
            except EOFError:
                return
            t = frame.get("t")
            if t == "bye":
                self.link.close()
                return
            if t not in ("init", "deliver"):
                continue
            self._entry = frame["entry"]
            done = {"t": "done", "entry": self._entry}
            try:
                done["value"] = self._enter(frame)
            except Exception:  # The entry's failure is the plugin's error, told to the host.
                done["error"] = traceback.format_exc()
            self._entry = None
            try:
                self.link.send(done)
            except TypeError:
                done.pop("value", None)
                done["error"] = "the entry answered a value with no JSON form"
                self.link.send(done)
