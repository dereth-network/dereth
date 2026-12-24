// Phasing on the world half: how a phantom moves. Where the players shown it have it is the last
// place it was sent them, carried on by the motion it was sent; a new place is measured from there:
// the stay, glide, walk or place table for a phantom standing; a moving phantom's late or stray
// places, and those it is sent before its clients would slow it; how far along its way a place is
// carried on; a stop, and the moment after it, never walked; a walk that arrives by the distance
// between points and is ended, when nothing else ended it, by its motion and a glide; a jump's takeoff,
// its flight and its landing. And what a world publishes: a state's place where its client last said it
// stands, a jump from where it left the ground, a landing where its client says it stands again (else
// where its leap brought it), and the motions the world plays for a character (a cast's windups and its
// gesture).

namespace Dereth.Network.Harness;

internal static partial class PhaseChecks
{
    private const uint Magic = 0x8000_0049;
    private const uint MagicHeal = 0x4000_0031;
    private const uint MagicPowerUp01 = 0x1000_006F;

    /// <summary>Running at speed 1: four meters a second.</summary>
    private static readonly PhaseMotion Jogging = PhaseMotion.Standing with { Forward = RunForward };

    /// <summary>A meter north-east, on each axis.</summary>
    private static readonly double Ne = Math.Sqrt(0.5);

    /// <summary>A `Item_SetState` body: the id, and whether its state has it fall or stay where it is put.</summary>
    private static (uint Id, bool Falls, bool Exact) ReadSetState(byte[] b) =>
        (BitConverter.ToUInt32(b, 0), BitConverter.ToUInt32(b, 4) == Falls, b.Length == 12 && BitConverter.ToUInt32(b, 4) is Falls or Stays);

    /// <summary>
    /// Bob of bravo shown to Ann standing at (80, 10) facing `heading`, in a world `before` has made;
    /// and a probe: `wait` seconds on, a state of Bob's, and what Ann is sent for it.
    /// </summary>
    private static (TestWorld W, MemoryLink Link, Clock Clock, uint Bob, Func<PhaseState, double, List<(uint Opcode, byte[] Body)>> On)
        Bob(double heading = 45, Action<TestWorld>? before = null)
    {
        var (w, link, clock) = World(before: before);
        Hub(link, new PhaseLooks([Look("Bob@bravo")]));
        Hub(link, new PhaseStates([State("Bob@bravo", 80, 10, heading: heading)]));
        Step(w, clock);
        var bob = w.World.PhantomsShownTo(Ann).Single();
        List<(uint Opcode, byte[] Body)> On(PhaseState s, double wait)
        {
            Step(w, clock, wait);
            var at = w.Host.Game.Count;
            Hub(link, new PhaseStates([s]));
            Step(w, clock, 0.001);
            return Moves(w, Ann, at);
        }
        return (w, link, clock, bob, On);
    }

    private static PhaseState Bobs(double x, double y, PhaseMotion? motion = null, double heading = 45, double z = 999,
        IReadOnlyList<PhaseAction>? actions = null) =>
        State("Bob@bravo", x, y, motion: motion, heading: heading, z: z, actions: actions);

    private static bool Glide(List<(uint Opcode, byte[] Body)> m, double x, double y, ushort teleport) =>
        m is [{ Opcode: PhantomOpcodes.Position } g] && ReadPosition(g.Body) is { Exact: true } p && Math.Abs(p.Place.X - x) < 1e-3
        && Math.Abs(p.Place.Y - y) < 1e-3 && TeleportOf(g.Body) == teleport;

    // ---- standing: stay, glide, walk or place, by how far and which way ---------------------------------

    private static void Steps(Checks c)
    {
        void Case(string what, PhaseState s, Func<List<(uint Opcode, byte[] Body)>, bool> ok, Action<TestWorld>? before = null)
        {
            var (_, _, _, _, on) = Bob(before: before);
            c.Check(S, ok(on(s, 3)), what);
        }
        Case("standing, a few centimeters from where the players have it: nothing", Bobs(80.02, 10), m => m.Count == 0);
        Case("standing, half a meter: a position on the ground, which the client glides it to", Bobs(80.5, 10),
            m => Glide(m, 80.5, 10, 0) && (BitConverter.ToUInt32(m[0].Body, 4) & 0x04) != 0);
        Case("standing, a turn where it stands: its new heading", Bobs(80, 10, heading: 90),
            m => m is [{ Opcode: PhantomOpcodes.Position } t] && Math.Abs(ReadPosition(t.Body).Place.Heading - 90) < 0.01);
        Case("standing, half a degree turned: nothing", Bobs(80, 10, heading: 45.5), m => m.Count == 0);
        Case("standing, three quarters of a degree turned: its new heading", Bobs(80, 10, heading: 45.75),
            m => m is [{ Opcode: PhantomOpcodes.Position } t] && Math.Abs(ReadPosition(t.Body).Place.Heading - 45.75) < 0.01);
        Case("standing and settled, five meters ahead: the game's own walk there, arriving within 0.3 meters by the distance between points, given up five meters past it, ending facing its way",
            Bobs(80 + 5 * Ne, 10 + 5 * Ne),
            m => m is [{ Opcode: PhantomOpcodes.Motion } wk] && MovementType(wk.Body) == 7 && ReadWalk(wk.Body) is
            {
                Exact: true, Type: 7, Style: 0x003D, Flags: 0x1EA4D, Threshold: 15, Speed: 1, RunRate: 1,
            } wt && Math.Abs(wt.ToObject - 0.3) < 1e-6 && Math.Abs(wt.Fail - 10) < 1e-3 && Math.Abs(wt.X - (80 + 5 * Ne)) < 1e-3
                && Math.Abs(wt.Heading - 45) < 0.01 && Math.Abs(wt.Z - 60) < 1e-4 && (wt.Flags & 0x400) == 0);
        Case("five meters behind it: put there at once, under a new teleport stamp", Bobs(80 - 5 * Ne, 10 - 5 * Ne),
            m => Glide(m, 80 - 5 * Ne, 10 - 5 * Ne, 1));
        Case("eleven meters ahead: put there at once", Bobs(80 + 11 * Ne, 10 + 11 * Ne), m => Glide(m, 80 + 11 * Ne, 10 + 11 * Ne, 1));
        Case("half a meter onto a ledge half a meter up, which a body steps onto: a glide", Bobs(80.5, 10, z: 60.5),
            m => Glide(m, 80.5, 10, 0), t => t.Host.Surfaces.Add((0xA9B4, 80.3, 9, 81, 11, 60.5)));
        Case("half a meter onto a roof two meters up, which no body steps onto: put there at once", Bobs(80.5, 10, z: 62),
            m => Glide(m, 80.5, 10, 1), t => t.Host.Surfaces.Add((0xA9B4, 80.3, 9, 81, 11, 62)));
        Case("five meters up a slope a body walks, two meters higher: walked there", Bobs(85, 10, heading: 90),
            m => m is [{ Opcode: PhantomOpcodes.Motion } wk] && MovementType(wk.Body) == 7,
            t => t.Host.Ground = (_, x, _) => 60 + Math.Max(0, x - 80) * 0.4);

        // Indoors: walked a few meters, put farther than five.
        void Indoors(string what, double y, byte? type)
        {
            var (w, link, clock) = World(before: t =>
            {
                t.Host.Indoors.Add(0xA9B4_0105);
                t.Host.SeenOutside.Add(0xA9B4_0105);
            });
            Hub(link, new PhaseLooks([Look("Eve@bravo")]));
            Hub(link, new PhaseStates([State("Eve@bravo", 40, 30, cell: 0xA9B4_0105, z: 64.5, heading: 0)]));
            Step(w, clock, 3);
            var at = w.Host.Game.Count;
            Hub(link, new PhaseStates([State("Eve@bravo", 40, y, cell: 0xA9B4_0105, z: 64.5, heading: 0)]));
            Step(w, clock, 0.01);
            var m = Moves(w, Ann, at);
            c.Check(S, type is null ? m is [{ Opcode: PhantomOpcodes.Position } p] && TeleportOf(p.Body) == 1
                : m is [{ Opcode: PhantomOpcodes.Motion } wk] && MovementType(wk.Body) == type, what);
        }
        Indoors("indoors, three meters ahead: walked there", 33, 7);
        Indoors("indoors, seven meters ahead: put there at once", 37, null);

        // How fast a walk goes.
        var (_, _, _, _, on) = Bob();
        c.Check(S, on(Bobs(80 + 8 * Ne, 10 + 8 * Ne), 1) is [{ Opcode: PhantomOpcodes.Motion } rn] && ReadWalk(rn.Body) is { Flags: 0x1EA4E } rw
            && Math.Abs(rw.RunRate - 2.0) < 0.05 && Math.Abs(rw.Fail - 13) < 1e-3,
            "standing and settled, eight meters ahead a second after its last state: run there, at the run rate that keeps up");
        var (_, _, _, _, on2) = Bob();
        on2(Bobs(80, 10, Running), 3);
        on2(Bobs(80, 10), 0.01);
        c.Check(S, on2(Bobs(80 + 9.6 * Ne, 10 + 9.6 * Ne), 2.5) is [{ Opcode: PhantomOpcodes.Motion } kn] && ReadWalk(kn.Body) is { Flags: 0x1EA4E } kw
            && Math.Abs(kw.RunRate - 2.9) < 1e-4, "and at its character's own run rate, when it last ran");
    }

    // ---- moving: a late place never pulls it back --------------------------------------------------------

