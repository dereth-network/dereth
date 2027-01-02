# Auberean changes

What each Auberean release brings for the people who play Asheron's Call 2 with it, a few lines each.

Add a line under **Unreleased** when a change lands that a player would notice. Say what they see,
not how it was done.

## Unreleased

- Linux: fixed sound cutting out for good after a stutter.
- Fixed sound staying off after your sound device disconnects and comes back.

## 0.1.27 (2026-12-30)
- No changes of its own; built with the latest shared code.

## 0.1.26 (2026-12-24)
- No changes of its own; built with the latest shared code.

## 0.1.25 (2026-12-21)
- No changes of its own; built with the latest shared code.

## 0.1.24 (2026-12-16)
- No changes of its own; built with the latest shared code.

## 0.1.23 (2026-12-15)
- Plugin events now have typed data in the Luau definitions.
- Fixed plugins seeing a line break at the end of chat lines.

## 0.1.21 (2026-12-07)
- macOS: the game window no longer starts gray on multi-display Macs, and wide-color displays show true colors.

## 0.1.20 (2026-12-05)
- No changes of its own; built with the latest shared code.

## 0.1.19 (2026-12-04)
- No changes of its own; built with the latest shared code.

## 0.1.18 (2026-12-03)
- Horizon's fonts and the remaster use less memory.
- Names over heads no longer show for things you have not seen yet.
- Clicking no longer selects things hidden behind walls.
- The radar's tooltip shows "I have no name!" for unnamed things, as in AC2.

## 0.1.14 (2026-11-28)
- Headless: the snapshot's inventory no longer lists the selected object.
- Key map and options files can now include other files.
- Horizon: new default key maps.
- Horizon: character options now all do what they say; ones with no use here are hidden.
- Horizon: floating damage numbers.
- The chat log and the lines you typed now start empty after a relog.

## 0.1.13 (2026-11-23)
- No changes of its own; built with the latest shared code.

## 0.1.12 (2026-11-23)
- macOS: fixed arrow keys typing odd characters into text fields.
- Home, End and the page keys now move the cursor in text fields.

## 0.1.11 (2026-11-21)
- Horizon: Ctrl+C copies what you select in the chat log.
- Horizon: shows the game's own mouse pointers, and its crosshair in mouse look.
- Horizon: windows now open clear of the chat and HUD where you put them.
- Horizon: fellowship and allegiance are now one Social button.
- Switching interfaces now keeps your open windows and hotbar.

## 0.1.10 (2026-11-20)
- New players now start with the keys the game installed, like X to examine.
- Windows: the taskbar now names the client Auberean.
- Fixed buffs showing years left.
- Web: WebGL now asks for the faster graphics card, and the status line names it.
- New Horizon interface, chosen in Options.
- The client and the headless client run plugins written for Auberean.
- Headless: walking now keeps to the floor, stops at walls and creatures, and takes pushes.
- Headless: new `--script` option plays a script of commands.
- Fixed the world appearing at once after portal space instead of fading in from white.
- Fixed the camera jumping for a frame while running in mouse look.
- Fixed running off after a respawn when you died attacking.
- The options window now scrolls a line at a time through open sections.

## 0.1.9 (2026-11-17)
- New Remaster mode with modern light and shadows, a physical sky, rain, puddles and swaying grass, on the options window.
- Explore mode can be held at a chosen game time (`--explore-time`).
- Fixed selected text showing as a separate box around each character.
- Fixed dying creatures staying solid until their bodies disappeared.
- Fixed hidden placeholder objects, like a cube in the Arwic mines, being drawn.
- Fixed walking through rocks and trees out in the open.
- Fixed the screen going black for a moment when walking from room to room in dungeons.
- Fixed quest descriptions showing a string table error instead of their text.
- Fixed being unable to move after a shard's story on some servers.
- Portal space now lasts as long as the server asks before you arrive.

## 0.1.8 (2026-11-14)
- Explore mode: fly a camera anywhere in the world with no server.
- Fixed walking into and out of caves whose mouth opens on the land.
- Shops with a title of their own now show it.
- Launcher: a new first run, and the Library downloads the data files for you.

## 0.1.7 (2026-11-10)
- Updates shared with Yalain; nothing changes in play.

