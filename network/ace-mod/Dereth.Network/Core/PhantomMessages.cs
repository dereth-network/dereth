// The game messages a world sends a player for a phantom (docs/network/03-world-behaviour.md section
// 11): an object created, its place, its motion (and a walk to a place), its physics state, the
// velocity it jumps with, the effects and sounds it plays, its look, its appraisal and its deletion,
// laid out as the client reads them for any object (docs/networking/messages/02-world-objects.md
// and 05-movement.md). Each body is written here without its opcode, which the host puts in front;
// every alignment counts from the opcode, which is four bytes, so it counts from the body's start
// too.
//
// A phantom is shown as another player is: a creature with the player bit, its name its address,
// ethereal and ignoring collisions (nothing collides with it and the client offers no attack), never
// a player killer and not attackable, always on the radar in the operator's color, and translucent
// only when the operator says so. As any player it falls where nothing holds it up, and is held at an
// edge deeper than a step, along which its motion slides it; but on ground too steep to walk, where a
// falling body slides, it does not fall and stands where it is put. What it holds is an object of its
// own, held at one of its holding places in a placement frame, which the client draws on it and moves
// with its hand: ethereal, never falling, and hidden from the client's lists, so that a click on it
// selects nothing.

using System.Text;

namespace Dereth.Network;

/// <summary>The opcodes of the messages a phantom is shown with.</summary>
public static class PhantomOpcodes
{
    /// <summary>`Item_CreateObject`.</summary>
    public const uint Create = 0xF745;

    /// <summary>`Item_DeleteObject`.</summary>
    public const uint Delete = 0xF747;

    /// <summary>`Movement_PositionEvent`.</summary>
    public const uint Position = 0xF748;

    /// <summary>`Movement_SetObjectMovement`.</summary>
    public const uint Motion = 0xF74C;

    /// <summary>`Item_ObjDescEvent`.</summary>
    public const uint ObjDesc = 0xF625;

    /// <summary>`Item_SetState`.</summary>
    public const uint SetState = 0xF74B;

    /// <summary>`Item_ParentEvent`.</summary>
    public const uint ParentEvent = 0xF749;

    /// <summary>`Movement_VectorUpdate`.</summary>
    public const uint Vector = 0xF74E;

    /// <summary>`Effects_PlayScriptType`.</summary>
    public const uint PlayScript = 0xF755;

    /// <summary>`Effects_SoundEvent`.</summary>
    public const uint Sound = 0xF750;

    /// <summary>`Item_SetAppraiseInfo`, a game event.</summary>
    public const uint AppraiseInfo = 0x00C9;
}

/// <summary>
/// A phantom's sequence numbers, as any object keeps them: the instance, position, movement,
/// server-controlled movement, look and teleport stamps, and the stamp of its one-shot motions. The
/// same for every player it is shown to.
/// </summary>
public sealed class PhantomStamps
{
    public ushort Position;
    public ushort Movement;
    public ushort State;
    public ushort Vector;
    public ushort Teleport;
    public ushort ServerControl;
    public ushort ForcePosition;
    public ushort Look;
    public ushort Instance;

    /// <summary>The last one-shot motion's stamp: 1 to 0x7FFF, its top bit kept for the motion's autonomy; none yet, 0, so that the first is 1.</summary>
    public ushort Action;

    public ushort NextAction()
    {
        Action = Action >= 0x7FFF ? (ushort)0 : (ushort)(Action + 1);
        return Action;
    }
}

public static class PhantomMessages
{
    /// <summary>The look a phantom wears when its own setup or motion table is not in this world's files: a plain character.</summary>
    public static readonly Appearance Plain = new(0x0200_0001, 0x0900_0001, 0x2000_0001, 0x3400_0004, null, [], [], [], null);

    /// <summary>The weenie class a phantom is described as: a character's.</summary>
    public const uint ClassId = 1;

    /// <summary>A character's icon.</summary>
    public const uint Icon = 0x0600_1036;

    /// <summary>The object type a phantom is described as: a creature.</summary>
    public const uint TypeCreature = 0x10;

