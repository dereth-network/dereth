// Phasing on the world half, continued: how fast a world's states go (a change of motion at once,
// all of one character's at most five a second, nothing it began lost to the pace, what it shares
// of itself); where a phantom stands (at its own height on what this world has there, never below
// the ground, hidden only inside a room at that height); the effects and sounds it plays; examining
// it; local lines both ways; and phantoms seen in a fight and by player killers as by anyone.
// PhaseMotionChecks.cs holds how phantoms move, jump and cast.

namespace Dereth.Network.Harness;

internal static partial class PhaseChecks
{
    private const uint Bow = 0x1300_0088;

    private static readonly PhaseMotion Running = PhaseMotion.Standing with { Forward = RunForward, ForwardSpeed = 2.9 };

    private static List<PhaseState> StatesSince(MemoryLink link, int mark) =>
        link.SentPhase(mark).OfType<PhaseStates>().SelectMany(s => s.States).ToList();

    /// <summary>The game messages `character` was sent from the `from`th on, but creations and deletions.</summary>
    private static List<(uint Opcode, byte[] Body)> Moves(TestWorld w, uint character, int from) =>
        w.Host.GameTo(character, from).Where(g => g.Opcode is not (PhantomOpcodes.Create or PhantomOpcodes.Delete)).ToList();

    /// <summary>A walk (`Movement_SetObjectMovement`, movement type 7) as the client reads it.</summary>
    private sealed record Walk(uint Id, byte Type, ushort Style, uint Cell, float X, float Y, float Z, uint Flags, float ToObject,
        float Fail, float Speed, float Threshold, float Heading, float RunRate, bool Exact);

    private static Walk ReadWalk(byte[] b)
    {
        var r = new BinaryReader(new MemoryStream(b));
        var id = r.ReadUInt32();
        r.ReadUInt16();
        r.ReadUInt16();
        r.ReadUInt16();
        r.ReadByte();
        Align(r);
        var type = r.ReadByte();
        r.ReadByte();
        var style = r.ReadUInt16();
        var cell = r.ReadUInt32();
        float x = r.ReadSingle(), y = r.ReadSingle(), z = r.ReadSingle();
        var flags = r.ReadUInt32();
        var dto = r.ReadSingle();
        r.ReadSingle();
        float fail = r.ReadSingle(), speed = r.ReadSingle(), threshold = r.ReadSingle(), heading = r.ReadSingle(), rate = r.ReadSingle();
        return new Walk(id, type, style, cell, x, y, z, flags, dto, fail, speed, threshold, heading, rate, r.BaseStream.Position == b.Length);
    }

    /// <summary>The movement type of a `Movement_SetObjectMovement` body: 0 for a motion, 7 for a walk to a place.</summary>
    private static byte MovementType(byte[] b) => b[12];

    /// <summary>A position event's teleport stamp.</summary>
    private static ushort TeleportOf(byte[] b) => BitConverter.ToUInt16(b, b.Length - 4);

    private static (uint Id, float X, float Y, float Z, bool Exact) ReadVector(byte[] b) =>
        (BitConverter.ToUInt32(b, 0), BitConverter.ToSingle(b, 4), BitConverter.ToSingle(b, 8), BitConverter.ToSingle(b, 12), b.Length == 32);

    private static (uint Id, uint Type, float Value, bool Exact) ReadPlayed(byte[] b) =>
        (BitConverter.ToUInt32(b, 0), BitConverter.ToUInt32(b, 4), BitConverter.ToSingle(b, 8), b.Length == 12);

    /// <summary>
    /// An appraisal as the client reads it: the id, its flags and success, its numbers, texts and
    /// data ids, and its creature profile.
    /// </summary>
    private sealed record Appraised(uint Id, uint Flags, uint Success, List<(uint Key, uint Value)> Ints, List<(uint Key, string Value)> Strings,
        List<(uint Key, uint Value)> DataIds, uint ProfileFlags, uint Health, uint HealthMax, bool Exact);

    /// <summary>A woman's face: the textures of her eyes, nose and mouth and the palettes of her eyes, hair and skin.</summary>
    private static readonly PhaseFace HerFace = new(0x0500_106C, 0x0500_1080, 0x0500_10B5, 0x0400_04AE, 0x0400_1FD8, 0x0400_02BA);

    /// <summary>
    /// <see cref="HerFace"/> as an appraisal's data ids, in the order the client hashes them (the key
    /// modulo eight buckets): 16 the eyes' palette, 9, 10 and 11 the textures of the eyes, nose and
    /// mouth, 17 the skin's palette and 15 the hair's.
    /// </summary>
    private static readonly (uint Key, uint Value)[] HerFaceIds =
        [(16u, 0x0400_04AEu), (9u, 0x0500_106Cu), (17u, 0x0400_02BAu), (10u, 0x0500_1080u), (11u, 0x0500_10B5u), (15u, 0x0400_1FD8u)];

