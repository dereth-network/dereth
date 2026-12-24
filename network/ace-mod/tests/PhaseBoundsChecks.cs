// Phasing on the world half: what is left of what another world says that no player could be, and of
// what this world's files cannot show (docs/network/03-world-behaviour.md section 11, "What a player is
// shown" and "What it holds"): speeds, loudness, scales and sizes; the commands a motion table lacks;
// a phantom that faded and is still there; and a changed shape, which makes it a new object, where its
// character is by now, at most so often, and never in the air.

namespace Dereth.Network.Harness;

internal static partial class PhaseChecks
{
    private const uint SideStep = 0x6500_000F, TurnRight = 0x6500_000D;

    // ---- how it moves and sounds ------------------------------------------------------------------------

    private static void Bounds(Checks c)
    {
        var (w, _, clock, bob, on) = Bob(heading: 0);
        var m = on(Bobs(80, 10, new PhaseMotion(PhaseWire.NonCombat, RunForward, 90, SideStep, -90, TurnRight, 90), heading: 0,
            actions: [new PhaseAction(Wave, 0), new PhaseAction(Bow, -70)]) with
        {
            Effects = [new PhaseEffect(138, 80)], Sounds = [new PhaseSound(20, -9)],
        }, 3);
        c.Check(S, m.Select(x => x.Opcode).SequenceEqual([PhantomOpcodes.Motion, PhantomOpcodes.PlayScript, PhantomOpcodes.Sound])
            && ReadMotion(m[0].Body).Motion is { Forward: 0x0007, ForwardSpeed: 6, SideSpeed: -6, TurnSpeed: 6 } fast && fast.Actions.SequenceEqual([((ushort)0x0088, -6f)]),
            "whatever speed another world says, a phantom moves, turns and acts at most six times its own; one of its motions at no speed, which would never end, is left out");
        c.Check(S, ReadPlayed(m[1].Body).Value == 1 && ReadPlayed(m[2].Body).Value == 0, "and its effects and sounds play at most at full strength, and none below nothing");
        c.Check(S, on(Bobs(80, 10, heading: 0), 0.5).Count > 0
            && on(Bobs(80, 10, Jogging with { ForwardSpeed = 0 }, heading: 0), 5).All(x => x.Opcode == PhantomOpcodes.Position), "a run at no speed is none: it stands");

        var at = w.Host.Game.Count;
        c.Check(S, on(Bobs(80, 10, heading: 0) with { Jump = new PhaseVelocity(4, 0, 6) }, 5).Count == 0, "a jump of a character that stands on the ground is none");
        Step(w, clock, 5);
        c.Check(S, w.Host.GameTo(Ann, at).All(x => IdOf(x.Body) == bob && x.Opcode is not PhantomOpcodes.Vector), "it never leaves it");
    }

    /// <summary>What a phantom plays of what this world's motion tables lack.</summary>
    private static void NotInTheTable(Checks c)
    {
        var (_, _, _, _, on) = Bob(heading: 0, before: t => t.Host.MotionsLacked.UnionWith([RunForward, Magic, MagicHeal, Wave]));
        c.Check(S, on(Bobs(80, 10, Running, heading: 0), 3).Count == 0, "a run its motion table lacks is none: it stands, as its client would leave it");
        c.Check(S, on(Bobs(80, 15, Running, heading: 0), 3) is [{ Opcode: PhantomOpcodes.Motion } walk] && MovementType(walk.Body) == 7,
            "and its places take it on, as one that stands is taken");
        var (_, _, _, _, on2) = Bob(heading: 0, before: t => t.Host.MotionsLacked.UnionWith([Magic, MagicHeal, Wave]));
        c.Check(S, on2(Bobs(80, 10, new PhaseMotion(Magic, MagicHeal, 2), heading: 0, actions: [new PhaseAction(Wave)]), 3).Count == 0,
            "a stance it lacks is the peaceful one, a gesture none, and a one-shot motion is left out");
        c.Check(S, on2(Bobs(80, 10, new PhaseMotion(Magic, RunForward, 2, SideStep), heading: 0, actions: [new PhaseAction(Bow), new PhaseAction(Wave)]), 3)
                is [{ Opcode: PhantomOpcodes.Motion } rest] && ReadMotion(rest.Body).Motion is { Stance: 0x003D, Forward: 0x0007, ForwardSpeed: 2, Side: 0x000F } r
            && r.Actions.Select(a => a.Command).SequenceEqual([(ushort)0x0088]), "and the rest goes");
    }

