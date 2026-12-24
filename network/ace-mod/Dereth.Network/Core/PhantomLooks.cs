// What this world shows of another world's character (docs/network/03-world-behaviour.md section 11,
// "What a player is shown" and "What it holds"): its look and what it holds, of the ids this world's
// files have and no larger than a player, and its motion as its motion table here plays it. What the
// files say of a model is worked out once for each.

namespace Dereth.Network;

/// <summary>One part of a setup: its model, how far its origin lies from the setup's own as the setup rests, in meters, and how many times its model's own size it is drawn.</summary>
public readonly record struct SetupPart(uint Model, double Out, double Scale);

/// <summary>What `host`'s world shows of the characters of other worlds.</summary>
internal sealed class PhantomLooks(IPhaseHost host)
{
    /// <summary>
    /// The farthest any part of a phantom's body, or of an item it holds, may reach from its origin, in
    /// meters. The players of the game's files reach 3.4, dressed in the largest of its armor 4.7, and
    /// the largest thing they hold 5.4.
    /// </summary>
    public const double MostReachMeters = 5.5;

    /// <summary>The scales a phantom's body and a held item are drawn at: another world's number is brought within these.</summary>
    public const double MinBodyScale = 0.5, MaxBodyScale = 2.0, MinHeldScale = 0.1, MaxHeldScale = 5.0;

    /// <summary>The parts of each setup named so far (null: this world cannot read it), and how far each model reaches.</summary>
    private readonly Dictionary<uint, IReadOnlyList<SetupPart>?> setups = new();

    private readonly Dictionary<uint, double> models = new();

    /// <summary>
    /// A look as this world shows it: of the ids its files have, at a player's scale. A setup or a motion
    /// table they lack, or a body that would reach farther than a player's, makes it the plain human;
    /// any other id they lack is left out.
    /// </summary>
    public Appearance Shown(Appearance a)
    {
        if (!host.HasFile(a.Setup) || !host.HasFile(a.MotionTable))
            return Plain();
        var palette = Kept(a.Palette);
        var parts = Parts(a.Parts);
        var scale = Within(a.Scale, MinBodyScale, MaxBodyScale);
        // One this world cannot measure is not shown as it is.
        if (Reach(a.Setup, parts, scale) is not double reach || reach > MostReachMeters)
            return Plain();
        return a with
        {
            SoundTable = Kept(a.SoundTable), EffectTable = Kept(a.EffectTable), Palette = palette, Subpalettes = Ranges(palette, a.Subpalettes),
            Textures = Textures(a.Textures), Parts = parts, Scale = scale,
        };
    }

    /// <summary>
    /// The items this world shows of those a character holds, each of the ids its files have and at a
    /// held item's scale: none whose setup they lack, or that would reach farther than a held item does.
    /// </summary>
    public List<PhaseHeldItem> Shown(IReadOnlyList<PhaseHeldItem> items)
    {
        var shown = new List<PhaseHeldItem>();
        foreach (var i in items)
        {
            if (!host.HasFile(i.Setup))
                continue;
            var palette = Kept(i.Palette);
            var parts = Parts(i.Parts);
            var scale = Within(i.Scale, MinHeldScale, MaxHeldScale);
            if (Reach(i.Setup, parts, scale) is double reach && reach <= MostReachMeters)
                shown.Add(i with
                {
                    Palette = palette, Subpalettes = Ranges(palette, i.Subpalettes), Textures = Textures(i.Textures), Parts = parts, Scale = scale,
                });
        }
        return shown;
    }

    /// <summary>
    /// A motion as the motion table `table` has it: a command it lacks is left out (forward, standing),
    /// and a stance it lacks is the peaceful one.
    /// </summary>
    public PhaseMotion Played(uint table, PhaseMotion m)
    {
        var (forward, side, turn) = (Has(table, m.Forward), Has(table, m.Side), Has(table, m.Turn));
        return new PhaseMotion(host.MotionTableHas(table, m.Stance) ? m.Stance : PhaseWire.NonCombat, forward,
            forward is null ? null : m.ForwardSpeed, side, side is null ? null : m.SideSpeed, turn, turn is null ? null : m.TurnSpeed);
    }

    /// <summary>
    /// How fast the motions of the motion table `table` carry and turn a body in `stance`, drawn at
    /// `scale`: as a human's at peace do where this world cannot read the table.
    /// </summary>
    public Strides StridesOf(uint table, double? scale, uint stance) => (host.StridesOf(table, stance) ?? Strides.Human).Of(scale ?? 1.0);

    private uint? Has(uint table, uint? command) => command is uint c && host.MotionTableHas(table, c) ? c : null;

    /// <summary>The plain human, at its own size, with the tables of the human's effects and sounds where the files have them.</summary>
    private Appearance Plain()
    {
        var a = PhantomMessages.Plain;
        return a with { SoundTable = Kept(a.SoundTable), EffectTable = Kept(a.EffectTable) };
    }

    private uint? Kept(uint? id) => id is uint v && host.HasFile(v) ? v : null;

    /// <summary>The ranges of a palette replaced that this world draws: none without the palette they replace.</summary>
    private List<PhaseSubpalette> Ranges(uint? palette, IReadOnlyList<PhaseSubpalette> ranges) =>
        palette is null ? [] : ranges.Where(s => host.HasFile(s.Id)).ToList();

    private List<PhaseTexture> Textures(IReadOnlyList<PhaseTexture> changes) =>
        changes.Where(x => host.HasFile(x.Old) && host.HasFile(x.New)).ToList();

    private List<PhasePart> Parts(IReadOnlyList<PhasePart> changes) => changes.Where(x => host.HasFile(x.Id)).ToList();

    private static double? Within(double? scale, double least, double most) => scale is double s ? Math.Clamp(s, least, most) : null;

    /// <summary>
    /// How far a body of `setup` reaches from its origin, in meters, with `changes` in place of its own
    /// parts, drawn at `scale`; null when this world cannot read the setup.
    /// </summary>
    private double? Reach(uint setup, IReadOnlyList<PhasePart> changes, double? scale)
    {
        if (!setups.TryGetValue(setup, out var parts))
            setups[setup] = parts = host.SetupParts(setup);
        if (parts is null)
            return null;
        var most = 0.0;
        for (var i = 0; i < parts.Count; i++)
        {
            var model = parts[i].Model;
            foreach (var c in changes)
                if (c.Part == i)
                    model = c.Id;
            if (!models.TryGetValue(model, out var reach))
                models[model] = reach = host.ModelReach(model);
            most = Math.Max(most, parts[i].Out + reach * parts[i].Scale);
        }
        return most * (scale ?? 1.0);
    }
}
