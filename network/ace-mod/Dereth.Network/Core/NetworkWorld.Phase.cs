// Phasing (docs/network/02-link-protocol.md section 11, 03-world-behaviour.md section 11): on a
// world whose operator turns it on, a player on the network sees and hears the characters of other
// phasing worlds who stand where it stands, at the same place in this world, as phantoms, and is
// seen and heard in theirs.
//
// Out. The world tells the hub its view: the blocks its phased characters can see (a character
// outdoors or in a building sees its block and the eight around it, one in a dungeon its block
// alone), but for those this world hides from its own players, whom a block asked for would give
// away; without the blocks its operator keeps out of phasing; and the worlds its operator blocks
// wholly. It sends it after each welcome and whenever it changes, at most once a second. The hub
// answers with the watched blocks, those of the view another phasing world views too.
// NetworkWorld.PhaseLocal.cs says which of this world's characters it is told of there, and when.
//
// In. The hub hands the world the characters of the other worlds that stand in its view: each one's
// look, what its world shares of it, what it holds, its states, its lines and its going. The world
// keeps them in memory alone, at most so many (Phantoms.Most), and forgets one it has heard nothing
// of for a minute, or whose world or link goes. Each is a Phantom (Phantom.cs): what the hub handed
// of it, and the one object the clients that see it hold. Whose client holds which is
// NetworkWorld.PhaseSight.cs; what those clients are sent as the hub hands more,
// NetworkWorld.PhaseReceive.cs; where one stands in this world, NetworkWorld.PhaseGround.cs; what
// this world shows of its look, PhantomLooks.cs; and how the clients move it, PhantomMotion.cs.
//
// Nothing touches a phantom: a request naming one is the world's as for an id it has no object for, and
// then answered with OnAnotherWorldLine (the host's patches ask RefusePhantom); examining one is
// answered with an item's page naming its world (and what its world shares where that page never reads
// it); and a tell to one is a tell to its character. Only a player whose client holds it (for a tell or
// a squelch, was shown it since it came into the world) is answered so: for any other the id is the
// world's, which has no object by it.
//
// What it costs the world thread, the link and a player's client (the README's "What it costs") is
// measured by the harness's phasing-load instrument, tests/PhasingLoad.cs: two worlds through a real
// hub, their players crowding one place, on flat land or, from the ground check, in Holtburg on the
// game's files. It runs only by name (`--instrument phasing-load`).
//
// This file holds phasing's settings, the view, what the link's coming and going does, its clock, and
// what a player asks of a phantom.

namespace Dereth.Network;

/// <summary>
/// A world's phasing, as its operator sets it: whether it phases, how translucent and in which
/// radar color its players are shown other worlds' characters, the most one player is shown at once,
/// and the blocks kept out of it.
/// </summary>
public sealed record PhaseConfig(bool On, double Translucency, byte RadarColor, int Most, IReadOnlySet<ushort> OffBlocks)
{
    /// <summary>What is wrong with the settings, when phasing cannot be served with them: it stays off.</summary>
    public string? Wrong { get; init; }

    /// <summary>What this server lacks that phasing needs of it (a fork without a member of ACE's): it stays off.</summary>
    public string? Lacks { get; init; }

    /// <summary>Whether it is turned on and can be served.</summary>
    public bool Served => On && Wrong is null && Lacks is null;

    /// <summary>No phasing.</summary>
    public static readonly PhaseConfig Off = new(false, 0, 7, 30, new HashSet<ushort>());

    /// <summary>Phasing with the defaults: solid, green on the radar, thirty at most, no block kept out.</summary>
    public static readonly PhaseConfig Default = Off with { On = true };
}

public sealed partial class NetworkWorld
{
    /// <summary>What a player is told when it asks something of a phantom.</summary>
    public const string OnAnotherWorldLine = "That player is on another world.";

    /// <summary>The first line of the text an examined phantom shows.</summary>
    public const string ExamineLine = "This player is on another world.";

