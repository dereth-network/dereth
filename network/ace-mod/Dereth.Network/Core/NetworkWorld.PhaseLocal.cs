// This world's own characters on a phasing world (docs/network/03-world-behaviour.md section 11,
// "What a world says of its own characters"): which of them other worlds are told of, where each
// stands, and when what is told of it goes.
//
// Who. One test, SeenAt, decides for a character's look, its states and its lines alike: it takes
// part in phasing and its player was told so, it stands in the world as the players around it see it
// (not between places, cloaked, hidden or undrawn, and not appearing offline), outside every block
// kept out and every cell the game fences for a house, and another world watches the block. One that fails it is gone for the hub at once, and
// nothing that still waited to go of it goes.
//
// When. Each character has its turn every quarter second: its look is read again once the world has
// shown a new one, else every ten seconds, a few looks a pass; what it holds, when that changed; and
// its state goes when it moved: a second after its last while its motion moves it (half a second in a
// building or a dungeon) and it is where that state has it by now, as every world that shows it
// reckons, and at once when it is not; half a second after its last while no motion of its own moves
// it; and ten seconds after that in any case. One
// whose motion changed, that left the ground or landed, or that began something is due at the next
// pump. PhaseOutbox holds what goes to the link's paces.
//
// From where. What the world shows the players around a character, and what its client says, comes
// from ACE as it happens, some of it on the threads of ACE's landblock groups
// (NetworkWorld.PhaseGuard.cs): the entries at the end of this file say which. Those only write down
// what happened, and the next pump, on the world thread, asks the world the rest.

using static Dereth.Network.PhantomMotion;

namespace Dereth.Network;

public sealed partial class NetworkWorld
{
    /// <summary>How often each character is looked over, and its player's sight brought up to date, in seconds.</summary>
    public const double PhasePollSecs = 0.25;

    /// <summary>How often a character's look is read again when nothing said it changed, in seconds.</summary>
    public const double PhaseLookEverySecs = 10.0;

    /// <summary>The most looks read in one pass: the others wait for the next.</summary>
    public const int PhaseLooksAPass = 8;

    /// <summary>
    /// Farther than this from where the world has a character, in meters, its client's own word of
    /// where it stands is not told to other worlds: past what a client runs ahead of its server, that
    /// is no place it can be in.
    /// </summary>
    public const double ClaimMeters = 20.0;

    /// <summary>
    /// A character whose motion moves it on the ground is taken to run against something, and told of as
    /// standing, once it comes less than the first share of the way that motion carries it, until it
    /// comes the second again.
    /// </summary>
    public const double GetsNowhere = 1.0 / 3.0, GetsOn = 0.5;

    /// <summary>
    /// That way is measured between what its client says of its place, which it says each second while it
    /// moves, over a second at least; and one whose client says nothing for so long goes nowhere, for a
    /// client says nothing of a place that did not change.
    /// </summary>
    public const double AgainstOverSecs = 1.0, AgainstSecs = 1.5;

    /// <summary>A character no farther than this over or under this world's land, in meters, stands on it: the land's slope is its own.</summary>
    private const double OnLandMeters = 0.5;

    /// <summary>
    /// After a jump whose client never says it stands again: landed this long after its leap would be
    /// over, in seconds, once the world has it on the ground, and this long after in any case.
    /// </summary>
    public const double LandAfterSecs = 0.5, LandAtMostSecs = 2.0;

    /// <summary>What two moments of one clock may differ by and be the same.</summary>
    private const double ClockEdge = 1e-6;

    // A command's class: a state it holds (walking, a gesture), or a one-shot it plays.
    private const uint SubStateClass = 0x4000_0000, ActionClass = 0x1000_0000;

    /// <summary>What is kept of one character of this world while it is in the world.</summary>
    private sealed class Local
    {
        /// <summary>The motion the players around it were last shown; none since it came, or since phasing began.</summary>
        public PhaseMotion? Motion;

        /// <summary>Its run rate, as the last run it was shown gave it.</summary>
        public double? RunRate;

        /// <summary>When its client last said where it stands: how old the place in its state is; and where, and which way it faces there.</summary>
        public double? ReportedAt;

        public PhasePlace? Said;

        /// <summary>Whether its client's last word is that it has no ground under it.</summary>
        public bool InAir;

        /// <summary>Where its client said it leaves the ground, the moment before its jump is taken, and when.</summary>
        public (PhasePlace Place, double At)? Leaves;

        /// <summary>Its jump, until its landing goes.</summary>
        public Leap? Leap;

        /// <summary>
        /// Where its client said of late that it is while its motion moves it: when, and how far it had come
        /// by then, the latest last, with its place; and whether it runs against something.
        /// </summary>
        private readonly Queue<(double At, double Came)> trail = new();
        private (PhasePlace Place, double At, double Came) last;
        private bool against;

        /// <summary>What it began since its last state.</summary>
        public readonly Begun Begun = new();

        /// <summary>How often it may say something elsewhere.</summary>
        public Bucket? Says;

        /// <summary>What the hub was told of it, while it is seen elsewhere.</summary>
        public Told? Told;