    /// <summary>Its description flags: a player, and stuck (nothing picks it up). Never attackable.</summary>
    public const uint DescriptionFlags = 0x08 | 0x04;

    /// <summary>
    /// The physics state of everything of a phantom: ethereal and ignoring collisions (nothing collides
    /// with it, and it passes through every moving thing), and lit. An ethereal object still meets the
    /// ground, buildings and fixed things.
    /// </summary>
    public const uint Untouchable = 0x04 | 0x10 | 0x800;

    /// <summary>A body held at an edge deeper than a step, along which its motion slides it, as any player's is.</summary>
    public const uint EdgeSlide = 0x40_0000;

    /// <summary>Gravity: a body falls where nothing holds it up.</summary>
    public const uint Gravity = 0x400;

    /// <summary>A phantom's own physics state: as any player's when it `falls`, and without gravity when it does not.</summary>
    public static uint StateOf(bool falls) => Untouchable | EdgeSlide | (falls ? Gravity : 0);

    /// <summary>The radar's behavior for it: always shown.</summary>
    public const byte RadarShowAlways = 4;

    /// <summary>Not usable: the client offers nothing to use on it.</summary>
    public const uint UsableNo = 1;

    // The physics description's flags.
    private const uint PdCSetup = 0x01, PdMTable = 0x02, PdParent = 0x20, PdChildren = 0x40, PdObjScale = 0x80, PdSTable = 0x800, PdPeTable = 0x1000,
        PdPosition = 0x8000, PdMovement = 0x10000, PdAnimationFrame = 0x20000, PdTranslucency = 0x40000;

    /// <summary>The object type a held item is described as: one of the miscellaneous items.</summary>
    public const uint TypeMisc = 0x80;

    /// <summary>A held item's description flags: stuck (nothing picks it up), and hidden from the client's lists and selection.</summary>
    public const uint HeldDescriptionFlags = 0x04 | 0x80;

    // The weenie description's flags.
    private const uint WdUsable = 0x10, WdRadarBlipColor = 0x0010_0000, WdRadarBehavior = 1u << 23;

    // The interpreted motion state's flags.
    private const uint MsStyle = 0x01, MsForward = 0x02, MsForwardSpeed = 0x04, MsSide = 0x08, MsSideSpeed = 0x10,
        MsTurn = 0x20, MsTurnSpeed = 0x40;

    private static void Align(BinaryWriter w)
    {
        while (w.BaseStream.Position % 4 != 0)
            w.Write((byte)0);
    }

    /// <summary>A packed id: two bytes up to 0x7FFF, else four with the halves swapped and the top bit set.</summary>
    private static void Packed(BinaryWriter w, uint v)
    {
        if (v <= 0x7FFF)
            w.Write((ushort)v);
        else
            w.Write((v << 16) | (v >> 16) | 0x8000);
    }

    /// <summary>A packed id of a known kind: the kind's high byte left out.</summary>
    private static void PackedOf(BinaryWriter w, uint id, uint kindBase) => Packed(w, (id & kindBase) != 0 ? id - kindBase : id);

    private static byte[] Body(Action<BinaryWriter> write)
    {
        using var ms = new MemoryStream();
        using (var w = new BinaryWriter(ms, Encoding.UTF8, leaveOpen: true))
            write(w);
        return ms.ToArray();
    }

    /// <summary>The object description: the palette, its subpalettes, texture changes and part changes, aligned.</summary>
    private static void ModelData(BinaryWriter w, Appearance a) => ModelData(w, a.Palette, a.Subpalettes, a.Textures, a.Parts);

    private static void ModelData(BinaryWriter w, uint? palette, IReadOnlyList<PhaseSubpalette> subpalettes, IReadOnlyList<PhaseTexture> textures,
        IReadOnlyList<PhasePart> parts)
    {
        w.Write((byte)0x11);
        w.Write((byte)subpalettes.Count);
        w.Write((byte)textures.Count);
        w.Write((byte)parts.Count);
        if (subpalettes.Count > 0)
            PackedOf(w, palette ?? 0x0400_0000, 0x0400_0000);
        foreach (var s in subpalettes)
        {
            PackedOf(w, s.Id, 0x0400_0000);
            w.Write(s.Offset);
            w.Write(s.Length);
        }
        foreach (var t in textures)
        {
            w.Write(t.Part);
            PackedOf(w, t.Old, 0x0500_0000);
            PackedOf(w, t.New, 0x0500_0000);
        }
        foreach (var p in parts)
        {
            w.Write(p.Part);
            PackedOf(w, p.Id, 0x0100_0000);
        }
        Align(w);
    }