    // ---- how large it is ----------------------------------------------------------------------------------

    private static void Sizes(Checks c)
    {
        const uint human = 0x0200_0001, giant = 0x0200_0BB8, unread = 0x0200_0BB9, body = 0x0100_0001, tail = 0x0100_0002, tower = 0x0100_0003;
        Appearance? Shown(Appearance look, Action<TestWorld>? before = null)
        {
            var (w, link, clock) = World(before: t =>
            {
                // A human reaches two meters; the giant six, by a tail four meters out and two long.
                t.Host.Setups[human] = [new SetupPart(body, 1.0, 1), new SetupPart(body, 0.5, 1)];
                t.Host.Setups[giant] = [new SetupPart(body, 1.0, 1), new SetupPart(tail, 4.0, 1)];
                t.Host.Setups[unread] = null;
                (t.Host.Reaches[body], t.Host.Reaches[tail], t.Host.Reaches[tower]) = (1, 2, 5);
                before?.Invoke(t);
            });
            Hand(link, "Bob@bravo", 80, 10, look: look);
            Step(w, clock);
            return Creates(w, Ann) is [var m] ? new Appearance(m.Setup, m.MotionTable, m.SoundTable, null, null,
                new PhaseSubpalette[m.Subpalettes], new PhaseTexture[m.Textures], new PhasePart[m.Parts], m.Scale is float s ? Math.Round(s, 3) : null) : null;
        }
        static bool Plain(Appearance? a) => a is { Setup: human, Scale: null, Subpalettes.Count: 0, Textures.Count: 0, Parts.Count: 0 };
        var look = FakeHost.Human with { Parts = [] };
        c.Check(S, Shown(look) is { Setup: human, Textures.Count: 1, Subpalettes.Count: 1, Scale: null }, "a look no larger than a player's is shown as it is");
        c.Check(S, Shown(look with { Scale = 90 }) is { Setup: human, Textures.Count: 1, Scale: 2 } && Shown(look with { Scale = 0.01 }) is { Textures.Count: 1, Scale: 0.5 }
            && Shown(look with { Scale = 1.2 }) is { Scale: 1.2 }, "drawn at half to twice its size, whatever its world says");
        c.Check(S, Plain(Shown(look with { Setup = giant })), "a body any part of which would reach past five and a half meters is the plain human, at its own size");
        c.Check(S, Shown(look with { Setup = giant, Scale = 0.9 }) is { Setup: giant, Scale: 0.9 }, "one that is within them at the size it is drawn is shown");
        c.Check(S, Plain(Shown(look with { Setup = human, Scale = 1.9, Parts = [new PhasePart(1, tail), new PhasePart(1, tower)] })),
            "a part of another model reaches as far as that model does");
        c.Check(S, Plain(Shown(look with { Setup = unread })), "a body this world cannot measure is the plain human");
        c.Check(S, Plain(Shown(look, t => t.Host.Lacks.Add(FakeHost.Human.MotionTable))) && Plain(Shown(look with { Setup = 0x0200_0099 }, t => t.Host.Lacks.Add(0x0200_0099))),
            "so is one whose setup or motion table its files lack");
        c.Check(S, Shown(look with { Textures = [new PhaseTexture(1, 0x0500_0001, 0x0500_0002), new PhaseTexture(1, 0x0500_0001, 0x0500_0003)],
                    Parts = [new PhasePart(0, body), new PhasePart(0, 0x0100_0099)] }, t => t.Host.Lacks.UnionWith([0x0500_0003u, 0x0100_0099u, FakeHost.Human.SoundTable!.Value]))
                is { Setup: human, Textures.Count: 1, Parts.Count: 1, Subpalettes.Count: 1, SoundTable: null }, "any other id they lack is left out, and the rest is kept");

        // What it holds.
        var (w2, link2, clock2) = World(before: t =>
        {
            t.Host.Setups[Staff.Setup] = [new SetupPart(tail, 1, 1)];
            t.Host.Setups[Shield.Setup] = [new SetupPart(tower, 1, 1)];
            (t.Host.Reaches[tail], t.Host.Reaches[tower]) = (0.5, 5);
            t.Host.Lacks.UnionWith([0x0500_0003u, 0x0400_0099u]);
        });
        List<HeldMade> Holds(params PhaseHeldItem[] items)
        {
            var mark = w2.Host.Game.Count;
            Hub(link2, new PhaseHeldMessage([new PhaseHeld(A("Bob@bravo"), items)]));
            Step(w2, clock2);
            return w2.Host.GameTo(Ann, mark).Where(m => m.Opcode == PhantomOpcodes.Create).Select(m => ReadHeldCreate(m.Body)).ToList();
        }
        Hand(link2, "Bob@bravo", 80, 10);
        Step(w2, clock2);
        c.Check(S, Holds(Staff, Shield) is [{ Location: 1, Scale: null }], "an item that would reach past five and a half meters is not shown, and the rest is");
        c.Check(S, Holds(Staff with { Scale = 90 }) is [], "nor one so large at the size it is drawn");
        c.Check(S, Holds(Staff with { Scale = 0.01 }) is [{ Scale: 0.1f }] && Holds(Shield with { Scale = 0.5 }) is [{ Location: 3, Scale: 0.5f }],
            "one is drawn at a tenth to five times its size");
        c.Check(S, Holds(Staff with { Palette = 0x0400_0099, Name = "Dull Staff" }) is [{ Location: 1, Name: "Dull Staff" }], "and without the ids this world's files lack");
    }