    private static Appraised ReadAppraisal(byte[] b)
    {
        var r = new BinaryReader(new MemoryStream(b));
        var id = r.ReadUInt32();
        var flags = r.ReadUInt32();
        var success = r.ReadUInt32();
        var ints = new List<(uint, uint)>();
        var strings = new List<(uint, string)>();
        var dids = new List<(uint, uint)>();
        if ((flags & 0x01) != 0)
        {
            int n = r.ReadUInt16();
            r.ReadUInt16();
            for (var i = 0; i < n; i++)
                ints.Add((r.ReadUInt32(), r.ReadUInt32()));
        }
        if ((flags & 0x08) != 0)
        {
            int n = r.ReadUInt16();
            r.ReadUInt16();
            for (var i = 0; i < n; i++)
                strings.Add((r.ReadUInt32(), Payload.ReadString16L(r)));
        }
        if ((flags & 0x1000) != 0)
        {
            int n = r.ReadUInt16();
            r.ReadUInt16();
            for (var i = 0; i < n; i++)
                dids.Add((r.ReadUInt32(), r.ReadUInt32()));
        }
        uint pf = 0, h = 0, hm = 0;
        if ((flags & 0x100) != 0)
        {
            pf = r.ReadUInt32();
            h = r.ReadUInt32();
            hm = r.ReadUInt32();
        }
        return new Appraised(id, flags, success, ints, strings, dids, pf, h, hm, r.BaseStream.Position == b.Length);
    }

    // ---- how fast a world's states go -----------------------------------------------------------------

    private static void Pace5(Checks c)
    {
        var (w, link, clock) = World();
        Hub(link, new PhaseWatched([0xA9B4]));
        Step(w, clock);
        Step(w, clock, 1);
        var ann = w.Host.Characters[Ann];

        var mark = link.Sent.Count;
        Shows(w, Ann, Running);
        Step(w, clock, 0.01);
        c.Check(S, StatesSince(link, mark) is [{ Motion.Forward: RunForward }],
            "a change of motion goes at once, at the next turn of the world's loop rather than the next look over everyone");

        // A tap of the key: let go a twentieth of a second later, a little way on.
        mark = link.Sent.Count;
        ann.Place = ann.Place!.Value with { X = 84.3 };
        Shows(w, Ann, PhaseMotion.Standing);
        Step(w, clock, 0.05);
        var held = StatesSince(link, mark).Count;
        Step(w, clock, 0.2);
        c.Check(S, held == 0 && StatesSince(link, mark) is [var stop] && stop.Motion.Forward is null && Math.Abs(stop.Place.X - 84.3) < 1e-9,
            "a stop a twentieth of a second after the start waits for its moment, a fifth of a second after the last state, then goes");

        Step(w, clock, 1);
        mark = link.Sent.Count;
        for (var i = 0; i < 40; i++)
        {
            Shows(w, Ann, i % 2 == 0 ? Running : PhaseMotion.Standing);
            Step(w, clock, 0.05);
        }
        var many = StatesSince(link, mark).Count;
        c.Check(S, many is >= 8 and <= 11, $"forty changes of motion in two seconds go as at most five states a second ({many})");

        Step(w, clock, 1);
        mark = link.Sent.Count;
        Shows(w, Ann, PhaseMotion.Standing, new PhaseAction(Wave));
        Step(w, clock, 0.01);
        Shows(w, Ann, PhaseMotion.Standing, new PhaseAction(Bow));
        w.World.EffectPlayed(Ann, new PhaseEffect(138));
        Step(w, clock, 0.05);
        w.World.SoundPlayed(Ann, new PhaseSound(90, 0.75));
        w.World.EffectPlayed(Ann, new PhaseEffect(82, 0.5));
        Step(w, clock, 0.05);
        Step(w, clock, 0.2);
        var begun = StatesSince(link, mark);
        c.Check(S, begun.SelectMany(s => s.Actions).Select(a => a.Command).SequenceEqual([Wave, Bow])
            && begun.SelectMany(s => s.Effects).SequenceEqual([new PhaseEffect(138), new PhaseEffect(82, 0.5)])
            && begun.SelectMany(s => s.Sounds).SequenceEqual([new PhaseSound(90, 0.75)]),
            "actions, effects and sounds begun faster than the pace all go, in order, each once");
        mark = link.Sent.Count;
        w.World.EffectPlayed(Ann, new PhaseEffect(138, 1.0));
        w.World.SoundPlayed(Ann, new PhaseSound(0));
        Step(w, clock, 0.3);
        c.Check(S, StatesSince(link, mark).SelectMany(s => s.Effects).SequenceEqual([new PhaseEffect(138)])
            && StatesSince(link, mark).All(s => s.Sounds.Count == 0),
            "an intensity of 1 is left out, and a sound of 0 is none");

        // A jump, the flight and the landing.
        Step(w, clock, 1);
        mark = link.Sent.Count;
        ann.OnGround = false;
        w.World.Jumped(Ann, new PhaseVelocity(30, -5, 6.25));
        Step(w, clock, 0.01);
        c.Check(S, StatesSince(link, mark) is [{ Grounded: false, Jump: { } j }] && j == new PhaseVelocity(20, -5, 6.25),
            "a jump goes at once, the character in the air, its velocity held to twenty meters a second on each axis");
        mark = link.Sent.Count;
        ann.Place = ann.Place!.Value with { X = 86 };
        Step(w, clock, 0.6);
        c.Check(S, StatesSince(link, mark).Count == 0, "while it flies its places go no oftener than each second");
        Step(w, clock, 0.4);
        var air = StatesSince(link, mark);
        c.Check(S, air is [{ Grounded: false, Jump: null }], "and say it is in the air, and jump no second time");
        Step(w, clock, 0.3);
        mark = link.Sent.Count;
        ann.OnGround = true;
        w.World.Reported(Ann, ann.Place!.Value, stands: true);
        Step(w, clock, 0.01);
        c.Check(S, StatesSince(link, mark) is [{ Grounded: true }], "landing goes at once when its client says it stands again, though it moved no farther");

        // What the world shares of it.
        var (w2, link2, clock2) = World();
        Hub(link2, new PhaseWatched([0xA9B4]));
        Step(w2, clock2);
        var sent = link2.SentPhase();
        var lookAt = sent.FindIndex(m => m is PhaseLooks);
        var detailsAt = sent.FindIndex(m => m is PhaseDetailsMessage);
        var stateAt = sent.FindIndex(m => m is PhaseStates);
        c.Check(S, lookAt >= 0 && detailsAt > lookAt && stateAt > detailsAt
            && sent[detailsAt] is PhaseDetailsMessage { Details: [var d] } && d == new PhaseDetails(A("Ann@alpha"), 126, 1, 2, "the Bloodletter"),
            "a character's details go after its look and before its state: its level, heritage, gender and title");
        var mark2 = link2.Sent.Count;
        void ReadAgain()
        {
            w2.World.LookChanged(Ann);
            Step(w2, clock2);
        }
        ReadAgain();
        c.Check(S, link2.SentPhase(mark2).OfType<PhaseDetailsMessage>().Count() == 0, "unchanged, they go once");
        w2.Host.Characters[Ann].Details = new SharedDetails(127, 1, 2, "the <Hidden> One");
        ReadAgain();
        c.Check(S, link2.SentPhase(mark2).OfType<PhaseDetailsMessage>().SelectMany(m => m.Details).ToList() is [{ Level: 127, Title: null }],
            "changed, they go again; a title the network may not show is left out");
        mark2 = link2.Sent.Count;
        var five = new SharedFace(0x106C, 0x1080, 0x10B5, 0x04AE, 0x1FD8, null);
        w2.Host.Characters[Ann].Details = new SharedDetails(127, 1, 2, null, five);
        ReadAgain();
        c.Check(S, link2.SentPhase(mark2).OfType<PhaseDetailsMessage>().Count() == 0,
            "five of a face's six ids: no face, and nothing else changed, so nothing sent");
        w2.Host.Characters[Ann].Details = new SharedDetails(127, 1, 2, null, five with { SkinPalette = 0x02BA });
        ReadAgain();
        c.Check(S, link2.SentPhase(mark2).OfType<PhaseDetailsMessage>().SelectMany(m => m.Details).ToList() is [{ Level: 127, Face: var face }]
                && face == HerFace,
            "all six: the face goes, whole, each id of its kind");
        mark2 = link2.Sent.Count;
        w2.Host.Characters[Ann].Details = new SharedDetails(127, 1, 2, null, five with { SkinPalette = 0x0200_0001 });
        ReadAgain();
        c.Check(S, link2.SentPhase(mark2).OfType<PhaseDetailsMessage>().SelectMany(m => m.Details).ToList() is [{ Level: 127, Face: null }],
            "a face with an id of another kind goes no more");
        mark2 = link2.Sent.Count;
        w2.Host.Characters[Ann].Details = new SharedDetails(0, 99, 7, null);
        ReadAgain();
        c.Check(S, link2.SentPhase(mark2).OfType<PhaseDetailsMessage>().Count() == 0, "a world that shares nothing within the bounds sends no details");
    }

