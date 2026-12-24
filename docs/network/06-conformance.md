# The conformance suite

Provenance: **network specification**.

Implemented in `network/conformance/` (`dereth-network-conformance`, MIT). A world or hub that
fails a check is not conformant. Passing every check is necessary, not sufficient: the checks hold
an implementation to the rules most easily got wrong, not to every rule of the other pages, which
stay the definition.

## 1. The vectors

Ten JSON files in `network/conformance/vectors/`, readable from any language:

| file | pins |
|---|---|
| `addresses.json` | addresses that parse (with their halves and identity key), addresses that must be refused, and the reserved slugs |
| `text.json` | lines in and out of the text rules (one, `LONG`, stands for 300 `x` and expects the first 255; `input_parts` and `output_parts` stand for their pieces joined, each repeated), names in and out or refused; each output must pass the rules again unchanged |
| `messages.json` | a frame of every message type that must read, whose writing must hold every field of the frame with the same value and read back unchanged, with the values some fields must read as (`expect`, by each field's meaning); frames of unknown types that must be skipped; and malformed frames that must be refused. `${c*N}` in a frame stands for the character c written N times. |
| `directory.json` | the directory's messages ([02](02-link-protocol.md) section 7): frames that must read, write back covering every field and read back unchanged, with the values some fields must read as (a profile's by their path, a list's by its length); a later version's frames that must read, leaving out what they add; frames a reader of the directory alone skips; and frames that must be refused, every bound of a profile among them; and listings read as from a world of a given game (`by_game`), which must read as that game's profile, a field it does not name dropped, or be refused, a profile of the other game's shape among them |
| `reach.json` | the reach messages ([02](02-link-protocol.md) section 8): frames that must read, write back covering every field and read back unchanged, with the values some fields must read as; a later version's frames that must read, leaving out what they add; frames a reader of the reach messages alone skips, the other link messages and the directory's among them; and frames that must be refused, a channel in place of a character among them |
| `say.json` | the say messages ([02](02-link-protocol.md) section 9): frames that must read, write back covering every field and read back unchanged, with the values some fields must read as, a reason this version does not name among them; a later version's frames that must read, leaving out what they add; frames a reader of the say messages alone skips, the room's marked lines and the reach messages among them; and frames that must be refused, a channel in place of a character, a mark that is not a word and a reason with `said` among them; and names a player gives with the mark a line said from Discord shows beside its speaker, each with the name it gives once the mark is off ([03](03-world-behaviour.md) section 1) |
| `rooms.json` | the rooms messages ([02](02-link-protocol.md) section 10): frames that must read, write back covering every field and read back unchanged, with the values some fields must read as; a later version's frames that must read, leaving out what they add; frames a reader of the rooms messages alone skips, the other link messages among them; and frames that must be refused, a room that is none of a world's own, a mirrored room twice or carrying the Global room, and a seed that is not true or false among them |
| `phase.json` | the phase messages ([02](02-link-protocol.md) section 11): frames that must read, write back covering every field and read back unchanged, with the values some fields must read as; a later version's frames that must read, leaving out what they add; frames with an entry out of its bounds (`partial`), which must read without it, the rest standing; frames a reader of the phase messages alone skips, the other link messages among them; and frames that must be refused, every bound of a state, a look, a character's details, what a character holds and a local line among them (a jump, an effect, a sound, `grounded`, a level, a heritage group, a gender, a title, a face short of one of its ids or with one of another kind, how many items, a holding place twice or out of its bounds, a placement, a held item's changes, scale, translucency and name, how a line was said and its length), a block or a character twice, an id of another kind than its field names, and a list empty or too long |
| `web.json` | a world's web addresses ([02](02-link-protocol.md) section 2): `hello` frames that name them or not, which a hub must read with the values given (null: not named); and the WebSocket endpoints and status documents a hub keeps, and those it must not keep, every bound of the rule among them |
| `challenge.json` | challenge datagrams ([05](05-hub.md) section 2.5), in hex: those that must read as their slug and nonce and be written again byte for byte from them, a later version's that must read ignoring what it appends, and those that must not read as a challenge (the status ping's magic, another kind, version 0, a size a packet could have, a datagram cut short, a slug that cannot be carried) |

`dereth-network-conformance vectors` runs them against this repository's protocol crate.

## 2. The hub checks

`dereth-network-conformance hub --url ws://host:port --world <slug>=<key> --world <slug>=<key> [--world ...] [--off <slug>=<key>] [--slow]`
plays two or three worlds against a running hub, each check over links of its own, with names of
its own. The directory's checks also read the hub's public routes ([05](05-hub.md) section 6.3)
at the same address, as a page on another origin reads them, and take out every character they
list before they end. A hub that answers a listing `unavailable` keeps no directory, and is not
held to them. The phase group checks put the two worlds in phase groups while they run, and leave
them in none: a hub's own tests give the suite a way to (the reference hub's do, through its
registry); run from the command line, the suite leaves those checks out.

