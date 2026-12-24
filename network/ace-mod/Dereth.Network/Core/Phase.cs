// The phase messages (docs/network/02-link-protocol.md section 11): a world's view (the blocks of
// the map its phased characters can see), the hub's watched blocks (those of the view another
// phasing world views too), and where characters of other worlds stand (with the actions, effects,
// sounds and jumps they begin), how they look, what their worlds share of them, what they hold,
// what they say aloud and when they go. A world shows the characters it is handed as phantoms
// (NetworkWorld.Phase.cs).
//
// They are a family of their own: PhaseWire reads them, and Wire, DirectoryWire, ReachWire,
// SayWire and RoomsWire skip them as types they do not know.

using System.Text;
using System.Text.Json;

namespace Dereth.Network;

public abstract record PhaseMessage(string Type);

/// <summary>
/// World to hub: the blocks its phased characters can see, and the worlds its operator keeps apart
/// from it. The latest view replaces the last; an empty one sees nothing.
/// </summary>
public sealed record PhaseView(IReadOnlyList<ushort> Blocks, IReadOnlyList<string> Blocked) : PhaseMessage("phase.view")
{
    /// <summary>The world stopped phasing while its link stays up: it sees nothing, and its characters are gone for every other world.</summary>
    public bool Off { get; init; }
}

/// <summary>Hub to world: the blocks of its own view that another phasing world's view names too.</summary>
public sealed record PhaseWatched(IReadOnlyList<ushort> Blocks) : PhaseMessage("phase.watched")
{
    /// <summary>The worlds it sees and is seen by now, for its operator to read; none from a hub that does not say.</summary>
    public IReadOnlyList<string> Worlds { get; init; } = [];
}

/// <summary>Either way: where characters stand and how they move.</summary>
public sealed record PhaseStates(IReadOnlyList<PhaseState> States) : PhaseMessage("phase.state");

/// <summary>Either way: how characters look.</summary>
public sealed record PhaseLooks(IReadOnlyList<PhaseLook> Looks) : PhaseMessage("phase.look");

/// <summary>Either way: what characters' worlds share of them.</summary>
public sealed record PhaseDetailsMessage(IReadOnlyList<PhaseDetails> Details) : PhaseMessage("phase.details");

/// <summary>Either way: what characters hold (a weapon, a wand, a shield), as their worlds show it held.</summary>
public sealed record PhaseHeldMessage(IReadOnlyList<PhaseHeld> Held) : PhaseMessage("phase.held");

/// <summary>Either way: characters no longer seen.</summary>
public sealed record PhaseGone(IReadOnlyList<Address> Who) : PhaseMessage("phase.gone");

/// <summary>Either way: a line a character said where it stands, aloud or as an emote.</summary>
public sealed record PhaseSay(Address Who, PhaseSpeech How, string Text) : PhaseMessage("phase.say");

/// <summary>How a character said a local line.</summary>
public enum PhaseSpeech
{
    /// <summary>Aloud, to those near it.</summary>
    Say,

    /// <summary>As a text emote: the line is what the character does, after its name.</summary>
    Emote,

    /// <summary>As a soul emote: an emote that goes with an animation the character plays.</summary>
    SoulEmote,
}

/// <summary>
/// A place in the game's world: the cell (its block in the high half), the place within the block
/// in meters from its corner (east, north and up), and the heading, in degrees clockwise from north.
/// </summary>
public readonly record struct PhasePlace(uint Cell, double X, double Y, double Z, double Heading)
{
    /// <summary>The block the place is in.</summary>
    public ushort Block => PhaseWire.BlockOf(Cell);
}

/// <summary>
/// A character's motion, as the game keeps a moving character's: its stance, and the command it
/// moves by forward, to the side and turning, each with its speed. A command left out is none
/// (forward: standing), a speed left out is 1. Commands are the final client's numbers.
/// </summary>
public sealed record PhaseMotion(uint Stance, uint? Forward = null, double? ForwardSpeed = null, uint? Side = null,
    double? SideSpeed = null, uint? Turn = null, double? TurnSpeed = null)
{
    /// <summary>A character at peace, standing.</summary>
    public static readonly PhaseMotion Standing = new(PhaseWire.NonCombat);
}

/// <summary>A one-shot motion (an emote, a wave), and its speed (1 when left out).</summary>
public readonly record struct PhaseAction(uint Command, double? Speed = null);

/// <summary>An effect played on a character: one of the game's effect types, and its intensity (1 when left out).</summary>
public readonly record struct PhaseEffect(uint Script, double? Intensity = null);

/// <summary>A sound played on a character: one of the game's sound types, and its volume (1 when left out).</summary>
public readonly record struct PhaseSound(uint Sound, double? Volume = null);

/// <summary>A velocity, in meters a second east, north and up, as the game keeps a moving object's.</summary>
public readonly record struct PhaseVelocity(double X, double Y, double Z);

/// <summary>
/// Where a character stands, how it moves, whether it stands on walkable ground, and what it began
/// since its last state: one-shot motions, the effects and sounds its world played on it, and the
/// velocity it left the ground with when it jumped.
/// </summary>
public sealed record PhaseState(Address Who, PhasePlace Place, PhaseMotion Motion, IReadOnlyList<PhaseAction> Actions)
{
    /// <summary>Whether it stands on walkable ground: false while it is in the air.</summary>
    public bool Grounded { get; init; } = true;

    public IReadOnlyList<PhaseEffect> Effects { get; init; } = [];

    public IReadOnlyList<PhaseSound> Sounds { get; init; } = [];

    /// <summary>The velocity it left the ground with, when it jumped since its last state; the latest jump.</summary>
    public PhaseVelocity? Jump { get; init; }

    /// <summary>
    /// How long ago, in seconds, its client said where it stands (its place), as its world counts time
    /// when it sends the state, the time the hub held it added: a character that moves has gone on
    /// since, by its motion. 0 from a world that predates it.
    /// </summary>
    public double Age { get; init; }

    /// <summary>Whether it begins anything: an action, an effect, a sound or a jump.</summary>
    public bool Begins => Actions.Count > 0 || Effects.Count > 0 || Sounds.Count > 0 || Jump is not null;

    /// <summary>
    /// This state, taking in what `earlier` (a state of the same character it replaces before that
    /// one went) began: its actions, effects and sounds before this one's, the latest kept within
    /// the bounds, and its jump when this one begins none and is still in the air (a jump that landed
    /// again is over).
    /// </summary>
    public PhaseState TakingIn(PhaseState earlier) => this with
    {
        Actions = earlier.Actions.Concat(Actions).TakeLast(PhaseWire.MaxActions).ToList(),
        Effects = earlier.Effects.Concat(Effects).TakeLast(PhaseWire.MaxEffects).ToList(),
        Sounds = earlier.Sounds.Concat(Sounds).TakeLast(PhaseWire.MaxSounds).ToList(),
        Jump = Jump ?? (Grounded ? null : earlier.Jump),
    };

