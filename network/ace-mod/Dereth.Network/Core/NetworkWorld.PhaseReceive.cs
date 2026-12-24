// What the hub hands of the characters of other worlds, and what the clients that hold their phantoms
// are sent for it (docs/network/03-world-behaviour.md section 11). A look, a state, held items and what
// a character shares are kept whether or not anybody sees its phantom; only the clients that hold it
// are sent anything, all of them the same. What another world says is brought within what a player can
// be before it is shown. All of it on the world thread.

using static Dereth.Network.PhantomMotion;
using GameMessages = System.Collections.Generic.List<(uint Opcode, byte[] Body)>;

namespace Dereth.Network;

public sealed partial class NetworkWorld
{
    /// <summary>
    /// A phantom is created afresh for the clients that hold it at most this often, in seconds: a look
    /// that asks for it waits; and one that faded from sight and is still there this long after is.
    /// </summary>
    public const double AfreshSecs = 5.0;

    /// <summary>The most times its own speed a character of another world is taken to go, turn or act at: past the best run a player has.</summary>
    public const double MostSpeed = 6.0;

    /// <summary>How far a phantom's local line is heard, in meters: as the world carries its own players' local speech.</summary>
    public const double HearingMeters = 96.0;

    /// <summary>
    /// How many times the hub's own pace states are taken at: so far over it that the two clocks never
    /// disagree, and no farther. One over it is dropped, and the next makes it good. Looks, details and
    /// held items never are.
    /// </summary>
    private const double StatesOver = 1.5;

    /// <summary>How many times their own pace the lines of another world, and of one character of it, are heard at.</summary>
    private const double SaysOver = 1.1;

    /// <summary>
    /// The heritages of Olthoi players, by the game's numbers, and the mark at the end of an Olthoi's name
    /// in what it says: the client takes it off, and shows the words to a player of its kind alone.
    /// </summary>
    private const uint OlthoiHeritage = 12, OlthoiAcidHeritage = 13;

    /// <inheritdoc cref="OlthoiHeritage"/>
    private const string OlthoiMark = "&";

    /// <summary>The effects that fade a body from sight for good, and the one that brings it back.</summary>
    private const uint FadesAway = 89, FadesOut = 116, FadedOut = 118, ComesBack = 117;

    /// <summary>The one-shot motion that fades a body from sight for good: entering a portal.</summary>
    private const uint EntersPortal = 0x1000_00A0;

    /// <summary>The states taken from the hub, at its pace.</summary>
    private Bucket? statesIn;

    /// <summary>The lines heard of each other world's characters.</summary>
    private readonly Dictionary<string, Bucket> worldSays = new(StringComparer.Ordinal);

    /// <summary>When something of a phantom is due next (<see cref="PhantomBody.DueAt"/>), at the latest.</summary>
    private double wakeAt = double.PositiveInfinity;

    private static Rate Times(Rate rate, double over) => new(rate.Burst * over, rate.PerSec * over);

    /// <summary>One of the phase messages from the hub.</summary>
    private void TakePhaseMessage(PhaseMessage m)
    {
        var t = Now;
        switch (m)
        {
            case PhaseWatched w:
                TakeWatched(t, w);
                break;
            case PhaseLooks l:
                foreach (var look in l.Looks)
                {
                    MakeRoom(t, look.Who);
                    if (Heard(t, look.Who) is { } p)
                        TakeLook(p, look.Appearance);
                }
                break;
            case PhaseStates s:
                statesIn ??= new Bucket(Times(limits.PhasePerWorld, StatesOver), t);
                if (statesIn.Take(t))
                    foreach (var state in s.States)
                        if (Heard(t, state.Who) is { } p)
                            TakeState(t, p, state);
                break;
            case PhaseDetailsMessage d:
                foreach (var details in d.Details)
                    if (Heard(t, details.Who) is { } p)
                        p.Details = details;
                break;
            case PhaseHeldMessage h:
                foreach (var held in h.Held)
                    if (Heard(t, held.Who) is { } p)
                        TakeHeld(t, p, held.Items);
                break;
            case PhaseGone g:
                foreach (var who in g.Who)
                    if (phantoms.Of(who) is { } p)
                        Forget(p);
                break;
            case PhaseSay y:
                HearLine(t, y);
                break;
        }
    }