        /// <summary>
        /// The hub is told of it no more: what it began goes nowhere, nor does a landing. A jump under way
        /// is kept, for others may come to watch where it is before it lands.
        /// </summary>
        public void Untold()
        {
            Told = null;
            Begun.Clear();
            if (Leap?.Down is not null)
                Leap = null;
            SetsOut();
        }

        /// <summary>
        /// Whether it runs against something at `t`, its client's last word that it is `here`, said `at`, and
        /// its motion moving it at `speed` meters a second: whether it came too little of the way that
        /// motion carries it of late.
        /// </summary>
        public bool RunsAgainst(PhasePlace here, double at, double t, double speed)
        {
            if (trail.Count == 0 || at > last.At)
            {
                last = (here, at, trail.Count == 0 ? 0 : last.Came + Across(last.Place, here));
                trail.Enqueue((at, last.Came));
                // The latest that is old enough, and those since.
                while (trail.Count > 1 && at - trail.ElementAt(1).At >= AgainstOverSecs - ClockEdge)
                    trail.Dequeue();
                var (since, by) = trail.Peek();
                if (at - since >= AgainstOverSecs - ClockEdge)
                    against = last.Came - by < (against ? GetsOn : GetsNowhere) * speed * (at - since);
            }
            return against |= t - at >= AgainstSecs - ClockEdge;
        }

        /// <summary>It sets out, or stops: how far it gets is measured from now.</summary>
        public void SetsOut()
        {
            trail.Clear();
            against = false;
        }
    }

    /// <summary>What a character began since its last state: the latest one-shot motions, effects and sounds, and its latest jump.</summary>
    private sealed class Begun
    {
        public readonly List<PhaseAction> Actions = [];
        public readonly List<PhaseEffect> Effects = [];
        public readonly List<PhaseSound> Sounds = [];
        public PhaseVelocity? Jump;

        public void Clear()
        {
            Actions.Clear();
            Effects.Clear();
            Sounds.Clear();
            Jump = null;
        }
    }

    /// <summary>
    /// A character's jump, from the moment it left the ground until its landing goes: where it left
    /// from, the velocity it left with and when, and where its client says it stands again, once it does.
    /// </summary>
    private sealed class Leap
    {
        public required PhasePlace From;
        public required PhaseVelocity V;
        public required double At;
        public PhasePlace? Down;
    }

    /// <summary>A character of this world as the hub was last told of it.</summary>
    private sealed class Told
    {
        public required Address Who;

        /// <summary>Its teleport stamp when it was first told of there: a change is a portal, a recall.</summary>
        public required ushort? Teleport;

        /// <summary>
        /// Its look as it went, the motion table and the scale it names, when it was last read, and whether
        /// the world has shown another since.
        /// </summary>
        public required string Look;

        public uint MotionTable;
        public double? Scale;

        public double LookAt;
        public bool LookDue;

        /// <summary>What the world shares of it, as it went; none while it shares nothing.</summary>
        public string? Details;

        /// <summary>What it holds, as it went, and the host's key of it then.</summary>
        public required string Held;

        public string? HeldKey;

        /// <summary>When all of that goes again, changed or not.</summary>
        public double AgainAt;

        /// <summary>Its last state, without what it began, when it went, and how that has it go on.</summary>
        public (PhasePlace Place, PhaseMotion Motion, bool Grounded)? State;

        public double StateAt = double.NegativeInfinity;
        public GoesOn GoesOn;
    }

    /// <summary>
    /// How a character goes on from where a state of it says it stands, as the worlds that show it reckon:
    /// since when it stood there, whether its motion moves it on the ground, and the way it does.
    /// </summary>
    private readonly record struct GoesOn(double At, bool Moves, Course Way);

    /// <summary>What is kept of this world's characters, by character id.</summary>
    private readonly Dictionary<uint, Local> locals = new();

    /// <summary>Those seen elsewhere with something to tell before their next turn.</summary>
    private readonly SortedSet<uint> due = [];

    /// <summary>What waits for the link.</summary>
    private readonly PhaseOutbox phaseOut = new();

    /// <summary>How many looks may still be read in this pass.</summary>
    private int looksLeft;

    /// <summary>How many of this world's characters are seen in other worlds now.</summary>
    private volatile int seenElsewhere;

    /// <summary>
    /// Whether any of this world's characters is seen in another: while none is, what the world plays
    /// on its characters is nothing to phasing. Read without the lock, on any thread.
    /// </summary>
    public bool AnySeenElsewhere => seenElsewhere > 0;

    // ---- who is seen elsewhere, and where ----------------------------------------------------------

    /// <summary>Whether `character` takes part in phasing: on the network, phased, and told of it.</summary>
    private bool TakesPart(uint character) => Record(character) is { Settings: { On: true, Phase: true }, PhaseTold: true };

    /// <summary>Whether `character` takes part in phasing standing in `cell`: in no block kept out, nor a cell the game fences for a house.</summary>
    private bool PhasedAt(uint character, uint cell) => TakesPart(character) && !KeptOut(cell);

    /// <summary>Whether `cell` is kept out of phasing: in a block its operator keeps out, or fenced for a house, which is private.</summary>
    private bool KeptOut(uint cell) => Config.Phasing.OffBlocks.Contains(PhaseWire.BlockOf(cell)) || host.Restricted(cell);

