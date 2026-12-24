// Phasing on the world half, on a link in memory with a clock the test turns: the game messages a
// phantom is shown with, laid out as the client reads them; the view, and what the world publishes
// of its own characters (look before state, at least every ten seconds, gone when they stop:
// phasing off, off the network, appearing offline, out of the watched blocks, in a block kept out,
// logged out); the phantoms it shows each player of the characters the hub hands it (where this
// world has the place, as far as sight goes, the nearest first and at most the operator's number,
// past squelches and blocks, gone when the hub says, after a minute of silence, with their world or
// the link); the requests a phantom refuses; `@dn phase` and its exact lines; and the setting kept in
// the store. PhaseTellingChecks.cs holds who other worlds are told of and what waits for the link;
// PhaseSightChecks.cs which phantoms a client holds and for how long; PhaseBoundsChecks.cs what is
// left of a look or a state no player could have; PhaseFidelityChecks.cs how fast states go, heights,
// effects, examining, local lines and fights; PhaseMotionChecks.cs how phantoms move, walk, jump and
// cast, and where a world's own characters' jumps go from and land; PhaseGuardChecks.cs what phasing
// does when it is not to go on; PhaseSuiteChecks.cs what the conformance suite holds any world to.

using System.Text;

namespace Dereth.Network.Harness;

internal static partial class PhaseChecks
{
    private const string S = "units/phase";

    private sealed class Clock
    {
        public double Now = 1000;
    }

    private static Address A(string s) => Address.Parse(s) ?? throw new ArgumentException(s);

    private const uint Ann = 0x5000_0001;
    private const uint Cy = 0x5000_0002;

    /// <summary>The cell Ann stands in: block 0xA9B4, outdoors.</summary>
    private const uint Here = 0xA9B4_0019;

    private const uint Wave = 0x1300_0087;
    private const uint RunForward = 0x4400_0007;

    /// <summary>
    /// A phantom's physics state: ethereal, ignoring collisions, lit, and held at an edge; with gravity, and
    /// without it, where it stays where it is put.
    /// </summary>
    private const uint Falls = Stays | 0x400, Stays = 0x04 | 0x10 | 0x800 | 0x40_0000;

    public static void Run(Checks c)
    {
        Pieces(c);
        Messages(c);
        Waiting(c);
        TurnsTaken(c);
        View(c);
        Publishing(c);
        PublishingStops(c);
        ToldOnce(c);
        NotSeen(c);
        Claims(c);
        OnTheGround(c);
        PutSomewhere(c);
        OnCourse(c);
        Against(c);
        SaidAgain(c);
        Behind(c);
        Pace(c);
        Shown(c);
        Placement(c);
        Houses(c);
        Sight(c);
        OutOfSight(c);
        NoRoom(c);
        Most(c);
        Together(c);
        OneHidden(c);
        Unloaded(c);
        Rooms(c);
        LookingDown(c);
        NewNames(c);
        StandInsKept(c);
        NamedById(c);
        ShownBounded(c);
        OwnIds(c);
        NewIdsPaced(c);
        NamedIdsLiveByNames(c);
        UsedUp(c);
        SentAgain(c);
        WhoCame(c);
        Keeping(c);
        Bounds(c);
        NotInTheTable(c);
        Sizes(c);
        Fades(c);
        Afresh(c);
        AfreshInTheAir(c);
        Refusals(c);
        Command(c);
        Store(c);
        Settings(c);
        Switched(c);
        Faults(c);
        Ending(c);
        Instances(c);
        Starts(c);
        Pace5(c);
        Heights(c);
        Steps(c);
        Moving(c);
        OnTheLeash(c);
        Aims(c);
        Edges(c);
        Ages(c);
        Courses(c);
        Near(c);
        SentOnce(c);
        BlockEdge(c);
        Stops(c);
        Walks(c);
        WalksInTheAir(c);
        Turns(c);
        MotionSettles(c);
        Thresholds(c);
        SentPace(c);
        SteepGround(c);
        Jumps(c);
        Landings(c);
        Leaps(c);
        Casts(c);
        HeldOut(c);
        HeldIn(c);
        Effects(c);
        Examine(c);
        LinesOut(c);
        LinesIn(c);
        Fights(c);
        Suite(c);
    }

    // ---- a world ---------------------------------------------------------------------------------

    /// <summary>
    /// The world `alpha`, phasing as `config` says (by default), with Ann on the network at
    /// <see cref="Here"/> and Cy off it, welcomed with `bravo` and `charlie` online.
    /// </summary>
    private static (TestWorld W, MemoryLink Link, Clock Clock) World(PhaseConfig? config = null, Action<TestWorld>? before = null,
        Limits? limits = null)
    {
        var clock = new Clock();
        var w = TestWorld.Make("alpha", new MemoryLink(), () => clock.Now, phasing: config ?? PhaseConfig.Default);
        var link = (MemoryLink)w.Link;
        w.Host.Add(Ann, "Ann");
        w.Host.Add(Cy, "Cy").Place = new PhasePlace(Here, 90, 20, 60, 0);
        before?.Invoke(w);
        link.Up(1);
        w.Pump();
        link.Frame(1, new Welcome(Wire.Protocol, "alpha", "hub test",
            new[] { "alpha", "bravo", "charlie" }.Select(s => new WorldInfo(s, s.ToUpperInvariant(), true)).ToList(),
            [Wire.GlobalRoom], limits ?? Limits.Default));
        w.World.Dn(Ann, ["on"]);
        clock.Now += 0.3;
        w.Pump();
        return (w, link, clock);
    }

    private static void Step(TestWorld w, Clock clock, double secs = 0.3)
    {
        clock.Now += secs;
        w.Pump();
    }

    private static void Hub(MemoryLink link, PhaseMessage m) => link.FrameText(1, PhaseWire.Write(m));

    private static PhaseLook Look(string who, Appearance? a = null) => new(A(who), a ?? FakeHost.Human);

    private static PhaseState State(string who, double x, double y, uint cell = Here, PhaseMotion? motion = null,
        IReadOnlyList<PhaseAction>? actions = null, double z = 999, double heading = 45) =>
        new(A(who), new PhasePlace(cell, x, y, z, heading), motion ?? PhaseMotion.Standing, actions ?? []);

    /// <summary>The hub hands the world `who` standing at `x`, `y`: its look, then its state.</summary>
    private static void Hand(MemoryLink link, string who, double x, double y, uint cell = Here, Appearance? look = null)
    {
        Hub(link, new PhaseLooks([Look(who, look)]));
        Hub(link, new PhaseStates([State(who, x, y, cell)]));
    }

    // ---- reading what a player is sent -------------------------------------------------------------

    private static uint Packed(BinaryReader r)
    {
        var lo = r.ReadUInt16();
        return (lo & 0x8000) == 0 ? lo : ((uint)(lo & 0x7FFF) << 16) | r.ReadUInt16();
    }

    private static void Align(BinaryReader r)
    {
        while (r.BaseStream.Position % 4 != 0)
            r.ReadByte();
    }

    /// <summary>An `Item_CreateObject` body as the client reads it.</summary>
    private sealed record Created(uint Id, string Name, int Subpalettes, int Textures, int Parts, uint PhysicsFlags, uint State,
        PhasePlace Place, float W, float Rz, uint Setup, uint MotionTable, uint? SoundTable, float? Scale, float? Translucency,
        uint WeenieFlags, uint ClassId, uint Type, uint DescriptionFlags, byte Radar, byte RadarBehavior, Moved Motion,
        List<(uint Id, uint Location)> Children, bool Exact, ushort[] Stamps);

    private static Created ReadCreate(byte[] b)
    {
        var r = new BinaryReader(new MemoryStream(b));
        var id = r.ReadUInt32();
        r.ReadByte();
        int np = r.ReadByte(), nt = r.ReadByte(), nm = r.ReadByte();
        if (np > 0)
            Packed(r);
        for (var i = 0; i < np; i++)
        {
            Packed(r);
            r.ReadUInt16();
        }
        for (var i = 0; i < nt; i++)
        {
            r.ReadByte();
            Packed(r);
            Packed(r);
        }
        for (var i = 0; i < nm; i++)
        {
            r.ReadByte();
            Packed(r);
        }
        Align(r);
        var pd = r.ReadUInt32();
        var state = r.ReadUInt32();
        var motion = new Moved(0, null, null, null, 0, []);
        if ((pd & 0x10000) != 0)
        {
            var len = r.ReadUInt32();
            motion = ReadMotionState(new BinaryReader(new MemoryStream(r.ReadBytes((int)len))), (int)len);
            r.ReadUInt32();
        }
        var cell = r.ReadUInt32();
        float x = r.ReadSingle(), y = r.ReadSingle(), z = r.ReadSingle(), w = r.ReadSingle();
        r.ReadSingle();
        r.ReadSingle();
        var rz = r.ReadSingle();
        var table = r.ReadUInt32();
        uint? sound = (pd & 0x800) != 0 ? r.ReadUInt32() : null;
        if ((pd & 0x1000) != 0)
            r.ReadUInt32();
        var setup = r.ReadUInt32();
        var children = new List<(uint, uint)>();
        if ((pd & 0x40) != 0)
            for (var n = r.ReadInt32(); n > 0; n--)
                children.Add((r.ReadUInt32(), r.ReadUInt32()));
        float? scale = (pd & 0x80) != 0 ? r.ReadSingle() : null;
        float? translucency = (pd & 0x40000) != 0 ? r.ReadSingle() : null;
        var stamps = Enumerable.Range(0, 9).Select(_ => r.ReadUInt16()).ToArray();
        Align(r);
        var wf = r.ReadUInt32();
        var name = Payload.ReadString16L(r);
        var cls = Packed(r);
        Packed(r);
        var type = r.ReadUInt32();
        var desc = r.ReadUInt32();
        Align(r);
        if ((wf & 0x10) != 0)
            r.ReadUInt32();
        byte radar = (wf & 0x0010_0000) != 0 ? r.ReadByte() : (byte)0;
        byte behavior = (wf & (1u << 23)) != 0 ? r.ReadByte() : (byte)0;
        Align(r);
        return new Created(id, name, np, nt, nm, pd, state, new PhasePlace(cell, x, y, z, PhaseWire.HeadingOf(w, 0, 0, rz)), w, rz,
            setup, table, sound, scale, translucency, wf, cls, type, desc, radar, behavior, motion, children, r.BaseStream.Position == b.Length, stamps);
    }