    /// <summary>What starts the second line of that text, before its world's name.</summary>
    public const string ExamineWorld = "World: ";

    /// <summary>
    /// How often the phantoms are looked over, in seconds: one nothing has been heard of for long is
    /// forgotten (the hub says who is gone; this is for a hub that did not), and the log says whose
    /// players came.
    /// </summary>
    private const double PhaseSweepSecs = 5.0;

    /// <summary>How long no player of a world has stood here, in seconds, before the log says so: as they come and go it says nothing.</summary>
    private const double PhaseQuietSecs = 60.0;

    /// <summary>
    /// How often the log says at most with which worlds this one phases, that it holds as many of their
    /// characters as it may, and that its players see more blocks than a view may name, in seconds.
    /// </summary>
    private const double PhaseWorldsLogSecs = 60.0, PhaseFullLogSecs = 60.0, PhaseViewLogSecs = 3600.0;

    /// <summary>
    /// Phasing's messages go to the link only while less than this waits on it, in bytes, with what the
    /// pump has given it already: nothing the world sends waits behind more of its characters' states
    /// than this, and one frame.
    /// </summary>
    public const long PhaseMostUnsent = 64 * 1024;

    /// <summary>How much waited on the link as the pump began to give it frames.</summary>
    private long linkUnsent;

    /// <summary>The view the hub was last sent, as its frame, and when; null since the last welcome, or since phasing stopped.</summary>
    private string? viewSent;

    private double viewSentAt;

    /// <summary>When the view is next worked out, and not before when the log says again that it is cut.</summary>
    private double nextView, viewLogAt = double.NegativeInfinity;

    /// <summary>
    /// Phasing stopped since the view went, though the link stays up: the hub is still to be told, also
    /// when the world phases again by now, for it forgot what it was handed.
    /// </summary>
    private bool offOwed;

    /// <summary>The blocks of the view the hub said another phasing world views too, and the worlds it says this one phases with now, by their slugs.</summary>
    private readonly HashSet<ushort> watched = [];

    private IReadOnlyList<string> phaseWorlds = [], phaseWorldsLogged = [];

    /// <summary>Not before these does the log say again with which worlds this one phases, and that it has no room for more of their characters.</summary>
    private double worldsLogAt = double.NegativeInfinity, fullLogAt = double.NegativeInfinity;

    /// <summary>The characters of other worlds the hub handed this world.</summary>
    private readonly Phantoms phantoms = new();

    /// <summary>What this world shows of them.</summary>
    private readonly PhantomLooks looks;

    /// <summary>Whose turn it is.</summary>
    private readonly PhaseTurns turns = new(PhasePollSecs);

    /// <summary>When the phantoms are next looked over.</summary>
    private double nextSweep;

    /// <summary>When a character of each other world was last here, by its slug, for the worlds the log said were.</summary>
    private readonly Dictionary<string, double> worldsHere = new(StringComparer.Ordinal);

    /// <summary>The instance stamp given last to a phantom, or to an item one holds.</summary>
    private long lastInstance;

    /// <summary>
    /// A number at least 0 and under the one given, at random: where the sequence numbers of an object
    /// created now start. Tests may give it another.
    /// </summary>
    internal Func<int, int> StampStart { get; set; } = Random.Shared.Next;

    /// <summary>
    /// The sequence numbers of an object created now. Its instance stamp is newer than any a client
    /// of this world has had of a phantom, one from before a restart too: it keeps up with the clock.
    /// Each of the eight others starts anywhere, so that one shown a phantom that has moved for others
    /// already cannot tell from its numbers that some other client holds it. Its one-shot motions are
    /// numbered from 1, as the world numbers any object's: a client takes one numbered as far ahead of
    /// the last it saw (none, for an object it has just been shown) as half their range for an old one,
    /// and would never play it.
    /// </summary>
    private PhantomStamps NewStamps()
    {
        lastInstance = Math.Max(lastInstance + 1, began.Unix + (long)(Now - began.At));
        ushort Any() => (ushort)StampStart(0x1_0000);
        return new PhantomStamps
        {
            Instance = (ushort)lastInstance,
            Position = Any(), Movement = Any(), State = Any(), Vector = Any(), Teleport = Any(), ServerControl = Any(),
            ForcePosition = Any(), Look = Any(),
        };
    }