    /// <summary>
    /// The state with its numbers as they go on the link: a place and a jump to the millimeter, a
    /// heading to a hundredth of a degree, speeds to four places, intensities and volumes to three.
    /// Finer than that nobody sees, and every digit goes to every world that watches.
    /// </summary>
    public PhaseState Rounded()
    {
        static double R(double v, double unit)
        {
            var r = Math.Round(v * unit, MidpointRounding.AwayFromZero) / unit;
            return !double.IsFinite(r) ? v : r == 0 ? 0 : r;
        }
        static double? Speed(double? v) => v is { } s ? R(s, 10_000) : null;
        static double? Strength(double? v) => v is { } s ? R(s, 1_000) : null;
        var heading = R(Place.Heading, 100);
        return this with
        {
            Place = Place with
            {
                X = R(Place.X, 1_000), Y = R(Place.Y, 1_000), Z = R(Place.Z, 1_000), Heading = heading >= 360 ? 0 : heading,
            },
            Motion = Motion with
            {
                ForwardSpeed = Speed(Motion.ForwardSpeed), SideSpeed = Speed(Motion.SideSpeed), TurnSpeed = Speed(Motion.TurnSpeed),
            },
            Actions = Actions.Count == 0 ? Actions : Actions.Select(a => a with { Speed = Speed(a.Speed) }).ToList(),
            Effects = Effects.Count == 0 ? Effects : Effects.Select(e => e with { Intensity = Strength(e.Intensity) }).ToList(),
            Sounds = Sounds.Count == 0 ? Sounds : Sounds.Select(e => e with { Volume = Strength(e.Volume) }).ToList(),
            Jump = Jump is { } j ? new PhaseVelocity(R(j.X, 1_000), R(j.Y, 1_000), R(j.Z, 1_000)) : null,
        };
    }

    public bool Equals(PhaseState? other) =>
        other is not null && Who.Equals(other.Who) && Place == other.Place && Motion == other.Motion
        && Actions.SequenceEqual(other.Actions) && Grounded == other.Grounded && Effects.SequenceEqual(other.Effects)
        && Sounds.SequenceEqual(other.Sounds) && Jump == other.Jump && Age == other.Age;

    public override int GetHashCode() => HashCode.Combine(Who, Place, Motion, Grounded, Jump);
}

/// <summary>
/// What a character's world shares of it, each left out when the world does not share it: its
/// level, its heritage group (1, Aluvian, to 13), its gender (1, male, or 2, female), its title and
/// its face.
/// </summary>
public sealed record PhaseDetails(Address Who, uint? Level = null, uint? Heritage = null, uint? Gender = null, string? Title = null,
    PhaseFace? Face = null)
{
    /// <summary>Whether it shares anything.</summary>
    public bool SharesAnything => Level is not null || Heritage is not null || Gender is not null || Title is not null || Face is not null;
}

/// <summary>
/// A character's face, as the game keeps a character's: the textures of its eyes, nose and mouth
/// and the palettes of its eyes, hair and skin, each an id of its world's dat files. A world sends
/// it whole or not at all.
/// </summary>
public readonly record struct PhaseFace(uint EyesTexture, uint NoseTexture, uint MouthTexture, uint EyesPalette, uint HairPalette,
    uint SkinPalette)
{
    /// <summary>Whether each of its ids is one of its kind: a texture's or a palette's.</summary>
    public bool IsWithinBounds =>
        PhaseWire.IsKind(EyesTexture, PhaseWire.KindTexture) && PhaseWire.IsKind(NoseTexture, PhaseWire.KindTexture)
        && PhaseWire.IsKind(MouthTexture, PhaseWire.KindTexture) && PhaseWire.IsKind(EyesPalette, PhaseWire.KindPalette)
        && PhaseWire.IsKind(HairPalette, PhaseWire.KindPalette) && PhaseWire.IsKind(SkinPalette, PhaseWire.KindPalette);
}

/// <summary>A range of the palette replaced: `Offset` and `Length` in eights of entries, as the object description's wire bytes write them.</summary>
public readonly record struct PhaseSubpalette(uint Id, byte Offset, byte Length);

/// <summary>A texture of one part replaced by another.</summary>
public readonly record struct PhaseTexture(byte Part, uint Old, uint New);

/// <summary>A part's model replaced.</summary>
public readonly record struct PhasePart(byte Part, uint Id);

/// <summary>
/// How a character looks: the ids of its world's dat files that draw it, as the game's own
/// description of an object names them.
/// </summary>
public sealed record Appearance(uint Setup, uint MotionTable, uint? SoundTable, uint? EffectTable, uint? Palette,
    IReadOnlyList<PhaseSubpalette> Subpalettes, IReadOnlyList<PhaseTexture> Textures, IReadOnlyList<PhasePart> Parts,
    double? Scale)
{
    public bool Equals(Appearance? other) =>
        other is not null && Setup == other.Setup && MotionTable == other.MotionTable && SoundTable == other.SoundTable
        && EffectTable == other.EffectTable && Palette == other.Palette && Subpalettes.SequenceEqual(other.Subpalettes)
        && Textures.SequenceEqual(other.Textures) && Parts.SequenceEqual(other.Parts) && Scale == other.Scale;

    public override int GetHashCode() => HashCode.Combine(Setup, MotionTable, SoundTable, EffectTable, Palette, Scale);
}

/// <summary>A character's look, as a `phase.look` names it.</summary>
public sealed record PhaseLook(Address Who, Appearance Appearance);

/// <summary>
/// One item a character holds: where on the character it is held (as the game numbers holding
/// places: 1 the right hand, 2 the left hand, 3 a shield, 8 a left-hand weapon, ...), how it is held
/// there (as the game numbers placement frames), the ids of its world's dat files that draw it, its
/// scale and translucency when it has them, and its name.
/// </summary>
public sealed record PhaseHeldItem(uint Location, uint Placement, uint Setup, uint? Palette,
    IReadOnlyList<PhaseSubpalette> Subpalettes, IReadOnlyList<PhaseTexture> Textures, IReadOnlyList<PhasePart> Parts,
    double? Scale, double? Translucency, string Name)
{
    public bool Equals(PhaseHeldItem? other) =>
        other is not null && Location == other.Location && Placement == other.Placement && Setup == other.Setup
        && Palette == other.Palette && Subpalettes.SequenceEqual(other.Subpalettes) && Textures.SequenceEqual(other.Textures)
        && Parts.SequenceEqual(other.Parts) && Scale == other.Scale && Translucency == other.Translucency && Name == other.Name;

    public override int GetHashCode() => HashCode.Combine(Location, Placement, Setup, Palette, Scale, Translucency, Name);
}

