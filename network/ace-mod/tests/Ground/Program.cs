// Tries what the mod reads of ACE's physics and of the game's files (Dereth.Network/Ace/AceGround.cs and
// AceFiles.cs) on the real ones, in a process that runs none of ACE's world: bodies like a player's are
// dropped by ACE's own physics all over the game's world, and the mod must have a character that says it
// stands where one came to rest stand there too, and be in the room it is in; and the bounds on what a
// player of another world may look like must let through every look the game's files give a player;
// and every cell the files fence for a house must read as fenced, and no other. The places are the same
// on every run.
//
// Usage: Dereth.Network.Ground --ace <ACE server folder> --dats <folder of client_cell_1.dat and client_portal.dat>
//        Dereth.Network.Ground --ace <...> --dats <...> --instrument phasing-load --hub <hub executable>
//   The second runs the harness's phasing-load instrument (tests/PhasingLoad.cs) instead of the checks,
//   with what stands where as ACE's own physics has it on the game's files, in Holtburg.

using System.Runtime.CompilerServices;
using System.Runtime.Loader;
using System.Text;
using System.Numerics;
using ACE.DatLoader;
using ACE.DatLoader.FileTypes;
using ACE.Entity.Enum;
using ACE.Server.Physics;
using ACE.Server.Physics.Animation;
using ACE.Server.Physics.Common;
using Dereth.Network;
using EnvCell = ACE.Server.Physics.Common.EnvCell;
using Position = ACE.Server.Physics.Common.Position;

string? ace = null, dats = null, instrument = null, hub = null;
for (var i = 0; i + 1 < args.Length; i += 2)
{
    if (args[i] == "--ace")
        ace = Path.GetFullPath(args[i + 1]);
    else if (args[i] == "--dats")
        dats = Path.GetFullPath(args[i + 1]);
    else if (args[i] == "--instrument")
        instrument = args[i + 1];
    else if (args[i] == "--hub")
        hub = Path.GetFullPath(args[i + 1]);
}
if (ace is null || dats is null)
{
    Console.WriteLine("usage: Dereth.Network.Ground --ace <ACE server folder> --dats <folder of client_cell_1.dat and client_portal.dat>");
    return 2;
}
AssemblyLoadContext.Default.Resolving += (ctx, name) =>
{
    var f = Path.Combine(ace, name.Name + ".dll");
    return File.Exists(f) ? ctx.LoadFromAssemblyPath(f) : null;
};
Encoding.RegisterProvider(CodePagesEncodingProvider.Instance);
if (instrument is not null)
{
    if (instrument != "phasing-load" || hub is null)
    {
        Console.WriteLine("usage: Dereth.Network.Ground --ace <ACE server folder> --dats <folder> --instrument phasing-load --hub <hub executable>");
        return 2;
    }
    return await Instrument.Run(dats, hub);
}
return Trial.Run(dats);

internal static class Instrument
{
    /// <summary>The phasing-load instrument, what stands where as ACE's physics has it on the files in `dats`.</summary>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static async Task<int> Run(string dats, string hub)
    {
        DatManager.Initialize(dats, keepOpen: true);
        if (DatManager.CellDat is null || DatManager.PortalDat is null)
        {
            Console.WriteLine("FAILED no client_cell_1.dat and client_portal.dat in " + dats);
            return 1;
        }
        _ = new PhysicsEngine(new ObjectMaint(), new SmartBox()) { Server = false };
        // As the mod asks ACE (AceHost): one it cannot say of is in a room, and fenced.
        static T Asked<T>(T without, Func<T> ask)
        {
            try
            {
                return ask();
            }
            catch (Exception)
            {
                return without;
            }
        }
        await Dereth.Network.Harness.PhasingLoad.Run(hub, new Dereth.Network.Harness.WorldGround(
            (cell, x, y) => Asked((LandPoint?)null, () => AceGround.Land(cell, x, y)),
            (at, lowest) => Asked((UnderPoint?)null, () => AceGround.Under(at, lowest)),
            at => Asked((uint?)null, () => AceGround.Room(at)),
            at => Asked(true, () => AceGround.InRoom(at)),
            cell => Asked(true, () => AceGround.Restricted(cell))));
        return 0;
    }
}

