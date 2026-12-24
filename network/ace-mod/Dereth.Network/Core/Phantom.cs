// The characters of other worlds this world has heard of (docs/network/03-world-behaviour.md section
// 11): what the hub handed of each, what the clients that hold its phantom hold of it, and where
// those clients have it by now. NetworkWorld.PhaseReceive.cs, NetworkWorld.PhaseSight.cs and
// NetworkWorld.PhaseGround.cs decide what changes here; all of it is read and written under the
// network's lock, on the world thread.

using static Dereth.Network.PhantomMotion;

namespace Dereth.Network;

/// <summary>Where a phantom stands here.</summary>
/// <param name="At">Its place, on what this world has there.</param>
/// <param name="Walkable">Whether that is ground a body walks.</param>
/// <param name="Land">
/// Which way up this world's land faces there, when it stands on the land; none on anything else (a
/// roof, a bridge, a floor), which is taken as level.
/// </param>
internal sealed record Footing(PhasePlace At, bool Walkable, (double X, double Y, double Z)? Land);

/// <summary>A character of another world, as the hub handed it, and what this world's clients hold of it.</summary>
internal sealed class Phantom(Address who)
{
    public Address Who { get; } = who;

    /// <summary>When the hub last said anything of it.</summary>
    public double Heard;

    /// <summary>Its look, what its world shares of it and what it holds, as its world last said them.</summary>
    public Appearance? Look;

    public PhaseDetails? Details;

    public IReadOnlyList<PhaseHeldItem> Held = [];

    /// <summary>Its latest state, without what it began, and when it came.</summary>
    public PhaseState? State;

    public double StateAt;

    /// <summary>
    /// Its latest state's motion as its clients play it: what the motion table it wears here has of it.
    /// While nobody holds it, as its world says it.
    /// </summary>
    public PhaseMotion Motion = PhaseMotion.Standing;

    /// <summary>How fast its motions carry and turn it in its stance, as its clients have it: a human's at peace while nobody holds it.</summary>
    public Strides Strides = Strides.Human;

    /// <summary>
    /// How late its motion is shown here: the age of the state that began it, as it came (0 when none
    /// was seen begin). Its places are aimed as late, so that it stops where its character did.
    /// </summary>
    public double MotionLag;

    /// <summary>Its character's run rate, as its latest running state gave it.</summary>
    public double? RunRate;

    /// <summary>Until when it is still coming to a stop: it moved, or was in the air, until a moment ago.</summary>
    public double SettleUntil = double.NegativeInfinity;

    /// <summary>
    /// Where its latest state puts it here, null when that is nowhere this world shows it; worked out
    /// once, only when there is somebody to see it (<see cref="FootingKnown"/>).
    /// </summary>
    public Footing? Footing;

    public bool FootingKnown;

    /// <summary>Not before this is it tried again for a stand-in id: its world had brought all the new names it may.</summary>
    public double NameAgainAt = double.NegativeInfinity;

    /// <summary>How often it is heard say something here.</summary>
    public Bucket? Says;

    /// <summary>The object its clients hold; none while nobody holds it.</summary>
    public PhantomBody? Body;

    /// <summary>The block it is listed under (<see cref="Phantoms.StandingIn"/>).</summary>
    internal ushort? Listed;

    /// <summary>Whether its character is in the air (a jump or a fall), as its latest state said.</summary>
    public bool Airborne => State is { Grounded: false };

    /// <summary>
    /// Whether it stands where this world's ground is too steep to walk: the client moves no body there
    /// by its motion, so its motion carries it nowhere.
    /// </summary>
    public bool Unwalkable => Footing is { Walkable: false };

    /// <summary>Whether its motion moves it now, over the ground it stands on.</summary>
    public bool Goes => State is { Grounded: true } && !Unwalkable && Moves(Motion);

    /// <summary>
    /// When something of it is due: in the air, the motion it owes since it left the ground; the end of
    /// its walk's time; or, while it stands on the ground, its creation afresh (one in the air waits for
    /// its landing); never while nothing is.
    /// </summary>
    public double DueAt => Body is not { } b ? double.PositiveInfinity
        : Math.Min(Airborne ? b.MotionOwed ? b.TookOffAt + AirMotionAfterSecs : double.PositiveInfinity : b.AfreshAt,
            b.Walk?.EndsAt ?? double.PositiveInfinity);

    /// <summary>
    /// How its motion carries it, facing `heading`: its velocity, no faster than its run at its run rate,
    /// slower up the slope of the land it stands on, and how fast its turn turns it (a turn to the left
    /// the other way); none while its motion moves it nowhere.
    /// </summary>
    public Course CourseFacing(double heading) =>
        Goes ? new Course(OnGround(Velocity(Motion, heading, Strides, RunRate), Footing?.Land), Spin(Motion, Strides.Turn)) : default;