/// <summary>What a character holds, as its world shows it held: no items when it holds nothing.</summary>
public sealed record PhaseHeld(Address Who, IReadOnlyList<PhaseHeldItem> Items)
{
    public bool Equals(PhaseHeld? other) =>
        other is not null && Who.ToString() == other.Who.ToString() && Items.SequenceEqual(other.Items);

    public override int GetHashCode() => HashCode.Combine(Who.ToString(), Items.Count);
}

/// <summary>
/// A frame as it was read. `Why` says why it was not, or, of a message that was, what was wrong with
/// the first of its entries left out (empty when none was).
/// </summary>
public readonly record struct PhaseReadResult(ReadStatus Status, PhaseMessage? Message, string Why);

public static class PhaseWire
{
    /// <summary>Every `type` of the phase messages.</summary>
    public static readonly IReadOnlyList<string> Types =
        ["phase.view", "phase.watched", "phase.state", "phase.look", "phase.details", "phase.held", "phase.gone", "phase.say"];

    /// <summary>The most blocks a view or a watched set names.</summary>
    public const int MaxBlocks = 2_000;

    /// <summary>The most worlds a view keeps apart, and the most the hub names in what it says is watched.</summary>
    public const int MaxBlocked = 200;

    /// <summary>The most characters of other worlds the hub hands one world.</summary>
    public const int MaxHanded = 2_000;

    /// <summary>The most states, looks or characters gone in one message.</summary>
    public const int MaxEntries = 100;

    /// <summary>The most one-shot motions in one state.</summary>
    public const int MaxActions = 8;

    /// <summary>The most effects in one state.</summary>
    public const int MaxEffects = 8;

    /// <summary>The most sounds in one state.</summary>
    public const int MaxSounds = 8;

    /// <summary>The largest an effect's intensity or a sound's volume may be, either way.</summary>
    public const double MaxIntensity = 100.0;

    /// <summary>The largest a jump's velocity may be on each axis, either way, in meters a second.</summary>
    public const double MaxJumpSpeed = 20.0;

    /// <summary>The largest a state's age may be, in seconds.</summary>
    public const double MaxAgeSecs = 60.0;

    /// <summary>An age as a state carries it, from `secs`: within its bounds, to the millisecond; 0 for one that is not a number.</summary>
    public static double AgeOf(double secs) =>
        double.IsFinite(secs) ? Math.Round(Math.Clamp(secs, 0, MaxAgeSecs) * 1000) / 1000 : 0;

    /// <summary>The longest local line, in characters: the longest the final client's chat entry takes.</summary>
    public const int MaxSayChars = TextRules.MaxLineChars;

    public const int MaxSubpalettes = 64;
    public const int MaxTextures = 128;
    public const int MaxParts = 64;

    /// <summary>The largest a coordinate may be, either way, in meters.</summary>
    public const double MaxCoordinate = 10_000.0;

    /// <summary>The largest a motion's speed may be, either way.</summary>
    public const double MaxSpeed = 100.0;

    public const double MinScale = 0.01;
    public const double MaxScale = 100.0;

    /// <summary>The most items one character holds.</summary>
    public const int MaxHeld = 4;

    /// <summary>The places on a character an item may be held, as the game numbers them: 1, the right hand, to 9.</summary>
    public const uint MinHeldLocation = 1;
    public const uint MaxHeldLocation = 9;

    /// <summary>The largest placement frame a held item may name.</summary>
    public const uint MaxPlacement = 1_000;

    public const int MaxHeldSubpalettes = 16;
    public const int MaxHeldTextures = 16;
    public const int MaxHeldParts = 8;

    /// <summary>The longest name of a held item, in characters: a profile's title's.</summary>
    public const int MaxHeldNameChars = DirectoryWire.MaxTitleChars;

    /// <summary>
    /// The pace of a world's phase messages to the hub, and of the hub's to a world, apart from
    /// `messages_per_world`: what <see cref="Limits.PhasePerWorld"/> is unless the hub's operator lowers it.
    /// </summary>
    public static readonly Rate Pace = new(40.0, 10.0);

    /// <summary>
    /// The most of a world's looks, details and held items it sends at once: they keep to the pace of its
    /// states, but may go so many together, so that a world that comes up loses none.
    /// </summary>
    public const double LooksBurst = 200.0;

    /// <summary>
    /// The local lines one character says for other worlds to hear: its world sends no more, the hub
    /// carries no more and a world shows no more.
    /// </summary>
    public static readonly Rate SaysPerCharacter = new(10.0, 0.5);

    /// <summary>The local lines of one world's characters together, held to as <see cref="SaysPerCharacter"/>.</summary>
    public static readonly Rate SaysPerWorld = new(40.0, 10.0);

    /// <summary>
    /// A world sends each character's look, details and held items again this often, in seconds,
    /// whether or not they changed, so that one lost on the way is made good.
    /// </summary>
    public const double LookAgainSecs = 60.0;

    /// <summary>A world sends its view at most this often, in seconds.</summary>
    public const double ViewEverySecs = 1.0;

    /// <summary>
    /// The most states a world sends of one character in a second that change only where it
    /// stands while its motion does not move it: a state that changes its motion, or begins an action,
    /// an effect, a sound or a jump, goes at once.
    /// </summary>
    public const double StatesPerSec = 2.0;

    /// <summary>
    /// A character its motion moves is where its last state has it by now, or a state goes at once:
    /// within this of where that motion has carried it since, in meters, and turned no farther from
    /// where it has turned it, in degrees.
    /// </summary>
    public const double OffCourseMeters = 0.5, OffHeadingDegrees = 10.0;

    /// <summary>
    /// How often the place of a character its motion moves goes while it is where its last state has
    /// it, in seconds: as often as the final client says where it is; and in a building or a dungeon (a
    /// cell that is no land cell), where a client carries another player's body on by itself half as far
    /// before it slows it, twice as often.
    /// </summary>
    public const double MovingEverySecs = 1.0, MovingIndoorsEverySecs = 0.5;

    /// <summary>The most states a world sends of one character in a second, of every kind together.</summary>
    public const double MostStatesPerSec = 5.0;

    /// <summary>A world sends a character's state at least this often while it stands in a watched block, in seconds.</summary>
    public const double StateEverySecs = 10.0;