    /// <summary>
    /// The interpreted motion state, as the movement buffer carries it after its header: the type
    /// (0, the state itself), no flags, the stance, then the state's flags with the count of one-shot
    /// motions, its commands as 16-bit numbers, its speeds and the motions, aligned.
    /// </summary>
    private static void MotionState(BinaryWriter w, PhaseMotion m, IReadOnlyList<PhaseAction> actions, PhantomStamps stamps)
    {
        w.Write((byte)0);
        w.Write((byte)0);
        w.Write((ushort)m.Stance);
        var forward = m.Forward ?? PhaseWire.Ready;
        var flags = MsStyle | MsForward;
        if (m.ForwardSpeed is double fs && fs != 1.0)
            flags |= MsForwardSpeed;
        if (m.Side is not null)
            flags |= MsSide;
        if (m.SideSpeed is double ss && ss != 1.0)
            flags |= MsSideSpeed;
        if (m.Turn is not null)
            flags |= MsTurn;
        if (m.TurnSpeed is double ts && ts != 1.0)
            flags |= MsTurnSpeed;
        w.Write(flags | ((uint)Math.Min(actions.Count, 31) << 7));
        w.Write((ushort)m.Stance);
        w.Write((ushort)forward);
        if (m.Side is uint side)
            w.Write((ushort)side);
        if (m.Turn is uint turn)
            w.Write((ushort)turn);
        if ((flags & MsForwardSpeed) != 0)
            w.Write((float)m.ForwardSpeed!.Value);
        if ((flags & MsSideSpeed) != 0)
            w.Write((float)m.SideSpeed!.Value);
        if ((flags & MsTurnSpeed) != 0)
            w.Write((float)m.TurnSpeed!.Value);
        foreach (var a in actions.Take(31))
        {
            w.Write((ushort)a.Command);
            w.Write(stamps.NextAction());
            w.Write((float)(a.Speed ?? 1.0));
        }
        Align(w);
    }

    /// <summary>
    /// `Item_CreateObject`'s body: the phantom `id` named `name`, looking as `a`, standing at
    /// `place` and moving as `motion`, ethereal and not attackable, with gravity when it `falls`, its
    /// radar blip `radarColor`, `translucency` (0 to 1) only when above nothing, and the items it holds
    /// as its `children` (each one's id and holding place).
    /// </summary>
    public static byte[] Create(uint id, string name, Appearance a, PhasePlace place, PhaseMotion motion, PhantomStamps stamps,
        byte radarColor, double translucency, bool falls = true, IReadOnlyList<(uint Id, uint Location)>? children = null) => Body(w =>
    {
        w.Write(id);
        ModelData(w, a);

        var pd = PdMovement | PdPosition | PdMTable | PdCSetup;
        if (a.SoundTable is not null)
            pd |= PdSTable;
        if (a.EffectTable is not null)
            pd |= PdPeTable;
        if (a.Scale is double sc && Math.Abs(sc - 1.0) >= 0.001)
            pd |= PdObjScale;
        if (translucency >= 0.001)
            pd |= PdTranslucency;
        if (children is { Count: > 0 })
            pd |= PdChildren;
        w.Write(pd);
        w.Write(StateOf(falls));
        // The movement buffer, without its header (the descriptor's own stamps stand for it), and
        // whether the movement was the object's own.
        var at = w.BaseStream.Position;
        w.Write(0u);
        MotionState(w, motion, [], stamps);
        var end = w.BaseStream.Position;
        w.BaseStream.Position = at;
        w.Write((uint)(end - at - 4));
        w.BaseStream.Position = end;
        w.Write(0u);
        WritePlace(w, place, full: true);
        w.Write(a.MotionTable);
        if (a.SoundTable is uint st)
            w.Write(st);
        if (a.EffectTable is uint et)
            w.Write(et);
        w.Write(a.Setup);
        if ((pd & PdChildren) != 0)
        {
            w.Write(children!.Count);
            foreach (var (child, location) in children)
            {
                w.Write(child);
                w.Write(location);
            }
        }
        if ((pd & PdObjScale) != 0)
            w.Write((float)a.Scale!.Value);
        if ((pd & PdTranslucency) != 0)
            w.Write((float)Math.Clamp(translucency, 0.0, 1.0));
        w.Write(stamps.Position);
        w.Write(stamps.Movement);
        w.Write(stamps.State);
        w.Write(stamps.Vector);
        w.Write(stamps.Teleport);
        w.Write(stamps.ServerControl);
        w.Write(stamps.ForcePosition);
        w.Write(stamps.Look);
        w.Write(stamps.Instance);
        Align(w);

        w.Write(WdUsable | WdRadarBlipColor | WdRadarBehavior);
        Payload.WriteString16L(w, name);
        Packed(w, ClassId);
        PackedOf(w, Icon, 0x0600_0000);
        w.Write(TypeCreature);
        w.Write(DescriptionFlags);
        Align(w);
        w.Write(UsableNo);
        w.Write(radarColor);
        w.Write(RadarShowAlways);
        Align(w);
    });