    /// <summary>Where `character` stands, or is being put, when it takes part in phasing there: where its player sees phantoms.</summary>
    private PhasePlace? PhasedPlace(uint character) =>
        host.PlaceOf(character) is { } at && IsPlace(at) && PhasedAt(character, at.Cell) ? at : null;

    /// <summary>
    /// A character on the network that would take part in phasing is told so once, before it does: at
    /// its login, or as soon as its world phases while it is in it.
    /// </summary>
    private void TellOnce(uint character)
    {
        if (Record(character) is not { Settings: { On: true, Phase: true }, PhaseTold: false }
            || host.PlaceOf(character) is null || host.BetweenPlaces(character))
            return;
        RecordMut(character).PhaseTold = true;
        dirty = true;
        host.ShowSystem(character, PhasedOnLine);
    }

    /// <summary>Whether `p` is a place a character can stand at: in a cell the game numbers, within the link's bounds.</summary>
    private static bool IsPlace(PhasePlace p) =>
        PhaseWire.IsCell(p.Cell) && Math.Abs(p.X) <= PhaseWire.MaxCoordinate && Math.Abs(p.Y) <= PhaseWire.MaxCoordinate
        && Math.Abs(p.Z) <= PhaseWire.MaxCoordinate && double.IsFinite(p.Heading);

    /// <summary>Whether `character` can be at `claim`, a place its client gives: near where the world has it.</summary>
    private bool Believed(uint character, PhasePlace claim) =>
        IsPlace(claim) && host.PlaceOf(character) is { } own && Distance(own, claim) <= ClaimMeters;

    /// <summary>
    /// Where a character in the world stands: as its client last said, when the world has yet to move
    /// it there and it can be there, else as the world has it; null when it stands nowhere. The world may
    /// turn a character it has standing where its client said (ACE turns a player killer's body itself
    /// between its client's words): it faces the way its client said there, which is as old as that place.
    /// </summary>
    private PhasePlace? Standing(uint character) =>
        host.PlaceOf(character) is not { } own || !IsPlace(own) ? null
        : host.ReportedPlaceOf(character) is { } said && Believed(character, said) ? said
        : locals.GetValueOrDefault(character)?.Said is { } last && last.Cell == own.Cell && Distance(last, own) < 0.001 ? last
        : own;

    /// <summary>
    /// Where other worlds may see `character`, if they may: the one test its look, its states and its
    /// lines pass. Null for one that does not take part, that its own world shows nobody around it
    /// (between places, cloaked, hidden, undrawn, or appearing offline), or that stands where no other
    /// world watches.
    /// </summary>
    private PhasePlace? SeenAt(uint character) =>
        watched.Count > 0 && TakesPart(character)
        && !host.BetweenPlaces(character) && !host.Unseen(character) && !host.AppearsOffline(character)
        && Standing(character) is { } at && PhasedAt(character, at.Cell) && watched.Contains(at.Block)
            ? at
            : null;

    // ---- what goes, and when -----------------------------------------------------------------------

    /// <summary>`character`'s turn, every <see cref="PhasePollSecs"/>: what the hub is to be told of it goes, or that it is gone.</summary>
    private void LookOver(double t, uint character)
    {
        TellOnce(character);
        if (link == LinkState.Up)
            TellOf(t, character);
    }

    /// <summary>The characters with something to tell before their next turn: a new look, or a state, unless one went of it too short a while ago.</summary>
    private void Hurry(double t)
    {
        if (due.Count == 0 || link != LinkState.Up)
            return;
        foreach (var c in due.ToList())
            if (locals.GetValueOrDefault(c)?.Told is not { } told || told.LookDue || !TooSoon(t, told))
                TellOf(t, c);
    }

    /// <summary>Whether a character's last state is so new that another waits for its moment.</summary>
    private static bool TooSoon(double t, Told told) => t - told.StateAt < 1.0 / PhaseWire.MostStatesPerSec - ClockEdge;

    /// <summary>What the hub is to be told of `character` now.</summary>
    private void TellOf(double t, uint character)
    {
        if (SeenAt(character) is not { } place || OwnAddress(character) is not { } who)
        {
            Withdraw(character);
            return;
        }
        // Under another name, or put somewhere else, it is gone as it was, and told of anew.
        var stamp = host.TeleportStampOf(character);
        if (locals.GetValueOrDefault(character)?.Told is { } before
            && (!before.Who.Same(who) || stamp is not null && before.Teleport is not null && stamp != before.Teleport))
            Withdraw(character);
        var l = LocalOf(character);
        var look = l.Told is not { } was || was.LookDue || t - was.LookAt >= PhaseLookEverySecs;
        if (look && looksLeft > 0)
        {
            looksLeft--;
            LookAgain(t, character, l, who, stamp);
        }
        if (l.Told is not { } told)
            return;
        HeldAgain(character, told);
        SayAgain(t, character, told);
        Consider(t, character, l, told, place);
    }

    /// <summary>`character` is seen elsewhere no more: the worlds that saw it are told so.</summary>
    private void Withdraw(uint character)
    {
        due.Remove(character);
        if (!locals.TryGetValue(character, out var l))
            return;
        if (l.Told is { } told)
        {
            seenElsewhere--;
            phaseOut.Goes(character, told.Who);
        }
        l.Untold();
    }