    /// <summary>A phantom nothing has been heard of for this long, in seconds, is gone.</summary>
    public const double ForgetSecs = 60.0;

    /// <summary>The stance a state names when the character is at peace: `NonCombat`.</summary>
    public const uint NonCombat = 0x8000_003D;

    /// <summary>The forward command a state names when the character stands: `Ready`.</summary>
    public const uint Ready = 0x4100_0003;

    /// <summary>The forward command of a character running: `RunForward`.</summary>
    public const uint RunForward = 0x4400_0007;

    // The kind of dat file each id of a look names, by its high byte.
    public const uint KindModel = 0x01;
    public const uint KindSetup = 0x02;
    public const uint KindPalette = 0x04;
    public const uint KindTexture = 0x05;
    public const uint KindMotionTable = 0x09;
    public const uint KindSoundTable = 0x20;
    public const uint KindEffectTable = 0x34;

    /// <summary>Whether `id` is an id of `kind` (its high byte), and not the kind's bare base.</summary>
    public static bool IsKind(uint id, uint kind) => id >> 24 == kind && (id & 0x00FF_FFFF) != 0;

    /// <summary>The block a cell is in: the high half of its number.</summary>
    public static ushort BlockOf(uint cell) => (ushort)(cell >> 16);

    /// <summary>
    /// Whether `cell` is a cell the game numbers: within its block, an outdoor cell (`0x0001` to
    /// `0x0040`) or an indoor one (`0x0100` to `0xFFFD`).
    /// </summary>
    public static bool IsCell(uint cell)
    {
        var low = cell & 0xFFFF;
        return low is (>= 0x0001 and <= 0x0040) or (>= 0x0100 and <= 0xFFFD);
    }

    /// <summary>Whether `cell` is outdoors.</summary>
    public static bool IsOutdoors(uint cell) => (cell & 0xFFFF) is >= 0x0001 and <= 0x0040;

    /// <summary>
    /// The blocks a character standing in `cell` can see: its own block and the eight around it,
    /// within the map; or, for a cell that sees nothing outdoors (a dungeon), its own block alone.
    /// </summary>
    public static List<ushort> BlocksInSight(uint cell, bool seesOutdoors)
    {
        var block = BlockOf(cell);
        if (!seesOutdoors)
            return [block];
        var (bx, by) = (block >> 8, block & 0xFF);
        var o = new List<ushort>(9);
        for (var dx = -1; dx <= 1; dx++)
            for (var dy = -1; dy <= 1; dy++)
            {
                var (x, y) = (bx + dx, by + dy);
                if (x is >= 0 and <= 0xFF && y is >= 0 and <= 0xFF)
                    o.Add((ushort)((x << 8) | y));
            }
        return o;
    }

    /// <summary>
    /// The game's heading of a rotation (`w`, `x`, `y`, `z`, a unit quaternion): the way its forward
    /// axis (north, unturned) points, in degrees clockwise from north, at least 0 and below 360.
    /// </summary>
    public static double HeadingOf(double w, double x, double y, double z)
    {
        // The forward axis turned: east and north.
        var east = 2 * (x * y - w * z);
        var north = 1 - 2 * (x * x + z * z);
        if (Math.Abs(east) < 1e-12 && Math.Abs(north) < 1e-12)
            return 0;
        var h = Math.Atan2(east, north) * 180.0 / Math.PI;
        h %= 360.0;
        if (h < 0)
            h += 360.0;
        return h >= 360.0 || !double.IsFinite(h) ? 0 : h;
    }

    /// <summary>The rotation about the vertical that faces `heading` (degrees clockwise from north): its `w` and `z`.</summary>
    public static (float W, float Z) RotationOf(double heading)
    {
        var half = -heading * Math.PI / 360.0;
        return ((float)Math.Cos(half), (float)Math.Sin(half));
    }

    private sealed class Bad(string why) : Exception(why);

    /// <summary>
    /// Reads one frame: one of the phase messages, `Unknown` for any other type, or `Malformed`. An
    /// entry (a state, a look, a character's details or what it holds) out of its bounds is left out,
    /// and the rest of its message stands; a message with none left is malformed, as anything else
    /// that breaks the rules is.
    /// </summary>
    public static PhaseReadResult Read(string text)
    {
        if (Encoding.UTF8.GetByteCount(text) > Wire.MaxMessageBytes)
            return new(ReadStatus.Malformed, null, "longer than the limit");
        JsonDocument doc;
        try
        {
            doc = JsonDocument.Parse(text);
        }
        catch (JsonException e)
        {
            return new(ReadStatus.Malformed, null, "not JSON: " + e.GetType().Name);
        }
        using (doc)
        {
            var root = doc.RootElement;
            if (root.ValueKind != JsonValueKind.Object)
                return new(ReadStatus.Malformed, null, "no type");
            try
            {
                var f = Fields(root);
                if (!f.TryGetValue("type", out var t) || t.ValueKind != JsonValueKind.String)
                    return new(ReadStatus.Malformed, null, "no type");
                var kind = t.GetString()!;
                if (!Types.Contains(kind))
                    return new(ReadStatus.Unknown, null, kind);
                var message = Build(kind, f, out var leftOut);
                return new(ReadStatus.Ok, message, leftOut ?? "");
            }
            catch (Bad e)
            {
                return new(ReadStatus.Malformed, null, e.Message);
            }
            catch (Exception e) when (e is InvalidOperationException or FormatException or JsonException)
            {
                return new(ReadStatus.Malformed, null, "bad text");
            }
        }
    }

    // The readers below take each field's type; what is out of its bounds the checks after them say.

    private static Dictionary<string, JsonElement> Fields(JsonElement o)
    {
        var d = new Dictionary<string, JsonElement>(StringComparer.Ordinal);
        foreach (var p in o.EnumerateObject())
            d[p.Name] = p.Value;
        return d;
    }

    private static JsonElement Need(Dictionary<string, JsonElement> f, string name) =>
        f.TryGetValue(name, out var v) ? v : throw new Bad("missing field " + name);

    /// <summary>A field that may be left out or null.</summary>
    private static JsonElement? Optional(Dictionary<string, JsonElement> f, string name) =>
        f.TryGetValue(name, out var v) && v.ValueKind != JsonValueKind.Null ? v : null;

    private static List<JsonElement> List(JsonElement e, string name) =>
        e.ValueKind == JsonValueKind.Array ? e.EnumerateArray().ToList() : throw new Bad(name + " is not a list");

    /// <summary>A list that may be left out (an empty one), but is a list when it is there.</summary>
    private static List<JsonElement> OptionalList(Dictionary<string, JsonElement> f, string name) =>
        f.TryGetValue(name, out var v) ? List(v, name) : [];

