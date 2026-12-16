"""Dereth's plugin cases played by a plugin in its own process: one program that plays the cases
core/commands, core/chat-lines, core/events-order and core/store, each as the case's own Lua plugin
does, choosing which by the plugin id the host's welcome names.

Python's standard library alone, Python 3.11 or later. The library is the reference plugin's, in
docs/plugins/examples/remote-python.
"""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
# The reference plugin's library, in the plugin docs' examples.
sys.path.insert(0, os.path.join(HERE, "..", "..", "..", "..", "..", "docs", "plugins", "examples", "remote-python"))

from remote_plugin import HostError, Plugin  # noqa: E402

plugin = Plugin()
case = plugin.welcome["plugin"]["id"]


def succeeds(fn):
    """Whether ``fn`` failed, as Lua's ``pcall`` tells it: False when it did."""
    try:
        fn()
    except (HostError, TypeError):
        return False
    return True


if case == "conformance.commands":
    @plugin.command("conf", "conformance command")
    def conf(host, args, words):
        host.print("conf", args, len(words))
        host.call("chat.print", text="conf answered " + args)

    @plugin.init
    def claim_t(host):
        try:
            host.call("commands.add", verb="t", help="")
            ok = True
        except HostError:
            ok = False
        host.print("claim t", ok)

elif case == "conformance.chatlines":
    seen = {"frames": 0, "n": 0}

    @plugin.on("chat.line")
    def line(host, e):
        if e["line"] == 0:
            seen["frames"] += 1
        if seen["frames"] == 1:
            if "Welcome to Asheron's Call" in e["text"]:
                host.print("welcome", e["kind"], e["type"])
            return
        seen["n"] += 1
        if seen["n"] <= 8:
            host.print(e["line"], e["kind"], e["type"], e["text"])

    @plugin.init
    def loaded(host):
        host.call("chat.print", text="chat-lines loaded", style="system")

elif case == "conformance.events":
    @plugin.on("session.login")
    def login(host, e):
        host.print("login", e["character"])

    @plugin.on("session.enter_world")
    def enter(host, e):
        host.print("enter_world")

    @plugin.on("character.xp")
    def xp(host, e):
        host.print("xp", e["total"], e["gained"])

    @plugin.on("character.vital")
    def vital(host, e):
        if e["vital"] == "health" or e["current"] == e["max"]:
            host.print("vital", e["vital"], e["current"], e["max"])

    @plugin.on("world.selection_changed")
    def selection(host, e):
        host.print("selection", e.get("id") is not None)

elif case == "conformance.store":
    @plugin.init
    def before(host):
        host.print("before login",
                   succeeds(lambda: host.call("store.get", scope="character", key="x")))

    @plugin.on("session.login")
    def login(host, e):
        visits = (host.call("store.get", scope="character", key="visits") or 0) + 1
        host.call("store.set", scope="character", key="visits", data=visits)
        host.call("store.set", scope="character", key="list", data=["a", "b", {"n": 3}])
        stored = host.call("store.get", scope="character", key="list")
        host.print("visits", host.call("store.get", scope="character", key="visits"),
                   len(stored), stored[2]["n"])
        # A function has no JSON form: the SDK refuses it before anything is sent.
        host.print("function refused",
                   succeeds(lambda: host.call("store.set", scope="character", key="f",
                                             data=print)))

else:
    @plugin.init
    def unknown(host):
        raise RuntimeError("no case " + case)

plugin.run()
