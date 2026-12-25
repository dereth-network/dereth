# Sample: Tank

**Provenance: design.** A walk-through of a sample plugin that ships with Dereth; its source is
[`dereth/plugins/tank/`](../../../../dereth/plugins/tank/). What it takes from VTank is what VTank's
public documentation says VTank does; each such statement names its page by a key in brackets
(listed at the end, under *VTank's documentation*).

| | |
|---|---|
| id | `network.dereth.tank`, version 0.5.0, API 0.17 |
| files | `plugin.toml`, `main.lua` (commands, events), `engine.lua` (the macro: a run, its loop and the order of what it does), its modules `run.lua` (the run, its tally and log), `domains.lua` (what the world allows), `vitals.lua`, `places.lua` and `people.lua` (health, distances and names), `targets.lua` (choosing what to fight), `arms.lua` (weapons and ammunition), `casting.lua` (attack spells and debuffs), `hunt.lua` (the fight), `track.lua`, `legs.lua` and `waypoints.lua` (walking the route), `follow.lua` (following a character), `walk.lua` and `doors.lua` (walking and doors), `journey.lua` (far travel and the hunting place), `looting.lua` (corpses), `healing.lua`, `rest.lua`, `buffing.lua` (buffs and dispels), `upkeep.lua` (what is kept up between fights), `refill.lua` (the supply trip), `death.lua` (after a death) and `parts.lua` (the modules by name), `gear.lua` (combat styles), `feedback.lua` (combat notices), `retreat.lua` (falling back), `kills.lua` (matching corpses), `recovery.lua` (recovering gear), `patrol.lua` (dungeon routes), `traps.lua` (buff loss spots), `monitor.lua` (local status), `buffbot.lua` (buffbot visits), `buffcheck.lua` (checking active spells), `settings.lua` (the settings), `monsters.lua` (the monster list), `names.lua` (the game's species and materials), `spells.lua` (spells by family), `buffs.lua`, `profile.lua` (VTank `.usd` settings profiles), `metas.lua` (VTank `.met` metas and VTank's `/vt` commands), `metaedit.lua` (the meta editor), `hotkeys.lua` (its hotkeys), `recharge.lua` (vitals and worn mana), `vendor.lua` (trading at vendors, and the trip to the vendor and back), `pack.lua` (salvaging, salvage bags combined, stacking and cramming), `fellows.lua` (helping fellows, its own fellow on the machine, running a fellowship), `pets.lua` (summoning), `craft.lua` (missile ammunition and healing kits), `window.lua` (its window), `routes.lua` (routes made in the game, and written as VTank files), `quest.lua` (quest steps: an item handed over, picked up or used on something), `routes/` (VTank `.nav` routes), `profiles/` (VTank `.utl` loot profiles), `metas/` (VTank `.met` metas: the Training Academy profile and the litmus profile) |
| contexts | `world` |
| permissions | `act.interactive`, `auto.combat`, `auto.nav`, `auto.loot`, `auto.heal`, `auto.buff` (buffs and the recall spell), `auto.craft` (worn items' mana, salvaging, stacking and cramming, ammunition and healing kits), `auto.vendor` (selling and buying at vendors), `auto.trade` (a quest step's item handed to a person), `auto.social` (recruiting into the fellowship it leads), `auto.support` (helper buffs on other players), `chat.send` (a route's chat waypoints, the fellowship manager's tells), `messages` (checkpoints and combat notices), `peers.local` (its own fellow on the machine) |
| capabilities | `nav.moveto` and `ui.window` required; `game.data`, `nav.journey`, `nav.path`, `messages`, `peers.local`, `ui.hud` (the remote control), `craft.recipes` (the world's recipe answers), `status` (the status board) and `session.notice` (why it logged out, on the character screen) optional |

## Start here

The Tank plays a character for you: it walks a route, fights what it meets, loots its kills, keeps
itself healed and buffed, and stops or goes to a vendor when it should. It reads VTank's routes,
loot profiles, settings profiles and metas, and takes VTank's option names.

Tank 0.5 and Navigator 0.6 need a client with plugin API 0.17.

**Already in a dungeon?** On a world that permits automation, enable **Fight**
and **Navigate**, leave **Hunt at** blank and click **Hunt here**. The idle
window shows **At the drop** within four meters of a known landing, or
your current dungeon farther inside. You can also type `/tank hunt here`.
A named hunt such as `/tank hunt Tusker Barracks` starts
from your room if you're already inside. A due buffbot or supply trip can
still take you back to town. Use `/tank trips` to check why Tank left.

[Start the client](#use-your-character) · [Choose combat](#pick-a-combat-style) ·
[Set up a buffbot](#hunt-at-a-place-and-renew-buffs-in-town) · [Assign shops](#vendors) ·
[Watch a run](#watch-a-run-from-a-browser-or-terminal) · [Join a fellowship](#fellows)

### Try a disposable character

Set `DERETH_TEST_DAT_DIR` to your AC1 data folder and `EMPYREAN_TEST_WORLD_PACK` to your
`world.pack`. From the workspace root run

```sh
cargo xtask tank-trial
```

This builds Dereth and Empyrean, starts a private server on loopback, creates a player at
the Training Academy and starts Tank and Navigator. Watch the terminal for patrol progress,
targets, health and kills.
The desktop client uses your GPU even when running offscreen.
The default stay is 90 seconds plus startup and logout. Add `--window` to see the client or
`--seconds 180` to stay longer. The run has its own settings and databases. It removes them
when it finishes.

Use `--minimized` in place of `--window` to minimize a real window after login.
The trial checks that Tank keeps reporting and lists update gaps of three seconds
or longer. Use `--interface horizon` or `--interface modern` to choose the UI.
For a regular desktop client, the startup option is `--minimize-on-enter`.

To try a town trip on the modern world pack, run
`cargo xtask tank-trial market --window --interface horizon`. Use `--interface modern`
to compare the two interfaces. Both swords match the same Sell rule. The trial protects
the Long Sword with **Always keep**, sells the Short Sword to a weaponsmith, and buys five
Stamina Tinctures from a healer, 50 Prismatic Tapers and 10 Lead Scarabs from an
archmage, 200 arrows from a bowyer and one 250,000-pyreal note from an armorer.
A second plugin checks the inventory, cash reserve, closed shop and return to the starting
place independently of Tank. Leave out `--window` to run offscreen.

For two towns, run `cargo xtask tank-trial market-towns --minimized --interface horizon`.
Tank remembers the Eastham shops and the protected name across logout. Starting in
Holtburg, it sells the Short Sword to Sedor Wystan, buys Stamina Tinctures from Thelnoth Cort, takes the Town
Network to Eastham for the other supplies and a trade note, and returns to Holtburg.
The inventory check also requires a visit to Eastham during the trip.

To test an automatic refill, run `cargo xtask tank-trial market-hunt --minimized --interface modern`.
The hunter binds in Holtburg and starts a patrol in Tusker Barracks with **Full trip on refill**.
A second plugin drinks the last Stamina Tincture on patrol. Tank waits for a break in combat
and visits the five merchants. The check requires the supplies, the sale, a note, the cash
reserve and a closed shop, then a return within ten meters of the departure point on
the same floor and three more patrol steps.

For a sale from a real corpse, run `cargo xtask tank-trial market-loot --minimized --interface horizon`.
The hunter uses **New loot only** with a Sell rule for melee and missile weapons. The observer
waits for a weapon drop before drinking the last tincture. It checks the original swords by
object ID after the trip and compares the missing drops with Tank’s sale count.

Add `--profile-plugins` to see where each plugin spends time. At the end of the
trial you get a summary for each full 30-second interval, including the longest
callback and host call. Profiling adds work. Try the same hunt without it to
check performance under normal conditions. A timeout or suspension fails the run.

For a larger map with a choice of weapons, spells and pets, try

```sh
cargo xtask tank-trial mite-tunnels --style drain --summon --seconds 180
```

This trial boosts a temporary administrator character, gives it supplies for the chosen
style, moves it inside Mite Tunnels and logs back in with routine self-buffing off.
Use any style from the table below. Omit `--summon` to fight alone. For an ordinary
level one character use the Academy run.

To try a dungeon in your world pack, use its published name or landing cell.

```sh
cargo xtask tank-trial --dungeon "Mite Maze" --style bow
cargo xtask tank-trial --dungeon 0x02F30297 --style 2h
```

If a name leads to several dungeons, the trial lists the cell IDs. Entrances to
the same landing count once. Without `--mortal` the hunter is trained as a tier 3
character (`--tier 3`), with finite health and supplies; either way it starts near an
entrance and takes the portal. A buffbot's character is trained as a caster the same way.
These runs need an outdoor approach or the cave mouth at Mite Tunnels. Portal
requirements, nearby monsters and terrain can keep a trial character from getting in.

To exercise the round trip with a second client, run

```sh
cargo xtask tank-trial mite-tunnels --style dual --buffbot
```

The private world publishes its portal table. The hunter asks Bufftester for buffs,
enters Mite Tunnels by name and starts mapping. After a few patrol points a trial-only
plugin removes the buffs. Look for a second visit, then another trip through the
entrance and more patrol progress. The trial checks for two successful visits and a
finish inside the dungeon. It defaults to 180 seconds plus both characters' setup time.
The client logs are also checked for plugin timeouts and suspensions.

To check a bot that sends no tells, use

```sh
cargo xtask tank-trial mite-tunnels --style war --tier 2 --silent-bot --seconds 240
```

The bot casts three buffs on the first visit. On the return trip it deliberately
casts only one. Tank must wait and ask again for the other two before heading
back. The trial checks each request on the bot and inspects all three spells on
each dungeon entry, including later visits on long runs.

To try a level 60 hunter with a buffbot in Holtburg, run

```sh
cargo xtask tank-trial --dungeon "Tusker Barracks" --mortal --xp 130000000 --style 2h --tier 3 --town-bot
```

The disposable hunter gives Jonathan its exit token and uses the Holtburg Life Stone.
The trial checks that Dereth learned the recall. Tank then has to find its
way to the dungeon, back to the bot and in again. This needs a world with
a route in both directions. The default stay is 660 seconds. Add `--silent-bot`
to interrupt the first renewal.

To test a long order without tells or a preset minimum, change `--silent-bot`
to `--full-bot`. The companion casts 20 level VI spells on the first visit.
On the next visit it stops after ten and waits for another request before
casting the other ten. The trial checks each spell on every dungeon entry.
The companion keeps its spell components for long hunts. The hunter uses
normal supplies. With `--logs`, the hunter's log shows which effects landed
before each portal, including spells that overlap equipment bonuses.

For a hunter that can run out of stamina, potions and mana, try

```sh
cargo xtask tank-trial mite-tunnels --mortal --style war --summon --seconds 240
```

This still uses a disposable administrator account. It grants experience for skill credits,
trains and checks the selected skills, adjusts attributes and gives the hunter 25 health potions,
15 stamina potions and 15 mana potions. After a fresh login the hunter travels from the
entrance to Mite Tunnels and starts a patrol. A death fails this trial. Add `--buffbot` to
include the second client. With both options, the default is 540 seconds to allow for
fights and rest between visits. For melee or missile trials, `--tier 2` and `--tier 3`
supply stronger weapons and, where applicable, ammunition. For war and void they
add higher bolt spells. Add `--armor` for a mortal hunter wearing a Superior Helmet,
a Greater Amuli Shadow coat and leggings, and Platemail Gauntlets and Sollerets.
With `--verify-combat`, the observer also checks that all five pieces are worn when
the hunter attacks. Results vary with the monsters and the supplies you use.

Add `--life-magic` to train a mortal hunter in Life Magic and Mana Conversion
alongside the selected combat style. It brings a wand, a focus and components
for Heal Self, Revitalize Self and Stamina to Mana Self. The three tiers add
spell levels I, III and VI. Use `--bare` to leave the potions behind. The trial
grants extra experience for skill credits. A lower `--xp` can leave too few
credits to train all the selected skills.

```sh
cargo xtask tank-trial --dungeon "Tusker Barracks" --style void --armor --tier 3 --life-magic --bare --verify-combat
```

Use `--verify-auto` to train a mortal character for the attack in `--style`,
leave Tank on **Automatic**, and check the weapon and attack on the wire.
Archers carry all three kinds of launcher. At tiers 1 and 2, crossbow and
atlatl trials leave starter arrows behind. Tier 3 checks whether Tank
prefers the stronger ammunition even with starter arrows in the pack.

```sh
cargo xtask tank-trial --dungeon "Tusker Barracks" --at-drop --style crossbow --tier 3 --armor --verify-auto
```

Use `--at-drop` without a buffbot to begin inside the dungeon, issue
`/tank hunt` and check that Tank formed a patrol without a journey.

```sh
cargo xtask tank-trial --dungeon "Tusker Barracks" --at-drop --minimized --interface horizon
```

Use `--heavy 377,338` to train a mortal hunter to those base Heavy Weapons
and Melee Defense values before equipping armor and receiving buffs. The
Minor Smoldering Atlan Sword requires at least 325 base Heavy Weapons.
The observer checks the sword at the first one-handed attack and records
both current skills. Try the same settings with another dungeon name for
an XP comparison. Allow enough time for two round trips from Holtburg.

```sh
cargo xtask tank-trial --dungeon "Tusker Armory" --heavy 377,338 --armor --tier 3 --xp 130000000 --full-bot --town-bot --minimized --interface horizon --seconds 1800
```

To simulate a hidden trigger, add `--repeat-dispel` to a town trip with
`--full-bot` or `--silent-bot`. The trial takes the buffs off again at the
same spot. It checks for a third refill and further movement and kills.
Choose a dungeon where the character can return and hunt around the spot.

```sh
cargo xtask tank-trial --dungeon "Tusker Barracks" --heavy 377,338 --armor --tier 3 --xp 130000000 --full-bot --town-bot --repeat-dispel --minimized --interface horizon --seconds 1150
```

The fellowship trial runs two clients. One creates an XP fellowship and
takes requests, the other asks to join. It checks the roster while both
are in the world.

```sh
cargo xtask tank-trial fellowship --minimized --interface horizon
```

Use `--refill-tapers` with War, Void, Drain or Harm to test a supply run
during a hunt. It includes `--mortal`, `--town-bot` and `--verify-combat`.
The hunter registers Archmage Cindrue in Holtburg and orders 200 Prismatic
Tapers with a 20% restock threshold. The observer checks for 40 or fewer
tapers inside the dungeon, a merchant visit, at least 200 tapers in the
pack and another attack back in the dungeon. Allow time for two buffbot
visits and enough casts to start the errand. The default is 1,380 seconds.

```sh
cargo xtask tank-trial --dungeon "Tusker Barracks" --style void --tier 3 --armor --life-magic --bare --full-bot --refill-tapers --minimized --interface horizon
```

For a stamina refill use `--refill-tinctures`. The hunter carries six Stamina Tinctures
in place of the stamina potions. The healer is saved and Auto refill is set to 20% of
25. A drink takes the pack to the restock mark of five.
The observer checks that the character used its stock on patrol, bought enough from
the healer in Holtburg to carry 25, and attacked again in the same dungeon. A hunter
that rarely runs low may need a longer trial.

```sh
cargo xtask tank-trial --dungeon "Tusker Armory" --armor --heavy 377,338 --tier 3 --xp 130000000 --full-bot --refill-tinctures --minimized --interface horizon
```

Add `--verify-combat` to require an attack in the requested style. A separate
observer checks outgoing actions and equipped gear. Dual wield requires a
weapon in each hand. Missile checks include the loaded ammunition. A caster
must send a matching attack spell, so Harm alone doesn't pass a Drain trial.
With `--summon`, the observer also checks that the hunter's pet appears.
Give the hunter enough time to find a monster.

```sh
cargo xtask tank-trial mite-tunnels --mortal --style dual --tier 2 --summon --verify-combat
```

### Use your character

Append `--plugins dereth/plugins/tank --plugins dereth/plugins/navigator` to
your normal Dereth launch from the workspace root. For example, add your usual client
connection and login options to the following command.

```sh
cargo run --profile test-release -p dereth-client -- --plugins dereth/plugins/tank --plugins dereth/plugins/navigator
```

Add `--plugin-dev` if you are editing the plugins and want live reload.

1. Type `/tank` or click **Tank** on the plugin bar. Use a world that allows the actions
   you want to automate. Carry healing supplies and any ammunition or spell components you need.
2. Pick **Style** or equip a weapon and leave **Automatic** selected. Turn on **Summon** if
   you have a charged summoning device. Enable **Fight** and **Navigate**.
3. Open **Setup → Hunt** to choose targeting, a loot profile and an optional route. Leave
   **Loot** off until you've reviewed the profile. See **Edit** for detailed rules.
4. Click **Start** to fight here. To travel first, enter a destination under **Hunt at** and
   click **Hunt**. For a partial name or several dungeons of one name, click **Find**,
   select the entrance by its location and click **Hunt**. **Go** only travels.
   **Pause** keeps the run, **Start** resumes it and
   **Stop** ends it. **Activity** shows the log and tally.

<a id="AC-EVID-PLUGINS-TANK-STYLES"></a>

### Pick a combat style

Use the main window or `/tank set CombatStyle dual`. A monster rule can override the weapon
or damage type. The style supplies the defaults for the other fights.

| Style value | What to bring |
|---|---|
| `auto` | Tank checks your trained attack skills and the gear you carry. With no clear choice, it keeps the weapon in hand or tries melee first. |
| `1h` | A one-handed weapon. Keep a worn shield or take the usable shield with the highest known armor level. In **Setup → Items**, turn off **Use a shield with 1h** to leave an empty hand free, or choose a specific **Offhand**. |
| `dual` | Two one-handed weapons, even two of the same name. The world must support dual wield. |
| `2h` | A two-handed melee weapon. |
| `bow`, `crossbow`, `atlatl` | A launcher and arrows, bolts or darts respectively. **Craft ammo** can use heads and shafts. |
| `war`, `void` | A caster and war attacks or nether attacks respectively. |
| `drain`, `harm` | A caster and life drain or harm spells respectively. Drain can also replenish stamina or mana. |

**Automatic** compares your current trained attack skills, using specialization
to break ties. Once it has read your spells, a caster needs a usable attack.
Life Magic with Drain Health Other can use **Drain**. With Harm Other alone
it uses **Harm**. Healing spells alone leave your other attacks in charge.

For one-handed fighters, **Automatic** can pair two usable weapons when
**Dual Wield** is trained. It keeps your equipped shield. With an empty hand
and a shield available, it compares Dual Wield with Shield and favors the shield
on a tie. Choose **Offhand** to name a weapon or shield. If the world refuses
a second weapon, Automatic continues with one.

With **Missile Weapons** trained, **Automatic** prefers a launcher you can fire.
It keeps a supplied launcher in hand and checks for another when the last
stack runs out. With none in hand it favors higher grades of ammunition. A bow with no arrows can give way to a crossbow and bolts.
Choose a specific style to stick with one kind of weapon. A usable **Weapon**
you name takes priority across styles in Automatic. Setting **Wand** for buffs
still lets Tank choose a melee or missile weapon. A named offhand is reserved for the other hand when possible.

Tank checks known level and skill requirements, favors trained skills, then compares damage,
accuracy and attack speed. Ties favor the weapon in hand. It tracks each item by ID, even
when two blades have the same name. Tank asks for up to five appraisals at a time, checks
the rest between fights and tries another eligible item if the world refuses a weapon.
If gear or spells are missing, check the pause reason, correct the setup and press **Start**.

**Summon** adds pets to any style. Select devices and thresholds under
**Items** and **Combat**. `/tank vt testpet` reports the current choice. A device use
counts as a summon once Tank sees your pet. It waits four seconds if the pet goes out of sight. Check **Activity** if no pet appears.
Drain uses Harm to finish a wounded enemy when possible. While taking hits,
automatic targeting saves mana and stamina transfers for the in-combat thresholds
so a routine top-up won't delay an attack. Tank stops trying to draw
mana or stamina from a target after two attempts without a gain. If mana is short,
it looks for a lower level of the attack spell before recharging. If a spell lacks
components, Tank tries another usable spell and checks again after a minute.

For melee and missile attacks, **Aim** defaults to **by armor**. Tank starts
at medium height and uses the target's appraisal to estimate which region
has the least protection. Zeroes can mean missing body parts, so it ignores
them. Pick **high**, **medium** or **low** to lock the height. Use
`/tank set DefaultMeleeAttackHeight 0` to restore automatic aim.

With navigation on, **Take clear shots before moving** lets a ranged fighter engage
targets as far out as **Approach range**. Tank checks the launcher's arc when it knows
the speed, or the next spell's range at the character's current skill. Turn this off to
approach to **Attack range** first. A weapon user can keep patrolling while mana returns
for routine buffs. A forced buff waits for mana.

With automatic targeting, a caster on a quiet patrol can keep moving while
mana recovers. With the defaults, Tank keeps walking at 45% mana and rests
below that until 60%. It also checks the in-combat threshold and reserves
enough mana for three more casts of the last attack spell when its cost is
known. Tank waits before pulling another distant monster, even if one
respawns during the rest. It still fights targets inside **Attack range**,
answers attacks, finishes a fight and respects **Target lock**.
This applies when **Rest when idle** is on and **Consumables** is empty.
After a fight, a caster low on mana can move back to rest even with plenty of health.

Tank reassesses the fight after each heal. If a recovery method twice fails to raise the
vital, Tank tries alternatives and gives that method up to 15 seconds to recover. With
`RestWhenIdle`, a hurt or exhausted hunter without supplies rests before approaching another
monster. Automatic targeting also lets stamina reach its idle mark before a new pull
and saves kits on quiet patrols. Below the idle mark it will use a health potion
if the full dose fits, or a stamina or mana potion if the dose also fits under
the idle mark. It normally saves enough verified doses to refill that vital
from empty. With a saved shop and a positive refill point, a patrol can also
use spare stamina doses down to that point before a pull. On a quiet automatic
patrol with only reserve doses, Tank waits for health halfway between the combat and idle marks
(65% by default). Name supplies in **Consumables** to use them for routine
top-ups, or turn off **Rest when idle**. A nearby threat or an incoming
attack interrupts rest. After a serious hit, a patrol with **Fall back from
danger** can move 12 to 20 meters back to rest. Tank checks the ground,
nearby monsters, portals and places where it recently fought. If a pursuer
catches up after a retreat, Tank can continue up to 24 meters farther back
along the cleared patrol before resting.

**Sit when safe** lets automatic targeting sit to recover stamina or health on a
quiet patrol. Tank waits for six seconds without an attack, or ten seconds
below half health. It stays up near monsters within ten meters and watches
for threats in sight out to 25 meters. After half a minute it can sit if
they have stayed away. Your own pet is safe. The monitor shows why Tank is
sitting or standing.
It stands when a monster comes close, you move or pause, or the rest ends. Hosts
without `nav.sit` rest standing. Use `/tank set SitWhenSafe false` to stay standing.

Automatic targeting compares the largest hit in six seconds with all the damage
taken in the last two seconds. It leaves room for two more hits or bursts of the
larger size, plus a margin. The idle health setting caps the healing threshold.
With stamina at 5% or less and below its recharge mark, Tank
prioritizes stamina if health is at least 30% and another hit is unlikely to kill.
For urgent healing, Tank checks known
supplies first, then items with matching names, and verifies which vital a potion restores.
It skips kits, potions and wand spells on cooldown.

Between equally urgent targets, Tank can switch to a single attacker responsible
for at least a fifth of your health in six seconds and at least 50% more damage
than the next attacker. It needs a unique match for the name in the combat
notice. Your target lock and monster priorities still apply.

An archer or caster can finish the current target before switching to a
new melee threat. At four meters or closer, Tank will try this with up to
half the target's health left if the last ordinary hit would finish it.
Farther away the limit is a quarter of its health.

If three quick heals gain at most five percentage points under attack, Tank
can fight back above 30% health. It still heals if another recent hit or
burst would consume most of its remaining health.

After a successful emergency heal on patrol, Tank can take a finishing shot
before spending another potion. It needs enough health to survive a similar
blow with room to spare. The attacker must still be in sight and within three
meters, with at most half its health and no more than the last ordinary hit
left. Critical hits and drains don't establish that estimate.

After two consecutive spell resists from the same target, automatic targeting
tries Magic Yield if known. To opt out for a monster, set its **yield** rule to
off. When the caster is also taking damage, Tank can heal up to the idle mark
before the next attempt.

With **Fall back from danger** (`RetreatWhenHurt`), a caster or archer hit hard at
close range can run back along recent footsteps. With **Take clear shots before
moving** on, Tank can also back away before the first shot when a door
or corner reveals several monsters within seven meters. If a group catches up at
melee range, Tank can step back again between attacks to take a clear shot.
When at least three monsters are within 20 meters on the same floor, it watches
briefly for a rush before the first shot. Casters check again between spells.
If two come into view and close fast, Tank can give up the shot to get
clear, even if that means ducking behind a corner.
A single monster can trigger an escape if another blow like the last one
could kill you. Tank checks for a clear way back along your patrol and avoids
running through pursuers. Against a distant attacker, Tank needs a spot that
blocks the attacker's line of sight. Tank checks the walk for walls, drops, portals
and other monsters. If the target dies, Tank keeps moving while another monster is
close. When badly hurt, Tank can back off up to 25 meters from a nearby
monster or 30 meters to escape a losing fight. It checks for another group
appearing on the way. A second retreat continues from where the first one
ended. Tank keeps the interrupted patrol leg and checks health again after
the move. If healing has already failed to keep up, Tank can escape even below
25% health. If you fall to a quarter health or less during the escape and a heal
is available, Tank stops to use it. This needs automatic targeting, navigation
and combat notices.
The live view counts retreat attempts.

On a trip to a merchant or buffbot, Tank fights visible monsters within three
meters and responds to direct hits from farther away. Melee fighters can close
up to eight meters on an attacker. After healing above your usual threshold,
Tank can strike back if it has enough health to survive another heavy hit.

With automatic targeting and navigation, Tank checks a target again after three
successful casts with no hit, resistance or change in its health bar. It waits for
the last bolt and asks for fresh health. If **Fall back from danger** is on, it can
move once to a clear shot along the same safe ground. If the bolts still miss,
it leaves that monster for later. This check needs visible health and honors
**Target lock** and higher failed-attack limits.

### Hunt at a place and renew buffs in town

Select the buffbot in town. In **Setup → Hunt** click **Use selected buffbot**.
Set **Request** to the word the bot expects and **Renew at (min)** to the time left
when you want Tank to return. Zero means manual visits. **Clear** or `/tank buffbot clear`
stops scheduling visits. **Buff settings** includes wait and retry times. Clear the route to let
Tank plan a dungeon patrol. The equivalent commands for a bot that accepts `buffs` are

```text
/tank route none
/tank buffbot set
/tank set BuffbotMinutes 10
/tank hunt Mite Tunnels
```

Replace `Mite Tunnels` with a known dungeon, a place name or coordinates such as
`42.2N 33.8E`. The client needs a journey to the destination and a way back for errands.
If the destination is unknown, stand within 60 meters of a single visible entrance and
use the exact portal name. The client can learn its landing on the first trip.
If you know a nearby bot's name, you can also use `/tank set Buffbot Bud`. Tank
allows eight seconds for that player to come into view on the first visit.
It remembers where you stood when you asked, so it can go back later.
Tank visits the bot first if buffs are due, then goes to the hunt. Inside a dungeon with
no active route, **Map dungeon hunts on arrival** (`AutoPatrol`, on by default) builds
a circuit while Tank can still fight and heal. After a refresh in town, Tank returns to
the hunt and continues the unfinished leg. If the route changed or Tank couldn't
get back to the departure spot, it resumes from a nearby point.

For later sessions set **Hunt at login** and enable **Start at login**. The character
starts after ten seconds. Leave the destination blank to start where the character enters
the world. An unknown or ambiguous name leaves the run stopped. A manual stop cancels
the pending start. To disable the next login start, clear **Start at login**.

<a id="AC-EVID-PLUGINS-TANK-PATROL"></a>

### Try a dungeon patrol

Use a world that permits unattended combat and navigation. For a first run, equip a weapon,
bring healing supplies and clear any active meta so its rules cannot replace your patrol.
In the main window turn on **Fight** and **Navigate**. In **Setup → Hunt** choose
**melee threats, then wounded** under **Targets**. Leave **Loot** off until you choose a profile. The included `basic.utl` keeps
valuables, gems and pyreals. A profile can also direct salvaging or selling, so review it first.

1. Enter a dungeon and stop Tank. **Map dungeon** or `/tank patrol` scans from your current
   room. Check the progress line, then open **Edit → Route** to review the points. If page titles
   would be cut off, click the page name at the top of the window to choose another page.
   With Navigator loaded, open `/nav` and choose **Dungeon Map** to see the upcoming legs
   in amber. The ring marks the next point.
2. Press **Start**. To do both steps together next time, use **Setup → Hunt → Map and start here** or
   `/tank patrol start`. This uses your current settings. Navigation must be on to start
   automatically. Pressing **Start** during a scan queues the patrol. **Pause** and **Stop**
   cancel an unfinished scan and prevent a pending login start.
3. Check `/tank status` for the current action and tally. Use `/tank pause` to hold the run,
   `/tank start` to resume it, or `/tank stop` to end it. Clear the route with `/tank route none`.

The planner asks the client's navigator for walkable room centers and two-way passages
inside this landblock. It excludes blocked passages, drops and exits. Tank checks for
known and visible portal triggers along the way. If the entrance lands you on the return
portal, the loop starts in a neighboring room. When the host has
only cell data, it reads adjoining cells in batches, retries pending records and picks
points inside floor triangles. Ramps without a flat floor can connect two rooms.
It goes to the nearest unvisited room by number of
openings, taking a dead end first at a tie. It returns to the starting room by the shortest
chain of openings. If a passage is blocked, the new circuit gives priority to rooms
Tank has yet to visit and keeps the older branches in the loop for later laps.
The monitor counts each reachable room with a patrol point once, even if Tank
passes through it several times. After a chase Tank uses the walking planner to rejoin its patrol. It
checks each leg as rooms load and can take a side room around a portal or ledge.
The client handles doors, obstacles and movement. The scan does not plan
jumps, drops, keys or travel through teleporters.

If a passage stays blocked after the configured retries, Tank closes it in the map and
plans a new loop through the reachable rooms. If it gets stuck within the destination
room, it drops just that waypoint. With no loop left it stays in place and can still fight.
Stop and map again to retry the blocked passage. Editing the points disables automatic
replanning to preserve your changes. Tank checks for drops along short patrol legs when
the host can test the ground. With **Avoid drops** (`AvoidDrops`, on by default) Tank also
avoids melee charges over detected drops, whatever the targeting method, while allowing spells
and missile attacks from a clear position.

If two or more timed buffs disappear together with over 30 seconds left, Tank
logs the location in **Activity → Trips**. A single incident can be a dispel. After
a second loss within four meters on the same floor, an automatic patrol plans around
the spot. Tank can still use a
passage directly above or below. If the only passage is a wide hall, Tank tries
both sides, checks each turn in both directions and leaves room to stop before turning. When no safe walk connects
the rooms and an entire lap yields no kills, it waits 45 seconds for respawns
and shows why. Tank keeps up to 64 locations per character across logins and
leaves hand-edited routes alone.

Use `/tank traps` to check the current dungeon or `/tank traps clear` to forget
both confirmed spots and single observations there. A new patrol can still hit a
trap before Tank has learned its location.

A successful scan replaces the current route in memory. Save any manual edits first. Leaving
the mapped dungeon stops the patrol. To keep a copy, use `/tank route save cave` and reload
it with `/tank route cave.nav`. Tank adds a line of room IDs after the standard `.nav`
waypoints so the preview and exit guard still work after loading. Map again to restore
automatic detours. Without the live map Tank holds position if the saved path is blocked.
In **Edit → Route**, use **Previous**, **Next** and **Current point** to inspect long routes.

### Check a trip after the fact

Open **Activity → Trips** for buffbot visits, early buff losses and vendor visits, newest first.
This works with export off. Tank saves up to 96 events with the character, separate
from the combat log. Type `/tank trips` for the last ten events in time order or
`/tank trips 20` for a longer view. An **!** marks a problem or interruption.

- For a partial rebuff, compare **ready** with the number you expected.
  **Landed** counts distinct buff families cast by the bot on this visit,
  including casts with no caster ID. **Already active** counts effects that
  still cover a requirement from before the visit. **From others** counts
  new coverage the server credits to another caster or to you. **Announced**
  is the count the bot gave, if known. These counts can overlap when a new
  spell lands under a stronger effect. Look for the first missing spell, a
  retry, a wait or a return with incomplete coverage.
- For a shopping problem, check the shop name, confirmed sale count, items
  received, and pyreals before and after. The history flags a counter action
  that lasts 15 seconds. It also marks a pause, stop or death during a visit.
- An update gap of three seconds or longer during a trip includes the last
  observed window state when available. This records when the delay happened.
  It can't tell you what caused it.

Trip history leaves out the request text and private replies. The regular
Activity log can include both. Review it before sharing.

<a id="AC-EVID-PLUGINS-TANK-MONITOR"></a>

### Export status

In **Activity** turn on **Export status** or type `/tank monitor on` to have Tank write
its status to a file each second while you're logged in. `/tank monitor off` stops it.

For a local test world, the trial can record that status as it runs:

```powershell
cargo xtask tank-trial mite-tunnels --style 1h --mortal --buffbot --record hunt.jsonl
```

The recording has one report per line, in time order, and contains character and world
names, locations, targets and combat details. Keep it private.

Tank writes one versioned JSON snapshot per world and character each second under
`plugin-data/network.dereth.tank/monitor/` in the client settings folder. It includes world and
character names, location, vitals, free pack slots, activity, policy restrictions, current target,
its health, distance and relative position when known,
targeting reason, pause reason, style, equipped weapon, last attack, hunt destination,
travel errors, buffbot visits, buffs received, pet and summon attempts, route progress,
detours and counters. With export on, `window` shows whether the client was in the
foreground, in the background or minimized at the last sample. After three seconds
or longer between Tank updates, `update_gap` shows the latest gap in seconds for
one minute. During a visit, `buff_elapsed` shows seconds since the last observed
bot buff. A gap alone doesn't tell you what interrupted the visit.
The status file includes the latest trip result or issue (`last_trip`),
its time (`trip_at`), kind (`trip_kind`) and warning flag (`trip_issue`).
This can include shop and buffbot names, purchases and wallet balances.
The opt-in file includes up to 128 expected spells in `buff_set`, with each
entry giving the learned name, seconds left (−1 for permanent), and state.
`buff_next` counts down to the renewal threshold for `buff_next_name`.
Manual visits have no countdown.

A dungeon patrol includes up to 13 upcoming positions as
`preview` triples in tenths of a meter. The `monsters` triples use the same units
relative to your position, without names or IDs. `damage_6s` sums up to 64 recent
weapon and spell hits. Attacks count requests. With permission to read combat messages,
the file also has weapon hits, critical hits, evades and damage reported by the world.
Spell hits, health drains, damage and resists use the world's English combat messages.
Some worlds omit these or use different wording. For example, a killing spell
on Empyrean can produce a kill with no reported spell hit. Tank counts kills
by matching corpses after recent attacks.
When the world omits the victim ID, Tank looks for the closest matching name within four
meters, including the height difference between floors. Unknown values are omitted. The file contains
location information, so keep it private. Use `/tank monitor off` to stop writing. Logging out with export enabled
marks the character **Offline** and stops further updates. The last file
stays on disk. Other local plugins can call the read-only `snapshot` service without file export.

## What it does

An unattended macro in the manner of VTank, for the way most players used it: leave the character
on a route through a dungeon (or outdoors), fighting what it meets, looting its kills by a loot
profile, and levelling. Started, it loops a few times a second, each time doing one short step of
the most pressing thing:

1. waits out portal space and death;
2. stops, or recalls and stops, when told to: a full pack (`OnFullPack`; or the trip to its
   vendor and back, below), too many deaths (`StopAfterDeaths`, 5 by default), a time limit
   (`StopAfterMinutes`); and carries out the vendor trip under way. Too many deaths, a corpse
   given up, or a buffbot visit that cannot finish stops the run for good: Tank says why and,
   with **Log out when it stops for good** (`LogOutOnGiveUp`, on by default, where the world
   allows a plugin to log out), logs the character out. The character screen says why, on a client
   with plugin API 0.18, and so does the next login;
3. heals when health is under `Recharge-Norm-HitP`, then dispels a heavy vulnerability
   (`UseDispelItems`, `CastDispelSelf`, under *Vitals*), then helps a fellow in need (`DoHelp`,
   under *Fellows*);
4. casts the buffs of a Force Buff under way (below), carries out the vendor trip and the buffbot
   trip under way (below), goes back to the corpse a death left (below), and, far from its route
   (back from a death, or a client come back in town), travels back to it;
5. with a monster about, gets stamina and mana back under `Recharge-Norm-Stam` and `-Mana` (see
   *Vitals* below);
6. summons a pet when enough monsters gather (`SummonPets`, below), then fights a monster within
   `AttackDistance` and in a straight line of sight, or walks to one within `ApproachDistance`
   (with navigation on) along the client's route to it; the last steps of a melee attack are the
   server's own;
7. loots the corpses of its own kills (and, when told, others') within
   `CorpseApproachRange-Max`, taking what the loot profile's rules take, and salvages what its
   Salvage rules took before the next corpse;
8. with nothing in range, tops health, stamina and mana up to `Recharge-NoTarg-HitP`, `-Stam`
   and `-Mana` with what it has, keeps its buffs up (its buff items too), casts its helper buffs,
   refills worn items' mana, keeps its pack (salvage bags combined, stacks merged, the main pack
   crammed into the side packs), makes the healing kits it wants (*Crafting*, below), and
   otherwise rests in peace mode;
9. walks the route, a leg at a time (a stretch of plain waypoints in sight run through as one
   movement, as far as the next waypoint with something to do; one out of sight walked along the
   client's route to it, running on to the next without a stop), or follows its leader (a follow
   route); a leg stops as soon as a monster, a corpse or low health wants attention.

**Start, Pause and Stop.** VTank's Run Macro switch works as a pause [std]: so does the Tank's
**Pause** (`/tank pause`, and a meta's `/vt stop`): the macro does nothing, the plugin bar says it
is paused, and **Start** (`/tank start`, a meta's `/vt start`) resumes the same run, its tally,
its place on the route, the monsters it left alone, the corpses still to loot and a Force Buff
under way kept. **Stop** ends the run. `/tank toggle` runs or pauses, as VTank's pause hotkey works
the switch [log 0.3.1.174].

### Fighting

Which monsters it fights, and how, is its **monster list**, as VTank's [std, mlm]: a row per
monster name (the first row, `<DEFAULT>`, for any other) with a priority (-1 leaves it alone;
higher first), whether to attack it (VTank's A), to ring it (R) and to cast streaks at it (S), its
damage type or mode, the weapon or caster to use on it (`auto`: chosen, below) and the shield or
offhand weapon beside a melee weapon (Offhand), the debuffs to put on it first (Imperil, the damage
type's vulnerability, Yield, Fester, Broadside, Gravity Well, Weakening Curse, and the void curses
and damage over time, Festering Curse, Corruption, Destructive Curse and Corrosion: VTank's I, V, Y,
F, B, G, WC, FC, Cp, DC and Cs), and an extra vulnerability (VTank's Ex. Vuln: an element, or
`auto` for the damage type's), and the element of the pet summoned for it (VTank's PetDmg:
`pauto`, `auto`, `none` or an element; below). A row may be an expression over VTank's monster variables [mlm]:
`name`, `typeid`, `species` (its species' name, `Drudge`), `maxhp` (from the monster's appraisal,
asked for when an expression needs it), `range` (metres), `hasshield` (it wields armour),
`setting_<name>` (one of the settings) and `metastate`; `range>5 && species==drudge` matches a drudge
further than five metres off. On the Monsters page a row is added by its name, or from the monster
selected in the game (**The selected**), and its Weapon and Offhand are chosen from the combat items
(below) and the pack's [std].

<a id="AC-EVID-PLUGINS-TANK-THREATS"></a>

Of the monsters of one priority it fights first one in a straight line of sight, before one a
wall, the ground or a closed door stands in front of: a bolt or an arrow would hit that first
(VTank's wall detection [log 1.0.0.0], which chooses another target).
By default (`TargetSelectMethod 4`), among targets of equal priority and visibility Tank prefers a
monster within three meters, then one known to have at most 30% health left.
Before switching, a caster or archer can take another shot at the current target
within attack range if it has at most 25% health and a repeat of the last hit would
finish it. Tank needs an appraised maximum and a hit within four seconds. Critical
hits and drains do not count. Among otherwise tied monsters, one the server says
hit you within six seconds comes first. The
notice must match just one nearby monster by name. Tank skips a creature
whose health has already reached zero even if it is still selected. A visible approach beats a
detour around a wall at equal priority. On patrol, a hidden monster whose walking
route exceeds **Approach range** can wait until it comes closer, attacks, comes
into view or the player locks onto it. Tank checks again after 20 seconds.

If a fight takes Tank beyond **Attack range** of the next point on an automatic
dungeon patrol, it avoids chasing ordinary monsters even farther away. It still
finishes the current approach and fight, answers attacks and engages monsters
within three meters.
A locked target or higher monster priority can also take it off course.

The other choices [adv, log 0.3.0.17] are nearest (1),
least turning (2) and least turning within `TargetSelectAngleRange` then distance beyond it (3).
Use `/tank set TargetSelectMethod 3` for Tank's earlier default. It keeps an eligible
current target among ties. The targeting method only
chooses the target: escapes, keeping clear, rests, healing under pressure, refills before a pull
and backup weapons work the same under every method, each behind its own setting. `TargetLock` [adv, faq] puts the player's selection first within the same
priority and visibility. A creature on another floor, one marked dead or one excluded by a monster
rule cannot keep the lock. Tank requests up to three monster appraisals a second, leaving room
for inventory and loot requests. A caster already in hand stays equipped on startup unless
you name a different weapon. In **Auto**, Tank can take up a spare melee weapon if
the launcher runs dry or the last usable attack spell runs out of components.
It honors the combat list and any explicit weapon choice. Tank goes back to
the launcher when it finds compatible ammo and rechecks spells after a purchase,
a minute or a manual resume.

**Getting to a monster.** A monster further than `AttackDistance`, or behind a wall, is walked to
along the client's own route to it (its `nav.path` capability, the planner its journeys walk): round
walls, through doors, which it opens on the way, and across a dungeon's rooms, a corner a step, so a
monster coming near, or health dropping, is answered at the next step. The route is planned again
when the monster moves three metres from where it stood, and every ten seconds. A monster no route
reaches (walled in, on a ledge) is left alone, as one it cannot hit is, and the next one fought. A
corpse is walked to the same way. Without the capability every walk goes straight at its target.
A melee attack from beyond melee distance is the server's charge straight at the monster, so with
a person (a townsperson, a vendor, a player) standing across that line the Tank walks round them
first, as a charge into them would stop short. A player of another world, whom a charge goes
through, is no one in the way. After a kill it chooses the next monster itself: a
swing still charging when the fallen monster's body goes is dropped, never sent at whatever the
client selects next. When a world repeats swings, Tank waits for the sequence to end
before asking again. It can still switch targets, change power, heal or pause. If the world
goes silent, Tank tries again after four seconds. A long charge can be interrupted by an
urgent heal or a closer threat. With repeating attacks off the server can end each swing with
`ActionCancelled`. Tank continues fighting a living target through those replies. A refusal
or a timeout still counts against it.

With a caster in hand it casts the row's debuffs, then the best attack bolt it knows of the row's
damage type (`auto`: the first type it knows one of; for a character with Void Magic trained and
War Magic not, nether first [faq]), no higher than `MaxSpellLevel`; under `Recharge-Norm-Mana` in a
fight it gets mana back first (Stamina to Mana, a mana potion) rather than casting with too little.

- **Streaks** [std]: a row marked S casts the type's streak in place of the bolt.
- **Arcs** [adv, log 0.3.0.17]: with `UseArcs`, the arc is cast in place of the bolt where it is
  known at the bolt's level, at monsters `ArcRange` away or more (0: at any range).
- **Rings** [std, adv]: a row marked R that attacks casts its type's ring (Searing Disc, Halo of
  Frost, Clouded Soul and the rest, at the best level known) once `MinimumRingTargets` monsters or
  more are within `RingDistance`, and attacks as usual with fewer; one marked R that does not attack
  rings while any monster of a row marked R is within `RingDistance`, and attacks those beyond with
  the usual spell.
- **Damage modes** [faq, log 0.3.1.113, 0.3.1.115] include `drain` (VTank's Drain Auto).
  Tank prefers Drain Health when hurt and finishes a wounded target with Harm. Otherwise
  it can take mana below `Recharge-NoTarg-Mana` or stamina below `Recharge-NoTarg-Stam`.
  After two such transfers it attacks for damage. Two transfers of the same vital without
  a net gain rule out that drain for the rest of the fight. With neither War Magic nor Void
  Magic trained, `auto` uses drains. `harm` casts Harm Other (else Martyr's Hecatomb).
  `fists` faces the monster and
  casts Tusker Fists ahead, its hail going down a straight path. `random` fights each monster with a
  damage type chosen at random, once a monster, of those it knows an attack spell of.
- **Damage over time** [faq, adv]: Corruption, Destructive Curse and Corrosion are cast again only
  once they have run their course (VTank's `DebuffPrecastSeconds` does not apply to them).
- **Breakable turn** [log 1.0.0.0]: with `BreakableTurn` (VTank's option has a name of its own that
  its documentation does not give), before a cast at a monster more than 20° off to the side it
  turns to it, then looks again: a monster now to be fought first (one of higher priority that came
  meanwhile) is fought instead.
- **DoJiggle** [adv]: VTank describes it only as a "secret spell dodge mode"; with it, after each
  cast or shot at a monster out of melee reach the Tank side-steps, left and right in turn, so the
  bolts aimed at where it stood miss. With `DebuffEachFirst` [adv, log 0.3.0.19] at 2 (Priority) it
debuffs every monster of its target's priority in reach before attacking, at 3 (All) every monster
in reach; at 1 (One, the default) the target only. A debuff is cast again `DebuffPrecastSeconds`
before its spell's duration ends [adv] (where the client does not know the duration,
`DebuffRecastSeconds` after it landed). The row's weapon is taken up in peace mode before the
fight (else the `Weapon` setting, else the weapon put away for a spell). Spells are cast in magic
stance: for buffs and its own restoring spells it takes up `CasterWeapon` (else the first caster in
the pack) and enters the stance, and takes its weapon up again for the next fight. With
`SwitchWandsToDebuff` [adv], a monster its row fights with a weapon is debuffed with a caster first,
and the weapon taken up again after: a melee character debuffs, then swings. A melee weapon has the
row's Offhand (else the `Offhand` setting) taken up beside it, a shield or an offhand weapon [std].

**The combat items** [std] are VTank's Items tab, on the Items page: the weapons, casters and
shields `Weapons` names, and the pets `Pets` names, each added from the item selected in the game
(**Add**; a summoning essence goes to the pets), or added never to be buffed (**Add (No Buffs)**,
into `NoBuffItems`); a combat item chosen is switched between buffed and not, or removed. The page
also holds the slots set from the selection (`Weapon`, a bow, `CasterWeapon`, `Ammo`, `Offhand`).

**Choosing the weapon** [main, log 0.3.1.168]: a row whose weapon is `auto` fights with the weapon,
of those `Weapons` names (VTank's Items tab; empty: every weapon in the pack), that strikes with the
row's damage type; of those, a rending weapon of that type first, but on a monster made vulnerable
(a vulnerability of the Tank's on it) a critical-strike, crippling-blow or armor-rending one first.

**Grenades** [main, std, log 1.0.0.0]: a thrown weapon `Consumables` names is a grenade. A fighter
whose row is marked R throws one at its target, where the crowd a ring would be cast for is about,
one of the row's element first, the shield or offhand weapon kept; when VTank throws its grenades
is not published, so this is the plugin's reading.

**Summoning** [std, adv, log 0.3.1.151, 0.3.1.156, 0.3.1.157]: with `SummonPets`, no pet of the
character's out (a creature named for it, "Tester's ..."), and `PetMonsterDensity` monsters or more
that their rows summon for (PetDmg not `none`, priority 0 or more) within the pet range
(`PetRangeMode` 0: `AttackDistance`; 1: `PetCustomRange`, the Combat page's *Custom pet range*), it
uses a summoning device (an essence) of those `Pets` names (VTank's Items tab's pets; empty: any in
the pack) of the character's summoning mastery, its skill enough for it, with charges left. Its
element is the one the row of the highest-priority monster in range asks for: `pauto` (the
default) the element the character fights it with, else the first of the auto list a device has;
`auto` that first; `none` never summons for it; an element only that element.
Tank keeps fighting while an essence is on cooldown. If the server says a pet
is still active out of sight, Tank checks again in five seconds. A failed
device waits half a minute before another try. How VTank refills a device's charges (`PetRefillCount-Idle`,
`PetRefillCount-Normal`) is not published, so it is not carried. `/vt testpet` [cmd] says what it
would summon here now, or why nothing.

With **Auto power and accuracy** and automatic targeting, an archer switches
to full draw after the selected target evades a shot. The adjustment lasts
for that fight. Low stamina and Recklessness still limit the bar. The monitor
shows the accuracy bar as a percentage of full draw.

A melee or missile swing normally goes at `AttackPower` (`TiredAttackPower` when stamina is under
`Recharge-Norm-Stam`). With `AutoAttackPower` [adv, log 0.3.1.0], a melee weapon that both thrusts
and slashes is swung on the side of the thrust mark (a third of the bar) that strikes with the
row's damage type, pierce or slash. With `UseRecklessness` [adv] and Recklessness trained, the
power stays within Recklessness's band of the bar, 20% to 80%. VTank's `/vt setattackbar` [cmd]
sets `AttackPower`; its `/vt equipitemsfor <monster>` [cmd] takes one step toward wielding the
weapon that monster's row names (to peace mode, then the weapon).

It recovers on its own: a monster it cannot reach, or that will not die, is left alone for
`BlacklistMonsterTimeoutSeconds` (longer each time it fails again), after
`BlacklistMonsterAttemptCount` failed attacks, unless it keeps hitting the character from within
reach; a monster on another floor is not run at; stuck on
the route, it first tries a journey around the obstacle. If that fails it can take a short step
back over clear ground it just crossed. After `StuckTries` it skips the waypoint or replans
the dungeon patrol. A **ghost** [adv, cmd], a monster
the client shows that the server no longer has, is left alone until it goes: one whose casts never
begin `GhostMonsterSpellAttemptCount` times running (with `DeleteGhostMonsters`), one whose health
has not changed in `GhostDeleteHPTrackerSeconds` of fighting (with
`DeleteGhostMonstersByHPTracker`), and one the player marks (`/vt deletemonster`). VTank has the
client delete a ghost; a plugin cannot make the client forget an object, so the Tank only leaves it.

### Buffs

With `EnableBuffing` it keeps **buffs** up: VTank's default set (the attributes, a buff for each
trained skill, the protections, the regeneration buffs) or the families `BuffSpells` names, recast
with less than `RebuffTimeRemainingSeconds` left; and with `BuffItems` the item buffs on the weapon
held (Blood Drinker, Swift Killer, Heart Seeker, Defender), the caster held (Spirit Drinker,
Hermetic Link, Defender) and the armour worn (Impenetrability and the banes). Where the weapon buffs
are auras (`Aura of Blood Drinker Self` and the rest, as in the final retail data), they are cast on
the character instead: a weapon's for a character carrying a weapon, a caster's for one carrying a
caster. The buffs that raise the casting skills (the magic masteries, Focus, Willpower) come first.
Each buff is cast at the highest level its buffed skill casts reliably, the spell's difficulty and
`SpellDiffExcessThreshold-Buff` more, and is cast again at a higher level once the skill reaches it.

With `FastCastBuffs` [log 1.0.0.0] (VTank's option, under a name of the plugin's own, as VTank's
documentation gives none) the character moves backward while it casts a buff, which casts it
sooner; VTank's own note is to use it with caution.

What is left out [beg, std, log 0.3.1.132]: a buff `ExcludedBuffs` names (VTank's Buffs tab's
exclusions) is never cast; a scarab `BlacklistedSpellComps` names leaves out every spell of its
level (`Platinum Scarab`: level 7), a lower level cast instead; an item `NoBuffItems` names (VTank's
Items tab's Add (No Buffs)) is never buffed. After a buff, the others are recast
`BuffCastRecast_Seconds` earlier for `BuffCastRecastReset_Seconds` [adv], so buffs running low
together are cast together.

**Buff profiles** [faq]: of the protections and banes, only those `BuffProfile_Prots` and
`BuffProfile_Banes` name are cast: `All` (bludgeon, pierce, slash, acid, lightning, cold and fire),
`None`, `B`, `BPS`, `BPSA`, `ALFC`, or `Custom`, whose letters (B, P, S, A, L, F, C) are then
`BuffProfile-Prots` and `BuffProfile-Banes`, as VTank's FAQ sets them. `AddedBuffs` adds buffs to
the default set, as VTank's Buffs tab adds one for a skill not trained, such as Leadership [std].
The Buffs page lists the buffs the Tank keeps up, each with the spell it is cast with now (the spell
book read when the page opens) and why it is there (the default set, `BuffSpells`, added, an aura,
or left out); a buff named is added (**Also cast**), and one chosen is left out (**Never cast**,
into `ExcludedBuffs`), cast again, or taken off the buffs added.

**Buff items** [std]: a food, potion or gem the `Consumables` name whose spell lasts five minutes
or more (VTank allows no shorter one, as its buffs are recast with five minutes left) is used when
its buff is missing or running out, for a buff the character does not cast itself; which VTank
uses when both would serve is not published, so this is the plugin's reading. The item is
appraised once for its spell.

**Force Buff** [std, cmd] (`/tank forcebuff`, a meta's `/vt forcebuff`, the Buffs page's button)
casts every buff again now, whatever time it has left, each once; a pause holds it and a resume
carries it on where it left off; `/tank cancelforcebuff` ends it. With the macro stopped, it starts a
run for the buffs alone, which stops once they are cast.

An item buff's time runs while the character plays, by the character's age (its seconds played),
not by the clock [log 0.3.0.20]: an item buffed before a logout is not buffed again until it needs
it. It lasts its spell's duration (`ItemBuffMinutes` where the client does not know it).

A buff is done only when its effect shows on its target: the character's enchantments, or the
item's appraised spells. A fizzle, a cast that ends with nothing to show, or any other failure casts
the same spell again as soon as the character can cast (the server's end of the failed cast, once
the character is back in its ready stance), never the next buff. Too little mana runs the mana cycle
(Stamina to Mana, Revitalize) and then casts it again. The five-mana reserve is capped at
the character's maximum. If the server still reports too little mana at full, Tank leaves
the buff for two minutes and carries on. A level the skill no longer casts reliably
drops to the next one down. A refusal casting again cannot mend (the spell not known, a
component missing, a target it cannot take) skips the buff, said once; a cast the client itself
will not send is left two minutes, said. A spell that fails 15 times in a row pauses buffing for a
minute, said, and is then cast again.

With `RandomHelperBuffs` [adv, faq], every `RandomHelperIntervalSeconds` with nothing to fight, it
casts a protection it knows, at random, on a player nearby, at random, remembering nothing of it,
as VTank's author describes the feature. A player of another world is never chosen: no spell
reaches one.

**Buffs from a buffbot.** A character that casts no buffs of its own asks another player's
character for them: a **buffbot** (the [Buffbot](buffbot.md) sample, or a player buffing by hand).
On **Setup → Buffs**, select another player and use **Use selected bot** or
`/tank buffbot set`. Tank saves the bot's name, its position and the spot where
you stood. **Tell it** (`BuffbotRequest`) is the word or phrase it expects,
initially `buffs`. **Rebuff** or `/tank buffbot` goes now. Tank returns to the
part of the hunt it interrupted, traveling through portals or recalls when needed.

**Teach Tank a full set.** When you have all the buffs you want, use **Learn buffs** or `/tank buffbot learn`. This replaces the expected set for this
bot and request with the active buffs the server attributes to that player.
Use it again if the bot changes its spell list. If the server omits the caster
or you start without a full set, you can set **Minimum buffs** to the number of
different spell categories you expect, for example `/tank set BuffbotMinimum 24`.
Zero lets Tank learn during visits. A bot that gives no count and no messages
can leave an incomplete first set, so set a minimum if you know it.
If the bot announces a larger set, Tank remembers the new count after a cast
lands, even if you stop or log out during the visit. A locked list keeps its
own requirements.

**Setup → Buffs → Check buffs** opens a live list of your bot's spells, even
while Tank is stopped. Use `/tank buffbot status` for a summary in chat.
The status export lists the expected spells. **Missing** means the spell is gone.
**Renew** means it has too little time left. **Covered** means another caster
is keeping that spell category active. Both **covered** and **ready** count
toward the total. If the minimum is higher than the number of known spells,
Tank shows how many it still needs to learn. Replays mark retries and waits.

**Require a spell before the first visit.** In **Check buffs**, type the
spell’s exact name or numeric ID, then click **Add required**. For example,
`/tank buffbot require Armor Other VI` requires rank VI or higher in the
Armor family. The character doesn't have to know the spell. Use an ID if
two different buffs share a name. Adding another rank of a required buff
keeps the higher rank. Select a named entry and click **Remove** to drop
it. If the bot casts it again, Auto can learn it again.

**Choose which buffs matter.** Auto uses every learned spell family and
the bot's reported count. If your bot counts extra spells, use **Lock list**
while you have the right set. To skip a spell, select it and click **Make
optional**. Either change switches to Custom. New spells then start as
optional, and the bot's count no longer changes the target. Choose **Require**
to add one back. **Minimum buffs** still applies. For example, with three
required spells and a minimum of five, you need all three and two more.
Optional spells cannot replace a required spell.

If the server applies a buff under your own name or another caster's name,
use **Show active buffs**. Select a timed benefit and click **Require**.
You can build the list this way even if **Learn buffs** found nothing.
If you want every new timed benefit shown, click **Require 20 active**
(the number is how many will be added), or use `/tank buffbot require active`.
Check for short-lived effects like potions first. This keeps any missing requirements,
minimum ranks and optional spells you already chose. It leaves permanent and
harmful effects out. A timed spell still appears if an item covers the same family.

**Keep the current ranks.** With **Show active buffs** on and no row selected,
click **With ranks** or use `/tank buffbot require active ranks`. This adds the
same timed buffs and sets minimum ranks for them and your existing required
spells. Tank uses the strongest timed rank it can identify in each family.
A later import can't lower a requirement or make an optional spell mandatory.

By default a lower rank can cover a family. To change just one, select
that family and click **Require rank 7+** for a rank VII spell, for example.
Tank offers the stronger rank even when a weaker item spell lasts longer.
A lower rank alone then shows **Too weak** and triggers a visit.
**Any rank** accepts any rank of the same spell family again.

Tank remembers the selection for the character, bot and request. You can
adjust it during a long wait after a retry. **Use auto** returns to every
learned spell and clears rank requirements. **Learn buffs** replaces the list and restores Auto.

Tank compares active enchantments with the categories it has learned. A category
covered at the required rank for long enough counts. A different player cannot add new categories
to the set when the server identifies the caster. A partial renewal keeps the
previous set. Tank goes back when a spell disappears or has less than
`BuffbotMinutes` left, capped at half its observed duration on short-buff worlds.
Set this to zero for manual visits. During a vendor trip, Tank checks for buffs
that would run low before the next visit and can renew them on the way home.
If a buff comes due during a long health rest, Tank can finish resting by
the bot once the character is strong enough for the trip and the area is quiet.

Tank can ask within four meters while fighting. It waits until combat ends to walk.
A queue position extends the wait, and a request to come closer moves the character
nearer. A completion message with a known count gives late spells three seconds
to land. With no count, a simple “done” gets the same wait as a silent bot,
`BuffbotQuietSeconds` after the most recent buff, normally 20.
Set this to zero to wait for a completion message or `BuffbotWaitSeconds`.
Each new application restarts that timer, even when gear grants a longer effect
in the same spell family. Removing the gear doesn't count as a new cast.
A gap in client updates counts as one observation. Meeting the minimum alone
doesn't end a quiet wait.

When a spell is still missing, Tank allows late casts and asks once more. With
**Stay for missing buffs** (`WaitForBuffs`) on, an automatic hunt waits by the
bot even if it is absent and checks for late spells, retrying after
`BuffbotRetryMinutes` (10 by default). A different player can fill a known
gap. Starting a hunt after a failed manual visit still waits for required
buffs. Tank respects the remaining retry time before asking again.
Turn this off to keep hunting after a partial visit. A visit that still cannot finish after
**Give up waiting after** (`BuffbotWaitMinutes`, 30 by default) stops the run for good. If the bot is
absent or silent and there is no known requirement, Tank gives up and tries
again later. The status export shows how many buffs are ready, the first
missing or expiring spell, and the time until a retry.

### Vitals

**Vitals** follow VTank's own lists [faq], chosen by the vital and the stance, the first way at
hand used. Health in magic stance: under 15%, Stamina to Health, Mana to Health, heal self, a health
food; then a kit (with `UseKitsInMagicMode`), Stamina to Health, Mana to Health, heal self, a health
food. Health in other stances: under 15%, a health food; then a kit, a health food, Stamina to
Health, heal self. Stamina to Health and Mana to Health are cast only when they give more health
for their mana than a heal by `StaminaToHealthMultiplier` and `ManaToHealthMultiplier` (counting the
restam, or the mana, each costs to get back). Stamina or mana: a kit of that vital, a food or potion
of it, then the spell (Stamina to Mana Self; Revitalize Self for stamina, tried before stamina foods
in magic stance). A health kit is used only when its heal is at least `MinimumHealKitSuccessChance`
likely; of those, the one of the highest bonus. Kits, foods and potions are those `Consumables`
names (empty: any the pack holds); a food's vital is the one its spell restores. The consumables are
VTank's Consumables tab [std], on the Items page: each with its kind and how many the pack holds,
added from the item selected in the game or by name, and removed. With
`RefillWornMana`, a worn item under `RefillWornMana-Item-ManaPercent` of its mana is refilled from a
charged mana stone or charge used on the character (with `ManaChargesWhenOff`, while the macro is
stopped too); looting keeps up to `ManaStoneLootCount` mana stones and drains looted items the
profile does not keep, holding at least `ManaTankMinimumMana`, into empty ones.

**Dispelling** [std, adv, log 0.3.1.153]: with a vulnerability of level 7 or more on the character
(an element's vulnerability or Imperil), `UseDispelItems` uses a dispel item from the pack (a Gem
of Stillness, a dispel potion or gem, a Rune of Dispel, a Black Potion, those `Consumables` allows),
and `CastDispelSelf` casts Eradicate Life Magic Self; a dispel is tried again three seconds later
while the vulnerability stays. VTank's `UseDispelDrum` is listed without a description, so it is
not carried.

With `GoToPeaceModeToUseKits` [adv] the character drops to peace mode before it uses a healing kit.
**The recharge boost** [adv]: once the character has switched to magic stance for a restoring
spell, for `RechargeBoostTimeSeconds` its marks are raised by `RechargeBoostAmount` points of the
vital (never past full), so it goes on recharging while it is in the stance; with
`ClearLevelBoostFlagOnCast` the boost ends at the next spell of another kind (VTank's options say
the boost has the macro "prefer to recharge once it switches to magic mode to recharge"; how far,
and when it ends, is this plugin's reading of their names).

**Wand spells** [faq, log 0.3.1.123]: a caster's own restoring spell (the Casting Stein's Stamina
to Mana, any "X to Y" spell built into a wand) is checked with the character's own spells of its
kind, as VTank's FAQ says, and used before them, as the caster pays its mana: the caster magic
stance takes up is used on the character where it is held (`act.use_on`, the interface's use of an
equipped item), never put in the pack. A caster whose magic needs more Arcane Lore than the
character has (its difficulty, from its appraisal) is passed over, and one whose use gave nothing
back is left two minutes. Not carried: VTank's `RechargeHandlerSet`, whose layout in a settings
profile VTank does not publish.

### Looting

It loots the corpses of its kills within `CorpseApproachRange-Max`, remembered
`CorpseCacheTimeoutMinutes`, and others' as its options say [adv]: with `LootFellowCorpses` those
of its fellows' kills, with `LootAllCorpses` those of anyone else's, each told by its appraisal
(its description names its killer, "Killed by ..."); with `LootOnlyRareCorpses` only a corpse
that generated a rare (its description says so) is looted, its own or another's. Of those near
enough to open where the character stands, first the one it turns least to face, else the nearest
[log 0.3.1.157]. It walks to within
`CorpseApproachRange-Min` and opens it; a corpse that does not open is tried again after
`CorpseOpenTimeoutSeconds`, and after `BlacklistCorpseOpenAttemptCount` tries left for
`BlacklistCorpseOpenTimeoutSeconds` [adv, log 0.3.1.146]. It waits for the corpse's items to stop
coming (`CorpseItemAppearanceTimeoutSeconds` at most) and for their appraisals
(`CorpseItemIDTimeoutSeconds`), then takes what the profile's rules take; an item that will not come is
tried again, `CorpseLootItemMaxAttempts` times. A keep-up-to rule's items are taken until the pack
holds the rule's count. With `ReadUnknownScrolls` [adv, faq], once the corpse is looted it takes and
reads the scrolls the profile does not keep of spells the character does not know and can learn
(its buffed skill in the spell's school within 15 of the spell's difficulty).

**Loot this Container** [log 0.3.1.118] (`/tank lootcontainer`, the Loot page's **Loot the open
container**, or its hotkey) takes from the container open now, a chest or a corpse the player
opened, what the loot profile's rules take, as a corpse the macro loots.

**What a rule takes.** Every rule of the profile takes its item from the corpse, as this plugin
reads VTank's loot actions (how VTank treats Sell, Read and User rules is not in its published
pages): a Keep or Keep # rule's item is kept; a Salvage rule's is salvaged; a Sell rule's is kept to
sell at a vendor (below); a Read rule's is read (used) once the corpse is done; a User rule's is
kept for the player.

**Salvage** [adv, tips, log 0.1.0.4, 0.3.0.11, 0.3.0.10]: what Salvage rules took is salvaged with
the pack's salvaging tool (an Ust) once the corpse is looted and before the next one; an item
tinkered or inscribed is kept, not salvaged, nor anything from a corpse of the character's own
name [log 0.3.0.13, 0.3.1.37]. With `CombineSalvage` [adv] the bags of one material are combined
as the loot profile's salvage ranges say (its `SalvageCombine` block, read by
`profile:salvage_combine()`, the shape the published profiles the Tank ships hold): two bags whose
workmanship (its whole number) falls in one range of the material's own list, else of the
default list, are salvaged together into one, the smallest first, while they fill no more than a
bag of 100. A material with no ranges is not combined (the plugin's reading).

**The pack** [std, adv, log 0.3.1.157]: with `AutoStack` stacks are merged toward the bottom-most
of their kind (the main pack first, then each side pack), so the one partial stack is the
top-most, which the game uses first; items of one name that do not stack, and what is worn, are
left. With `AutoCram` the main pack's items are moved into the side packs that have room. Each
is a step at a time, with nothing to fight.

### Vendors

Open **Setup → Vendor**. A single supply shop can do all three jobs. If the healer won't
buy your loot or only stocks small trade notes, assign different merchants. Stand by each
merchant, select them, then click the matching **Set** button or use these commands.

| Job | Command | What Tank does |
| --- | --- | --- |
| Sell loot | `/tank vendor sell` | Sell items marked **Sell** in your loot profile or this merchant's profile. |
| Supplies | `/tank vendor set` | Refill supplies and follow the shop's Keep rules. |
| Trade notes | `/tank vendor notes` | Buy the requested notes, using the shop's actual price. |

Each assignment saves the merchant and the place you're standing for this character.
You can also give a nearby name, as in `/tank vendor set Sodyla Thurmad the Healer`. To go back to
one merchant, use `/tank vendor clear sell` and `/tank vendor clear notes`. If you never
set a supply shop, a vendor waypoint on the current route can supply it.

For a first run, assign these jobs and open **Setup → Vendor**. Turn on
**New loot only** to protect spare gear already in your pack. The default is off.
With it on, only items Tank took from corpses since login can sell. A recovered
body, a changed stack and anything left over from an earlier login stay in your
pack. Your Sell rules and all other protections still apply.

`basic.utl` has no Sell rules. The bundled `litmus.utl` sells broad categories
including melee weapons and armor. Check **Preview** before sending Tank shopping.
For example, while stopped you can use these commands.

```text
/tank set SellNewLootOnly true
/tank profile litmus.utl
/tank buy 25 Stamina Tincture
/tank set RestockAt 20
/tank notes 250000 40000
/tank vendor status
```

**Preview** opens the trip plan without traveling or trading. It lists each stop,
the items that match Sell rules, protected items, and how many supplies are
missing. **Not new** marks older items. When there is nothing to sell, the plan and
the receipt explain why. Tank checks prices, stock and what the shop accepts at the counter.
Press **Refresh** after changing your pack or settings. `/tank vendor status`
prints a summary in chat. During a trip it shows the current action.

Select a sale item and press **Always keep** to protect every copy of that
name at every shop. This is saved for this character across logins. Select
the protected name and press **Use profile** to remove the exception.
That restores the usual rules and protections. Neither button starts a trade.
Make changes between trips. You can also use `/tank vendor keep Long Sword`,
`/tank vendor keep` to list names, and `/tank vendor release Long Sword`.

**Start trip** (`/tank vendor`) sells first, tops up to 25 tinctures, then buys as many
250,000-pyreal notes as it can while leaving at least 40,000 cash after fees. It never
substitutes another denomination. A short supply order blocks surplus conversion.
If a merchant is missing or unreachable, Tank tries the other supply stops and
keeps surplus cash. A different shop opening ends the shopping part of the trip.
`/tank notes 0` switches conversion off, the default. The cash reserve applies to surplus
conversion only. A trade note explicitly on the buy list remains an ordinary fixed order.
Remove it with a count of zero, for example `/tank buy 0 Trade Note (250,000)`.

**More than one supply shop** is optional. Select the archmage, then pick an
order under **Setup → Vendor** and press **Set shop**. Use **Default** to send
it back to your supply shop. You can also set a shop when adding an item.
For example, with the archmage selected and the bowyer nearby, enter

```text
/tank buy 50 Prismatic Taper @
/tank buy 10 Lead Scarab @
/tank buy 200 Arrow @ Bowyer Bronwin
```

Tank fills both component orders together. Changing a count keeps its shop.
Use `/tank buy 200 Arrow @ default` to restore the supply shop or
`/tank buy 0 Arrow` to remove the order and its assignment. Type `/tank buy`
to see what you have and where Tank will buy more. These shop assignments
stay with this character. Use **Trade notes** for the note shop.

Tank combines consecutive jobs at the same merchant. It uses journeys, including portals
and recalls, to return to the saved locations and then to the place it left. It resumes the
interrupted route leg, or stops after a standalone trip. A due buffbot visit can share that
return journey. To take the same trip whenever the pack fills during looting, set
`/tank set OnFullPack vendor`. If the pack is still full after the trip, Tank stops.
A meta or route chat command can also start a trip.

By default, **Auto refill** visits only shops with low supplies during a hunt. It fills the
other orders at those shops too. You can assign each item its own shop and
leave the default blank. At 20% of a target of 25, it goes when five or fewer remain.
For example, with six Stamina Tinctures and a saved healer, Tank can drink
one between fights if all 60 stamina fit below the idle mark, then refill to 25.
When the pack reaches five and Tank is fit to travel, the trip can interrupt
an idle rest even if the new count arrives after the stamina update.
Zero percent, the default, waits until the item runs out. With the default target
selection, a quiet break between fights is enough to leave even with monsters
beyond **Attack range**. Tank still honors a target lock.
This trip buys only supplies on the list. It skips sales, notes and shop profile purchases.
To sell and buy notes on refills too, turn on **Full trip on refill** in **Setup → Vendor**
or use `/tank set FullRestockTrip true`. This follows the same rules as `/tank vendor`,
including shop profiles, sale rules and the reserve for notes. Both modes can leave for
supplies during a quiet health rest once health and stamina reach their combat marks.
An unfilled order cannot trigger another trip until its count rises above the threshold,
you change the list or shop, or you restart the hunt. Use `/tank set AutoRestock false`
to disable these trips.

An empty launcher or a failed spell can also trigger a refill during combat when
there's no backup attack. Add the exact supply names, for example `/tank buy 200 Arrow`
or `/tank buy 100 Prismatic Taper`. Tank checks the launcher type or the spell's
scarab level and ignores unrelated orders. Both the client's component check and
the server's missing-component reply let Tank try a different spell rank.
If the shop cannot supply what's missing,
Tank pauses there. Check **Activity**, restock, then press **Start** to resume.

**Trade here** (`/tank sell`) runs one trade at the open merchant. A route vendor waypoint
does the same and closes the shop. Tank checks the merchant and the shop's accepted types
and prices. It leaves money, trade notes, worn gear, packs and items on your buy list
alone. Until logout, it also keeps the pieces you wore when Tank started and the gear
Tank switched out during combat or casting. Identically named loot can still sell.
**Always keep** and the names in `Weapon`, `CasterWeapon`, `Ammo`, `Offhand`,
`Weapons`, `Consumables` and `NoBuffItems` protect all copies across logins.
Buying counts items already held [vit]. A merchant's
optional `vendors/<name>.utl` file [mag] can add Sell rules, **Keep #** targets, or
**Keep** for one copy when you have none. Tank uses pyreal shops only.

**Activity** records each shop, items sold and received, and the pyreal balance before
and after. The monitor shows low stock, the active stop and action, and the last shop issue.

### Crafting

**Missile ammunition** (`CraftAmmo`, off by default; the plugin's own). With a bow, crossbow or
atlatl in hand and no ammunition readied, before a shot as well as when it arms, and with nothing
to fight when heads or shafts come into the pack, the Tank makes ammunition from the bundles the
pack holds, then readies the best it carries. Where the world
answers what the pack's items make (Empyrean does), the Tank asks it about its heads and shafts and
takes the best combine it names whose chance is `CraftMinChance` (90%; the plugin's own) or better.
Anywhere else a bundle of heads goes on the shafts of the launcher in hand by their names: "Bundle
of Deadly Fire Arrowheads" on "Bundle of Arrowshafts" for a bow, on "Bundle of Quarrelshafts" for a
crossbow, on "Bundle of Atlatl Dart Shafts" for an atlatl; a wrapped bundle on wrapped shafts,
never on a plain bundle (that is no recipe); infinite heads on either. A bundle makes 100, a wrapped
bundle 1000. The ammunition `Ammo` names finds its heads by the same names, as the game names it:
Broad heads make "Broadhead" ammunition, and some heads make a "Bolt" rather than a "Quarrel". Heads and ammunition are ranked by their names: Prismatic above all, then
Deadly, Greater and plain, an element above none.
- With ammunition carried, better is made only when the pack holds the heads for better and no
  monster is near; in a fight the ammunition carried is readied at once.
- With none carried, the best combine is made even in a fight: a launcher with nothing to shoot
  cannot fight back.
- A combine that made nothing (both bundles gone) is not tried again that run, and the log says
  so; with no ammunition at all, the next heads are tried.
- With `Ammo` naming ammunition, only the heads that make it are used.
- Special ammunition is made and used by VTank's `UseSpecialAmmo` [adv, faq]: 0 none, 1 Raider
  Lightning, 2 the ammunition of the special currencies (Burning Sands, Gear Blade Slashing,
  Olthoi Acid), 3 both.

**Healing kits.** A Plentiful Healing Kit is made in two combines: Treated Hyssop on Treated
Mandrake, then the herbs on Soft Bandages. With nothing in range, the Tank makes one when
`AutoCraftItems` is on, the Consumables list a Plentiful Healing Kit and none is carried (VTank's
"if your character has none" [adv]), and up to `IdleCraftCount_HealthKits` of them [adv]. The game
makes no stamina or mana kits, so their counts have nothing to make.

The pack says how a combine went: what it makes appearing, or its ingredients gone and nothing
made. Each combine is made in peace mode. Nothing is made with the combine's skill untrained
(Fletching, Healing), and the log says so.

**How sure a combine is.** The Tank takes the chance from the first of these that tells it, and
never changes a setting of the player's:

- **The world's answer** (above), on a world that gives one: the combine's own chance, at
  `CraftMinChance` or better.
- **The game's craft success dialog**, when the player has it on: the server asks before each
  combine that can fail, giving the chance, and the Tank answers Yes at `CraftMinChance` or better
  and No below. A combine it said No to is not tried again that run.
- **Otherwise, each tier's least buffed skill:** a tier of ammunition (its heads' words, a wrapped
  bundle apart) is made only when the character's buffed Fletching reaches it, and the healing
  kit's two combines likewise by buffed Healing. The Items page lists every tier with its skill;
  choosing one, the player sets their own (`CraftSkills`, `Deadly Fire = 320, Plentiful Healing
  Kit = 260`) or puts it back to the Tank's. A tier with no skill is not made, and the log says how
  to set one.

The Tank's own skills are where each tier's skill check reaches a 90% chance:

- **The curve:** a skill check succeeds with chance 1 − 1 / (1 + e^(0.03 (skill − difficulty))),
  as the community wiki's [Skill Check](https://loresraat.org/wiki/Skill_Check?oldid=513858) page
  gives it: 50% at the difficulty, and 90% from 74 above it. Retail captures agree: the chances
  the game stated fit it. So each tier's skill is its recipe's difficulty plus 74.
- **The difficulties retail captures show**, the game's own after each combine, for every tier
  they include: plain heads 5 (skill 79), Blunt 10 and wrapped 40, Armor Piercing wrapped 50,
  Greater Blunt and Greater Broad wrapped 170, Deadly Blunt wrapped 180, Deadly Frog Crotch and
  Deadly Armor Piercing wrapped 200, Deadly Acid, Fire and Lightning wrapped 250, Prismatic 250
  and wrapped 275, Greater Deadly 275, Greater Deadly Blunt 275 and wrapped 300, Greater Deadly
  Frog Crotch and Greater Deadly Armor Piercing 300 and wrapped 325, Burning Sands and Olthoi Acid
  wrapped 300, Greater Prismatic 350 and wrapped 375, Deadly Prismatic 375 and wrapped 400. A
  wrapped bundle is its own tier, not the bundle's plus a fixed amount. The healing kit: the herbs
  together 100 (Healing 174), on the bandages 200 (274).
- **The rest**, from the community wiki's fletching recipe table, [Fletching
  Recipes](https://asheron.fandom.com/wiki/Fletching_Recipes?oldid=472220) (its "Skill req."
  column), taking for each tier the hardest of its arrow, quarrel and dart: Frog Crotch 20 (94),
  the elements 60 (134), Greater 120 (194), Deadly 150 (224), Deadly Fire, Frost, Acid and
  Lightning bundles 225 (299), and so on.
- **No skill** is known for a tier neither gives, such as plain wrapped heads or Chorizite: those
  are made only when the world or the dialog tells the chance, or at the skill the player sets.

### Death

With `RecoverCorpse` on, Tank saves where you died, gets fresh buffs if due
and travels back to pick up your gear. If your usual weapon is missing,
Tank can take a spare melee weapon for the trip. It checks for your chosen
style again after getting the weapon back. Tank takes weapons first and
puts your armor back on. Personal gear can use slots reserved from normal looting.
If the pack is full or pickups keep failing, Tank stops with the location
saved. Make room and start again.

With automatic targeting, a ranged hunter can fire at a monster matching
the recent attacker while it stands within six meters of the body on the
same floor. If that kind of monster has already killed you twice and still
guards the body, Tank waits up to three minutes for it to move away. It
checks again on arrival and between pickups. This also applies when the
earlier death left nothing behind. Tank also waits for a group of three
when one is within 12 meters of the body and the others have a clear path
in sight within 18 meters on that floor. Tank also stops short of a visible
group directly in the way, even before the body comes into view.
If you already opened the body
and are still within two meters, Tank can finish collecting your gear
after the group stays at least eight meters back for six quiet seconds.
If the way stays blocked, Tank stops and saves the location for another try.

If you're hurt and out of ways to heal, smart targeting can rest on quiet
ground before crossing the last rooms to a body. It waits for the combat
health mark, leaves at least five minutes of the recovery window and picks
up gear within three meters first. Turn off **Rest when idle** to skip the wait.

With **Fall back from danger** on, automatic targeting also watches the path
ahead after two recent deaths to the same kind of monster. If one is in
sight on the path, Tank can back away or take another branch of a mapped
dungeon. Without another route, Tank waits for the way to clear. This
precaution lasts until the first death is 20 minutes old.

If you die on the way back, Tank goes to the newest body first, then the
earlier one. The locations survive logout. A server notice that you kept all
your items applies only to that death. The main window shows how many bodies
are left. The monitor reports how many are left (`recovering`) and how many
Tank has emptied this run (`recovered`). You can jump to each recovery in a replay.

Three deaths in 20 minutes stop the run. Turn on `StopMacroOnDeath` to stop
at the first death. A return journey that leaves the Training Academy for
good requires `LeaveAcademy`, off by default. Tank gives up on a missing body,
three failed attempts to reach it, or a recovery older than 30 minutes. It
returns to your hunting place or patrol once recovery is done. An ordinary
exit from a mapped dungeon still stops the patrol.

### Doors

With `OpenDoors` [adv] on, Tank opens closed doors within `DoorOpenRange` of the
next leg. It checks height along the route to ignore doors on floors above and
below. After a successful use, it waits up to three seconds for the door to
open. On a walk to a monster or corpse, it opens the doors on the client's route
from the corner before each door. If the door stays shut, Tank leaves the
monster alone for a while.

Tank treats a door that stays shut as locked. Its lock is picked [std, adv, beg] with a lockpick
`Consumables` allows (empty: any in the pack; the one of the highest bonus): the door is looked at
(appraised, from within `DoorIDRange`) for its lock's resistance, and picked when the character's
lockpicking and the pick's bonus beat it by `DoorLockpickDiffExcessThreshold`, three tries at most,
the door used after each. One it cannot pick is left as it is: it says once that a locked door
blocks the way to the waypoint, and walks the leg as before, its stuck recovery finding a way
round or the waypoint being skipped.

### Routes

Inside a dungeon, leave **Hunt at** blank and click **Hunt here**, or type
`/tank hunt here`. Tank starts in your current room, even on a world
without a portal catalog. Getting back after a trip still needs a way in.

If you're already inside Tusker Barracks, `/tank hunt Tusker Barracks` and
`/tank hunt portal Tusker Barracks` both start locally. Tank maps while you
fight and keeps the entrance for the return. If two dungeons share a name, **Hunt** prefers
the one you're in. **Go** still asks you to choose. Use `/tank go Tusker Barracks`
to travel to the drop itself. A hunt targeting a cell
ID such as `/tank hunt 0x5A4801B5` still checks that specific cell.
If the world has no catalog, the client can learn where a portal leads
when you use it. With no known entrance, `/tank patrol start` maps and hunts
the dungeon you are standing in without needing its name.

With smart targeting, Tank can pause a long journey to heal below the combat
health mark and continue from there. During a recall the character is busy,
so Tank waits for the landing before trying to heal. When a vendor or buffbot trip returns
to a mapped dungeon, nearby enemies can end the walk back early. The patrol
takes over from that room and keeps the next waypoint. A hand-edited route
still returns to the saved spot.

From elsewhere, `/tank hunt <place>` uses portals and recalls to get there
when `NavJourneys` is on (the default). A running hunt takes the new
destination on its next step. A route further than
`JourneyToRouteMetres` is traveled to: to the hunting place when there is one (a dungeon's
entrance, which a route's map coordinates cannot name from outside it), else to the route's nearest
waypoint. Three such journeys failing in a row stop the macro. Where only a drop off a ledge leads
on (the client's journeys leave a drop to the player), any of its journeys steps down one no higher
than the body steps down without falling (1.5 m): it walks to the ledge's edge, steps off and makes
the journey again. Run off its route further than `NavFarStopRange` [adv], the macro turns
navigation off.

**A route's waypoints** are carried out as VTank carries them out [std, log 0.3.1.168]. At a jump
waypoint it faces the waypoint's heading and charges the jump for the waypoint's time, holding the
walk key when the waypoint says shift, then leaps (with `nav.jump`). At a Use Portal/NPC waypoint it
uses the portal of that name nearest the waypoint and goes on once the character is through (three
tries, then it goes on without); when what it names is an NPC, it uses the NPC once and goes on. At
an NPC Talk waypoint it uses the NPC again and again until the NPC tells the character something
(twelve uses, five seconds apart, at most). At a checkpoint it waits until the server places the
character there (the server's own word on where it stands runs a little behind the client's),
stepping forward now and then, twenty seconds at most. At a vendor waypoint it opens the vendor and
waits while its wares are open (a minute at most), so a plugin that trades by profile can buy and
sell. A chat waypoint's line is typed, unless it is a VTank command (answered by the macro).

**Following** [std, beg, adv, huds]: a follow route (VTank's, a route file or a meta's embedded
one) follows the character it names, by its object while the client knows it, else the nearest of
its name: the Tank closes to within `NavCloseStopRange` (VTank's "Follow/Nav Min", 2 m at least)
and holds there, between its fights, loots and heals. With `FollowAroundCorners` it walks the
leader's own way, the places the leader passed, round the corners the leader went round (VTank's
"mostly used inside"); without, by the client's own follow (`nav.follow`), which turns as it runs
and keeps the leader's pace rather than stopping to turn ("mostly used outside"). A leader the
client does not see is walked to, or travelled to by a journey when far, where its own Tank on this
machine last said it was (*Fellows*, below). **Follow the selected** on the Route page, or `/tank follow`
(VTank's MiniRemote FC), makes a follow route of the selected character (`/tank follow <name>`, of
the character named); **New route** with `follow` chosen does the same, and with a follow route
**Add point** sets whom it follows to the selection, as VTank's Route tab's Add does. Saved, it is
VTank's follow route file (its kind, then the name and object id). A player of another world is
never followed: their body walks their own world's ground.

A route runs **reversed** [std, cmd, log 0.3.1.153] (`/tank route reverse`, a meta's
`/vt reverseroute`) the other way round without changing the order of its points, so it saves as
it was made; the title of the Route page says so.

**Routes are made in the game** on the window's Route page, as VTank's Route tab makes them:
**New route** starts one of the kind chosen (circular, linear or once); **Add point** puts a point
where the character stands, or, with a portal, a vendor or an NPC selected, a waypoint that uses
it; **Portal/NPC**, **NPC talk** and **Vendor** a waypoint that uses the selected portal or NPC, the
selected NPC until it speaks, or the selected vendor; **Add jump** a jump at the heading the
character faces, with the charge, the walk key and the sidestep chosen (**Jump now** jumps so at
once); **Add pause**, **Add chat**, **Add recall** and **Checkpoint** the other waypoints. The list
of waypoints is the route as it stands: a waypoint chosen there moves **Up** and **Down** or is
removed; **Reverse** runs it the other way. **Record while walking** adds a point each time the
character has gone `RouteRecordMetres` (5 m, set beside it) from the last point it added. **Save**
writes the route as a VTank route file, `routes/<name>.nav` in the data folder, which VTank and any
VTank-format reader take; **Load** reads one of the routes it lists (those in the data folder, and
its own). A route made or changed in the game is the macro's until it is saved or another is
chosen. The `/tank route` commands do the same from the chat bar, and a meta's `/vt` commands do
the same from a meta.

### Quest steps

VTank gives and uses items only through its meta expressions (`actiontrygiveitem`,
`actiontryapplyitem`, `actiontryuseitem` [meta]), which fire and forget. The Tank has quest steps
of its own, typed as VTank types its commands: by a route's chat waypoint, a meta's chat action,
or the player. Typed by a route, a step is finished before the route goes on:

- `/tank give <item> to <person>` walks to the nearest person of that name, along the client's own
  route to them, and hands them the item from the pack; a person still talking takes nothing, so
  it is given again a little later while it stays in the pack, a few times at most.
- `/tank pickup <item>` walks to the nearest of that item lying on the ground and picks it up.
- `/tank useon <item> on <target>` uses an item from the pack on the nearest object of that name
  (a key on a locked door) or on an item the character holds (an oil on a weapon), in peace mode
  as a trade skill wants; a wielded weapon the use remakes, which comes back in the pack, is
  wielded again.
- `/tank go <place>` stops the macro and travels to the place by the client's journey (a place as
  `/tank hunt` takes it): through portals, by recalls, or by a token handed back where a person
  sends the character on (the Training Academy's way out, which the player is asked about first).
  Stop or Pause cancels the journey. Starting another trip or hunt also cancels the previous Go.

A name ending in `*` names whatever begins with the rest (`Training *`: the character's training
weapon, whichever it is). Whether a step was done is the game's word: the item gone from the pack,
in it, the use acknowledged.

### The Training Academy

The Tank ships a profile for the Training Academy, where a new character begins: a VTank meta
for each starting town's Academy, `metas/academy-holtburg.met`, `academy-shoushi.met`,
`academy-yaraq.met` and `academy-sanamar.met` (the town's first Academy, where a new character of
that town is put), its routes embedded, and the loot profile `profiles/academy.utl`, which keeps
the quest's items. Its routes are the walk of a recorded run through the Academy, and it plays
the quest by what the game says, not by where it is: an item come into the pack, a person's
tell, a portal passed. In order, it:

1. talks to the Society Greeter and hands her the Calling Stone;
2. goes through the doors to the Training Master and fights a Sparring Golem for its Academy
   Token, which it hands him (his tell says the combat training is done);
3. takes the Central Courtyard portal;
4. talks to the Academy Foreman and fights the Carpenter Wasps in his woodpile until one leaves a
   wing, which it hands him;
5. talks to the Academy Blacksmith and fights the Thieving Thrungus in the gardens until one
   leaves his Bellows, which it hands him, for the Academy Library Key;
6. unlocks the Library with the key, buys Oil of Rendering from the Academy Researcher (its buy
   list) and uses it on its training weapon, which it makes the Academy's own;
7. goes upstairs to the Senior Guard and through the Outer Courtyard portal;
8. talks to the Sentry, attunes to the life stone, and goes through the Olthoi hive to the
   Adolescent Olthoi's den, fighting only what comes at it on the way, for a Protection Orb;
9. takes the orb back to the Sentry (his gifts say the Academy is done), and goes to the town
   with `/tank go portal Exit to <town>`, by the Academy's exit portal.

A stage that hunts fights what it finds. One that leaves a hunting ground to hand something over
(the token, the wing, the bellows) fights nothing, since what comes back as fast as it falls would
keep it there; the stages after them fight only what comes at the character (a Thieving Thrungus
follows it out of the gardens). Corpses are looted before the next fight (`LootPriorityBoost`),
except in the hive. A character that dies in the courtyard's rooms comes back at the Academy's
start: the meta walks it back through the Central Courtyard portal (a state called, VTank's Call
State, and returned from) and takes the stage up again. A stage that stalls (a gift not taken)
starts again a while later; the meta's state can be set in the window (Meta, State) to start
partway.

```text
/tank meta academy-holtburg.met
/tank start
```

Leaving early instead is a journey too: `/tank go portal Exit to Holtburg` from the Academy's first
rooms, where no portal leaves, hands Jonathan's Academy Exit Token back (the player is asked first:
the Academy cannot be entered again).

### The litmus profile: a fresh character's hunt from Holtburg

`metas/litmus-holtburg.met` hunts the **Holtburg Redoubt** with a character fresh from the
Academy, with buffs from a buffbot, selling its loot in Holtburg, as long as it is left running:

- **The dungeon.** The Holtburg Redoubt's portal stands 450 m north-east of Holtburg's life stone
  and admits characters of levels 1 to 20; inside are eighteen level-8 drudges (Skulkers, Sneakers,
  Prowlers, Slinkers) that a generator brings back.
- **The route** (`routes/holtburg-redoubt.nav`, embedded in the meta) walks the drudges' rooms from
  the entrance down to the deepest level and back (linear).
- **The loot profile** (`profiles/litmus.utl`) keeps pyreals, trade notes, healing kits, food and
  potions, and takes weapons, armor and clothing to sell; jewelry, gems and wands, which its vendor
  does not buy, it leaves.
- **The meta** sets the macro up (a full pack goes to the vendor; the drudges that come back while
  it loots are fought first; dying does not stop it; the corpse is gone back for), sets the vendor
  (Holtburg's Contract Broker, who buys what it takes to sell and sells trade notes: its buy list
  turns the pyreals the sales bring into 250,000 notes, one stack, where coins would fill the pack
  25,000 to a slot), leaves Holtburg's event creature alone (the Pumpkin Buffer, level 42), travels
  to the Redoubt (`/tank hunt portal Holtburg Redoubt`) and hunts; every twenty minutes of hunting
  it goes to the vendor and back.
- **The buffbot** is the player's to set, once, beside it in Holtburg: `/tank buffbot set <name>`.

```text
/tank buffbot set Buffbel
/tank meta litmus-holtburg.met
/tank start
```

### Fellows

**Join a fellowship** with `/tank join Bob Smith`, or select its leader and
use `/tank join`. Stand within 20 m. Tank sends the leader an `xp` tell and can
accept one invitation from that name for 60 seconds. The leader needs to
invite you or run a manager that understands `xp`. Use `/tank join status` to
check the timer and `/tank join cancel` to stop accepting. For a longer wait,
accept the invitation yourself. Tell the leader `remove` to leave their queue.
No fellowship reaches a player of another world, so Tank never asks one.

Turn off **Ignore Fellowship Requests** first. Leave **Automatically Accept
Fellowship Requests** off to restrict automatic acceptance to that leader.
Tank keeps both settings as you chose them. If the world blocks social
actions or the invitation does not name the leader, accept it yourself.
You can always send `/t Bob Smith, xp` directly. The client's `/join`
command is for chat channels.

**Lead a fellowship** with `/tank fellow create Tusker Patrol`. This requests
XP sharing. Use `/tank set AutoFellowManagement true` to take `xp` tells and
`/tank fellow` to check the count, leader and queue. Only current members
can propose a leader or vote. Include the candidate's full name. Only votes
from members still present at the end count.

**Helping** [adv, std, main]: with `DoHelp`, a fellow under a helper mark (`Recharge-Helper-HitP`,
`-Stam`, `-Mana`) and within its distance (`HelperDistanceHitP`, `-Stam`, `-Mana`) is healed (Heal
Other), given stamina (Revitalize Other) or given mana (Mana Boost Other; which spell VTank gives
mana with is not published, so this is the plugin's reading), the lowest first, health before
stamina before mana. The fellows are the fellowship's, by the figures the game keeps of them,
which it keeps current while its fellowship panel is open, as VTank's helper needs [std]; a figure
that has not changed since the Tank helped is waited on twenty seconds at most, and a fellow the
server finds beyond the spell's reach is walked to within five metres and helped again. With
`UseHealersHeart` a Healer's Heart heals instead (one `Weapons` names, when it names any): taken
up, and used on the fellow where it is held, its own heal cast; with `JumpOutWandCasting` the
character jumps as soon as it is used, which sends the heal at once [adv].

**Its own fellow on the machine** [vi2, faq, beg]: VTank's fellows of Virindi Integrator 2 are
groups of characters, kept by VI2's own server; the Tank's are the Tanks in the player's other
clients on this machine that `PeerFellow` gives one name (over the client's bus between them,
`peers.local`; nothing leaves the machine). Once a second each tells the others where its character
is, its vitals and the debuffs it has cast; so, as VI2's fellows do, they heal each other without
the fellowship panel (from the vitals told), do not cast a debuff a fellow has already put on a
monster ("try not to double-vuln"), and fight first a monster one of them has made vulnerable
("prefer to attack monsters that have been vulned first"); and a follower finds a leader it does
not see.

**Running a fellowship** [fel, std, adv, log 0.3.1.34, 0.3.1.39]: with `AutoFellowManagement`, as
the fellowship's leader, it answers tells as VTank's fellow manager does, each line signed
`[VT Fellow Manager] ... -v-`: `xp` (recruits the player: "I will recruit you in a moment. Please
stand close to me."; one further than 20 m is told "You are too far away. I will wait 20 seconds
and give you one more chance." and recruited then if near; with the fellowship full, put in line,
and recruited when a place comes; a player of another world is told "I can only recruit players of
my own world."), `line` (the fellowship's count and who waits), `remove` (out of
line), `leader`, `startvote giveleader <name>` (a vote called in the fellowship's chat, "To vote
either tell me 'vote 1 yes' or 'vote 1 no'. You have 2 minutes.", its total said when it ends, and
the lead handed on when most voted yes), `vote <n> yes|no` and `help` ("Available commands: xp,
line, remove, leader, startvote, vote, help"). At most eight commands are answered in any three
minutes [log 0.3.1.39]. The other answers' words are the plugin's own (VTank's are not published).

### Metas and VTank's commands

**The Meta page** [meta] is VTank's Meta tab: the meta's switch and file, its state set by hand
(VTank's dropdown) and bound to keys (VTank's meta state hotkeys [log 0.3.1.134]: a key typed
beside the state, **Bind the state**; each bound key shown with **Unbind**), and the meta's rules,
those that ran in this stay in the state in red, as VTank lists them (a meta of more than a hundred
a hundred at a time, **Earlier rules** and **Later rules** turning the page). A rule chosen fills the
editor under the list: its state, its condition and its action, each a kind of VTank's (Never,
Always, All, Any, Not, Chat Message, Pack Slots <=, Seconds in State >=, ..., Expression; Set Meta
State, Chat Command, All, Load Embedded Navroute, Call Meta State, ..., Destroy All Views) with
that kind's fields (a monster count's name, count and distance; a route file to embed). A
condition or action that holds others (All, Any, Not; All) lists its parts, and **Edit part**
edits one the same way (**Back** returns). **Save the rule** puts it in place of the rule chosen,
**Add as new** after it, **New rule** starts an empty one; a rule is moved **Up** and **Down** or
removed. Each change is the running meta's at once, its state, variables and views kept and the
rules of its state that ran in this stay (those unchanged) still counted as run, and is saved, the
meta's file in the data folder (`metas/<name>`), as VTank writes a meta. **New meta** makes a meta
of the name typed with no rules, run from then on; **Save as** saves the meta under that name too.
The page also runs an expression and lists the meta's variables.

A **meta** (VTank's `.met`) runs on top of the macro, as VTank's do [meta]: its rules are checked on
its timer and whenever the macro decides what to do, its embedded routes become the macro's route,
"set option" sets a setting for the run (one of VTank's options the Tank has not got is kept for
the run, so "get option" and `vtgetsetting` read it back), its monster-count conditions use the
monster list, and its chat actions' `/vt` commands are answered by the macro. So is
`/tank vt <command>`, typed by the player [cmd]:

| `/vt` command | does |
|---|---|
| `opt set <option> <value>`, `opt get <option>`, `opt list` | sets (for the run), reads or lists the options |
| `opt setinall <option> <value>` | sets it, and in every settings profile in the data folder (its own row of each, the rest of the file kept) |
| `nav load <file>`, `nav save <file>`, `nav clear` | the route |
| `loot load <file>`, `loot save <file>` | the loot profile; saving writes its file under the other name |
| `meta load <file>`, `meta save <file>` | the meta, the one running stopping at once; saving writes its file under the other name |
| `settings load <file>`, `settings save <file>` | a settings profile, read or written (the settings and monster list) |
| `settings loadchar <file>`, `settings savechar <file>` | the same, kept for this character alone (`characters/<name>/` in the data folder) |
| `start`, `stop` | resumes or pauses the macro (the meta runs on) |
| `forcebuff`, `cancelforcebuff` | Force Buff, and its cancel |
| `setmetastate <state>`, `fakedeath` | the meta's state; its Character Death condition, as though the character had died |
| `mexec <expression>`, `echo <text>` | runs an expression with the meta's variables and says its value; prints the text |
| `dumpmetavars`, `listmetafunctions`, `metafunchelp <function>` | the meta's variables; the expression functions this client answers |
| `addnavpt [coordinates]`, `addnavjump …`, `addnavcheckpoint` | waypoints, as the Route page adds them |
| `reverseroute [true or false]`, `reverseroutequery` | runs the route reversed or as made (alone: the other way); says which |
| `jump …`, `tapjump` | a jump now |
| `setattackbar <0 to 1>`, `equipitemsfor <monster>` | the power bar; a step toward the monster's weapon |
| `deletemonster` | the selected monster taken for a ghost |
| `testitem`, `propertydump` | what the loot profile does with the selected item; its properties from its appraisal |
| `testmonster`, `listmonstervariables` | the monster list's row for the selected monster, with its variables; the variables |
| `testspell <id>`, `testpet` | whether the character knows the spell and casts it within the hunting and buffing thresholds; what pet it would summon here now, or why none |
| `dumpspells`, `dumpspecies`, `dumpmats`, `dumpskills` | the game's spells, species and materials and the character's skills, written to `dumps/` in the data folder |
| `log [type] [on or off]` | the log's types switched off and on (`ActiveRule`, `SalvageList`, `SpellCast`, `RuleInfo`, `Timers`, `CastInfo`, `DebuffChoice`, `Loot`, `CharProps`, `Misc`); alone, which are on |
| `refresh` | the window built again |

Any other `/vt` command is said not to be answered.

### Commands and the window

| command | does |
|---|---|
| `/tank`, `/tank setup`, `/tank edit`, `/tank activity` | open the controls, setup, editor or log |
| `/tank start`, `/tank pause`, `/tank stop` | runs (or resumes), pauses or stops the macro |
| `/tank patrol [start]` | map a circular dungeon route and optionally start it |
| `/tank monitor on`, `/tank monitor off` | export status, or stop |
| `/tank toggle` | runs (or resumes) the macro, or pauses it while it runs |
| `/tank forcebuff`, `/tank cancelforcebuff` | Force Buff, and its cancel |
| `/tank status` | the state, the target and the run's tally |
| `/tank log [n]` | the last lines of the current character's Activity log this login |
| `/tank trips [1-30]` | show recent shop visits, buffbot visits and early buff losses across logins |
| `/tank traps [clear]` | check or clear buff loss spots in this dungeon |
| `/tank settings` | every setting and its value, forty lines a frame |
| `/tank set <setting> <value>` | changes a setting (names without case; distances in map units, 1 = 240 m, as VTank's) |
| `/tank route <file>`, `/tank profile <file>` | the route and the loot profile, from its folders |
| `/tank route new [circular, linear, once or follow]` | starts a route made in the game (a follow route of the selected character) |
| `/tank fellow [status]` or `/tank fellow create <name>` | shows the fellowship or creates one with XP sharing |
| `/tank join [leader]` | asks the named or selected leader for an invitation |
| `/tank join status` or `/tank join cancel` | checks or cancels one-time acceptance |
| `/tank follow [name]` | follows the selected character (or the one named), VTank's MiniRemote FC |
| `/tank route add [coordinates]` | a point where the character stands (or at the coordinates), or a waypoint using the selected portal, vendor or NPC |
| `/tank route portal`, `talk`, `vendor` | a waypoint using the selected portal or NPC (once), the selected NPC (until it speaks), or the selected vendor |
| `/tank route jump <heading> <true or false> <ms> [forward, strafeleft or straferight]` | a jump waypoint here: its heading, whether it walks (shift), its charge and its direction |
| `/tank route pause <ms>`, `chat <line>`, `recall <spell id>`, `checkpoint` | the other waypoints, here |
| `/tank route reverse`, `/tank route points`, `/tank route save <name>` | runs the route the other way; lists its waypoints; saves it as `routes/<name>.nav` |
| `/tank jump <heading> <true or false> <ms> [direction]` | one jump now, as VTank's `/vt jump` |
| `/tank hunt here` | Start a hunt in your current dungeon. |
| `/tank hunt <place>` | Hunt at a dungeon or place by name, coordinates (`42.2N 33.8E`), a cell (`0x019E0140`), `portal <name>`, `lifestone` or `marketplace`. A named hunt in your current dungeon starts in your room. |
| `/tank go <place>` | Stop the hunt and travel to the destination. For a dungeon this takes you to its drop. |
| `/tank give <item> to <person>`, `/tank pickup <item>`, `/tank useon <item> on <target>` | the quest steps (above) |
| `/tank monsters`, `/tank monster <field> <value> <name>` | the monster list; sets a row's priority, attack, ring, streak, damage (a type, or `drain`, `harm`, `fists`, `random`), weapon (`auto` to choose), offhand, extra vulnerability (`exvuln`), pet element (`petdmg`) or a debuff (`remove` drops it) |
| `/tank vendor`, `/tank vendor set [name]` | the vendor trip now; the selected vendor (or the nearest in sight of that name) taken for the trip's |
| `/tank buffbot learn` | replace the expected set with this bot’s active buffs |
| `/tank buffbot require <name or ID>` | require this timed buff at its rank or higher for this bot and request |
| `/tank buffbot require active` | add every new timed benefit on you, including server buffs |
| `/tank buffbot require active ranks` | add the same buffs and require the current timed ranks or better |
| `/tank buffbot status` | check each expected spell and its remaining time without visiting |
| `/tank buffbot`, `/tank buffbot set [name]` | the buffbot trip now; the selected player (or the nearest in sight of that name) taken for the buffbot |
| `/tank sell` | sells and buys at the vendor whose wares are open |
| `/tank lootcontainer` | takes from the open container what the loot profile takes |
| `/tank buy <count> <item> [@ shop]`, `/tank buy` | Sets the target count or shows the list. Use `@` for the selected vendor, `@ default` for your usual shop and zero to remove an item. |
| `/tank import <x.usd>`, `/tank export <x.usd>` | reads a VTank settings profile (its settings, monster list, combat items, consumables and buffs) from the data folder, or saves this character's as one |
| `/tank meta <x.met>` | runs a VTank meta with the macro (`none` for none) |
| `/tank vt <command>` | a VTank command as a meta types it (above) |
| `/tank files` | what is in its data folder |

The compact **Tank** window holds the run controls, status, vitals, destination and the
most common switches. The other windows stay closed until you open them.

- **Setup** opens on **Hunt**. Use **Combat** for targeting, melee, spells and pets,
  **Items** for gear and consumables, **Nav** for routes, doors and movement, **Loot**
  for profiles, **Vitals** for recovery and fellowship, **Buffs** for spells and a
  buffbot, and **Vendor** for trade and supplies.
- **Edit** opens the **Monsters**, **Route**, **Meta** and **Settings** pages. Pick a row
  to edit it. **Settings** includes stop conditions, hotkeys, a searchable list of all
  settings, profiles and log filters.
- **Activity** shows the last 100 log entries, tally, current meta and the switch for
  external status. The log includes the reasons for decisions.

Tall pages scroll below the tabs. When page names would be cut off, click the current
page name to open the menu. Distances in the windows are in meters.

What the window shows of the pack (each item's kind and how many the pack holds, the weapons and
offhands a monster row may take, the auras of what it carries) is looked up once the window is
built, a part a frame for a large pack, so with hundreds of items it fills in over a few frames.

**The remote control** [huds, log 0.3.1.142]: with `MiniRemote` (the switch on **Setup → Hunt**) a small bar
stands on the screen, as VTank's Remote Control does: **F** Force Buff, **CF** its cancel, **FC**
follow the selected character, and two switches, **C** following around corners
(`FollowAroundCorners`) and the lock (`TargetLock`), each showing its setting however it was set.
It opens with the Tank's window, or as the player turns the switch on. It needs a host that draws
plugin HUDs (`ui.hud`); the player moves it as any plugin HUD.

**Hotkeys** [log 0.3.0.10, 0.3.1.113, 0.3.1.118, 0.3.1.134, 0.3.1.174]: VTank's run-or-pause
hotkey (`HotkeyRun`), its melee attack heights (`HotkeyHigh`, `HotkeyMid`, `HotkeyLow`), "Loot this
Container" (`HotkeyLootContainer`) and its meta state hotkeys (`MetaStateHotkeys`, set on the Meta
page). Each is a key typed on the Settings page (Ctrl or Alt held, then F1 to F24, A to Z or 0 to
9: `Ctrl+Shift+P`), bound by **Bind the keys**, to the command it runs (`/tank toggle`, `/tank set
DefaultMeleeAttackHeight 1`, `/tank lootcontainer`, `/tank vt setmetastate <state>`); a key a
hotkey cannot take is said and not bound. VTank bound its keys through other plugins' hotkey
systems; which keys it offered beyond these is not published.

Where the host keeps the status board (the capability `status`), the Tank publishes
`running` there, true while the macro runs: the Looter hears it change and waits while it is.

Other plugins in the client reach the Tank by its **services** ([services.md](../../services.md)):
`running` (whether the macro is running, for a plugin that asks, or a host without the board), `tally` (whether it runs,
its state and the run's tally in words, for a plugin that logs the run), `snapshot` (structured run and character status), `get_meta_state`,
`set_meta_state`, `get_setting` and `set_setting`.

The player's own files (routes, loot profiles, settings profiles, metas) go in the plugin's **data
folder** (`plugin-data/network.dereth.tank/` beside the client's settings), looked in before the
plugin's own `routes/` and `profiles/`.

## Settings

The settings carry **VTank's option names and units** [opt, adv], so a VTank settings profile and a
meta's "set option" mean the same thing here. Distances are in map units (240 m, VTank's
"landblocks"); vital marks in percent. Where VTank's documentation gives no default, the Tank's is
its own.

- **VTank's:** `EnableCombat`, `EnableNav`, `EnableLooting`, `EnableBuffing`, `EnableMeta`;
  `AttackDistance`, `AttackMinimumDistance`, `ApproachDistance`, `DefaultMeleeAttackHeight`,
  `TargetLock`, `TargetSelectMethod`, `TargetSelectAngleRange`, `DebuffEachFirst`,
  `DebuffPrecastSeconds`, `AutoAttackPower`, `UseRecklessness`, `RingDistance`,
  `MinimumRingTargets`, `UseArcs`, `ArcRange`, `SwitchWandsToDebuff` (its options page also spells
  it `SwitchWandToDebuff`; both are read), `DoJiggle`, `IdlePeaceMode`,
  `BlacklistMonsterTimeoutSeconds`, `BlacklistMonsterAttemptCount`, `DeleteGhostMonsters`,
  `GhostMonsterSpellAttemptCount`, `DeleteGhostMonstersByHPTracker`, `GhostDeleteHPTrackerSeconds`,
  `StopMacroOnDeath`, `SummonPets`, `PetRangeMode`, `PetCustomRange`, `PetMonsterDensity`;
  `NavCloseStopRange`, `NavFarStopRange`, `NavPriorityBoost`, `FollowAroundCorners`, `OpenDoors`,
  `DoorOpenRange`, `DoorIDRange`, `DoorLockpickDiffExcessThreshold`, `LootPriorityBoost`; `CorpseApproachRange-Max`, `CorpseApproachRange-Min`,
  `CorpseOpenTimeoutSeconds`, `BlacklistCorpseOpenAttemptCount`,
  `BlacklistCorpseOpenTimeoutSeconds`, `CorpseItemAppearanceTimeoutSeconds`,
  `CorpseItemIDTimeoutSeconds`, `CorpseCacheTimeoutMinutes`, `CorpseLootItemMaxAttempts`,
  `ReadUnknownScrolls`, `LootFellowCorpses`, `LootAllCorpses`, `LootOnlyRareCorpses`,
  `CombineSalvage`, `AutoStack`, `AutoCram`; `Recharge-Norm-HitP/Stam/Mana`, `Recharge-NoTarg-HitP/Stam/Mana`,
  `UseKitsInMagicMode`, `GoToPeaceModeToUseKits`, `RechargeBoostTimeSeconds`,
  `RechargeBoostAmount`, `ClearLevelBoostFlagOnCast`, `MinimumHealKitSuccessChance`, `StaminaToHealthMultiplier`,
  `ManaToHealthMultiplier`, `ManaChargesWhenOff`, `RefillWornMana`,
  `RefillWornMana-Item-ManaPercent`, `ManaStoneLootCount`, `ManaTankMinimumMana`,
  `UseDispelItems`, `CastDispelSelf`; `UseSpecialAmmo`, `AutoCraftItems`, `IdleCraftCount_HealthKits`; `DoHelp`, `Recharge-Helper-HitP/Stam/Mana`,
  `HelperDistanceHitP`, `HelperDistanceStam`, `HelperDistanceMana`, `UseHealersHeart`,
  `JumpOutWandCasting`, `AutoFellowManagement`; `Consumables` (its
  Consumables tab, as a list of names); `RebuffTimeRemainingSeconds`, `IdleBuffTopoff`,
  `IdleBuffTopoffTimeSeconds`, `BuffCastRecast_Seconds`, `BuffCastRecastReset_Seconds`,
  `BlacklistedSpellComps`, `BuffProfile_Prots`, `BuffProfile_Banes`, `BuffProfile-Prots`,
  `BuffProfile-Banes`, `RandomHelperBuffs`, `RandomHelperIntervalSeconds`,
  `SpellDiffExcessThreshold-Buff` and `SpellDiffExcessThreshold-Hunt`.
- **VTank's tabs, as settings:** `ExcludedBuffs` (the Buffs tab's exclusions), `AddedBuffs` (the
  buffs it adds), `NoBuffItems`
  (the Items tab's Add (No Buffs)), `Weapons` (the Items tab's weapons an `auto` row chooses from),
  `Pets` (its pets) and `Offhand` (its shields and offhand weapons, for rows that name none).
- **VTank's, under names of the plugin's own** (VTank's documentation does not give theirs):
  `BreakableTurn` and `FastCastBuffs`.
- **The plugin's own:** `PeerFellow` (its own fellow on the machine), `AttackPower`, `TiredAttackPower`, `GiveUpSeconds`, `StuckTries`,
  `NavJourneys`, `LeaveAcademy` (a journey may leave the Training Academy, for good),
  `JourneyToRouteMetres`, `HealSpells`, `UseHealingKits`, `RestWhenIdle`, `SitWhenSafe`,
  `MinFreeSlots`, `OnFullPack` (stop, recall, vendor or keep), `VendorSell`, `SellNewLootOnly`, `VendorBuy`,
  `BuyList` (`Prismatic Taper=50, Bread=5`; a name may hold a comma, as
  `Trade Note (250,000)=4`), `Vendor`, `SellVendor`, `NoteVendor`, `AutoRestock`, `FullRestockTrip`, `RestockAt`,
  `TradeNoteValue`, `NoteReserve`, `StopAfterDeaths`, `LogOutOnGiveUp`, `RecallSpell`,
  `StopAfterMinutes`, `RecoverCorpse` (back to the corpse a death left), `Buffbot`, `BuffbotRequest`,
  `BuffbotMinutes`, `BuffbotMinimum`, `WaitForBuffs`, `BuffbotQuietSeconds`, `BuffbotWaitSeconds`, `BuffbotRetryMinutes`, `BuffbotWaitMinutes` (buffs from a buffbot),
  `StartOnLogin`, `HuntOnLogin`, `AutoPatrol`, `CombatStyle`, `RouteRecordMetres`, `Weapon`, `CasterWeapon`, `Ammo`, `CraftAmmo`, `CraftMinChance`, `CraftSkills`, `Route`, `LootProfile`,
  `Meta`, `BuffSpells`, `BuffItems`, `ItemBuffMinutes`, `MaxSpellLevel`, `DebuffRecastSeconds`,
  `LogOff` (the log's types turned off), `MiniRemote` (the remote control), `HotkeyRun`,
  `HotkeyHigh`, `HotkeyMid`, `HotkeyLow`, `HotkeyLootContainer` and `MetaStateHotkeys` (the
  hotkeys).

Each character keeps its own; `/tank export` writes the ones that differ from the defaults, as
VTank writes its profiles.

**Settings profiles** (`.usd`): VTank's documentation gives the layout of a profile's settings
alone; what its other tables hold is read from the profiles its players published [pmr]. A profile
read gives the Tank:
- its settings (`Settings`), those the Tank has;
- its monster list (`MyMonsters`): each row's priority, attack, ring and streak, its debuffs (the
  void curses too), and its weapon and offhand, items named by their ids. A row's damage type, extra
  vulnerability and pet element are read as their defaults (8, 98 and 101, the numbers every row
  left at its default holds in the published profiles): the numbers of the others are not
  published;
- its consumables (`AssistItems`, kits, potions, foods, charges and stones; `GemFoodItems`, the
  gems, foods and beers that buff);
- its buffs added and left out (`ExtraBuffSpells`, `AntiExtraBuffSpells`), each by its family's
  first-level spell;
- its combat items (`BuffedItems`, VTank's Items tab): each by the item's id, those of this
  character (an id is another character's item in another's profile), never buffed where its
  spell is -1 (Add (No Buffs)).

A profile written holds each of these tables as the published ones do: the consumables by the kinds
they hold (0 a healing kit, 1 a health potion or food, 3 a stamina one, 6 a mana charge, 8 a mana
stone; a buff item with its spell), the buffs by their families' first-level spells the character
knows, a combat item by its id with the item buffs it gets (a weapon's or a caster's, by their
families' first spells) or -1, and the monster rows with columns of the plugin's own
(`DerethDamage`, `DerethWeapon`, `DerethOffhand`, `DerethExVuln`, `DerethPetDamage`) for what
VTank's numbers cannot carry, so a profile the Tank writes reads back the same. Not carried:
`ItemUseSpecifiers`, which no published profile fills.

**Not carried:** the rest of VTank's crafting [adv, log 0.3.0.9]: `IdleCraftCount_StamKits` and
`_ManaKits` (the game makes no such kits), the foods' counts (`IdleCraftCount_HealthFood`,
`_StamFood`, `_ManaFood`), `SplitPeas` and `SpellCompMin-*` (splitting components), and
`ArrowheadFletchDiffExcessThreshold`, which its pages do not describe. Set, they are kept for the
run as any of VTank's options this macro has not got.

## Trying it

Put a route in `routes/` and a loot profile in `profiles/`, log in, and:

```text
/tank route my-dungeon.nav
/tank profile my-loot.utl
/tank set Weapon Long Sword
/tank start
```

Everything it does has no gesture behind it, so each action needs a world that allows its domain
(combat, nav, loot, heal) without one; a world that publishes no policy allows them all. A domain
the world does not allow so waits, and the Tank says once why.

## VTank's documentation

The pages of the virindi.net wiki (`http://www.virindi.net/wiki/index.php/<page>`) the bracketed keys
name:

| key | page |
|---|---|
| std | Virindi_Tank_Standard_Options (the tabs, the monster columns, the route types and buttons) |
| adv | Virindi_Tank_Advanced_Options (each option, described) |
| opt | Options_List (the option names) |
| cmd | Virindi_Tank_Commands |
| meta | Virindi_Tank_Meta_System |
| mlm | Virindi_Tank_Monster_List_Matching |
| faq | Virindi_Plugins_FAQ (its Virindi Tank section) |
| log | Virindi_Tank_Changelog (by version) |
| main | Virindi_Tank (the feature list) |
| beg | BeginnerBundleGuide |
| fel | Virindi_Tank_Fellowship_Commands |
| huds | Virindi_HUDs (the VTank Remote Control: F, CF, FC, C and the lock) |
| vi2 | Virindi_Integrator_2 (its fellows) |
| vit | Virindi_Item_Tool (its buy and sell, and its buy list) |
| tips | VTClassic_Advanced_Tips (salvage rules) |

**[pmr]** is the settings profiles (`.usd`) in the zips of VTank's Public_Meta_Repository page on
the same wiki, whose tables show what a profile holds beyond its settings.

**[mag]** is the sample vendor profiles Mag-Tools publishes (`docs/Mag-Tools/Samples` of
https://github.com/Mag-nus/Mag-Plugins), each named after its vendor, with `S:` rules that sell and
`B:` rules that buy.