    // ---- where a phantom stands -------------------------------------------------------------------------

    private static void Heights(Checks c)
    {
        var (w, link, clock) = World();
        // A building whose room is from 60 to 74 meters, its roof at 75; and a ledge half a meter over a step.
        w.Host.Rooms.Add((0xA9B4, 70, 0, 90, 20, 60, 74));
        w.Host.Surfaces.Add((0xA9B4, 70, 0, 90, 20, 75));
        w.Host.Surfaces.Add((0xA9B4, 40, 30, 50, 40, 60.45));
        var at = new Dictionary<string, (double X, double Y, double Z)>
        {
            ["Bob"] = (80, 10, 75), ["Dee"] = (81, 10, 64), ["Eve"] = (30, 30, 40), ["Fay"] = (31, 30, 70), ["Gus"] = (82, 10, 84.5), ["Hal"] = (83, 10, 90),
            ["Ida"] = (32, 30, 900), ["Joe"] = (33, 30, 60.04), ["Kay"] = (45, 35, 60.1), ["Lou"] = (45, 36, 60.3),
        };
        Hub(link, new PhaseLooks(at.Keys.Select(n => Look(n + "@bravo")).ToList()));
        Hub(link, new PhaseStates(at.Select(a => State(a.Key + "@bravo", a.Value.X, a.Value.Y, z: a.Value.Z)).ToList()));
        Step(w, clock);
        var made = Creates(w, Ann).ToDictionary(m => m.Name.Split('@')[0], m => Math.Round(m.Place.Z, 3));
        c.Check(S, made.GetValueOrDefault("Bob") == 75, "a character on a roof this world has too stands on it, at its own height");
        c.Check(S, !made.ContainsKey("Dee"), "inside one of this world's rooms at its own height, it is not shown");
        c.Check(S, made.GetValueOrDefault("Eve") == 60, "never below this world's ground");
        c.Check(S, made.GetValueOrDefault("Fay") == 60, "over nothing this world has to stand on, on its ground");
        c.Check(S, made.GetValueOrDefault("Gus") == 75, "within ten meters over this world's roof, on the roof");
        c.Check(S, !made.ContainsKey("Hal"), "farther over it, not on the ground under its floor: it is not shown");
        c.Check(S, made.GetValueOrDefault("Ida") == 60, "a mile up, on this world's ground");
        c.Check(S, made.GetValueOrDefault("Joe") == 60, "a hand's breadth over the ground, on it");
        c.Check(S, made.GetValueOrDefault("Kay") == 60 && made.GetValueOrDefault("Lou") == 60.45,
            "beside a step a little over it, on what is nearer its own height: the ground, or the step");
        c.Check(S, w.Host.Drops.Contains(75) && w.Host.Drops.Contains(70) && !w.Host.Drops.Contains(40) && !w.Host.Drops.Contains(60.04),
            "the world is asked what stands under a character above its ground, and not of one on it");
        var bob = w.World.PhantomsShownTo(Ann).Single(i => w.World.StandInFor(i)?.ToString() == "Bob@bravo");
        var (mark, shown) = (w.Host.Game.Count, w.World.PhantomsShownTo(Ann).Count);
        Hub(link, new PhaseStates([State("Bob@bravo", 80, 10, z: 61)]));
        Step(w, clock);
        c.Check(S, Deletes(w, Ann, mark).SequenceEqual([bob]) && w.World.PhantomsShownTo(Ann).Count == shown - 1,
            "stepping down from the roof into the room, it is no longer shown");
    }