    /// <summary>A movement buffer's interpreted state as the client reads it: stance, forward, side, turn, the speed of each, and the one-shot motions.</summary>
    private sealed record Moved(ushort Stance, ushort? Forward, ushort? Side, ushort? Turn, float ForwardSpeed, List<(ushort Command, float Speed)> Actions,
        float SideSpeed = 1, float TurnSpeed = 1, IReadOnlyList<ushort>? ActionStamps = null);

    private static Moved ReadMotionState(BinaryReader r, long end)
    {
        r.ReadByte();
        r.ReadByte();
        var stance = r.ReadUInt16();
        var f = r.ReadUInt32();
        var n = (int)((f >> 7) & 0x1F);
        if ((f & 1) != 0)
            r.ReadUInt16();
        ushort? fwd = (f & 2) != 0 ? r.ReadUInt16() : null;
        ushort? side = (f & 8) != 0 ? r.ReadUInt16() : null;
        ushort? turn = (f & 0x20) != 0 ? r.ReadUInt16() : null;
        var fs = (f & 4) != 0 ? r.ReadSingle() : 1f;
        var ss = (f & 0x10) != 0 ? r.ReadSingle() : 1f;
        var ts = (f & 0x40) != 0 ? r.ReadSingle() : 1f;
        var (actions, stamps) = (new List<(ushort, float)>(), new List<ushort>());
        for (var i = 0; i < n; i++)
        {
            var cmd = r.ReadUInt16();
            stamps.Add(r.ReadUInt16());
            actions.Add((cmd, r.ReadSingle()));
        }
        return new Moved(stance, fwd, side, turn, fs, actions, ss, ts, stamps);
    }

    /// <summary>A `Movement_PositionEvent` body: the id and the place, and whether it ends where it should.</summary>
    private static (uint Id, PhasePlace Place, bool Exact) ReadPosition(byte[] b)
    {
        var r = new BinaryReader(new MemoryStream(b));
        var id = r.ReadUInt32();
        var flags = r.ReadUInt32();
        var cell = r.ReadUInt32();
        float x = r.ReadSingle(), y = r.ReadSingle(), z = r.ReadSingle();
        float w = (flags & 0x08) == 0 ? r.ReadSingle() : 0, qx = (flags & 0x10) == 0 ? r.ReadSingle() : 0,
            qy = (flags & 0x20) == 0 ? r.ReadSingle() : 0, qz = (flags & 0x40) == 0 ? r.ReadSingle() : 0;
        for (var i = 0; i < 4; i++)
            r.ReadUInt16();
        return (id, new PhasePlace(cell, x, y, z, PhaseWire.HeadingOf(w, qx, qy, qz)), r.BaseStream.Position == b.Length);
    }

    /// <summary>A `Movement_SetObjectMovement` body: the id, the pad after the header, and the motion.</summary>
    private static (uint Id, byte Pad, Moved Motion, bool Exact) ReadMotion(byte[] b)
    {
        var r = new BinaryReader(new MemoryStream(b));
        var id = r.ReadUInt32();
        r.ReadUInt16();
        r.ReadUInt16();
        r.ReadUInt16();
        r.ReadByte();
        var pad = r.ReadByte();
        var m = ReadMotionState(r, b.Length);
        Align(r);
        return (id, pad, m, r.BaseStream.Position == b.Length);
    }

    private static uint IdOf(byte[] b) => BitConverter.ToUInt32(b, 0);

    /// <summary>`n` in letters, as a name may hold it: aaa, aab ...</summary>
    private static string Letters(int n) =>
        new string([(char)('a' + n / 676 % 26), (char)('a' + n / 26 % 26), (char)('a' + n % 26)]);

    /// <summary>The creates of phantoms `character` was sent from the `from`th game message on, without those of what they hold.</summary>
    private static List<Created> Creates(TestWorld w, uint character, int from = 0) =>
        w.Host.GameTo(character, from).Where(g => g.Opcode == PhantomOpcodes.Create && !StandIns.IsHeld(IdOf(g.Body))).Select(g => ReadCreate(g.Body)).ToList();

    private static List<uint> Deletes(TestWorld w, uint character, int from = 0) =>
        w.Host.GameTo(character, from).Where(g => g.Opcode == PhantomOpcodes.Delete).Select(g => IdOf(g.Body)).ToList();

    // ---- the pieces --------------------------------------------------------------------------------

    private static void Pieces(Checks c)
    {
        foreach (var h in new[] { 0.0, 45.0, 90.0, 180.0, 270.0, 359.5 })
        {
            var (w, z) = PhaseWire.RotationOf(h);
            var back = PhaseWire.HeadingOf(w, 0, 0, z);
            c.Check(S, Math.Abs(((back - h) % 360 + 540) % 360 - 180) < 0.01 && back is >= 0 and < 360,
                $"a heading of {h} turns into a rotation and back ({back})");
        }
        // Facing east: the forward axis turned a quarter clockwise, as the game's rotations turn it.
        var (ew, ez) = PhaseWire.RotationOf(90);
        c.Check(S, Math.Abs(ew - Math.Sqrt(0.5)) < 1e-6 && Math.Abs(ez + Math.Sqrt(0.5)) < 1e-6, "east is a quarter turn clockwise about the vertical");
        c.Check(S, PhaseWire.BlocksInSight(Here, true).Order().SequenceEqual(
                new ushort[] { 0xA8B3, 0xA8B4, 0xA8B5, 0xA9B3, 0xA9B4, 0xA9B5, 0xAAB3, 0xAAB4, 0xAAB5 })
            && PhaseWire.BlocksInSight(0x0000_0001, true).Count == 4 && PhaseWire.BlocksInSight(0x0125_0105, false).SequenceEqual(new ushort[] { 0x0125 }),
            "a character outdoors sees its block and the eight around it, within the map; one in a dungeon its block alone");
        var states = Enumerable.Range(0, 250).Select(i => State($"Ann {(char)('a' + i / 26)}{(char)('a' + i % 26)}@alpha", 1, 2)).ToList();
        var frames = Filled("phase.state", "states", states.Select(PhaseWire.StateJson));
        c.Check(S, frames.Count >= 3 && frames.All(f => Encoding.UTF8.GetByteCount(f) <= Wire.MaxMessageBytes
                && ((PhaseStates)PhaseWire.Read(f).Message!).States.Count <= PhaseWire.MaxEntries)
            && frames.SelectMany(f => ((PhaseStates)PhaseWire.Read(f).Message!).States).Select(s => s.Who.Key).SequenceEqual(states.Select(s => s.Who.Key)),
            $"250 states go in {frames.Count} frames, each within a frame and 100 states, in order");
        var jumped = State("Ann@alpha", 1, 2) with { Grounded = false, Jump = new PhaseVelocity(1, 0, 5), Actions = [new PhaseAction(Wave)] };
        var aloft = State("Ann@alpha", 5, 2) with { Grounded = false };
        var landed = State("Ann@alpha", 5, 2);
        c.Check(S, aloft.TakingIn(jumped) is { Jump: { Z: 5 }, Place.X: 5, Actions.Count: 1 }
            && landed.TakingIn(jumped) is { Jump: null, Grounded: true, Actions.Count: 1 },
            "a state that takes another's place takes in its jump while it is in the air, and none once it has landed");
        var fine = (State("Ann@alpha", 12.34567, -0.00001) with
        {
            Motion = PhaseMotion.Standing with { Forward = 0x4400_0007, ForwardSpeed = 2.912345 },
            Effects = [new PhaseEffect(138, 0.98765)],
            Jump = new PhaseVelocity(1.23456, 0, 5),
        }).Rounded();
        c.Check(S, fine is { Place: { X: 12.346, Y: 0 }, Motion.ForwardSpeed: 2.9123, Jump: { X: 1.235 } } && fine.Effects[0].Intensity == 0.988
            && (fine with { Place = fine.Place with { Heading = 359.999 } }).Rounded().Place.Heading == 0,
            "a state's numbers are rounded to what can be seen, and a heading that rounds up to a whole turn is north");
        var most = new PhaseHeldItem(2, PhaseWire.MaxPlacement, 0x02FF_FFFF, 0x04FF_FFFF,
            Enumerable.Repeat(new PhaseSubpalette(0x04FF_FFFF, 255, 255), PhaseWire.MaxHeldSubpalettes).ToList(),
            Enumerable.Repeat(new PhaseTexture(255, 0x05FF_FFFF, 0x05FF_FFFF), PhaseWire.MaxHeldTextures).ToList(),
            Enumerable.Repeat(new PhasePart(255, 0x01FF_FFFF), PhaseWire.MaxHeldParts).ToList(),
            1.2345678901234567, 0.12345678901234567, string.Concat(Enumerable.Repeat("\U0001F409", PhaseWire.MaxHeldNameChars)));
        var held = Enumerable.Range(0, 10).Select(i => new PhaseHeld(A($"Abcdefghijklmnopqrstuvwxyzabc{(char)('a' + i)}@abcdefghijkl"),
            Enumerable.Range(1, PhaseWire.MaxHeld).Select(l => most with { Location = (uint)l }).ToList())).ToList();
        var heldFrames = Filled("phase.held", "held", held.Select(PhaseWire.HeldJson));
        c.Check(S, heldFrames.Count >= 5 && heldFrames.All(f => Encoding.UTF8.GetByteCount(f) <= Wire.MaxMessageBytes
                && PhaseWire.Read(f).Status == ReadStatus.Ok)
            && heldFrames.SelectMany(f => ((PhaseHeldMessage)PhaseWire.Read(f).Message!).Held).SequenceEqual(held),
            $"the largest held entries go one or two to a frame ({heldFrames.Count} frames for 10), each read back, in order");
    }