    // ---- what the host and tests may read ------------------------------------------------------

    /// <summary>Whether `id` is a phantom's, or an item's it holds: a character of another world this world shows.</summary>
    public bool IsPhantom(uint id)
    {
        lock (gate)
            return phantoms.Named(id) is not null;
    }

    /// <summary>
    /// The phantom `id` names (its own, or an item's it holds) when `player`'s client holds it: what a
    /// player asks of one it was never shown is the world's, which has no object by that id, so that no
    /// player learns who of other worlds stands near another.
    /// </summary>
    private Phantom? ShownTo(uint player, uint id) =>
        phantoms.Named(id) is { } p && sights.GetValueOrDefault(player)?.Holds.ContainsKey(p) == true ? p : null;

    /// <summary>
    /// A request of `player`'s that named `target`, which the world has handled as one naming an id it has
    /// no object for: when it is a phantom its client holds, or an item one holds, the player is told it is
    /// on another world (true). For anything else, nothing.
    /// </summary>
    public bool RefusePhantom(uint player, uint target)
    {
        lock (gate)
            return PhaseSafely("a player reached for a phantom", false, () =>
            {
                if (ShownTo(player, target) is null)
                    return false;
                host.ShowSystem(player, OnAnotherWorldLine);
                return true;
            });
    }

    /// <summary>
    /// `player` examines `target`: when it is a phantom its client holds, or an item one holds, the
    /// player is sent the phantom's appraisal under that id, and the request is the network's (true).
    /// The appraisal is an item's page: titled with its character's name, its text <see
    /// cref="ExamineLine"/> and its world's name after <see cref="ExamineWorld"/>; with what its world
    /// shares of it (its level, gender and title, its heritage group by this world's name for it, and
    /// its face) where that page never reads it. Anything else is the world's.
    /// </summary>
    public bool AppraisePhantom(uint player, uint target)
    {
        lock (gate)
            return PhaseSafely("a player examined a phantom", false, () =>
            {
                if (ShownTo(player, target) is not { } p)
                    return false;
                var d = p.Details;
                var title = d?.Title is { } t && TextRules.SanitizeLine(t) is { Length: > 0 } shown ? shown : null;
                var heritage = d?.Heritage is uint h && host.HeritageName(h) is { } named
                    && TextRules.SanitizeLine(named) is { Length: > 0 } name ? name : null;
                var text = ExamineLine + "\n" + ExamineWorld + WorldName(p.Who.World);
                host.SendGameEvent(player, PhantomOpcodes.AppraiseInfo,
                    PhantomMessages.Appraisal(target, p.Who.Name, text, d?.Level, d?.Gender, heritage, title, d?.Face));
                return true;
            });
    }

    /// <summary>A world's name as the hub gave it, fit to show; its slug where the hub gave none.</summary>
    private string WorldName(string slug) =>
        worlds.TryGetValue(slug, out var i) && TextRules.SanitizeLine(i.Name) is { Length: > 0 } name ? name : slug;

    /// <summary>How many characters of each other world stand where this world's players do, by its slug.</summary>
    private SortedDictionary<string, int> PhantomsByWorld()
    {
        var by = new SortedDictionary<string, int>(StringComparer.Ordinal);
        foreach (var p in phantoms.All)
            by[p.Who.World] = by.GetValueOrDefault(p.Who.World) + 1;
        return by;
    }