    // ---- effects and sounds --------------------------------------------------------------------------------

    private static void Effects(Checks c)
    {
        var (w, link, clock) = World(before: t => t.Host.Lacks.UnionWith([0x3400_0099u, 0x2000_0099u]));
        Hand(link, "Bob@bravo", 80, 10);
        Hand(link, "Dee@bravo", 81, 10, look: FakeHost.Human with { EffectTable = 0x3400_0099, SoundTable = 0x2000_0099 });
        Step(w, clock);
        var bob = w.World.PhantomsShownTo(Ann).First(i => w.World.StandInFor(i)?.ToString() == "Bob@bravo");
        var at = w.Host.Game.Count;
        Hub(link, new PhaseStates([State("Bob@bravo", 80, 10) with
        {
            Effects = [new PhaseEffect(138), new PhaseEffect(82, 0.5)],
            Sounds = [new PhaseSound(90, 0.75)],
        }]));
        Step(w, clock, 0.01);
        var played = Moves(w, Ann, at);
        c.Check(S, played.Select(x => x.Opcode).SequenceEqual([PhantomOpcodes.PlayScript, PhantomOpcodes.PlayScript, PhantomOpcodes.Sound])
            && ReadPlayed(played[0].Body) is { Exact: true, Type: 138, Value: 1f } e0 && e0.Id == bob
            && ReadPlayed(played[1].Body) is { Type: 82, Value: 0.5f } && ReadPlayed(played[2].Body) is { Exact: true, Type: 90, Value: 0.75f },
            "the effects and sounds a state brings play on the phantom, in order, each at its intensity or volume");
        at = w.Host.Game.Count;
        Hub(link, new PhaseStates([State("Dee@bravo", 81, 10) with { Effects = [new PhaseEffect(138)], Sounds = [new PhaseSound(90)] }]));
        Step(w, clock, 0.01);
        c.Check(S, Moves(w, Ann, at).Count == 0, "a phantom whose tables this world's files lack plays none");
        c.Check(S, PhantomMessages.ReadPlayed(Concat(0xF755, PhantomMessages.PlayScript(0x5000_0002, new PhaseEffect(138, 0.25))))
                is (0xF755, 0x5000_0002, 138, 0.25)
            && PhantomMessages.ReadPlayed(Concat(0xF750, PhantomMessages.Sound(0x5000_0002, new PhaseSound(90)))) is (0xF750, 0x5000_0002, 90, 1.0)
            && PhantomMessages.ReadPlayed(Concat(0xF74C, new byte[12])) is null && PhantomMessages.ReadPlayed(new byte[8]) is null,
            "an effect or a sound the world sends the players around reads back as the object, its type and its intensity");
        c.Check(S, StandIns.MayBePlayer(0x5000_0001) && !StandIns.MayBePlayer(0x6000_0001) && !StandIns.MayBePlayer(0x8000_1234),
            "a player's id is told from a stand-in's and another object's");
    }

    private static byte[] Concat(uint opcode, byte[] body) => [.. BitConverter.GetBytes(opcode), .. body];

    // ---- examining a phantom -------------------------------------------------------------------------------