    /// <summary>
    /// Room for the phantom of `who`, whose look has come: a character of another world, not one the
    /// operator blocks wholly, while the world has room for one more. The hub hands a character's look
    /// before anything else of it, and one with no look is shown to nobody, so nothing else makes room.
    /// </summary>
    private void MakeRoom(double t, Address who)
    {
        if (who.World == Config.Slug || who.IsChannel || store.Blocked.Contains(who.World) || phantoms.For(who) is not null || t < fullLogAt)
            return;
        fullLogAt = t + PhaseFullLogSecs;
        log(LogLevel.Warn, $"{Phantoms.Most} characters of other worlds stand where this world's players do, as many as it holds: others are not shown");
    }

    /// <summary>The phantom of `who`, of whom the hub has just said something, if the world holds it.</summary>
    private Phantom? Heard(double t, Address who)
    {
        if (phantoms.Of(who) is { } p)
        {
            p.Heard = t;
            return p;
        }
        return null;
    }

    // ---- how it looks ------------------------------------------------------------------------------

    /// <summary>
    /// A phantom's look: a new one is shown to each client that holds it, by its description alone when
    /// only its colors, textures or parts changed, else by creating it afresh, which is owed until it
    /// may be (<see cref="Wake"/>).
    /// </summary>
    private void TakeLook(Phantom p, Appearance look)
    {
        if (look.Equals(p.Look))
            return;
        p.Look = look;
        phantoms.Stands(p);
        if (p.Body is not { } b)
            return;
        var (now, had) = (looks.Shown(look), b.Look);
        b.LookOwed = now.Setup != had.Setup || now.MotionTable != had.MotionTable || now.SoundTable != had.SoundTable
            || now.EffectTable != had.EffectTable || now.Scale != had.Scale;
        if (b.LookOwed)
            wakeAt = Math.Min(wakeAt, p.DueAt);
        else if (!now.Equals(had))
        {
            b.Look = now;
            SendAll(b, [(PhantomOpcodes.ObjDesc, PhantomMessages.ObjDesc(b.Id, now, b.Stamps))]);
        }
    }

    /// <summary>A phantom is created again for everybody that holds it, as a new object in its look as it is now, where its character is by now.</summary>
    private void MakeAfresh(double t, Phantom p, PhantomBody b)
    {
        (b.LookOwed, b.FadedAt, b.MadeAt) = (false, null, t);
        if (FootingOf(t, p) is not { } footing)
        {
            HideAll(p);
            return;
        }
        var o = Deletes(b);
        Dress(p);
        b.Walk = null;
        b.Falls = p.Airborne || footing.Walkable;
        var at = Aimed(t, p, footing);
        p.Sent(at.At, t);
        foreach (var v in b.Viewers)
            (v.Apart, v.Unplayed) = (false, false);
        o.AddRange(Creates(p, b, at.At));
        SendAll(b, o);
    }

    // ---- what it holds -----------------------------------------------------------------------------

    /// <summary>Whether two held items are drawn as one object, created alike: the same setup, palette, scale, translucency and name.</summary>
    private static bool SameObject(PhaseHeldItem a, PhaseHeldItem b) =>
        a.Setup == b.Setup && a.Palette == b.Palette && a.Scale == b.Scale && a.Translucency == b.Translucency && a.Name == b.Name;

    /// <summary>Whether two held items of one object are colored and fitted alike.</summary>
    private static bool SameChanges(PhaseHeldItem a, PhaseHeldItem b) =>
        a.Subpalettes.SequenceEqual(b.Subpalettes) && a.Textures.SequenceEqual(b.Textures) && a.Parts.SequenceEqual(b.Parts);