    /// <summary>
    /// Reads a character's look and what the world shares of it: each goes when it changed. A world
    /// that cannot say how it looks now (its equipment is changing on another thread) is asked again
    /// at its next turn, and what was told of it stands.
    /// </summary>
    private void LookAgain(double t, uint character, Local l, Address who, ushort? stamp)
    {
        if (host.LookOf(character) is not { } look || Sendable(look) is not { } fit)
            return;
        var lookNow = PhaseWire.LookJson(new PhaseLook(who, fit));
        var detailsNow = Shareable(who, host.DetailsOf(character)) is { } shared ? PhaseWire.DetailsJson(shared) : null;
        var first = l.Told is null;
        if (first)
            seenElsewhere++;
        // A jump of long ago, whose landing its client never spoke of, is over.
        if (first && l.Leap is { } leap && t - leap.At >= (FlightSecs(leap.V.Z) ?? 0) + LandAtMostSecs)
            (l.Leap, l.InAir) = (null, false);
        var told = l.Told ??= new Told
        {
            Who = who,
            Teleport = stamp,
            Look = lookNow,
            Held = PhaseWire.HeldJson(new PhaseHeld(who, [])),
            // Spread over the minute, so that a world's characters never all go at once.
            AgainAt = t + PhaseWire.LookAgainSecs * (0.5 + character % 32 / 64.0),
        };
        if (first || told.Look != lookNow)
            phaseOut.Look(character, lookNow);
        if (detailsNow is not null && told.Details != detailsNow)
            phaseOut.Details(character, detailsNow);
        (told.Look, told.MotionTable, told.Scale, told.Details, told.LookAt, told.LookDue) = (lookNow, fit.MotionTable, fit.Scale, detailsNow, t, false);
        // An item may look different in the same hand.
        told.HeldKey = null;
    }

    /// <summary>Reads what a character holds when it changed, or its look was read: it goes when it is not as it was told.</summary>
    private void HeldAgain(uint character, Told told)
    {
        var key = host.HeldKeyOf(character) ?? "";
        if (told.HeldKey == key || host.HeldOf(character) is not { } items)
            return;
        told.HeldKey = key;
        var held = PhaseWire.HeldJson(new PhaseHeld(told.Who, SendableHeld(items)));
        if (held == told.Held)
            return;
        told.Held = held;
        phaseOut.Held(character, held);
    }

    /// <summary>What the hub was told of a character's look goes again every minute, changed or not, so that one lost on the way is made good.</summary>
    private void SayAgain(double t, uint character, Told told)
    {
        if (t < told.AgainAt)
            return;
        told.AgainAt = t + PhaseWire.LookAgainSecs;
        phaseOut.Look(character, told.Look);
        phaseOut.Held(character, told.Held);
        if (told.Details is { } details)
            phaseOut.Details(character, details);
    }

    /// <summary>
    /// Whether a character's state goes now, and if it does, it waits for the link: at once when its
    /// motion changed, it left the ground or landed, it began something, or it is not where its last state
    /// has it by now (<see cref="OffCourse"/>); while it is, every second, and every half second in a
    /// building or a dungeon; when it only moved or turned with no motion of its own, half a second after
    /// its last; and ten seconds after that in any case; never sooner than a fifth of a second after its
    /// last, what it began waiting for that moment.
    /// </summary>
    private void Consider(double t, uint character, Local l, Told told, PhasePlace place)
    {
        if (TooSoon(t, told))
            return;
        due.Remove(character);
        var (now, goesOn) = StateOf(t, character, l, told, place);
        var since = t - told.StateAt;
        // A turn sooner than ten seconds, so that never more than that pass.
        if (told.State is { } was && since < PhaseWire.StateEverySecs - PhasePollSecs && !now.Begins && was.Motion == now.Motion
            && was.Grounded == now.Grounded && !OffCourse(was.Place, told.GoesOn, now.Place, goesOn.At))
        {
            var pause = told.GoesOn.Moves && !PhaseWire.IsOutdoors(now.Place.Cell) ? PhaseWire.MovingIndoorsEverySecs
                : told.GoesOn.Moves || !was.Grounded ? PhaseWire.MovingEverySecs
                : 1.0 / PhaseWire.StatesPerSec;
            if (since < pause - ClockEdge || !Moved(was.Place, now.Place))
                return;
        }
        l.Begun.Clear();
        (told.State, told.StateAt, told.GoesOn) = ((now.Place, now.Motion, now.Grounded), t, goesOn);
        // Its landing goes: the jump is over.
        if (now.Grounded)
            l.Leap = null;
        phaseOut.State(character, now, goesOn.At);
    }