| check | what it holds the hub to |
|---|---|
| `link.a_wrong_key_is_refused_401` | a key that is not the world's is refused before the upgrade, marked `X-Dereth-Hub-Refusal: key` |
| `link.a_world_whose_flag_is_not_on_is_refused_403` | a world not `on` may not link (with `--off`), marked `X-Dereth-Hub-Refusal: federation` |
| `link.hello_is_welcomed_with_the_worlds_own_slug` | `welcome` answers `hello`, naming the world |
| `link.anything_before_hello_is_refused` | `error {order}`, then the link is closed |
| `link.another_protocol_version_is_refused` | `error {protocol}`, then closed |
| `link.an_unknown_type_is_skipped` | the link carries on |
| `link.a_second_link_replaces_the_first` | the first is closed, the second stays |
| `link.a_binary_or_oversized_frame_closes_the_link` | either closes it |
| `rooms.a_world_is_told_its_rooms_after_its_welcome` | `rooms` follows `welcome` |
| `rooms.a_worlds_global_room_is_set_and_a_seed_taken_only_while_none_is_held` | `rooms.global` is answered under its id with the room it set, never among those mirrored; a seed while the hub holds a room changes nothing (it leaves the first world carrying the Global room in LFG) |
| `rooms.a_worlds_rooms_message_is_refused_as_the_hubs_own` | `error {malformed}` for a `rooms` a world sends |
| `phase.a_world_watches_the_blocks_of_its_view_another_world_views` | `phase.watched` names a block of the world's view that the other world views too, and not one only the other views, and names the other world |
| `phase.a_world_that_phases_no_more_is_gone_for_the_others` | a view with `off` takes a world's character away from the world handed it (`phase.gone`) while the link stays up; its next view begins afresh, and the character is handed again |
| `phase.an_entry_out_of_its_bounds_is_left_out_and_the_rest_go_on` | of two looks in one message, one with a scale out of its bounds, the other reaches the world viewing the block, and nothing of the first does |
| `phase.a_state_reaches_the_worlds_viewing_its_block_after_its_look` | a character's look, then its state, reach the other world viewing its block, the state as sent; nothing of it goes back to its own world |
| `phase.a_character_gone_or_out_of_view_is_gone_for_the_worlds_handed_it` | `phase.gone` from a character's world, and a state in a block the other world does not view, are each a `phase.gone` for the world handed it |
| `phase.a_world_cannot_speak_for_another_worlds_character` | `error {identity}` for a look naming another world's character, and none of it handed on |
| `phase.details_follow_the_look_to_the_worlds_handed_the_character` | a character's details, its face among them, reach the other world viewing its block as sent, after its look |
| `phase.a_local_line_reaches_only_the_worlds_shown_its_speaker` | a character's `phase.say` reaches the other world shown it, as sent; nothing of it goes back to its own world, nor (with a third world) to a world not viewing its block |
| `phase.a_world_cannot_say_a_line_as_another_worlds_character` | `error {identity}` for a `phase.say` naming another world's character, and no line handed on |
| `phase.a_worlds_watched_message_is_refused_as_the_hubs_own` | `error {malformed}` for a `phase.watched` a world sends |
| `phase.worlds_kept_apart_see_nothing_of_each_other` | a world whose view keeps the other apart watches no block the other views, and none of its characters is handed to the other |
| `phase.worlds_in_two_phase_groups_see_nothing_of_each_other` | with the first world in a phase group and the second in none, the second watches no block the first views and is handed none of its characters; once the second is in the same group, it watches the block and is handed the character (with a way to set groups) |
| `phase.a_change_of_phase_group_takes_hold_for_linked_worlds` | a character handed to the second world is `phase.gone` for it once its world is put in a phase group of its own, and handed again, look first, once its world is back in none (with a way to set groups) |
| `phase.a_world_is_handed_at_most_fifty_characters_standing_in_one_block` | of 51 characters that come to stand in one block, the other world is handed the first 50 and not the last |
| `phase.a_full_block_holds_no_more_whoever_walks_in` | of a character handed in one block that walks into another where 50 of its world are handed already, `phase.gone`, and of no other |
| `phase.the_longest_waiting_is_handed_when_a_place_frees` | of 52 characters in one block, once one of the 50 handed is gone, the first of the two waiting is handed, look first, and the second is not |
| `phase.held_items_follow_the_look_and_again_when_they_change` | what a character holds, said before its look, reaches the other world viewing its block as sent, after its look; what it holds next reaches it too |
| `phase.held_items_go_with_their_character` | a character handed again after its world said it is gone is handed its look and state and nothing it held before |
| `phase.held_items_reach_a_character_the_fifty_held_back_with_its_look` | what the 51st character in a block holds reaches the other world only once that character is handed, after its look |
| `phase.what_a_character_began_reaches_the_worlds_handed_it_whatever_follows` | of a state that begins an effect and a state right after it, sent while the other world's phase frames wait for their pace, the other world is told of the effect once, with the one or the other |
| `phase.a_view_change_hands_only_what_came_into_the_view` | a world whose view takes in another block is handed the other world's character standing there, and neither world is handed again the state of a character it was handed already |
| `identity.a_world_cannot_watch_say_or_ask_as_another_worlds_character` | `error {identity}` for a spoofed `watch.owner`, `room.say.from` and `channel.by`, and nothing forwarded |
| `world.a_link_up_and_down_is_announced` | `world {online}` both ways |
| `link.a_worlds_web_addresses_are_listed_only_while_its_link_is_up` | a world's `/v1/servers/<slug>` names the `websocketUrl` and `statusUrl` its `hello` named while its link is up, and `null` once it is down; a plain address to another machine is never named |
| `registry.a_world_is_listed_under_the_game_its_heartbeat_names` | a heartbeat over HTTP naming `auberean` makes the second world `auberean`'s: its `/v1/servers/<slug>` says so, and the lists show it under `game=auberean` and `game=all` and not on a list that names no game; a heartbeat naming none leaves its game, one naming a game the hub does not know is `400`, and one naming `dereth` puts it back on the list that names none (the check leaves the world the game it found) |
| `tell.is_routed_and_answered_under_the_senders_id` | the target gets the tell under an id of the hub's own, not the sender's; the sender the answer under its own |
| `tell.a_world_cannot_send_as_another_worlds_character` | `error {identity}`, nothing forwarded |
| `tell.to_a_world_not_on_the_network_is_not_on_network` | an unknown world, and an `off` one |
| `tell.a_resent_id_is_delivered_once` | duplicates are dropped |
| `tell.held_for_a_world_that_reconnects` | the one-minute hold |
| `limits.a_characters_tells_are_rate_limited` | the per-character limit, at its burst as `welcome.limits` gives it |
| `presence.watches_and_presence_go_between_the_named_worlds` | and a world cannot speak for another's characters |
| `tell.crosses_games_as_between_worlds_of_one_game` | with the second world's heartbeat naming `auberean`, the first world's `welcome` names it among the linked worlds, and a tell each way is routed and answered as between worlds of one game (the check leaves the world the game it found) |
| `presence.crosses_games` | with the second world `auberean`'s, the first world's `watch` for its character reaches it, and its `presence` reaches the watcher |
| `status.each_game_is_totalled_apart` | with the second world `auberean`'s, `/v1/status` names every game under `games`, each game's totals add up to the whole, and each game's `total` is the `total` of its list (`/v1/servers?game=`) |
| `room.a_line_reaches_the_other_worlds_carrying_the_room` | and not back to the world that said it, and (with a third world) not those that do not carry it, which may not say anything there |
| `channel.joined_by_invitation_and_its_lines_reach_the_other_members` | the channel lifecycle and its lines; a non-member can neither invite nor tell the channel; the last leave ends it |
| `tell.an_unanswered_tell_is_answered_unavailable` | the hub answers within its timer (with `--slow`: about 30 seconds) |
| `tell.a_held_tell_lapses_unavailable` | a tell held for a world that never returns is answered `unavailable` after the hold (with `--slow`: about a minute) |
| `person.a_world_cannot_ask_for_another_worlds_character` | `error {identity}` for a `person` or `person.watch` naming another world's character, and no answer |
| `person.a_character_nobody_linked_has_no_person` | its view is unlinked and empty; `characters` names none; `befriend`, `carry` and `alts` are `not_linked` |
| `person.a_link_code_is_well_formed_or_refused_unavailable` | `ok` with a well-formed code that lapses within ten minutes and a link, or `unavailable` from a hub without sign-in |
| `listing.a_world_cannot_list_another_worlds_character` | `error {identity}` for a listing of another world's character, and no answer |
| `listing.a_listing_is_answered_and_taking_it_out_is_ok` | a listing of the world's own character is `ok` with the character's page, and taking it out `ok`; or both `unavailable` from a hub that keeps no directory |
| `directory.a_listing_is_public_at_once_and_gone_at_once` | a listing shows on the character's route at once, with its fields, the hour it changed and no finer time, readable by any origin and cacheable for a minute, and found by a search of its name, its address matched without regard to case; taken out, its route answers `404` and no search finds it, at once |
| `directory.absence_is_one_404` | a character taken out, one never listed, one of a world not on the network (and, with `--off`, one of a world whose flag is not on), a channel, text that is no address and a name no character may have answer the same `404`, kept by no cache; an allegiance whose last listed member was taken out, a key that names none and one that is no key, likewise |
| `directory.a_patron_shows_only_while_listed` | a listed member's patron and monarch are named only while each is listed itself, and an unlisted one's name is nowhere in the answer; one taken out is struck from the listings that named it, so listed again it is named once its vassal's world names it again |
| `directory.an_allegiances_listed_members_come_highest_rank_first` | an allegiance's answer gives its key, name, size and how many are listed, its listed members highest rank first and then by name, each with its patron while listed, paged as a search is |
| `directory.only_the_profiles_own_fields_are_published` | a listing carrying fields no profile names (online, last seen, an account, a house, a person), at its top, in its profile and in a skill, is published with none of them; an option-governed field the world left out is not published; a search's results carry only a result's fields |
| `directory.a_listing_is_read_by_its_worlds_game` | with the second world's game `auberean` for the check, an Asheron's Call 2 profile from it is published with `game` `auberean` and that profile's fields alone (race, sex, vitals of health and vigor), as is its search result; an Asheron's Call profile from it, and an Asheron's Call 2 profile from the first world, are each answered `malformed` and list nothing; the first world's own profile is published with `game` `dereth` |
| `directory.a_search_is_paged_within_its_first_thousand_results` | `limit` and `offset` page a search, `nextOffset` naming the next page until the last; a page at the end of the first 1,000 is answered, empty past the results |
| `directory.a_search_field_out_of_its_bounds_is_400` | `q` of one letter or of a character no name holds, a `world` that is no slug, a level or heritage out of its bounds, `level_min` past `level_max`, `sort` neither `updated` nor `level`, `limit` 0 or 51, and `offset` and `limit` past 1,000 are each `400`, the message naming the field; every field at its bound is answered |
| `directory.an_unchanged_profile_keeps_its_hour` | a profile sent again unchanged changes nothing of its answer, not even the hour, two hours later; changed, it is published with the hour of the change |
| `directory.a_search_sorts_by_the_latest_change_or_by_level_then_by_name` | by default the profiles that changed most lately come first, characters listed hours apart in that order; `sort=level` the highest first; either way then by name, over every world |

