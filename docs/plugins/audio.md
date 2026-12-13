# Sounds

**Provenance: design.** The plugin interface is Dereth's own addition, not part of the original game client; every statement here is what each of Dereth's hosts does.

A plugin plays a sound once: one of the game's own, by its id, or a sound file of its package, by
its path. An alert when a rare item drops, a chime when a buff runs out, a click on a plugin's own
button. The host plays it as it plays the game's own interface sounds, so the player's sound
settings hold for it, and the host's mixer takes it like any other sound.

A host with sound offers the capability `audio.play` (added in API 0.11). A host without sound (a
headless client, a client the player started with its sound off) does not offer it: `host.has`
answers false, and a call is an error naming it, which plays nothing. A plugin that cannot run
without sounds lists `audio.play` in `capabilities.required`; one that plays them only where it can
checks with `host.has("audio.play")`.

## Playing a sound

```lua
audio.play(0x0A000123)            -- one of the game's sounds, at full volume
audio.play("sounds/chime.wav", 0.5)  -- a file of the package, at half volume
```

`audio.play(sound, volume)`:

- `sound` is one of the game's sounds, by the id of its wave in the game's data (`0x0AXXXXXX`), or
  the path of a WAV file in the plugin's package (`sounds/chime.wav`, `/`-separated, as `require`
  and pictures name files).
- `volume` is a number from 0 to 1; 1 when it is left out. The player's own sound volume scales it,
  as it scales the game's interface sounds.
- It answers nothing. The sound plays once, from the start, centered: it is not placed in the world.
  A call does not wait for it; a plugin cannot stop a sound it started, and one keeps playing to
  its end after the plugin is unloaded.

The manifest must name the permission `audio.play`, so the player sees before the plugin runs that
it makes sounds ([permissions](permissions.md)).

## What a host plays

A file of the package is a **WAV file**: RIFF `WAVE` with a `fmt ` and a `data` chunk, PCM, 8- or
16-bit, mono or stereo, at any rate. Every host with `audio.play` plays these; a host may play other
formats too, but a plugin that ships only WAV files plays everywhere. A package may hold `.wav`
files ([manifest](manifest.md#the-package)).

A sound is at most **10 seconds** long, a plugin starts at most **8 sounds a second**, and the
sounds a host plays at once are as many as its mixer takes: one past that is not heard, as with the
game's own sounds.

The host holds a plugin's sound to what the player set for the game's interface sounds: with
interface sounds off, or in the background when sound plays only while the game's window is
active, the call succeeds and nothing is heard. A plugin cannot tell whether a sound was heard.

## What is refused

A call that cannot play is an error, and plays nothing:

- a host without `audio.play`;
- a plugin whose manifest does not name `audio.play`;
- a game sound the data does not hold, or an id that is no sound;
- a path the package does not hold, or a file that is no WAV file the host plays;
- a sound longer than 10 seconds;
- a volume that is not a number from 0 to 1;
- a `sound` that is neither a number nor a string;
- a ninth sound within a second: the plugin may play again once a second has passed since the
  first of the eight.

A refused call never counts toward the eight.

## Tests

The test cases in [`conformance/audio/`](conformance/audio/) check it: a game sound and a file
played at a volume, every refusal above, a plugin whose manifest does not name the permission, and
a host without sound. Its scenario names the game sounds the world's data holds
(`[scenario] sounds`), and a case lists what the host was asked to play (`[expect] played`).