    /// <summary>
    /// Whether a character its motion moves stood, `at` that moment, not where its last state, at `was`,
    /// has it by then, going on as `on`: more than <see cref="PhaseWire.OffCourseMeters"/> from there
    /// across the ground, turned more than <see cref="PhaseWire.OffHeadingDegrees"/> from the way it would
    /// face, or gone into a building or out of one. The worlds that show it reckon it so, and would have it
    /// there.
    /// </summary>
    private static bool OffCourse(PhasePlace was, GoesOn on, PhasePlace now, double at)
    {
        if (!on.Moves)
            return false;
        var secs = at - on.At;
        return Across(MovedBy(was, Arc(on.Way.V, on.Way.Spin, secs)), now) > PhaseWire.OffCourseMeters
            || Turned(was.Heading + on.Way.Spin * secs, now.Heading) > PhaseWire.OffHeadingDegrees
            || PhaseWire.IsOutdoors(was.Cell) != PhaseWire.IsOutdoors(now.Cell);
    }

    /// <summary>
    /// How `motion` carries a character standing at `place`, as the worlds that show it reckon: as its
    /// motion table has it in its stance, no faster than its run at `runRate`, slower up the slope of the
    /// land it stands on; anything else it stands on is taken as level.
    /// </summary>
    private Course WayOf(Told told, PhaseMotion motion, double? runRate, PhasePlace place)
    {
        if (!Moves(motion))
            return default;
        var strides = looks.StridesOf(told.MotionTable, told.Scale, motion.Stance);
        var v = Velocity(motion, place.Heading, strides, runRate);
        var slope = v != default && PhaseWire.IsOutdoors(place.Cell) && host.BlockHeld(place.Block)
            && host.LandAt(place.Cell, place.X, place.Y) is { } land && Math.Abs(land.Z - place.Z) <= OnLandMeters ? land.Normal
            : ((double X, double Y, double Z)?)null;
        return new Course(OnGround(v, slope), Spin(motion, strides.Turn));
    }

    /// <summary>
    /// A character's state at `t`, with what it began since its last: at `place` (a jump's at where it
    /// left the ground, a landing's at where its client says it stands again), on the ground unless it
    /// jumped or its client says it has none under it, and moving as the world last showed it, but
    /// standing while it runs against something. With it, how it goes on from there: its place is as old
    /// as its client's last word of where it stands.
    /// </summary>
    private (PhaseState State, GoesOn GoesOn) StateOf(double t, uint character, Local l, Told told, PhasePlace place)
    {
        var at = l.ReportedAt is double said && said <= t ? said : t;
        var grounded = !l.InAir;
        if (l.Begun.Jump is not null)
            (place, grounded) = (l.Leap?.From ?? place, false);
        else if (l.Leap is { } leap)
        {
            var secs = FlightSecs(leap.V.Z) ?? 0;
            var since = t - leap.At;
            if (leap.Down is { } down)
                (place, grounded) = (down, true);
            else if (since >= secs + LandAtMostSecs || since >= secs + LandAfterSecs && host.OnGround(character))
            {
                // Its client never said it stands again: where its leap would have brought it, at the
                // height it left from, or where the world has it when that is past its block.
                l.InAir = false;
                (place, grounded, at) = (Ballistic(leap.From, leap.V, secs) ?? place, true, leap.At + secs);
            }
            else
                grounded = false;
        }
        var motion = l.Motion ?? host.MotionOf(character) ?? PhaseMotion.Standing;
        var way = grounded ? WayOf(told, motion, l.RunRate, place) : default;
        if (way.Speed == 0)
            l.SetsOut();
        else if (l.RunsAgainst(place, at, t, way.Speed))
            (motion, way) = (StandingAgainst(motion), way with { V = default });
        return (new PhaseState(told.Who, place, motion, l.Begun.Actions.ToList())
        {
            Grounded = grounded,
            Effects = l.Begun.Effects.ToList(),
            Sounds = l.Begun.Sounds.ToList(),
            Jump = l.Begun.Jump,
        }, new GoesOn(at, grounded && Moves(motion), way));
    }

    /// <summary>The motion of a character that runs against something: it goes nowhere by it, and still turns. A gesture it holds stays.</summary>
    internal static PhaseMotion StandingAgainst(PhaseMotion m) => m with
    {
        Forward = m.Forward is WalkForward or PhaseWire.RunForward or WalkBackwards ? null : m.Forward,
        ForwardSpeed = m.Forward is WalkForward or PhaseWire.RunForward or WalkBackwards ? null : m.ForwardSpeed,
        Side = null,
        SideSpeed = null,
    };

    /// <summary>Standing in `stance`: the peaceful one when it names none.</summary>
    private static PhaseMotion StandingIn(uint stance) => new(stance == 0 ? PhaseWire.NonCombat : stance);

    /// <summary>Whether two places differ as the hub is to hear: a move, a turn, or another cell.</summary>
    internal static bool Moved(PhasePlace was, PhasePlace now) =>
        was.Cell != now.Cell || Distance(was, now) > StayMeters || Turned(was.Heading, now.Heading) > TurnDegrees;

    // ---- as the link carries them -----------------------------------------------------------------

    /// <summary>An id as its kind numbers it: a bare number of the kind's own takes the kind's high byte.</summary>
    private static uint OfKind(uint id, uint kind) => id >> 24 == 0 ? id | (kind << 24) : id;