    private static void Examine(Checks c)
    {
        var (w, link, clock) = World();
        Hand(link, "Bob@bravo", 80, 10);
        Hand(link, "Dee@bravo", 81, 10);
        Hub(link, new PhaseDetailsMessage([new PhaseDetails(A("Bob@bravo"), 126, 1, 2, "the Bloodletter")]));
        Step(w, clock);
        var ids = w.World.PhantomsShownTo(Ann).ToDictionary(i => w.World.StandInFor(i)!.ToString());
        var shown = w.Host.Shown.Count;
        c.Check(S, w.World.AppraisePhantom(Ann, ids["Bob@bravo"]) && w.Host.Events is [(Ann, 0xC9, var body)]
            && w.Host.Shown.Count == shown, "examining a phantom is the network's: an appraisal, and no refusal");
        var a = ReadAppraisal(w.Host.Events[0].Body);
        c.Check(S, a.Exact && a.Id == ids["Bob@bravo"] && a.Flags == 0x09 && a.Success == 1,
            "the appraisal names the phantom, holds numbers and texts, is successful and has no creature profile, so the client shows an item's page");
        c.Check(S, a.Strings.SequenceEqual([(4u, "Aluvian"), (52u, "Bob"), (5u, "the Bloodletter"), (15u, "This player is on another world.\nWorld: BRAVO")]),
            "titled with its character's name, its text two lines naming its world, with its title and its heritage group by this world's name, in the order the client hashes them");
        c.Check(S, a.Ints.SequenceEqual([(113u, 2u), (25u, 126u)]),
            "its gender and level, and never its heritage group's number, which an item's page reads as a requirement");
        c.Check(S, w.World.AppraisePhantom(Ann, ids["Dee@bravo"]) && ReadAppraisal(w.Host.Events[1].Body) is
            {
                Exact: true, Flags: 0x08, Success: 1, Ints.Count: 0,
            } d && d.Strings.SequenceEqual([(52u, "Dee"), (15u, "This player is on another world.\nWorld: BRAVO")]),
            "a character whose world shares nothing: the page's title and text alone");
        w.Host.Heritages.Clear();
        c.Check(S, w.World.AppraisePhantom(Ann, ids["Bob@bravo"]) && ReadAppraisal(w.Host.Events[2].Body) is { Exact: true } u
            && u.Strings.All(s => s.Key != 4) && u.Ints.All(i => i.Key != 188), "a heritage group this world's files do not name is left out");
        c.Check(S, a.DataIds.Count == 0 && (a.Flags & 0x1000) == 0, "its world shares no face: no data ids");
        c.Check(S, !w.World.AppraisePhantom(Ann, Cy) && !w.World.AppraisePhantom(Ann, 0x6FFF_0000) && w.Host.Events.Count == 3,
            "examining anything else is the world's");
        Hub(link, new PhaseDetailsMessage([new PhaseDetails(A("Bob@bravo"), 126, 1, 2, "the Bloodletter", HerFace)]));
        Step(w, clock);
        w.Host.Heritages[1] = "Aluvian";
        c.Check(S, w.World.AppraisePhantom(Ann, ids["Bob@bravo"]) && ReadAppraisal(w.Host.Events[^1].Body) is { Exact: true } f
            && f.Flags == 0x1009 && f.Success == 1 && f.DataIds.SequenceEqual(HerFaceIds) && f.Ints.SequenceEqual(a.Ints)
            && f.Strings.SequenceEqual(a.Strings),
            "its face as data ids 9, 10 and 11 (the textures of its eyes, nose and mouth) and 15, 16 and 17 (the palettes of its hair, eyes and skin), in the order the client hashes them, and nothing else changed");
        var refused = w.Host.Shown.Count;
        c.Check(S, w.World.RefusePhantom(Ann, ids["Bob@bravo"]) && w.Host.Shown.Count == refused + 1, "every other request naming it is still refused");
    }

    // ---- local lines -----------------------------------------------------------------------------------------

