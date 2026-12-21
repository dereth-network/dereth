# Services

**Provenance: design.** The plugin interface is Dereth's own addition, not part of the original game client; every statement here is what each of Dereth's hosts does.

A plugin can offer the other plugins in the same client a **service**, and call theirs: a macro
offers "set the meta's state", a helper asks it. Plugins never share a VM and never reach each
other's values: a call is a request carried by the host, its arguments and its answer copied
across as data.

```lua
-- In the plugin that offers it (network.dereth.tank, say):
services.offer("set_meta_state", function(args, call)
  -- call.from: the calling plugin; call.gesture: whether the call followed the player's gesture
  meta:set_state(args.state)
  return meta.state
end)

-- In a plugin that calls it (it needs the plugins.call permission):
local state = await(services.call("network.dereth.tank", "set_meta_state", { state = "Hunt" }))
for _, s in ipairs(services.list()) do print(s.plugin, s.service) end
```

| function | what it does |
|---|---|
| `services.offer(name, fn [, { allow = { ids } }])` | offer a service: `fn(args, call)` answers each call; what it returns is the answer, and an error it raises fails the call. With `allow`, only the plugins listed may call it |
| `services.withdraw(name)` | stop offering it |
| `services.call(plugin, name [, args])` | a promise of the answer; needs `plugins.call` |
| `services.list()` | the services this plugin may call: `{ plugin, service }` each |

A name is letters, digits, `_`, `-` and `.`, at most 64; a plugin offers at most 64. A call reaches
the provider at the next frame as a `service.call` event (`id`, `from`, `service`, `args`,
`gesture`), which the Lua interface answers with the offered function; a compiled plugin answers it
with the `services.reply` operation. The answer settles the caller's promise the frame after. A
call the host cannot deliver fails without waiting for any provider, when its answer would have
come (the host finds it so as it would deliver it, at the next frame, and the promise fails the
frame after): `no_plugin` (no such plugin loaded and active here), `no_service` (it offers no such
service) or `not_allowed` (its `allow` leaves the caller out); unanswered for five seconds
it fails as `timeout`; a provider that unloads fails the calls it has not answered. Arguments and
answers are at most 64 KiB of JSON, and a plugin makes at most 20 calls a second.

Nothing of the caller's passes to the provider but the data: its permissions do not, and neither
does its gesture. The provider acts under its own permissions and the world's policy; it hears
whether the call followed the player's gesture (`call.gesture`) as a fact to decide by, not as a
gesture of its own.

**The Tank's services.** The bundled Tank offers `running` (whether the macro is running; the
bundled Looter waits while it is, so the two never loot one corpse: it hears it on
[the status board](#the-status-board) where the host has one, and asks this service elsewhere),
`get_meta_state`, `set_meta_state` (`{ state }`: enters a state of the meta it runs),
`get_setting` (a setting's name) and `set_setting` (`{ name, value }`), the hooks VTank gave
other plugins.

`tally` returns the current activity and run totals. `snapshot` supplies the structured
[Tank status](guide/samples/tank.md#watch-a-run-from-another-terminal), even when export
to disk is off. On the status board Tank also publishes `patrol` for Navigator, with
the landblock (`block`), the next waypoint number (`at`), the total (`count`) and up to
13 `points` in travel order. Each point is `{ x, y, z }` in tenths of a meter within
the landblock. Tank withdraws the preview when there is no mapped patrol here.

## The status board

A service answers a request; a state that changes over time, such as what a macro is doing now, is
better published. On a host with `status`, each plugin publishes short values under keys of its
own, and the other plugins read them, or subscribe to a plugin and hear each change as
`status.changed`. It touches nothing of the game, so it falls in no automation domain.

```lua
-- The Tank publishes whether it runs.
if host.has("status") then status.publish("running", true) end

-- The Looter hears it.
if host.has("status") then
  on("status.changed", function(e)
    if e.plugin == "network.dereth.tank" and e.key == "running" then tank_running = e.value == true end
  end)
  status.subscribe("network.dereth.tank")
  tank_running = status.read("network.dereth.tank", "running") == true
end
```

| function | what it does |
|---|---|
| `status.publish(key [, value])` | publish `value` under the plugin's own `key`, or withdraw it with nil |
| `status.read(plugin, key)` | what `plugin` publishes under `key` now, or nil; needs `plugins.call` |
| `status.read_all(plugin)` | everything `plugin` publishes now, by key; empty when nothing; needs `plugins.call` |
| `status.subscribe(plugin)` | hear `plugin`'s changes from now on, as `status.changed` (`plugin`, `key`, `value`); needs `plugins.call` |
| `status.unsubscribe(plugin)` | stop hearing them; needs `plugins.call` |

**When a change is heard.** The changes a plugin makes in one frame are gathered and handed out at
the next frame: once for each key changed, with the key's value at the end of the frame it changed
in. A key changed and changed back within one frame is not heard at all, and publishing the value a
key already has is no change. Two plugins that answer each other's changes therefore go one step a
frame and never run on within one. A plugin never hears its own changes. Subscribing hands out
nothing of what is there already: a subscriber reads it with `read` or `read_all`. A plugin may
subscribe to one not loaded (yet); it hears it once it publishes.

**When a plugin stops** (unloaded, reloaded or suspended), everything it publishes is withdrawn,
and its subscribers hear each key go with a nil value at the next frame; its own subscriptions
end.

**Values** are plain values: text, numbers, booleans, and lists and maps of them, never bytes, at
most 1 KiB as JSON. A map lets one key hold a small record that changes together (a macro's state
and its target), so a subscriber never sees half of it; anything larger, or bytes, is a service's
business. **Keys** are letters, digits, `_`, `-` and `.`, at most 64 bytes, as a service's name is.

**Who may.** Publishing needs no permission, as offering a service needs none. Reading and
subscribing need `plugins.call`, as calling a service does.

**Limits and refusals.** Each refusal fails the call with its word first, as a Lua error or a
compiled plugin's `err`:

| word | when |
|---|---|
| `bad_key` | the key is empty, or holds other characters |
| `key_too_long` | the key is over 64 bytes |
| `bad_value` | the value holds bytes |
| `value_too_large` | the value is over 1 KiB as JSON |
| `too_many_keys` | a 65th key of one plugin (a key it publishes already may change) |
| `too_many_subscriptions` | a 65th plugin subscribed to |
| `own_status` | a plugin subscribing to itself |
