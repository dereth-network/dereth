// Which phantoms each player's client holds (docs/network/03-world-behaviour.md section 11, "What a
// player is shown" and "How many"): the nearest of those in its player's sight, as the world decides
// sight for any object, none its player squelches or the operator blocks. One that left the sight
// stays a while, as any player's body does. Each player's sight is brought up to date on its turn, four
// times a second, a few players a pass. All of it on the world thread.

using static Dereth.Network.PhantomMotion;
using Sent = System.Collections.Generic.List<(uint Opcode, byte[] Body)>;

namespace Dereth.Network;

public sealed partial class NetworkWorld
{
    /// <summary>
    /// A phantom a client holds stays with it this long after it left its player's sight, in seconds, as
    /// any player's body does, so that one at the edge of it does not come and go: under the client's own
    /// 25 seconds, after which it lets go of a body by itself, for the world hears of its player's move a
    /// moment after the client does, and a client that has let go of the body takes a delete for it as one
    /// still to come, which would take the body away the moment it is shown again.
    /// </summary>
    public const double KeepSecs = 21.0;

    /// <summary>
    /// A phantom a client holds already counts as this much nearer than it is, in meters, when there are
    /// more than it may hold: another takes its place only once it is clearly nearer.
    /// </summary>
    public const double HeldNearerMeters = 5.0;

    /// <summary>
    /// A client is sent a phantom it asks for again at most this often, in seconds: the final client asks
    /// for an object it lacks every 20 seconds, so that only a client that asks faster meets it.
    /// </summary>
    public const double ResendEverySecs = 5.0;

    /// <summary>How many names new to this world phasing may bring from each other world, apart from those its tells bring: at once, and then an hour.</summary>
    public static readonly Rate NewPhantomNames = new(1_000.0, 1_000.0 / 3600.0);

    /// <summary>How long a phantom that could not be named waits before it is tried again, in seconds, and how often the log says so.</summary>
    public const double NameAgainSecs = 5.0, NameLogSecs = 60.0;

    /// <summary>What one local player's client holds.</summary>
    private sealed class Sight
    {
        /// <summary>The phantoms it holds, each with since when it has been out of its player's sight, while it is.</summary>
        public readonly Dictionary<Phantom, double?> Holds = new();

        /// <summary>The phantom its player selected last, while it holds it.</summary>
        public Phantom? Selected;

        /// <summary>When each phantom it holds was last sent to it again at its asking.</summary>
        public readonly Dictionary<Phantom, double> Resent = new();
    }

    /// <summary>What each local player's client holds, by the player's id.</summary>
    private readonly Dictionary<uint, Sight> sights = new();

    /// <summary>
    /// The stand-in ids of the phantoms each local player's client was shown since it came into the world, by
    /// the player's id: at most <see cref="MostShownThisSession"/> each, all forgotten when one more would pass
    /// that, which only leaves those ids naming nobody to that player.
    /// </summary>
    private readonly Dictionary<uint, HashSet<uint>> shownThisSession = new();

    /// <inheritdoc cref="shownThisSession"/>
    public const int MostShownThisSession = 10_000;

    /// <summary>
    /// Whether `player` may name the stand-in id `id` in a tell or a squelch: an id written down (a tell's
    /// sender's, a friend's, a squelched character's) names its correspondent to anybody, but one that has
    /// only ever named a phantom names it only to a player whose client holds that phantom, or was shown it
    /// since it came into the world. To any other it names nobody, so that nobody learns, by trying the
    /// newest ids, who of other worlds was just shown near this world's players.
    /// </summary>
    private bool MayName(uint player, uint id) =>
        store.StandIns.IsKept(id) || shownThisSession.GetValueOrDefault(player)?.Contains(id) == true || ShownTo(player, id) is not null;

    /// <summary>The names new to this world each other world may still bring.</summary>
    private readonly Dictionary<string, Bucket> newNames = new(StringComparer.Ordinal);

    /// <summary>Not before this does the log say again that a world brings too many.</summary>
    private double nameLogAt = double.NegativeInfinity;

    // ---- who sees whom -----------------------------------------------------------------------------