## 0.1.6 (2026-11-09)
- A world's player count from its welcome message now goes to the launcher's world list.
- Servers other than Yalain no longer get Yalain-only messages or a friends service lookup.
- Fixed falling through some large dungeon floors.
- Fixed buildings just outside a cave being lit as if they stood inside it.
- Questions left open no longer stay on the screen after leaving the world.
- Fixed aliases with curly quotes or the euro sign coming back garbled from an options file.
- Fixed range checks on moving creatures and players using where they last stood.
- Fixed skin and dye colors tinting parts of bodies and clothes they don't cover.
- The connecting screen counts login attempts out of twenty and says when it is logging in.
- Fixed characters missing their details on servers that pad their messages.
- Fixed cut, copy and paste in text boxes; on a Mac they use Command.
- A new texture filtering choice now applies when the display mode changes.
- The chat log now keeps following new lines while its scroll bar is held.

## 0.1.5 (2026-11-07)
- Screenshots are taken at full detail, far objects included.
- With an input method on, the text being composed shows in the game.
- Your own particles no longer show in first person; far flames stop with their objects.
- Fixed other players staying on the ground when they jump.
- Examining a recipe shows its time and difficulty lines again.
- Fixed an effect's bar running out too slowly after a missed pulse.
- Fixed screenshots overwriting the ones from earlier sessions.
- Fixed the landing animation not playing over floors and objects.
- Fixed other players and creatures hanging in the air after a long move.
- Fixed rooms losing their lights in copies of a shared dungeon.
- Fixed the client staying on a server that had restarted.
- The panels no longer show help buttons that did nothing.

## 0.1.4 (2026-11-05)


## 0.1.4 (2026-11-05)

- Fixed a crash when the graphics device goes away, as when a driver resets.
- Fixed a far-off target losing its name, marks and health bar.
- Your own character no longer loses detail too soon as the camera pulls back.
- Fixed the haze around gateway signs and other scaled objects being too wide.
- Fixed others' damage numbers ignoring the range option, and far targets not being refused.
- Actions asked of you in portal space no longer play late when you arrive.
- Selecting from the radar, a name or your pack no longer turns your head.
- Selling part of a stack in your shop now names the amount you chose.
- Key map presets now take effect at once, and right Shift and Ctrl bind as themselves.
- Fixed a radar kept hidden coming back as a bare dial.
- Fixed layered icons showing soft fringes and hazy overlays.
- Fixed a refused character's name reading as a corrupt character.
- Fixed tooltips eating clicks on what lies under them.
- Dialogs now open with their button ready for the use key.
- Fixed the names key and resizing the bar undoing unapplied Character options.
- Fixed the craft panel staying open after using a recipe's last charge.
- Fixed a stack's name keeping its old count.
- The terrain blending preference and its switches now work.
- Fixed auto-run carrying on through a portal.
- The assistance page's kinds of call now list in their proper order.
- The camera distance and tilt options now apply as soon as you change them.
- Damage numbers now fade out as they rise, and show at their proper size.
- Fixed pools of lamplight on the ground vanishing when you look out from a doorway.
- Fixed other bodies not leaving the ground when an animation made them jump.
- Jumping now interrupts the same actions walking does.
- Worlds that change the game's records now send them as you log in.
- Fixed a weapon's trail staying on after the effect that started it stopped.
- Fixed looping music from emotes stopping as soon as it started.
- Fixed effects that fade a body out snapping it back at once.
- Fixed mist on the ground in rain too light to see.
- Fixed sunlit halls: the sun now falls across their floors and walls.
- The height slider now shows on the whole-body view when making a character.
- The credits now stop the music that was playing and start their own.
- Book pages no longer creep up a pixel per page.
- A window's dropdown now closes when the window hides.
- The journal scrolls to the quest that changed.
- Pressing Shift or Ctrl alone no longer gets bound in the key map.
- The hide-all key no longer works during a story.
- The pet mode buttons now step from the mode you last chose.
- Fixed the pet panel and fellows on the map options being the wrong way round.
- Long text in a one-line entry no longer goes blank when you press End.
- A character the font lacks no longer changes the font of what you type next.
- Windows you resize now stop at the edges of the screen.
- Dropping a second item in the world no longer sends it to the last target.
- A corpse's or chest's window now opens over it.
- Auto-run no longer carries on after walking up to something you used.
- Some stretched walls and scenery can now be walked through, as in retail.
- Gateway and vault swirls now face you from every side.
- Fixed a dropped item having no marks or name until you selected something else.
- Crowded places run faster.
- Fixed some effects on a body standing in the wrong place.
- Fixed bodies losing their walk or idle when the server sent them again.
- Fixed the music falling silent when a piece waiting its turn was stopped.
- Turning sound off and on again plays sounds from their start.
- Full screen at another shape now keeps its shape, with black bars.
- Fixed not seeing a player who went through a door ahead of you.
- The craft page's rows can now be clicked on tall windows.
- A world's own records can now be read from a folder.
- A click that brings the window forward no longer acts on the game.
- A covered window on a Mac no longer runs flat out.
- Screenshots now follow the key you bind, not always Ctrl+P.
- The mouse wheel now scrolls whatever window the pointer is over.
- Chat now says "the item" when someone hands you something.
- The paper doll no longer shows your mount while you ride.
- Items in a trade now name the number offered.
- Items in a trade now show when selected and when you target with an item.
- Fixed objects that retail leaves unshadowed casting shadows on the ground.
- Fixed items not showing in hand when picked up, put down or handed over.
- Fixed some creatures and objects missing the parts they carry.
- Fixed objects from the server casting no shadow on the ground.
- Fixed arrows lingering where they hit, and held effects trailing a moving body.
- Added the puffs of cloud at the start of portal space.
- Fixed discs and light pools stopping at holes in the land.
- Fixed the sun's flare showing past leaves and rooflines.
- Fixed rain steaming off a player standing indoors.
- Fixed see-through parts of some objects being hidden by the rest of the object.
- Fixed arrows flying level instead of pointing along their path.
- Fixed the camera dipping at the ground as it glides between views.
- In first person the view now leans with your head.
- Fixed a fog tint showing through gaps in sealed rooms.
- Fixed a bow's killing shot showing no hit line or damage number.
- Trees now sway in the wind, and placed creatures like schools of fish move.