    /// <summary>`entries` in messages of `type`, whose list is `list`, as many to each as it holds.</summary>
    private static List<string> Filled(string type, string list, IEnumerable<string> entries)
    {
        var frames = new List<PhaseFilling> { new(type, list) };
        foreach (var e in entries)
        {
            if (frames[^1].Add(e))
                continue;
            frames.Add(new(type, list));
            frames[^1].Add(e);
        }
        return frames.Select(f => f.ToString()).ToList();
    }

    private static void Messages(Checks c)
    {
        var stamps = new PhantomStamps();
        var place = new PhasePlace(Here, 80.5, 10.25, 61.5, 90);
        var made = PhantomMessages.Create(0x6000_0001, "Bob@bravo", FakeHost.Human, place,
            PhaseMotion.Standing with { Forward = RunForward, ForwardSpeed = 2.5 }, stamps, 7, 0);
        var m = ReadCreate(made);
        c.Check(S, m.Exact && m.Id == 0x6000_0001 && m.Name == "Bob@bravo" && m.Subpalettes == 1 && m.Textures == 1 && m.Parts == 1,
            "a phantom's create reads as the client reads one, to its last byte: its id, its name, its look");
        c.Check(S, m.Place.Cell == Here && Math.Abs(m.Place.X - 80.5) < 1e-4 && Math.Abs(m.Place.Z - 61.5) < 1e-4
            && Math.Abs(m.Place.Heading - 90) < 0.01, "where it stands, and the way it faces");
        c.Check(S, m.Setup == 0x0200_0001 && m.MotionTable == 0x0900_0001 && m.SoundTable == 0x2000_0001 && m.Scale is null,
            "its setup and tables");
        c.Check(S, m.State == Falls,
            "ethereal and ignoring collisions, lit, falling where nothing holds it up, and held at an edge as a player is");
        c.Check(S, ReadCreate(PhantomMessages.Create(0x6000_0001, "Bob@bravo", FakeHost.Human, place, PhaseMotion.Standing, stamps, 7, 0,
                falls: false)) is { Exact: true, State: Stays },
            "and without gravity where it is not to fall, so that it stands where it is put on any slope");
        var before = stamps.State;
        var set = PhantomMessages.SetState(0x6000_0001, true, stamps);
        c.Check(S, set.Length == 12 && IdOf(set) == 0x6000_0001 && BitConverter.ToUInt32(set, 4) == Falls
            && BitConverter.ToUInt16(set, 8) == stamps.Instance && BitConverter.ToUInt16(set, 10) == (ushort)(before + 1)
            && BitConverter.ToUInt32(PhantomMessages.SetState(0x6000_0001, false, stamps), 4) == Stays,
            "a physics state: the id, the state with gravity or without it, the instance and a new state stamp");
        c.Check(S, (m.DescriptionFlags & (0x20u | 0x0200_0000u | 0x0020_0000u)) == 0 && (m.PhysicsFlags & 0x1000) != 0,
            "never a player killer's mark, and its table of physics effects named, so the effects it plays resolve");
        c.Check(S, (m.DescriptionFlags & 0x08) != 0 && (m.DescriptionFlags & 0x10) == 0 && m.Type == 0x10 && m.ClassId == 1,
            "described as a player, a creature, and not attackable");
        c.Check(S, m.Radar == 7 && m.RadarBehavior == 4, "always on the radar, in the operator's color");
        c.Check(S, m.Translucency is null && (m.PhysicsFlags & 0x40000) == 0, "solid: no translucency at 0");
        c.Check(S, m.Children.Count == 0 && (m.PhysicsFlags & 0x40) == 0
            && ReadCreate(PhantomMessages.Create(0x6000_0001, "Bob@bravo", FakeHost.Human, place, PhaseMotion.Standing, stamps, 7, 0,
                children: [(0x6F00_0001u, 1u), (0x6F00_0002u, 3u)])) is { Exact: true, Children: [(0x6F00_0001, 1), (0x6F00_0002, 3)] },
            "what it holds listed among its children, each item's id and holding place, when it holds anything");
        c.Check(S, m.Motion.Stance == 0x003D && m.Motion.Forward == 0x0007 && Math.Abs(m.Motion.ForwardSpeed - 2.5) < 1e-6,
            "its motion as the client's 16-bit commands: at peace, running");
        var see = ReadCreate(PhantomMessages.Create(0x6000_0001, "Bob@bravo", FakeHost.Human with { Scale = 1.25 }, place,
            PhaseMotion.Standing, stamps, 3, 0.25));
        c.Check(S, see.Exact && see.Translucency is float t && Math.Abs(t - 0.25) < 1e-6 && see.Radar == 3 && see.Scale is float s && Math.Abs(s - 1.25) < 1e-6,
            "translucent and scaled when the operator and its look say so");
        var del = PhantomMessages.Delete(0x6000_0001, stamps);
        c.Check(S, del.Length == 8 && IdOf(del) == 0x6000_0001, "a deletion is the id and the instance, padded to eight bytes");
        var pos = ReadPosition(PhantomMessages.Position(0x6000_0001, place, stamps));
        c.Check(S, pos.Exact && pos.Id == 0x6000_0001 && pos.Place.Cell == Here && Math.Abs(pos.Place.Heading - 90) < 0.01,
            "a position event: the id, the cell, the place, the rotation, the stamps");
        var stamp = stamps.Position;
        PhantomMessages.Position(0x6000_0001, place, stamps);
        c.Check(S, stamps.Position == stamp + 1, "each position event takes a new position stamp");
        var motion = ReadMotion(PhantomMessages.Motion(0x6000_0001, PhaseMotion.Standing, [new PhaseAction(Wave)], stamps));
        c.Check(S, motion.Exact && motion.Pad == 0 && motion.Motion.Actions is [(0x0087, 1f)] && motion.Motion.Forward == 0x0003,
            "a motion message: one byte of padding after its header, standing, waving");
    }

    // ---- what the world publishes ------------------------------------------------------------------