The hour a profile last changed is the hub's, so two of the directory's checks need hours to pass
on the hub's clock. The hub's own tests let them pass (`hub::HubClock`); against a running hub,
those two hold what one hour shows.

## 3. The world checks

The suite plays the hub against a world through `world::WorldUnderTest`, a Rust trait: carry
frames each way, let the world's time pass, and act as and look at two of its characters online. A
Rust implementation writes that adapter in its own tests. **For now the world checks run only for
a world that can be driven from Rust**; a world in another language (the ACE mod, in C#) is held to
the vectors and to its own checks of the same behaviour, against a real hub. The checks:

| check | what it holds the world to |
|---|---|
| `link.hello_comes_first_then_the_room_and_the_watches` | `hello` first and alone; after `welcome`, `room.join` (for a world that carries the room) and a watch for each remote friend; on a new link, both again after its `welcome` |
| `tell.to_a_character_it_does_not_have_is_offline` | `offline` |
| `tell.to_a_character_off_the_network_is_offline_and_unseen` | `offline`, nothing shown |
| `tell.a_character_on_the_network_is_shown_it_from_a_stand_in_id` | shown under the sender's address and a stand-in id, the same id for the same identity; `delivered` |
| `tell.a_character_on_the_network_is_reachable_by_anyone` | `@dn on` makes a character reachable by anyone: a stranger's tell is shown and `delivered` |
| `tell.the_sender_is_shown_each_outcome_as_a_local_tell_would_show_it` | `afk` (the line written around the away text), `unavailable`, `not_on_network`, `rate_limited` |
| `text.a_remote_line_is_shown_only_after_the_text_rules` | markup out, Windows-1252 in, line breaks to spaces |
| `tell.a_local_sender_sees_the_echo_only_once_the_hub_answers` | the tell goes as the character's address; the echo waits for `delivered` |
| `tell.an_offline_answer_is_character_not_available` | the native error |
| `tell.a_reply_by_id_goes_to_the_stand_in_ids_identity` | the by-id reply path |
| `tell.by_name_to_an_away_linked_character_of_its_own_goes_to_the_hub` | a tell by name to one of its characters away, on the network and linked goes to the hub from the sender's address; an `offline` answer is `Character not available` |
| `tell.by_name_to_an_online_character_of_its_own_stays_local` | a tell by name to one of its characters online is the world's own: nothing to the hub, shown under the sender's own id |
| `tell.a_reply_as_an_away_linked_character_of_its_own_is_shown` | a tell from its own address, as one of its characters away, on the network and linked, is shown under that address and a stand-in id; `delivered` |
| `tell.from_its_own_character_in_the_world_is_offline_and_unseen` | a tell from its own address, as one of its characters in the world, is `offline` and shown to nobody |
| `squelch.a_squelched_sender_is_answered_squelched_and_unseen` | remote squelch |
| `presence.a_character_on_the_network_shows_online_to_anyone_who_watches` | a stranger's watch is answered online, and offline once the character goes off the network |
| `presence.a_friend_shows_as_its_home_world_says` | a status row under the stand-in id |
| `room.a_line_from_another_world_is_shown_to_listeners` | the Global room's slot |
| `room.a_line_from_another_world_passes_the_text_rules` | markup out, line breaks to spaces |
| `link.a_tell_queued_while_down_goes_after_the_next_welcome` | the queue, and `hello` before it |
| `person.a_character_on_the_network_asks_for_its_person_view` | `person.watch` for its own address once it is on the network |
| `person.a_link_is_asked_for_the_character_and_shown` | `@dn link` asks for the character's own address, and shows the link the hub gives, whole, in one line |
| `person.a_link_holds_only_for_the_character_that_asked_for_its_code` | a view saying a character that never asked for a code is linked lists nothing, and the world sends `unlink` for it |
| `person.a_person_friends_characters_are_listed_and_watched` | for a character that asked for a code, each character a view names becomes a friends row and is watched; the character itself and this world's characters are not listed |
| `person.a_listed_character_comes_online_as_its_person` | *Bob@remote is online as Alt@remote.* |
| `person.a_linked_characters_friend_is_asked_of_the_hub` | an unlinked character's `@friends add` asks the hub nothing; a linked one's is `befriend` |
| `person.linking_carries_the_characters_friends_to_its_person` | the first linked view brings `carry` with the friends the world kept; a later view listing one as a handle neither adds nor removes its row |
| `person.friends_handed_back_on_unlinking_are_the_characters_own` | an unlinked view naming a friend keeps its row, and a later empty view does not remove it |
| `person.a_character_the_view_no_longer_names_is_removed` | a row of type 2, and its watch stops |
| `listing.nothing_is_sent_while_off_the_network` | no listing for a character off the network, at login, a level gained or logout |
| `listing.going_on_the_network_sends_the_characters_own_profile` | `@dn on` sends a listing of the character's own address, with its level, heritage and gender, and the lines of section 6 |
| `listing.a_field_its_option_hides_is_never_sent` | with each "Allow others to see your …" option off, its field is left out; turned on, it is sent, as appraising the character shows it |
| `listing.changes_go_at_most_every_five_minutes_and_at_once_at_logout` | changes within five minutes of a listing wait, and only the latest goes; logout sends at once |
| `listing.taking_out_goes_at_once_and_is_kept_until_answered` | `@dn off` sends a listing that is not `on` at once, sent again on the next link until the hub answers it |
| `listing.an_off_from_the_hub_holds_the_character_out_until_its_next_login` | `listing.off` is answered with a listing that is not `on` and shows the player the line of section 10, at once or at its next login; nothing more is sent for the character until its next login, which lists it again |
| `listing.an_off_by_its_person_takes_the_character_off_the_network` | `listing.off` by `person` is answered with a listing that is not `on` and shows the player the line of section 10, at once or at its next login; the character is off the network: a tell to it is answered `offline`, `@dn` says it is off, and its next login lists nothing |
| `listing.only_listed_patrons_and_monarchs_are_named` | a patron or monarch off the network is never named, and an allegiance its monarch did not name is sent with no name; once the patron goes on the network, its vassal's next listing names it, and once it goes off, no longer |
| `listing.a_refusal_holds_the_character_out_until_its_next_login` | `taken_down` and `full` show their lines and send nothing more for the character until its next login; `rate_limited` sends the latest profile again a minute later |
| `phase.the_view_goes_after_each_welcome` | a world that phases sends `phase.view`, naming the blocks around a character on the network, after `welcome`, and again after the next link's `welcome`; one that does not phase sends no phase message |
| `phase.a_character_is_published_look_first_and_gone_when_it_stops` | once `phase.watched` names its blocks, a character's `phase.look` goes before its `phase.state`, of its own address, in a block of the view; `@dn phase off` sends `phase.gone` |
| `phase.a_character_of_another_world_is_shown_where_it_stands_and_goes` | a look and a state of another world's character, where a character of the world stands, show that character's client an object under a stand-in id, named by the address; `phase.gone` deletes it |
| `phase.what_the_world_shares_goes_after_the_look` | what a world shares of a character (its level among it) goes in `phase.details` after the character's `phase.look` |
| `phase.a_characters_local_line_goes_to_the_hub` | what a character says aloud where it stands goes to the hub as `phase.say`, its own address, as said |
| `phase.a_phantoms_line_is_heard_from_it` | a `phase.say` of another world's character shown to a character of the world is heard by that character's client from the phantom, named by the address |
| `phase.examining_a_phantom_shows_an_items_page_naming_its_world` | examining a phantom is answered with a successful appraisal and no creature profile: titled with its character's name alone, its text *This player is on another world.* and its world, with the level, gender, title and face its world shares, and no heritage group's number |
| `phase.an_effect_plays_on_the_phantom` | an effect in a state of another world's character plays on its phantom |
| `phase.a_phantom_falls_and_is_held_at_edges_as_any_player_is` | a phantom is created with gravity and edge slide in its physics state; a state with a jump sets it moving (`Movement_VectorUpdate`), and neither that nor the next state on the ground changes its physics state |
| `phase.a_phantom_holds_what_its_world_says_it_holds` | an item handed in `phase.held` is an object created under an id of the block kept for held objects, held by the phantom at its holding place; handed nothing held, it is deleted |
| `phase.a_phantom_far_from_its_next_place_is_put_there` | a place fourteen meters ahead of a phantom standing still, farther than it walks, puts it there at once (a new teleport stamp), with no move-to |
| `phase.a_phantom_that_stops_is_slid_and_a_walk_arrives_by_its_place` | a place that comes a second after a phantom stops, 1.7 meters on, is a position and no walk; three seconds later, a place three meters ahead of it standing still is a move-to arriving within 0.3 meters, measured from its place rather than the edge of its body |
| `phase.a_jump_sets_the_phantom_flying` | a state with a jump sets its phantom moving at that velocity (`Movement_VectorUpdate`) |

For the phasing checks the adapter also turns phasing on, as an operator would, carries the phase
messages apart from the link's, and reports the objects a client is created and deleted under
stand-in ids, and the physics states, positions and move-tos it is sent for them and the objects
created in their hands; a world that does not phase answers that it cannot, and is held only to sending none
of them.

For the directory's checks the adapter also lets a character log out and in again, gain a level,
set the six fields its "Allow others to see your …" options govern and those options, and swear
allegiance to the other, and carries the directory's messages apart from the link's.

## 4. Who runs what

- **The hub** (`network/hub`) runs the hub checks against itself, over real WebSockets and its
  HTTP routes on loopback, letting hours pass on its own clock, in its own tests, and the person
  layer's site routes and privacy rules, the rooms it mirrors into Discord and the tells it carries
  there, with a stand-in for Discord.
- **Empyrean** runs the world checks against its network half in process
  (`empyrean/testkit/tests/all/federation/conformance.rs`).
- **The ACE mod** (`network/ace-mod`) runs the vector files against its own C# code, the
  directory's among them, and
  its world half, which has no ACE dependency, against a real hub over loopback with two in-memory
  worlds, with its own checks of what the world checks hold a world to; a separate check resolves
  and applies every one of its patches against ACE's own assemblies. Only the patched calls inside
  a running ACE world need a live ACE world, which the mod's README describes.