    /// <summary>A place as the game writes a position: the cell, the place, and the rotation the heading turns it by.</summary>
    private static void WritePlace(BinaryWriter w, PhasePlace place, bool full)
    {
        w.Write(place.Cell);
        w.Write((float)place.X);
        w.Write((float)place.Y);
        w.Write((float)place.Z);
        var (rw, rz) = PhaseWire.RotationOf(place.Heading);
        if (full)
        {
            w.Write(rw);
            w.Write(0f);
            w.Write(0f);
            w.Write(rz);
        }
        else
        {
            if (rw != 0f)
                w.Write(rw);
            if (rz != 0f)
                w.Write(rz);
        }
    }

    /// <summary>
    /// `Movement_PositionEvent`'s body: the phantom `id` standing at `place` now, on the ground (or
    /// not, in the air), a new position stamp. `at once`: a new teleport stamp too, so the client puts
    /// it there rather than gliding it.
    /// </summary>
    public static byte[] Position(uint id, PhasePlace place, PhantomStamps stamps, bool atOnce = false, bool onGround = true) => Body(w =>
    {
        if (atOnce)
            stamps.Teleport++;
        w.Write(id);
        var (rw, rz) = PhaseWire.RotationOf(place.Heading);
        // On the ground, or not. A set bit of the quaternion's leaves its part out: x and y always, w
        // and z when they are nothing.
        var flags = (onGround ? 0x04u : 0u) | 0x10u | 0x20u;
        if (rw == 0f)
            flags |= 0x08u;
        if (rz == 0f)
            flags |= 0x40u;
        w.Write(flags);
        WritePlace(w, place, full: false);
        stamps.Position++;
        w.Write(stamps.Instance);
        w.Write(stamps.Position);
        w.Write(stamps.Teleport);
        w.Write(stamps.ForcePosition);
    });

    /// <summary>
    /// `Movement_SetObjectMovement`'s body: the phantom `id` moving as `motion` now, and beginning
    /// `actions`, under new movement and server-control stamps, as the server's movement (not the
    /// object's own).
    /// </summary>
    public static byte[] Motion(uint id, PhaseMotion motion, IReadOnlyList<PhaseAction> actions, PhantomStamps stamps) => Body(w =>
    {
        w.Write(id);
        w.Write(stamps.Instance);
        stamps.Movement++;
        stamps.ServerControl++;
        w.Write(stamps.Movement);
        w.Write(stamps.ServerControl);
        w.Write((byte)0);
        Align(w);
        MotionState(w, motion, actions, stamps);
    });