    private static void LinesOut(Checks c)
    {
        var (w, link, clock) = World();
        Hub(link, new PhaseWatched([0xA9B4]));
        Step(w, clock);
        List<PhaseSay> Lines(int from) => link.SentPhase(from).OfType<PhaseSay>().ToList();
        var mark = link.Sent.Count;
        w.World.LocalSaid(Ann, PhaseSpeech.Say, "evening all");
        w.World.LocalSaid(Ann, PhaseSpeech.Emote, "waves at the crowd.");
        w.World.LocalSaid(Ann, PhaseSpeech.SoulEmote, "bows deeply.");
        Step(w, clock, 0.01);
        c.Check(S, Lines(mark).Select(l => (l.Who.ToString(), l.How, l.Text)).SequenceEqual([("Ann@alpha", PhaseSpeech.Say, "evening all"),
            ("Ann@alpha", PhaseSpeech.Emote, "waves at the crowd."), ("Ann@alpha", PhaseSpeech.SoulEmote, "bows deeply.")]),
            "a phased character's lines aloud, text emotes and soul emotes go to the hub as it says them, as said");
        mark = link.Sent.Count;
        w.World.LocalSaid(Ann, PhaseSpeech.Say, new string('x', 300));
        Step(w, clock, 0.01);
        c.Check(S, Lines(mark) is [{ Text.Length: 255 }], "a line longer than the client's chat entry takes is cut to 255 characters");
        Step(w, clock, 1);
        mark = link.Sent.Count;
        w.World.LocalSaid(Ann, PhaseSpeech.Say, "first");
        Shows(w, Ann, PhaseMotion.Standing, new PhaseAction(Wave));
        Step(w, clock, 0.01);
        var sent = link.SentPhase(mark);
        c.Check(S, sent.FindIndex(m => m is PhaseSay) is >= 0 and var li && sent.FindIndex(m => m is PhaseStates) > li,
            "a line goes ahead of the states waiting with it");
        void None(string what, Action<TestWorld> how, Action<TestWorld> back)
        {
            how(w);
            Step(w, clock, 0.3);
            var m = link.Sent.Count;
            w.World.LocalSaid(Ann, PhaseSpeech.Say, "not heard");
            w.World.LocalSaid(Cy, PhaseSpeech.Say, "not heard");
            Step(w, clock, 0.3);
            c.Check(S, Lines(m).Count == 0, $"{what}: says nothing to the hub");
            back(w);
            Step(w, clock, 3);
        }
        None("gagged", t => t.Host.Characters[Ann].Gagged = true, t => t.Host.Characters[Ann].Gagged = false);
        None("appearing offline", t => t.Host.Characters[Ann].AppearOffline = true, t => t.Host.Characters[Ann].AppearOffline = false);
        None("cloaked or hidden", t => t.Host.Characters[Ann].Unseen = true, t => t.Host.Characters[Ann].Unseen = false);
        None("between places", t => t.Host.Characters[Ann].BetweenPlaces = true, t => t.Host.Characters[Ann].BetweenPlaces = false);
        None("phasing turned off", t => t.World.Dn(Ann, ["phase", "off"]), t => t.World.Dn(Ann, ["phase", "on"]));
        None("out of the watched blocks", t => t.Host.Characters[Ann].Place = new PhasePlace(0xA9B8_0019, 1, 1, 1, 0),
            t => t.Host.Characters[Ann].Place = new PhasePlace(Here, 84, 12, 50, 90));

        // Appearing offline since its last state went: not a word more, at once.
        mark = link.Sent.Count;
        w.Host.Characters[Ann].AppearOffline = true;
        w.World.LocalSaid(Ann, PhaseSpeech.Say, "not heard");
        w.Pump();
        c.Check(S, Lines(mark).Count == 0, "a line said the moment after its character appears offline stays here");

        // How many: its own pace, and the world's, apart from the hub's limit of the world's messages.
        var slow = Limits.Default with { MessagesPerWorld = new Rate(1, 0.001) };
        const int others = 5;
        var (w2, link2, clock2) = World(limits: slow, before: t =>
        {
            for (uint i = 0; i < others; i++)
                t.Host.Add(0x5000_0100 + i, "Phased" + Letters((int)i));
        });
        for (uint i = 0; i < others; i++)
            w2.World.Dn(0x5000_0100 + i, ["on"]);
        Hub(link2, new PhaseWatched([0xA9B4]));
        Step(w2, clock2);
        Step(w2, clock2, 1);
        var mark2 = link2.Sent.Count;
        List<PhaseSay> Said() => link2.SentPhase(mark2).OfType<PhaseSay>().ToList();
        for (var i = 0; i < 30; i++)
            w2.World.LocalSaid(Ann, PhaseSpeech.Say, $"line {i}");
        w2.Pump();
        c.Check(S, Said().Select(l => l.Text).SequenceEqual(Enumerable.Range(0, 10).Select(i => $"line {i}")),
            "a character's lines go ten at once, whatever the hub's limit of the world's other messages");
        Step(w2, clock2, 2.01);
        for (var i = 0; i < 5; i++)
            w2.World.LocalSaid(Ann, PhaseSpeech.Say, "again");
        w2.Pump();
        c.Check(S, Said().Count == 11, "and one more every two seconds");
        Step(w2, clock2, 20);
        mark2 = link2.Sent.Count;
        foreach (var x in w2.Host.Characters.Keys.Where(k => k != Cy))
            for (var i = 0; i < 10; i++)
                w2.World.LocalSaid(x, PhaseSpeech.Say, $"line {i} of {x:x}");
        w2.Pump();
        var burst = Said().Count;
        for (var i = 0; i < 10; i++)
            Step(w2, clock2, 0.5);
        c.Check(S, burst == 36 && Said().Count == 50,
            $"a world's together thirty-six at once, a tenth under the hub's forty, and of those that wait the latest go after ({burst}, {Said().Count})");
    }