    private static void View(Checks c)
    {
        var (w, link, clock) = World();
        var views = link.SentPhase().OfType<PhaseView>().ToList();
        c.Check(S, views is [var v] && v.Blocks.Order().SequenceEqual(PhaseWire.BlocksInSight(Here, true).Order()) && v.Blocked.Count == 0,
            "after the welcome the world sends its view: the blocks around its phased character");
        c.Check(S, link.SentPhase().OfType<PhaseLooks>().Count() == 0 && link.SentPhase().OfType<PhaseStates>().Count() == 0,
            "and publishes nothing before the hub says which blocks are watched");

        var mark = link.Sent.Count;
        w.Host.Characters[Ann].Place = new PhasePlace(0xA9B6_0019, 84, 12, 50, 0);
        Step(w, clock, 0.3);
        w.Host.Characters[Ann].Place = new PhasePlace(0xA9B8_0019, 84, 12, 50, 0);
        Step(w, clock, 0.3);
        var sent = link.SentPhase(mark).OfType<PhaseView>().ToList();
        c.Check(S, sent.Count <= 1, "a view changed twice within a second goes once");
        Step(w, clock, 1.0);
        sent = link.SentPhase(mark).OfType<PhaseView>().ToList();
        c.Check(S, sent is [var latest] && latest.Blocks.Contains((ushort)0xA9B8) && !latest.Blocks.Contains((ushort)0xA9B4),
            "and the latest goes when the second is up");

        w.Host.Characters[Ann].Place = new PhasePlace(0x0125_0105, 30, 40, -6, 0);
        w.World.Admin(["block", "coldeve"]);
        w.World.Admin(["block", "Mal@dreamweave"]);
        Step(w, clock, 1.1);
        var last = link.SentPhase().OfType<PhaseView>().Last();
        c.Check(S, last.Blocks.SequenceEqual(new ushort[] { 0x0125 }), "a character in a dungeon sees its block alone");
        c.Check(S, last.Blocked.SequenceEqual(["coldeve"]), "the view keeps apart the worlds the operator blocks wholly, and no single character");
        w.Host.SeenOutside.Add(0x0125_0105);
        Step(w, clock, 1.1);
        c.Check(S, link.SentPhase().OfType<PhaseView>().Last().Blocks.Count == 9, "one in a building seen from outside, the nine blocks");

        var (w2, link2, clock2) = World(PhaseConfig.Default with { OffBlocks = new HashSet<ushort> { 0xA9B4, 0xA8B3 } }, t =>
            t.Host.Characters[Cy].Place = new PhasePlace(0xA9B6_0019, 1, 1, 1, 0));
        c.Check(S, link2.SentPhase().OfType<PhaseView>().FirstOrDefault() is { Blocks.Count: 0 },
            "a character in a block kept out sees nothing: the view is empty");
        w2.World.Dn(Cy, ["on"]);
        Step(w2, clock2, 1.1);
        c.Check(S, link2.SentPhase().OfType<PhaseView>().LastOrDefault() is { } ov && ov.Blocks.Count > 0 && !ov.Blocks.Contains((ushort)0xA9B4)
            && !ov.Blocks.Contains((ushort)0xA8B3) && !ov.Blocks.Contains((ushort)0xA8B4),
            "and no view names a block kept out");

        // One this world hides from its own players: its blocks are asked for on nobody's account.
        var (hidden, link4, clock4) = World(before: t => t.Host.Characters[Ann].Unseen = true);
        hidden.Host.Characters[Cy].Place = new PhasePlace(0xA9B6_0019, 1, 1, 1, 0);
        hidden.World.Dn(Cy, ["on"]);
        Step(hidden, clock4, 1.1);
        c.Check(S, link4.SentPhase().OfType<PhaseView>().ToList() is [{ Blocks.Count: 0 }, { Blocks: var cys }]
            && cys.Order().SequenceEqual(PhaseWire.BlocksInSight(0xA9B6_0019, true).Order()),
            "a character this world shows none of its own players gives no block to the view, so that no other world can tell where it is");
        hidden.Host.Characters[Ann].Unseen = false;
        Step(hidden, clock4, 1.1);
        c.Check(S, link4.SentPhase().OfType<PhaseView>().Last().Blocks.Count == 15, "and does again once it is shown");

        // Three hundred players, each in nine blocks of its own: more than a view may name.
        var (far, link5, clock5) = World(before: t =>
        {
            for (var i = 0; i < 300; i++)
                t.Host.Add(0x5000_1000 + (uint)i, "Far" + Letters(i)).Place = new PhasePlace((uint)(1 + 4 * (i / 60)) << 24 | (uint)(1 + 4 * (i % 60)) << 16 | 0x19, 84, 12, 50, 0);
        });
        for (var i = 0; i < 300; i++)
            far.World.Dn(0x5000_1000 + (uint)i, ["on"]);
        Step(far, clock5, 1.1);
        var own = far.Host.Characters.Values.Where(x => x.Name.StartsWith("Far", StringComparison.Ordinal)).Select(x => x.Place!.Value.Block).ToHashSet();
        List<string> Cut() => far.Logs.Where(l => l.Contains("land blocks", StringComparison.Ordinal)).ToList();
        c.Check(S, link5.SentPhase().OfType<PhaseView>().Last().Blocks is { Count: PhaseWire.MaxBlocks } most && own.Count == 300 && own.All(b => most.Contains(b)) && most.SequenceEqual(most.Order()),
            "of more blocks than a view may name, those players stand in are named before those around them");
        c.Check(S, Cut() is ["Info: this world's players see 2709 land blocks, more than the 2000 phasing takes: some of those around them show no players of other worlds"],
            "and the log says so: " + string.Join("; ", Cut()));
        Step(far, clock5, 1800);
        Step(far, clock5, 1700);
        c.Check(S, Cut().Count == 1, "once an hour at most");
        Step(far, clock5, 200);
        c.Check(S, Cut().Count == 2, "and again when it still is so");

        var (w3, link3, clock3) = World(PhaseConfig.Off);
        Hand(link3, "Bob@bravo", 80, 10);
        Step(w3, clock3);
        c.Check(S, link3.SentPhase().Count == 0 && w3.Host.Game.Count == 0 && w3.World.PhantomCount == 0,
            "a world that does not phase sends no view, and takes nothing the hub hands it");

        // A new link: the view goes again after its welcome.
        link.Down(1);
        Step(w, clock);
        mark = link.Sent.Count;
        link.Up(2);
        w.Pump();
        link.Frame(2, new Welcome(Wire.Protocol, "alpha", "hub test", [new WorldInfo("bravo", "Bravo", true)],
            [Wire.GlobalRoom], Limits.Default));
        Step(w, clock);
        c.Check(S, link.SentPhase(mark).OfType<PhaseView>().Count() == 1, "after a new link's welcome the view goes again");
    }

    private static void Publishing(Checks c)
    {
        var (w, link, clock) = World();
        Hub(link, new PhaseWatched([0xA9B4]));
        Step(w, clock);
        var sent = link.SentPhase();
        var lookAt = sent.FindIndex(m => m is PhaseLooks);
        var stateAt = sent.FindIndex(m => m is PhaseStates);
        c.Check(S, lookAt >= 0 && stateAt > lookAt, "a character in a watched block: its look, then its state");
        c.Check(S, sent.OfType<PhaseLooks>().SelectMany(l => l.Looks).Single().Who.ToString() == "Ann@alpha"
            && sent.OfType<PhaseStates>().SelectMany(s => s.States).ToList() is [var s0]
            && s0.Place == new PhasePlace(Here, 84, 12, 50, 90) && s0.Motion == PhaseMotion.Standing,
            "under its address, where it stands and how it moves");
        c.Check(S, sent.OfType<PhaseLooks>().Single().Looks[0].Appearance.Subpalettes.Count == 1,
            "its look as the world draws it");
        c.Check(S, sent.SelectMany(m => m is PhaseStates st ? st.States.Select(x => x.Who.Key) : []).All(k => k != "cy@alpha"),
            "a character off the network is not phased");

        var mark = link.Sent.Count;
        Step(w, clock, 5);
        c.Check(S, link.SentPhase(mark).Count == 0, "nothing changes, nothing is said");
        Step(w, clock, 5.1);
        c.Check(S, link.SentPhase(mark).OfType<PhaseStates>().Count() == 1, "and its state goes again within ten seconds");

        mark = link.Sent.Count;
        for (var i = 0; i < 20; i++)
        {
            w.Host.Characters[Ann].Place = new PhasePlace(Here, 84 + i, 12, 50, 90);
            Step(w, clock, 0.1);
        }
        var moves = link.SentPhase(mark).OfType<PhaseStates>().Count();
        c.Check(S, moves is >= 3 and <= 5, $"a character running for two seconds is published at most twice a second ({moves})");

        mark = link.Sent.Count;
        Step(w, clock, 1);
        w.Host.Characters[Ann].Motion = PhaseMotion.Standing with { Forward = RunForward, ForwardSpeed = 2.9 };
        Step(w, clock, 0.6);
        c.Check(S, link.SentPhase(mark).OfType<PhaseStates>().SelectMany(s => s.States).LastOrDefault()?.Motion.Forward == RunForward,
            "a change of motion goes");
        mark = link.Sent.Count;
        Step(w, clock, 1);
        Shows(w, Ann, w.Host.Characters[Ann].Motion!, new PhaseAction(Wave));
        Step(w, clock, 0.6);
        c.Check(S, link.SentPhase(mark).OfType<PhaseStates>().SelectMany(s => s.States).Any(s => s.Actions is [{ Command: Wave }]),
            "a motion begun goes with the next state");

        mark = link.Sent.Count;
        w.Host.Characters[Ann].Look = FakeHost.Human with { Parts = [new PhasePart(16, 0x0100_0E5D)] };
        w.World.LookChanged(Ann);
        Step(w, clock, 0.01);
        c.Check(S, link.SentPhase(mark).OfType<PhaseLooks>().SelectMany(l => l.Looks).ToList() is [var newer] && newer.Appearance.Parts[0].Id == 0x0100_0E5D,
            "a look the world showed changed goes at the next turn of its loop");
        mark = link.Sent.Count;
        w.Host.Characters[Ann].Look = FakeHost.Human;
        Step(w, clock, 5);
        c.Check(S, !link.SentPhase(mark).OfType<PhaseLooks>().Any(), "one the world said nothing of is not read for a while");
        Step(w, clock, NetworkWorld.PhaseLookEverySecs - 4.9);
        c.Check(S, link.SentPhase(mark).OfType<PhaseLooks>().Count() == 1, "but goes within ten seconds all the same");
        mark = link.Sent.Count;
        w.Host.Characters[Ann].Look = null;
        w.World.LookChanged(Ann);
        Step(w, clock, 0.3);
        w.Host.Characters[Ann].Look = FakeHost.Human with { Scale = 1.1 };
        Step(w, clock, 0.3);
        c.Check(S, !link.SentPhase(mark).OfType<PhaseGone>().Any() && link.SentPhase(mark).OfType<PhaseLooks>().Single().Looks[0].Appearance.Scale == 1.1,
            "and a look the world cannot say just then is asked again, what was told of it standing until it can");
    }

    /// <summary>The world shows the players around `character` that it moves as `motion`, beginning `actions`.</summary>
    private static void Shows(TestWorld w, uint character, PhaseMotion motion, params PhaseAction[] actions)
    {
        w.Host.Characters[character].Motion = motion;
        w.World.MotionShown(character, motion, actions);
    }