    private static void Moving(Checks c)
    {
        var (_, _, _, _, on) = Bob(heading: 90);
        c.Check(S, on(Bobs(80, 10, Jogging, heading: 90), 3) is [{ Opcode: PhantomOpcodes.Motion } mo] && ReadMotion(mo.Body).Motion.Forward == 0x0007,
            "starting to run where it stands: its motion, and nothing of its place");
        c.Check(S, on(Bobs(81.5, 10, Jogging, heading: 90), 1).Count == 0,
            "a second on, a place two and a half meters behind where its running has it, which reached the world a little late: nothing, never a pull back");
        c.Check(S, Glide(on(Bobs(85.2, 11.5, Jogging, heading: 90), 0.3), 85.2, 11.5, 0),
            "a place a meter and a half off the way it runs: a glide");
        c.Check(S, Glide(on(Bobs(91, 11.5, Jogging, heading: 90), 0.5), 91, 11.5, 0), "a place nearly four meters ahead of it: a glide");
        c.Check(S, Glide(on(Bobs(85, 11.5, Jogging, heading: 90), 0.5), 85, 11.5, 0),
            "a place eight meters behind it, farther than its place can be late: a glide");
        c.Check(S, on(Bobs(87, 11.5, Jogging, heading: 90), 0.5).Count == 0, "on its way, where its running has it: nothing");
        var turned = on(Bobs(88.5, 11.5, Jogging, heading: 95), 0.5);
        c.Check(S, Glide(turned, 88.5, 11.5, 0) && Math.Abs(ReadPosition(turned[0].Body).Place.Heading - 95) < 0.01,
            "on its way, half a meter behind, turned a few degrees with nothing in its motion to turn it: a glide to its place, facing its way");
        var fast = Jogging with { ForwardSpeed = 2.0 };
        foreach (var (behind, late) in new[] { (4.9, true), (5.2, false) })
        {
            var (_, _, _, _, far) = Bob(heading: 90);
            far(Bobs(80, 10, fast, heading: 90), 3);
            c.Check(S, far(Bobs(84.8 - behind, 10, fast, heading: 90), 0.599) is var m && (late ? m.Count == 0 : Glide(m, 84.8 - behind, 10, 0)),
                $"running at eight meters a second, a place {behind} meters behind where its running has it: "
                + (late ? "within a meter and half a second of its run, nothing" : "past that, a glide"));
        }
    }

    // ---- as far as its clients carry it ------------------------------------------------------------------