    private static void LinesIn(Checks c)
    {
        const uint fay = 0x5000_0003, gus = 0x5000_0004, hal = 0x5000_0005;
        var (w, link, clock) = World(limits: Limits.Default with { MessagesPerWorld = new Rate(3, 0.001) }, before: t =>
        {
            t.Host.Add(fay, "Fay").Place = new PhasePlace(Here, 80, 100, 60, 0);
            t.Host.Add(gus, "Gus").Place = new PhasePlace(Here, 80, 120, 60, 0);
            t.Host.Add(hal, "Hal").Place = new PhasePlace(0xA9B6_0019, 80, 10, 60, 0);
        });
        foreach (var x in new[] { fay, gus, hal })
            w.World.Dn(x, ["on"]);
        w.Host.Buildings.Add((0xA9B4, 0, 0, 10, 10));
        Hub(link, new PhaseLooks([Look("Bob@bravo"), Look("Dee@bravo"), Look("Mal@bravo")]));
        Hub(link, new PhaseStates([State("Bob@bravo", 80, 10, z: 60), State("Dee@bravo", 5, 5, z: 60), State("Mal@bravo", 81, 10, z: 60)]));
        Step(w, clock);
        List<Shown> Heard(int from) => w.Host.Shown.Skip(from).Where(s => s.Kind.StartsWith("hear-", StringComparison.Ordinal)).ToList();
        int Says(string who, params string[] lines)
        {
            var from = w.Host.Shown.Count;
            foreach (var l in lines)
                Hub(link, new PhaseSay(A(who), PhaseSpeech.Say, l));
            Step(w, clock, 0.01);
            return from;
        }
        var heard = Heard(Says("Bob@bravo", "evening all"));
        var bob = w.World.StandInFor(heard.FirstOrDefault()?.Id ?? 0)?.ToString();
        c.Check(S, new[] { Ann, fay, gus }.All(p => w.World.PhantomsShownTo(p).Count == 2)
            && heard.Select(h => h.To).Order().SequenceEqual([Ann, fay]) && heard.All(h => h is { Kind: "hear-speech", Name: "Bob@bravo", Text: "evening all" })
            && bob == "Bob@bravo" && StandIns.IsStandIn(heard[0].Id),
            "a line said aloud is heard from the phantom's stand-in id and address by the players whose client holds the phantom, within 96 meters of it");
        c.Check(S, Heard(Says("Dee@bravo", "in the walls")).Count == 0, "nobody hears a character this world shows nowhere");
        var mark = w.Host.Shown.Count;
        Hub(link, new PhaseSay(A("Bob@bravo"), PhaseSpeech.Emote, "waves at the crowd."));
        Hub(link, new PhaseSay(A("Bob@bravo"), PhaseSpeech.SoulEmote, "<Tell:IIDString:1:Mal>Mal<\\Tell> bows."));
        Step(w, clock, 0.01);
        c.Check(S, Heard(mark).Where(h => h.To == Ann).Select(h => (h.Kind, h.Text)).SequenceEqual([("hear-emote", "waves at the crowd."),
            ("hear-soul-emote", "Mal bows.")]), "a text emote and a soul emote, after the text rules");

        // How many: each character's own pace, and its world's, whatever the hub's limit of its messages.
        var many = Enumerable.Range(0, 60).Select(i => $"line {i}").ToArray();
        c.Check(S, Heard(Says("Bob@bravo", many)).Where(h => h.To == Ann).Select(h => h.Text).SequenceEqual(many.Take(8)),
            "a character is heard ten times at once and a tenth more, three of them above");
        c.Check(S, Heard(Says("Mal@bravo", "and I")).Count(h => h.To == Ann) == 1, "one that says too much takes nothing from the others of its world");
        Step(w, clock, 2);
        c.Check(S, Heard(Says("Bob@bravo", many)).Count(h => h.To == Ann) == 1, "and once more every two seconds");

        // An Olthoi's words carry its mark, by which a client shows them to its kind alone.
        foreach (var (heritage, marked) in new[] { (12u, true), (13u, true), (11u, false) })
        {
            Hub(link, new PhaseDetailsMessage([new PhaseDetails(A("Bob@bravo"), Heritage: heritage)]));
            var from = w.Host.Shown.Count;
            foreach (var how in new[] { PhaseSpeech.Say, PhaseSpeech.Emote, PhaseSpeech.SoulEmote })
                Hub(link, new PhaseSay(A("Bob@bravo"), how, "clicks"));
            Step(w, clock, 8);
            var named = marked ? "Bob@bravo&" : "Bob@bravo";
            c.Check(S, Heard(from).Where(h => h.To == Ann).Select(h => (h.Kind, h.Name)).SequenceEqual([("hear-speech", named), ("hear-emote", named), ("hear-soul-emote", "Bob@bravo")]),
                marked ? $"what an Olthoi (heritage {heritage}) says aloud or as an emote comes under its name and the mark of its kind, but no soul emote" : "and nobody else's name does");
        }

        var (w2, link2, clock2) = World(before: t => t.Host.Add(fay, "Fay").Place = new PhasePlace(Here, 85, 12, 60, 0));
        w2.World.Dn(fay, ["on"]);
        Hand(link2, "Bob@bravo", 80, 10);
        Step(w2, clock2);
        List<uint> Hears(Action what)
        {
            what();
            var from = w2.Host.Shown.Count;
            Hub(link2, new PhaseSay(A("Bob@bravo"), PhaseSpeech.Say, "hello"));
            Hub(link2, new PhaseSay(A("Nobody@bravo"), PhaseSpeech.Say, "hello"));
            Hub(link2, new PhaseSay(A("Ann@alpha"), PhaseSpeech.Say, "hello"));
            Step(w2, clock2, 0.01);
            return w2.Host.Shown.Skip(from).Where(s => s.Kind.StartsWith("hear-", StringComparison.Ordinal)).Select(s => s.To).ToList();
        }
        c.Check(S, Hears(() => { }).Order().SequenceEqual([Ann, fay]), "one the world holds nothing of, or one of its own world, is not heard");
        c.Check(S, Hears(() => w2.World.Squelch(Ann, true, 0, "Bob@bravo")).SequenceEqual([fay]), "a character is not heard from the moment its player squelches it");
        c.Check(S, Hears(() => w2.World.Admin(["block", "Bob@bravo"])).Count == 0, "nor by anybody from the moment the operator blocks it");

        // Sixty of a world, one line each: at its world's pace.
        var (w4, link4, clock4) = World(PhaseConfig.Default with { Most = 100 });
        var crowd = Enumerable.Range(0, 60).Select(i => $"Crowd{Letters(i)}@bravo").ToList();
        foreach (var some in crowd.Select((n, i) => (Name: n, X: 80 + i * 0.1)).Chunk(20))
        {
            Hub(link4, new PhaseLooks(some.Select(s => Look(s.Name)).ToList()));
            Hub(link4, new PhaseStates(some.Select(s => State(s.Name, s.X, 10)).ToList()));
        }
        Step(w4, clock4);
        var mark4 = w4.Host.Shown.Count;
        foreach (var n in crowd)
            Hub(link4, new PhaseSay(A(n), PhaseSpeech.Say, "hello"));
        Step(w4, clock4, 0.01);
        var crowded = w4.Host.Shown.Skip(mark4).Count(s => s.Kind == "hear-speech");
        c.Check(S, w4.World.PhantomsShownTo(Ann).Count == 60 && crowded == 44, $"a world is heard forty times at once and a tenth more, whoever of it speaks ({crowded})");

        // A dungeon: within its block alone.
        var (w3, link3, clock3) = World(before: t =>
        {
            t.Host.Indoors.UnionWith([0x0125_0105u, 0x0126_0105u]);
            t.Host.Sees[0x0126_0105] = [0x0125_0105];
            t.Host.Characters[Ann].Place = new PhasePlace(0x0125_0105, 30, 180, -6, 0);
            t.Host.Add(fay, "Fay").Place = new PhasePlace(0x0125_0105, 30, 185, -6, 0);
        });
        w3.World.Dn(fay, ["on"]);
        Hub(link3, new PhaseLooks([Look("Bob@bravo")]));
        Hub(link3, new PhaseStates([State("Bob@bravo", 30, 190, 0x0125_0105, z: -6)]));
        Step(w3, clock3);
        w3.Host.Characters[fay].Place = new PhasePlace(0x0126_0105, 30, 5, -6, 0);
        var mark3 = w3.Host.Shown.Count;
        Hub(link3, new PhaseSay(A("Bob@bravo"), PhaseSpeech.Say, "echo"));
        Step(w3, clock3, 0.01);
        c.Check(S, w3.World.PhantomsShownTo(fay).Count == 1 && w3.Host.Shown.Skip(mark3).Where(s => s.Kind == "hear-speech").Select(s => s.To).SequenceEqual([Ann]),
            "in a dungeon, a line is heard within its block alone, however near the next block is");
    }

