// Phasing on the world half: which phantoms a player's client holds, and for how long
// (docs/network/03-world-behaviour.md section 11, "What a player is shown", "How many" and "Where a
// phantom stands"). As it holds other players: one that leaves its sight stays a while, two that are
// as near as each other never take turns, the one its player selected keeps its place, and one object
// stands for a character to everybody who holds it. How many names a world may bring; what is asked of
// the world, never of a block it has not loaded, nor more than it looks down for in a second; the room
// that holds one that is indoors; and what the log says of whose players came.

namespace Dereth.Network.Harness;

internal static partial class PhaseChecks
{
    /// <summary>The characters whose phantoms `player`'s client holds, by their names, in order.</summary>
    private static List<string> HeldBy(TestWorld w, uint player) =>
        w.World.PhantomsShownTo(player).Select(id => w.World.StandInFor(id)!.ToString().Split('@')[0]).Order(StringComparer.Ordinal).ToList();

    private static uint IdOf(TestWorld w, uint player, string who) =>
        w.World.PhantomsShownTo(player).Single(id => w.World.StandInFor(id)?.ToString() == who);

    /// <summary>The hub hands the world each of `who` with its state, as many to a message as it holds.</summary>
    private static void HandAll(MemoryLink link, IEnumerable<PhaseState> who)
    {
        foreach (var some in who.Chunk(20))
        {
            Hub(link, new PhaseLooks(some.Select(s => Look(s.Who.ToString())).ToList()));
            Hub(link, new PhaseStates(some));
        }
    }

    // ---- out of sight -------------------------------------------------------------------------------

    private static void OutOfSight(Checks c)
    {
        const uint cellar = 0xA9B4_0105;
        void Case(string what, Action<TestWorld, MemoryLink> away, Action<TestWorld, MemoryLink> back)
        {
            var (w, link, clock) = World();
            w.Host.Indoors.Add(cellar);
            Hand(link, "Bob@bravo", 80, 10);
            Step(w, clock);
            var mark = w.Host.Game.Count;
            away(w, link);
            Step(w, clock);
            Step(w, clock, 20.6);
            back(w, link);
            Step(w, clock);
            away(w, link);
            Step(w, clock);
            Step(w, clock, 20.6);
            c.Check(S, HeldBy(w, Ann) is ["Bob"] && w.Host.GameTo(Ann, mark).All(m => m.Opcode is not (PhantomOpcodes.Create or PhantomOpcodes.Delete)),
                $"{what}: its phantom stays on her client, and back within twenty-one seconds it was never gone");
            Step(w, clock, 0.7);
            c.Check(S, HeldBy(w, Ann).Count == 0 && Deletes(w, Ann, mark).Count == 1,
                $"{what}, and stays away: it goes twenty-one seconds after, before her client would let go of it by itself at twenty-five");
        }
        Case("a character goes down into a cellar", (_, link) => Hub(link, new PhaseStates([State("Bob@bravo", 80, 10, cell: cellar)])),
            (_, link) => Hub(link, new PhaseStates([State("Bob@bravo", 80, 10)])));
        Case("Ann goes down into a dungeon", (w, _) => w.Host.Characters[Ann].Place = new PhasePlace(0xA9B4_0101, 1, 1, 1, 0),
            (w, _) => w.Host.Characters[Ann].Place = new PhasePlace(Here, 84, 12, 50, 90));

        // Past the blocks around her nothing is kept.
        void Beyond(string what, Action<TestWorld, MemoryLink> away)
        {
            var (w, link, clock) = World();
            Hand(link, "Bob@bravo", 80, 10);
            Step(w, clock);
            var mark = w.Host.Game.Count;
            away(w, link);
            Step(w, clock);
            c.Check(S, HeldBy(w, Ann).Count == 0 && Deletes(w, Ann, mark).Count == 1, $"{what}: its phantom goes at once");
        }
        Beyond("a character runs past the blocks around Ann's", (_, link) => Hub(link, new PhaseStates([State("Bob@bravo", 80, 10, cell: 0xABB4_0019)])));
        Beyond("Ann runs so far", (w, _) => w.Host.Characters[Ann].Place = new PhasePlace(0xA9B2_0019, 1, 1, 1, 0));

        // Where it can be shown nowhere, it is not waited for.
        var (w2, link2, clock2) = World(before: t => t.Host.Buildings.Add((0xA9B4, 100, 0, 120, 20)));
        Hand(link2, "Bob@bravo", 80, 10);
        Step(w2, clock2);
        var mark2 = w2.Host.Game.Count;
        Hub(link2, new PhaseStates([State("Bob@bravo", 110, 10)]));
        Step(w2, clock2, 0.01);
        c.Check(S, Deletes(w2, Ann, mark2).Count == 1, "one that goes where this world shows it nowhere goes at once");
    }

    // ---- at the operator's number --------------------------------------------------------------------