    /// <summary>
    /// What a phantom holds now: each client that holds the phantom is shown the change, item by item, by
    /// the place it is held. An item put away is deleted; one taken up is created; one drawn as another
    /// object is deleted and created again under a new id; one held another way, or the same object with
    /// the same look at another place, goes with `Item_ParentEvent` (`0xF749`); one whose other changes
    /// changed with `Item_ObjDescEvent` (`0xF625`).
    /// </summary>
    private void TakeHeld(double t, Phantom p, IReadOnlyList<PhaseHeldItem> items)
    {
        if (p.Held.SequenceEqual(items))
            return;
        p.Held = items;
        if (p.Body is not { } b)
            return;
        var wanted = looks.Shown(items);
        // What it no longer holds as it did: put away, moved, or drawn as another object.
        var left = b.Held.Where(h => !wanted.Any(i => i.Location == h.Key && SameObject(h.Value.Item, i))).Select(h => h.Value).ToList();
        foreach (var h in left)
            b.Held.Remove(h.Item.Location);
        var changed = new GameMessages();
        var created = new GameMessages();
        foreach (var item in wanted)
        {
            var moved = false;
            if (!b.Held.TryGetValue(item.Location, out var h)
                && left.Find(l => SameObject(l.Item, item) && SameChanges(l.Item, item)) is { } from)
            {
                left.Remove(from);
                b.Held[item.Location] = h = from;
                moved = true;
            }
            if (h is null)
            {
                if (NewHeld(p, item) is not { } made)
                    continue;
                b.Held[item.Location] = made;
                if (p.Footing is { } stands)
                    created.Add(HeldCreate(b, made, stands.At));
                continue;
            }
            if (moved || h.Item.Placement != item.Placement)
                changed.Add((PhantomOpcodes.ParentEvent,
                    PhantomMessages.ParentEventOf(b.Id, h.Id, item.Location, item.Placement, b.Stamps, h.Stamps)));
            if (!SameChanges(h.Item, item))
                changed.Add((PhantomOpcodes.ObjDesc, PhantomMessages.HeldObjDesc(h.Id, item, h.Stamps)));
            h.Item = item;
        }
        var o = new GameMessages();
        foreach (var h in left)
        {
            o.Add((PhantomOpcodes.Delete, PhantomMessages.Delete(h.Id, h.Stamps)));
            phantoms.Unname(h.Id);
        }
        o.AddRange(changed);
        o.AddRange(created);
        SendAll(b, o);
    }

    // ---- where it is and how it moves --------------------------------------------------------------

    /// <summary>
    /// A state as this world takes it: nothing in it faster or louder than a player's is, whatever its
    /// world says; a motion at no speed is none, and one that stands on the ground has jumped nowhere.
    /// </summary>
    private static PhaseState AtTheDoor(PhaseState s)
    {
        static double? Within(double? v) => v is double x ? Math.Clamp(x, -MostSpeed, MostSpeed) : null;
        static (uint? Command, double? Speed) Moving(uint? command, double? speed) =>
            speed == 0 ? (null, null) : (command, Within(speed));
        static double? Strength(double? v) => v is double x ? Math.Clamp(x, 0, 1) : null;
        var m = s.Motion;
        var (forward, side, turn) = (Moving(m.Forward, m.ForwardSpeed), Moving(m.Side, m.SideSpeed), Moving(m.Turn, m.TurnSpeed));
        return s with
        {
            Motion = new PhaseMotion(m.Stance, forward.Command, forward.Speed, side.Command, side.Speed, turn.Command, turn.Speed),
            Actions = s.Actions.Where(a => a.Speed != 0).Select(a => a with { Speed = Within(a.Speed) }).ToList(),
            Effects = s.Effects.Select(e => e with { Intensity = Strength(e.Intensity) }).ToList(),
            Sounds = s.Sounds.Select(a => a with { Volume = Strength(a.Volume) }).ToList(),
            Jump = s.Grounded ? null : s.Jump,
        };
    }