    /// <summary>Each way a character stops being published: the hub is told it is gone.</summary>
    private static void PublishingStops(Checks c)
    {
        void Case(string what, Action<TestWorld, MemoryLink> stop, Action<TestWorld, MemoryLink>? again = null)
        {
            var (w, link, clock) = World();
            Hub(link, new PhaseWatched([0xA9B4, 0xA9B6]));
            Step(w, clock);
            var mark = link.Sent.Count;
            stop(w, link);
            Step(w, clock);
            c.Check(S, link.SentPhase(mark).OfType<PhaseGone>().SelectMany(g => g.Who).Select(a => a.ToString()).SequenceEqual(["Ann@alpha"]),
                $"{what}: the hub is told the character is gone");
            if (again is null)
                return;
            mark = link.Sent.Count;
            again(w, link);
            Step(w, clock, 1);
            var back = link.SentPhase(mark);
            c.Check(S, back.FindIndex(m => m is PhaseLooks) is >= 0 and var l && back.FindIndex(m => m is PhaseStates) > l,
                $"{what}, then back: its look and state go again");
        }
        Case("phasing turned off", (w, _) => w.World.Dn(Ann, ["phase", "off"]), (w, _) => w.World.Dn(Ann, ["phase", "on"]));
        Case("off the network", (w, _) => w.World.Dn(Ann, ["off"]), (w, _) => w.World.Dn(Ann, ["on"]));
        Case("appearing offline", (w, _) => w.Host.Characters[Ann].AppearOffline = true,
            (w, _) => w.Host.Characters[Ann].AppearOffline = false);
        Case("out of the watched blocks", (w, _) => w.Host.Characters[Ann].Place = new PhasePlace(0xA9B8_0019, 1, 1, 1, 0),
            (w, _) => w.Host.Characters[Ann].Place = new PhasePlace(0xA9B6_0019, 1, 1, 1, 0));
        Case("the hub watching it no more", (_, link) => Hub(link, new PhaseWatched([])), (_, link) => Hub(link, new PhaseWatched([0xA9B4])));
        Case("logged out", (w, _) =>
        {
            w.Host.Characters[Ann].Online = false;
            w.World.OnLogout(Ann, "Ann");
            w.World.LeftWorld(Ann);
        });
        Case("logged out, on a server without the friends feature", (w, _) =>
        {
            w.Host.Characters[Ann].Online = false;
            w.World.LeftWorld(Ann);
        });
        Case("standing in a cell the game fences for a house", (w, _) => w.Host.Fenced.Add(Here), (w, _) => w.Host.Fenced.Remove(Here));
        var (w4, link4, clock4) = World();
        Hub(link4, new PhaseWatched([0xA9B4]));
        Step(w4, clock4);
        var mark4 = link4.Sent.Count;
        w4.Host.Characters[Ann].Online = false;
        for (var i = 0; i < 24; i++)
            Step(w4, clock4, 0.25);
        c.Check(S, link4.SentPhase(mark4).OfType<PhaseGone>().SelectMany(g => g.Who).Select(a => a.ToString()).SequenceEqual(["Ann@alpha"]),
            "one gone from the world without a word of it is gone for the hub within a few seconds");
        var (w2, link2, clock2) = World(PhaseConfig.Default with { OffBlocks = new HashSet<ushort> { 0xA9B6 } });
        Hub(link2, new PhaseWatched([0xA9B4]));
        Step(w2, clock2);
        var mark2 = link2.Sent.Count;
        w2.Host.Characters[Ann].Place = new PhasePlace(0xA9B6_0019, 1, 1, 1, 0);
        Step(w2, clock2, 1.1);
        c.Check(S, link2.SentPhase(mark2).OfType<PhaseGone>().Any() && link2.SentPhase(mark2).OfType<PhaseView>().LastOrDefault() is { Blocks.Count: 0 },
            "stepping into a block kept out: gone, and the view sees nothing");
    }

    /// <summary>The world's phase messages keep to paces of their own, apart from the hub's limit of its other messages.</summary>
    private static void Pace(Checks c)
    {
        // A look as large as the bounds allow, one to a frame.
        var big = new Appearance(0x0200_0001, 0x0900_0001, 0x2000_0001, 0x3400_0004, 0x0400_0001,
            Enumerable.Range(0, 64).Select(i => new PhaseSubpalette(0x04FF_FFFF, 255, 255)).ToList(),
            Enumerable.Range(0, 128).Select(i => new PhaseTexture(255, 0x05FF_FFFF, 0x05FF_FFFF)).ToList(),
            Enumerable.Range(0, 64).Select(i => new PhasePart(255, 0x01FF_FFFF)).ToList(), 1.5);
        var slow = Limits.Default with { MessagesPerWorld = new Rate(1, 0.001), PhasePerWorld = new Rate(40, 0.001) };
        const int others = 199;
        var (w, link, clock) = World(limits: slow, before: t =>
        {
            for (var i = 0; i < others; i++)
                t.Host.Add(0x5000_0100 + (uint)i, "Phased" + Letters(i)).Look = big;
        });
        for (var i = 0; i < others; i++)
            w.World.Dn(0x5000_0100 + (uint)i, ["on"]);
        w.World.TellByName(Ann, "Bob@bravo", "held behind the limit");
        Hub(link, new PhaseWatched([0xA9B4]));
        var mark = link.Sent.Count;
        Step(w, clock, 0.25);
        c.Check(S, link.SentPhase(mark).OfType<PhaseLooks>().Count() is > 0 and <= NetworkWorld.PhaseLooksAPass,
            $"however many come to be seen at once, the world reads {NetworkWorld.PhaseLooksAPass} looks a pass");
        for (var i = 0; i < 60; i++)
            Step(w, clock, 0.25);
        var sent = link.SentPhase(mark);
        // Ann's look is small, and may share a frame.
        var looks = sent.OfType<PhaseLooks>().Count() + sent.OfType<PhaseDetailsMessage>().Count() + sent.OfType<PhaseHeldMessage>().Count();
        c.Check(S, looks == 180, $"looks, details and held items go at one pace, nine tenths of the two hundred the hub takes at once ({looks})");
        c.Check(S, sent.OfType<PhaseStates>().Count() <= 36, $"the states at theirs, nine tenths of the hub's forty ({sent.OfType<PhaseStates>().Count()})");
        c.Check(S, sent.Select((m, i) => (m, i)).Where(x => x.m is PhaseStates).All(x => ((PhaseStates)x.m).States.All(st =>
                sent.Take(x.i).OfType<PhaseLooks>().Any(l => l.Looks.Any(k => k.Who.Same(st.Who))))),
            "no state of a character whose look still waits");
        c.Check(S, link.SentMessages().OfType<Tell>().Count() == 0, "while the world's other messages wait for the hub's limit, which phasing does not count against");
    }

    // ---- what a player is shown ----------------------------------------------------------------------

    private static void Shown(Checks c)
    {
        var (w, link, clock) = World();
        Hand(link, "Bob@bravo", 80, 10);
        Step(w, clock);
        var made = Creates(w, Ann);
        var bobId = w.World.PhantomsShownTo(Ann).SingleOrDefault();
        c.Check(S, made is [var m] && m.Name == "Bob@bravo" && StandIns.IsStandIn(m.Id) && m.Id == bobId,
            "a character of another world where Ann stands is shown to her, under its stand-in id and its address");
        c.Check(S, made is [var m2] && m2.Place.Cell == Here && Math.Abs(m2.Place.X - 80) < 1e-4 && Math.Abs(m2.Place.Z - 60) < 1e-4
            && Math.Abs(m2.Place.Heading - 45) < 0.01, "at its x and y, on this world's ground, facing its way");
        c.Check(S, w.World.StandInFor(bobId)?.ToString() == "Bob@bravo", "its id stands for the character, as a tell's sender's does");
        c.Check(S, Creates(w, Cy).Count == 0, "a character off the network is shown nothing");

        var at = w.Host.Game.Count;
        Hub(link, new PhaseStates([State("Bob@bravo", 80.5, 10)]));
        Step(w, clock, 0.01);
        var moved = w.Host.GameTo(Ann, at);
        c.Check(S, moved is [{ Opcode: PhantomOpcodes.Position } p] && ReadPosition(p.Body) is { Exact: true } pos && Math.Abs(pos.Place.X - 80.5) < 1e-4,
            "a short move is a position event, and nothing else while its motion is the same");
        at = w.Host.Game.Count;
        Hub(link, new PhaseStates([State("Bob@bravo", 80.5, 10, motion: PhaseMotion.Standing with { Forward = RunForward, ForwardSpeed = 2.9 })]));
        Step(w, clock, 0.01);
        c.Check(S, w.Host.GameTo(Ann, at) is [{ Opcode: PhantomOpcodes.Motion } mo] && ReadMotion(mo.Body).Motion.Forward == 0x0007,
            "a change of motion is a motion message");
        at = w.Host.Game.Count;
        Hub(link, new PhaseStates([State("Bob@bravo", 80.5, 10, motion: PhaseMotion.Standing with { Forward = RunForward, ForwardSpeed = 2.9 },
            actions: [new PhaseAction(Wave, 1.5)])]));
        Step(w, clock, 0.01);
        c.Check(S, w.Host.GameTo(Ann, at) is [{ Opcode: PhantomOpcodes.Motion } wave] && ReadMotion(wave.Body).Motion.Actions is [(0x0087, 1.5f)],
            "a motion begun is played");
        at = w.Host.Game.Count;
        Hub(link, new PhaseLooks([Look("Bob@bravo", FakeHost.Human with { Textures = [] })]));
        Step(w, clock, 0.01);
        c.Check(S, w.Host.GameTo(Ann, at) is [{ Opcode: PhantomOpcodes.ObjDesc }], "a new look of the same body is an appearance event");
        at = w.Host.Game.Count;
        Hub(link, new PhaseLooks([Look("Bob@bravo", FakeHost.Human with { Setup = 0x0200_004E })]));
        Step(w, clock, 0.01);
        c.Check(S, w.Host.GameTo(Ann, at).Select(g => g.Opcode).SequenceEqual([PhantomOpcodes.Delete, PhantomOpcodes.Create])
            && Creates(w, Ann, at)[0].Setup == 0x0200_004E, "another body is shown again from the start, standing as when first shown");

        at = w.Host.Game.Count;
        Hub(link, new PhaseGone([A("Bob@bravo")]));
        Step(w, clock, 0.01);
        c.Check(S, Deletes(w, Ann, at).SequenceEqual([bobId]) && w.World.PhantomCount == 0, "the hub says it is gone: it is deleted");

        void Goes(string what, Action<TestWorld, MemoryLink, Clock> how)
        {
            var (w2, link2, clock2) = World();
            Hand(link2, "Bob@bravo", 80, 10);
            Step(w2, clock2);
            var id = w2.World.PhantomsShownTo(Ann).Single();
            var mark = w2.Host.Game.Count;
            how(w2, link2, clock2);
            Step(w2, clock2);
            c.Check(S, Deletes(w2, Ann, mark).SequenceEqual([id]) && w2.World.PhantomsShownTo(Ann).Count == 0, $"{what}: it is deleted");
        }
        Goes("nothing heard of it for a minute", (w2, _, clock2) => Step(w2, clock2, PhaseWire.ForgetSecs));
        Goes("its world goes offline", (w2, link2, _) => link2.Frame(1, new WorldChange(new WorldInfo("bravo", "BRAVO", false))));
        Goes("the link goes", (w2, link2, _) => link2.Down(1));
        Goes("Ann squelches it", (w2, _, _) => w2.World.Squelch(Ann, true, 0, "Bob@bravo"));
        Goes("Ann squelches its world", (w2, _, _) => w2.World.Dn(Ann, ["squelch", "bravo"]));
        Goes("the operator blocks it", (w2, _, _) => w2.World.Admin(["block", "Bob@bravo"]));
        Goes("Ann turns phasing off", (w2, _, _) => w2.World.Dn(Ann, ["phase", "off"]));
        Goes("Ann goes into a house", (w2, _, _) => w2.Host.Fenced.Add(Here));
        Goes("Ann goes off the network", (w2, _, _) => w2.World.Dn(Ann, ["off"]));

        var (w3, link3, clock3) = World();
        Hand(link3, "Bob@bravo", 80, 10);
        w3.Host.Characters[Ann].AppearOffline = true;
        Step(w3, clock3);
        c.Check(S, Creates(w3, Ann).Count == 1, "a character appearing offline sees players of other worlds");
        var mark3 = w3.Host.Game.Count;
        w3.Host.Characters[Ann].Online = false;
        w3.World.LeftWorld(Ann);
        w3.Host.Characters[Ann].Online = true;
        w3.World.EnteredWorld(Ann);
        Step(w3, clock3);
        c.Check(S, Deletes(w3, Ann, mark3).Count == 0 && Creates(w3, Ann, mark3).Count == 1,
            "a character back in the world is shown them afresh, sent no deletion for what its last client held, on a server without the friends feature too");
        mark3 = w3.Host.Game.Count;
        w3.Host.Characters[Ann].Online = false;
        w3.Host.Characters[Ann].Online = true;
        w3.World.EnteredWorld(Ann);
        Step(w3, clock3);
        c.Check(S, Deletes(w3, Ann, mark3).Count == 0 && Creates(w3, Ann, mark3).Count == 1,
            "and so is one back before anything was heard of its going");
    }

