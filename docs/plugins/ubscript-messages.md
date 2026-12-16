# The messages a UtilityBelt script hears

**Provenance: design.** The plugin interface is Dereth's own addition, not part of the original game client; every statement here is what each of Dereth's hosts does.

The UtilityBelt library ([ubscript.md](ubscript.md)) reads a few of the client's messages from the
[message stream](messages.md), by name, and a few of their fields, by name. A host with the
`messages` capability gives each of these messages under that name, and its `fields` with at least
these fields, so a script's events carry what UtilityBelt's do. The stream otherwise leaves a
message's field names to the host's decoder; these are the ones the library needs.

A message is named as the protocol's table names it, with its type; each field is a value as
[messages.md](messages.md#listening) writes one: text as text, an object id as its number.

| message | type | direction | fields read | what the library makes of it |
|---|---|---|---|---|
| `Communication_HearSpeech` | `0x02BB` | received | `message` (text: the words), `sender_name` (text), `sender_id` (a whole number: the speaker's object id) | the speaker's name and id and the words of the chat event (`OnLocalMessage`, `OnChatText`) its line makes |
| `Communication_HearRangedSpeech` | `0x02BC` | received | `message`, `sender_name`, `sender_id`, as above | the same |
| `Communication_HearDirectSpeech` | `0x02BD` | received | `message`, `sender_name`, `sender_id`, as above | the same, for a tell (`OnTell`) |
| `Communication_HearEmote` | `0x01E0` | received | `text` (text: the emote's words), `sender_name` (text), `sender` (a whole number: the emoter's object id) | the same, for an emote (`OnEmote`) |
| `Communication_HearSoulEmote` | `0x01E2` | received | `text`, `sender_name`, `sender`, as above | the same, for a soul emote (`OnSoulEmote`) |
| `Communication_ChannelBroadcast` | `0x0147` | received | `message` (text), `sender_name` (text) | the speaker's name and the words, for a channel's line (`OnChannelMessage`); its id is 0 |
| `Character_ConfirmationRequest` | `0x0274` | received | `confirmation_type` (a whole number: what is asked, as `ClientConfirmationType` numbers it), `text` (text: the question) | `OnConfirmationRequest`'s `Type` and `Text` |
| `Magic_CastTargetedSpell` | `0x004A` | sent | `spell_id` (a whole number), `target` (a whole number: the target's object id) | `OnCastSpellAttempt`, a targeted cast |
| `Magic_CastUntargetedSpell` | `0x0048` | sent | `spell_id` (a whole number) | `OnCastSpellAttempt`, an untargeted cast |

**Chat and its speaker.** A speech or emote message comes before the chat line it makes (a frame's
messages come before its chat lines, [events.md](events.md#order)). The library keeps each one's words,
speaker and id, and a chat line takes the earliest kept one whose words its text holds; what no
line has taken is dropped once a second. A chat event's kind (a tell, speech, an emote) is the
line's. On a host without `messages`, a chat event's speaker is read from the line's text (`Bob
tells you, "…"`) and its id is 0.

**`game.Messages`.** `game.Messages.Incoming.<name>` and `game.Messages.Outgoing.<name>` hand a script
any message of the stream, received or sent, by the name above or any other the stream names: the
argument's `Name` and `Opcode` are the message's `name` and `opcode`, and its `Data` its `fields`,
whatever fields the host's decoder gives (nil fields give an empty table). A script that reads a
field of `Data` by name reads the host's name for it; only the fields in the table above are given
here.

In a test case's scripted world, a `hear` step's tell is a
`Communication_HearDirectSpeech`, its `say` a `Communication_HearSpeech` and its `emote` a
`Communication_HearEmote`, each with the speaker's name and id and the words; and an appraisal's
answer is an `Item_SetAppraiseInfo` (`0x00C9`), with its fields decoded.