    /// <summary>A phantom's state: kept, and shown to each client that holds the phantom.</summary>
    private void TakeState(double t, Phantom p, PhaseState began)
    {
        began = AtTheDoor(began);
        var state = began with { Actions = [], Effects = [], Sounds = [], Jump = null };
        var (was, moved, last) = (p.State, p.Motion, p.Footing);
        (p.State, p.StateAt, p.Footing, p.FootingKnown) = (state, t, null, false);
        Plays(p);
        var changed = was is null || p.Motion != moved;
        // Its new motion is shown as late as this state came.
        if (was is not null && changed)
            p.MotionLag = state.Age;
        if (state.Motion.Forward == PhaseWire.RunForward)
            p.RunRate = Math.Abs(state.Motion.ForwardSpeed ?? 1.0);
        // Should it stop now, its stop carries it on a little, wherever its place says it stopped.
        if (was is not null && Moves(moved))
            p.SettleUntil = t + SettleSecs;
        phantoms.Stands(p);
        if (p.Body is not { } b)
            return;
        if (FootingOf(t, p) is not { } at)
        {
            // It stands where this world shows it nowhere.
            HideAll(p);
            return;
        }
        // Moving on the ground, it is measured where its character is by now.
        var to = Aimed(t, p, at);
        var actions = began.Actions.Where(a => host.MotionTableHas(b.Look.MotionTable, a.Command)).ToList();
        var (left, landed) = (was is not { Grounded: false } && p.Airborne, was is { Grounded: false } && !p.Airborne);
        var o = new GameMessages();
        var falls = p.Airborne || at.Walkable;
        if (b.Falls != falls)
        {
            b.Falls = falls;
            o.Add((PhantomOpcodes.SetState, PhantomMessages.SetState(b.Id, falls, b.Stamps)));
        }
        if (began.Jump is { } v)
            TakeOff(t, p, b, at.At, v, actions, o);
        else if (p.Airborne)
            Fly(t, p, b, left, changed, actions, o);
        else if (landed)
            Land(t, p, b, at.At, actions, o);
        else
            GoTo(t, p, b, to.At, changed || actions.Count > 0, actions, last?.At, o);
        // A client plays a change of motion of an object that far off only once it comes nearer.
        if (o.Any(m => m.Opcode == PhantomOpcodes.Motion))
            NoteUnplayed(b, b.Reckoned(t));
        Play(t, b, actions, began, o);
        SendAll(b, o);
        if (!p.Airborne)
            Rejoin(t, p, b, to);
        wakeAt = Math.Min(wakeAt, p.DueAt);
    }

    /// <summary>
    /// What its world played on a phantom, through its own tables; and whether any of it, or a motion it
    /// began, fades it from its clients' sight, or brings it back.
    /// </summary>
    private static void Play(double t, PhantomBody b, List<PhaseAction> actions, PhaseState began, GameMessages o)
    {
        if (actions.Any(a => a.Command == EntersPortal))
            b.FadedAt = t;
        if (b.Look.EffectTable is not null)
            foreach (var e in began.Effects)
            {
                o.Add((PhantomOpcodes.PlayScript, PhantomMessages.PlayScript(b.Id, e)));
                b.FadedAt = e.Script switch { ComesBack => null, FadesAway or FadesOut or FadedOut => t, _ => b.FadedAt };
            }
        if (b.Look.SoundTable is not null)
            foreach (var s in began.Sounds)
                o.Add((PhantomOpcodes.Sound, PhantomMessages.Sound(b.Id, s)));
    }

    /// <summary>A phantom's motion, with the one-shot motions `actions`, those that waited in the air before them: it ends any walk.</summary>
    private static (uint Opcode, byte[] Body) MotionOf(Phantom p, PhantomBody b, IReadOnlyList<PhaseAction> actions)
    {
        var all = b.ActionsOwed.Count == 0 ? actions : b.ActionsOwed.Concat(actions).TakeLast(PhaseWire.MaxActions).ToList();
        var m = (PhantomOpcodes.Motion, PhantomMessages.Motion(b.Id, p.Motion, all, b.Stamps));
        b.ActionsOwed.Clear();
        b.MotionOwed = false;
        return m;
    }

    private static (uint Opcode, byte[] Body) PlaceOf(PhantomBody b, PhasePlace at, bool atOnce) =>
        (PhantomOpcodes.Position, PhantomMessages.Position(b.Id, at, b.Stamps, atOnce));

    private static (uint Opcode, byte[] Body) Flies(PhantomBody b, PhaseVelocity v) =>
        (PhantomOpcodes.Vector, PhantomMessages.Vector(b.Id, v, b.Stamps));

    /// <summary>
    /// A phantom leaves the ground from `at` at `v`: put there first when the clients have it more than
    /// <see cref="TakeOffNearMeters"/> from it (a slide would wait for its landing), then standing in its
    /// stance so that the client keeps the velocity it is given, then that velocity; the client flies it,
    /// and brings it down. Its own motion is owed from then on, and goes <see cref="AirMotionAfterSecs"/>
    /// later (<see cref="Wake"/>), with the one-shot motions it began as it left: the client holds it, and
    /// plays it the moment the phantom lands, so that one that runs as it jumps runs on as it lands.
    /// </summary>
    private static void TakeOff(double t, Phantom p, PhantomBody b, PhasePlace at, PhaseVelocity v, List<PhaseAction> actions, GameMessages o)
    {
        if (Across(b.Reckoned(t), at) > TakeOffNearMeters)
            o.Add(PlaceOf(b, at, atOnce: true));
        p.Sent(at, t);
        (b.Walk, b.Flight, b.TookOffAt, b.MotionOwed) = (null, (at, v), t, true);
        b.ActionsOwed.Clear();
        b.ActionsOwed.AddRange(actions);
        o.Add((PhantomOpcodes.Motion, PhantomMessages.Motion(b.Id, new PhaseMotion(p.Motion.Stance), [], b.Stamps)));
        o.Add(Flies(b, v));
    }