    /// <summary>Houses are private: a cell the game fences for a house is kept out of phasing on both ends, as a block kept out is.</summary>
    private static void Houses(Checks c)
    {
        const uint yard = 0xA9B4_0011, room = 0xA9B4_0105, open = 0xA9B4_0106;
        var (w, link, clock) = World(before: t =>
        {
            foreach (var r in new[] { room, open })
            {
                t.Host.Indoors.Add(r);
                t.Host.SeenOutside.Add(r);
            }
            t.Host.Fenced.UnionWith([yard, room]);
        });
        Hand(link, "Yan@bravo", 50, 10);
        Hand(link, "Ida@bravo", 100, 10);
        Hand(link, "Rho@bravo", 40, 30, cell: room);
        Hand(link, "Ove@bravo", 41, 30, cell: open);
        Step(w, clock);
        c.Check(S, Creates(w, Ann).Select(m => m.Name).Order(StringComparer.Ordinal).SequenceEqual(["Ida@bravo", "Ove@bravo"]),
            "a character of another world standing in a yard or a room this world fences for a house is not shown there; beside it, and in a room no house has, it is");
        var (w2, link2, clock2) = World(before: t => t.Host.Fenced.Add(0xA9B4_0021));
        Hub(link2, new PhaseLooks([Look("Bob@bravo")]));
        Hub(link2, new PhaseStates([State("Bob@bravo", 90, 10, motion: PhaseMotion.Standing with { Forward = RunForward }, heading: 90) with { Age = 1.5 }]));
        Step(w2, clock2);
        c.Check(S, Creates(w2, Ann) is [{ Place: var stops }] && Math.Abs(stops.X - 94) < 1e-3,
            "one running toward a yard fenced for a house is carried on no farther than the last place before it");

        // This world's own: in a house it is seen nowhere and sees nobody, and is told why.
        Hub(link, new PhaseWatched([0xA9B4]));
        Step(w, clock);
        var ann = w.Host.Characters[Ann];
        var (mark, sent) = (w.Host.Game.Count, link.Sent.Count);
        ann.Place = new PhasePlace(room, 44, 30, 64.5, 0);
        Step(w, clock);
        c.Check(S, link.SentPhase(sent).OfType<PhaseGone>().SelectMany(g => g.Who).Select(a => a.ToString()).SequenceEqual(["Ann@alpha"])
            && Deletes(w, Ann, mark).Count == 2 && w.World.PhantomsShownTo(Ann).Count == 0,
            "a player who goes into a house: gone from every other world, and every phantom gone from its client");
        sent = link.Sent.Count;
        Shows(w, Ann, PhaseMotion.Standing with { Forward = RunForward });
        w.World.LocalSaid(Ann, PhaseSpeech.Say, "home at last");
        Step(w, clock, 11);
        c.Check(S, link.SentPhase(sent).All(m => m is PhaseView { Blocks.Count: 0 }), "nothing it does or says there goes, and its view asks for nothing");
        var said = w.Host.Shown.Count;
        w.World.Dn(Ann, ["phase"]);
        w.World.Dn(Ann, []);
        c.Check(S, w.Host.Shown.Skip(said).ToList() is [{ Text: "Players of other worlds aren't shown here, and don't see or hear you here. Elsewhere you see and hear those who stand where you stand, and they you." }, var status]
            && status.Text.EndsWith(" Players of other worlds aren't shown where you stand.", StringComparison.Ordinal),
            "@dn phase and @dn say it isn't shown there, nor are they");
        ann.Place = new PhasePlace(Here, 84, 12, 60, 90);
        Step(w, clock);
        Step(w, clock, 1);
        c.Check(S, w.World.PhantomsShownTo(Ann).Count == 2 && link.SentPhase(sent).OfType<PhaseLooks>().Any(l => l.Looks.Any(k => k.Who.ToString() == "Ann@alpha")),
            "out of it again: it sees them, and is seen, as before");
    }

    private static void Placement(Checks c)
    {
        var (w, link, clock) = World();
        w.Host.Buildings.Add((0xA9B4, 70, 0, 90, 20));
        w.Host.Indoors.Add(0xA9B4_0105);
        w.Host.SeenOutside.Add(0xA9B4_0105);
        Hand(link, "Bob@bravo", 80, 10);
        Hand(link, "Dee@bravo", 50, 50, cell: 0xA9B4_0106);
        Hub(link, new PhaseLooks([Look("Eve@bravo")]));
        Hub(link, new PhaseStates([State("Eve@bravo", 40, 30, cell: 0xA9B4_0105, z: 64.5)]));
        Step(w, clock);
        var shown = Creates(w, Ann);
        c.Check(S, shown.All(m => m.Name != "Bob@bravo"), "outdoors where this world has a building, a character is not shown");
        c.Check(S, shown.All(m => m.Name != "Dee@bravo"), "nor in an indoor cell this world lacks");
        c.Check(S, shown.SingleOrDefault(m => m.Name == "Eve@bravo") is { } eve && eve.Place.Cell == 0xA9B4_0105 && Math.Abs(eve.Place.Z - 64.5) < 1e-4,
            "in a cell this world has, it stands at its own place");
        w.Host.Buildings.Clear();
        Hub(link, new PhaseStates([State("Bob@bravo", 80.5, 10)]));
        Step(w, clock);
        c.Check(S, Creates(w, Ann).Any(m => m.Name == "Bob@bravo"), "and where the building is gone, it is");

        var (w2, link2, clock2) = World();
        w2.Host.Ground = (_, _, _) => null;
        Hand(link2, "Bob@bravo", 80, 10);
        Step(w2, clock2);
        c.Check(S, Creates(w2, Ann).Count == 0, "where this world cannot say the ground's height, nothing is shown");

        var (w3, link3, clock3) = World();
        w3.Host.Lacks.UnionWith([0x0200_0099u, 0x0400_007Eu]);
        Hand(link3, "Bob@bravo", 80, 10, look: FakeHost.Human with { Setup = 0x0200_0099 });
        Hand(link3, "Dee@bravo", 81, 10);
        Step(w3, clock3);
        var made = Creates(w3, Ann);
        c.Check(S, made.SingleOrDefault(m => m.Name == "Bob@bravo") is { Setup: 0x0200_0001, Subpalettes: 0, Textures: 0, Parts: 0 },
            "a setup this world's files lack makes the plain look");
        c.Check(S, made.SingleOrDefault(m => m.Name == "Dee@bravo") is { Setup: 0x0200_0001, Subpalettes: 0, Textures: 1, Parts: 1 },
            "a palette they lack is left out, with its subpalettes, and the rest is kept");

        var (w4, link4, clock4) = World(PhaseConfig.Default with { Translucency = 0.4, RadarColor = 10 });
        Hand(link4, "Bob@bravo", 80, 10);
        Step(w4, clock4);
        c.Check(S, Creates(w4, Ann) is [{ Radar: 10, Translucency: float t }] && Math.Abs(t - 0.4) < 1e-6,
            "as translucent, and in the radar color, as the operator says");
    }