    // The movement parameters of a walk: towards the place, arriving by the distance between the
    // body's own point and the place (not the body's outline: a place on the bare ground lies a few
    // millimeters under a standing body, which a measure from its outline never reaches), turning to
    // face the heading given at the end, cancelling what it did; and whether it walks or runs.
    private const uint WalkFlags = 0x1EA0C | 0x40;
    private const uint CanWalk = 0x01, CanRun = 0x02;

    /// <summary>
    /// `Movement_SetObjectMovement`'s body for a walk (movement type 7, to a position): the phantom
    /// `id`, in `stance`, walking to `place` (or running at `runRate`, when it is given), arriving
    /// within `arrive` meters of it, given up past `fail` meters from where it set out, and turning
    /// at the end to face the place's heading; under new movement and server-control stamps. A walk
    /// names a run rate too, its character's `lastRunRate`.
    /// </summary>
    public static byte[] MoveTo(uint id, uint stance, PhasePlace place, double? runRate, double? lastRunRate, PhantomStamps stamps,
        double arrive, double fail) => Body(w =>
    {
        w.Write(id);
        w.Write(stamps.Instance);
        stamps.Movement++;
        stamps.ServerControl++;
        w.Write(stamps.Movement);
        w.Write(stamps.ServerControl);
        w.Write((byte)0);
        Align(w);
        w.Write((byte)7);
        w.Write((byte)0);
        w.Write((ushort)stance);
        w.Write(place.Cell);
        w.Write((float)place.X);
        w.Write((float)place.Y);
        w.Write((float)place.Z);
        w.Write(WalkFlags | (runRate is null ? CanWalk : CanRun));
        w.Write((float)arrive);
        w.Write(0f);
        w.Write((float)fail);
        w.Write(1f);
        w.Write(15f);
        w.Write((float)place.Heading);
        w.Write((float)(runRate ?? lastRunRate ?? 1.0));
    });

    /// <summary>`Movement_VectorUpdate`'s body: the phantom `id` flying at `velocity`, turning not at all, a new vector stamp.</summary>
    public static byte[] Vector(uint id, PhaseVelocity velocity, PhantomStamps stamps) => Body(w =>
    {
        w.Write(id);
        w.Write((float)velocity.X);
        w.Write((float)velocity.Y);
        w.Write((float)velocity.Z);
        w.Write(0f);
        w.Write(0f);
        w.Write(0f);
        stamps.Vector++;
        w.Write(stamps.Instance);
        w.Write(stamps.Vector);
    });

    /// <summary>
    /// `Item_SetState`'s body: the phantom `id`'s physics state, with gravity when it `falls`, its
    /// instance stamp and a new state stamp.
    /// </summary>
    public static byte[] SetState(uint id, bool falls, PhantomStamps stamps) => Body(w =>
    {
        w.Write(id);
        w.Write(StateOf(falls));
        w.Write(stamps.Instance);
        stamps.State++;
        w.Write(stamps.State);
    });

    /// <summary>`Effects_PlayScriptType`'s body: the phantom `id` playing the effect type `script` at `intensity`.</summary>
    public static byte[] PlayScript(uint id, PhaseEffect effect) => Body(w =>
    {
        w.Write(id);
        w.Write(effect.Script);
        w.Write((float)(effect.Intensity ?? 1.0));
    });

    /// <summary>`Effects_SoundEvent`'s body: the phantom `id` playing the sound type `sound` at `volume`.</summary>
    public static byte[] Sound(uint id, PhaseSound sound) => Body(w =>
    {
        w.Write(id);
        w.Write(sound.Sound);
        w.Write((float)(sound.Volume ?? 1.0));
    });

    // An appraisal's property tables; the properties an item's page takes its title and its text
    // from; and those it never reads, which carry what a character's world shares: its level and
    // gender, the title it shows as text, its heritage group by name, and its face as the game keeps
    // a character's. Its heritage group's number is never sent: an item's page reads it as a
    // requirement.
    private const uint AppraiseInts = 0x01, AppraiseStrings = 0x08, AppraiseDataIds = 0x1000;
    private const uint IntLevel = 25, IntGender = 113;
    private const uint StringHeritage = 4, StringTitle = 5, StringText = 15, StringPageTitle = 52;
    private const uint DataIdEyesTexture = 9, DataIdNoseTexture = 10, DataIdMouthTexture = 11, DataIdHairPalette = 15,
        DataIdEyesPalette = 16, DataIdSkinPalette = 17;