    /// <summary>
    /// Brings `player`'s client up to date with what it is to hold: a phantom that came into its
    /// player's sight is created, one that left it is deleted. Nothing changes while the player stands
    /// nowhere.
    /// </summary>
    private void Refresh(double t, uint player)
    {
        if (!TakesPart(player))
        {
            StopSeeing(player, clientStays: true);
            return;
        }
        if (host.PlaceOf(player) is not { } at || !IsPlace(at))
            return;
        if (!PhasedAt(player, at.Cell))
        {
            StopSeeing(player, clientStays: true);
            return;
        }
        var sight = sights.GetValueOrDefault(player);
        var wanted = InSightOf(t, player, at, sight);
        if (sight is null && wanted.Count == 0)
            return;
        if (sight is not null)
            foreach (var p in sight.Holds.Keys.Where(p => !wanted.ContainsKey(p)).ToList())
                Hide(p, player);
        else
            sights[player] = sight = new Sight();
        foreach (var (p, _) in wanted)
            if (!sight.Holds.ContainsKey(p))
                Show(t, p, player);
        // Showing one may have hidden another: what it holds now is what it holds.
        foreach (var (p, left) in wanted)
            if (sight.Holds.ContainsKey(p))
                sight.Holds[p] = left;
    }

    /// <summary>
    /// The phantoms `player`'s client is to hold, its player standing at `at`: those in its sight, and
    /// those it holds that left it less than <see cref="KeepSecs"/> ago for another place in the blocks
    /// around it, the nearest first when there are more than the operator's number, the one its player has
    /// selected before any. Each with since when it has been out of its sight. One that cannot be shown
    /// now takes no other's place.
    /// </summary>
    private Dictionary<Phantom, double?> InSightOf(double t, uint player, PhasePlace at, Sight? sight)
    {
        var found = new List<(Phantom P, double Far, double? Left)>();
        var around = PhaseWire.BlocksInSight(at.Cell, host.SeesOutdoors(at.Cell));
        if (sight is not null)
            foreach (var (p, left) in sight.Holds)
            {
                if (p.State is not { } s || !around.Contains(s.Place.Block))
                    continue;
                double? since = InSight(at, s.Place) ? null : left ?? t;
                if (since is null || t - since < KeepSecs)
                    found.Add((p, p == sight.Selected ? double.NegativeInfinity : Distance(at, s.Place) - HeldNearerMeters, since));
            }
        foreach (var block in around)
            foreach (var p in phantoms.StandingIn(block))
                if (sight?.Holds.ContainsKey(p) != true && p.State is { } s && InSight(at, s.Place))
                    found.Add((p, Distance(at, s.Place), null));
        var most = Config.Phasing.Most;
        var wanted = new Dictionary<Phantom, double?>();
        if (found.Count <= most)
        {
            foreach (var (p, _, left) in found)
                if (MayBeShown(t, player, p))
                    wanted[p] = left;
            return wanted;
        }
        // The nearest first, only as many looked at as it takes.
        var nearest = new PriorityQueue<(Phantom P, double? Left), (double Far, string Key)>(
            found.Select(f => ((f.P, f.Left), (f.Far, f.P.Who.Key))), NearestFirst);
        while (wanted.Count < most && nearest.TryDequeue(out var next, out _))
            if (MayBeShown(t, player, next.P))
                wanted[next.P] = next.Left;
        return wanted;
    }

    private static readonly IComparer<(double Far, string Key)> NearestFirst = Comparer<(double Far, string Key)>.Create((a, b) =>
        a.Far.CompareTo(b.Far) is var far and not 0 ? far : string.CompareOrdinal(a.Key, b.Key));

    /// <summary>
    /// Whether `player` may be shown `p` now: its character neither squelched nor blocked, standing
    /// somewhere this world has, and named, or not refused a name a moment ago.
    /// </summary>
    private bool MayBeShown(double t, uint player, Phantom p) =>
        !Blocked(p.Who) && !Squelches(player, p.Who) && (p.Body is not null || t >= p.NameAgainAt) && FootingOf(t, p) is not null;

    /// <summary>
    /// Whether a player standing at `at` sees what stands at `there`, in one of the blocks around it, as
    /// the world decides sight for any object: from an indoor cell, what stands in it and the cells it
    /// sees; and from outdoors, or an indoor cell seen from outside, what stands outdoors or in a cell
    /// seen from outside.
    /// </summary>
    private bool InSight(PhasePlace at, PhasePlace there) =>
        !PhaseWire.IsOutdoors(at.Cell) && (there.Cell == at.Cell || host.VisibleCells(at.Cell).Contains(there.Cell))
        || host.SeesOutdoors(at.Cell) && host.SeesOutdoors(there.Cell);

    // ---- shown and hidden --------------------------------------------------------------------------