## 0.1.3 (2026-11-05)

- Fixed Add on the friends page staying off when you selected a player.
- Enter World on the character screen now shows its swirling portal.
- Fixed an object's looping sounds not coming back when it does.
- Fixed Default in the options leaving brightness and other client settings unchanged.
- Names near the screen's edge now run off it instead of sliding back in.
- The first start from a cold disk is faster.
- Scaled objects now block you at the size they're drawn.
- Fixed frozen characters still moving and animating.
- Fixed names and selection marks floating over the portal swirl.
- Tell on a fellow now starts a tell to them in chat.
- Fixed camera shakes and flashes carrying on after a story scene.
- Play in a web browser: the web page now offers Asheron's Call 2's worlds.
- Web: friends, ignore lists and tells now work in the browser.
- The client now updates on its own, apart from the launcher.
- Fixed outdoor scenery stopping players it should let through.
- The camera glides when the server forces you somewhere.
- A server's impulse now throws the player's body.
- Fixed fireballs and exploding arrows flying through the creatures they were shot at.
- Fixed door scenes never ending, which left the player stuck.
- Fixed your character not facing where the camera looks in mouse look.
- Fixed the mouse not steering in first person with steering turned off.
- Options: the tooltip delay and on/off switch now work.
- Fixed objects stalling when their message numbering wrapped around.
- Your keys now wait while a story scene or emote holds your character.
- The camera now follows the animations meant to move it.

