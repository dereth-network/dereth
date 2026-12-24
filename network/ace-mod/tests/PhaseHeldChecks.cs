// Phasing on the world half: what characters hold. Out: what a published character holds goes after
// its look and before its state, again at once when it wields or puts anything away (and with its
// look when only its look changed), with no items once it holds nothing, never for a character that
// never held anything, and always within the link's bounds. In: each item a phantom holds is created
// after the phantom, under an id of the held block, held at its place in its frame, without gravity
// and hidden from the client's lists; each change is shown by place (gone, new, a new body, moved,
// recolored); items its world sends before its look are kept for it; every item is deleted before
// its phantom, created again with it and for each player newly shown it; and a request or an
// examination naming an item is its phantom's.

namespace Dereth.Network.Harness;

internal static partial class PhaseChecks
{
    private static readonly PhaseHeldItem Staff = new(1, 1, 0x0200_0ABC, 0x0400_007E, [new PhaseSubpalette(0x0400_02BD, 0, 8)], [], [],
        null, null, "Ebon Staff");

    private static readonly PhaseHeldItem Shield = new(3, 6, 0x0200_0DEF, null, [], [], [], null, null, "Kite Shield");

    private static List<PhaseHeld> HeldSince(MemoryLink link, int mark) =>
        link.SentPhase(mark).OfType<PhaseHeldMessage>().SelectMany(m => m.Held).ToList();

    /// <summary>A held item's `Item_CreateObject` body as the client reads it.</summary>
    private sealed record HeldMade(uint Id, uint PhysicsFlags, uint State, uint Placement, uint Cell, uint Setup, uint Parent, uint Location,
        float? Scale, float? Translucency, uint WeenieFlags, string Name, uint Type, uint DescriptionFlags, bool Exact);