    /// <summary>
    /// What a world shares of `who` as the link may carry it: each value within its bounds, or left
    /// out, and its face only whole, all six of its ids each of its kind; null when it shares
    /// nothing.
    /// </summary>
    private static PhaseDetails? Shareable(Address who, SharedDetails? d)
    {
        if (d is not { } s)
            return null;
        var face = s.Face is { EyesTexture: uint et, NoseTexture: uint nt, MouthTexture: uint mt, EyesPalette: uint ep, HairPalette: uint hp,
            SkinPalette: uint sp }
            ? new PhaseFace(OfKind(et, PhaseWire.KindTexture), OfKind(nt, PhaseWire.KindTexture), OfKind(mt, PhaseWire.KindTexture),
                OfKind(ep, PhaseWire.KindPalette), OfKind(hp, PhaseWire.KindPalette), OfKind(sp, PhaseWire.KindPalette))
            : (PhaseFace?)null;
        var details = new PhaseDetails(who,
            s.Level is uint l && l is >= 1 and <= DirectoryWire.MaxLevel ? l : null,
            s.Heritage is uint h && h is >= 1 and <= DirectoryWire.MaxHeritage ? h : null,
            s.Gender is uint g && g is 1 or 2 ? g : null,
            s.Title is { } t && DirectoryWire.IsShownText(t, DirectoryWire.MaxTitleChars) ? t : null,
            face is { IsWithinBounds: true } ? face : null);
        return details.SharesAnything ? details : null;
    }

    /// <summary>A look as the link may carry it: its ids of their kinds, its lists within their bounds; null when it has none to be drawn with.</summary>
    private static Appearance? Sendable(Appearance a)
    {
        var setup = OfKind(a.Setup, PhaseWire.KindSetup);
        var table = OfKind(a.MotionTable, PhaseWire.KindMotionTable);
        if (!PhaseWire.IsKind(setup, PhaseWire.KindSetup) || !PhaseWire.IsKind(table, PhaseWire.KindMotionTable))
            return null;
        static uint? Optional(uint? id, uint kind) =>
            id is uint v && v != 0 && PhaseWire.IsKind(OfKind(v, kind), kind) ? OfKind(v, kind) : null;
        return new Appearance(setup, table, Optional(a.SoundTable, PhaseWire.KindSoundTable),
            Optional(a.EffectTable, PhaseWire.KindEffectTable),
            a.Subpalettes.Count > 0 ? Optional(a.Palette, PhaseWire.KindPalette) : null,
            Subpalettes(a.Subpalettes, PhaseWire.MaxSubpalettes), Textures(a.Textures, PhaseWire.MaxTextures), Parts(a.Parts, PhaseWire.MaxParts),
            ScaleOf(a.Scale));
    }

    private static List<PhaseSubpalette> Subpalettes(IReadOnlyList<PhaseSubpalette> all, int most) =>
        all.Select(s => s with { Id = OfKind(s.Id, PhaseWire.KindPalette) }).Where(s => PhaseWire.IsKind(s.Id, PhaseWire.KindPalette))
            .Take(most).ToList();

    private static List<PhaseTexture> Textures(IReadOnlyList<PhaseTexture> all, int most) =>
        all.Select(x => x with { Old = OfKind(x.Old, PhaseWire.KindTexture), New = OfKind(x.New, PhaseWire.KindTexture) })
            .Where(x => PhaseWire.IsKind(x.Old, PhaseWire.KindTexture) && PhaseWire.IsKind(x.New, PhaseWire.KindTexture)).Take(most).ToList();

    private static List<PhasePart> Parts(IReadOnlyList<PhasePart> all, int most) =>
        all.Select(x => x with { Id = OfKind(x.Id, PhaseWire.KindModel) }).Where(x => PhaseWire.IsKind(x.Id, PhaseWire.KindModel))
            .Take(most).ToList();

    /// <summary>A scale within its bounds; none when it is 1, or 0: some items have that, and ACE tells its own clients of no scale then.</summary>
    private static double? ScaleOf(double? scale) =>
        scale is double s && double.IsFinite(s) && Math.Abs(s) >= 0.001 && Math.Abs(s - 1.0) >= 0.001
            ? Math.Clamp(s, PhaseWire.MinScale, PhaseWire.MaxScale)
            : null;

    /// <summary>
    /// Held items as the link may carry them: at most four, each place at most once, a placement and
    /// ids of their kinds, changes cut to the bounds, a scale and a translucency within theirs, and a
    /// name cut to the title rules; an item that cannot be carried is left out.
    /// </summary>
    private static List<PhaseHeldItem> SendableHeld(IReadOnlyList<PhaseHeldItem> items)
    {
        var o = new List<PhaseHeldItem>();
        foreach (var i in items)
        {
            if (o.Count >= PhaseWire.MaxHeld)
                break;
            var fit = new PhaseHeldItem(i.Location, i.Placement, OfKind(i.Setup, PhaseWire.KindSetup),
                i.Palette is uint p && PhaseWire.IsKind(OfKind(p, PhaseWire.KindPalette), PhaseWire.KindPalette) ? OfKind(p, PhaseWire.KindPalette) : null,
                Subpalettes(i.Subpalettes, PhaseWire.MaxHeldSubpalettes), Textures(i.Textures, PhaseWire.MaxHeldTextures),
                Parts(i.Parts, PhaseWire.MaxHeldParts), ScaleOf(i.Scale),
                i.Translucency is double tr && double.IsFinite(tr) && tr > 0 ? Math.Min(tr, 1.0) : null, TitleOf(i.Name ?? ""));
            if (PhaseWire.Wrong(fit) is null && o.All(x => x.Location != fit.Location))
                o.Add(fit);
        }
        return o;
    }