    /// <summary>
    /// `Item_SetAppraiseInfo`'s body, after the game event's header: the phantom `id` appraised,
    /// successfully and with no creature profile, so that the client shows an item's page, titled
    /// `name`, its text `text`; with its level, gender, heritage group's name, title and face where
    /// they are given.
    /// </summary>
    public static byte[] Appraisal(uint id, string name, string text, uint? level, uint? gender, string? heritage, string? title,
        PhaseFace? face = null) => Body(w =>
    {
        w.Write(id);
        var ints = new List<(uint Key, uint Value)>();
        if (level is uint l)
            ints.Add((IntLevel, l));
        if (gender is uint g)
            ints.Add((IntGender, g));
        var strings = new List<(uint Key, string Value)> { (StringPageTitle, name), (StringText, text) };
        if (heritage is not null)
            strings.Add((StringHeritage, heritage));
        if (title is not null)
            strings.Add((StringTitle, title));
        var dids = face is { } f
            ? new List<(uint Key, uint Value)>
            {
                (DataIdEyesTexture, f.EyesTexture), (DataIdNoseTexture, f.NoseTexture), (DataIdMouthTexture, f.MouthTexture),
                (DataIdHairPalette, f.HairPalette), (DataIdEyesPalette, f.EyesPalette), (DataIdSkinPalette, f.SkinPalette),
            }
            : [];
        var flags = AppraiseStrings;
        if (ints.Count > 0)
            flags |= AppraiseInts;
        if (dids.Count > 0)
            flags |= AppraiseDataIds;
        w.Write(flags);
        w.Write(1u);
        // A table's entries go in the order of their buckets (the key modulo the bucket count), as
        // the client hashes them.
        if (ints.Count > 0)
        {
            const ushort Buckets = 16;
            w.Write((ushort)ints.Count);
            w.Write(Buckets);
            foreach (var (k, v) in ints.OrderBy(x => x.Key % Buckets).ThenBy(x => x.Key))
            {
                w.Write(k);
                w.Write(v);
            }
        }
        {
            const ushort Buckets = 8;
            w.Write((ushort)strings.Count);
            w.Write(Buckets);
            foreach (var (k, v) in strings.OrderBy(x => x.Key % Buckets).ThenBy(x => x.Key))
            {
                w.Write(k);
                Payload.WriteString16L(w, v);
            }
        }
        if (dids.Count > 0)
        {
            const ushort Buckets = 8;
            w.Write((ushort)dids.Count);
            w.Write(Buckets);
            foreach (var (k, v) in dids.OrderBy(x => x.Key % Buckets).ThenBy(x => x.Key))
            {
                w.Write(k);
                w.Write(v);
            }
        }
    });

    /// <summary>
    /// What a world sends the players around an object, with its opcode, when it plays on the object
    /// or shows it anew: an effect or a sound (`Effects_PlayScriptType`, `Effects_SoundEvent`), with
    /// its type and its intensity or volume, or a new look (`Item_ObjDescEvent`), without either; null
    /// for anything else.
    /// </summary>
    public static (uint Opcode, uint Object, uint Type, double Value)? ReadPlayed(ReadOnlySpan<byte> m)
    {
        if (m.Length < 8)
            return null;
        var opcode = System.Buffers.Binary.BinaryPrimitives.ReadUInt32LittleEndian(m);
        var on = System.Buffers.Binary.BinaryPrimitives.ReadUInt32LittleEndian(m[4..]);
        if (opcode == PhantomOpcodes.ObjDesc)
            return (opcode, on, 0, 0);
        if (opcode is not (PhantomOpcodes.PlayScript or PhantomOpcodes.Sound) || m.Length < 16)
            return null;
        return (opcode, on, System.Buffers.Binary.BinaryPrimitives.ReadUInt32LittleEndian(m[8..]),
            System.Buffers.Binary.BinaryPrimitives.ReadSingleLittleEndian(m[12..]));
    }