    private static Dictionary<string, JsonElement> Object(JsonElement e, string name) =>
        e.ValueKind == JsonValueKind.Object ? Fields(e) : throw new Bad(name + " is not an object");

    private static uint U32(JsonElement e, string name) =>
        e.ValueKind == JsonValueKind.Number && e.TryGetUInt32(out var v) ? v : throw new Bad(name + " is not a u32");

    private static uint U32(Dictionary<string, JsonElement> f, string name) => U32(Need(f, name), name);

    private static uint? OptionalU32(Dictionary<string, JsonElement> f, string name) => Optional(f, name) is { } e ? U32(e, name) : null;

    private static byte U8(JsonElement e, string name) =>
        e.ValueKind == JsonValueKind.Number && e.TryGetByte(out var v) ? v : throw new Bad(name + " is not 0 to 255");

    private static byte U8(Dictionary<string, JsonElement> f, string name) => U8(Need(f, name), name);

    private static double F64(JsonElement e, string name) =>
        e.ValueKind == JsonValueKind.Number && e.TryGetDouble(out var v) && double.IsFinite(v)
            ? v
            : throw new Bad(name + " is not a number");

    private static double F64(Dictionary<string, JsonElement> f, string name) => F64(Need(f, name), name);

    private static double? OptionalF64(Dictionary<string, JsonElement> f, string name) => Optional(f, name) is { } e ? F64(e, name) : null;

    private static string Str(JsonElement e, string name) =>
        e.ValueKind == JsonValueKind.String ? e.GetString()! : throw new Bad(name + " is not text");

    private static Address Who(JsonElement e) =>
        Address.TryParse(Str(e, "who"), out var a, out _) ? a : throw new Bad("who is not an address");

    private static List<ushort> Blocks(JsonElement e)
    {
        var o = new List<ushort>();
        var seen = new HashSet<ushort>();
        foreach (var b in List(e, "blocks"))
        {
            if (b.ValueKind != JsonValueKind.Number || !b.TryGetUInt16(out var v))
                throw new Bad("a block is not 0 to 65535");
            if (!seen.Add(v))
                throw new Bad("a block twice");
            o.Add(v);
        }
        if (o.Count > MaxBlocks)
            throw new Bad("more blocks than a view holds");
        return o;
    }

    /// <summary>Worlds a message names: kept apart from its own, or phasing with it.</summary>
    private static List<string> Worlds(Dictionary<string, JsonElement> f, string name)
    {
        var o = new List<string>();
        var seen = new HashSet<string>(StringComparer.Ordinal);
        foreach (var w in OptionalList(f, name))
        {
            var s = Str(w, "a world");
            if (!Address.IsNetworkSlug(s))
                throw new Bad("a world that is no network slug");
            if (!seen.Add(s))
                throw new Bad("a world twice");
            o.Add(s);
        }
        if (o.Count > MaxBlocked)
            throw new Bad("more worlds than a message names");
        return o;
    }

    /// <summary>1 to <see cref="MaxEntries"/> characters, each at most once.</summary>
    private static void Once(IReadOnlyCollection<Address> who)
    {
        if (who.Count is < 1 or > MaxEntries)
            throw new Bad("none, or more than a message holds");
        if (who.Select(a => a.Key).Distinct(StringComparer.Ordinal).Count() != who.Count)
            throw new Bad("a character twice");
    }

    /// <summary>
    /// The entries of the list `name`, without those `wrong` finds out of their bounds: what was wrong
    /// with the first of these goes in `leftOut`.
    /// </summary>
    private static List<T> Entries<T>(Dictionary<string, JsonElement> f, string name, Func<Dictionary<string, JsonElement>, T> read,
        Func<T, Address> who, Func<T, string?> wrong, out string? leftOut)
    {
        var all = List(Need(f, name), name).Select(e => read(Object(e, "an entry of " + name))).ToList();
        Once(all.Select(who).ToList());
        leftOut = null;
        var sound = new List<T>(all.Count);
        foreach (var e in all)
        {
            if (wrong(e) is { } why)
                leftOut ??= why;
            else
                sound.Add(e);
        }
        return sound.Count > 0 ? sound : throw new Bad(leftOut!);
    }

    private static PhaseMessage Build(string kind, Dictionary<string, JsonElement> f, out string? leftOut)
    {
        leftOut = null;
        switch (kind)
        {
            case "phase.view":
                return new PhaseView(Blocks(Need(f, "blocks")), Worlds(f, "blocked")) { Off = Flag(f, "off", false) };
            case "phase.watched":
                return new PhaseWatched(Blocks(Need(f, "blocks"))) { Worlds = Worlds(f, "worlds") };
            case "phase.state":
                return new PhaseStates(Entries(f, "states", State, s => s.Who, Wrong, out leftOut));
            case "phase.look":
                return new PhaseLooks(Entries(f, "looks", Look, l => l.Who, Wrong, out leftOut));
            case "phase.details":
                return new PhaseDetailsMessage(Entries(f, "details", Details, d => d.Who, Wrong, out leftOut));
            case "phase.held":
                return new PhaseHeldMessage(Entries(f, "held", Held, h => h.Who, Wrong, out leftOut));
            case "phase.say":
            {
                var who = Who(Need(f, "who"));
                if (who.IsChannel)
                    throw new Bad(NoChannel);
                var how = Str(Need(f, "how"), "how") switch
                {
                    "say" => PhaseSpeech.Say,
                    "emote" => PhaseSpeech.Emote,
                    "soul_emote" => PhaseSpeech.SoulEmote,
                    _ => throw new Bad("how is none of the ways a line is said"),
                };
                var text = Str(Need(f, "text"), "text");
                if (Text.CharCount(text) is < 1 or > MaxSayChars)
                    throw new Bad("a line empty, or longer than a line holds");
                return new PhaseSay(who, how, text);
            }
            default:
            {
                var who = List(Need(f, "who"), "who").Select(Who).ToList();
                if (who.Any(a => a.IsChannel))
                    throw new Bad(NoChannel);
                Once(who);
                return new PhaseGone(who);
            }
        }
    }

    /// <summary>True or false, `none` when it is left out.</summary>
    private static bool Flag(Dictionary<string, JsonElement> f, string name, bool none) =>
        !f.TryGetValue(name, out var v)
            ? none
            : v.ValueKind switch
            {
                JsonValueKind.True => true,
                JsonValueKind.False => false,
                _ => throw new Bad(name + " is not true or false"),
            };

