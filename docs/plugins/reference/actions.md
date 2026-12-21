# Actions

**Provenance: design.** Generated from the plugin interface's own code, so it cannot drift from it. Do not edit it: `DERETH_TEST_GOLDEN=1 cargo test -p dereth-testkit --test cpu plugins::the_plugin_reference` rewrites it.

Every action a plugin asks for by name (`act.request`, which the Lua functions of the same names call), with the API version that added it: a plugin that declares an older version is told there is no such action, as an older host would tell it. A name not here is no action. What each sends, what settles it and its domain are in [actions.md](../actions.md); the movements (`nav.*`) in [nav.md](../nav.md); the pre-game ones (`session.*`) in [pregame.md](../pregame.md); `net.fetch` in [peers.md](../peers.md); `services.call` in [services.md](../services.md); `files.import` in [api.md](../api.md).

| action | added in |
|---|---|
| `act.appraise` | API 0.7 or earlier |
| `act.clear_selection` | API 0.9 |
| `act.close_container` | API 0.9 |
| `act.confirm` | API 0.7 or earlier |
| `act.select` | API 0.7 or earlier |
| `act.use` | API 0.7 or earlier |
| `act.use_on` | API 0.7 or earlier |
| `bindings.bind` | API 0.10 |
| `bindings.capture` | API 0.10 |
| `bindings.unbind` | API 0.10 |
| `character.raise_attribute` | API 0.7 or earlier |
| `character.raise_skill` | API 0.7 or earlier |
| `character.raise_vital` | API 0.7 or earlier |
| `character.set_option` | API 0.7 or earlier |
| `character.set_shortcut` | API 0.10 |
| `character.train_skill` | API 0.10 |
| `character.use_shortcut` | API 0.10 |
| `combat.attack` | API 0.7 or earlier |
| `combat.set_mode` | API 0.7 or earlier |
| `combat.stop` | API 0.7 or earlier |
| `craft.recipes` | API 0.7 or earlier |
| `files.import` | API 0.7 or earlier |
| `items.drop` | API 0.7 or earlier |
| `items.give` | API 0.7 or earlier |
| `items.inscribe` | API 0.7 or earlier |
| `items.merge` | API 0.7 or earlier |
| `items.move` | API 0.7 or earlier |
| `items.salvage` | API 0.7 or earlier |
| `items.split` | API 0.7 or earlier |
| `items.unwield` | API 0.7 or earlier |
| `items.wield` | API 0.7 or earlier |
| `magic.cast` | API 0.7 or earlier |
| `nav.autorun` | API 0.7 or earlier |
| `nav.face` | API 0.7 or earlier |
| `nav.follow` | API 0.7 or earlier |
| `nav.jump` | API 0.7 or earlier |
| `nav.motion` | API 0.7 or earlier |
| `nav.move_along` | API 0.7 or earlier |
| `nav.move_to` | API 0.7 or earlier |
| `nav.path` | API 0.7 or earlier |
| `nav.path_to` | API 0.7 or earlier |
| `nav.plan` | API 0.7 or earlier |
| `nav.release` | API 0.9 |
| `nav.rooms` | API 0.14 |
| `nav.sit` | API 0.17 |
| `nav.stop` | API 0.7 or earlier |
| `nav.where` | API 0.13 |
| `net.fetch` | API 0.7 or earlier |
| `quests.abandon` | API 0.10 |
| `quests.refresh_flags` | API 0.10 |
| `services.call` | API 0.7 or earlier |
| `session.logout` | API 0.7 or earlier |
| `session.quit` | API 0.7 or earlier |
| `session.select_character` | API 0.7 or earlier |
| `social.answer` | API 0.16 |
| `social.fellowship_create` | API 0.7 or earlier |
| `social.fellowship_dismiss` | API 0.7 or earlier |
| `social.fellowship_leader` | API 0.7 or earlier |
| `social.fellowship_openness` | API 0.7 or earlier |
| `social.fellowship_quit` | API 0.7 or earlier |
| `social.fellowship_recruit` | API 0.7 or earlier |
| `social.friend_add` | API 0.7 or earlier |
| `social.friend_remove` | API 0.7 or earlier |
| `trade.accept` | API 0.7 or earlier |
| `trade.add` | API 0.7 or earlier |
| `trade.close` | API 0.7 or earlier |
| `trade.decline` | API 0.7 or earlier |
| `trade.open` | API 0.7 or earlier |
| `trade.reset` | API 0.7 or earlier |
| `vendor.buy` | API 0.7 or earlier |
| `vendor.close` | API 0.7 or earlier |
| `vendor.fill_components` | API 0.7 or earlier |
| `vendor.sell` | API 0.7 or earlier |