    /// <summary>
    /// A phantom is in the air: no place on the ground, but its motion as it changes, which the client
    /// plays once it lands. One that left the ground (`left`) with no jump stays where it is until it
    /// lands; a walk it was on ends with its landing. A change in the moment it took off is not sent (the
    /// client keeps the velocity only once it has left the ground): it goes with the motion it owes since
    /// (<see cref="Wake"/>), the actions it began with it.
    /// </summary>
    private static void Fly(double t, Phantom p, PhantomBody b, bool left, bool changed, List<PhaseAction> actions, GameMessages o)
    {
        if (left)
        {
            p.Anchor(b.Reckoned(t), t);
            b.Walk = null;
        }
        var owed = changed || actions.Count > 0 || b.MotionOwed;
        if (owed && t - b.TookOffAt < AirMotionAfterSecs)
        {
            b.MotionOwed = true;
            b.ActionsOwed.AddRange(actions);
            Keep(b.ActionsOwed, PhaseWire.MaxActions);
        }
        else if (owed)
            o.Add(MotionOf(p, b, actions));
    }

    /// <summary>
    /// A phantom lands at `at`: it takes its motion, and slides to its place from where its own flight
    /// brings it down. A client slides nothing in the air: it plays that motion and slides once it has
    /// landed. It is put there instead, with none of its velocity left, when that flight has longer to go
    /// than <see cref="LandsLateSecs"/>, or never comes to that height (its character met something this
    /// world does not have in its way, or that a body everything passes through goes through), and when
    /// its place is farther than a walk from where it comes down, or, for one that fell with no jump,
    /// higher or lower than a body walks. Its next places, while it comes to a stop, slide.
    /// </summary>
    private static void Land(double t, Phantom p, PhantomBody b, PhasePlace at, List<PhaseAction> actions, GameMessages o)
    {
        bool Near(PhasePlace down) => Across(down, at) <= WalkRange(at);
        var slides = b.Flight is var (from, v)
            ? FlightSecs(v.Z, from.Z - at.Z) is double secs && b.TookOffAt + secs - t <= LandsLateSecs && Near(MovedBy(from, (v.X * secs, v.Y * secs)))
            : InStep(b.At, at) && Near(b.At);
        if (!slides)
            o.Add(Flies(b, default));
        o.Add(MotionOf(p, b, actions));
        o.Add(PlaceOf(b, at, atOnce: !slides));
        (b.Flight, b.Walk) = (null, null);
        p.SettleUntil = t + SettleSecs;
        p.Sent(at, t);
    }