    private static void NoRoom(Checks c)
    {
        // Each other one stands so many meters east of Ann.
        var (w, link, clock) = World(PhaseConfig.Default with { Most = 1 }, t =>
        {
            t.Host.Buildings.Add((0xA9B4, 0, 0, 40, 40));
            t.Host.Characters[Ann].Place = new PhasePlace(Here, 84, 12, 60, 90);
        });
        void Stands(string who, double east)
        {
            Hub(link, new PhaseStates([State(who, 84 + east, 12, z: 60)]));
            Step(w, clock);
        }
        Hub(link, new PhaseLooks([Look("Bob@bravo"), Look("Dee@bravo"), Look("Hal@bravo")]));
        Stands("Bob@bravo", 10);
        Stands("Dee@bravo", 11);
        var mark = w.Host.Game.Count;
        for (var i = 0; i < 20; i++)
            Stands("Dee@bravo", i % 2 == 0 ? 6 : 14);
        c.Check(S, HeldBy(w, Ann) is ["Bob"] && w.Host.GameTo(Ann, mark).Count == 0, "with room for one, two that pass each other by a few steps never take turns");
        Stands("Dee@bravo", 4);
        c.Check(S, HeldBy(w, Ann) is ["Dee"], "one more than five meters nearer takes the other's place");

        w.World.Selected(Ann, IdOf(w, Ann, "Dee@bravo"));
        mark = w.Host.Game.Count;
        Stands("Dee@bravo", 60);
        Stands("Bob@bravo", 1);
        Step(w, clock, 5);
        c.Check(S, HeldBy(w, Ann) is ["Dee"] && Deletes(w, Ann, mark).Count == 0, "the one its player selected keeps its place, however near another stands");
        w.World.Selected(Ann, Cy);
        Step(w, clock);
        c.Check(S, HeldBy(w, Ann) is ["Bob"], "until she selects something else");
        w.World.Selected(Ann, IdOf(w, Ann, "Bob@bravo"));
        w.World.Selected(Ann, 0);
        Stands("Dee@bravo", -5);
        Stands("Bob@bravo", 30);
        c.Check(S, HeldBy(w, Ann) is ["Dee"], "or nothing");

        Hub(link, new PhaseGone([A("Dee@bravo")]));
        Hub(link, new PhaseStates([State("Hal@bravo", 30, 12, z: 60), State("Bob@bravo", 190, 12, z: 60)]));
        Step(w, clock);
        c.Check(S, HeldBy(w, Ann) is ["Bob"], "one that stands nowhere here takes no place from another, however near");
        w.World.Squelch(Ann, true, 0, "Bob@bravo");
        w.Host.Buildings.Clear();
        Step(w, clock);
        Stands("Hal@bravo", 100);
        c.Check(S, HeldBy(w, Ann) is ["Hal"], "nor does one she squelched");
    }

    // ---- one object for everybody ----------------------------------------------------------------------