- macOS: Intel Macs are no longer supported; Apple silicon only.
- Fixed the quest journal being empty after logging back in.
- Fixed available experience showing a huge number in the skills panel.
- The screens before the world now stay 4:3 in any window.
- Fixed your character wobbling while running in mouse look.
- Fixed falling through the floor in the training ground's second area.
- The world's closed-off regions now stop you at their edge.
- Some dungeon rooms now have their own gravity, as in retail.
- Far objects and new landblocks fade in instead of popping.
- Far-off characters draw at lower detail.
- It rains now, with thunder, on the days it should.
- New option: your character turns see-through under the pointer.
- Characters and objects darken in the shade.
- Line of sight outdoors now sees into buildings through their doors.
- Fixed players getting stuck in deep water; they float and swim now.
- Knockbacks and other server pushes now move your character.
- Clicking just beside a creature now selects it.
- No water reflections while under water.
- Resurrect and Dismount now work.
- Music now follows what's near you.
- Attacking keeps your selected target with Auto Target on.
- The camera stays off the ground.
- An admin character's commands now work: the game's admin commands, with their own dumps and answers.
- Fixed objects vanishing on an out-of-date message.
- Fixed things that should push you, such as currents, not pushing you.
- Effects aimed at someone now act on them, and effects make their objects, which go when the effect ends.
- Fixed walking through solids that hang over a block edge.
- Objects change detail as you move, not in steps.
- The far landscape reaches a block farther and thins out with distance.
- The options now list the avatar's first-person and see-through settings.
- Water reflections now show the sea floor.
- Clicking between a figure's parts in a viewport now selects it.
- The examine panel now shows an item's icon.
- Request Assistance opens the project's issues page.
- `/saveui` and `/loadui` now save and restore your window layout.
- Rooms seen from outside now show only through their doorways, lit as rooms.
- Wind-driven animations now follow the wind.
- Someone offering to bring you back now asks you by name.
- The water's reflection now shows objects standing in the water, at the right detail.
- Caves and halls are lit as in retail, without the harsh yellow walls.
- Resizing the chat window now shows an outline until you let go.
- Screen brightness now works in full screen and in the browser.
- You can now restore a deleted character.
- Character creation now has its proper lights, flames and framing.
- Avatars in the hall pose when you point at them and act when chosen.
- Fixed a tooltip staying up after its screen closed.
- Effects now use the gore and blood color options.
- Characters and objects now show the colors and fades effects give them.
- Naming a character on the command line now takes you straight in.
- Switching away from the window now lets go of held keys and buttons.
- New `--adminclient` option shows the admin button when creating a character.
- Resizing a chat window no longer loses its scroll bar.
- Faces turned away from torches are no longer teal indoors.
- `/cliprops` now shows the properties your surroundings give you.
- `/loadui` no longer leaves the chat scrolled to the top.
- Blood and other effect decals now show on the ground.
- Fixed the logging-out swirl sitting at the ankles.
- Foot-step effects now vary with the ground.
- Fixed running through stones and other objects near a doorway between rooms.
- Fixed the options scroll thumb vanishing after closing a section.
- Options: the Rendering section now works: resolution, full screen, sync and antialiasing.
- Quests that change are marked in the journal.
- Next-item keys now find held weapons too.
- Tooltips no longer stay after their window closes.
- Signposts show their wood and words.
- Fixed shops saying you can't afford everything.
- Crafting workshops and some other objects now appear.
- Choosing a craft skill no longer opens the examine window.
- Full screen no longer changes the display mode.
- macOS: the window now opens at full size on Retina screens.
- Fixed walking into stones and objects ending somewhere other than retail's path.
- Some creatures' and objects' effects now show at the right size.
- Effects on placed objects now stand on their bones.
- Portal arrivals and resurrections now show their mist.
- Fixed Apply doing nothing after refusing a new resolution.
- Jumps, landings and skids now make their sounds.
- Fixed a weapon vanishing from the pack when swapped for another.
- Portal space now has its sounds.
- A player already through a portal now shows for the one who follows.
- Ingredient rows no longer linger when the item level drops.
- Items you put down now show on the ground for you.
- Much higher frame rates in towns and outdoors.
- Fixed "You just entered a peace area" showing when a new character enters.
- The shortcut bar now shows during story scenes.
- Shards now swing the camera up and around before their story.
- The start hall now plays its own music.
- Fixed sky flashing before you arrive through a door with a scene.
- Fixed pack drags failing when the mouse moved fast.

## 0.1.2 (2026-11-02)

- Fix macOS packaging

## 0.1.1 (2026-11-02)