    /// <summary>How many characters of other worlds the world holds now.</summary>
    public int PhantomCount
    {
        get
        {
            lock (gate)
                return phantoms.Count;
        }
    }

    /// <summary>The stand-in ids of the phantoms `player`'s client holds now.</summary>
    public IReadOnlyList<uint> PhantomsShownTo(uint player)
    {
        lock (gate)
            return sights.GetValueOrDefault(player)?.Holds.Keys.Select(p => p.Body!.Id).Order().ToList() ?? [];
    }

    /// <summary>The view the world sent the hub last, or null.</summary>
    public string? PhaseViewSent
    {
        get
        {
            lock (gate)
                return viewSent;
        }
    }

    // ---- the view ------------------------------------------------------------------------------

    /// <summary>
    /// The view now: the blocks every phased character can see that this world shows to its own players,
    /// but those kept out, and the worlds the operator blocks wholly. Of more blocks than a view may
    /// name, those that players stand in come before those around them.
    /// </summary>
    private PhaseView WorkOutView(double t)
    {
        var (own, around) = (new HashSet<ushort>(), new SortedSet<ushort>());
        foreach (var c in host.OnlineCharacters())
            if (PhasedPlace(c) is { } place && !host.Unseen(c))
            {
                own.Add(place.Block);
                around.UnionWith(PhaseWire.BlocksInSight(place.Cell, host.SeesOutdoors(place.Cell)));
            }
        around.ExceptWith(Config.Phasing.OffBlocks);
        var blocks = around.ToList();
        if (blocks.Count > PhaseWire.MaxBlocks)
        {
            if (t >= viewLogAt)
            {
                viewLogAt = t + PhaseViewLogSecs;
                log(LogLevel.Info, $"this world's players see {blocks.Count} land blocks, more than the {PhaseWire.MaxBlocks} phasing takes: "
                    + "some of those around them show no players of other worlds");
            }
            blocks = blocks.OrderBy(b => !own.Contains(b)).Take(PhaseWire.MaxBlocks).Order().ToList();
        }
        var blocked = store.Blocked.Where(k => !k.Contains(Address.Separator) && Address.IsNetworkSlug(k))
            .Take(PhaseWire.MaxBlocked).ToList();
        return new PhaseView(blocks, blocked);
    }

    // ---- the link ------------------------------------------------------------------------------

    /// <summary>At each welcome: the view goes again, and the hub has forgotten what it was told. The log says whether the world phases, or its operator switched it off.</summary>
    private void PhaseWelcomed()
    {
        PhaseLinkDown();
        if (Phases)
            log(LogLevel.Info, "phasing is on: players of other worlds are shown where they stand");
        else if (PhaseStands() == PhaseStanding.SwitchedOff)
            log(LogLevel.Info, "phasing is switched off until dn admin phase on");
    }

    /// <summary>The link went: nothing more is heard of another world's characters, and none is shown.</summary>
    private void PhaseLinkDown()
    {
        (viewSent, offOwed) = (null, false);
        nextView = double.NegativeInfinity;
        // What waits for the link waits no more, and goes at the pace the next welcome gives.
        phaseOut.Clear();
        PhaseDown();
    }

    /// <summary>Everything phasing holds goes: each phantom from every client, and what the hub was told is as never told.</summary>
    private void PhaseClear()
    {
        foreach (var p in phantoms.All.ToList())
            Forget(p);
        PhaseDrop();
    }

    /// <summary>Everything phasing holds is let go, the clients told nothing.</summary>
    private void PhaseDrop()
    {
        watched.Clear();
        phaseWorlds = phaseWorldsLogged = [];
        foreach (var l in locals.Values)
            l.Untold();
        if (!Phases)
        {
            // How each last moved is kept over a link that went; while the world phases no more
            // nothing is written down of it, and what was would be old.
            locals.Clear();
            worldsHere.Clear();
        }
        seenElsewhere = 0;
        due.Clear();
        phaseOut.Clear();
        phantoms.Clear();
        sights.Clear();
        statesIn = null;
        worldSays.Clear();
        wakeAt = double.PositiveInfinity;
    }