    /// <summary>
    /// A phantom on the ground comes to stand at `at` (<see cref="StepTo"/>), having been put at `last`
    /// by the state before: `goes` when its motion changed or it began the one-shot motions `actions`. A
    /// walk under way that this place is not the end of is ended first, by its motion, unless a new walk
    /// takes its place (any movement cancels a move-to). One on its way that its motion carries another way
    /// than its character's by now, and does not turn, slides to its place, facing its way.
    /// </summary>
    private static void GoTo(double t, Phantom p, PhantomBody b, PhasePlace at, bool goes, List<PhaseAction> actions, PhasePlace? last, GameMessages o)
    {
        if (b.Walk is { } walk && !goes && Distance(walk.To, at) <= WalkArriveMeters)
        {
            // Where it walks to already: it ends facing the newest way.
            b.Walk = (walk.To with { Heading = at.Heading }, walk.EndsAt);
            return;
        }
        var walked = b.Walk is not null;
        b.Walk = null;
        var (reckoned, onLeash, facing) = (b.Reckoned(t), b.OnLeash(t), p.State!.Place.Heading);
        // On ground too steep to walk, its motion carries it nowhere, nor would a walk: each place
        // slides it.
        var going = p.Goes ? Going.Moving : goes || p.Unwalkable || t < p.SettleUntil ? Going.Settling : Going.Standing;
        // The way the clients carry it: along its turn's arc while a turn turns it there.
        var way = b.Way.Spin != 0 ? b.WayNow(t) : p.CourseFacing(facing) with { Spin = 0 };
        var (how, runRate) = StepTo(last ?? b.At, reckoned, at, onLeash, going, way, t - b.SentAt, p.RunRate);
        // Its motion carries it on the way they have it facing, which only a turn of its motion turns.
        if (how == Step.Stay && going == Going.Moving && !Turns(p.Motion) && Turned(reckoned.Heading, facing) > TurnDegrees)
            how = Step.Slide;
        if (walked && how != Step.Walk)
        {
            o.Add(MotionOf(p, b, actions));
            goes = false;
        }
        switch (how)
        {
            case Step.Stay:
                // Carried on, at the height of its place: the client keeps it on the ground.
                p.Anchor(reckoned with { Z = at.Z }, t);
                break;
            case Step.Slide or Step.Place:
                p.Sent(at, t);
                o.Add(PlaceOf(b, at, atOnce: how == Step.Place));
                break;
            case Step.Walk:
                var gap = Across(reckoned, at);
                // Its clients carry it the whole way only from a position near enough.
                var reaches = onLeash + gap <= Leash(at);
                if (!reaches && OnMap(reckoned) is { } here)
                    o.Add(PlaceOf(b, here, atOnce: false));
                p.Sent(at, t);
                b.Carried = reaches ? onLeash + gap : gap;
                var speed = Math.Max(MinWalkMps, runRate is double r ? p.Strides.Run * r : p.Strides.Walk);
                b.Walk = (at, t + WalkTurnSecs + gap / speed + WalkSpareSecs);
                o.Add((PhantomOpcodes.Motion, PhantomMessages.MoveTo(b.Id, p.Motion.Stance, at, runRate, p.RunRate, b.Stamps, WalkArriveMeters,
                    gap + WalkFailMeters)));
                break;
        }
        if (goes)
            o.Add(MotionOf(p, b, actions));
    }

    // ---- clients that have it elsewhere than the others ---------------------------------------------

    /// <summary>Whether two places a client may have a phantom at differ, across the ground or in its heading.</summary>
    private static bool Apart(PhasePlace a, PhasePlace b) => Across(a, b) > StayMeters || Turned(a.Heading, b.Heading) > TurnDegrees;

    /// <summary>Whether a player standing at `body` has a phantom at `at` farther off than its client moves anything, or within a slide of that.</summary>
    private static bool OutOfReach(PhasePlace body, PhasePlace at) => Distance(body, at) > ActiveRangeMeters - SlideMeters;

    /// <summary>The clients that have the phantom of `b` that far off, at `there`, were sent a change of its motion: they play it only once it comes nearer.</summary>
    private void NoteUnplayed(PhantomBody b, PhasePlace there)
    {
        foreach (var v in b.Viewers)
            if (host.PlaceOf(v.Character) is { } body && OutOfReach(body, there))
                v.Unplayed = true;
    }

    /// <summary>
    /// Each client that has a phantom elsewhere than the others (<see cref="Viewer.Apart"/>), or a moving
    /// one farther from its player than the client moves anything (<see cref="ActiveRangeMeters"/>), by its
    /// new place `to` or by where the clients have it, is sent `to`: from that far off its client puts it
    /// there, and it moves on by its motion from there once it is near enough. None is when every client was
    /// sent a place for it just now. But a client that `to` brings near enough, which has a change of its
    /// motion still to play, has it created there again instead (<see cref="Renew"/>).
    /// </summary>
    private void Rejoin(double t, Phantom p, PhantomBody b, Footing to)
    {
        var sentNow = b.SentAt == t;
        var reckoned = b.Reckoned(t);
        (uint Opcode, byte[] Body)? place = null;
        foreach (var v in b.Viewers)
        {
            if (host.PlaceOf(v.Character) is not { } body)
                continue;
            var far = p.Goes && OutOfReach(body, to.At);
            var apart = v.Apart || p.Goes && OutOfReach(body, reckoned);
            v.Apart = far || apart && !sentNow && Apart(to.At, reckoned);
            if (!far)
            {
                // A client that has it near plays its motion as it comes.
                var unplayed = v.Unplayed;
                v.Unplayed = false;
                if (apart && unplayed && p.Goes && Renew(p, b, v.Character, to))
                    continue;
            }
            if (sentNow || !far && !apart)
                continue;
            place ??= PlaceOf(b, to.At, atOnce: false);
            host.SendGameMessage(v.Character, place.Value.Opcode, place.Value.Body);
        }
    }