    /// <summary>
    /// `p` comes to `player`'s client: created where its character is by now, as a new object when no
    /// client holds it yet. Not when this world shows it nowhere, or has no name for it.
    /// </summary>
    private void Show(double t, Phantom p, uint player)
    {
        if (FootingOf(t, p) is not { } footing)
            return;
        var made = p.Body is null;
        if (made)
        {
            if (NameOf(t, p) is not var (id, name))
                return;
            p.Body = new PhantomBody { Id = id, Name = name, Falls = p.Airborne || footing.Walkable };
            phantoms.Name(id, p);
            Dress(p);
        }
        var at = Aimed(t, p, footing).At;
        if (made)
            p.Sent(at, t);
        p.Body!.Viewers.Add(new Viewer(player) { Apart = Apart(at, p.Body.Reckoned(t)) });
        if (!shownThisSession.TryGetValue(player, out var shown))
            shownThisSession[player] = shown = [];
        if (shown.Count >= MostShownThisSession && !shown.Contains(p.Body.Id))
            shown.Clear();
        shown.Add(p.Body.Id);
        sights[player].Holds[p] = null;
        SendTo(player, Creates(p, p.Body, at));
    }

    /// <summary>
    /// The object the clients that hold `p` are to hold now, a new one: its look and what it holds as
    /// this world shows them, under new ids and a new stamp; and its motion as the motion table it wears
    /// plays it.
    /// </summary>
    private void Dress(Phantom p)
    {
        if (p is not { Body: { } b, Look: { } look })
            return;
        b.Stamps = NewStamps();
        b.Look = looks.Shown(look);
        Undress(b);
        foreach (var item in looks.Shown(p.Held))
            if (NewHeld(p, item) is { } h)
                b.Held[item.Location] = h;
        Plays(p);
    }

    /// <summary>What `b` held is no object any more.</summary>
    private void Undress(PhantomBody b)
    {
        foreach (var h in b.Held.Values)
            phantoms.Unname(h.Id);
        b.Held.Clear();
    }

    /// <summary>An item as `p`'s clients are to hold it from now on, under a new id; null when no id is free.</summary>
    private HeldShown? NewHeld(Phantom p, PhaseHeldItem item) =>
        phantoms.HeldId(p) is uint id ? new HeldShown { Id = id, Item = item, Stamps = NewStamps() } : null;

    /// <summary>The motion of `p`'s latest state, as the motion table it wears plays it, and how fast that carries and turns it.</summary>
    private void Plays(Phantom p)
    {
        if (p.State is not { } s)
            return;
        p.Motion = p.Body is { } b ? looks.Played(b.Look.MotionTable, s.Motion) : s.Motion;
        p.Strides = p.Body is { Look: var worn } ? looks.StridesOf(worn.MotionTable, worn.Scale, p.Motion.Stance) : Strides.Human;
    }

    /// <summary>
    /// The stand-in id of a phantom's character, and its name as it is shown; null while its world has
    /// brought all the new names it may, or once every id is given: it is tried again a little later. The
    /// name is its address, fit to show. An id given here is kept in memory alone, until a player tells,
    /// befriends or squelches the character.
    /// </summary>
    private (uint Id, string Name)? NameOf(double t, Phantom p)
    {
        if (t < p.NameAgainAt)
            return null;
        p.NameAgainAt = t + NameAgainSecs;
        if (DisplayName(p.Who) is not { } name)
            return null;
        if (store.StandIns.Get(p.Who) is null)
        {
            if (!newNames.TryGetValue(p.Who.World, out var b))
                newNames[p.Who.World] = b = new Bucket(NewPhantomNames, t);
            if (!b.Take(t))
            {
                if (t >= nameLogAt)
                {
                    nameLogAt = t + NameLogSecs;
                    log(LogLevel.Warn, $"{p.Who.World} brings more new names than this world takes in an hour; some of its players are not shown yet");
                }
                return null;
            }
        }
        if (StandIn(p.Who, keep: false) is not uint id)
            return null;
        p.NameAgainAt = double.NegativeInfinity;
        return (id, name);
    }

    /// <summary>`p` goes from `player`'s client; one nobody holds any more is no object.</summary>
    private void Hide(Phantom p, uint player, bool clientStays = true)
    {
        if (sights.TryGetValue(player, out var sight))
        {
            sight.Holds.Remove(p);
            sight.Resent.Remove(p);
            if (sight.Selected == p)
                sight.Selected = null;
        }
        if (p.Body is not { } b || b.Viewers.RemoveAll(v => v.Character == player) == 0)
            return;
        if (clientStays)
            SendTo(player, Deletes(b));
        if (b.Viewers.Count > 0)
            return;
        Undress(b);
        phantoms.Unname(b.Id);
        p.Body = null;
        Plays(p);
    }

    /// <summary>`p` goes from every client that holds it.</summary>
    private void HideAll(Phantom p)
    {
        foreach (var v in p.Body?.Viewers.ToList() ?? [])
            Hide(p, v.Character);
    }

    /// <summary>`p` goes from every client, and is forgotten.</summary>
    private void Forget(Phantom p)
    {
        HideAll(p);
        phantoms.Forget(p);
    }

