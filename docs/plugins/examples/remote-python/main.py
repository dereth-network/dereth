"""A plugin in its own process: answers /pyhello and counts the chat lines it hears."""

from remote_plugin import Plugin

plugin = Plugin()
heard = {"lines": 0}


@plugin.on("chat.line")
def line(host, e):
    heard["lines"] += 1


@plugin.command("pyhello", "says hello from Python")
def hello(host, args, words):
    host.call("chat.print", text="Hello from Python: %d lines heard." % heard["lines"])


plugin.run()