    /// <summary>
    /// `Item_CreateObject`'s body for an item a phantom holds: the item `id`, named as it is, drawn as
    /// it is, held by the phantom `parent` at its holding place in its placement frame, at the
    /// phantom's place `at`; ethereal, never falling, translucent as the larger of its own and the
    /// operator's `translucency`, and hidden from the client's lists and selection.
    /// </summary>
    public static byte[] HeldCreate(uint id, uint parent, PhaseHeldItem item, PhasePlace at, PhantomStamps stamps, double translucency) =>
        Body(w =>
        {
            w.Write(id);
            ModelData(w, item.Palette, item.Subpalettes, item.Textures, item.Parts);
            var seeThrough = Math.Clamp(Math.Max(item.Translucency ?? 0, translucency), 0.0, 1.0);
            var pd = PdAnimationFrame | PdPosition | PdCSetup | PdParent;
            if (item.Scale is double sc && Math.Abs(sc - 1.0) >= 0.001)
                pd |= PdObjScale;
            if (seeThrough >= 0.001)
                pd |= PdTranslucency;
            w.Write(pd);
            w.Write(Untouchable);
            // Its placement frame, in place of a movement it does not have.
            w.Write(item.Placement);
            WritePlace(w, at, full: true);
            w.Write(item.Setup);
            w.Write(parent);
            w.Write(item.Location);
            if ((pd & PdObjScale) != 0)
                w.Write((float)item.Scale!.Value);
            if ((pd & PdTranslucency) != 0)
                w.Write((float)seeThrough);
            w.Write(stamps.Position);
            w.Write(stamps.Movement);
            w.Write(stamps.State);
            w.Write(stamps.Vector);
            w.Write(stamps.Teleport);
            w.Write(stamps.ServerControl);
            w.Write(stamps.ForcePosition);
            w.Write(stamps.Look);
            w.Write(stamps.Instance);
            Align(w);

            w.Write(0u);
            Payload.WriteString16L(w, item.Name);
            Packed(w, ClassId);
            PackedOf(w, Icon, 0x0600_0000);
            w.Write(TypeMisc);
            w.Write(HeldDescriptionFlags);
            Align(w);
        });

    /// <summary>
    /// `Item_ParentEvent`'s body: the phantom `parent` holds the item `child` at the holding place
    /// `location` in the placement frame `placement`; the phantom's instance stamp, and a new position
    /// stamp of the item's.
    /// </summary>
    public static byte[] ParentEventOf(uint parent, uint child, uint location, uint placement, PhantomStamps parentStamps,
        PhantomStamps childStamps) => Body(w =>
    {
        w.Write(parent);
        w.Write(child);
        w.Write(location);
        w.Write(placement);
        w.Write(parentStamps.Instance);
        childStamps.Position++;
        w.Write(childStamps.Position);
    });

    /// <summary>`Item_ObjDescEvent`'s body for an item a phantom holds: its new object description, under a new look stamp.</summary>
    public static byte[] HeldObjDesc(uint id, PhaseHeldItem item, PhantomStamps stamps) => Body(w =>
    {
        w.Write(id);
        ModelData(w, item.Palette, item.Subpalettes, item.Textures, item.Parts);
        stamps.Look++;
        w.Write(stamps.Instance);
        w.Write(stamps.Look);
    });

    /// <summary>`Item_ObjDescEvent`'s body: the phantom `id`'s new object description, under a new look stamp.</summary>
    public static byte[] ObjDesc(uint id, Appearance a, PhantomStamps stamps) => Body(w =>
    {
        w.Write(id);
        ModelData(w, a);
        stamps.Look++;
        w.Write(stamps.Instance);
        w.Write(stamps.Look);
    });

    /// <summary>`Item_DeleteObject`'s body: the phantom `id`, its instance stamp, aligned.</summary>
    public static byte[] Delete(uint id, PhantomStamps stamps) => Body(w =>
    {
        w.Write(id);
        w.Write(stamps.Instance);
        Align(w);
    });
}