    /// <summary>`player`'s client holds no phantom any more: each it held is deleted there, when it stays.</summary>
    private void StopSeeing(uint player, bool clientStays)
    {
        if (!sights.TryGetValue(player, out var sight))
            return;
        foreach (var p in sight.Holds.Keys.ToList())
            Hide(p, player, clientStays);
        sights.Remove(player);
    }

    /// <summary>
    /// `player`'s client asks to be sent `target` again, an object it lacks: when it is a phantom its client
    /// holds, or an item one holds, the phantom is created for it again where its character is by now, with
    /// what it holds, and true; but no sooner than <see cref="ResendEverySecs"/> after the last time, when
    /// nothing is sent (and true, all the same). A client that lacks it takes no delete first, which it would
    /// keep for when the phantom comes and so take it away again. On the world thread.
    /// </summary>
    public bool Resend(uint player, uint target)
    {
        lock (gate)
            return PhaseSafely("a client asked for a phantom again", false, () =>
            {
                var t = Now;
                if (ShownTo(player, target) is not { Body: { } b } p || FootingOf(t, p) is not { } footing)
                    return false;
                var sight = sights[player];
                if (sight.Resent.TryGetValue(p, out var last) && t - last < ResendEverySecs)
                    return true;
                sight.Resent[p] = t;
                var at = Aimed(t, p, footing).At;
                if (b.Viewers.Find(v => v.Character == player) is { } viewer)
                    (viewer.Apart, viewer.Unplayed) = (Apart(at, b.Reckoned(t)), false);
                SendTo(player, Creates(p, b, at));
                return true;
            });
    }

    /// <summary>
    /// `player` selected `target`: whether it is a phantom its client holds, or an item one holds. The
    /// phantom a player has selected never goes from its client to make room for another. On the world
    /// thread.
    /// </summary>
    public bool Selected(uint player, uint target)
    {
        lock (gate)
        {
            var p = ShownTo(player, target);
            if (sights.TryGetValue(player, out var sight))
                sight.Selected = p;
            return p is not null;
        }
    }

    // ---- what a client is sent ---------------------------------------------------------------------

    private void SendTo(uint player, Sent messages)
    {
        foreach (var (opcode, body) in messages)
            host.SendGameMessage(player, opcode, body);
    }

    /// <summary>`messages` to each client that holds `b`.</summary>
    private void SendAll(PhantomBody b, Sent messages)
    {
        if (messages.Count == 0)
            return;
        foreach (var v in b.Viewers)
            SendTo(v.Character, messages);
    }

    /// <summary>What brings a phantom to a client, standing at `at`: its create, and what it holds.</summary>
    /// <remarks>
    /// The client sets up each object it creates as a body that falls and has not yet met the ground,
    /// plays the create's motion on it as such a body plays any motion (falling), and only then takes the
    /// create's physics state; a body that falls plays its motion again on meeting the ground, and one
    /// that does not never does, so it would go on falling in place until its next motion. So one that
    /// falls, as any player does, needs nothing more: it meets the ground where it is put. After one that
    /// does not (it stands on ground too steep to walk) comes its motion.
    /// </remarks>
    private Sent Creates(Phantom p, PhantomBody b, PhasePlace at)
    {
        var o = new Sent
        {
            (PhantomOpcodes.Create, PhantomMessages.Create(b.Id, b.Name, b.Look, at, p.Motion, b.Stamps, Config.Phasing.RadarColor,
                Config.Phasing.Translucency, b.Falls, b.Held.Select(h => (h.Value.Id, h.Key)).ToList())),
        };
        foreach (var h in b.Held.Values)
            o.Add(HeldCreate(b, h, at));
        if (!b.Falls)
            o.Add((PhantomOpcodes.Motion, PhantomMessages.Motion(b.Id, p.Motion, [], b.Stamps)));
        return o;
    }

    /// <summary>An item `b` holds, created at `at`, where the phantom stands.</summary>
    private (uint Opcode, byte[] Body) HeldCreate(PhantomBody b, HeldShown h, PhasePlace at) =>
        (PhantomOpcodes.Create, PhantomMessages.HeldCreate(h.Id, b.Id, h.Item, at, h.Stamps, Config.Phasing.Translucency));

    /// <summary>What takes a phantom from a client: what it holds deleted, then itself.</summary>
    private static Sent Deletes(PhantomBody b)
    {
        var o = new Sent();
        foreach (var h in b.Held.Values)
            o.Add((PhantomOpcodes.Delete, PhantomMessages.Delete(h.Id, h.Stamps)));
        o.Add((PhantomOpcodes.Delete, PhantomMessages.Delete(b.Id, b.Stamps)));
        return o;
    }
}