    /// <summary>Another world went offline: its characters are shown no more.</summary>
    private void PhaseWorldGone(string slug) => PhaseSafely("a world left", () =>
    {
        foreach (var p in phantoms.All.Where(p => p.Who.World == slug).ToList())
            Forget(p);
    });

    /// <summary>One of the phase messages from the hub.</summary>
    private void HandlePhaseMessage(PhaseMessage m)
    {
        if (!Phases || link != LinkState.Up)
            return;
        phaseUp = true;
        PhaseSafely("taking a message", () => TakePhaseMessage(m));
    }

    /// <summary>
    /// What to send of phasing now, after `frames`, all else that goes on the link in this pump, and only
    /// while the link has room for it (<see cref="PhaseMostUnsent"/>): this world's view, after each
    /// welcome and as it changes, then what waits of its characters. A world whose phasing stopped though
    /// its link stays up says so once, before anything else.
    /// </summary>
    private void TakePhase(double t, List<string> frames)
    {
        if (offOwed)
            frames.Add(PhaseWire.Write(new PhaseView([], []) { Off = true }));
        offOwed = false;
        var room = PhaseMostUnsent - linkUnsent - frames.Sum(f => (long)System.Text.Encoding.UTF8.GetByteCount(f));
        if (!Phases || room <= 0)
            return;
        var phase = new List<string>();
        PhaseSafely("telling the hub", () =>
        {
            TakeView(t, phase);
            phaseOut.Take(t, limits.PhasePerWorld, room - phase.Sum(f => (long)System.Text.Encoding.UTF8.GetByteCount(f)), phase);
        });
        frames.AddRange(phase);
    }

    /// <summary>The view, when it changed: worked out at most every <see cref="PhasePollSecs"/>, and sent at most once a second.</summary>
    private void TakeView(double t, List<string> frames)
    {
        if (t < nextView || viewSent is not null && t - viewSentAt < PhaseWire.ViewEverySecs)
            return;
        nextView = t + PhasePollSecs;
        var view = PhaseWire.Write(WorkOutView(t));
        if (view == viewSent)
            return;
        frames.Add(view);
        viewSent = view;
        viewSentAt = t;
    }

    /// <summary>What the hub says of this world's view: which of its blocks another world views too, and the worlds this one phases with now.</summary>
    private void TakeWatched(double t, PhaseWatched w)
    {
        watched.Clear();
        watched.UnionWith(w.Blocks);
        phaseWorlds = w.Worlds.ToList();
        SayWhichWorlds(t);
    }

    /// <summary>The log says with which worlds this one phases, when they are others than it last said, at most once a minute: a change sooner is said then.</summary>
    private void SayWhichWorlds(double t)
    {
        if (t < worldsLogAt || phaseWorlds.SequenceEqual(phaseWorldsLogged))
            return;
        (worldsLogAt, phaseWorldsLogged) = (t + PhaseWorldsLogSecs, phaseWorlds);
        log(LogLevel.Info, phaseWorlds.Count == 0 ? "phasing with no other world now" : $"phasing with {string.Join(", ", phaseWorlds)}");
    }

    // ---- the clock -----------------------------------------------------------------------------

    /// <summary>
    /// The passage of time, at every pump: each player has its turn every <see cref="PhasePollSecs"/>
    /// (its character is looked over, and its sight brought up to date), what cannot wait for one goes,
    /// and every few seconds the phantoms are looked over.
    /// </summary>
    private void PhaseTick(double t)
    {
        if (phaseStops || !Phases)
        {
            PhaseDown();
            (phaseStops, offOwed, viewSent) = (false, offOwed || viewSent is not null, null);
        }
        if (!Phases)
            return;
        phaseUp = true;
        PhaseSafely("looking around", () =>
        {
            looksLeft = PhaseLooksAPass;
            foreach (var c in turns.Take(t, host.OnlineCharacters))
            {
                LookOver(t, c);
                Refresh(t, c);
            }
            Hurry(t);
            Wake(t);
            if (t < nextSweep)
                return;
            nextSweep = t + PhaseSweepSecs;
            Sweep(t);
        });
    }