    /// <summary>A name cut to the title rules: its hidden characters and angle brackets left out, trimmed, at most its longest.</summary>
    private static string TitleOf(string name)
    {
        var kept = new System.Text.StringBuilder();
        foreach (var r in name.EnumerateRunes())
            if (!DirectoryWire.IsHidden(r.Value) && r.Value is not ('<' or '>'))
                kept.Append(r.ToString());
        return Text.FirstChars(kept.ToString().Trim(), PhaseWire.MaxHeldNameChars).TrimEnd();
    }

    // ---- what happens to a character --------------------------------------------------------------

    /// <summary>What is kept of `character`, from now on when nothing was.</summary>
    private Local LocalOf(uint character)
    {
        if (!locals.TryGetValue(character, out var l))
            locals[character] = l = new Local();
        return l;
    }

    /// <summary>
    /// Writes down what happened to a character (`doing`, for the log), while the world phases: under
    /// the lock, guarded.
    /// </summary>
    private void Note(string doing, Action what)
    {
        lock (gate)
            if (Phases)
                PhaseSafely(doing, what);
    }

    /// <summary>What a character seen elsewhere began, for its next state, which then goes at once; none for one that is not.</summary>
    private Begun? BegunOf(uint character)
    {
        if (locals.GetValueOrDefault(character) is not { Told: not null } l)
            return null;
        due.Add(character);
        return l.Begun;
    }

    /// <summary>
    /// The world showed the players around `character` that it moves as `motion` (its stance, and
    /// what it moves by forward, to the side and turning, as the world sent it), beginning the
    /// one-shot motions `actions`: whether its client moved it or the world played it (a cast's
    /// windups and gesture). Its states carry this motion from now on. A forward command the body
    /// holds (walking, running, a gesture played for its length) is its motion; one that plays once (a
    /// windup, a swing) is one of what it began, and leaves it standing. While it is seen elsewhere,
    /// its state goes at once. On any thread.
    /// </summary>
    public void MotionShown(uint character, PhaseMotion motion, IReadOnlyList<PhaseAction> actions) => Note("a character moved", () =>
    {
        static double? Speed(double? s) => s is double v && double.IsFinite(v) ? Math.Clamp(v, -PhaseWire.MaxSpeed, PhaseWire.MaxSpeed) : null;
        var plays = motion.Forward is uint f && (f & ActionClass) != 0 && (f & SubStateClass) == 0 ? new PhaseAction(f, motion.ForwardSpeed) : (PhaseAction?)null;
        var holds = motion.Forward is uint g && (g & SubStateClass) != 0 && g != PhaseWire.Ready;
        motion = motion with
        {
            Forward = holds ? motion.Forward : null, ForwardSpeed = holds ? Speed(motion.ForwardSpeed) : null,
            SideSpeed = Speed(motion.SideSpeed), TurnSpeed = Speed(motion.TurnSpeed),
        };
        var l = LocalOf(character);
        // How far it gets is measured from when it set out, however it turns since.
        if (l.Motion is not { } was || was with { Turn = null, TurnSpeed = null } != motion with { Turn = null, TurnSpeed = null })
            l.SetsOut();
        l.Motion = motion;
        if (motion.Forward == PhaseWire.RunForward)
            l.RunRate = Math.Abs(motion.ForwardSpeed ?? 1.0);
        if (BegunOf(character) is not { } begun)
            return;
        foreach (var a in plays is { } one ? actions.Prepend(one) : actions)
            if (a.Command != 0)
                begun.Actions.Add(a with { Speed = Speed(a.Speed) });
        Keep(begun.Actions, PhaseWire.MaxActions);
    });

    /// <summary>
    /// The world moves `character` itself, in `stance`, to an object or a place (to use an item, say):
    /// that is no motion of its own, and its places carry it, standing. On any thread.
    /// </summary>
    public void MovedToSomething(uint character, uint stance) => MotionShown(character, StandingIn(stance), []);

    /// <summary>
    /// `character`'s client said it is at `place` (a movement, a position), and whether it stands on
    /// the ground there: the place in its states is as old as this. One that falls, or stands again, is
    /// told of at once, and one its motion moves when it is not where its last state has it; and after a
    /// jump, that is where it landed, when it can be there: where it last says so before its landing goes,
    /// when it is seen elsewhere. On the world thread.
    /// </summary>
    public void Reported(uint character, PhasePlace place, bool stands) => Note("a character said where it stands", () =>
    {
        var l = LocalOf(character);
        (l.ReportedAt, l.Said) = (Now, place);
        var turned = l.InAir == stands;
        l.InAir = !stands;
        var lands = stands && l.Leap is not null && Believed(character, place);
        if (l.Told is not { } told)
        {
            if (lands)
                l.Leap = null;
            return;
        }
        if (lands)
            l.Leap!.Down = place;
        if (turned || lands || told.GoesOn.Moves)
            due.Add(character);
    });