    /// <summary>
    /// A phantom deleted from `viewer`'s client and created there again at `at`, with what it holds; false
    /// when its player has it selected, which a delete would undo, and nothing is sent. A client plays a
    /// change of motion it was sent for an object too far off to move only once the object comes near, the
    /// whole of it, all but standing still while it does: a phantom that starts to run far off and runs in
    /// would come in that much late. A create starts it in its motion at once, with nothing of the change
    /// left to play.
    /// </summary>
    private bool Renew(Phantom p, PhantomBody b, uint viewer, Footing at)
    {
        if (sights.GetValueOrDefault(viewer)?.Selected == p)
            return false;
        var o = Deletes(b);
        o.AddRange(Creates(p, b, at.At));
        SendTo(viewer, o);
        return true;
    }

    // ---- in time -----------------------------------------------------------------------------------

    /// <summary>
    /// What is due by `t`: the motion a phantom in the air owes since it left the ground; a walk whose time
    /// is up with no other motion since is ended, wherever it got to, by the phantom's motion and a slide to
    /// its place, facing its way; and a phantom that faded and is still there, or whose shape changed, is
    /// created afresh.
    /// </summary>
    private void Wake(double t)
    {
        if (t < wakeAt)
            return;
        wakeAt = double.PositiveInfinity;
        foreach (var p in phantoms.All.Where(p => t >= p.DueAt).ToList())
        {
            var b = p.Body!;
            if (p.Airborne && b.MotionOwed)
                SendAll(b, [MotionOf(p, b, [])]);
            else if (t >= b.AfreshAt)
                MakeAfresh(t, p, b);
            else if (b.Walk is { } walk)
            {
                b.Walk = null;
                p.Sent(walk.To, t);
                SendAll(b, [MotionOf(p, b, []), PlaceOf(b, walk.To, atOnce: false)]);
            }
        }
        foreach (var p in phantoms.All)
            wakeAt = Math.Min(wakeAt, p.DueAt);
    }

    // ---- what it says ------------------------------------------------------------------------------

    /// <summary>
    /// A line a character of another world said where it stands: each player whose client holds its phantom
    /// and who does not squelch it, within local hearing of it (<see cref="HearingMeters"/>; in a dungeon,
    /// its block), hears it from the phantom, after the text rules. A character, and a world, that say
    /// more than their pace are not heard for it. What an Olthoi player says aloud or as an emote carries
    /// the mark of its kind, as in ACE's own lines.
    /// </summary>
    private void HearLine(double t, PhaseSay y)
    {
        if (phantoms.Of(y.Who) is not { Body: { } b } p || Blocked(y.Who))
            return;
        p.Heard = t;
        var line = TextRules.SanitizeLine(y.Text);
        if (line.Length == 0)
            return;
        p.Says ??= new Bucket(Times(PhaseWire.SaysPerCharacter, SaysOver), t);
        if (!worldSays.TryGetValue(y.Who.World, out var world))
            worldSays[y.Who.World] = world = new Bucket(Times(PhaseWire.SaysPerWorld, SaysOver), t);
        if (!p.Says.Has(t) || !world.Take(t))
            return;
        p.Says.Take(t);
        var name = p.Details?.Heritage is OlthoiHeritage or OlthoiAcidHeritage && y.How != PhaseSpeech.SoulEmote ? b.Name + OlthoiMark : b.Name;
        var there = b.Reckoned(t);
        var dungeon = !host.SeesOutdoors(there.Cell);
        foreach (var v in b.Viewers)
            // One squelched a moment ago is still held until its player's next turn, and says nothing more.
            if (!Squelches(v.Character, y.Who) && host.PlaceOf(v.Character) is { } here && Distance(here, there) <= HearingMeters
                && (!dungeon || here.Block == there.Block))
                host.ShowLocalLine(v.Character, y.How, name, b.Id, line);
    }
}