    private static void Together(Checks c)
    {
        var (w, link, clock) = World();
        Hub(link, new PhaseLooks([Look("Bob@bravo")]));
        Hub(link, new PhaseHeldMessage([new PhaseHeld(A("Bob@bravo"), [Staff])]));
        Hub(link, new PhaseStates([Bobs(80, 10, heading: 90)]));
        Step(w, clock);
        var bob = IdOf(w, Ann, "Bob@bravo");
        var staff = IdOf(w.Host.GameTo(Ann).Last(m => m.Opcode == PhantomOpcodes.Create).Body);
        Hub(link, new PhaseStates([Bobs(80, 10, Jogging, heading: 90)]));
        Step(w, clock, 0.01);

        var mark = w.Host.Game.Count;
        w.World.Dn(Cy, ["on"]);
        Step(w, clock, 3);
        c.Check(S, Creates(w, Cy, mark) is [var made] && made.Id == bob && Math.Abs(made.Place.X - 86) < 0.01 && made.Motion.Forward == 0x0007
            && w.Host.GameTo(Cy, mark).Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Create, PhantomOpcodes.Create])
            && w.Host.GameTo(Ann, mark).Count == 0,
            "a player who comes to see a phantom that runs is shown the object the others hold, where its character is by now as far as it is known (a second and a half on from its last place), and they are sent nothing for it");
        mark = w.Host.Game.Count;
        Hub(link, new PhaseStates([Bobs(92.05, 10, heading: 90)]));
        Step(w, clock, 0.01);
        c.Check(S, w.Host.GameTo(Ann, mark) is [{ Opcode: PhantomOpcodes.Motion }] && w.Host.GameTo(Cy, mark) is [{ Opcode: PhantomOpcodes.Motion }, var joins]
            && Glide([joins], 92.05, 10, 0),
            "it stops where its run has it for the others, who are sent its motion alone; the one who had it six meters behind is sent its place too");
        mark = w.Host.Game.Count;
        Hub(link, new PhaseStates([Bobs(92.5, 10, heading: 90)]));
        Step(w, clock, 0.01);
        c.Check(S, w.Host.GameTo(Ann, mark) is [_, ..] both && both.Select(m => (m.Opcode, Convert.ToHexString(m.Body)))
                .SequenceEqual(w.Host.GameTo(Cy, mark).Select(m => (m.Opcode, Convert.ToHexString(m.Body)))),
            "and what follows goes to both alike");

        mark = w.Host.Game.Count;
        w.World.Dn(Cy, ["phase", "off"]);
        Hub(link, new PhaseStates([Bobs(92.5, 10, Jogging, heading: 90)]));
        Step(w, clock, 0.01);
        c.Check(S, Deletes(w, Cy, mark).SequenceEqual([staff, bob]) && w.Host.GameTo(Cy, mark).Count == 2
            && w.Host.GameTo(Ann, mark) is [{ Opcode: PhantomOpcodes.Motion }], "one that turns phasing off loses it alone");
        mark = w.Host.Game.Count;
        w.World.Dn(Cy, ["phase", "on"]);
        c.Check(S, Creates(w, Cy, mark) is [var same] && same.Id == bob && w.Host.GameTo(Ann, mark).Count == 0, "and has it back as it was");
        w.Host.Characters[Ann].Online = false;
        w.World.OnLogout(Ann, "Ann");
        w.World.LeftWorld(Ann);
        Step(w, clock);
        c.Check(S, Deletes(w, Cy, mark).Count == 0 && w.World.IsPhantom(bob) && w.World.IsPhantom(staff), "another logs out: it stands for those who stay");
        w.World.Dn(Cy, ["phase", "off"]);
        c.Check(S, !w.World.IsPhantom(bob) && !w.World.IsPhantom(staff) && w.World.PhantomCount == 1,
            "and once nobody holds it, neither its id nor its staff's names anything, though the world still knows of its character");
        w.World.Dn(Cy, ["phase", "on"]);
        Step(w, clock);
        c.Check(S, w.World.IsPhantom(bob) && !w.World.IsPhantom(staff), "shown again, it is under the character's own id, and what it holds under a new one");
    }

    // ---- one character hidden ------------------------------------------------------------------------------

    private static void OneHidden(Checks c)
    {
        var (w, link, clock) = World();
        w.World.Dn(Cy, ["on"]);
        Hub(link, new PhaseWatched([0xA9B4]) { Worlds = ["bravo"] });
        Hand(link, "Bob@bravo", 80, 10);
        Hand(link, "Dee@bravo", 81, 10);
        Step(w, clock);
        w.World.Squelch(Ann, true, 0, "Bob@bravo");
        Step(w, clock);
        c.Check(S, HeldBy(w, Ann) is ["Dee"] && HeldBy(w, Cy) is ["Bob", "Dee"], "a character one player squelches is hidden from that player, and nobody else");
        w.World.Admin(["block", "Dee@bravo"]);
        Step(w, clock);
        c.Check(S, HeldBy(w, Ann).Count == 0 && HeldBy(w, Cy) is ["Bob"], "one the operator blocks from everybody, and the rest of its world from nobody");
        var mark = link.Sent.Count;
        w.Host.Characters[Ann].Place = new PhasePlace(Here, 90, 12, 50, 90);
        Step(w, clock, 1);
        c.Check(S, StatesSince(link, mark).Any(s => s.Who.ToString() == "Ann@alpha") && link.SentPhase().OfType<PhaseView>().All(v => v.Blocked.Count == 0),
            "their world is told of this one's as before: neither works both ways, as the replies say");
        w.World.Squelch(Ann, false, 0, "Bob@bravo");
        w.World.Admin(["unblock", "Dee@bravo"]);
        Hub(link, new PhaseStates([State("Bob@bravo", 80, 10), State("Dee@bravo", 81, 10)]));
        Step(w, clock);
        c.Check(S, HeldBy(w, Ann) is ["Bob", "Dee"], "and undone, both are there again");
    }

    // ---- what is asked of the world ------------------------------------------------------------------------

    private static void Unloaded(Checks c)
    {
        var (w, link, clock) = World(before: t => t.Host.Loaded = [0xA9B4]);
        w.Host.Indoors.Add(0xA9B5_0105);
        w.Host.SeenOutside.Add(0xA9B5_0105);
        Hand(link, "Bob@bravo", 80, 180);
        Hand(link, "Dee@bravo", 80, 10, cell: 0xA9B5_0011);
        Hub(link, new PhaseLooks([Look("Eve@bravo")]));
        Hub(link, new PhaseStates([State("Eve@bravo", 30, 30, cell: 0xA9B5_0105, z: 60)]));
        Step(w, clock);
        c.Check(S, HeldBy(w, Ann) is ["Bob"] && w.Host.AskedUnloaded.Count == 0,
            "one that stands in a block this world has not loaded, outdoors or in, is not shown yet, and nothing there is asked for");
        // Running north, over the block's edge.
        Hub(link, new PhaseStates([Bobs(80, 191, Jogging, heading: 0)]));
        Step(w, clock, 1);
        Hub(link, new PhaseStates([Bobs(80, 191.5, Jogging, heading: 0) with { Age = 1 }]));
        Step(w, clock, 1);
        c.Check(S, HeldBy(w, Ann) is ["Bob"] && w.Host.AskedUnloaded.Count == 0, "nor for one whose run carries it there by now");
        w.Host.Loaded!.Add(0xA9B5);
        Step(w, clock);
        c.Check(S, HeldBy(w, Ann) is ["Bob", "Dee", "Eve"], "once a player has brought the block in, those in it are shown, though their worlds said nothing new");
        w.Host.Loaded!.Remove(0xA9B5);
        w.World.Dn(Cy, ["on"]);
        Step(w, clock);
        c.Check(S, HeldBy(w, Cy) is ["Bob", "Dee", "Eve"] && w.Host.AskedUnloaded.Count == 0, "gone again, another player is shown them where they last were, and nothing there is asked for");
    }

    private static void Rooms(Checks c)
    {
        const uint hall = 0xA9B4_0150, chamber = 0xA9B4_0152, shut = 0xA9B4_0170;
        var (w, link, clock) = World(before: t =>
        {
            t.Host.Indoors.UnionWith([hall, chamber, shut]);
            t.Host.SeenOutside.UnionWith([hall, shut]);
            // The hall is from 60 to 90 meters east, a chamber beyond it, its door west of it; the floor
            // of both is 64.5 meters up, and a point on it is in neither.
            t.Host.Holds = at => at.Cell != hall ? null : at.X < 60 ? 0xA9B4_0001u : at.Z <= 64.5 ? null : at.X < 90 ? hall : chamber;
        });
        PhasePlace? Stands(string who, uint cell, double x, double z = 64.5)
        {
            var mark = w.Host.Game.Count;
            Hub(link, new PhaseLooks([Look(who)]));
            Hub(link, new PhaseStates([State(who, x, 110, cell, z: z)]));
            Step(w, clock);
            return Creates(w, Ann, mark).SingleOrDefault()?.Place;
        }
        c.Check(S, Stands("Una@bravo", hall, 70) is { Cell: hall, X: 70, Z: 64.5 }, "indoors, a character stands at its own place, at its own height");
        c.Check(S, Stands("Dun@bravo", hall, 100) is { Cell: chamber, X: 100, Z: 64.5 }, "in the room of this world that holds it, though its own world names the one beside it");
        c.Check(S, Stands("Tri@bravo", hall, 50, 60.3) is { Cell: 0xA9B4_0015, X: 50, Z: 60 }, "past the door of a room seen from outside, outdoors, on the ground");
        c.Check(S, Stands("Qua@bravo", shut, 70) is null, "and where no room holds it, nowhere");
    }

    private static void LookingDown(Checks c)
    {
        var (w0, link0, clock0) = World();
        HandAll(link0, [State("Icarus@bravo", 80, 10, z: 130)]);
        Step(w0, clock0);
        c.Check(S, Creates(w0, Ann) is [{ Place.Z: 60 }], "one said to stand far up in the air stands on the land");

        var (w, link, clock) = World(PhaseConfig.Default with { Most = 2_000 });
        // Nine meters up, where this world has nothing: each a look down, at whatever cost.
        var crowd = Enumerable.Range(0, 1_100).Select(i => State($"High{Letters(i)}@{(i % 2 == 0 ? "bravo" : "charlie")}", 80 + i * 0.01, 10, z: 69)).ToList();
        HandAll(link, crowd);
        Step(w, clock);
        var made = Creates(w, Ann);
        var up = made.Where(m => Math.Abs(m.Place.Z - 69) < 1e-4).Select(m => m.Name).ToList();
        var down = made.Count(m => Math.Abs(m.Place.Z - 60) < 1e-4);
        c.Check(S, w.Host.Drops.Count == 1_000 && down == 1_000 && up.Count == 100,
            $"however many are said to stand in the air, the world looks down a thousand times for them at once ({w.Host.Drops.Count}: {down} on the land), and shows the rest as high as they say for now ({up.Count})");
        Step(w, clock, 1);
        var mark = w.Host.Game.Count;
        Hub(link, new PhaseStates(crowd.Where(s => up.Contains(s.Who.ToString())).ToList()));
        Step(w, clock, 0.01);
        c.Check(S, Moves(w, Ann, mark).Count(m => m.Opcode == PhantomOpcodes.Position && Math.Abs(ReadPosition(m.Body).Place.Z - 60) < 1e-4) == 100,
            "and a second later, on what this world has there");
        Step(w, clock, 1);
        var drops = w.Host.Drops.Count;
        for (var i = 0; i < 20; i++)
            Step(w, clock, 0.25);
        c.Check(S, w.Host.Drops.Count == drops, "where one stands is worked out once for each state, however often its players look around");

        var (w2, link2, clock2) = World();
        w2.Host.Characters[Ann].Place = new PhasePlace(0xA9C4_0019, 84, 12, 50, 90);
        HandAll(link2, crowd.Take(150));
        Step(w2, clock2);
        Step(w2, clock2);
        c.Check(S, w2.World.PhantomCount == 150 && w2.Host.Drops.Count == 0, "and not at all for one that stands near nobody");

        // Running as fast as a player may on a bridge, its place a second and a half old: 36 meters on by now.
        var (w3, link3, clock3) = World(before: t => t.Host.Surfaces.Add((0xA9B4, 70, 0, 140, 20, 69)));
        HandAll(link3, [State("Swift@bravo", 80, 10, z: 69, heading: 90, motion: PhaseMotion.Standing with { Forward = RunForward, ForwardSpeed = 6 }) with { Age = 1.5 }]);
        Step(w3, clock3);
        c.Check(S, Creates(w3, Ann) is [{ Place: var swift }] && Math.Abs(swift.X - 96) < 1e-3 && Math.Abs(swift.Z - 69) < 1e-3
            && w3.Host.Drops.Count == 1 + NetworkWorld.MostLookAhead && NetworkWorld.MostLookAhead == 8,
            $"one running on a bridge is looked at along its way every two meters, at eight places at most, each a look down of its own: carried sixteen meters on, and the rest waits for its next state ({w3.Host.Drops.Count} looks)");
        // Ten and a half meters, at two apart: six places, never a seventh for the last half meter's sake; and as many as fit sixteen, at no more.
        int LooksFor(double age)
        {
            var (w4, link4, clock4) = World(before: t => t.Host.Surfaces.Add((0xA9B4, 70, 0, 140, 20, 69)));
            HandAll(link4, [State("Swift@bravo", 80, 10, z: 69, heading: 90, motion: PhaseMotion.Standing with { Forward = RunForward, ForwardSpeed = 6 }) with { Age = age }]);
            Step(w4, clock4);
            return w4.Host.Drops.Count - 1;
        }
        c.Check(S, LooksFor(10.5 / 24) == 6 && LooksFor(16.0 / 24) == 8 && LooksFor(16.2 / 24) == 8,
            $"its way looked at every two meters, the last place nearer: 10.5 meters at six places, 16 at eight, and 16.2 at eight ({LooksFor(10.5 / 24)}, {LooksFor(16.0 / 24)}, {LooksFor(16.2 / 24)})");
    }

    // ---- how many names --------------------------------------------------------------------------------------

    private static void NewNames(Checks c)
    {
        var (w, link, clock) = World(PhaseConfig.Default with { Most = 2_000 });
        List<PhaseState> Some(string world, int n) => Enumerable.Range(0, n).Select(i => State($"Named{Letters(i)}@{world}", 80 + i * 0.01, 10)).ToList();
        var many = Some("bravo", 1_010);
        HandAll(link, many);
        Step(w, clock);
        List<string> Logged() => w.Logs.Where(l => l.Contains("new names", StringComparison.Ordinal)).ToList();
        c.Check(S, HeldBy(w, Ann).Count == 1_000, $"a world brings a thousand new names at once, and no more ({HeldBy(w, Ann).Count})");
        c.Check(S, Logged() is ["Warn: bravo brings more new names than this world takes in an hour; some of its players are not shown yet"], "the log says so once: " + string.Join("|", Logged()));
        HandAll(link, Some("charlie", 5));
        w.World.TellByName(Ann, "Bob@bravo", "hello");
        Hub(link, new PhaseSay(A("Bob@bravo"), PhaseSpeech.Say, "hello"));
        Step(w, clock);
        c.Check(S, HeldBy(w, Ann).Count == 1_005 && link.SentMessages().OfType<Tell>().Count() == 1, "which takes nothing from another world's, nor from the tells");
        Step(w, clock, 4);
        var before = HeldBy(w, Ann).Count;
        Step(w, clock, 1.5);
        c.Check(S, before == 1_005 && HeldBy(w, Ann).Count == 1_006, "the rest are tried again every five seconds, a thousand names an hour");
        for (var i = 0; i < 8; i++)
            Step(w, clock, 5.1);
        c.Check(S, Logged().Count == 1, "and the log says no more of it within a minute");
        c.Check(S, w.World.StandInFor(IdOf(w, Ann, "Namedaaa@bravo"))?.ToString() == "Namedaaa@bravo", "each named by its own address");

        // A name the world knows already is no new one.
        var known = many.Take(20).ToList();
        int There() => w.World.PhantomsShownTo(Ann).Select(id => w.World.StandInFor(id)!.ToString()).Intersect(known.Select(s => s.Who.ToString())).Count();
        Hub(link, new PhaseGone(known.Select(s => s.Who).ToList()));
        Step(w, clock);
        var gone = There();
        HandAll(link, known);
        Step(w, clock);
        c.Check(S, gone == 0 && There() == 20, "one the world has named before is shown whatever the pace");
    }

    // ---- stand-in ids kept in memory alone ------------------------------------------------------------------

    private static void StandInsKept(Checks c)
    {
        var (w, link, clock) = World();
        foreach (var (who, x) in new[] { ("Bob@bravo", 80.0), ("Dee@bravo", 81.0), ("Eve@bravo", 82.0) })
            Hand(link, who, x, 10);
        Step(w, clock, 3);
        var (bob, dee, eve) = (IdOf(w, Ann, "Bob@bravo"), IdOf(w, Ann, "Dee@bravo"), IdOf(w, Ann, "Eve@bravo"));
        bool Names(string? store, string who) => store?.Contains(who, StringComparison.Ordinal) == true;
        c.Check(S, w.World.StandInCount == 3 && !Names(w.World.StoreJson(), "@bravo") && !Names(w.Saved, "@bravo"),
            "a phantom's stand-in id is kept in memory alone: the store names none of them");
        w.World.TellById(Ann, bob, "hello");
        w.World.Squelch(Ann, true, dee, "");
        w.World.Squelch(Ann, false, dee, "");
        w.World.RemoveFriend(Ann, eve);
        Step(w, clock, 3);
        var saved = NetworkStore.FromJson(w.Saved!);
        var deeOwn = saved.StandIns.Get(A("Dee@bravo"));
        c.Check(S, saved.StandIns.Who(bob) is null && !Names(w.Saved, "Bob@bravo") && deeOwn is uint own && own != dee && saved.StandIns.Who(dee) is null
            && !Names(w.Saved, "Eve@bravo"),
            "a tell by a phantom's id writes nothing down; a squelch writes its character down under an id of its own, never the phantom's; reaching for one as a friend it is not writes nothing");

        // After a restart.
        var (w2, link2, clock2) = Again(w.Saved!);
        foreach (var (who, x) in new[] { ("Bob@bravo", 80.0), ("Dee@bravo", 81.0), ("Eve@bravo", 82.0), ("Fay@bravo", 83.0) })
            Hand(link2, who, x, 10);
        Step(w2, clock2, 3);
        var (eve2, fay2) = (IdOf(w2, Ann, "Eve@bravo"), IdOf(w2, Ann, "Fay@bravo"));
        c.Check(S, IdOf(w2, Ann, "Dee@bravo") == deeOwn && new[] { eve2, fay2 }.All(i => StandIns.IsStandIn(i) && i != deeOwn),
            "after a restart, one written down keeps its id, and one never written may get another, never one the store names");

        // A world that brings name after name: none is written down, and those nobody named go.
        var (w3, link3, clock3) = World(PhaseConfig.Default with { Most = 400 });
        var churn = Enumerable.Range(0, 400).Select(i => State($"Churn{Letters(i)}@bravo", 70 + i * 0.05, 10)).ToList();
        HandAll(link3, churn);
        Step(w3, clock3);
        var shown = HeldBy(w3, Ann).Count;
        Hub(link3, new PhaseGone(churn.Take(100).Select(s => s.Who).ToList()));
        Hub(link3, new PhaseGone(churn.Skip(100).Take(100).Select(s => s.Who).ToList()));
        Hub(link3, new PhaseGone(churn.Skip(200).Take(100).Select(s => s.Who).ToList()));
        Hub(link3, new PhaseGone(churn.Skip(300).Select(s => s.Who).ToList()));
        Step(w3, clock3, 61);
        var (lately, then) = (w3.World.StandInCount, w3.Saved);
        clock3.Now += NetworkWorld.StandInIdleSecs;
        w3.Pump();
        c.Check(S, shown == 400 && lately == 400 && w3.World.StandInCount == 0 && then is not null && !Names(then, "Churn") && !Names(w3.Saved, "Churn"),
            $"a world that brings name after name leaves none in the store, and those nobody named are forgotten a day after they were last shown ({shown} shown, {lately} kept a minute later, {w3.World.StandInCount} a day later)");
    }

    // ---- a tell or a squelch by a phantom's id ---------------------------------------------------------------

    private static void NamedById(Checks c)
    {
        // Cy on the network, far off: never shown the phantoms Ann is shown.
        var (w, link, clock) = World(before: t => t.Host.Characters[Cy].Place = new PhasePlace(0xA9C4_0019, 84, 12, 50, 90));
        w.World.Dn(Cy, ["on"]);
        foreach (var (who, x) in new[] { ("Bob@bravo", 80.0), ("Dee@bravo", 81.0), ("Eve@bravo", 82.0) })
            Hand(link, who, x, 10);
        Step(w, clock, 3);
        var (bob, dee, eve) = (IdOf(w, Ann, "Bob@bravo"), IdOf(w, Ann, "Dee@bravo"), IdOf(w, Ann, "Eve@bravo"));
        (int Sent, int Shown) Mark() => (link.Sent.Count, w.Host.Shown.Count);
        List<(string Kind, string Text)> Answered((int Sent, int Shown) from) => w.Host.Shown.Skip(from.Shown).Select(s => (s.Kind, s.Text)).ToList();
        int Tells((int Sent, int Shown) from) => link.SentMessages().Skip(from.Sent).OfType<Tell>().Count();
        var mark = Mark();
        w.World.TellById(Cy, bob, "who are you?");
        w.World.Squelch(Cy, true, dee, "");
        w.World.Squelch(Cy, false, dee, "");
        Step(w, clock, 0.01);
        c.Check(S, Tells(mark) == 0 && Answered(mark).SequenceEqual([("not-available", ""), ("system", "Couldn't find player to squelch."), ("system", "Couldn't find player to squelch.")]),
            "a tell or a squelch naming the id of a phantom its player was never shown names nobody: answered as an id that names nobody, and the phantom's character not told");

        mark = Mark();
        w.World.TellById(Ann, dee, "hello");
        Step(w, clock, 0.01);
        c.Check(S, Tells(mark) == 1, "its player shown it, it names its character");
        w.Host.Characters[Ann].Place = new PhasePlace(0xA9C4_0019, 90, 12, 50, 90);
        Step(w, clock);
        mark = Mark();
        w.World.Squelch(Ann, true, eve, "");
        Step(w, clock, 0.01);
        c.Check(S, w.World.PhantomsShownTo(Ann).Count == 0 && Answered(mark).SequenceEqual([("system", "Eve@bravo has been squelched.")]),
            "and still once it left its player's sight, while that player stays in the world");
        w.World.Squelch(Ann, false, eve, "");
        w.Host.Characters[Ann].Online = false;
        w.World.LeftWorld(Ann);
        w.Host.Characters[Ann].Online = true;
        w.World.EnteredWorld(Ann);
        Step(w, clock);
        mark = Mark();
        w.World.TellById(Ann, bob, "again");
        Step(w, clock, 0.01);
        c.Check(S, Tells(mark) == 0 && Answered(mark).SequenceEqual([("not-available", "")]), "but not after it came into the world again, until it is shown it again");
        mark = Mark();
        w.World.TellById(Cy, dee, "and you?");
        Step(w, clock, 0.01);
        c.Check(S, Tells(mark) == 0 && Answered(mark).SequenceEqual([("not-available", "")]),
            "a tell by a phantom's id writes nothing down: it still names nobody to a player never shown it");
    }

    /// <summary>
    /// A name meets a phantom's id (a friend, a squelch): its character gets an id of its own, which tells
    /// nothing of when it was first shown here, and keeps it; the phantom's still names nobody to a player
    /// never shown it.
    /// </summary>
    private static void OwnIds(Checks c)
    {
        var (w, link, clock) = World(before: t => t.Host.Characters[Cy].Place = new PhasePlace(0xA9C4_0019, 84, 12, 50, 90));
        w.World.Dn(Cy, ["on"]);
        Hand(link, "Bob@bravo", 80, 10);
        Step(w, clock);
        var bob = IdOf(w, Ann, "Bob@bravo");
        var mark = w.Host.Shown.Count;
        w.World.AddFriend(Cy, "Bob@bravo");
        var row = w.Host.Shown.Skip(mark).FirstOrDefault(s => s.Kind == "friend");
        c.Check(S, row is { Name: "Bob@bravo" } && row.Id != bob && StandIns.IsStandIn(row.Id) && w.World.StandInFor(row.Id)?.ToString() == "Bob@bravo",
            "a friend added by the address of a character shown here as a phantom: its row bears an id of the character's own, not the phantom's");
        var (sent, shown) = (link.Sent.Count, w.Host.Shown.Count);
        w.World.TellById(Cy, bob, "who?");
        w.World.TellById(Ann, bob, "hello");
        Step(w, clock, 0.01);
        c.Check(S, link.SentMessages().Skip(sent).OfType<Tell>().Count() == 1 && w.Host.Shown.Skip(shown).Count(s => s.Kind == "not-available") == 1,
            "the phantom's id still names nobody to a player never shown it, and its character to one shown it");
        Hub(link, new PhaseGone([A("Bob@bravo")]));
        Step(w, clock);
        Hand(link, "Bob@bravo", 80, 10);
        Step(w, clock);
        Step(w, clock, 3);
        c.Check(S, row is not null && IdOf(w, Ann, "Bob@bravo") == row.Id && NetworkStore.FromJson(w.Saved!).StandIns.Get(A("Bob@bravo")) == row.Id
            && NetworkStore.FromJson(w.Saved!).StandIns.Who(bob) is null,
            "shown again, the phantom bears the character's own id, the one written down, and the phantom's old one never is");
    }

    /// <summary>
    /// Each new stand-in id a friend or a squelch gives is held to the player's own pace, as its tells are:
    /// ten at once, then one every 2 seconds. One whose character has an id written down already is not.
    /// </summary>
    private static void NewIdsPaced(Checks c)
    {
        var (w, link, clock) = World();
        const string tooQuickly = "You are sending to the Dereth Network too quickly. Wait a moment and try again.";
        List<Shown> After(Action what)
        {
            var mark = w.Host.Shown.Count;
            what();
            return w.Host.Shown.Skip(mark).Where(s => s.To == Ann).ToList();
        }
        var added = Enumerable.Range(0, 10).Select(i => After(() => w.World.AddFriend(Ann, $"Pal{Letters(i)}@bravo"))).ToList();
        var eleventh = After(() => w.World.AddFriend(Ann, "Palzzz@bravo"));
        var squelch = After(() => w.World.Squelch(Ann, true, 0, "Pest@bravo"));
        var palId = added[0].First(s => s.Kind == "friend").Id;
        w.World.RemoveFriend(Ann, palId);
        var again = After(() => w.World.AddFriend(Ann, "Palaaa@bravo"));
        clock.Now += 2.1;
        var later = After(() => w.World.AddFriend(Ann, "Palzzz@bravo"));
        c.Check(S, added.All(a => a.Any(s => s.Kind == "friend")) && eleventh is [{ Text: tooQuickly }] && squelch is [{ Text: tooQuickly }],
            "ten friends of new names at once, then one more, or a squelch of a new name, too quickly: not taken, and the player told so");
        c.Check(S, again.Any(s => s.Kind == "friend" && s.Id == palId) && later.Any(s => s.Kind == "friend"),
            "one whose character has an id already is taken at once, under that id; two seconds later another new one is");
    }

    /// <summary>
    /// A phantom on a screen keeps alive an id phasing alone gave it, but not its character's own: that lives
    /// by its names, so that whether it outlives a quiet day tells nothing of whether the character was seen.
    /// </summary>
    private static void NamedIdsLiveByNames(Checks c)
    {
        var (w, link, clock) = World();
        // Bob told Ann something once: his id is his own, written down, which no record names.
        link.Frame(1, new Tell("s1", A("Bob@bravo"), A("Ann@alpha"), "hi", false));
        Step(w, clock);
        Hand(link, "Bob@bravo", 80, 10);
        Hand(link, "Dee@bravo", 81, 10);
        Step(w, clock);
        var (bob, dee) = (IdOf(w, Ann, "Bob@bravo"), IdOf(w, Ann, "Dee@bravo"));
        var told = w.Host.To(Ann).LastOrDefault(s => s.Kind == "tell")?.Id;
        // A day and more, both on Ann's screen all the while.
        for (var i = 0; i < 30; i++)
        {
            Hub(link, new PhaseStates([State("Bob@bravo", 80, 10), State("Dee@bravo", 81, 10)]));
            Step(w, clock, 3_000);
        }
        c.Check(S, told == bob && w.World.PhantomsShownTo(Ann).Count == 2 && w.World.StandInFor(dee)?.ToString() == "Dee@bravo" && w.World.StandInFor(bob) is null,
            "a day on a screen keeps alive the id phasing gave a phantom, and not the one its character was given by a tell, which is forgotten as it would be unseen");
        c.Check(S, w.World.StandInUsesKnown, "and nothing is kept of when an id forgotten was last used");

        // The body still bears it: a tell or a squelch by it, from the player whose client holds it, is to its character.
        var (sent, shown) = (link.Sent.Count, w.Host.Shown.Count);
        w.World.TellById(Ann, bob, "you there?");
        w.World.TellById(Cy, bob, "you there?");
        w.World.Squelch(Ann, true, bob, "");
        Step(w, clock, 0.01);
        c.Check(S, link.SentMessages().Skip(sent).OfType<Tell>().SingleOrDefault() is { } tell && tell.To.ToString() == "Bob@bravo"
            && w.Host.Shown.Skip(shown).Select(s => s.Text).Contains("Bob@bravo has been squelched.")
            && w.Host.Shown.Skip(shown).Where(s => s.Kind == "not-available").Select(s => s.To).SequenceEqual([Cy]),
            "a tell or a squelch by the id a phantom on its player's client bears reaches its character, whatever the table has forgotten; from another, it names nobody");
    }

    /// <summary>A client asks to be sent again a phantom it holds: created again for it alone, with what it holds, and no delete first.</summary>
    private static void SentAgain(Checks c)
    {
        var (w, link, clock) = World();
        Hand(link, "Bob@bravo", 80, 10);
        Hub(link, new PhaseHeldMessage([new PhaseHeld(A("Bob@bravo"), [Staff])]));
        Step(w, clock);
        var bob = IdOf(w, Ann, "Bob@bravo");
        var staff = w.Host.GameTo(Ann).Where(g => g.Opcode == PhantomOpcodes.Create).Select(g => IdOf(g.Body)).Single(i => StandIns.IsHeld(i));
        List<(uint Opcode, byte[] Body)> Asked(uint player, uint id)
        {
            var mark = w.Host.Game.Count;
            var taken = w.World.Resend(player, id);
            return taken ? w.Host.Game.Skip(mark).Select(g => (g.Opcode, g.Body)).ToList() : [];
        }
        var again = Asked(Ann, bob);
        var others = w.Host.Game.Count;
        c.Check(S, again.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Create, PhantomOpcodes.Create]) && IdOf(again[0].Body) == bob && IdOf(again[1].Body) == staff
            && w.Host.Game.Skip(others).All(g => g.To == Ann),
            "a client that asks to be sent again a phantom it holds is sent its create and what it holds, and no delete");
        clock.Now += NetworkWorld.ResendEverySecs;
        c.Check(S, Asked(Ann, staff).Select(m => IdOf(m.Body)).SequenceEqual([bob, staff]), "and so when it asks for what the phantom holds");
        var soon = (Asked(Ann, bob).Count, Asked(Ann, staff).Count);
        clock.Now += NetworkWorld.ResendEverySecs - 0.1;
        var still = Asked(Ann, bob).Count;
        clock.Now += 0.2;
        c.Check(S, soon == (0, 0) && still == 0 && Asked(Ann, bob).Count == 2,
            "asked again at once, or within five seconds, nothing; five seconds after the last it is sent again");
        var mark = w.Host.Game.Count;
        c.Check(S, !w.World.Resend(Cy, bob) && w.Host.Game.Count == mark, "a client that does not hold it is sent nothing: the world answers it as for an id it has no object for");
    }

    /// <summary>Every stand-in id given: the log says so at most once a minute, naming nobody.</summary>
    private static void UsedUp(Checks c)
    {
        var clock = new Clock();
        var store = new NetworkStore { StandIns = StandIns.StartingAt(StandIns.Last + 1) };
        var w = TestWorld.Make("alpha", new MemoryLink(), () => clock.Now, store: store, phasing: PhaseConfig.Default);
        var link = (MemoryLink)w.Link;
        w.Host.Add(Ann, "Ann");
        link.Up(1);
        w.Pump();
        link.Frame(1, new Welcome(Wire.Protocol, "alpha", "hub test", [new WorldInfo("bravo", "BRAVO", true)], [Wire.GlobalRoom], Limits.Default));
        w.World.Dn(Ann, ["on"]);
        Step(w, clock);
        foreach (var (who, x) in new[] { ("Bob@bravo", 80.0), ("Dee@bravo", 81.0), ("Eve@bravo", 82.0) })
            Hand(link, who, x, 10);
        List<string> Said() => w.Logs.Where(l => l.Contains("stand-in id", StringComparison.Ordinal)).ToList();
        for (var i = 0; i < 40; i++)
            Step(w, clock, 1);
        var first = Said();
        for (var i = 0; i < 25; i++)
            Step(w, clock, 1);
        c.Check(S, w.World.PhantomsShownTo(Ann).Count == 0
            && first is ["Warn: every stand-in id has been given; nobody new of other worlds is shown or heard"] && Said().Count == 2,
            $"every id given: nobody new is shown, and the log says so once a minute at most, naming nobody ({first.Count} lines in 40 seconds, {Said().Count} in 65)");
    }

    /// <summary>What a player was shown this session is kept to so many ids: past them, the oldest name nobody to it.</summary>
    private static void ShownBounded(Checks c)
    {
        var (w, link, clock) = World(PhaseConfig.Default with { Most = 1_000 });
        var (first, last, stays) = (0u, 0u, 0u);
        var batches = NetworkWorld.MostShownThisSession / 1_000 + 1;
        for (var batch = 0; batch < batches; batch++)
        {
            var crowd = Enumerable.Range(0, 1_000).Select(i => State($"B{Letters(batch)}{Letters(i)}@bravo", 70 + i * 0.01, 10)).ToList();
            HandAll(link, crowd);
            Step(w, clock);
            if (batch == 0)
                first = IdOf(w, Ann, crowd[0].Who.ToString());
            last = IdOf(w, Ann, crowd[^1].Who.ToString());
            if (batch == batches - 1)
                break;
            // The last of the batch before the last stays, nearest Ann and held by her client throughout.
            var staying = batch == batches - 2 ? crowd[^1] : null;
            if (staying is not null)
                stays = last;
            for (var k = 0; k < 10; k++)
                Hub(link, new PhaseGone(crowd.Skip(k * 100).Take(100).Where(s => s != staying).Select(s => s.Who).ToList()));
            if (staying is not null)
                Hub(link, new PhaseStates([staying]));
            // A world brings a thousand new names an hour.
            Step(w, clock, 3_600.5);
        }
        var (mark, shown) = (link.Sent.Count, w.Host.Shown.Count);
        foreach (var id in new[] { first, last, stays })
            w.World.TellById(Ann, id, "still there?");
        Step(w, clock, 0.01);
        c.Check(S, w.World.PhantomsShownTo(Ann).Contains(stays) && link.SentMessages().Skip(mark).OfType<Tell>().Count() == 2
            && w.Host.Shown.Skip(shown).Count(s => s.Kind == "not-available") == 1,
            $"a player shown {batches * 1_000} players of other worlds this session: past {NetworkWorld.MostShownThisSession}, those it was shown first name nobody to it, and those since, and one its client holds throughout, still do");
    }

    // ---- what the log says ---------------------------------------------------------------------------------

    private static void WhoCame(Checks c)
    {
        var (w, link, clock) = World();
        List<string> Said() => w.Logs.Where(l => l.Contains("where this world's do now", StringComparison.Ordinal)).ToList();
        void For(double secs)
        {
            for (var t = 0.0; t < secs; t += 5)
                Step(w, clock, 5.1);
        }
        Hub(link, new PhaseWatched([0xA9B4]) { Worlds = ["bravo", "charlie"] });
        For(10);
        c.Check(S, Said().Count == 0, "nobody of another world here: the log says nothing of it");
        Hand(link, "Bob@bravo", 80, 10);
        For(5);
        c.Check(S, Said() is ["Info: players of bravo stand where this world's do now"], "the first player of a world comes: the log names the world");
        Hand(link, "Dee@bravo", 81, 10);
        Hub(link, new PhaseGone([A("Bob@bravo")]));
        For(5);
        Hub(link, new PhaseGone([A("Dee@bravo")]));
        For(40);
        Hand(link, "Bob@bravo", 80, 10);
        For(5);
        c.Check(S, Said().Count == 1, "as they come and go, nothing");
        Hub(link, new PhaseGone([A("Bob@bravo")]));
        For(65);
        c.Check(S, Said()[1..] is ["Info: no player of bravo stands where this world's do now"], "none for a minute: that none is");

        // The worlds this one phases with, as another's operator turns it off and on over and over.
        List<string> With() => w.Logs.Where(l => l.Contains("phasing with", StringComparison.Ordinal)).ToList();
        c.Check(S, With() is ["Info: phasing with bravo, charlie"], "the log names the worlds this one phases with");
        for (var i = 0; i < 25; i++)
        {
            Hub(link, new PhaseWatched([0xA9B4]) { Worlds = i % 2 == 0 ? ["bravo"] : ["bravo", "charlie"] });
            Step(w, clock, 2);
        }
        c.Check(S, With() is [_, "Info: phasing with bravo"], "when they change, once a minute at most: " + string.Join("; ", With()));
        Hub(link, new PhaseWatched([0xA9B4]) { Worlds = [] });
        Step(w, clock);
        c.Check(S, With().Count == 2, "a change sooner");
        For(15);
        c.Check(S, With()[2..] is ["Info: phasing with no other world now"], "is said when the minute is up, as it is by then");
        c.Check(S, !w.Logs.Any(l => l.Contains("Bob", StringComparison.OrdinalIgnoreCase) || l.Contains("Dee", StringComparison.Ordinal) || l.Contains("a9b4", StringComparison.OrdinalIgnoreCase)),
            "never who, nor where");
    }
}