    private static PhaseState State(Dictionary<string, JsonElement> f)
    {
        var place = new PhasePlace(U32(f, "cell"), F64(f, "x"), F64(f, "y"), F64(f, "z"), F64(f, "heading"));
        var m = Object(Need(f, "motion"), "motion");
        var motion = new PhaseMotion(U32(m, "stance"), OptionalU32(m, "forward"), OptionalF64(m, "forward_speed"),
            OptionalU32(m, "side"), OptionalF64(m, "side_speed"), OptionalU32(m, "turn"), OptionalF64(m, "turn_speed"));
        PhaseVelocity? jump = null;
        if (Optional(f, "jump") is { } j)
        {
            var v = List(j, "jump");
            if (v.Count != 3)
                throw new Bad("a jump is not three numbers");
            jump = new PhaseVelocity(F64(v[0], "jump"), F64(v[1], "jump"), F64(v[2], "jump"));
        }
        return new PhaseState(Who(Need(f, "who")), place, motion, OptionalList(f, "actions").Select(a =>
        {
            var af = Object(a, "an action");
            return new PhaseAction(U32(af, "command"), OptionalF64(af, "speed"));
        }).ToList())
        {
            Grounded = Flag(f, "grounded", true),
            Effects = OptionalList(f, "effects").Select(e =>
            {
                var ef = Object(e, "an effect");
                return new PhaseEffect(U32(ef, "script"), OptionalF64(ef, "intensity"));
            }).ToList(),
            Sounds = OptionalList(f, "sounds").Select(e =>
            {
                var sf = Object(e, "a sound");
                return new PhaseSound(U32(sf, "sound"), OptionalF64(sf, "volume"));
            }).ToList(),
            Jump = jump,
            Age = OptionalF64(f, "age") ?? 0,
        };
    }

    private static PhaseDetails Details(Dictionary<string, JsonElement> f)
    {
        PhaseFace? face = null;
        if (Optional(f, "face") is { } fe)
        {
            var ff = Object(fe, "a face");
            face = new PhaseFace(U32(ff, "eyes_texture"), U32(ff, "nose_texture"), U32(ff, "mouth_texture"),
                U32(ff, "eyes_palette"), U32(ff, "hair_palette"), U32(ff, "skin_palette"));
        }
        return new PhaseDetails(Who(Need(f, "who")), OptionalU32(f, "level"),
            Optional(f, "heritage") is { } h ? U8(h, "heritage") : null, Optional(f, "gender") is { } g ? U8(g, "gender") : null,
            Optional(f, "title") is { } t ? Str(t, "title") : null, face);
    }

    private static PhaseHeld Held(Dictionary<string, JsonElement> f) =>
        new(Who(Need(f, "who")), List(Need(f, "items"), "items").Select(i => HeldItem(Object(i, "a held item"))).ToList());

    private static PhaseHeldItem HeldItem(Dictionary<string, JsonElement> f)
    {
        var (subpalettes, textures, parts) = Changes(f);
        return new PhaseHeldItem(U32(f, "location"), U32(f, "placement"), U32(f, "setup"), OptionalU32(f, "palette"),
            subpalettes, textures, parts, OptionalF64(f, "scale"), OptionalF64(f, "translucency"), Str(Need(f, "name"), "name"));
    }

    /// <summary>The subpalettes, texture changes and part changes an object description names.</summary>
    private static (List<PhaseSubpalette>, List<PhaseTexture>, List<PhasePart>) Changes(Dictionary<string, JsonElement> f)
    {
        var subpalettes = OptionalList(f, "subpalettes").Select(s =>
        {
            var sf = Object(s, "a subpalette");
            return new PhaseSubpalette(U32(sf, "id"), U8(sf, "offset"), U8(sf, "length"));
        }).ToList();
        var textures = OptionalList(f, "textures").Select(t =>
        {
            var tf = Object(t, "a texture");
            return new PhaseTexture(U8(tf, "part"), U32(tf, "old"), U32(tf, "new"));
        }).ToList();
        var parts = OptionalList(f, "parts").Select(p =>
        {
            var pf = Object(p, "a part");
            return new PhasePart(U8(pf, "part"), U32(pf, "id"));
        }).ToList();
        return (subpalettes, textures, parts);
    }

    private static PhaseLook Look(Dictionary<string, JsonElement> f)
    {
        var (subpalettes, textures, parts) = Changes(f);
        return new PhaseLook(Who(Need(f, "who")), new Appearance(U32(f, "setup"), U32(f, "motion_table"), OptionalU32(f, "sound_table"),
            OptionalU32(f, "effect_table"), OptionalU32(f, "palette"), subpalettes, textures, parts, OptionalF64(f, "scale")));
    }

    // ---- the bounds ----------------------------------------------------------------------------
    //
    // What of an entry is out of its bounds, null when nothing is: a reader leaves such an entry out,
    // and a world never sends one.

    private const string NoChannel = "a character, never a channel";
    private const string OtherKind = "an id of another kind than its field names";

    private static bool Within(double v, double most) => double.IsFinite(v) && Math.Abs(v) <= most;

    private static bool Within(double? v, double most) => v is not { } n || Within(n, most);

    /// <summary>What of a state is out of its bounds, or null.</summary>
    public static string? Wrong(PhaseState s)
    {
        if (s.Who.IsChannel)
            return NoChannel;
        if (!IsCell(s.Place.Cell))
            return "a cell the game does not number";
        if (!Within(s.Place.X, MaxCoordinate) || !Within(s.Place.Y, MaxCoordinate) || !Within(s.Place.Z, MaxCoordinate))
            return "a coordinate out of its bounds";
        if (s.Place.Heading is not (>= 0 and < 360))
            return "a heading out of its bounds";
        var m = s.Motion;
        if (m.Stance == 0 || m.Forward == 0 || m.Side == 0 || m.Turn == 0 || s.Actions.Any(a => a.Command == 0))
            return "a command of 0";
        if (!Within(m.ForwardSpeed, MaxSpeed) || !Within(m.SideSpeed, MaxSpeed) || !Within(m.TurnSpeed, MaxSpeed)
            || s.Actions.Any(a => !Within(a.Speed, MaxSpeed)))
            return "a speed out of its bounds";
        if (s.Actions.Count > MaxActions)
            return "more actions than a state holds";
        if (s.Effects.Count > MaxEffects)
            return "more effects than a state holds";
        if (s.Sounds.Count > MaxSounds)
            return "more sounds than a state holds";
        if (s.Effects.Any(e => e.Script == 0))
            return "an effect of 0";
        if (s.Sounds.Any(e => e.Sound == 0))
            return "a sound of 0";
        if (s.Effects.Any(e => !Within(e.Intensity, MaxIntensity)) || s.Sounds.Any(e => !Within(e.Volume, MaxIntensity)))
            return "an intensity or a volume out of its bounds";
        if (s.Jump is { } j && !(Within(j.X, MaxJumpSpeed) && Within(j.Y, MaxJumpSpeed) && Within(j.Z, MaxJumpSpeed)))
            return "a jump's velocity out of its bounds";
        if (s.Age is not (>= 0 and <= MaxAgeSecs))
            return "an age out of its bounds";
        return null;
    }

