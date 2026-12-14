"""A plugin that answers the event `measure` ({"calls": n}) by calling the host n times: the
round trips the host times against its entry budget. Python's standard library alone."""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
# The reference plugin's library, in the plugin docs' examples.
sys.path.insert(0, os.path.join(HERE, "..", "..", "..", "..", "..", "docs", "plugins", "examples", "remote-python"))

from remote_plugin import Plugin  # noqa: E402

plugin = Plugin()


@plugin.on("measure")
def measure(host, e):
    for _ in range(e["calls"]):
        host.call("time.clock")


plugin.run()