    // ---- faded from sight -----------------------------------------------------------------------------------

    private static readonly uint[] AfreshMessages = [PhantomOpcodes.Delete, PhantomOpcodes.Create];

    private static void Fades(Checks c)
    {
        static PhaseState Plays(params uint[] effects) => Bobs(80, 10) with { Effects = effects.Select(e => new PhaseEffect(e)).ToList() };
        void Case(string what, PhaseState fades)
        {
            var (w, _, clock, bob, on) = Bob();
            var played = on(fades, 1);
            var mark = w.Host.Game.Count;
            Step(w, clock, 4.9);
            var before = w.Host.Game.Count - mark;
            Step(w, clock, 0.2);
            var afresh = w.Host.GameTo(Ann, mark);
            Step(w, clock, 20);
            c.Check(S, played.Count == 1 && before == 0 && afresh.Select(m => m.Opcode).SequenceEqual(AfreshMessages) && afresh.Take(2).All(m => IdOf(m.Body) == bob)
                && w.Host.GameTo(Ann, mark).Count == afresh.Count, $"{what} plays, and a phantom still there five seconds later is created afresh, once, so that nobody is left unseen");
        }
        Case("a recall's fade", Plays(116));
        Case("a log out's", Plays(89));
        Case("one gone from sight already", Plays(118));
        Case("entering a portal", Bobs(80, 10, actions: [new PhaseAction(0x1000_00A0)]));

        var (w2, link2, clock2, _, on2) = Bob();
        on2(Plays(116), 1);
        on2(Plays(117), 1);
        on2(Plays(116, 117), 1);
        on2(Plays(138), 1);
        var mark2 = w2.Host.Game.Count;
        Step(w2, clock2, 10);
        c.Check(S, w2.Host.Game.Count == mark2, "one its world brought back meanwhile, or that played any other effect, is not");
        on2(Plays(116), 1);
        Hub(link2, new PhaseGone([A("Bob@bravo")]));
        mark2 = w2.Host.Game.Count;
        Step(w2, clock2, 1);
        Step(w2, clock2, 10);
        c.Check(S, w2.Host.GameTo(Ann, mark2) is [{ Opcode: PhantomOpcodes.Delete }], "and one that left as it faded, as a recall takes it, is gone");
    }