internal static class Trial
{
    /// <summary>How near where its body rests a character must stand, in meters.</summary>
    private const double Near = 0.01;

    private static int failed;

    private static void Check(bool ok, string what)
    {
        Console.WriteLine($"{(ok ? "ok    " : "FAILED")} {what}");
        failed += ok ? 0 : 1;
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    public static int Run(string dats)
    {
        DatManager.Initialize(dats, keepOpen: true);
        if (DatManager.CellDat is null || DatManager.PortalDat is null)
        {
            Console.WriteLine("FAILED no client_cell_1.dat and client_portal.dat in " + dats);
            return 1;
        }
        // Without a server ACE's physics loads the blocks it is asked for from the files alone.
        _ = new PhysicsEngine(new ObjectMaint(), new SmartBox()) { Server = false };
        Outdoors(blocks: 1_500);
        Indoors(rooms: 2_000);
        Houses(blocks: 300);
        Looks();
        Console.WriteLine(failed == 0 ? "all checks passed" : $"{failed} check(s) failed");
        return failed == 0 ? 0 : 1;
    }

    // ---- bodies ----------------------------------------------------------------------------------------

    /// <summary>A body like a human's, that falls.</summary>
    private static PhysicsObj Human()
    {
        var body = PhysicsObj.makeObject(0x0200_0001, 0x5000_0001, true);
        body.set_state(PhysicsState.Gravity | PhysicsState.ReportCollisions, false);
        return body;
    }

    /// <summary>
    /// Where `body`, dropped from `from` in `cell`, first comes to rest within `most` meters, on ground a
    /// body can stand on; null when it does not. In small steps, so that what it meets first is what it
    /// rests on.
    /// </summary>
    private static (ObjCell Cell, Vector3 At)? Rests(PhysicsObj body, ObjCell cell, Vector3 from, float most)
    {
        const float step = 0.25f;
        body.CurCell = cell;
        body.Position = new Position(cell.ID, new AFrame(from, Quaternion.Identity));
        body.TransientState = 0;
        for (var fallen = 0f; fallen < most; fallen += step)
        {
            var to = new Position(body.Position);
            to.Frame.Origin.Z -= step;
            Transition? moved;
            try
            {
                moved = body.transition(body.Position, to, false);
            }
            catch (NullReferenceException)
            {
                // ACE's physics at the edge of what it has.
                return null;
            }
            if (moved?.SpherePath.CurCell is not { } now)
                return null;
            (body.CurCell, body.Position) = (now, new Position(moved.SpherePath.CurPos));
            if (moved.CollisionInfo.ContactPlaneValid)
                return moved.CollisionInfo.ContactPlane.Normal.Z >= PhantomMotion.WalkableNormalZ ? (now, body.Position.Frame.Origin) : null;
        }
        return null;
    }

    private static bool Outside(uint cell) => (cell & 0xFFFF) < 0x100;

    /// <summary>The place at `at` in the block of `cell`, in the outdoor cell it is over.</summary>
    private static PhasePlace Over(uint cell, Vector3 at) =>
        new((cell & 0xFFFF_0000) | (uint)((int)(at.X / 24) * 8 + (int)(at.Y / 24) + 1), at.X, at.Y, at.Z, 0);

    private static bool OnBlock(Vector3 at) => at.X is >= 0 and < 192 && at.Y is >= 0 and < 192;

    // ---- what is tried ---------------------------------------------------------------------------------

    /// <summary>Bodies dropped over buildings, over fixed objects and anywhere: where each came to rest, a character that says it stands there must stand.</summary>
    private static void Outdoors(int blocks)
    {
        var body = Human();
        var random = new Random(1);
        float Within(float reach) => ((float)random.NextDouble() * 2 - 1) * reach;
        int rest = 0, right = 0, wading = 0, wadingRight = 0, onThings = 0, onThingsRight = 0;
        foreach (var id in DatManager.CellDat.AllFiles.Keys.Where(k => (k & 0xFFFF) == 0xFFFE).Order().OrderBy(_ => random.Next()).Take(blocks).ToList())
        {
            var block = LScape.get_landblock(id);
            var over = block.Buildings.SelectMany(b => Enumerable.Repeat(b.Position.Frame.Origin, 12)).Select(o => o + new Vector3(Within(10), Within(10), 10 + Within(10)))
                .Concat(block.StaticObjects.Concat(block.Scenery).OrderBy(_ => random.Next()).Take(20)
                    .Select(o => o.Position.Frame.Origin + new Vector3(Within(2.5f), Within(2.5f), 4 + Within(4))))
                .Concat(Enumerable.Range(0, 6).Select(_ => new Vector3(96 + Within(96), 96 + Within(96), float.NegativeInfinity))).ToList();
            foreach (var spot in over.Where(OnBlock))
            {
                var land = AceGround.Land(Over(id, spot).Cell, spot.X, spot.Y)!.Value;
                var from = spot with { Z = Math.Max(spot.Z, (float)land.Z + 1) };
                if (Rests(body, LScape.get_landcell(Over(id, from).Cell), from, from.Z - (float)land.Z + 3) is not { } lies || !Outside(lies.Cell.ID) || !OnBlock(lies.At))
                    continue;
                var at = Over(lies.Cell.ID, lies.At);
                if (AceGround.InRoom(at with { Z = at.Z + 0.5 }))
                    continue;
                var ground = AceGround.Land(at.Cell, at.X, at.Y)!.Value.Z;
                var onLand = Math.Abs(ground - at.Z) <= Near;
                var stands = onLand || AceGround.Under(at, Math.Max(ground, at.Z - 10)) is { Z: double z } && Math.Abs(z - at.Z) <= Near;
                rest++;
                right += stands ? 1 : 0;
                // Under the face of the land itself: in water.
                if (LScape.get_landblock(at.Cell).GetZ(lies.At) - at.Z > 0.05)
                    (wading, wadingRight) = (wading + 1, wadingRight + (stands ? 1 : 0));
                else if (!onLand)
                    (onThings, onThingsRight) = (onThings + 1, onThingsRight + (stands ? 1 : 0));
            }
        }
        // A few that ACE has caught on an edge as they fell are nowhere a body can stay.
        Check(rest > 20_000 && right >= rest * 0.995, $"outdoors {right} of {rest} characters stand where their bodies rest (99.5% must)");
        Check(onThings > 3_000 && onThingsRight >= onThings * 0.98, $"on roofs, bridges, rocks and steps {onThingsRight} of {onThings} do (98% must)");
        Check(wading > 1_000 && wadingRight == wading, $"in water {wadingRight} of {wading} do, as deep as they wade (all must)");
    }

    /// <summary>Bodies dropped in rooms: the room each came to rest in must be the one the mod says, asked of that room or of one that sees it; and one in a building is in a room by the outdoor cell it is over too.</summary>
    private static void Indoors(int rooms)
    {
        var body = Human();
        var random = new Random(2);
        int rest = 0, same = 0, lost = 0, next = 0, nextSame = 0, houses = 0, housesTold = 0;
        foreach (var id in DatManager.CellDat.AllFiles.Keys.Where(k => (k & 0xFFFF) is >= 0x100 and < 0xFFFE).Order().OrderBy(_ => random.Next()).Take(rooms).ToList())
        {
            if (LScape.get_landcell(id) is not EnvCell { CellStructure: not null } room || room.Environment?.Cells.GetValueOrDefault(room.CellStructureID) is not { } shape)
                continue;
            var corners = shape.VertexArray.Vertices.Values.Select(v => room.Pos.Frame.LocalToGlobal(v.Origin)).ToList();
            var (low, high) = (corners.Aggregate(Vector3.Min), corners.Aggregate(Vector3.Max));
            for (var i = 0; i < 4; i++)
            {
                var from = low + new Vector3((float)random.NextDouble(), (float)random.NextDouble(), 0.3f) * (high - low);
                if (!room.point_in_cell(from) || Rests(body, room, from, 6) is not { } lies || Outside(lies.Cell.ID) || lies.Cell is not EnvCell own)
                    continue;
                var at = new PhasePlace(own.ID, lies.At.X, lies.At.Y, lies.At.Z + 0.5, 0);
                var told = AceGround.Room(at);
                rest++;
                same += told == own.ID ? 1 : 0;
                lost += told is not uint t || Outside(t) ? 1 : 0;
                if (own.VisibleCells.Values.FirstOrDefault(c => c is not null && c.ID != own.ID && c.VisibleCells.Values.Any(v => v?.ID == own.ID)) is { } sees)
                    (next, nextSame) = (next + 1, nextSame + (AceGround.Room(at with { Cell = sees.ID }) is uint s && !Outside(s) ? 1 : 0));
                var over = Over(own.ID, lies.At) with { Z = at.Z };
                if (OnBlock(lies.At) && LScape.get_landcell(over.Cell) is LandCell { Building: not null } && AceGround.Land(over.Cell, at.X, at.Y) is { } land && lies.At.Z >= land.Z)
                    (houses, housesTold) = (houses + 1, housesTold + (AceGround.InRoom(over) ? 1 : 0));
            }
        }
        // Rooms that share a wall may both hold a place by it.
        Check(rest > 2_000 && lost == 0 && same >= rest * 0.998, $"indoors {same} of {rest} characters are in the room their bodies rest in (99.8% must), {lost} in none (none may)");
        Check(next > 2_000 && nextSame == next, $"named by a room that sees it, {nextSame} of {next} are in one (all must)");
        Check(houses > 50 && housesTold == houses, $"over the land in a building, {housesTold} of {houses} are in a room by the outdoor cell too (all must)");
    }

    /// <summary>
    /// Blocks whose files fence some of their cells for a house: each yard their restriction table names and
    /// each room whose own file names a restriction object reads as fenced, as ACE's physics loads them,
    /// and every other cell of theirs does not.
    /// </summary>
    private static void Houses(int blocks)
    {
        var random = new Random(3);
        int yards = 0, yardsTold = 0, rooms = 0, roomsTold = 0, others = 0, othersTold = 0, seen = 0;
        foreach (var id in DatManager.CellDat.AllFiles.Keys.Where(k => (k & 0xFFFF) == 0xFFFE).Order().OrderBy(_ => random.Next()).ToList())
        {
            if (seen >= blocks)
                break;
            var info = DatManager.CellDat.ReadFromDat<LandblockInfo>(id);
            if (info.RestrictionTables.Count == 0)
                continue;
            seen++;
            var block = id & 0xFFFF_0000;
            for (var c = 1u; c <= 64; c++)
            {
                var (fenced, told) = (info.RestrictionTables.ContainsKey(block | c), AceGround.Restricted(block | c));
                if (fenced)
                    (yards, yardsTold) = (yards + 1, yardsTold + (told ? 1 : 0));
                else
                    (others, othersTold) = (others + 1, othersTold + (told ? 1 : 0));
            }
            for (var n = 0u; n < info.NumCells; n++)
            {
                var cell = block | (0x100 + n);
                if (!DatManager.CellDat.AllFiles.ContainsKey(cell))
                    continue;
                var (fenced, told) = (DatManager.CellDat.ReadFromDat<ACE.DatLoader.FileTypes.EnvCell>(cell).RestrictionObj != 0, AceGround.Restricted(cell));
                if (fenced)
                    (rooms, roomsTold) = (rooms + 1, roomsTold + (told ? 1 : 0));
                else
                    (others, othersTold) = (others + 1, othersTold + (told ? 1 : 0));
            }
        }
        Check(seen == blocks && yards > 0 && yardsTold == yards, $"in {seen} blocks with houses, {yardsTold} of {yards} yards fenced for a house read as fenced (all must)");
        Check(rooms > 500 && roomsTold == rooms, $"{roomsTold} of {rooms} of their rooms fenced for a house read as fenced (all must)");
        Check(others > 10_000 && othersTold == 0, $"{othersTold} of their {others} other cells do (none may)");
    }

    /// <summary>
    /// Every kind of player the game's files make, bare and in each thing they can wear: shown as it is; and
    /// its motion table is one phantoms move by, as fast as players are known to go.
    /// </summary>
    private static void Looks()
    {
        var host = new AceHost();
        var looks = new PhantomLooks(host);
        var worn = DatManager.PortalDat.AllFiles.Keys.Where(k => k >> 24 == 0x10).Select(DatManager.PortalDat.ReadFromDat<ClothingTable>).ToList();
        int asked = 0, shown = 0, kinds = 0, moved = 0, stances = 0, alike = 0;
        var (at, fights) = (new List<Strides>(), new List<Strides>());
        foreach (var kind in DatManager.PortalDat.CharGen.HeritageGroups.Values.SelectMany(g => g.Genders.Values))
        {
            var bare = new Appearance(kind.SetupID, kind.MotionTable, kind.SoundTable, kind.PhysicsTable, kind.BasePalette, [], [], [], kind.Scale / 100.0);
            foreach (var parts in worn.Select(t => t.ClothingBaseEffects.GetValueOrDefault(kind.SetupID)).Where(e => e is not null)
                         .Select(e => e!.CloObjectEffects.Select(o => new PhasePart((byte)o.Index, o.ModelId)).ToList()).Prepend([]))
            {
                var look = bare with { Parts = parts };
                asked++;
                shown += looks.Shown(look) is var s && s.Setup == look.Setup && s.Scale == look.Scale && s.Parts.SequenceEqual(parts) ? 1 : 0;
            }
            kinds++;
            bool Plays(MotionCommand c) => host.MotionTableHas(kind.MotionTable, (uint)c);
            var peace = looks.StridesOf(kind.MotionTable, bare.Scale, PhaseWire.NonCombat);
            moved += Plays(MotionCommand.WalkForward) && Plays(MotionCommand.RunForward) && Plays(MotionCommand.SideStepRight) && Plays(MotionCommand.TurnRight)
                && peace is { Run: > 3.5 and < 4.2, Walk: > 2 and < 2.7, Turn: > 1.49 and < 1.51 } ? 1 : 0;
            at.Add(peace);
            foreach (var stance in new[] { MotionStance.HandCombat, MotionStance.SwordCombat, MotionStance.BowCombat, MotionStance.SwordShieldCombat,
                         MotionStance.CrossbowCombat, MotionStance.TwoHandedSwordCombat, MotionStance.DualWieldCombat, MotionStance.ThrownWeaponCombat, MotionStance.Magic })
            {
                if (!host.MotionTableHas(kind.MotionTable, (uint)stance))
                    continue;
                var fight = looks.StridesOf(kind.MotionTable, bare.Scale, (uint)stance);
                stances++;
                alike += fight.Walk > 0 && fight.Walk <= peace.Walk && fight.Aside > 0 && fight.Run == peace.Run && fight.AsideToo == peace.AsideToo ? 1 : 0;
                fights.Add(fight);
            }
        }
        static string Of(IEnumerable<Strides> of, Func<Strides, double> what) => FormattableString.Invariant($"{of.Min(what):0.00} to {of.Max(what):0.00}");
        foreach (var (when, of) in new[] { ("at peace", at), ("in a fight", fights) })
            Console.WriteLine($"  {when}: walking {Of(of, s => s.Walk)} meters a second, running {Of(of, s => s.Run)}, aside {Of(of, s => s.Aside)}, aside while going ahead {Of(of, s => s.AsideToo)}");
        Check(asked > 10_000 && shown == asked, $"{shown} of {asked} looks of the game's players are shown as they are (all must)");
        Check(kinds > 20 && moved == kinds, $"{moved} of {kinds} kinds of player walk, run, step aside and turn by their motion tables, at peace as fast as a player does (all must)");
        Check(stances > 100 && alike == stances, $"in {alike} of {stances} of their stances for a fight they run as they do at peace, and walk no faster (all must)");
        var known = new (MotionStance Stance, double Walk, double Aside)[] { (MotionStance.NonCombat, 2.6, 1.2), (MotionStance.HandCombat, 1.3, 0.57), (MotionStance.SwordCombat, 1.36, 0.49),
            (MotionStance.BowCombat, 1.15, 0.76), (MotionStance.ThrownWeaponCombat, 0.73, 0.49), (MotionStance.Magic, 1.21, 0.97) };
        var right = known.Count(k => host.StridesOf(0x0900_0001, (uint)k.Stance) is { } s && Math.Abs(s.Walk - k.Walk) < 0.01 && Math.Abs(s.Aside - k.Aside) < 0.01
            && Math.Abs(s.Run - 4) < 0.01 && Math.Abs(s.AsideToo - 1.25) < 0.01);
        Check(right == known.Length, $"a human's strides are right in {right} of {known.Length} stances (all must)");
    }
}