    private static void Sight(Checks c)
    {
        var (w, link, clock) = World(before: t =>
        {
            t.Host.Indoors.UnionWith([0x0125_0105u, 0x0125_0106u, 0x0125_0107u]);
            t.Host.Sees[0x0125_0105] = [0x0125_0106];
            t.Host.Characters[Ann].Place = new PhasePlace(0x0125_0105, 30, 40, -6, 0);
        });
        Hub(link, new PhaseLooks([Look("Bob@bravo"), Look("Dee@bravo"), Look("Eve@bravo")]));
        Hub(link, new PhaseStates([State("Bob@bravo", 31, 40, 0x0125_0105, z: -6), State("Dee@bravo", 40, 40, 0x0125_0106, z: -6),
            State("Eve@bravo", 50, 40, 0x0125_0107, z: -6)]));
        Step(w, clock);
        var names = Creates(w, Ann).Select(m => m.Name).Order().ToList();
        c.Check(S, names.SequenceEqual(["Bob@bravo", "Dee@bravo"]),
            "in a dungeon, a player sees its cell and the cells it sees, and nothing beyond: " + string.Join(", ", names));

        var (w2, link2, clock2) = World();
        Hand(link2, "Bob@bravo", 10, 10, cell: 0xA9B5_0001);
        Hand(link2, "Dee@bravo", 10, 10, cell: 0xA9B6_0001);
        Step(w2, clock2);
        c.Check(S, Creates(w2, Ann).Select(m => m.Name).SequenceEqual(["Bob@bravo"]),
            "outdoors, a player sees its block and the eight around it");

        // A building: its hall seen from outside, and a back room seen from the hall alone.
        var (w3, link3, clock3) = World(before: t =>
        {
            t.Host.Indoors.UnionWith([0xA9B4_0105u, 0xA9B4_0106u]);
            t.Host.SeenOutside.Add(0xA9B4_0105);
            t.Host.Sees[0xA9B4_0105] = [0xA9B4_0106];
            t.Host.Characters[Ann].Place = new PhasePlace(0xA9B4_0105, 84, 12, 62, 0);
        });
        Hub(link3, new PhaseLooks([Look("Bob@bravo"), Look("Dee@bravo"), Look("Eve@bravo")]));
        Hub(link3, new PhaseStates([State("Bob@bravo", 86, 12, 0xA9B4_0106, z: 62), State("Dee@bravo", 10, 10, 0xA9B5_0001),
            State("Eve@bravo", 10, 10, 0xA9B6_0001)]));
        Step(w3, clock3);
        c.Check(S, Creates(w3, Ann).Select(m => m.Name).Order().SequenceEqual(["Bob@bravo", "Dee@bravo"]),
            "in a building, a player sees the rooms its room sees, and outdoors around it as from outdoors");
        var mark = w3.Host.Game.Count;
        w3.Host.Characters[Ann].Place = new PhasePlace(Here, 84, 12, 60, 0);
        Step(w3, clock3, NetworkWorld.KeepSecs + 0.3);
        Step(w3, clock3, NetworkWorld.KeepSecs);
        c.Check(S, Deletes(w3, Ann, mark).Count == 1 && w3.World.PhantomsShownTo(Ann).Count == 1,
            "and, having stepped outside, no longer the back room");
    }

    private static void Most(Checks c)
    {
        var (w, link, clock) = World(PhaseConfig.Default with { Most = 2 });
        Hand(link, "Far@bravo", 120, 12);
        Hand(link, "Near@bravo", 85, 12);
        Hand(link, "Mid@charlie", 95, 12);
        Step(w, clock);
        c.Check(S, Creates(w, Ann).Select(m => m.Name).Order().SequenceEqual(["Mid@charlie", "Near@bravo"]),
            "a player is shown at most the operator's number, the nearest first");
        var mark = w.Host.Game.Count;
        Hub(link, new PhaseGone([A("Near@bravo")]));
        Step(w, clock);
        c.Check(S, Creates(w, Ann, mark).Select(m => m.Name).SequenceEqual(["Far@bravo"]), "and the next nearest when one goes");
    }

    /// <summary>What the world holds of other worlds' characters, and takes from the hub.</summary>
    private static void Keeping(Checks c)
    {
        var (w, link, clock) = World();
        var plain = new Appearance(0x0200_0001, 0x0900_0001, null, null, null, [], [], [], null);
        for (var i = 0; i < 26; i++)
            Hub(link, new PhaseLooks(Enumerable.Range(i * 100, 100).Select(n => Look($"Many{Letters(n)}@bravo", plain)).ToList()));
        Step(w, clock, 0.01);
        List<string> Full() => w.Logs.Where(l => l.Contains("as many as it holds", StringComparison.Ordinal)).ToList();
        c.Check(S, w.World.PhantomCount == 2_500, $"the world holds at most 2,500 characters of other worlds, a few more than the hub hands it ({w.World.PhantomCount})");
        c.Check(S, Full() is ["Warn: 2500 characters of other worlds stand where this world's players do, as many as it holds: others are not shown"],
            "and the log says so, once for them all: " + string.Join("; ", Full()));
        Hub(link, new PhaseGone([A("Manyaaa@bravo")]));
        Hub(link, new PhaseStates([State("Late@bravo", 80, 10)]));
        Hub(link, new PhaseDetailsMessage([new PhaseDetails(A("Late@bravo"), 5)]));
        Hub(link, new PhaseHeldMessage([new PhaseHeld(A("Late@bravo"), [Staff])]));
        Step(w, clock, 0.01);
        c.Check(S, w.World.PhantomCount == Phantoms.Most - 1, "a place that comes free is taken by nobody whose look has not come");
        Hub(link, new PhaseLooks([Look("Late@bravo", plain), Look("Later@bravo", plain)]));
        Step(w, clock, 58);
        c.Check(S, w.World.PhantomCount == Phantoms.Most && Full().Count == 1, "but by the next look");
        Hub(link, new PhaseLooks([Look("Later@bravo", plain)]));
        Step(w, clock, 2);
        c.Check(S, Full().Count == 2, "a minute later the log says again that there is no room for more");

        var (w2, link2, clock2) = World();
        for (var i = 0; i < 250; i++)
            Hub(link2, new PhaseLooks([Look($"Looked{Letters(i)}@bravo")]));
        Step(w2, clock2, 0.001);
        c.Check(S, w2.World.PhantomCount == 250, $"it takes every look the hub hands it, however many at once: each is sent only once ({w2.World.PhantomCount})");
        Hub(link2, new PhaseStates([State("Unseen@bravo", 80, 10)]));
        Hub(link2, new PhaseLooks([Look("Ann@alpha")]));
        Hub(link2, new PhaseStates([State("Ann@alpha", 80, 10)]));
        Step(w2, clock2, 2);
        c.Check(S, w2.World.PhantomCount == 250 && Creates(w2, Ann).Count == 0,
            "one whose look never came makes no phantom, nor does a character of its own world");
        c.Check(S, w2.World.StoreJson().Contains("Looked", StringComparison.Ordinal) == false,
            "and nothing of a phantom is in the store until one is shown");
        w2.World.Admin(["block", "charlie"]);
        Hub(link2, new PhaseLooks([Look("Mal@charlie")]));
        Step(w2, clock2, 2);
        c.Check(S, w2.World.PhantomCount == 250, "and none is made of a character of a world the operator blocks");
        var (w3, link3, clock3) = World(PhaseConfig.Default with { Most = 200 });
        for (var i = 0; i < 100; i++)
            Hub(link3, new PhaseLooks([Look($"Paced{Letters(i)}@bravo")]));
        for (var i = 0; i < 100; i++)
            Hub(link3, new PhaseStates([State($"Paced{Letters(i)}@bravo", 80, 10)]));
        Step(w3, clock3);
        c.Check(S, w3.World.PhantomCount == 100 && Creates(w3, Ann).Count == 60,
            $"it takes states at half as much again as the hub's pace, a burst of 40, those over it dropped, as the next makes each good ({Creates(w3, Ann).Count})");
    }

    private static void Refusals(Checks c)
    {
        var (w, link, clock) = World();
        Hand(link, "Bob@bravo", 80, 10);
        Step(w, clock);
        var id = w.World.PhantomsShownTo(Ann).Single();
        var shown = w.Host.Shown.Count;
        c.Check(S, w.World.IsPhantom(id) && w.World.RefusePhantom(Ann, id), "a request naming a phantom is the network's");
        c.Check(S, w.Host.Shown.Skip(shown).ToList() is [{ Kind: "system", Text: "That player is on another world." }],
            "and the player is told the player is on another world, and nothing more");
        c.Check(S, !w.World.IsPhantom(Cy) && !w.World.RefusePhantom(Ann, Cy) && !w.World.RefusePhantom(Ann, 0x6FFF_0000),
            "any other is the world's");
        Hub(link, new PhaseHeldMessage([new PhaseHeld(A("Bob@bravo"), [Staff])]));
        Step(w, clock);
        var staff = IdOf(w.Host.GameTo(Ann)[^1].Body);
        (shown, var events) = (w.Host.Shown.Count, w.Host.Events.Count);
        c.Check(S, new[] { id, staff }.All(i => !w.World.RefusePhantom(Cy, i) && !w.World.AppraisePhantom(Cy, i) && !w.World.Selected(Cy, i))
            && w.Host.Shown.Count == shown && w.Host.Events.Count == events,
            "asked of by a player whose client does not hold it, a phantom, or what it holds, is the world's, which has no object by that id");
        c.Check(S, new[] { id, staff }.All(i => w.World.RefusePhantom(Ann, i) && w.World.AppraisePhantom(Ann, i) && w.World.Selected(Ann, i)),
            "and the network's for one whose client holds it");
        var mark = link.Sent.Count;
        w.World.TellById(Ann, id, "hello there");
        Step(w, clock, 0.01);
        c.Check(S, link.SentMessages().Skip(mark).OfType<Tell>().SingleOrDefault() is { } t && t.To.ToString() == "Bob@bravo",
            "a tell to a phantom's id is a tell to its character");
    }