- Comes with the Dereth Network launcher, which opens in Auberean's realm, keeps it up to date, and starts your retail client too, with friends.
- A desktop window to walk Asheron's Call 2's world in, with the game's default keys and chase camera.
- The game's own screens: opening pictures, a connecting screen, then pick or make a character and play.
- The screens before the world fill a larger window, and Credits plays.
- Character creation shows its scenes; new characters start with a random look, and the sliders and Randomize work.
- The status bar, toolbar and chat, with the game's own mouse cursors, buttons, lists, scroll bars and windows.
- Controls shows your keys and changes them, and your keys are kept between sessions.
- The options window's graphics settings start from the original's recommended ones.
- The options window's client page has the camera, mouse and avatar settings, kept when applied.
- Takes the original client's command-line options too, such as -h, -p and -a.
- Runs in the language your preferences or -language name, when the install has it.
- The landscape and frill draw distances change how far the world is drawn.
- Alt+Enter switches between full screen and a window, and the choice is kept.
- Logging in while your character is still in the world says so, instead of waiting forever.
- The connecting screen shows the game's data being brought up to date, and the data the server sends is kept.
- Objects whose data your game files lack now get it from the server.
- The world around you loads from the server when your game files lack it.
- Heads turn toward what characters look at, and yours follows the camera.
- Other players see where your head is turned.
- The avatar's look options (look around, at the camera, at the selection) work.
- Text your game files lack, in chat, the story, the journal, names, dialogs and other windows, now comes from the server.
- Names over corpses and pets change when the server renames them.
- Letters a window's font lacks, such as accented ones, show in another of the game's fonts.
- Being booted, or banned at login, shows the reason and ends the session.
- Corpses and other things that never move stay where the server puts them.
- Characters' limbs animate at the original's pace, whatever your frame rate.
- Caves and buildings seen from outside are lit by their own lights, not the sun.
- Messages sent as you enter the world show in the chat window.
- Smoother movement for you, the camera and everyone around you.
- Jumping plays its animation: a crouch before a standing jump, then the leap.
- Characters stand still against walls, and steps show in their stride.
- Speed boosts and slows take effect, and every character runs at full speed.
- You turn to face what you attack.
- People, creatures and players wear their clothes, armor and colors, your own character included.
- Wounded creatures look wounded until they heal.
- Portal space when entering the world and on portal trips.
- Steps and other things indoors are solid, and the camera stays out of them.
- Indoors is lit by its own lights, and torchlight flickers.
- Halls and dungeons wear their own floors and walls, with their creatures and objects deep inside.
- Halls open to the sky show it, and cave mouths show the land outside.
- Gateways swirl, and torches, braziers and crystals burn and glow.
- Fires burn in their own colors, and flames, sparks and mist show over water.
- Mist parts around people walking through it, and flowing or shimmering surfaces move.
- Polished metal and stone catch the light with a proper shine.
- People, creatures and placed objects cast shadows, indoors and out, and torches and spells light the people and things around them.
- Swung weapons leave a streak of light.
- The camera moves smoothly between the world's updates, as bodies do.
- Water looks like the original's: its ripples, still water at Low reflections, the ground showing through it, and shorelines fading into it with foam.
- Under water, the fog closes in with depth.
- The graphics options for texture and material detail, scenery distance, filtering and volumetric fog now work.
- A character a font lacks shows as a question mark.
- Sound effects, footsteps, creature sounds and the screens' music play.
- Each place plays its own music, chosen by the land and halls around you.
- The options window's client page has the sound settings: volumes, sound off, music off and how many sounds play.
- The sun, moon and clouds move smoothly, and the sun throws a lens flare.
- Cloud shadows and water ripples move.
- Trees, rocks and grass stay out of buildings and ruins that keep their ground clear.
- Effects can shake the camera and flash the screen.
- The shortcut bar shows your skills; use them with 1-0 or a click, and drag them around.
- A shortcut bar slot holding a line of text says it when used.
- Select things by clicking (held weapons too) or by key; names over heads; the radar shows what is around.
- Chat has its four windows, colored messages, slash commands, a typing history and its options.
- Chat lines read as the game writes them, and server announcements show there.
- /loc shows where you are, and ;loc says it in chat.
- Chat aliases: make one with /alias, then type ;name to use it.
- The inventory's paper doll shows your character, in front of the chat and radar windows.
- Drag an item out of your inventory to drop it on the ground.
- The map and social windows: the world map, closer maps, fellowship, allegiance and friends.
- Combat plays: attacks animate, hits show their effects and damage numbers, and the dead stay down.
- Arrows fly from the drawn bow, and in first person you see your own body in combat.
- Friends, presence, ignore, away and /tell Name@World work on worlds with a friends service.
- Crystals and other shiny surfaces show their reflections, and crystals stay lit down to the ground.
- /logfile keeps a chat log, and /exportoptions and /importoptions save and load your options.
- Quest and examination times read in the game's own words and count down as you watch.
- Input methods, such as for Japanese, now work when typing in chat.
- Chat channels such as General and Trade now send and show messages.
- /help lists the chat commands and explains each one.
- Losing the server now goes to the disconnected screen, and failed logins say why.
- Attacking with auto-target on now picks the nearest enemy first.
- Windows you move stay where you put them the next time you log in.
- Autorun keeps going when the game window loses focus.
- Starting to type in chat now stops you, even with a movement key held.
- The radar's coordinates now stay as you left them the next time you log in.