    // ---- another shape ---------------------------------------------------------------------------------------

    private static void Afresh(Checks c)
    {
        var (w, link, clock, bob, on) = Bob(heading: 90);
        List<(uint Opcode, byte[] Body)> Looks(Appearance a, double secs = 0.01)
        {
            var mark = w.Host.Game.Count;
            Hub(link, new PhaseLooks([Look("Bob@bravo", a)]));
            Step(w, clock, secs);
            return w.Host.GameTo(Ann, mark);
        }
        Hub(link, new PhaseHeldMessage([new PhaseHeld(A("Bob@bravo"), [Staff])]));
        Step(w, clock);
        var staff = IdOf(w.Host.GameTo(Ann)[^1].Body);
        on(Bobs(80, 10, Jogging, heading: 90), 3);
        Step(w, clock, 1);
        var tall = FakeHost.Human with { Setup = 0x0200_004E };
        var made = Looks(tall);
        c.Check(S, made.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Delete, PhantomOpcodes.Delete, PhantomOpcodes.Create, PhantomOpcodes.Create])
            && IdOf(made[0].Body) == staff && IdOf(made[1].Body) == bob && ReadCreate(made[2].Body) is { Setup: 0x0200_004E, Motion.Forward: 0x0007 } now
            && now.Id == bob && Math.Abs(now.Place.X - 84.04) < 0.02,
            "a phantom whose shape changed is a new object: what it holds and itself deleted, both created again where its character is by now, in its motion");
        var newStaff = made.Count == 4 ? ReadHeldCreate(made[3].Body) : null;
        c.Check(S, newStaff is not null && newStaff.Id != staff && newStaff.Parent == bob && ReadCreate(made[2].Body).Children is [var child] && child.Id == newStaff.Id,
            "what it holds under a new id, so that no client takes it for the one deleted");
        c.Check(S, on(Bobs(84, 10, Jogging, heading: 90), 0.1).Count == 0, "and it runs on, sent nothing more");
        on(Bobs(84, 10, heading: 90), 0.1);

        // At most every five seconds: the look it has by then.
        var waits = Looks(tall with { Setup = 0x0200_004F }, 1).Count + Looks(tall with { Scale = 1.2 }, 1).Count + Looks(tall with { SoundTable = 0x2000_0002, Scale = 1.3 }, 2.7).Count;
        var at = w.Host.Game.Count;
        Step(w, clock, 0.2);
        c.Check(S, waits == 0 && Creates(w, Ann, at).Take(1).ToList() is [{ Setup: 0x0200_004E, SoundTable: 0x2000_0002, Scale: float s }] && Math.Abs(s - 1.3) < 1e-6,
            "changed again within five seconds, it waits for them to pass, then takes its latest look at once");
        at = w.Host.Game.Count;
        Step(w, clock, 20);
        c.Check(S, w.Host.Game.Count == at, "and no more");
        var back = Looks(tall, 1).Count;
        waits = Looks(tall with { Setup = 0x0200_004F }, 1).Count + Looks(tall, 1).Count;
        at = w.Host.Game.Count;
        Step(w, clock, 10);
        c.Check(S, back == 4 && waits == 0 && w.Host.Game.Count == at, "a shape that changes and is as it was before those pass changes nothing");

        // What else makes it another object, and what does not.
        foreach (var (what, look) in new[]
                 {
                     ("motion table", tall with { MotionTable = 0x0900_0002 }), ("sound table", tall with { SoundTable = null }),
                     ("table of effects", tall with { EffectTable = 0x3400_0005 }), ("scale", tall with { Scale = 0.9 }),
                 })
        {
            var became = Looks(look);
            Step(w, clock, 10);
            c.Check(S, became.Count == 4 && Looks(tall).Count == 4, $"another {what} makes it a new object");
            Step(w, clock, 10);
        }
        c.Check(S, Looks(tall with { Palette = 0x0400_0001, Subpalettes = [], Textures = [], Parts = [new PhasePart(1, 0x0100_0E5D)] }) is [{ Opcode: PhantomOpcodes.ObjDesc } d]
            && IdOf(d.Body) == bob, "its colors, textures and parts are told of the one it is");
        c.Check(S, Looks(tall with { Palette = 0x0400_0001, Subpalettes = [], Textures = [], Parts = [new PhasePart(1, 0x0100_0E5D)] }).Count == 0, "and the look it has already, not at all");

        // One whose character went, handed again a moment later (a portal across the block, say): shown at
        // once, as a new object. How often a world may do so is the hub's to pace.
        var (w2, link2, clock2) = World();
        Hand(link2, "Bob@bravo", 80, 10);
        Step(w2, clock2);
        var again = new List<int>();
        for (var i = 0; i < 3; i++)
        {
            var before = w2.Host.Game.Count;
            Hub(link2, new PhaseGone([A("Bob@bravo")]));
            Step(w2, clock2, 0.25);
            Hand(link2, "Bob@bravo", 120, 10);
            Step(w2, clock2, 0.3);
            again.Add(Creates(w2, Ann, before).Count);
        }
        c.Check(S, again.SequenceEqual([1, 1, 1]), $"one whose character went and is handed again a moment later is shown again at once, each time ({string.Join(", ", again)})");
    }

    private static void AfreshInTheAir(Checks c)
    {
        void Case(string what, Action<MemoryLink> changes, PhaseState? fades = null)
        {
            var (w, link, clock, _, on) = Bob(heading: 90);
            var leap = Bobs(80, 10, heading: 90) with { Grounded = false, Jump = new PhaseVelocity(4, 0, 9.8) };
            on(fades is null ? leap : leap with { Effects = fades.Effects }, 3);
            changes(link);
            var owed = w.Host.Game.Count;
            Step(w, clock, 0.2);
            c.Check(S, w.Host.GameTo(Ann, owed) is [{ Opcode: PhantomOpcodes.Motion }], $"{what} in the air: its own motion a tenth of a second after it left, as any that leaps");
            var mark = w.Host.Game.Count;
            Step(w, clock, 1);
            on(Bobs(84, 10, heading: 90, z: 1_004) with { Grounded = false }, 0.5);
            Step(w, clock, 5);
            c.Check(S, w.Host.GameTo(Ann, mark).Count == 0, $"{what} in the air: it flies on, sent nothing, however long");
            Hub(link, new PhaseStates([Bobs(90, 10, heading: 90)]));
            Step(w, clock, 0.01);
            Step(w, clock, 0.01);
            var landed = w.Host.GameTo(Ann, mark);
            c.Check(S, landed.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Motion, PhantomOpcodes.Position, .. AfreshMessages])
                && ReadCreate(landed[3].Body) is { State: Falls, Place.X: 90 },
                $"{what}: once it has landed, its landing first, then it is created afresh where it landed");
            Step(w, clock, 20);
            c.Check(S, w.Host.GameTo(Ann, mark).Count == landed.Count, $"{what}: once, and nothing of its flight after");
        }
        Case("a phantom that takes another shape", link => Hub(link, new PhaseLooks([Look("Bob@bravo", FakeHost.Human with { Scale = 1.2 })])));
        Case("a phantom that fades", _ => { }, Bobs(80, 10) with { Effects = [new PhaseEffect(116)] });
    }
}