    /// <summary>
    /// `character`'s client said it leaves the ground at `place`, the moment before its jump: the
    /// jump's state goes from there, when it can be there. On the world thread.
    /// </summary>
    public void TookOff(uint character, PhasePlace place) => Note("a character jumped", () =>
    {
        var l = LocalOf(character);
        l.ReportedAt = Now;
        l.Leaves = (place, Now);
    });

    /// <summary>
    /// `character` left the ground with `velocity` (east, north and up, in meters a second), each axis
    /// held to the bounds, from the place its client said it did (else where it stands): it is in the air
    /// until its client says it stands again, or its leap must be over. While it is seen elsewhere, its
    /// state goes at once, carrying it. On the world thread.
    /// </summary>
    public void Jumped(uint character, PhaseVelocity velocity) => Note("a character jumped", () =>
    {
        static double Axis(double v) => double.IsFinite(v) ? Math.Clamp(v, -PhaseWire.MaxJumpSpeed, PhaseWire.MaxJumpSpeed) : 0;
        var l = LocalOf(character);
        var said = l.Leaves is { } at && Now - at.At <= 1 && Believed(character, at.Place) ? at.Place : (PhasePlace?)null;
        l.Leaves = null;
        var v = new PhaseVelocity(Axis(velocity.X), Axis(velocity.Y), Axis(velocity.Z));
        if ((said ?? Standing(character)) is { } from)
            l.Leap = new Leap { From = from, V = v, At = Now };
        if (BegunOf(character) is { } begun)
            begun.Jump = v;
    });

    /// <summary>
    /// The world played the effect type `effect` on `character`: while it is seen elsewhere, its state
    /// goes at once, carrying it. On any thread.
    /// </summary>
    public void EffectPlayed(uint character, PhaseEffect effect) => Note("something was played", () =>
    {
        if (effect.Script == 0 || BegunOf(character) is not { } begun)
            return;
        begun.Effects.Add(effect with { Intensity = Strength(effect.Intensity) });
        Keep(begun.Effects, PhaseWire.MaxEffects);
    });

    /// <summary>
    /// The world played the sound type `sound` on `character`: while it is seen elsewhere, its state
    /// goes at once, carrying it. On any thread.
    /// </summary>
    public void SoundPlayed(uint character, PhaseSound sound) => Note("something was played", () =>
    {
        if (sound.Sound == 0 || BegunOf(character) is not { } begun)
            return;
        begun.Sounds.Add(sound with { Volume = Strength(sound.Volume) });
        Keep(begun.Sounds, PhaseWire.MaxSounds);
    });

    /// <summary>
    /// The world showed the players around `character` a new look of it: while it is seen elsewhere,
    /// its look is read at the next pump. On any thread.
    /// </summary>
    public void LookChanged(uint character) => Note("a character's look changed", () =>
    {
        if (locals.GetValueOrDefault(character)?.Told is not { } told)
            return;
        told.LookDue = true;
        due.Add(character);
    });

    /// <summary>
    /// The world put `character` somewhere (a portal, a recall, a teleport): whatever it was doing is
    /// over, as it is for its client, and it is gone from where it was, to be seen again where it
    /// arrives, standing there until its client says anything else. On any thread.
    /// </summary>
    public void WasPut(uint character) => Note("a character was put elsewhere", () =>
    {
        Withdraw(character);
        if (!locals.TryGetValue(character, out var l))
            return;
        (l.ReportedAt, l.Said, l.InAir, l.Leaves, l.Leap) = (null, null, false, null, null);
        if (l.Motion is { } m)
            l.Motion = StandingIn(m.Stance);
    });

    /// <summary>
    /// `character` said `text` where it stands, aloud or as an emote, under the world's own rules for
    /// local chat: while it is seen elsewhere, the line goes to the hub as said, cut to the longest
    /// line, as fast as one character may (<see cref="PhaseWire.SaysPerCharacter"/>). On the world
    /// thread.
    /// </summary>
    public void LocalSaid(uint character, PhaseSpeech how, string text) => Note("a character spoke", () =>
    {
        if (link != LinkState.Up || locals.GetValueOrDefault(character) is not { Told: { } told } l || host.IsGagged(character)
            || SeenAt(character) is null)
            return;
        var line = Text.FirstChars(text, PhaseWire.MaxSayChars);
        if (string.IsNullOrWhiteSpace(line))
            return;
        l.Says ??= new Bucket(PhaseWire.SaysPerCharacter, Now);
        if (l.Says.Take(Now))
            phaseOut.Says(new PhaseSay(told.Who, how, line), Now);
    });

    /// <summary>An intensity or a volume within the bounds; 1, the default, left out.</summary>
    private static double? Strength(double? v) =>
        v is double x && double.IsFinite(x) && Math.Abs(x - 1.0) >= 1e-6 ? Math.Clamp(x, -PhaseWire.MaxIntensity, PhaseWire.MaxIntensity) : null;

    /// <summary>The latest `most` of a list.</summary>
    private static void Keep<T>(List<T> list, int most)
    {
        if (list.Count > most)
            list.RemoveRange(0, list.Count - most);
    }
}