    private static void Command(Checks c)
    {
        var (w, link, _) = World();
        string Said(params string[] words)
        {
            var at = w.Host.Shown.Count;
            w.World.Dn(Ann, words);
            return string.Join("|", w.Host.Shown.Skip(at).Select(s => s.Text));
        }
        c.Check(S, Said("phase") == "You see and hear players of other worlds who stand where you stand, and they see and hear you. Type @dn phase off to stop.",
            "@dn phase, phased");
        c.Check(S, Said("phase", "off") == "You no longer see or hear players of other worlds, and they no longer see or hear you.",
            "@dn phase off");
        c.Check(S, Said("phase") == "You don't see or hear players of other worlds, and they don't see or hear you. Type @dn phase on to start.",
            "@dn phase, not phased");
        c.Check(S, Said().EndsWith(" You don't see players of other worlds where you stand.", StringComparison.Ordinal), "@dn says so too: " + Said());
        c.Check(S, Said("phase", "on") == "You see and hear players of other worlds who stand where you stand, and they see and hear you. Type @dn phase off to stop.",
            "@dn phase on");
        c.Check(S, Said().EndsWith(" You see players of other worlds where you stand, and they see you.", StringComparison.Ordinal), "@dn says so too: " + Said());
        const string line = "@dn phase - show whether you see and hear players of other worlds where you stand";
        c.Check(S, Said("phase", "sideways") == line && Said("phase", "on", "please") == line, "a word @dn phase does not know shows its line");
        c.Check(S, Said("squelch", "charlie") == "Every character of charlie has been squelched. They can still see and hear you: type @dn phase off to stop that.",
            "@dn squelch of a world says what it does not do");
        c.Check(S, w.World.Admin(["block", "Mal@bravo"], Ann)
                == "mal@bravo is blocked for everyone on this world. It can still see and hear this world's players where they stand; a block of its whole world stops that too."
            && w.World.Admin(["block", "charlie"], Ann) == "charlie is blocked for everyone on this world.",
            "the block of one character says what it does not do; a world's stops both ways, and says no more");
        link.Down(1);
        w.Pump();
        c.Check(S, Said("phase") == "The hub is away just now. When it is back, you will see and hear players of other worlds who stand where you stand, and they you.",
            "@dn phase while the hub is away");
        Said("off");
        c.Check(S, Said("phase") == "Type @dn on to join the Dereth Network. Then you will see and hear players of other worlds who stand where you stand, and they you.",
            "@dn phase, off the network");
        c.Check(S, Said("phase", "off").StartsWith("You no longer see or hear", StringComparison.Ordinal) && w.World.SettingsOf(Ann) is { On: false, Phase: false }
            && Said("on").Split('|').Length == 2 && w.World.SettingsOf(Ann) is { On: true, Phase: false },
            "the choice is taken off the network too, and kept through @dn on, which then says nothing of phasing");
        Said("off");
        Said("phase", "on");
        var on = Said("on").Split('|');
        c.Check(S, on.Length == 3 && on[2] == NetworkWorld.PhasedOnLine
            && NetworkWorld.PhasedOnLine == "Players of other worlds who stand where you stand can see you and hear what you say aloud, and you can see and hear them. Some you can't see may hear you too. Type @dn phase off to stay out of it.",
            "@dn on, on a world that phases, says so in a third line");
        var help = Said("help").Split('\n');
        c.Check(S, help.Length == NetworkWorld.Commands.Count + 3 && help.SkipLast(3).SequenceEqual(NetworkWorld.Help().Split('\n')) && help[^3] == line
            && help[^2] == "@dn phase on - see and hear players of other worlds where you stand, and be seen and heard by them"
            && help[^1] == "@dn phase off - stop seeing and hearing players of other worlds, and being seen and heard by them",
            "the help ends with the phase commands on a world that phases");

        var (w2, _, _) = World(PhaseConfig.Off);
        var at2 = w2.Host.Shown.Count;
        w2.World.Dn(Ann, ["phase"]);
        c.Check(S, w2.Host.Shown.Skip(at2).Single().Text
                == "This world doesn't show players of other worlds now. When it does, you will see and hear those who stand where you stand, and they you.",
            "@dn phase, the world not phasing");
        at2 = w2.Host.Shown.Count;
        w2.World.Dn(Ann, []);
        w2.World.Dn(Ann, ["squelch", "bravo"]);
        c.Check(S, w2.Host.Shown.Skip(at2).ToList() is [var status, { Text: "Every character of bravo has been squelched." }]
            && !status.Text.Contains("other worlds where", StringComparison.Ordinal), "and nothing else a player reads there speaks of it");
        at2 = w2.Host.Shown.Count;
        w2.World.Dn(Ann, ["off"]);
        w2.World.Dn(Ann, ["on"]);
        c.Check(S, w2.Host.Shown.Skip(at2).Count() == 3 && NetworkWorld.Help().Split('\n').Length == NetworkWorld.Commands.Count,
            "@dn on says two lines, and the help names no phase command, where the world does not phase");

        // Taking part, but not seen where it stands: why, the first that holds of a block kept out, hidden, and appearing offline.
        var (w3, _, _) = World(PhaseConfig.Default with { OffBlocks = new HashSet<ushort> { 0xA9B6 } });
        var ann = w3.Host.Characters[Ann];
        (string Phase, string Status) Replies(PhasePlace at, bool unseen, bool offline)
        {
            (ann.Place, ann.Unseen, ann.AppearOffline) = (at, unseen, offline);
            var from = w3.Host.Shown.Count;
            w3.World.Dn(Ann, ["phase"]);
            w3.World.Dn(Ann, []);
            return (w3.Host.Shown[from].Text, w3.Host.Shown[from + 1].Text);
        }
        var (here, kept) = (new PhasePlace(Here, 84, 12, 50, 90), new PhasePlace(0xA9B6_0019, 84, 12, 50, 90));
        const string keptOut = "Players of other worlds aren't shown here, and don't see or hear you here. Elsewhere you see and hear those who stand where you stand, and they you.";
        const string hidden = "While you are hidden, players of other worlds don't see or hear you, and you see them only where others of this world stand.";
        const string offline = "You see and hear players of other worlds who stand where you stand, but while you appear offline they don't see or hear you.";
        c.Check(S, Replies(kept, true, true) is (keptOut, var s1) && s1.EndsWith(" Players of other worlds aren't shown where you stand.", StringComparison.Ordinal),
            "@dn phase and @dn, standing in a block kept out (hidden and appearing offline too): it isn't shown there, nor are they");
        c.Check(S, Replies(here, true, true) is (hidden, var s2) && s2.EndsWith(" While you are hidden, players of other worlds don't see you.", StringComparison.Ordinal),
            "hidden by its own world (appearing offline too): they don't see it, and it sees them only where others of this world stand");
        c.Check(S, Replies(here, false, true) is (offline, var s3)
            && s3.EndsWith(" You see players of other worlds where you stand; while you appear offline, they don't see you.", StringComparison.Ordinal),
            "appearing offline: it sees them, and they don't see it");
        c.Check(S, Replies(here, false, false) is ("You see and hear players of other worlds who stand where you stand, and they see and hear you. Type @dn phase off to stop.", var s4)
            && s4.EndsWith(" You see players of other worlds where you stand, and they see you.", StringComparison.Ordinal),
            "none of them: as ever");
    }

    /// <summary>A character's settings as the store's file holds them.</summary>
    private static string SettingsJson(string store, uint character)
    {
        using var d = System.Text.Json.JsonDocument.Parse(store);
        return d.RootElement.GetProperty("characters").GetProperty(character.ToString(System.Globalization.CultureInfo.InvariantCulture))
            .GetProperty("settings").GetRawText();
    }

    private static void Store(Checks c)
    {
        var (w, _, _) = World();
        var before = w.World.StoreJson();
        using (var settings = System.Text.Json.JsonDocument.Parse(SettingsJson(before, Ann)))
            c.Check(S, !before.Contains("\"phase\"", StringComparison.Ordinal)
                && settings.RootElement.EnumerateObject().Select(p => p.Name).SequenceEqual(["on"]),
                "a character phasing, as all do, is written as before: on alone");
        c.Check(S, before.Contains("\"phase_told\": true", StringComparison.Ordinal) && NetworkStore.FromJson(before).Characters[Ann].PhaseTold
            && !NetworkStore.FromJson("""{"characters":{"1342177281":{"settings":{"on":true},"friends":{},"squelched":{},"squelched_worlds":[]}}}""").Characters[Ann].PhaseTold,
            "and that its player was told of phasing is kept beside it");
        w.World.Dn(Ann, ["phase", "off"]);
        var after = w.World.StoreJson();
        c.Check(S, after.Contains("\"phase\": false", StringComparison.Ordinal), "phasing turned off is kept: " + after);
        w.World.Dn(Ann, ["off"]);
        w.World.Dn(Ann, ["on"]);
        c.Check(S, w.World.SettingsOf(Ann) is { On: true, Phase: false }, "@dn off and @dn on keep it");
        var store = NetworkStore.FromJson(after);
        c.Check(S, store.Characters[Ann].Settings == new CharacterSettings(true, false)
            && SettingsJson(store.ToJson(), Ann) == SettingsJson(after, Ann), "and it reads back as written");
        var old = NetworkStore.FromJson("""{"characters":{"1342177281":{"settings":{"on":true},"friends":{},"squelched":{},"squelched_worlds":[]}}}""");
        c.Check(S, old.Characters[Ann].Settings == CharacterSettings.OnNetwork && old.Characters[Ann].Settings.Phase,
            "a record that names no phase reads as phased");
        w.World.Dn(Ann, ["phase", "on"]);
        c.Check(S, SettingsJson(w.World.StoreJson(), Ann) == SettingsJson(before, Ann), "and turned on again, its settings are written as they were");
    }
}