    // ---- fights -----------------------------------------------------------------------------------------------

    /// <summary>The stance of a player with its fists up (`HandCombat`).</summary>
    private const uint HandCombat = 0x8000_003C;

    private static void Fights(Checks c)
    {
        var (w, link, clock) = World();
        Hub(link, new PhaseWatched([0xA9B4]));
        Hand(link, "Bob@bravo", 80, 10);
        Step(w, clock);
        var bob = w.World.PhantomsShownTo(Ann).Single();
        var first = w.Host.GameTo(Ann).Where(g => IdOf(g.Body) == bob).ToList();
        var ann = w.Host.Characters[Ann];

        // A combat stance changes nothing of what a player sees.
        var (w2, link2, clock2) = World();
        Hub(link2, new PhaseWatched([0xA9B4]));
        Hand(link2, "Bob@bravo", 80, 10);
        Step(w2, clock2);
        var bob2 = w2.World.PhantomsShownTo(Ann).Single();
        var at2 = w2.Host.Game.Count;
        var mark2 = link2.Sent.Count;
        w2.Host.Characters[Ann].Motion = new PhaseMotion(HandCombat);
        Step(w2, clock2);
        Hand(link2, "Dee@bravo", 82, 12);
        Step(w2, clock2);
        c.Check(S, Deletes(w2, Ann, at2).Count == 0 && w2.World.PhantomsShownTo(Ann).Count == 2
            && Creates(w2, Ann, at2).Select(m => m.Id).SequenceEqual(w2.World.PhantomsShownTo(Ann).Where(id => id != bob2)),
            "a player in a combat stance sees phantoms as any player does: it keeps those it was shown, and is shown one that comes while it fights");
        c.Check(S, StatesSince(link2, mark2).Any(s => s.Motion.Stance == HandCombat), "and is seen in its stance");

        // Shown again, a phantom is created as it was first shown.
        w.World.Dn(Ann, ["phase", "off"]);
        Step(w, clock);
        var at = w.Host.Game.Count;
        w.World.Dn(Ann, ["phase", "on"]);
        Step(w, clock, 1.1);
        var again = w.Host.GameTo(Ann, at).Where(g => IdOf(g.Body) == bob).ToList();
        c.Check(S, Creates(w, Ann, at).Select(m => m.Id).SequenceEqual([bob]) && first is [{ Opcode: PhantomOpcodes.Create }] && again is [{ Opcode: PhantomOpcodes.Create }]
            && ReadCreate(first[0].Body) is { State: Falls, Motion: var mf } && ReadCreate(again[0].Body) is { State: Falls, Motion: var mo }
            && (mo.Stance, mo.Forward) == (mf.Stance, mf.Forward),
            "a phantom shown again when its player phases again is created as when it was first shown");

        // A player killer phases as any player does.
        at = w.Host.Game.Count;
        var mark = link.Sent.Count;
        ann.PlayerKiller = true;
        ann.Place = ann.Place!.Value with { X = 70 };
        Step(w, clock, 1.1);
        c.Check(S, Deletes(w, Ann, at).Count == 0 && w.World.PhantomsShownTo(Ann).SequenceEqual([bob])
            && !link.SentPhase(mark).OfType<PhaseGone>().Any()
            && StatesSince(link, mark).Any(s => s.Who.ToString() == "Ann@alpha" && Math.Abs(s.Place.X - 70) < 1e-9),
            "a player killer sees phantoms and is seen as one, as any player is");
        var heard = w.Host.Shown.Count;
        Hub(link, new PhaseSay(A("Bob@bravo"), PhaseSpeech.Say, "hello"));
        Step(w, clock, 0.01);
        c.Check(S, w.Host.Shown.Skip(heard).Any(s => s is { To: Ann, Kind: "hear-speech" }), "and hears them");
    }
}