    /// <summary>What of a look is out of its bounds, or null.</summary>
    public static string? Wrong(PhaseLook l)
    {
        var a = l.Appearance;
        if (l.Who.IsChannel)
            return NoChannel;
        if (!IsKind(a.Setup, KindSetup) || !IsKind(a.MotionTable, KindMotionTable) || !IsKind(a.SoundTable, KindSoundTable)
            || !IsKind(a.EffectTable, KindEffectTable) || !IsKind(a.Palette, KindPalette))
            return OtherKind;
        if (a.Subpalettes.Count > MaxSubpalettes || a.Textures.Count > MaxTextures || a.Parts.Count > MaxParts)
            return "more changes than a look holds";
        if (!AreKinds(a.Subpalettes, a.Textures, a.Parts))
            return OtherKind;
        return IsScale(a.Scale) ? null : "a scale out of its bounds";
    }

    /// <summary>What of a character's details is out of its bounds, or null.</summary>
    public static string? Wrong(PhaseDetails d)
    {
        if (d.Who.IsChannel)
            return NoChannel;
        if (d.Level is < 1 or > DirectoryWire.MaxLevel)
            return "a level out of its bounds";
        if (d.Heritage is < 1 or > DirectoryWire.MaxHeritage)
            return "a heritage group the game does not number";
        if (d.Gender is < 1 or > 2)
            return "a gender the game does not number";
        if (d.Title is { } t && !DirectoryWire.IsShownText(t, DirectoryWire.MaxTitleChars))
            return "a title empty, too long, or holding what text may not";
        return d.Face is { IsWithinBounds: false } ? "a face whose ids are not of their kinds" : null;
    }

    /// <summary>What of what a character holds is out of its bounds, or null.</summary>
    public static string? Wrong(PhaseHeld h)
    {
        if (h.Who.IsChannel)
            return NoChannel;
        if (h.Items.Count > MaxHeld)
            return "more items than a character holds";
        foreach (var i in h.Items)
            if (Wrong(i) is { } why)
                return why;
        return h.Items.Select(i => i.Location).Distinct().Count() == h.Items.Count ? null : "two items held in one place";
    }

    /// <summary>What of a held item is out of its bounds, or null.</summary>
    public static string? Wrong(PhaseHeldItem i)
    {
        if (i.Location is < MinHeldLocation or > MaxHeldLocation)
            return "a place to hold an item the game does not number";
        if (i.Placement > MaxPlacement)
            return "a placement out of its bounds";
        if (!IsKind(i.Setup, KindSetup) || !IsKind(i.Palette, KindPalette))
            return OtherKind;
        if (i.Subpalettes.Count > MaxHeldSubpalettes || i.Textures.Count > MaxHeldTextures || i.Parts.Count > MaxHeldParts)
            return "more changes than a held item holds";
        if (!AreKinds(i.Subpalettes, i.Textures, i.Parts))
            return OtherKind;
        if (!IsScale(i.Scale))
            return "a scale out of its bounds";
        if (i.Translucency is { } t && t is not (> 0 and <= 1))
            return "a translucency out of its bounds";
        return DirectoryWire.IsShownText(i.Name, MaxHeldNameChars) ? null : "a name empty, too long, or holding what text may not";
    }

    private static bool IsKind(uint? id, uint kind) => id is not { } i || IsKind(i, kind);

    private static bool AreKinds(IReadOnlyList<PhaseSubpalette> subpalettes, IReadOnlyList<PhaseTexture> textures,
        IReadOnlyList<PhasePart> parts) =>
        subpalettes.All(s => IsKind(s.Id, KindPalette)) && textures.All(t => IsKind(t.Old, KindTexture) && IsKind(t.New, KindTexture))
        && parts.All(p => IsKind(p.Id, KindModel));

    private static bool IsScale(double? s) => s is not { } v || v is >= MinScale and <= MaxScale;

    // ---- writing -------------------------------------------------------------------------------

    /// <summary>Writes one frame.</summary>
    public static string Write(PhaseMessage m)
    {
        var o = new JsonObj();
        o.Str("type", m.Type);
        switch (m)
        {
            case PhaseView v:
                o.Raw("blocks", BlocksJson(v.Blocks));
                if (v.Blocked.Count > 0)
                    o.Raw("blocked", "[" + string.Join(",", v.Blocked.Select(Json.Str)) + "]");
                if (v.Off)
                    o.Bool("off", true);
                break;
            case PhaseWatched w:
                o.Raw("blocks", BlocksJson(w.Blocks));
                if (w.Worlds.Count > 0)
                    o.Raw("worlds", "[" + string.Join(",", w.Worlds.Select(Json.Str)) + "]");
                break;
            case PhaseStates s:
                o.Raw("states", "[" + string.Join(",", s.States.Select(StateJson)) + "]");
                break;
            case PhaseLooks l:
                o.Raw("looks", "[" + string.Join(",", l.Looks.Select(LookJson)) + "]");
                break;
            case PhaseDetailsMessage d:
                o.Raw("details", "[" + string.Join(",", d.Details.Select(DetailsJson)) + "]");
                break;
            case PhaseHeldMessage h:
                o.Raw("held", "[" + string.Join(",", h.Held.Select(HeldJson)) + "]");
                break;
            case PhaseGone g:
                o.Raw("who", "[" + string.Join(",", g.Who.Select(a => Json.Str(a.ToString()))) + "]");
                break;
            case PhaseSay y:
                o.Str("who", y.Who.ToString()).Str("how", y.How switch
                {
                    PhaseSpeech.Say => "say",
                    PhaseSpeech.Emote => "emote",
                    _ => "soul_emote",
                }).Str("text", y.Text);
                break;
        }
        return o.ToString();
    }

    private static string BlocksJson(IEnumerable<ushort> blocks) =>
        "[" + string.Join(",", blocks.Select(b => b.ToString(System.Globalization.CultureInfo.InvariantCulture))) + "]";