    /// <summary>
    /// A client carries another player's body on by itself for so long from the last position it was sent
    /// for it, however the body went since, and then slows it: before that comes its place, though it is
    /// where its motion has it.
    /// </summary>
    private static void OnTheLeash(Checks c)
    {
        // `motion` for `secs` seconds, a state a second, each where its motion has it: the seconds a place went.
        static List<int> Sent(PhaseMotion motion, double speed, int secs, uint? room = null, double spin = 0, int every = 1)
        {
            var (w, link, clock) = World(before: t =>
            {
                if (room is not uint r)
                    return;
                t.Host.Indoors.Add(r);
                t.Host.SeenOutside.Add(r);
            });
            var cell = room ?? Here;
            PhaseState At(double t, PhaseMotion m)
            {
                var (e, n) = PhantomMotion.Arc((speed, 0), spin, t);
                return State("Bob@bravo", 40 + e, 40 + n, motion: m, heading: H(90 + spin * t), z: 64, cell: cell);
            }
            Hub(link, new PhaseLooks([Look("Bob@bravo")]));
            Hub(link, new PhaseStates([At(0, PhaseMotion.Standing)]));
            Step(w, clock, 3);
            Hub(link, new PhaseStates([At(0, motion)]));
            Step(w, clock, 0.001);
            var went = new List<int>();
            for (var s = every; s <= secs; s += every)
            {
                var at = w.Host.Game.Count;
                Step(w, clock, every - 0.001);
                Hub(link, new PhaseStates([At(s, motion)]));
                Step(w, clock, 0.001);
                if (Moves(w, Ann, at) is { Count: > 0 } m && Glide(m, At(s, motion).Place.X, At(s, motion).Place.Y, 0))
                    went.Add(s);
                else if (Moves(w, Ann, at).Count > 0)
                    went.Add(-s);
            }
            return went;
        }
        var walking = PhaseMotion.Standing with { Forward = 0x4500_0005 };
        c.Check(S, Sent(walking, 2.6, 9).SequenceEqual([3, 6, 9]), "walking right where its motion has it, a state a second: its place every third, before the ten meters its clients carry it");
        c.Check(S, Sent(Jogging, 4, 6).SequenceEqual([2, 4, 6]), "running at rate 1: every second one");
        c.Check(S, Sent(Running, 11.6, 4).SequenceEqual([1, 2, 3, 4]), "at a good runner's rate: each");
        c.Check(S, Sent(walking, 2.6, 4, room: 0xA9B4_0105).SequenceEqual([2, 4]),
            "walking in a building, where they carry it five meters and its next place comes half a second later: every second one");

        // Where its next place comes half a second later, in a building or a dungeon, and a second later outdoors.
        static Dereth.Network.Step Held(uint cell, double onLeash)
        {
            var at = new PhasePlace(cell, 50, 50, 60, 90);
            return PhantomMotion.StepTo(at, at, at, onLeash, Going.Moving, new Course((2, 0), 0), 1, null).How;
        }
        c.Check(S, Held(0xA9B4_0105, 3.9) == Dereth.Network.Step.Stay && Held(0xA9B4_0105, 4.1) == Dereth.Network.Step.Slide,
            "moving at 2 meters a second indoors: 3.9 meters on its leash of five, nothing; 4.1, which it would pass in the half second to its next place, a glide");
        c.Check(S, Held(Here, 7.9) == Dereth.Network.Step.Stay && Held(Here, 8.1) == Dereth.Network.Step.Slide,
            "outdoors: 7.9 meters on its leash of ten, nothing; 8.1, which it would pass in the second to its next place, a glide");
        c.Check(S, Sent(Turning, 0, 6, spin: 1.5 * 180 / Math.PI).Count == 0, "turning where it stands: none, however long");
        c.Check(S, Sent(Jogging with { Turn = 0x6500_000D }, 4, 6, spin: 1.5 * 180 / Math.PI).SequenceEqual([2, 4, 6])
            && Sent(Jogging with { Turn = 0x6500_000D }, 4, 6, spin: 1.5 * 180 / Math.PI, every: 2).SequenceEqual([2, 4, 6]),
            "running round in a circle, never far from where it was last sent: every second one, for how far they carry it counts, not how far it is from there");

        // One that is walked to its places, standing: a walk that would end past them starts from a place.
        var (_, _, _, _, on) = Bob(heading: 90);
        c.Check(S, on(Bobs(86, 10, heading: 90), 3) is [{ Opcode: PhantomOpcodes.Motion } one] && MovementType(one.Body) == 7, "walked six meters: the walk alone");
        var two = on(Bobs(91, 10, heading: 90), 8);
        c.Check(S, two.Count == 1 && MovementType(two[0].Body) == 7, "that walk ended by a glide to its place, five meters more: the walk alone");
        var three = on(Bobs(96.5, 10, heading: 90), 2.5);
        c.Check(S, three.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Position, PhantomOpcodes.Motion]) && Glide([three[0]], 91, 10, 0)
            && MovementType(three[1].Body) == 7 && ReadWalk(three[1].Body) is { X: 96.5f },
            "five and a half more before anything ended that, past the ten meters its clients carry it: its place where it stands, then the walk");
    }

    // ---- as far as a body walks ---------------------------------------------------------------------------

    /// <summary>How far along its way a moving phantom's place is carried on: no farther than its character can have gone by its motion.</summary>
    private static void Edges(Checks c)
    {
        static double First(Action<TestWorld> before, double age = 1, double z = 999, PhaseMotion? motion = null)
        {
            var (w, link, clock) = World(before: before);
            Hub(link, new PhaseLooks([Look("Bob@bravo")]));
            Hub(link, new PhaseStates([Bobs(80, 10, motion ?? Jogging with { ForwardSpeed = 2.0 }, heading: 90, z: z) with { Age = age }]));
            Step(w, clock);
            return Creates(w, Ann) is [var made] ? made.Place.X : double.NaN;
        }
        c.Check(S, Math.Abs(First(_ => { }) - 88) < 1e-3, "running at eight meters a second, its place a second old: shown eight meters on");
        // A roof four meters over the ground from x 70 to 85.
        c.Check(S, First(t => t.Host.Surfaces.Add((0xA9B4, 70, 0, 85, 20, 64)), z: 64) is 84,
            "running on a roof that ends five meters on: shown at the last place of its way that is on it, looked at every two meters");
        c.Check(S, First(t => t.Host.Rooms.Add((0xA9B4, 85, 0, 90, 20, 50, 80))) is 84 && First(t => t.Host.Rooms.Add((0xA9B4, 85, 0, 90, 20, 50, 80)), z: 60) is 84,
            "and before a room its way would take it into, whether at its own height or on the ground it comes to stand on");
        c.Check(S, First(t => t.Host.GroundNormal = (_, x, _, _) => x > 83 ? 0.6 : 1.0) is 82, "and before ground too steep to walk");
        var (hw, hLink, hClock) = World(before: t =>
        {
            t.Host.Surfaces.Add((0xA9B4, 70, 0, 83, 20, 62));
            t.Host.Surfaces.Add((0xA9B4, 83, 0, 95, 20, 63.5));
        });
        Hub(hLink, new PhaseLooks([Look("Bob@bravo")]));
        Hub(hLink, new PhaseStates([Bobs(80, 10, Jogging with { ForwardSpeed = 2.0 }, heading: 90, z: 64) with { Age = 1 }]));
        Step(hw, hClock);
        c.Check(S, Creates(hw, Ann) is [{ Place: { X: 88, Z: 63.5 } }], "up a step on a roof as high as it stands in its own world: on that, not on what is under it");
        c.Check(S, Math.Abs(First(t => t.Host.Ground = (_, x, _) => 60 + Math.Max(0, x - 80) * 1.0) - 88) < 1e-3,
            "up a slope of forty-five degrees, eight meters higher eight meters on: all the way");
    }

    // ---- a moving phantom is aimed at where its character is by now ----------------------------------------

    private static void Aims(Checks c)
    {
        var (_, _, _, _, on) = Bob(heading: 90);
        on(Bobs(80, 10, Jogging, heading: 90) with { Age = 0.25 }, 3);
        c.Check(S, Glide(on(Bobs(86, 10, Jogging, heading: 90) with { Age = 0.75 }, 1), 88, 10, 0),
            "running (its run shown a quarter second late), a place two meters ahead of where its run has it, given three quarters of a second ago: a glide to where its character is by now as late as its run is shown, two meters on");
        c.Check(S, on(Bobs(91, 10, heading: 90) with { Age = 0.5 }, 0.5) is [{ Opcode: PhantomOpcodes.Position } st, { Opcode: PhantomOpcodes.Motion }]
            && Glide([st], 91, 10, 0),
            "stopping, a place given half a second ago: a glide to where it stopped, never on from there");

        var (_, _, _, _, old) = Bob(heading: 90);
        old(Bobs(80, 10, Jogging, heading: 90), 3);
        c.Check(S, Glide(old(Bobs(86, 10, Jogging, heading: 90) with { Age = 30 }, 1), 92, 10, 0),
            "a place half a minute old: carried on a second and a half at most");

        var (w, link, clock) = World();
        Hub(link, new PhaseLooks([Look("Bob@bravo")]));
        Hub(link, new PhaseStates([Bobs(80, 10, Jogging, heading: 90) with { Age = 0.3 }]));
        Step(w, clock);
        c.Check(S, Creates(w, Ann) is [{ Place: var made }] && Math.Abs(made.X - 81.2) < 1e-3 && Math.Abs(made.Y - 10) < 1e-3,
            "first shown while it runs, its place given 0.3 seconds ago: created where its character is by now, 1.2 meters on");
        var mark = w.Host.Game.Count;
        Step(w, clock, 0.5);
        Hub(link, new PhaseStates([Bobs(83.2, 10, Jogging, heading: 90)]));
        Step(w, clock, 0.01);
        c.Check(S, w.Host.GameTo(Ann, mark).Count == 0, "and from there its run carries it: its next place on its way, nothing");

        // The whole of a motion no faster than its run, at its run rate (at least 1), as the client moves a body.
        static PhasePlace? Made(PhaseMotion m, double age = 1)
        {
            var (w, link, clock) = World();
            Hub(link, new PhaseLooks([Look("Bob@bravo")]));
            Hub(link, new PhaseStates([Bobs(80, 10, m, heading: 90) with { Age = age }]));
            Step(w, clock);
            return Creates(w, Ann).SingleOrDefault()?.Place;
        }
        c.Check(S, Made(PhaseMotion.Standing with { Forward = 0x4500_0005, ForwardSpeed = 6 }) is { } walks && Math.Abs(walks.X - 84) < 1e-3 && Math.Abs(walks.Y - 10) < 1e-3,
            "walking at six times its speed, its place a second old: created four meters on, as fast as it runs, not fifteen and a half");
        c.Check(S, Made(Jogging with { ForwardSpeed = 2.9, Side = 0x6500_000F, SideSpeed = 3 }, 0.5) is { } sidles
            && Math.Abs(Math.Sqrt((sidles.X - 80) * (sidles.X - 80) + (sidles.Y - 10) * (sidles.Y - 10)) - 5.8) < 1e-3 && sidles.Y < 10,
            "running at rate 2.9 and stepping aside at 3, its place half a second old: 5.8 meters on in all, as fast as it runs, to its right and ahead");
        c.Check(S, Made(Jogging with { ForwardSpeed = 2.9 }, 0.5) is { } runs && Math.Abs(runs.X - 85.8) < 1e-3, "running alone at that rate: 5.8 meters on, as before");

        // Stepping aside: at its own stride alone, and at the one a body steps aside at as it goes ahead too.
        static List<(uint Opcode, byte[] Body)> Aside(PhaseMotion m, double ahead, double right)
        {
            var (_, _, _, _, on) = Bob(heading: 90, before: t => t.Host.Goes = (_, _) => new Strides(1.36, 4.0, 0.4, 1.6, 1.5));
            on(Bobs(80, 10, m, heading: 90), 3);
            return on(Bobs(80 + ahead, 10 - right, heading: 90), 0.999);
        }
        var steps = new PhaseMotion(0x8000_003E) { Side = 0x6500_000F };
        c.Check(S, Aside(steps, 0, 0.4) is [{ Opcode: PhantomOpcodes.Motion }], "stepping aside alone, sword in hand, 0.4 meters a second: where it stops a second later, its motion has it");
        c.Check(S, Aside(steps with { Forward = 0x4500_0005 }, 1.36, 1.6) is [{ Opcode: PhantomOpcodes.Motion }], "and as it walks ahead, 1.6: so too");
        c.Check(S, Aside(steps with { Side = 0x6500_0010, SideSpeed = 1.5 }, 0, -0.6) is [{ Opcode: PhantomOpcodes.Motion }], "to its left, half as fast again: so too");
        c.Check(S, Aside(steps with { Side = null, Forward = 0x4500_0006 }, -1.36 * 0.65, 0) is [{ Opcode: PhantomOpcodes.Motion }], "backwards, at 0.65 of its walk: so too");
    }

    // ---- how old a published state's place is ---------------------------------------------------------------

    private static void Ages(Checks c)
    {
        var (w, link, clock) = World();
        Hub(link, new PhaseWatched([0xA9B4]));
        Step(w, clock);
        Step(w, clock, 1);
        var ann = w.Host.Characters[Ann];
        var at = ann.Place!.Value;
        var mark = link.Sent.Count;
        ann.Place = at with { X = at.X + 1 };
        w.World.Reported(Ann, ann.Place!.Value, stands: true);
        Step(w, clock, 0.3);
        c.Check(S, StatesSince(link, mark) is [{ Age: var moved }] && Math.Abs(moved - 0.3) < 1e-6,
            "a state that only moved, at the next look over everyone: as old as its client's word, 0.3 seconds");
        mark = link.Sent.Count;
        Step(w, clock, 0.4);
        w.World.MotionShown(Ann, PhaseMotion.Standing with { Stance = Magic }, []);
        Step(w, clock, 0.01);
        c.Check(S, StatesSince(link, mark) is [{ Age: var played }] && Math.Abs(played - 0.71) < 1e-6,
            "a stance the world plays 0.71 seconds after its client's last word: that old");
        mark = link.Sent.Count;
        ann.Place = at with { X = at.X + 2 };
        w.World.Reported(Ann, ann.Place!.Value, stands: true);
        w.World.MotionShown(Ann, Jogging with { Stance = Magic }, []);
        Step(w, clock, 0.05);
        c.Check(S, StatesSince(link, mark).Count == 0, "its client's next word within a fifth of a second: it waits");
        Step(w, clock, 0.2);
        c.Check(S, StatesSince(link, mark) is [{ Age: var waited }] && Math.Abs(waited - 0.25) < 1e-6,
            "and goes as old as its place is by then, the wait counted");
        c.Check(S, PhaseWire.Read(PhaseWire.Write(new PhaseStates([Bobs(1, 2) with { Age = PhaseWire.AgeOf(0.1834) }]))).Message is PhaseStates { States: [{ Age: 0.183 }] }
            && !PhaseWire.Write(new PhaseStates([Bobs(1, 2)])).Contains("age") && PhaseWire.AgeOf(75) == PhaseWire.MaxAgeSecs && PhaseWire.AgeOf(-1) == 0,
            "an age goes to the millisecond, within a minute, and only when above 0");
    }

    // ---- a moving phantom's way, up a slope, and for a player too far off to see it move ---------------

    private static void Courses(Checks c)
    {
        var (_, _, _, _, on) = Bob(heading: 45);
        var start = on(Bobs(80, 10, Jogging, heading: 90), 3);
        c.Check(S, start.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Position, PhantomOpcodes.Motion])
            && ReadPosition(start[0].Body) is { Place: var sp } && Math.Abs(sp.X - 80) < 1e-3 && Math.Abs(sp.Y - 10) < 1e-3
            && Math.Abs(sp.Heading - 90) < 0.01 && TeleportOf(start[0].Body) == 0,
            "starting to run another way than the players have it facing (its turn ended with its run): turned where they have it, then its run");
        c.Check(S, on(Bobs(83, 10, Jogging, heading: 90), 1).Count == 0, "running the way it faces: nothing");
        c.Check(S, on(Bobs(84, 10, Jogging with { Turn = 0x6500_000D }, heading: 100), 0.25).All(m => m.Opcode != PhantomOpcodes.Position),
            "turned while its motion turns it: no position, its turn turns it");

        // Up a slope a body walks, half a meter a meter.
        static double Hill(double x) => 60 + Math.Max(0, x - 80) * 0.5;
        var (_, _, _, _, up) = Bob(heading: 90, before: t => t.Host.Ground = (_, x, _) => Hill(x));
        up(Bobs(80, 10, Jogging, heading: 90), 3);
        var climb = new List<(uint Opcode, byte[] Body)>();
        for (var k = 1; k <= 8; k++)
            climb.AddRange(up(Bobs(80 + 1.5 * k, 10, Jogging, heading: 90), 0.5));
        c.Check(S, climb.Count is > 0 and < 8 && climb.All(m => m.Opcode == PhantomOpcodes.Position && TeleportOf(m.Body) == 0),
            "running up it slower than its run carries it on the level, a place each half second: its rise measured from the place before, glided back at times and never put");

        var n = (-0.5 / Math.Sqrt(1.25), 0.0, 1 / Math.Sqrt(1.25));
        var (_, _, _, _, hill) = Bob(heading: 90, before: t =>
        {
            t.Host.Ground = (_, x, _) => Hill(x);
            t.Host.Slope = (_, x, _, _) => x >= 80 ? n : null;
        });
        hill(Bobs(80, 10, Jogging, heading: 90), 3);
        var climbed = new List<int>();
        for (var k = 1; k <= 9; k++)
            climbed.Add(hill(Bobs(80 + 3.2 * k, 10, Jogging, heading: 90), 1).Count);
        c.Check(S, climbed.SequenceEqual([0, 0, 1, 0, 0, 1, 0, 0, 1]),
            "running straight up it, a place each second: carried 3.2 m a second across, as the client carries it, and its place no sooner than its clients would slow it");
        c.Check(S, Math.Abs(PhantomMotion.OnGround((4, 0), n).E - 3.2) < 1e-9 && PhantomMotion.OnGround((-4, 0), n) == (-4, 0) && PhantomMotion.OnGround((0, 4), n) == (0, 4)
            && PhantomMotion.OnGround((4, 0), null) == (4, 0),
            "up a slope slower across, by the square of how much its face points up; down or along it, as on the level");

        var walking = PhaseMotion.Standing with { Forward = 0x4500_0005 };
        var (_, _, _, _, stroll) = Bob(heading: 90);
        stroll(Bobs(80, 10, walking, heading: 90), 3);
        c.Check(S, stroll(Bobs(80 + 2.6 * 0.5, 10, walking, heading: 90), 1).Count == 0 && stroll(Bobs(80 + 2.6 * 1.5, 10, walking, heading: 90), 1).Count == 0,
            "walking, a place each second, half a second late: carried at the walk's own stride, 2.6 m a second, and not pulled back");

        // Ann a block south, 190 meters off: her client moves nothing that far off, and plays no motion
        // there either: a change of its motion plays only once it comes near.
        var (w, _, _, bob, off) = Bob(heading: 0);
        w.Host.Characters[Ann].Place = new PhasePlace(0xA9B3_0019, 84, 12, 60, 0);
        var first = off(Bobs(80, 10, Jogging, heading: 0), 3);
        c.Check(S, first is [{ Opcode: PhantomOpcodes.Motion }, { Opcode: PhantomOpcodes.Position } fp] && ReadPosition(fp.Body).Place is var f
            && Math.Abs(f.Y - 10) < 1e-3 && TeleportOf(fp.Body) == 0,
            "a phantom starting to run where a player's client moves nothing: its run, and its place");
        c.Check(S, Glide(off(Bobs(80, 11, Jogging, heading: 0), 0.25), 80, 11, 0), "a moment on: its place, which her client puts it at");
        w.Host.Characters[Ann].Place = new PhasePlace(0xA9B4_0019, 84, 12, 60, 0);
        var mark = w.Host.Game.Count;
        off(Bobs(80, 14, Jogging, heading: 0), 0.75);
        var renewed = w.Host.GameTo(Ann, mark);
        c.Check(S, renewed.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Delete, PhantomOpcodes.Create])
            && IdOf(renewed[0].Body) == bob && ReadCreate(renewed[1].Body) is { State: Falls, Motion.Forward: 0x0007, Place: var rp } && Math.Abs(rp.X - 80) < 1e-3
            && Math.Abs(rp.Y - 14) < 1e-3,
            "Ann near it again, her client with its run's start still to play: deleted and created there, running, so that it starts in its run at once");
        c.Check(S, off(Bobs(80, 15, Jogging, heading: 0), 0.25).Count == 0, "then nothing: its run carries it");

        // The same run begun where Ann's client moved it: near again, only its place.
        var (w2, _, _, _, off2) = Bob(heading: 0);
        off2(Bobs(80, 10, Jogging, heading: 0), 3);
        w2.Host.Characters[Ann].Place = new PhasePlace(0xA9B3_0019, 84, 12, 60, 0);
        c.Check(S, Glide(off2(Bobs(80, 11, Jogging, heading: 0), 0.25), 80, 11, 0), "its run begun near Ann, then Ann far off: its place");
        w2.Host.Characters[Ann].Place = new PhasePlace(0xA9B4_0019, 84, 12, 60, 0);
        mark = w2.Host.Game.Count;
        c.Check(S, Glide(off2(Bobs(80, 12, Jogging, heading: 0), 0.25), 80, 12, 0) && w2.Host.GameTo(Ann, mark).All(m => m.Opcode != PhantomOpcodes.Delete),
            "near again, with nothing of its motion still to play: its place once more, from where its run carries it on");
    }

    /// <summary>One that comes near with a change of its motion still to play, which is its player's selection.</summary>
    /// <summary>A state that sends every client holding a phantom its place: none of them is sent it twice, however far off.</summary>
    private static void SentOnce(Checks c)
    {
        // Cy three hundred meters off, in the block beside, farther than a client moves anything.
        var (w, link, clock) = World(before: t => t.Host.Characters[Cy].Place = new PhasePlace(0xA9B5_0019, 80, 120, 60, 0));
        w.World.Dn(Cy, ["on"]);
        Hub(link, new PhaseLooks([Look("Bob@bravo")]));
        Hub(link, new PhaseStates([State("Bob@bravo", 80, 10, motion: Jogging, heading: 90)]));
        Step(w, clock);
        Step(w, clock, 3);
        var mark = w.Host.Game.Count;
        Hub(link, new PhaseStates([State("Bob@bravo", 92, 13, motion: Jogging, heading: 90)]));
        Step(w, clock, 0.001);
        int Places(uint who) => w.Host.GameTo(who, mark).Count(m => m.Opcode == PhantomOpcodes.Position);
        c.Check(S, w.World.PhantomsShownTo(Cy).Count == 1 && Places(Ann) == 1 && Places(Cy) == 1,
            $"a running phantom three meters off its way, slid there for every client that holds it: each is sent its place once, the one far off too ({Places(Ann)} and {Places(Cy)})");
    }

    private static void Near(Checks c)
    {
        var (w, _, _, bob, on) = Bob(heading: 0);
        w.World.Selected(Ann, bob);
        w.Host.Characters[Ann].Place = new PhasePlace(0xA9B3_0019, 84, 12, 60, 0);
        on(Bobs(80, 10, Jogging, heading: 0), 3);
        w.Host.Characters[Ann].Place = new PhasePlace(0xA9B4_0019, 84, 12, 60, 0);
        var mark = w.Host.Game.Count;
        on(Bobs(80, 14, Jogging, heading: 0), 1);
        c.Check(S, Glide(w.Host.GameTo(Ann, mark), 80, 14, 0), "one its player selected is not deleted as it comes near, which would end the selection: its place alone");
        c.Check(S, on(Bobs(80, 15, Jogging, heading: 0), 0.25).Count == 0, "from which its run, which her client plays by now, carries it on: nothing");
        w.World.Selected(Ann, 0);
        w.Host.Characters[Ann].Place = new PhasePlace(0xA9B3_0019, 84, 12, 60, 0);
        on(Bobs(80, 19, Jogging, heading: 0), 1);
        w.Host.Characters[Ann].Place = new PhasePlace(0xA9B4_0019, 84, 12, 60, 0);
        mark = w.Host.Game.Count;
        on(Bobs(80, 20, Jogging, heading: 0), 0.25);
        c.Check(S, Glide(w.Host.GameTo(Ann, mark), 80, 20, 0), "far off and near again, no change of its motion since: its place alone");
    }

    /// <summary>
    /// The last half a millimeter of a block: the link's places are in thousandths of a meter, so one
    /// just short of the edge comes as one on it.
    /// </summary>
    private static void BlockEdge(Checks c)
    {
        var (w, _, _, _, on) = Bob(heading: 0);
        on(Bobs(80, 190, Jogging, heading: 0), 3);
        var mark = w.Host.Game.Count;
        on(Bobs(80, 192.0, Jogging, heading: 0), 0.5);
        on(Bobs(80, 192.0, heading: 0), 0.5);
        c.Check(S, w.World.PhantomsShownTo(Ann).Count == 1 && Deletes(w, Ann, mark).Count == 0
            && w.Host.GameTo(Ann, mark).Where(m => m.Opcode == PhantomOpcodes.Position).Select(m => ReadPosition(m.Body).Place).ToList() is [.., { Cell: 0xA9B4_0020 } edge]
            && Math.Abs(edge.Y - 192) < 0.01, "a place on the far edge of its block is in it, in its last cell: the phantom runs over it and stops on it, and never goes");
        mark = w.Host.Game.Count;
        on(Bobs(80, 192.01, heading: 0), 0.5);
        c.Check(S, Deletes(w, Ann, mark).Count == 1, "one past it is no place");
    }

    // ---- a stop is never walked ----------------------------------------------------------------------------

    private static void Stops(Checks c)
    {
        var (_, _, _, _, on) = Bob(heading: 90);
        on(Bobs(80, 10, Jogging, heading: 90), 3);
        var stop = on(Bobs(87, 10, heading: 90), 1);
        c.Check(S, stop.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Position, PhantomOpcodes.Motion]) && Glide([stop[0]], 87, 10, 0)
            && MovementType(stop[1].Body) == 0 && ReadMotion(stop[1].Body).Motion.Forward == 0x0003,
            "stopping three meters ahead of where its running has it: a glide there and its motion, never a walk");
        c.Check(S, Glide(on(Bobs(90, 10, heading: 90), 1), 90, 10, 0), "a second after it stopped, three meters on: a glide, never a walk");
        var settled = on(Bobs(93, 10, heading: 90), 2.5);
        c.Check(S, settled is [{ Opcode: PhantomOpcodes.Motion } wk] && MovementType(wk.Body) == 7,
            "settled, two seconds after it stopped, three meters on: a walk");

        var (_, _, _, _, on2) = Bob(heading: 90);
        on2(Bobs(80, 10, Jogging, heading: 90), 3);
        c.Check(S, on2(Bobs(84.02, 10, heading: 90), 1) is [{ Opcode: PhantomOpcodes.Motion }],
            "stopping where its running has it: only its motion");
        c.Check(S, on2(Bobs(84.02, 10, heading: 120), 0.5) is [{ Opcode: PhantomOpcodes.Position } t]
            && Math.Abs(ReadPosition(t.Body).Place.Heading - 120) < 0.01, "its heading changing where it stopped: only its new heading");
    }

    // ---- a walk ends ---------------------------------------------------------------------------------------

    private static void Walks(Checks c)
    {
        var to = (X: 80 + 5 * Ne, Y: 10 + 5 * Ne);
        var (w, _, clock, bob, on) = Bob();
        on(Bobs(to.X, to.Y), 3);
        c.Check(S, on(Bobs(to.X + 0.1, to.Y + 0.1, heading: 50), 1).Count == 0,
            "while a walk runs, a place within 0.3 meters of where it goes: nothing, the walk carries it");
        var at = w.Host.Game.Count;
        // Its time: three seconds to turn, five meters at a walk, a second to spare: 5.9 seconds.
        Step(w, clock, 4.6);
        c.Check(S, Moves(w, Ann, at).Count == 0, "the walk's time not yet up: nothing");
        Step(w, clock, 0.4);
        var ended = Moves(w, Ann, at);
        c.Check(S, ended.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Motion, PhantomOpcodes.Position])
            && IdOf(ended[0].Body) == bob && MovementType(ended[0].Body) == 0 && ReadMotion(ended[0].Body).Motion.Forward == 0x0003
            && Glide([ended[1]], to.X, to.Y, 0) && Math.Abs(ReadPosition(ended[1].Body).Place.Heading - 50) < 0.01,
            "a walk nothing else ended is ended when its time is up: its motion, then a glide to its place, facing its character's latest way");
        at = w.Host.Game.Count;
        Step(w, clock, 10);
        c.Check(S, Moves(w, Ann, at).Count == 0, "and only once");

        var (w2, _, clock2, _, on2) = Bob();
        on2(Bobs(to.X, to.Y), 3);
        c.Check(S, on2(Bobs(to.X, to.Y, Jogging), 1) is [{ Opcode: PhantomOpcodes.Motion } run] && MovementType(run.Body) == 0,
            "while a walk runs, a change of motion is its motion, which ends the walk");
        var at2 = w2.Host.Game.Count;
        on2(Bobs(to.X + 4 * Ne * 5, to.Y + 4 * Ne * 5, Jogging), 5);
        Step(w2, clock2, 10);
        c.Check(S, Moves(w2, Ann, at2).All(m => m.Opcode != PhantomOpcodes.Motion), "and a walk a motion ended is not ended again");

        var (_, _, _, _, on3) = Bob();
        on3(Bobs(to.X, to.Y), 3);
        var behind = on3(Bobs(to.X - 3 * Ne, to.Y - 3 * Ne), 1);
        c.Check(S, behind.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Motion, PhantomOpcodes.Position])
            && MovementType(behind[0].Body) == 0 && TeleportOf(behind[1].Body) == 1,
            "while a walk runs, a place three meters behind where it goes: the walk ended by its motion first, then put there at once");
        var again = on3(Bobs(to.X + 1, to.Y + 3), 3);
        c.Check(S, again is [{ Opcode: PhantomOpcodes.Motion } a] && MovementType(a.Body) == 7, "then a walk again");
        c.Check(S, on3(Bobs(to.X + 1, to.Y + 6), 1) is [{ Opcode: PhantomOpcodes.Motion } b] && MovementType(b.Body) == 7,
            "and a place beyond where that walk goes: a new walk there, which ends the last as any motion does");
    }

    /// <summary>One that leaves the ground during a walk: the walk is over, and its landing's motion ends it.</summary>
    private static void WalksInTheAir(Checks c)
    {
        void Case(string what, PhaseState leaves, int owed, params uint[] sent)
        {
            var (w, _, clock, _, on) = Bob();
            var walk = on(Bobs(80 + 5 * Ne, 10 + 5 * Ne), 3);
            var left = on(leaves with { Grounded = false }, 1);
            c.Check(S, walk is [{ Opcode: PhantomOpcodes.Motion } wk] && MovementType(wk.Body) == 7 && left.Select(m => m.Opcode).SequenceEqual(sent),
                $"{what} during a walk: " + (sent.Length == 0 ? "sent nothing" : "sent that alone"));
            var mark = w.Host.Game.Count;
            for (var i = 0; i < 40; i++)
                Step(w, clock);
            c.Check(S, w.Host.GameTo(Ann, mark) is var air && air.Count == owed && air.All(m => m.Opcode == PhantomOpcodes.Motion && MovementType(m.Body) == 0),
                $"{what} during a walk: in the air, nothing brings it to where that went, however long" + (owed == 0 ? "" : ": its own motion alone, as any that leaps"));
            var land = on(Bobs(80 + 6 * Ne, 10 + 6 * Ne), 0.3);
            mark = w.Host.Game.Count;
            Step(w, clock, 1);
            Step(w, clock, 12);
            c.Check(S, land.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Motion, PhantomOpcodes.Position])
                && MovementType(land[0].Body) == 0 && w.Host.GameTo(Ann, mark).Count == 0, $"{what} during a walk: its landing's motion ends the walk, and nothing does again");
        }
        Case("a phantom that falls", Bobs(80 + 5 * Ne, 10 + 5 * Ne), 0);
        Case("one that jumps", Bobs(80 + 5 * Ne, 10 + 5 * Ne) with { Jump = new PhaseVelocity(0, 0, 5) }, 1, PhantomOpcodes.Motion, PhantomOpcodes.Vector);
    }

    // ---- a jump ------------------------------------------------------------------------------------------

    private static void Jumps(Checks c)
    {
        var (w, link, clock, bob, on) = Bob(heading: 90);
        var shown = w.Host.GameTo(Ann).Where(g => IdOf(g.Body) == bob).ToList();
        c.Check(S, shown is [{ Opcode: PhantomOpcodes.Create }] && Creates(w, Ann) is [{ State: Falls }],
            "a phantom on walkable ground is created falling, as a player is, and nothing follows: the client plays its motion once it meets the ground");
        on(Bobs(80, 10, Running, heading: 90), 3);
        var off = on(Bobs(83.48, 10, Running, heading: 90) with { Grounded = false, Jump = new PhaseVelocity(11.6, 0, 6.25) }, 0.3);
        c.Check(S, off.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Motion, PhantomOpcodes.Vector]) && IdOf(off[0].Body) == bob
            && ReadMotion(off[0].Body).Motion is { Forward: 0x0003, Stance: 0x003D }
            && ReadVector(off[1].Body) is { Exact: true } v && v.Id == bob && Math.Abs(v.X - 11.6) < 1e-4 && Math.Abs(v.Z - 6.25) < 1e-4,
            "taking off where the players have it: standing so the client keeps the velocity, then the velocity it left with");
        var owed = w.Host.Game.Count;
        Step(w, clock, 0.05);
        var soon = w.Host.GameTo(Ann, owed).Count;
        Step(w, clock, 0.06);
        c.Check(S, soon == 0 && w.Host.GameTo(Ann, owed) is [{ Opcode: PhantomOpcodes.Motion } run] && ReadMotion(run.Body).Motion.Forward == 0x0007,
            "a tenth of a second after it took off running, its run again, which the client holds and plays the moment it lands: it runs on as it lands, however late its landing comes");
        c.Check(S, on(Bobs(87, 10, Running, heading: 90) with { Grounded = false }, 0.3).Count == 0,
            "in the air, the motion it took off with: nothing, and nothing of its place");
        var air = on(Bobs(90, 10, heading: 90) with { Grounded = false }, 0.3);
        c.Check(S, air is [{ Opcode: PhantomOpcodes.Motion } am] && ReadMotion(am.Body).Motion.Forward == 0x0003,
            "in the air, a change of motion: its motion, which the client plays once it lands");
        var land = on(Bobs(96, 10, Running, heading: 90), 0.6);
        c.Check(S, land.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Motion, PhantomOpcodes.Position])
            && ReadMotion(land[0].Body).Motion.Forward == 0x0007 && Glide([land[1]], 96, 10, 0),
            "landing near where its leap brings it, as it comes down: its motion, then a glide to its place, which the client begins once it has landed there");
        var after = on(Bobs(98, 10, heading: 90), 0.5);
        c.Check(S, after.Count > 0 && after.All(m => m.Opcode != PhantomOpcodes.Motion || MovementType(m.Body) == 0),
            "a moment after it landed, a new place is never walked");
        var far = on(Bobs(110, 10, heading: 90) with { Grounded = false, Jump = new PhaseVelocity(0, 0, 5) }, 3);
        c.Check(S, far.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Position, PhantomOpcodes.Motion, PhantomOpcodes.Vector])
            && Glide([far[0]], 110, 10, 1), "a jump more than a meter from where the players have it: put there at once first");
        c.Check(S, Put(on(Bobs(125, 10, heading: 90), 1.2), 125, 2), "a landing farther across than a walk from where its leap brought it: put there at once, its velocity stopped");

        // A jump up onto a roof a meter and a half higher, and a takeoff from a ledge over where it stands.
        var (_, _, _, _, onRoof) = Bob(heading: 90, before: t =>
        {
            t.Host.Surfaces.Add((0xA9B4, 82, 8, 90, 12, 63));
            t.Host.Surfaces.Add((0xA9B4, 80.3, 9, 81, 11, 61.5));
        });
        var ledge = onRoof(Bobs(80.5, 10, heading: 90, z: 61.5) with { Grounded = false, Jump = new PhaseVelocity(4, 0, 6.25) }, 3);
        c.Check(S, ledge.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Motion, PhantomOpcodes.Vector]),
            "taking off from a ledge a meter and a half over where the players have it, half a meter across: not put there first");
        var roof = onRoof(Bobs(85, 10, heading: 90, z: 63), 1);
        c.Check(S, roof.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Motion, PhantomOpcodes.Position]) && Glide([roof[1]], 85, 10, 0),
            "landing on a roof higher than a step over where it left, near where its leap brings it down at that height: a glide, never put there");

        // A change of motion in the moment it took off goes a tenth of a second after it did.
        var (wa, _, ca, _, onAir) = Bob(heading: 90);
        onAir(Bobs(80, 10, heading: 90) with { Grounded = false, Jump = new PhaseVelocity(0, 0, 5) }, 3);
        var held = onAir(Bobs(80, 10, Running, actions: [new PhaseAction(Wave)], heading: 90) with { Grounded = false }, 0.05);
        c.Check(S, held.Count == 0, "a change of motion a twentieth of a second after it took off: held back, so the client keeps the velocity");
        var then = wa.Host.Game.Count;
        Step(wa, ca, 0.06);
        c.Check(S, wa.Host.GameTo(Ann, then) is [{ Opcode: PhantomOpcodes.Motion } nm] && ReadMotion(nm.Body).Motion is { Forward: 0x0007 } nmm
            && nmm.Actions.Select(x => x.Command).SequenceEqual([(ushort)0x0087]),
            "and it goes a tenth of a second after it took off, with what it began");
        c.Check(S, onAir(Bobs(80, 10, Running, heading: 90) with { Grounded = false }, 0.3).Count == 0, "and once, not again with the next state");

        // A fall, without a jump.
        var fall = on(Bobs(126, 10, heading: 90) with { Grounded = false }, 3);
        c.Check(S, fall.Count == 0, "leaving the ground without a jump: nothing, for it falls here when nothing holds it up");
        var down = on(Bobs(126.5, 10, heading: 90), 1);
        c.Check(S, down.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Motion, PhantomOpcodes.Position]) && Glide([down[1]], 126.5, 10, 2),
            "and landing a step on: its motion, and a glide to its place");

        // Shown in the air.
        var (w2, link2, clock2) = World();
        Hub(link2, new PhaseLooks([Look("Bob@bravo")]));
        Hub(link2, new PhaseStates([Bobs(80, 10) with { Grounded = false }]));
        Step(w2, clock2);
        c.Check(S, Creates(w2, Ann) is [{ State: Falls }] && w2.Host.GameTo(Ann) is [{ Opcode: PhantomOpcodes.Create }],
            "a phantom first shown in the air is created falling, and nothing follows: its fall and landing play its motion");
    }

    /// <summary>Put at `x` as it lands: its velocity stopped, its motion, and its place at once.</summary>
    private static bool Put(List<(uint Opcode, byte[] Body)> m, double x, ushort teleport) =>
        m.Select(o => o.Opcode).SequenceEqual([PhantomOpcodes.Vector, PhantomOpcodes.Motion, PhantomOpcodes.Position])
        && ReadVector(m[0].Body) is { X: 0, Y: 0, Z: 0 } && Glide([m[2]], x, 10, teleport);

    /// <summary>A landing: left to its own flight while that is about over and comes down there, else put.</summary>
    private static void Landings(Checks c)
    {
        // A leap east of 1.0 seconds: `secs` after it, on the ground at `x`, `z` of a world whose ledge from x 82 is `ledge` high.
        static List<(uint Opcode, byte[] Body)> After(double secs, double x, double z = 999, double ledge = 60)
        {
            var (_, _, _, _, on) = Bob(heading: 90, before: t => t.Host.Surfaces.Add((0xA9B4, 82, 8, 95, 12, ledge)));
            on(Bobs(80, 10, heading: 90) with { Grounded = false, Jump = new PhaseVelocity(4, 0, 4.9) }, 3);
            return on(Bobs(x, 10, heading: 90, z: z), secs);
        }
        static bool Slides(List<(uint Opcode, byte[] Body)> m, double x) =>
            m.Select(o => o.Opcode).SequenceEqual([PhantomOpcodes.Motion, PhantomOpcodes.Position]) && Glide([m[1]], x, 10, 0);
        c.Check(S, Slides(After(0.75, 83), 83), "a landing a quarter of a second before its flight brings it down: left to it, then a glide");
        c.Check(S, Put(After(0.65, 82.6), 82.6, 1), "a third of a second and more before: its character met something this world does not have, so it is put where that stands");
        c.Check(S, Slides(After(3, 83), 83), "one told of long after its flight brought it down: a glide");
        c.Check(S, Slides(After(0.65, 82.4, z: 60.9, ledge: 60.9), 82.4), "on a ledge nearly a meter up, to which its flight comes down two tenths of a second sooner: left to it");
        c.Check(S, Put(After(1, 84, z: 61.5, ledge: 61.5), 84, 1), "on one a meter and a half up, which its flight never reaches: put there");

        // A fall with no jump: carried on from where the players have it.
        static List<(uint Opcode, byte[] Body)> Fallen(double x, double z, Action<TestWorld> before)
        {
            var (_, _, _, _, on) = Bob(heading: 90, before: before);
            var fast = Jogging with { ForwardSpeed = 2.0 };
            on(Bobs(80, 10, fast, heading: 90), 3);
            on(Bobs(88, 10, fast, heading: 90) with { Grounded = false }, 1);
            return on(Bobs(x, 10, heading: 90, z: z), 4);
        }
        c.Check(S, Slides(Fallen(91, 999, _ => { }), 91), "a fall of a few seconds as it ran, landing three meters on from where it left the ground: a glide from there, its run carrying it no farther meanwhile");
        c.Check(S, Put(Fallen(100, 999, _ => { }), 100, 1), "landing twelve meters on: put there");
        c.Check(S, Put(Fallen(89, 54, t => t.Host.Ground = (_, x, _) => x > 88.5 ? 54 : 60), 89, 1), "landing six meters down, which no body walks: put there, for here it may not have fallen at all");

        // What it began as it left the ground goes with its own motion a tenth of a second later.
        var (ww, _, cw, _, waves) = Bob(heading: 90);
        var off = waves(Bobs(80, 10, heading: 90, actions: [new PhaseAction(Wave)]) with { Grounded = false, Jump = new PhaseVelocity(4, 0, 4.9) }, 3);
        var flies = ww.Host.Game.Count;
        Step(ww, cw, 0.2);
        var waved = ww.Host.GameTo(Ann, flies);
        var lands = waves(Bobs(84, 10, heading: 90, actions: [new PhaseAction(Bow)]), 1);
        c.Check(S, off.Count == 2 && ReadMotion(off[0].Body).Motion.Actions.Count == 0
            && waved is [{ Opcode: PhantomOpcodes.Motion } wm] && ReadMotion(wm.Body).Motion.Actions.Select(a => a.Command).SequenceEqual([(ushort)0x0087])
            && Slides(lands, 84) && ReadMotion(lands[0].Body).Motion.Actions.Select(a => a.Command).SequenceEqual([(ushort)0x0088]),
            "a wave begun as it leaps, which would cost it its velocity as it leaves, goes with its own motion a tenth of a second later, and its landing's motion with what it begins then");
    }

    // ---- what a world publishes of its own characters' places, jumps and landings ------------------------

    private static void Leaps(Checks c)
    {
        var (w, link, clock) = World();
        Hub(link, new PhaseWatched([0xA9B4]));
        Step(w, clock);
        Step(w, clock, 1);
        var ann = w.Host.Characters[Ann];

        var mark = link.Sent.Count;
        ann.Reported = new PhasePlace(Here, 85.5, 12, 50, 180);
        Shows(w, Ann, Running);
        Step(w, clock, 0.01);
        c.Check(S, StatesSince(link, mark) is [{ Place: { X: 85.5, Heading: 180 } }],
            "a state's place and heading are where the character's client last said it stands, before the world applied it");
        ann.Reported = null;
        Shows(w, Ann, PhaseMotion.Standing);
        Step(w, clock, 1);
        Step(w, clock, 0.3);

        mark = link.Sent.Count;
        w.World.TookOff(Ann, new PhasePlace(Here, 83, 12, 50, 90));
        w.World.Jumped(Ann, new PhaseVelocity(5, 0, 6.25));
        Step(w, clock, 0.01);
        c.Check(S, StatesSince(link, mark) is [{ Grounded: false, Jump: not null, Place.X: 83 }],
            "a jump goes from where its client said it left the ground, not where the world has it");
        mark = link.Sent.Count;
        ann.Place = ann.Place!.Value with { X = 86 };
        Step(w, clock, 1);
        Step(w, clock, 0.3);
        c.Check(S, StatesSince(link, mark) is [_, ..] states && states.All(s => !s.Grounded),
            "in the air until its client says it stands again, though the world has it on the ground");
        mark = link.Sent.Count;
        w.World.Reported(Ann, new PhasePlace(Here, 89, 12.5, 50, 90), stands: true);
        Step(w, clock, 0.01);
        c.Check(S, StatesSince(link, mark) is [{ Grounded: true, Place: { X: 89, Y: 12.5 } }],
            "its landing goes at once, from where its client says it stands again");
        mark = link.Sent.Count;
        w.World.Reported(Ann, new PhasePlace(Here, 70, 12, 50, 90), stands: true);
        Step(w, clock, 0.01);
        c.Check(S, StatesSince(link, mark).Count == 0, "a client saying it stands, with no jump to end, sends nothing");

        // A client that never says it stands again: a leap of one second.
        Step(w, clock, 1);
        mark = link.Sent.Count;
        w.World.Jumped(Ann, new PhaseVelocity(4, 3, 4.9));
        Step(w, clock, 0.01);
        Step(w, clock, 1.3);
        c.Check(S, StatesSince(link, mark) is [{ Jump: not null, Place.X: 86 }], "a jump with no place from its client goes from where the world has it; and in the air");
        mark = link.Sent.Count;
        ann.Place = ann.Place!.Value with { Z = 53 };
        Step(w, clock, 0.3);
        c.Check(S, StatesSince(link, mark) is [{ Grounded: true } fb] && Math.Abs(fb.Place.X - 90) < 1e-9 && Math.Abs(fb.Place.Y - 15) < 1e-9
            && Math.Abs(fb.Place.Z - 50) < 1e-9,
            "landed half a second after its leap must be over, the world having it on the ground, where its leap would have brought it, at the height it left from");
        Step(w, clock, 1);
        ann.Place = new PhasePlace(Here, 185, 12, 50, 90);
        Step(w, clock, 1);
        mark = link.Sent.Count;
        w.World.Jumped(Ann, new PhaseVelocity(15, 0, 4.9));
        Step(w, clock, 0.01);
        ann.Place = new PhasePlace(Here, 188, 12, 51, 90);
        Step(w, clock, 1.3);
        Step(w, clock, 0.3);
        c.Check(S, StatesSince(link, mark).LastOrDefault() is { Grounded: true } edge && Math.Abs(edge.Place.X - 188) < 1e-9 && Math.Abs(edge.Place.Z - 51) < 1e-9,
            "and where its leap would take it past its block, where the world has it");
        Step(w, clock, 1);
        mark = link.Sent.Count;
        ann.OnGround = false;
        w.World.Jumped(Ann, new PhaseVelocity(0, 0, 4.9));
        Step(w, clock, 0.01);
        Step(w, clock, 2.5);
        c.Check(S, StatesSince(link, mark).All(s => !s.Grounded), "the world still having it in the air, not yet");
        mark = link.Sent.Count;
        Step(w, clock, 0.6);
        c.Check(S, StatesSince(link, mark) is [{ Grounded: true }], "but two seconds after its leap must be over, landed in any case");

        // Put somewhere: its teleport stamp moved on.
        ann.OnGround = true;
        Step(w, clock, 1);
        mark = link.Sent.Count;
        ann.TeleportStamp = 2;
        ann.Place = ann.Place!.Value with { X = 140 };
        Step(w, clock, 0.3);
        c.Check(S, link.SentPhase(mark) is [PhaseGone, PhaseLooks, .., PhaseStates { States: [{ Place.X: 140 }] }],
            "put somewhere (its teleport stamp moved on): gone where it stood, then its look and its state anew");
    }

    // ---- casts and the other motions the world plays ----------------------------------------------------------

    private static void Casts(Checks c)
    {
        var (w, link, clock) = World();
        Hub(link, new PhaseWatched([0xA9B4]));
        Step(w, clock);
        Step(w, clock, 1);
        var ann = w.Host.Characters[Ann];
        ann.Motion = PhaseMotion.Standing with { Stance = Magic };
        var mark = link.Sent.Count;
        w.World.MotionShown(Ann, new PhaseMotion(Magic, MagicPowerUp01, 2.0), []);
        Step(w, clock, 0.01);
        c.Check(S, StatesSince(link, mark) is [{ Motion: { Stance: Magic, Forward: null }, Actions: [{ Command: MagicPowerUp01, Speed: 2.0 }] }],
            "a cast's windup, played once, goes at once as one of what it began, the character standing");
        Step(w, clock, 0.3);
        mark = link.Sent.Count;
        w.World.MotionShown(Ann, new PhaseMotion(Magic, MagicHeal, 2.0), []);
        Step(w, clock, 0.01);
        c.Check(S, StatesSince(link, mark) is [{ Motion: { Stance: Magic, Forward: MagicHeal, ForwardSpeed: 2.0 }, Actions.Count: 0 }],
            "its gesture, which the world shows the players around without keeping it as the character's motion, goes at once as its motion");
        Step(w, clock, 0.3);
        mark = link.Sent.Count;
        w.World.MotionShown(Ann, new PhaseMotion(Magic, PhaseWire.Ready), []);
        Step(w, clock, 0.01);
        c.Check(S, StatesSince(link, mark) is [{ Motion: { Stance: Magic, Forward: null } }], "and standing again after it");
        Step(w, clock, 0.3);
        mark = link.Sent.Count;
        w.World.MotionShown(Ann, PhaseMotion.Standing with { Forward = RunForward, ForwardSpeed = 2.9 }, [new PhaseAction(Wave)]);
        Step(w, clock, 0.01);
        c.Check(S, StatesSince(link, mark) is [{ Motion.Forward: RunForward, Actions: [{ Command: Wave }] }],
            "the motion its own keys move it by, with what it began");

        // Shown: the gesture plays in its stance, and carries it nowhere.
        var (_, _, _, _, on) = Bob();
        var cast = on(Bobs(80, 10, new PhaseMotion(Magic, MagicHeal, 2.0)), 3);
        c.Check(S, cast is [{ Opcode: PhantomOpcodes.Motion } g] && ReadMotion(g.Body).Motion is { Stance: 0x0049, Forward: 0x0031 } gm
            && Math.Abs(gm.ForwardSpeed - 2) < 1e-6, "a phantom casting plays its gesture in its stance");
        c.Check(S, Glide(on(Bobs(80 - 2 * Ne, 10 - 2 * Ne, new PhaseMotion(Magic, MagicHeal, 2.0)), 1), 80 - 2 * Ne, 10 - 2 * Ne, 1),
            "and a gesture carries it nowhere: two meters behind it is put there at once, as for a phantom standing");
    }
    // ---- how fast a walk goes, and ground too steep to walk ---------------------------------------------

    private static void SentPace(Checks c)
    {
        // Glided a little; 0.6 seconds later its state comes again, then one five meters on.
        var (_, _, _, _, on) = Bob();
        on(Bobs(80.5, 10), 3);
        c.Check(S, on(Bobs(80.5, 10), 0.59).Count == 0, "a state handed again where it stands: nothing");
        c.Check(S, on(Bobs(80.5 + 5 * Ne, 10 + 5 * Ne), 0.01) is [{ Opcode: PhantomOpcodes.Motion } wk] && ReadWalk(wk.Body) is { Flags: 0x1EA4E } w
            && Math.Abs(w.RunRate - 5 / 0.602 / 4) < 0.02,
            "five meters 0.6 seconds after it was last sent a place, though its state came again just before: run at the rate of 0.6 seconds, never a sprint");
    }

    private static void SteepGround(Checks c)
    {
        // A mound east of x 82, rising 1.17 meters a meter: too steep to walk.
        var steep = 1 / Math.Sqrt(1 + 1.17 * 1.17);
        var (_, _, _, _, on) = Bob(heading: 0, before: t =>
        {
            t.Host.Ground = (_, x, _) => 60 + Math.Max(0, x - 82) * 1.17;
            t.Host.GroundNormal = (_, x, _, _) => x > 82 ? steep : 1.0;
        });
        var at = 60 + (85 - 82) * 1.17;
        var onto = on(Bobs(85, 10, heading: 0), 3);
        c.Check(S, onto.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.SetState, PhantomOpcodes.Position]) && ReadSetState(onto[0].Body) is { Falls: false, Exact: true }
            && Glide([onto[1]], 85, 10, 0),
            "standing a while, five meters ahead on ground too steep to walk here: told first that it falls no more, so that it stays there, then a glide, never a walk");
        c.Check(S, on(Bobs(85, 10, Jogging, heading: 0), 3) is [{ Opcode: PhantomOpcodes.Motion }], "starting to run across it: its motion");
        var slid = on(Bobs(85, 12, Jogging, heading: 0), 0.5);
        c.Check(S, Glide(slid, 85, 12, 0) && Math.Abs(ReadPosition(slid[0].Body).Place.Z - at) < 1e-4,
            "running across it at one height, half a second on: a glide to the state's place, its motion carrying it nowhere, no new teleport stamp");
        c.Check(S, Glide(on(Bobs(85, 12.1, Jogging, heading: 0), 0.5), 85, 12.1, 0),
            "a tenth of a meter on: a glide, never nothing within its way");
        c.Check(S, on(Bobs(85, 12.12, Jogging, heading: 0), 0.5).Count == 0, "under 0.05 meters: nothing");
        on(Bobs(85, 12.12, heading: 0), 0.5);
        c.Check(S, on(Bobs(80, 12.12, heading: 0), 3) is [{ Opcode: PhantomOpcodes.SetState } st, { Opcode: PhantomOpcodes.Motion } wk]
            && ReadSetState(st.Body).Falls && MovementType(wk.Body) == 7,
            "off it, five meters ahead on ground a body walks: told that it falls again, and a walk again");
        var leapt = on(Bobs(85, 12.12, heading: 0) with { Grounded = false, Jump = new PhaseVelocity(0, 0, 4.9) }, 12);
        c.Check(S, leapt.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Position, PhantomOpcodes.Motion, PhantomOpcodes.Vector]),
            "leaping over such ground it falls as before: nothing of its state");
        c.Check(S, on(Bobs(85, 12.12, heading: 0), 1).Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.SetState, PhantomOpcodes.Motion, PhantomOpcodes.Position]),
            "and landing on it, it falls no more, said before the rest");

        var (sw, sLink, sClock) = World(before: t =>
        {
            t.Host.Ground = (_, x, _) => 60 + Math.Max(0, x - 82) * 1.17;
            t.Host.GroundNormal = (_, x, _, _) => x > 82 ? steep : 1.0;
        });
        Hub(sLink, new PhaseLooks([Look("Bob@bravo")]));
        Hub(sLink, new PhaseStates([Bobs(85, 10, heading: 0)]));
        Step(sw, sClock);
        var onSlope = sw.Host.GameTo(Ann);
        c.Check(S, onSlope.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Create, PhantomOpcodes.Motion])
            && Creates(sw, Ann) is [{ State: Stays }] && ReadMotion(onSlope[1].Body).Motion is { Forward: 0x0003 },
            "first shown on ground too steep to walk here: created without gravity, so that it does not slide, then its motion, which it would play only as it met the ground");
        List<Created> First(PhaseState s)
        {
            var (w, link, clock) = World(before: t =>
            {
                t.Host.Surfaces.Add((0xA9B4, 70, 9, 72, 11, 64));
                t.Host.Ground = (_, x, _) => 60 + Math.Max(0, x - 82) * 1.17;
                t.Host.GroundNormal = (_, x, _, z) => x > 82 || z > 62 ? steep : 1.0;
            });
            Hub(link, new PhaseLooks([Look("Bob@bravo")]));
            Hub(link, new PhaseStates([s]));
            Step(w, clock);
            return Creates(w, Ann);
        }
        c.Check(S, First(Bobs(71, 10, z: 64)) is [{ State: Stays, Place.Z: 64 }], "and so on a roof that steep");
        c.Check(S, First(Bobs(81, 10, Jogging, heading: 90) with { Age = 1 }) is [{ Place.X: 81 }], "running onto such ground, it is shown where its world last said it stands, before it");
    }

    // ---- when a state that only moved goes -------------------------------------------------------------

    private static void Thresholds(Checks c)
    {
        var (w, link, clock) = World();
        Hub(link, new PhaseWatched([0xA9B4]));
        Step(w, clock);
        Step(w, clock, 1);
        var ann = w.Host.Characters[Ann];
        int After(PhasePlace now)
        {
            var mark = link.Sent.Count;
            ann.Place = now;
            Step(w, clock, 0.6);
            return StatesSince(link, mark).Count;
        }
        var at = ann.Place!.Value;
        c.Check(S, After(at with { Heading = at.Heading + 0.75 }) == 1, "turned three quarters of a degree: a state");
        c.Check(S, After(at with { Heading = at.Heading + 1.25 }) == 0, "turned half a degree more: no change");
        c.Check(S, After(at with { X = at.X + 0.04, Y = at.Y + 0.04, Heading = at.Heading + 1.25 }) == 1,
            "moved 0.057 meters, 0.04 east and 0.04 north: a state, the move measured between places");
        c.Check(S, After(at with { X = at.X + 0.07, Y = at.Y + 0.04, Heading = at.Heading + 1.25 }) == 0, "moved 0.03 meters more: no change");
    }

    // ---- turning, and changes of motion that move it nowhere ---------------------------------------------

    private static readonly PhaseMotion Turning = PhaseMotion.Standing with { Turn = 0x6500_000D };

    private static void Turns(Checks c)
    {
        var (_, _, _, _, on) = Bob(heading: 90);
        c.Check(S, on(Bobs(80, 10, Turning, heading: 90), 3) is [{ Opcode: PhantomOpcodes.Motion }], "starting to turn where it stands: its motion alone");
        c.Check(S, on(Bobs(80.6, 10, Turning, heading: 130), 0.5).Count == 0,
            "turning, a place under a meter off with another heading: nothing, never its heading alone, which the turn carries");
        c.Check(S, Glide(on(Bobs(81.8, 10, Turning, heading: 170), 0.5), 81.8, 10, 0), "turning, a place more than a meter off: a glide");
        var stop = on(Bobs(81.8, 10, heading: 200), 0.5);
        c.Check(S, stop.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Position, PhantomOpcodes.Motion])
            && Math.Abs(ReadPosition(stop[0].Body).Place.Heading - 200) < 0.01, "stopping its turn where it stands: its new heading, and its motion");
        c.Check(S, Glide(on(Bobs(81.8 + 3 * Math.Sin(200 * Math.PI / 180), 10 + 3 * Math.Cos(200 * Math.PI / 180), heading: 200), 1),
                81.8 + 3 * Math.Sin(200 * Math.PI / 180), 10 + 3 * Math.Cos(200 * Math.PI / 180), 0),
            "a second after its turn stopped, three meters ahead: a glide, never a walk");
        Arcs(c);
    }

    /// <summary>A heading, from 0 to 360.</summary>
    private static double H(double heading) => (heading % 360 + 360) % 360;

    // ---- running and turning: along the arc its turn carries it on --------------------------------------

    private static void Arcs(Checks c)
    {
        // Running east at 4.8 m a second and turning left, its turn's speed 1.5: a player's turn, 1.5
        // radians a second at speed 1, turns it 129 degrees a second.
        const double speed = 4.8;
        var turning = PhaseMotion.Standing with { Forward = RunForward, ForwardSpeed = 1.2, Turn = 0x6500_000D, TurnSpeed = -1.5 };
        var w = -1.5 * 1.5 * 180 / Math.PI;
        PhaseState At(double secs)
        {
            var (e, n) = PhantomMotion.Arc((speed, 0), w, secs);
            return Bobs(80 + e, 10 + n, turning, heading: H(90 + w * secs));
        }

        var east = PhantomMotion.Arc((4, 0), 90, 1);
        var round = PhantomMotion.Arc((4, 0), 90, 4);
        c.Check(S, Math.Abs(east.E - 4 / (Math.PI / 2)) < 1e-9 && Math.Abs(east.N + 4 / (Math.PI / 2)) < 1e-9
            && Math.Abs(round.E) < 1e-9 && Math.Abs(round.N) < 1e-9 && PhantomMotion.Arc((4, 0), 0, 2) == (8, 0),
            "running east at 4 m a second and turning right a quarter turn a second: a quarter circle in a second, south-east, and a whole one in four; not turning, straight on");

        var (_, _, _, _, on) = Bob(heading: 90);
        on(At(0), 3);
        var along = new List<(uint Opcode, byte[] Body)>();
        for (var k = 1; k <= 3; k++)
            along.AddRange(on(At(0.2 * k), 0.2));
        c.Check(S, along.Count == 0,
            "running and turning, a place each fifth of a second along the arc its turn carries it on, a quarter of a circle: nothing, as the client carries it there");
        c.Check(S, on(At(0.35), 0.2).Count == 0, "a place nearly half a second late along that arc: nothing, never pulled back");
        c.Check(S, on(At(1.0), 0.2).Count == 0, "and a fifth of a second on, where the arc goes on from where they have it: nothing");
        // Two meters out from its arc, on its right.
        var off = At(1.2);
        var h12 = (90 + w * 1.2) * Math.PI / 180;
        var aside = off.Place with { X = off.Place.X + 2 * Math.Cos(h12), Y = off.Place.Y - 2 * Math.Sin(h12) };
        var glide = on(off with { Place = aside, Age = 0.25 }, 0.2);
        var (ae, an) = PhantomMotion.Arc((speed * Math.Sin(h12), speed * Math.Cos(h12)), w, 0.25);
        c.Check(S, glide is [{ Opcode: PhantomOpcodes.Position } g] && ReadPosition(g.Body).Place is var gp
            && Math.Abs(gp.X - (aside.X + ae)) < 0.05 && Math.Abs(gp.Y - (aside.Y + an)) < 0.05 && Math.Abs(gp.Heading - H(aside.Heading + w * 0.25)) < 0.5,
            "a place two meters off its arc, a quarter of a second old: a glide to where its character is by now, a quarter of a second on along its arc and as far round");

        // However slowly it goes and however fast it turns, where the clients have it is on its way,
        // and so is every place its turn carries it through within the time a place may be late.
        var missed = new List<string>();
        foreach (var fast in new[] { 0.3, 1.25, 1.3, 2.6, 4.0, 11.6 })
            foreach (var spin in new[] { -515.0, -129.0, -86.0, -20.0, 20.0, 86.0, 129.0, 260.0, 515.0 })
                for (var secs = -0.5; secs <= 0.001; secs += 0.05)
                    if (!PhantomMotion.OnItsWay(new Course((fast, 0), spin), PhantomMotion.Arc((fast, 0), spin, secs)))
                        missed.Add($"{fast} m/s, {spin} degrees/s, {secs:0.00} s");
        c.Check(S, missed.Count == 0, "slow or fast, turning a little or round and round, a place its turn carried it through is on its way: " + string.Join("; ", missed.Take(5)));
        c.Check(S, !PhantomMotion.OnItsWay(new Course((4, 0), 86), (0, 2.8)) && !PhantomMotion.OnItsWay(new Course((4, 0), 86), PhantomMotion.Arc((4, 0), 86, 0.5)),
            "and one off that arc, or half a second ahead on it, is not");

        // Its motion table's turn: a body whose table turns it 2 radians a second at speed 1.
        var (_, _, _, _, onT) = Bob(heading: 90, before: t => t.Host.Goes = (_, _) => Strides.Human with { Turn = 2.0 });
        var wT = -1.5 * 2.0 * 180 / Math.PI;
        PhaseState AtT(double secs)
        {
            var (e, n) = PhantomMotion.Arc((speed, 0), wT, secs);
            return Bobs(80 + e, 10 + n, turning, heading: H(90 + wT * secs));
        }
        onT(AtT(0), 3);
        var alongT = new List<(uint Opcode, byte[] Body)>();
        for (var k = 1; k <= 5; k++)
            alongT.AddRange(onT(AtT(0.2 * k), 0.2));
        c.Check(S, alongT.Count == 0, "where the motion table turns a body 2 radians a second: a place each fifth of a second along that arc, nothing");

        // Its turn ends five degrees short of where the players have it by then, its run going on: its
        // place, right by its way, a quarter of a second old, as its new motion is shown a quarter late.
        var (_, _, _, _, on3) = Bob(heading: 90);
        on3(At(0), 3);
        on3(At(0.4), 0.4);
        var endHeading = H(90 + w * 0.8 + 5);
        var (pe, pn) = PhantomMotion.Arc((speed, 0), w, 0.75);
        var ended = on3(Bobs(80 + pe, 10 + pn, PhaseMotion.Standing with { Forward = RunForward, ForwardSpeed = 1.2 }, heading: endHeading) with { Age = 0.25 }, 0.4);
        c.Check(S, ended.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Position, PhantomOpcodes.Motion]) && Glide([ended[0]], 80 + pe, 10 + pn, 0)
            && Math.Abs(ReadPosition(ended[0].Body).Place.Heading - endHeading) < 0.01,
            "its turn ending, its run going on another way than they have it facing: a glide to where it stopped turning, facing its way, then its motion");

        // Stopping where its turn carried it: its place, never a walk.
        var (_, _, _, _, on2) = Bob(heading: 90);
        on2(At(0), 3);
        on2(At(0.5), 0.5);
        var (se, sn) = PhantomMotion.Arc((speed, 0), w, 1.0);
        var stop = on2(Bobs(80 + se + 0.5, 10 + sn, heading: H(90 + w)), 0.5);
        c.Check(S, stop.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Position, PhantomOpcodes.Motion]) && Glide([stop[0]], 80 + se + 0.5, 10 + sn, 0),
            "stopping half a meter past where its turn carried it: a glide to where its state says, and its motion");
    }

    private static void MotionSettles(Checks c)
    {
        void Case(string what, PhaseState s)
        {
            var (_, _, _, _, on) = Bob();
            var m = on(s, 3);
            c.Check(S, m.Select(x => x.Opcode).SequenceEqual([PhantomOpcodes.Position, PhantomOpcodes.Motion]) && Glide([m[0]], s.Place.X, s.Place.Y, 0)
                && MovementType(m[1].Body) == 0, what);
        }
        Case("standing still a while, a change of stance with a place three meters ahead: a glide and its motion, never a walk",
            Bobs(80 + 3 * Ne, 10 + 3 * Ne, PhaseMotion.Standing with { Stance = Magic }));
        Case("and an emote with a place three meters ahead: a glide and the emote, never a walk", Bobs(80 + 3 * Ne, 10 + 3 * Ne, actions: [new PhaseAction(Wave)]));
    }
}