    /// <summary>
    /// How long its character has gone on by `t` from the place its latest state gives, as late as its
    /// motion is shown here (<see cref="MotionLag"/>): none below 0, at most <see cref="LagSecs"/>.
    /// </summary>
    public double GoneOn(double t) => Math.Clamp((State?.Age ?? 0) + (t - StateAt) - MotionLag, 0, LagSecs);

    /// <summary>
    /// The clients that hold it have it at `at` at `t`: where they have it from then on, carried by its
    /// motion.
    /// </summary>
    public void Anchor(PhasePlace at, double t)
    {
        if (Body is not { } b)
            return;
        (b.Carried, b.At, b.AtSince, b.Way) = (b.OnLeash(t), at, t, CourseFacing(at.Heading));
    }

    /// <summary>The clients that hold it were sent it at `at` at `t` (created, slid or put there): <see cref="Anchor"/>, and when.</summary>
    public void Sent(PhasePlace at, double t)
    {
        Anchor(at, t);
        if (Body is { } b)
            (b.SentAt, b.Carried) = (t, 0);
    }
}

/// <summary>
/// What the clients that hold a phantom hold of it: one object, the same for each of them. A phantom
/// nobody holds has none, and is a new object when somebody comes near.
/// </summary>
internal sealed class PhantomBody
{
    /// <summary>Its stand-in id, and its address as it is shown.</summary>
    public required uint Id { get; init; }

    public required string Name { get; init; }

    /// <summary>The clients that hold it.</summary>
    public readonly List<Viewer> Viewers = [];

    /// <summary>Its look as they have it.</summary>
    public Appearance Look = PhantomMessages.Plain;

    /// <summary>What it holds as they have it, by the place it is held.</summary>
    public readonly SortedDictionary<uint, HeldShown> Held = new();

    /// <summary>Its own sequence numbers, as any object keeps them.</summary>
    public PhantomStamps Stamps = new();

    /// <summary>When it was last created afresh for all of them; and whether its shape changed since, so that it must be again.</summary>
    public double MadeAt = double.NegativeInfinity;

    public bool LookOwed;

    /// <summary>When an effect or a motion faded it from sight, until another brings it back.</summary>
    public double? FadedAt;

    /// <summary>
    /// Where they have it: where they were last told it stands (where it was created, slid or put, or
    /// sent walking to), or where its motion had carried it from there when a state last came; since
    /// when; and the way its motion carries it on from there.
    /// </summary>
    public PhasePlace At;

    public double AtSince;

    public Course Way;

    /// <summary>When they were last sent a place for it.</summary>
    public double SentAt = double.NegativeInfinity;

    /// <summary>
    /// How far its motion and its walks had carried it by <see cref="AtSince"/> since the last position
    /// they were sent for it: they carry it only so far from that (<see cref="PhantomMotion.Leash"/>).
    /// </summary>
    public double Carried;

    /// <summary>
    /// Whether it falls where nothing holds it up, as its physics state says: always but on ground too
    /// steep to walk, where it would slide.
    /// </summary>
    public bool Falls;

    /// <summary>The walk it was sent on, until another motion ends it or its time is up: where to, facing the way it is to end, and when.</summary>
    public (PhasePlace To, double EndsAt)? Walk;

    /// <summary>Its leap while it is in the air: where they were told it left the ground, and the velocity it left with.</summary>
    public (PhasePlace From, PhaseVelocity V)? Flight;

    /// <summary>When it last left the ground with a leap; and whether a change of its motion waits to go since, with the one-shot motions it began.</summary>
    public double TookOffAt = double.NegativeInfinity;

    public bool MotionOwed;

    public readonly List<PhaseAction> ActionsOwed = [];

    /// <summary>
    /// When it is to be created afresh for all that hold it: <see cref="NetworkWorld.AfreshSecs"/> after
    /// it last was, once its shape changed, or after it faded; never while neither did.
    /// </summary>
    public double AfreshAt => Math.Min(LookOwed ? MadeAt + NetworkWorld.AfreshSecs : double.PositiveInfinity,
        FadedAt is double at ? at + NetworkWorld.AfreshSecs : double.PositiveInfinity);

    /// <summary>
    /// Where the clients that hold it have it at `t`: where they were last told it stands, carried on by
    /// its motion since, along the arc its turn carries it on and facing as far round. Its spot may lie
    /// past its block's edge: it is measured, never sent (<see cref="OnMap"/>).
    /// </summary>
    public PhasePlace Reckoned(double t)
    {
        var secs = Math.Max(0, t - AtSince);
        return MovedBy(At, Arc(Way.V, Way.Spin, secs), Way.Spin * secs);
    }

    /// <summary>How far they have carried it by `t` since the last position they were sent for it (<see cref="Carried"/>).</summary>
    public double OnLeash(double t) => Carried + Way.Speed * Math.Max(0, t - AtSince);