    /// <summary>
    /// Forgets the phantoms nothing has been heard of for <see cref="PhaseWire.ForgetSecs"/>, and the
    /// sights of players gone without a word and what was kept of them, keeps in use the stand-in ids phasing alone gave the phantoms on screens,
    /// and lets the paces that have refilled go.
    /// </summary>
    private void Sweep(double t)
    {
        foreach (var p in phantoms.All.Where(p => t - p.Heard >= PhaseWire.ForgetSecs).ToList())
            Forget(p);
        foreach (var c in sights.Keys.Where(c => !Online(c)).ToList())
            StopSeeing(c, clientStays: false);
        foreach (var c in shownThisSession.Keys.Where(c => !Online(c)).ToList())
            shownThisSession.Remove(c);
        foreach (var c in locals.Keys.Where(c => !Online(c)).ToList())
        {
            Withdraw(c);
            locals.Remove(c);
        }
        // A phantom on a screen keeps its id alive while it is one phasing gave alone; one its character is
        // named by lives by its names, as any other, so that whether it outlives a quiet day tells nothing
        // of whether its character was seen here.
        foreach (var p in phantoms.All)
            if (p.Body is { } b && store.StandIns.Who(b.Id) is not null && !store.StandIns.IsKept(b.Id))
                standInsUsed[b.Id] = t;
        Refilled(newNames, t);
        Refilled(worldSays, t);
        SayWhichWorlds(t);
        SayWhoCame(t);
    }

    private static void Refilled(Dictionary<string, Bucket> paces, double t)
    {
        foreach (var k in paces.Where(p => p.Value.FullAt(t)).Select(p => p.Key).ToList())
            paces.Remove(k);
    }

    /// <summary>The log says when players of another world come to stand where this world's do, and when none has for a minute: never who, nor where.</summary>
    private void SayWhoCame(double t)
    {
        foreach (var world in PhantomsByWorld().Keys)
        {
            if (!worldsHere.ContainsKey(world))
                log(LogLevel.Info, $"players of {world} stand where this world's do now");
            worldsHere[world] = t;
        }
        foreach (var world in worldsHere.Where(w => t - w.Value >= PhaseQuietSecs).Select(w => w.Key).ToList())
        {
            worldsHere.Remove(world);
            log(LogLevel.Info, $"no player of {world} stands where this world's do now");
        }
    }

    /// <summary>`player`'s phasing changed (`/dn phase`): what it sees and how it is seen follow at once.</summary>
    private void PhaseSettingsChanged(uint player)
    {
        if (!Phases)
            return;
        PhaseSafely("a character's settings changed", () =>
        {
            LookOver(Now, player);
            Refresh(Now, player);
        });
    }

    /// <summary>`@dn off`, a login or a logout: `player` neither sees nor is seen, at once.</summary>
    private void PhaseStop(uint player, bool clientStays) => PhaseSafely("a character came or went", () =>
    {
        Withdraw(player);
        if (!clientStays)
        {
            locals.Remove(player);
            shownThisSession.Remove(player);
        }
        StopSeeing(player, clientStays);
    });

    /// <summary>`player` entered the world: its client holds no phantom, whatever the one before held. On the world thread.</summary>
    public void EnteredWorld(uint player)
    {
        lock (gate)
            PhaseStop(player, clientStays: false);
    }

    /// <summary>`player` left the world: it neither sees nor is seen, and nothing is kept of how it moved. On the world thread.</summary>
    public void LeftWorld(uint player)
    {
        lock (gate)
            PhaseStop(player, clientStays: false);
    }
}