    /// <summary>One state as a `phase.state` writes it.</summary>
    public static string StateJson(PhaseState s)
    {
        var o = new JsonObj();
        o.Str("who", s.Who.ToString()).U32("cell", s.Place.Cell).F64("x", s.Place.X).F64("y", s.Place.Y).F64("z", s.Place.Z)
            .F64("heading", s.Place.Heading).Raw("motion", MotionJson(s.Motion)).Bool("grounded", s.Grounded);
        if (s.Actions.Count > 0)
            o.Raw("actions", "[" + string.Join(",", s.Actions.Select(a =>
            {
                var x = new JsonObj().U32("command", a.Command);
                if (a.Speed is double sp)
                    x.F64("speed", sp);
                return x.ToString();
            })) + "]");
        if (s.Effects.Count > 0)
            o.Raw("effects", "[" + string.Join(",", s.Effects.Select(e =>
            {
                var x = new JsonObj().U32("script", e.Script);
                if (e.Intensity is double i)
                    x.F64("intensity", i);
                return x.ToString();
            })) + "]");
        if (s.Sounds.Count > 0)
            o.Raw("sounds", "[" + string.Join(",", s.Sounds.Select(e =>
            {
                var x = new JsonObj().U32("sound", e.Sound);
                if (e.Volume is double v)
                    x.F64("volume", v);
                return x.ToString();
            })) + "]");
        if (s.Jump is { } j)
            o.Raw("jump", "[" + Json.F64(j.X) + "," + Json.F64(j.Y) + "," + Json.F64(j.Z) + "]");
        if (s.Age > 0)
            o.F64("age", s.Age);
        return o.ToString();
    }

    /// <summary>What one character holds, as a `phase.held` writes it: its items always, none when it holds nothing.</summary>
    public static string HeldJson(PhaseHeld h) =>
        new JsonObj().Str("who", h.Who.ToString()).Raw("items", "[" + string.Join(",", h.Items.Select(HeldItemJson)) + "]").ToString();

    /// <summary>One held item as a `phase.held` writes it.</summary>
    public static string HeldItemJson(PhaseHeldItem i)
    {
        var o = new JsonObj().U32("location", i.Location).U32("placement", i.Placement).U32("setup", i.Setup);
        if (i.Palette is uint p)
            o.U32("palette", p);
        ChangesJson(o, i.Subpalettes, i.Textures, i.Parts);
        if (i.Scale is double sc)
            o.F64("scale", sc);
        if (i.Translucency is double t)
            o.F64("translucency", t);
        return o.Str("name", i.Name).ToString();
    }

    /// <summary>Writes the subpalettes, texture changes and part changes there are.</summary>
    private static void ChangesJson(JsonObj o, IReadOnlyList<PhaseSubpalette> subpalettes, IReadOnlyList<PhaseTexture> textures,
        IReadOnlyList<PhasePart> parts)
    {
        if (subpalettes.Count > 0)
            o.Raw("subpalettes", "[" + string.Join(",", subpalettes.Select(s =>
                new JsonObj().U32("id", s.Id).U32("offset", s.Offset).U32("length", s.Length).ToString())) + "]");
        if (textures.Count > 0)
            o.Raw("textures", "[" + string.Join(",", textures.Select(t =>
                new JsonObj().U32("part", t.Part).U32("old", t.Old).U32("new", t.New).ToString())) + "]");
        if (parts.Count > 0)
            o.Raw("parts", "[" + string.Join(",", parts.Select(x =>
                new JsonObj().U32("part", x.Part).U32("id", x.Id).ToString())) + "]");
    }

    /// <summary>One character's details as a `phase.details` writes them.</summary>
    public static string DetailsJson(PhaseDetails d)
    {
        var o = new JsonObj().Str("who", d.Who.ToString());
        if (d.Level is uint l)
            o.U32("level", l);
        if (d.Heritage is uint h)
            o.U32("heritage", h);
        if (d.Gender is uint g)
            o.U32("gender", g);
        if (d.Title is { } t)
            o.Str("title", t);
        if (d.Face is { } f)
            o.Raw("face", new JsonObj().U32("eyes_texture", f.EyesTexture).U32("nose_texture", f.NoseTexture)
                .U32("mouth_texture", f.MouthTexture).U32("eyes_palette", f.EyesPalette).U32("hair_palette", f.HairPalette)
                .U32("skin_palette", f.SkinPalette).ToString());
        return o.ToString();
    }

    private static string MotionJson(PhaseMotion m)
    {
        var o = new JsonObj().U32("stance", m.Stance);
        if (m.Forward is uint f)
            o.U32("forward", f);
        if (m.ForwardSpeed is double fs)
            o.F64("forward_speed", fs);
        if (m.Side is uint s)
            o.U32("side", s);
        if (m.SideSpeed is double ss)
            o.F64("side_speed", ss);
        if (m.Turn is uint t)
            o.U32("turn", t);
        if (m.TurnSpeed is double ts)
            o.F64("turn_speed", ts);
        return o.ToString();
    }

    /// <summary>One look as a `phase.look` writes it: what tells two looks apart.</summary>
    public static string LookJson(PhaseLook l)
    {
        var a = l.Appearance;
        var o = new JsonObj();
        o.Str("who", l.Who.ToString()).U32("setup", a.Setup).U32("motion_table", a.MotionTable);
        if (a.SoundTable is uint st)
            o.U32("sound_table", st);
        if (a.EffectTable is uint et)
            o.U32("effect_table", et);
        if (a.Palette is uint p)
            o.U32("palette", p);
        ChangesJson(o, a.Subpalettes, a.Textures, a.Parts);
        if (a.Scale is double sc)
            o.F64("scale", sc);
        return o.ToString();
    }
}

/// <summary>
/// One message of the family being filled: `type`, whose list `list` holds the entries added to it,
/// as many as it holds (<see cref="PhaseWire.MaxEntries"/>, and what fits a frame), each as the link
/// writes it.
/// </summary>
public sealed class PhaseFilling(string type, string list)
{
    /// <summary>What a frame holds beside its entries, with room to spare: its type and its list's name.</summary>
    private const int Envelope = 64;

    private readonly StringBuilder entries = new();
    private int bytes = Envelope;

    /// <summary>How many entries it holds.</summary>
    public int Count { get; private set; }

    /// <summary>Adds one entry; false, and nothing added, when the message holds no more.</summary>
    public bool Add(string entry)
    {
        var n = Encoding.UTF8.GetByteCount(entry) + 1;
        if (Count >= PhaseWire.MaxEntries || bytes + n > Wire.MaxMessageBytes)
            return false;
        if (Count > 0)
            entries.Append(',');
        entries.Append(entry);
        bytes += n;
        Count++;
        return true;
    }

    /// <summary>The frame.</summary>
    public override string ToString() => new JsonObj().Str("type", type).Raw(list, $"[{entries}]").ToString();
}