    private static HeldMade ReadHeldCreate(byte[] b)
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
        var placement = (pd & 0x20000) != 0 ? r.ReadUInt32() : 0;
        uint cell = 0;
        if ((pd & 0x8000) != 0)
        {
            cell = r.ReadUInt32();
            for (var i = 0; i < 7; i++)
                r.ReadSingle();
        }
        var setup = (pd & 0x01) != 0 ? r.ReadUInt32() : 0;
        uint parent = 0, location = 0;
        if ((pd & 0x20) != 0)
        {
            parent = r.ReadUInt32();
            location = r.ReadUInt32();
        }
        float? scale = (pd & 0x80) != 0 ? r.ReadSingle() : null;
        float? translucency = (pd & 0x40000) != 0 ? r.ReadSingle() : null;
        for (var i = 0; i < 9; i++)
            r.ReadUInt16();
        Align(r);
        var wf = r.ReadUInt32();
        var name = Payload.ReadString16L(r);
        Packed(r);
        Packed(r);
        var type = r.ReadUInt32();
        var desc = r.ReadUInt32();
        Align(r);
        return new HeldMade(id, pd, state, placement, cell, setup, parent, location, scale, translucency, wf, name, type, desc,
            r.BaseStream.Position == b.Length);
    }

    /// <summary>An `Item_ParentEvent` body: the parent, the child, the holding place and the placement frame.</summary>
    private static (uint Parent, uint Child, uint Location, uint Placement, bool Exact) ReadParentEvent(byte[] b) =>
        (BitConverter.ToUInt32(b, 0), BitConverter.ToUInt32(b, 4), BitConverter.ToUInt32(b, 8), BitConverter.ToUInt32(b, 12), b.Length == 20);

    // ---- what this world's characters hold -------------------------------------------------------------

    private static void HeldOut(Checks c)
    {
        var (w, link, clock) = World(before: t => t.Host.Characters[Ann].Held = [Staff]);
        Hub(link, new PhaseWatched([0xA9B4]));
        Step(w, clock);
        var sent = link.SentPhase();
        var lookAt = sent.FindIndex(m => m is PhaseLooks);
        var heldAt = sent.FindIndex(m => m is PhaseHeldMessage);
        var stateAt = sent.FindIndex(m => m is PhaseStates);
        c.Check(S, lookAt >= 0 && heldAt > lookAt && stateAt > heldAt
            && sent[heldAt] is PhaseHeldMessage { Held: [var h] } && h.Who.ToString() == "Ann@alpha" && h.Items.SequenceEqual([Staff]),
            "what a character holds goes after its look and before its state: each item as its world shows it held");
        var mark = link.Sent.Count;
        Step(w, clock, NetworkWorld.PhaseLookEverySecs + 0.1);
        c.Check(S, HeldSince(link, mark).Count == 0, "unchanged, it goes once");
        var ann = w.Host.Characters[Ann];
        mark = link.Sent.Count;
        ann.Held = [Staff, Shield];
        Step(w, clock, 0.3);
        c.Check(S, HeldSince(link, mark) is [{ Items.Count: 2 }], "wielding a shield: what it holds goes again at once, not at the next look");
        mark = link.Sent.Count;
        ann.Held = [Staff with { Subpalettes = [new PhaseSubpalette(0x0400_02BE, 0, 8)] }, Shield];
        Step(w, clock, 0.3);
        var quiet = HeldSince(link, mark).Count;
        Step(w, clock, NetworkWorld.PhaseLookEverySecs + 0.1);
        c.Check(S, quiet == 0 && HeldSince(link, mark) is [{ Items: [{ Subpalettes: [{ Id: 0x0400_02BE }] }, _] }],
            "an item only recolored goes with the next look");
        mark = link.Sent.Count;
        ann.Held = [];
        Step(w, clock, 0.3);
        c.Check(S, HeldSince(link, mark) is [{ Items.Count: 0 }], "putting everything away: it goes with no items");

        var (w2, link2, clock2) = World();
        Hub(link2, new PhaseWatched([0xA9B4]));
        Step(w2, clock2);
        Step(w2, clock2, NetworkWorld.PhaseLookEverySecs + 0.1);
        c.Check(S, link2.SentPhase().OfType<PhaseHeldMessage>().Count() == 0, "a character that never held anything sends nothing of it");

        // Within the bounds: an item the link cannot carry is left out, changes cut to theirs.
        var many = Enumerable.Range(0, 20).Select(i => new PhaseSubpalette(0x0400_0100 + (uint)i, 0, 8)).ToList();
        var (w3, link3, clock3) = World(before: t => t.Host.Characters[Ann].Held =
        [
            Staff with { Location = 0, Name = "Nowhere" },
            Staff with { Name = "<Glowing>\u200B Staff " },
            Shield with { Location = 1 },
            Shield with { Name = "  " + new string('x', 70), Subpalettes = many, Scale = 1.0, Translucency = 0 },
            Staff with { Location = 2, Placement = 1_001 },
            Staff with { Location = 2, Setup = 0x0400_0001 },
            Staff with { Location = 4, Scale = 250, Translucency = 3 },
            Staff with { Location = 6, Name = "<>" },
            Staff with { Location = 5, Scale = 0 },
            Staff with { Location = 7 },
        ]);
        Hub(link3, new PhaseWatched([0xA9B4]));
        Step(w3, clock3);
        var frame = link3.Sent.Select(s => s.Frame).FirstOrDefault(f => f.Contains("\"phase.held\"", StringComparison.Ordinal));
        var read = frame is null ? default : PhaseWire.Read(frame);
        c.Check(S, read.Status == ReadStatus.Ok && read.Message is PhaseHeldMessage { Held: [var bounded] } && bounded.Items.Count == 4
            && bounded.Items[0] is { Location: 1, Name: "Glowing Staff" }
            && bounded.Items[1] is { Location: 3, Subpalettes.Count: 16, Scale: null, Translucency: null } shield
            && shield.Name == new string('x', 64)
            && bounded.Items[2] is { Location: 4, Scale: 100, Translucency: 1 } && bounded.Items[3] is { Location: 5, Scale: null },
            "within the bounds: a name cut to the title rules (hidden characters and angle brackets left out, trimmed, cut to 64); a place the game does not number, a second item in one place, a placement past its bounds, a setup of another kind or a name that is nothing once cut leaves the item out; changes cut, a scale and a translucency held to theirs, a scale of 0 none, four items at most");
    }

    // ---- what other worlds' characters hold --------------------------------------------------------------

    private static void HeldIn(Checks c)
    {
        var (w, link, clock) = World(PhaseConfig.Default with { Translucency = 0.4 });
        Hub(link, new PhaseLooks([Look("Bob@bravo")]));
        Hub(link, new PhaseStates([State("Bob@bravo", 80, 10)]));
        Hub(link, new PhaseHeldMessage([new PhaseHeld(A("Bob@bravo"), [Staff, Shield with { Translucency = 0.2 }])]));
        Step(w, clock);
        var bob = w.World.PhantomsShownTo(Ann).Single();
        var made = w.Host.GameTo(Ann).Where(g => g.Opcode == PhantomOpcodes.Create).ToList();
        var items = made.Skip(1).Select(m => ReadHeldCreate(m.Body)).ToList();
        c.Check(S, made.Count == 3 && IdOf(made[0].Body) == bob && items.All(i => i.Exact && StandIns.IsHeld(i.Id) && i.Parent == bob)
            && items.Select(i => i.Id).Distinct().Count() == 2,
            "a phantom's held items are created after it, each under an id of the held block, held by it");
        c.Check(S, made.Count == 3 && ReadCreate(made[0].Body) is { Exact: true } pc
            && pc.Children.Order().SequenceEqual(items.Select(i => (i.Id, i.Location)).Order()),
            "and the phantom's create lists them among its children, each with its holding place");
        var staff = items.FirstOrDefault(i => i.Location == 1);
        c.Check(S, staff is { Placement: 1, Setup: 0x0200_0ABC, Name: "Ebon Staff", State: 0x04 | 0x10 | 0x800, DescriptionFlags: 0x84, Type: 0x80 }
            && (staff.PhysicsFlags & 0x20021) == 0x20021 && staff.Cell == Here,
            "each at its holding place in its placement frame, its setup and name, ethereal without gravity, and hidden from the client's lists");
        c.Check(S, staff?.Translucency is float st && Math.Abs(st - 0.4) < 1e-6
            && items.FirstOrDefault(i => i.Location == 3)?.Translucency is float sh && Math.Abs(sh - 0.4) < 1e-6,
            "as translucent as the larger of its own and the operator's");
        var staffId = staff?.Id ?? 0;
        var shieldId = items.FirstOrDefault(i => i.Location == 3)?.Id ?? 0;

        List<(uint Opcode, byte[] Body)> Holds(params PhaseHeldItem[] now)
        {
            Step(w, clock, 0.3);
            var at = w.Host.Game.Count;
            Hub(link, new PhaseHeldMessage([new PhaseHeld(A("Bob@bravo"), now)]));
            Step(w, clock, 0.001);
            return w.Host.GameTo(Ann, at);
        }
        c.Check(S, Holds(Staff) is [{ Opcode: PhantomOpcodes.Delete } gone] && IdOf(gone.Body) == shieldId, "an item put away: deleted");
        c.Check(S, Holds(Staff with { Placement = 2 }) is [{ Opcode: PhantomOpcodes.ParentEvent } pe]
            && ReadParentEvent(pe.Body) is { Exact: true, Location: 1, Placement: 2 } pr && pr.Parent == bob && pr.Child == staffId,
            "only its placement frame changed: moved to it");
        c.Check(S, Holds(Staff with { Placement = 2, Subpalettes = [new PhaseSubpalette(0x0400_02BE, 0, 8)] }) is [{ Opcode: PhantomOpcodes.ObjDesc } od]
            && IdOf(od.Body) == staffId, "only recolored: its new look");
        c.Check(S, Holds(Staff with { Location = 2, Placement = 3, Subpalettes = [new PhaseSubpalette(0x0400_02BE, 0, 8)] })
                is [{ Opcode: PhantomOpcodes.ParentEvent } mv] && ReadParentEvent(mv.Body) is { Location: 2, Placement: 3 } mr && mr.Child == staffId,
            "moved to the other hand: moved there, under the same id");
        var swap = Holds(Staff with { Location = 2, Setup = 0x0200_0ABD });
        c.Check(S, swap.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Delete, PhantomOpcodes.Create]) && IdOf(swap[0].Body) == staffId
            && ReadHeldCreate(swap[1].Body) is { Location: 2, Setup: 0x0200_0ABD } nw && nw.Id != staffId,
            "another body in the same hand: deleted, and created under a new id");
        var newId = swap.Count == 2 ? IdOf(swap[1].Body) : 0;
        w.Host.Lacks.Add(0x0200_0BAD);
        var lacking = Holds(Staff with { Location = 2, Setup = 0x0200_0ABD }, Shield with { Setup = 0x0200_0BAD });
        c.Check(S, lacking.Count == 0, "an item whose setup this world's files lack is left out");

        // Nothing touches what it holds.
        var shown = w.Host.Shown.Count;
        c.Check(S, w.World.IsPhantom(newId) && w.World.RefusePhantom(Ann, newId) && w.Host.Shown.Skip(shown).Single().Text == NetworkWorld.OnAnotherWorldLine,
            "a request naming an item it holds is refused as its phantom is");
        Hub(link, new PhaseDetailsMessage([new PhaseDetails(A("Bob@bravo"), Face: HerFace)]));
        Step(w, clock);
        var events = w.Host.Events.Count;
        c.Check(S, w.World.AppraisePhantom(Ann, newId) && w.Host.Events.Skip(events).Single() is { Event: 0xC9 } ev && IdOf(ev.Body) == newId
            && ReadAppraisal(ev.Body) is { Success: 1, Flags: var af } ap && (af & 0x100) == 0 && ap.Strings.Contains((52u, "Bob"))
            && ap.DataIds.SequenceEqual(HerFaceIds),
            "examining an item it holds is answered with its phantom's page and face, under the item's id");

        // A player newly shown it is shown what it holds, under the same ids.
        var cyAt = w.Host.Game.Count;
        w.World.Dn(Cy, ["on"]);
        Step(w, clock);
        var cyMade = w.Host.GameTo(Cy, cyAt).Where(g => g.Opcode == PhantomOpcodes.Create).ToList();
        c.Check(S, cyMade.Count == 2 && IdOf(cyMade[0].Body) == bob && ReadHeldCreate(cyMade[1].Body).Id == newId
            && ReadCreate(cyMade[0].Body).Children is [var ch] && ch.Id == newId,
            "a player newly shown it: the phantom listing what it holds, then what it holds, under the same ids");

        // Another body: shown again from the start, with what it holds.
        var at2 = w.Host.Game.Count;
        Hub(link, new PhaseLooks([Look("Bob@bravo", FakeHost.Human with { Setup = 0x0200_004E })]));
        Step(w, clock, 0.001);
        var again = w.Host.GameTo(Ann, at2);
        c.Check(S, again.Select(m => m.Opcode).SequenceEqual([PhantomOpcodes.Delete, PhantomOpcodes.Delete, PhantomOpcodes.Create, PhantomOpcodes.Create])
            && IdOf(again[0].Body) == newId && IdOf(again[1].Body) == bob && IdOf(again[2].Body) == bob && ReadHeldCreate(again[3].Body).Parent == bob,
            "a new body: what it holds deleted before it, and created again right after it");
        var heldNow = again.Count == 4 ? IdOf(again[3].Body) : 0;

        // Gone: what it holds goes first.
        var at3 = w.Host.Game.Count;
        Hub(link, new PhaseGone([A("Bob@bravo")]));
        Step(w, clock, 0.001);
        var gone2 = w.Host.GameTo(Ann, at3);
        c.Check(S, gone2.Select(m => (m.Opcode, IdOf(m.Body))).SequenceEqual([(PhantomOpcodes.Delete, heldNow), (PhantomOpcodes.Delete, bob)]),
            "the phantom going: what it holds is deleted before it");
        c.Check(S, !w.World.IsPhantom(heldNow) && !w.World.RefusePhantom(Ann, heldNow), "and the id names nothing any more");

        // What it holds, handed before it is shown.
        var (w2, link2, clock2) = World();
        Hub(link2, new PhaseLooks([Look("Bob@bravo")]));
        Hub(link2, new PhaseHeldMessage([new PhaseHeld(A("Bob@bravo"), [Staff])]));
        Step(w2, clock2, 0.01);
        Hub(link2, new PhaseStates([State("Bob@bravo", 80, 10)]));
        Step(w2, clock2);
        var early = w2.Host.GameTo(Ann).Where(g => g.Opcode == PhantomOpcodes.Create).ToList();
        c.Check(S, early.Count == 2 && ReadHeldCreate(early[1].Body) is { Location: 1, Name: "Ebon Staff" },
            "what a character holds, heard before it is shown, is held for its phantom");
    }
}