    /// <summary>The way its motion carries it on from where they have it at `t`: as it was when they were last told, turned as far as its turn turned it since.</summary>
    public Course WayNow(double t) => Way with { V = TurnedBy(Way.V, Way.Spin * Math.Max(0, t - AtSince)) };
}

/// <summary>A client that holds a phantom: the local character it plays.</summary>
internal sealed class Viewer(uint character)
{
    public uint Character { get; } = character;

    /// <summary>
    /// It has the phantom elsewhere than where its motion has carried it for the others: it was shown it
    /// where its character was by then, or it holds it farther from its player than a client moves anything,
    /// where it stands still, whatever its motion, until it is sent a place. Its next place goes to it.
    /// </summary>
    public bool Apart;

    /// <summary>
    /// It was sent a change of the phantom's motion while it held it farther off than it moves anything:
    /// there the client plays no motion either, and plays the change only once it comes near, the whole of
    /// it, all but standing still while it does.
    /// </summary>
    public bool Unplayed;
}

/// <summary>An item a phantom holds, as its clients have it: its id of the block kept for held objects, the item, and its own sequence numbers.</summary>
internal sealed class HeldShown
{
    public required uint Id { get; init; }

    public required PhaseHeldItem Item;

    public required PhantomStamps Stamps { get; init; }
}

/// <summary>Every phantom the world holds: by its character, by the block it stands in, and by the ids its clients know it and what it holds by.</summary>
internal sealed class Phantoms
{
    /// <summary>
    /// The most characters of other worlds the world holds at once, all worlds together: a few more
    /// than the hub hands it, since one may come a moment before the one whose place it takes goes.
    /// </summary>
    public const int Most = PhaseWire.MaxHanded + 500;

    private readonly Dictionary<string, Phantom> byKey = new(StringComparer.Ordinal);

    private readonly Dictionary<uint, Phantom> byId = new();

    /// <summary>Those with a look and a state, by the block their state puts them in.</summary>
    private readonly Dictionary<ushort, HashSet<Phantom>> byBlock = new();

    /// <summary>The next id to try for an item one holds.</summary>
    private uint nextHeld = StandIns.HeldFirst;

    public int Count => byKey.Count;

    public IReadOnlyCollection<Phantom> All => byKey.Values;

    /// <summary>The phantom of `who`, if the world holds it.</summary>
    public Phantom? Of(Address who) => byKey.GetValueOrDefault(who.Key);

    /// <summary>The phantom of `who`, whose look has come: held from now on when the world held none; null when it has no room for one more.</summary>
    public Phantom? For(Address who)
    {
        if (Of(who) is { } known)
            return known;
        if (byKey.Count >= Most)
            return null;
        return byKey[who.Key] = new Phantom(who);
    }

    /// <summary>Those standing in `block`.</summary>
    public IReadOnlyCollection<Phantom> StandingIn(ushort block) => byBlock.TryGetValue(block, out var there) ? there : [];

    /// <summary>`p` stands where its state says now: it is listed there once it has a look and a state.</summary>
    public void Stands(Phantom p) => List(p, p is { Look: not null, State: { } s } ? s.Place.Block : null);

    private void List(Phantom p, ushort? block)
    {
        if (p.Listed == block)
            return;
        if (p.Listed is ushort was && byBlock.TryGetValue(was, out var there) && there.Remove(p) && there.Count == 0)
            byBlock.Remove(was);
        p.Listed = block;
        if (block is not ushort now)
            return;
        if (!byBlock.TryGetValue(now, out var here))
            byBlock[now] = here = [];
        here.Add(p);
    }

    /// <summary>`p`, held by no client by now, is forgotten.</summary>
    public void Forget(Phantom p)
    {
        List(p, null);
        byKey.Remove(p.Who.Key);
    }

    /// <summary>The phantom an id names: its own, or that of an item it holds; null for anything else, and for one no client holds.</summary>
    public Phantom? Named(uint id) => StandIns.IsStandIn(id) || StandIns.IsHeld(id) ? byId.GetValueOrDefault(id) : null;

    /// <summary>`id` names `p` from now on.</summary>
    public void Name(uint id, Phantom p) => byId[id] = p;

    /// <summary>A free id of the block kept for held objects, for an item `p` holds; null when none is free.</summary>
    public uint? HeldId(Phantom p)
    {
        for (var tries = 0; tries < 4096; tries++)
        {
            var id = nextHeld;
            nextHeld = nextHeld >= StandIns.HeldLast ? StandIns.HeldFirst : nextHeld + 1;
            if (byId.TryAdd(id, p))
                return id;
        }
        return null;
    }

    /// <summary>`id` names nothing any more.</summary>
    public void Unname(uint id) => byId.Remove(id);

    /// <summary>Every phantom is forgotten.</summary>
    public void Clear()
    {
        byKey.Clear();
        byId.Clear();
        byBlock.Clear();
    }
}
