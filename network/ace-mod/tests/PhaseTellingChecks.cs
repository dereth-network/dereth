// Phasing on the world half: whom other worlds are told of, and from where
// (docs/network/03-world-behaviour.md section 11, "What a world says of its own characters"). A
// player is told once before other worlds may see it; one that its own world shows nobody (cloaked,
// hidden, between places, appearing offline) is seen in no other, says nothing there, and still sees
// theirs; its client's word of where it stands is taken only where it can be; it stands on the ground
// or is in the air as its client says; put somewhere, it is gone at once and told of anew where it
// arrives; on its way, its place goes every second, and at once when it is not where its last state has
// it; running against something, it is told of as standing; and all of it goes again every minute, each
// character's at a moment of its own. And what waits for the link: the order it goes in, the paces, and
// what a waiting state hands on; and whose turn it is in each pass of the world.

using System.Text;

namespace Dereth.Network.Harness;

internal static partial class PhaseChecks
{
    // ---- what waits for the link --------------------------------------------------------------------

    private static readonly Rate HubPace = PhaseWire.Pace;

    private static Address Who(int n) => A($"Ann {Letters(n)}@alpha");

    private static string LookOf(int n) => PhaseWire.LookJson(new PhaseLook(Who(n), FakeHost.Human));

    private static PhaseState StateOf(int n, double x, bool grounded = true) =>
        State(Who(n).ToString(), x, 2, z: 60) with { Grounded = grounded };

    /// <summary>What goes of `o` at `t`.</summary>
    private static List<PhaseMessage> Goes(PhaseOutbox o, double t, Rate? rate = null)
    {
        var frames = new List<string>();
        o.Take(t, rate ?? HubPace, long.MaxValue, frames);
        return frames.Select(f => PhaseWire.Read(f)).Select(r => r is { Status: ReadStatus.Ok, Why: "" } ? r.Message!
            : throw new InvalidOperationException("a frame the hub would not take whole")).ToList();
    }

    private static List<PhaseState> StatesOf(IEnumerable<PhaseMessage> sent) => sent.OfType<PhaseStates>().SelectMany(s => s.States).ToList();

    private static void Waiting(Checks c)
    {
        // What has waited longest goes first, and everyone's goes.
        var o = new PhaseOutbox();
        for (var i = 0; i < 200; i++)
        {
            o.State(1, StateOf(1, i % 100), 0);
            Goes(o, 0);
        }
        for (var n = 1; n <= 600; n++)
            o.State((uint)n, StateOf(n, 10), 0);
        for (var n = 1; n <= 300; n++)
            o.State((uint)n, StateOf(n, 20), 0.1);
        c.Check(S, Goes(o, 0.01).Count == 0, "the pace of the states spent, none goes");
        var order = new List<PhaseState>();
        for (var pass = 1; pass <= 200; pass++)
            order.AddRange(StatesOf(Goes(o, pass * 0.05)));
        c.Check(S, order.Select(s => s.Who.Key).SequenceEqual(Enumerable.Range(1, 600).Select(n => Who(n).Key)),
            "then the one that has waited longest first, each character's once, however often one changes");
        c.Check(S, order.Take(300).All(s => s.Place.X == 20) && order.Skip(300).All(s => s.Place.X == 10), "and its latest");

        // What a waiting state began goes with the one that takes its place.
        o = new PhaseOutbox();
        o.State(1, StateOf(1, 5) with { Actions = [new PhaseAction(Wave)] }, 5.0);
        o.State(1, StateOf(1, 6) with { Actions = [new PhaseAction(Bow)] }, 5.2);
        c.Check(S, StatesOf(Goes(o, 5.5)) is [{ Place.X: 6, Age: 0.3 } both] && both.Actions.Select(a => a.Command).SequenceEqual([Wave, Bow]),
            "what a character began while its state waited goes with its latest, whose place is as old as it is by then");
        o.State(1, StateOf(1, 5, false) with { Jump = new PhaseVelocity(4, 0, 6) }, 10.0);
        o.State(1, StateOf(1, 7, false), 10.4);
        c.Check(S, StatesOf(Goes(o, 10.5)) is [{ Grounded: false, Jump: { X: 4, Z: 6 }, Place.X: 5, Age: 0.5 }],
            "a jump handed on while it is still in the air goes from where it left the ground, as old as that is");
        o.State(1, StateOf(1, 5, false) with { Jump = new PhaseVelocity(4, 0, 6) }, 20.0);
        o.State(1, StateOf(1, 9), 21.4);
        c.Check(S, StatesOf(Goes(o, 21.5)) is [{ Grounded: true, Jump: null, Place.X: 9 }], "one that landed again before it went goes as its landing alone");

        // The look first; and nothing of one that is gone, but that it is.
        o = new PhaseOutbox();
        o.State(1, StateOf(1, 1), 0);
        o.Details(1, PhaseWire.DetailsJson(new PhaseDetails(Who(1), 126)));
        o.Held(1, PhaseWire.HeldJson(new PhaseHeld(Who(1), [Staff])));
        o.Look(1, LookOf(1));
        c.Check(S, Goes(o, 0) is [PhaseLooks, PhaseHeldMessage, PhaseDetailsMessage, PhaseStates],
            "of a character its look goes first, then what it holds and its details, then its state");
        o.Look(2, LookOf(2));
        o.State(2, StateOf(2, 1), 0);
        o.Goes(2, Who(2));
        c.Check(S, Goes(o, 0.1) is [PhaseGone { Who: [var gone] }] && gone.Same(Who(2)), "of one gone before anything of it went, only that it is gone");
        o.Goes(3, Who(3));
        o.Look(3, LookOf(3));
        o.State(3, StateOf(3, 1), 0.2);
        c.Check(S, Goes(o, 0.2) is [PhaseGone, PhaseLooks, PhaseStates], "one back before that went is said gone first, so that it is seen to come anew");
        o.Goes(4, Who(4));
        for (var i = 0; i < 60; i++)
            o.Says(new PhaseSay(Who(5), PhaseSpeech.Say, i.ToString()), 0);
        c.Check(S, Goes(o, 0.3) is { Count: 37 } lines && lines.Take(36).All(m => m is PhaseSay) && lines[36] is PhaseGone
            && ((PhaseSay)lines[0]).Text == "10",
            "the lines go before everything, a world's at once and the latest fifty of those that wait; those gone wait for no pace");

        // One pace for looks, what they hold and details; another for states; nothing of one whose look waits.
        o = new PhaseOutbox();
        var one = new Rate(1, 1);
        for (var i = 0; i < 180; i++)
        {
            o.Held(1, PhaseWire.HeldJson(new PhaseHeld(Who(1), [])));
            Goes(o, 0, one);
        }
        o.Look(2, LookOf(2));
        o.State(2, StateOf(2, 1), 0);
        o.State(3, StateOf(3, 1), 0);
        c.Check(S, Goes(o, 0, one) is [PhaseStates { States: [var third] }] && third.Who.Same(Who(3)),
            "past the hundred and eighty at once a look waits, and with it its character's state, but nobody else's");
        c.Check(S, Goes(o, 1.2, one) is [PhaseLooks, PhaseStates { States: [var second] }] && second.Who.Same(Who(2)), "until its look went");

        // Nothing out of its bounds is ever sent, and it keeps nothing else back.
        o = new PhaseOutbox();
        o.State(1, StateOf(1, 20_000), 0);
        o.State(2, StateOf(2, double.NaN), 0);
        o.State(3, StateOf(3, 1), 0);
        c.Check(S, StatesOf(Goes(o, 0)) is [var fit] && fit.Who.Same(Who(3)), "a state out of the link's bounds goes nowhere, and keeps no other back");
        o.Look(4, LookOf(4));
        o.Says(new PhaseSay(Who(4), PhaseSpeech.Say, "hello"), 0);
        o.Clear();
        c.Check(S, Goes(o, 0).Count == 0, "once the link went, nothing waits");
    }

    /// <summary>Whose turn it is in each pass of the world.</summary>
    private static void TurnsTaken(Checks c)
    {
        var turns = new PhaseTurns(0.25);
        var online = Enumerable.Range(1, 100).Select(i => (uint)i).ToList();
        c.Check(S, turns.Take(0, () => online).Count == 0, "no time passed, no turn is taken");
        var had = new Dictionary<uint, int>();
        var most = 0;
        for (var pass = 1; pass <= 1000; pass++)
        {
            var now = turns.Take(pass * 0.01, () => online);
            most = Math.Max(most, now.Count);
            foreach (var p in now)
                had[p] = had.GetValueOrDefault(p) + 1;
        }
        c.Check(S, had.Count == 100 && had.Values.All(n => n is >= 38 and <= 41) && most <= 5,
            $"a hundred players in ten seconds of hundredths have a turn every quarter second, a few in each pass ({had.Values.Min()} to {had.Values.Max()} turns, at most {most} a pass)");
        c.Check(S, turns.Take(30, () => online).Concat(turns.Take(30.25, () => online)).Distinct().Count() == 100, "a pass that comes late takes no player's turn twice");
        online.Remove(7);
        online.Add(500);
        var after = Enumerable.Range(1, 60).SelectMany(i => turns.Take(31 + i * 0.01, () => online)).ToHashSet();
        c.Check(S, after.Contains(500), "one that comes during a round has its turn in the next");
        c.Check(S, new PhaseTurns(0.25).Take(1, () => []).Count == 0, "nobody online, no turns");
    }

    // ---- told once ------------------------------------------------------------------------------------

    /// <summary>A character on the network whose player was never told that its world phases.</summary>
    private const string NeverTold = """{"characters":{"1342177281":{"settings":{"on":true},"friends":{},"squelched":{},"squelched_worlds":[]}}}""";

    /// <summary>The world `alpha` run again from `store`, with Ann in it, welcomed, its block watched.</summary>
    private static (TestWorld W, MemoryLink Link, Clock Clock) Again(string store, PhaseConfig? config = null, Action<TestWorld>? before = null)
    {
        var clock = new Clock();
        var w = TestWorld.Make("alpha", new MemoryLink(), () => clock.Now, store: NetworkStore.FromJson(store), phasing: config ?? PhaseConfig.Default);
        var link = (MemoryLink)w.Link;
        w.Host.Add(Ann, "Ann");
        before?.Invoke(w);
        w.World.OnLogin(Ann);
        w.World.EnteredWorld(Ann);
        link.Up(1);
        w.Pump();
        link.Frame(1, new Welcome(Wire.Protocol, "alpha", "hub test", [new WorldInfo("bravo", "Bravo", true)], [Wire.GlobalRoom], Limits.Default));
        Hub(link, new PhaseWatched([0xA9B4]));
        w.Pump();
        return (w, link, clock);
    }

    private static int Told(TestWorld w) => w.Host.To(Ann).Count(s => s is { Kind: "system" } && s.Text == NetworkWorld.PhasedOnLine);

    private static void ToldOnce(Checks c)
    {
        var (w, link, clock) = Again(NeverTold, before: t => t.Host.Characters[Ann].BetweenPlaces = true);
        Step(w, clock);
        c.Check(S, Told(w) == 0 && link.SentPhase().All(m => m is PhaseView { Blocks.Count: 0 }),
            "a player on the network before its world phased: on its way in, it is told nothing yet, and neither sees nor is seen");
        w.Host.Characters[Ann].BetweenPlaces = false;
        Step(w, clock);
        c.Check(S, Told(w) == 1 && link.SentPhase().OfType<PhaseLooks>().Count() == 1, "in the world, it is told once, before anything of it goes to the hub");
        Step(w, clock, 30);
        var kept = w.World.StoreJson();
        var (w2, _, clock2) = Again(kept);
        Step(w2, clock2);
        c.Check(S, Told(w) == 1 && Told(w2) == 0, "and never again, after a restart neither");

        var (w3, link3, clock3) = Again(NeverTold, before: t => t.Host.Characters[Ann].BetweenPlaces = true);
        w3.World.Dn(Ann, ["phase", "off"]);
        w3.Host.Characters[Ann].BetweenPlaces = false;
        Step(w3, clock3);
        c.Check(S, Told(w3) == 0 && link3.SentPhase().All(m => m is not PhaseLooks), "one that turned phasing off first is told nothing of it, and seen nowhere");
        w3.World.Dn(Ann, ["phase", "on"]);
        Step(w3, clock3);
        c.Check(S, Told(w3) == 0 && link3.SentPhase().OfType<PhaseLooks>().Count() == 1, "the command's own answer tells it as much when it turns it on");
        var (w4, _, clock4) = Again(NeverTold, PhaseConfig.Off);
        Step(w4, clock4);
        c.Check(S, Told(w4) == 0 && !w4.World.StoreJson().Contains("phase_told", StringComparison.Ordinal), "and on a world that does not phase, nobody is");
    }

    // ---- one its own world shows nobody ---------------------------------------------------------------

    private static void NotSeen(Checks c)
    {
        foreach (var (what, set) in new (string, Action<FakeCharacter, bool>)[]
                 {
                     ("cloaked or hidden", (x, on) => x.Unseen = on),
                     ("appearing offline", (x, on) => x.AppearOffline = on),
                     ("between places", (x, on) => x.BetweenPlaces = on),
                 })
        {
            var (w, link, clock) = World();
            Hub(link, new PhaseWatched([0xA9B4]) { Worlds = ["bravo"] });
            Hand(link, "Bob@bravo", 80, 10);
            Step(w, clock);
            var ann = w.Host.Characters[Ann];
            var (mark, game) = (link.Sent.Count, w.Host.Game.Count);
            set(ann, true);
            Step(w, clock);
            c.Check(S, link.SentPhase(mark) is [PhaseGone { Who: [var gone] }] && gone.ToString() == "Ann@alpha", $"{what}: gone from every other world within a quarter second");
            mark = link.Sent.Count;
            Shows(w, Ann, Running, new PhaseAction(Wave));
            w.World.EffectPlayed(Ann, new PhaseEffect(138));
            w.World.Jumped(Ann, new PhaseVelocity(0, 0, 5));
            w.World.LookChanged(Ann);
            w.World.LocalSaid(Ann, PhaseSpeech.Say, "psst");
            Step(w, clock, 11);
            c.Check(S, link.SentPhase(mark).All(m => m is PhaseView) && w.World.Admin(["phase"]).Contains(" 0 players ", StringComparison.Ordinal),
                $"{what}: nothing it does, plays or says goes");
            c.Check(S, Deletes(w, Ann, game).Count == 0 && w.World.PhantomsShownTo(Ann).Count == 1, $"{what}: it still sees the players of other worlds");
            set(ann, false);
            Shows(w, Ann, PhaseMotion.Standing);
            Step(w, clock);
            c.Check(S, link.SentPhase(mark).Where(m => m is not PhaseView).ToList() is [PhaseLooks, PhaseDetailsMessage, PhaseStates { States: [{ Actions.Count: 0, Effects.Count: 0, Jump: null }] }],
                $"{what} no more: told of anew, with nothing it did meanwhile");
        }
    }

    // ---- a place its client claims ---------------------------------------------------------------------

    private static void Claims(Checks c)
    {
        var (w, link, clock) = World();
        Hub(link, new PhaseWatched([0xA9B4]));
        Step(w, clock);
        var ann = w.Host.Characters[Ann];
        var at = ann.Place!.Value;
        PhaseState? Next()
        {
            var mark = link.Sent.Count;
            Shows(w, Ann, ann.Motion == Running ? PhaseMotion.Standing : Running);
            Step(w, clock, 0.3);
            return StatesSince(link, mark).LastOrDefault();
        }
        ann.Reported = at with { X = at.X + 19 };
        c.Check(S, Next()?.Place.X == at.X + 19, "a place its client gives nineteen meters from where the world has it is where it stands");
        ann.Reported = at with { X = at.X + 21 };
        c.Check(S, Next()?.Place.X == at.X, "one twenty-one meters off is not taken: it stands where the world has it");
        ann.Reported = at with { Z = at.Z + 500 };
        c.Check(S, Next()?.Place.Z == at.Z, "nor one far over it");
        ann.Reported = at with { Cell = 0xA9B4_0000 };
        c.Check(S, Next()?.Place == at, "nor one in no cell the game numbers");
        ann.Reported = null;

        Step(w, clock, 1);
        var mark = link.Sent.Count;
        w.World.TookOff(Ann, at with { X = at.X + 60 });
        w.World.Jumped(Ann, new PhaseVelocity(0, 0, 4.9));
        Step(w, clock, 0.01);
        c.Check(S, StatesSince(link, mark) is [{ Jump: not null } jump] && jump.Place.X == at.X, "a jump goes from where the world has it when its client claims a place far off");
        mark = link.Sent.Count;
        w.World.Reported(Ann, at with { X = at.X + 60 }, stands: true);
        Step(w, clock, 0.3);
        c.Check(S, StatesSince(link, mark).All(s => !s.Grounded), "and it lands at none it claims there");
        w.World.Reported(Ann, at with { X = at.X + 1 }, stands: true);
        Step(w, clock, 0.3);
        c.Check(S, StatesSince(link, mark)[^1] is { Grounded: true } down && down.Place.X == at.X + 1, "but where it can be");
    }

    // ---- on the ground, or in the air ------------------------------------------------------------------------

    private static void OnTheGround(Checks c)
    {
        // The world's own body of one that has just come in has no ground under it yet.
        var (w, link, clock) = World(before: t => t.Host.Characters[Ann].OnGround = false);
        List<PhaseState> After(Action what, double secs = 0.01)
        {
            var mark = link.Sent.Count;
            what();
            Step(w, clock, secs);
            return StatesSince(link, mark);
        }
        var ann = w.Host.Characters[Ann];
        var at = ann.Place!.Value;
        c.Check(S, After(() => Hub(link, new PhaseWatched([0xA9B4])), 0.3) is [{ Grounded: true }],
            "one that has just come in, its client having said nothing yet, stands, though the world has no ground under its body");
        Step(w, clock, 1);

        // Beside a ledge: the world keeps a body on the ground there while its client falls.
        ann.OnGround = true;
        c.Check(S, After(() => w.World.Reported(Ann, at, stands: false)) is [{ Grounded: false, Jump: null }],
            "its client says it has no ground under it: told of at once as in the air, though the world has its body on the ground");
        Step(w, clock, 1);
        c.Check(S, After(() => w.World.Reported(Ann, at, stands: false)).Count == 0, "and as long as it says no other, nothing new");
        ann.OnGround = false;
        c.Check(S, After(() => w.World.Reported(Ann, at, stands: true)) is [{ Grounded: true }], "and on the ground again at once when its client says so");
        Step(w, clock, 1);
        c.Check(S, After(() => w.World.Reported(Ann, at, stands: true)).Count == 0, "the same said again, nothing");

        // Put somewhere as it falls: its client has said nothing there yet.
        After(() => w.World.Reported(Ann, at, stands: false));
        Step(w, clock, 1);
        var put = link.Sent.Count;
        w.World.WasPut(Ann);
        (ann.Place, ann.TeleportStamp) = (at with { X = 140 }, 2);
        Step(w, clock);
        c.Check(S, link.SentPhase(put) is [PhaseGone, PhaseLooks, .., PhaseStates { States: [{ Grounded: true, Place.X: 140 }] }],
            "put somewhere as it falls: gone, and told of anew standing where it arrived");
        ann.Place = at;
        w.World.WasPut(Ann);
        ann.TeleportStamp = 3;
        Step(w, clock);
        Step(w, clock, 1);

        // It lands where its client last says it stands before that goes: here within a fifth of a second of its jump.
        c.Check(S, After(() => w.World.Jumped(Ann, new PhaseVelocity(4, 0, 4.9))) is [{ Grounded: false, Jump: not null }], "it jumps");
        c.Check(S, After(() => w.World.Reported(Ann, at with { X = at.X + 0.2 }, stands: true), 0.05).Count == 0
            && After(() => w.World.Reported(Ann, at with { X = at.X + 1.2 }, stands: true), 0.05).Count == 0
            && After(() => { }, 0.12) is [{ Grounded: true, Place: var down }] && down.X == at.X + 1.2,
            "and lands where its client last said it stands before its landing goes, not where it first did");
        Step(w, clock, 1);

        // A leap of a second whose client goes on saying that it is in the air.
        ann.OnGround = true;
        After(() => w.World.Jumped(Ann, new PhaseVelocity(4, 0, 4.9)));
        c.Check(S, After(() => w.World.Reported(Ann, at with { X = at.X + 2 }, stands: false), 1.3).Count == 0, "in the air for as long as a leap takes it");
        c.Check(S, After(() => { }, 0.3) is [{ Grounded: true, Place: var over }] && Math.Abs(over.X - (at.X + 4)) < 1e-9, "landed when its leap must be over");
        c.Check(S, After(() => { }, 1).All(s => s.Grounded) && After(() => { }, 1).Count == 0, "and on the ground from then on");
        c.Check(S, After(() => w.World.Reported(Ann, at, stands: false)) is [{ Grounded: false, Jump: null }], "until its client says again that it has none under it");
        w.World.Reported(Ann, at, stands: true);

        // Nobody watches where it jumps.
        void Nobody() => Hub(link, new PhaseWatched([]));
        List<PhaseState> Watched() => After(() => Hub(link, new PhaseWatched([0xA9B4])), 0.3);
        void Leaps() => w.World.Jumped(Ann, new PhaseVelocity(4, 0, 4.9));
        ann.OnGround = false;
        After(Nobody, 1);
        After(Leaps, 0.3);
        c.Check(S, Watched() is [{ Grounded: false, Jump: null }], "another world comes to watch where it jumped a moment ago: told of as in the air");
        c.Check(S, After(() => w.World.Reported(Ann, at with { X = at.X + 3 }, stands: true), 0.3) is [{ Grounded: true, Place.X: var there }] && there == at.X + 3, "and as landed when it lands");
        After(Nobody, 1);
        After(Leaps, 0.3);
        After(() => w.World.Reported(Ann, at with { X = at.X + 3 }, stands: true), 0.3);
        c.Check(S, Watched() is [{ Grounded: true }], "one that landed before, as on the ground");
        After(Nobody, 1);
        After(Leaps, 0.3);
        After(() => w.World.Reported(Ann, at with { X = at.X + 3 }, stands: false), 60);
        ann.Place = at with { X = at.X + 7 };
        c.Check(S, Watched() is [{ Grounded: true, Place.X: var since }] && since == at.X + 7, "and so is one whose client never said it did, once its leap is long over: where it is by then");
        ann.Place = at;
        // Told of as it leaps, and landed as nobody watches any more.
        After(Leaps, 0.3);
        After(() => w.World.Reported(Ann, at with { X = at.X + 5 }, stands: true), 0);
        After(Nobody, 1);
        ann.Place = at with { X = at.X + 9 };
        c.Check(S, Watched() is [{ Grounded: true, Place.X: var now }] && now == at.X + 9, "it stands where it is by then, not where it landed before");
        After(Leaps, 0.3);
        w.World.WasPut(Ann);
        (ann.Place, ann.TeleportStamp) = (at with { X = 140 }, 4);
        c.Check(S, After(() => { }, 0.3) is [{ Grounded: true, Place.X: 140 }], "and one put somewhere as it leaps stands where it arrived");
    }

    // ---- put somewhere -----------------------------------------------------------------------------------

    private static void PutSomewhere(Checks c)
    {
        var (w, link, clock) = World();
        Hub(link, new PhaseWatched([0xA9B4, 0xA9B6]));
        Step(w, clock);
        var ann = w.Host.Characters[Ann];
        Shows(w, Ann, Running);
        Step(w, clock);
        // A portal: the world says so as it puts her in it, its own motion of hers still a run.
        var mark = link.Sent.Count;
        ann.BetweenPlaces = true;
        w.World.WasPut(Ann);
        w.Pump();
        c.Check(S, link.SentPhase(mark) is [PhaseGone], "taken by a portal: gone from where it stood at the next turn of the world's loop");
        mark = link.Sent.Count;
        ann.Place = new PhasePlace(0xA9B6_0019, 84, 12, 50, 0);
        ann.TeleportStamp = 2;
        w.World.EffectPlayed(Ann, new PhaseEffect(116));
        Step(w, clock, 3);
        c.Check(S, !link.SentPhase(mark).Any(m => m is not PhaseView), "between places: nothing of it goes");
        ann.BetweenPlaces = false;
        Step(w, clock);
        c.Check(S, link.SentPhase(mark).Where(m => m is not PhaseView).ToList() is [PhaseLooks, PhaseDetailsMessage, PhaseStates { States: [var arrived] }]
            && arrived.Place.Block == 0xA9B6 && arrived.Motion == PhaseMotion.Standing && arrived.Effects.Count == 0 && arrived.Age == 0,
            "arrived: its look and its state there, standing, though it ran into the portal");

        // Two places in one block, before the hub was told it was gone: gone first all the same.
        mark = link.Sent.Count;
        w.World.WasPut(Ann);
        ann.Place = new PhasePlace(0xA9B6_0001, 5, 5, 50, 0);
        ann.TeleportStamp = 3;
        Step(w, clock);
        c.Check(S, link.SentPhase(mark) is [PhaseGone, PhaseLooks, .., PhaseStates { States: [{ Place.X: 5 }] }], "a recall within a pass: gone, then told of anew");

        // Another name.
        mark = link.Sent.Count;
        ann.Name = "Anna";
        Step(w, clock);
        c.Check(S, link.SentPhase(mark) is [PhaseGone { Who: [var was] }, PhaseLooks { Looks: [var now] }, ..] && was.ToString() == "Ann@alpha" && now.Who.ToString() == "Anna@alpha",
            "renamed: gone under its old name, and told of under its new one");
    }

    // ---- on its way ----------------------------------------------------------------------------------------

    /// <summary>
    /// Ann told of, moving as `motion` for `secs` seconds from (40, 12) facing east, her client saying every
    /// `every` seconds where `way` has her (meters east and north) and which way she faces, and at each
    /// change of motion `then` brings: the states that went since she set out, each with the seconds since.
    /// </summary>
    private static List<(double At, PhaseState State)> Goes(PhaseMotion motion, Func<double, (double E, double N, double Heading)> way, double secs,
        double every = 1, Action<TestWorld>? before = null, Func<double, PhaseMotion>? then = null, Action<double, FakeCharacter>? sees = null)
    {
        var (w, link, clock) = World(before: before);
        var ann = w.Host.Characters[Ann];
        PhasePlace At(double t) => way(t) is var (e, n, h) ? new PhasePlace(Here, 40 + e, 12 + n, 60, h) : default;
        ann.Place = At(0);
        Hub(link, new PhaseWatched([0xA9B4]));
        Step(w, clock);
        Step(w, clock, 5);
        var went = new List<(double, PhaseState)>();
        var start = clock.Now;
        var shown = motion;
        w.World.Reported(Ann, At(0), stands: true);
        Shows(w, Ann, motion);
        for (var tick = 0; tick <= Math.Round(secs / 0.05); tick++)
        {
            var t = tick * 0.05;
            clock.Now = start + t;
            var now = then?.Invoke(t) ?? motion;
            if (now != shown || tick % (int)Math.Round(every / 0.05) == 0)
            {
                ann.Place = At(t);
                w.World.Reported(Ann, At(t), stands: true);
            }
            if (now != shown)
                Shows(w, Ann, shown = now);
            sees?.Invoke(t, ann);
            var mark = link.Sent.Count;
            w.Pump();
            went.AddRange(StatesSince(link, mark).Select(s => (Math.Round(t, 3), s)));
        }
        return went;
    }

    private static void OnCourse(Checks c)
    {
        static List<double> Times(List<(double At, PhaseState)> went) => went.Select(g => g.At).ToList();
        var straight = Goes(Running, t => (11.6 * t, 0, 90), 5);
        c.Check(S, Times(straight).SequenceEqual([0, 1, 2, 3, 4, 5]) && straight.All(g => g.State.Age == 0 && Math.Abs(g.State.Place.X - (40 + 11.6 * g.At)) < 1e-6),
            "running straight on, its client's word each second goes as it comes: a state a second, no more");
        c.Check(S, Times(Goes(Running, t => (11.6 * t, 0, 90), 5, every: 0.25)).SequenceEqual([0, 1, 2, 3, 4, 5]), "and no more when its client says so four times a second");
        c.Check(S, Times(Goes(Running, t => (11.6 * t, t < 2.4 ? 0 : 0.45, 90), 4, every: 0.25)).SequenceEqual([0, 1, 2, 3, 4]),
            "a little off the way its last state has it go on: no sooner");
        c.Check(S, Times(Goes(Running, t => (11.6 * t, t < 2.4 ? 0 : 0.55, 90), 4, every: 0.25)).SequenceEqual([0, 1, 2, 2.5, 3.5]), "more than half a meter off it: at once");
        c.Check(S, Times(Goes(Running, t => (11.6 * t - (t < 2.4 ? 0 : 0.55), 0, 90), 4, every: 0.25)).SequenceEqual([0, 1, 2, 2.5, 3.5]), "and so half a meter behind on it");
        // Another way from 2.4 seconds on, with nothing in its motion to turn it.
        static Func<double, (double, double, double)> Turned(double heading) => t => t < 2.4 ? (4 * t, 0, 90)
            : (9.6 + 4 * (t - 2.4) * Math.Sin(heading * Math.PI / 180), 4 * (t - 2.4) * Math.Cos(heading * Math.PI / 180), heading);
        c.Check(S, Times(Goes(Jogging, Turned(99), 4, every: 0.25)).SequenceEqual([0, 1, 2, 3, 4]), "turned nine degrees: no sooner");
        c.Check(S, Times(Goes(Jogging, Turned(101), 4, every: 0.25)).SequenceEqual([0, 1, 2, 2.5, 3.5]), "eleven degrees: at once");

        // Running round to the right, as its turn turns it: 86 degrees a second at speed 1.
        const double spin = 1.5 * 180 / Math.PI;
        var circle = Jogging with { Turn = 0x6500_000D };
        (double, double, double) Round(double t) => PhantomMotion.Arc((4, 0), spin, t) is var (e, n) ? (e, n, H(90 + spin * t)) : default;
        c.Check(S, Times(Goes(circle, Round, 4, every: 0.25)).SequenceEqual([0, 1, 2, 3, 4]), "running round in a circle its turn turns it on: a state a second");
        c.Check(S, Times(Goes(circle, t => (4 * t, 0, 90), 1, every: 0.25)).SequenceEqual([0, 0.25, 0.5, 0.75, 1]), "running straight on though its motion says it turns: at once each time");
        c.Check(S, Times(Goes(Turning, t => (0, 0, H(90 + spin * t)), 3, every: 0.25)).SequenceEqual([0, 1, 2, 3]), "turning where it stands: a state a second");

        // Into a building, whose floor is where the ground was.
        c.Check(S, Times(Goes(Running, t => (11.6 * t, 0, 90), 4, every: 0.25, sees: (t, ann) =>
                ann.Place = ann.Place!.Value with { Cell = t is > 2.49 and < 3.24 ? 0xA9B4_0105 : Here })).SequenceEqual([0, 1, 2, 2.5, 3, 3.25]),
            "into a building and out of it again: at once, and every half second while in it");
        c.Check(S, Times(Goes(Running, t => (11.6 * t, 0, 90), 4, every: 0.25, sees: (_, ann) => ann.Place = ann.Place!.Value with { Cell = 0xA9B4_0105 }))
                .SequenceEqual([0, 0.5, 1, 1.5, 2, 2.5, 3, 3.5, 4]),
            "running straight on in a building or a dungeon, where a client carries a body half as far before it slows it: a state every half second");

        // In the air in a building, its client saying where it is four times a second: a state a second, as anywhere in the air.
        var (wa, linka, clocka) = World(before: t => t.Host.Characters[Ann].Place = new PhasePlace(0xA9B4_0105, 40, 12, 60, 90));
        Hub(linka, new PhaseWatched([0xA9B4]));
        Step(wa, clocka);
        Step(wa, clocka, 5);
        var falls = wa.Host.Characters[Ann];
        var (from, airborne) = (clocka.Now, new List<double>());
        for (var tick = 0; tick <= 60; tick++)
        {
            clocka.Now = from + tick * 0.05;
            if (tick % 5 == 0)
            {
                falls.Place = falls.Place!.Value with { X = 40 + tick * 0.05 * 3 };
                wa.World.Reported(Ann, falls.Place.Value, stands: false);
            }
            var mark = linka.Sent.Count;
            wa.Pump();
            airborne.AddRange(StatesSince(linka, mark).Where(st => !st.Grounded).Select(_ => Math.Round(tick * 0.05, 3)));
        }
        c.Check(S, airborne.Count == 3 && airborne[0] == 0 && airborne.Zip(airborne.Skip(1)).All(p => p.Second - p.First is >= 1 - 1e-9 and <= 1.25 + 1e-9),
            $"in the air in a building: a state a second, at its next turn, as anywhere in the air ({string.Join(", ", airborne)})");

        // Standing, moved by its world: no motion of its own.
        var moved = Times(Goes(PhaseMotion.Standing, t => (3 * t, 0, 90), 4, every: 0.05));
        c.Check(S, moved.Count is 8 or 9 && moved.Zip(moved.Skip(1)).All(p => Math.Abs(p.Second - p.First - 0.5) < 0.06), "moved with no motion of its own: a state every half second");

        // As its motion table has it in its stance: a walk with a weapon to throw in hand, 0.73 meters a second.
        var armed = new PhaseMotion(0x8000_0047) { Forward = 0x4500_0005 };
        static void Slow(TestWorld t) => t.Host.Goes = (_, stance) => stance == 0x8000_0047 ? new Strides(0.73, 4.0, 0.49, 1.25, 1.5) : Strides.Human;
        var stroll = Goes(armed, t => (0.73 * t, 0, 90), 6, every: 0.25, before: Slow);
        c.Check(S, Times(stroll).SequenceEqual([0, 1, 2, 3, 4, 5, 6]) && stroll.All(g => g.State.Motion == armed),
            "walking as slowly as a body does with a weapon to throw in hand: on its way, and not against anything");
        c.Check(S, Times(Goes(armed, t => (2.6 * t, 0, 90), 1, every: 0.25, before: Slow)).SequenceEqual([0, 0.5, 1]),
            "three times as fast, as it would walk at peace: off it");
        c.Check(S, Times(Goes(PhaseMotion.Standing with { Forward = 0x4500_0005, ForwardSpeed = 6 }, t => (4 * t, 0, 90), 4, every: 0.25)).SequenceEqual([0, 1, 2, 3, 4]),
            "walking at six times its speed, which a client moves no faster than its run: on its way at four meters a second");
        c.Check(S, Times(Goes(Running with { ForwardSpeed = null, Side = 0x6500_000F, SideSpeed = 3 },
                t => (2.91815 * t, -2.73576 * t, 90), 4, every: 0.25)).SequenceEqual([0, 1, 2, 3, 4]),
            "running and stepping aside at three times its speed: no faster in all than its run");
        static void Small(TestWorld t) => t.Host.Characters[Ann].Look = FakeHost.Human with { Scale = 0.5 };
        c.Check(S, Times(Goes(Running, t => (5.8 * t, 0, 90), 4, every: 0.25, before: Small)).SequenceEqual([0, 1, 2, 3, 4]), "a body half as large, half as fast");

        static void Sword(TestWorld t) => t.Host.Goes = (_, stance) => stance == 0x8000_003E ? new Strides(1.36, 4.0, 0.49, 1.25, 1.5) : Strides.Human;
        var steps = new PhaseMotion(0x8000_003E) { Side = 0x6500_000F };
        c.Check(S, Times(Goes(steps, t => (0, -0.49 * t, 90), 4, every: 0.25, before: Sword)).SequenceEqual([0, 1, 2, 3, 4])
            && Times(Goes(steps with { Forward = RunForward }, t => (4 * t, -1.25 * t, 90), 4, every: 0.25, before: Sword)).SequenceEqual([0, 1, 2, 3, 4]),
            "stepping aside, alone at its stance's stride, and as it runs at the one that is added to its run: on its way");

        // Up a slope of half a meter a meter, 0.8 of the way it goes on the level.
        var up = (-0.5 / Math.Sqrt(1.25), 0.0, 1 / Math.Sqrt(1.25));
        void Hill(TestWorld t)
        {
            t.Host.Ground = (_, _, _) => 60;
            t.Host.Slope = (_, _, _, _) => up;
        }
        c.Check(S, Times(Goes(Running, t => (0.8 * 11.6 * t, 0, 90), 4, every: 0.25, before: Hill)).SequenceEqual([0, 1, 2, 3, 4]),
            "up a slope of this world's land, as much slower as a body is on it");
        void Bridge(TestWorld t)
        {
            Hill(t);
            t.Host.Ground = (_, _, _) => 50;
        }
        c.Check(S, Times(Goes(Running, t => (11.6 * t, 0, 90), 4, every: 0.25, before: Bridge)).SequenceEqual([0, 1, 2, 3, 4]), "ten meters over that slope, on a bridge: as on the level");

        // The world turns its body on by itself between its client's words.
        var turned = Goes(Running, t => (11.6 * t, 0, 90), 4, sees: (_, ann) => ann.Place = ann.Place!.Value with { Heading = 135 });
        c.Check(S, Times(turned).SequenceEqual([0, 1, 2, 3, 4]) && turned.All(g => g.State.Place.Heading == 90),
            "where its world turns its body between its client's words, it faces the way its client said there");
    }

    // ---- running against something -----------------------------------------------------------------------

    private static void Against(Checks c)
    {
        static bool Stands(PhaseState s) => s.Motion.Forward is null;

        // Against a wall from the start: its client says no more than that it runs.
        var wall = Goes(Running with { Side = 0x6500_000F, Turn = 0x6500_000D, TurnSpeed = 1.5 }, _ => (0, 0, 90), 4, every: 100);
        c.Check(S, wall is [{ At: 0, State: var runs }, { At: var after, State: var stops }] && runs.Motion.Forward == RunForward && after is >= 1.5 and < 1.8
            && stops.Motion is { Forward: null, ForwardSpeed: null, Side: null, Turn: 0x6500_000D, TurnSpeed: 1.5 },
            "running against a wall: after a second and a half of it told of as standing, turning as it turns");
        var turning = Goes(Running with { Turn = 0x6500_000D }, t => (0, 0, H(90 + 1.5 * 180 / Math.PI * t)), 6, every: 0.25).Where(g => g.At > 2).ToList();
        c.Check(S, turning.Count is 4 or 5 && turning.All(g => Stands(g.State) && g.State.Motion.Turn == 0x6500_000D), "and while it turns there, a state a second, as one that turns where it stands");

        // Running on, then along a wall that lets it by at a share of its speed; and past its end.
        static List<(double At, PhaseState State)> Along(double share, double again = 1) => Goes(Running, t =>
            (11.6 * (Math.Min(t, 3) + Math.Clamp(t - 3, 0, 4) * share + Math.Max(0, t - 7) * again), 0, 90), 10);
        var slowly = Along(0.3);
        c.Check(S, slowly.Where(g => g.At is > 5 and <= 7).All(g => Stands(g.State)) && slowly.Any(g => g.At is > 5 and <= 7) && !Stands(slowly.Last().State),
            "sliding along one at under a third of its speed: standing all the while, its places carrying it; and running once it is past it");
        c.Check(S, slowly.Zip(slowly.Skip(1)).Count(p => Stands(p.First.State) != Stands(p.Second.State)) == 2, "told so once, and that it runs again once");
        c.Check(S, Along(0.4).All(g => !Stands(g.State)), "at four tenths of it: on its way, slowly");
        c.Check(S, Along(0.3, again: 0.45).Where(g => g.At > 5).All(g => Stands(g.State)), "once it is against one, it still is at under half its speed");
        c.Check(S, !Stands(Along(0.3, again: 0.6).Last().State), "and is not at more");

        // Setting out anew, or no more than turning.
        var tries = Goes(Running, _ => (0, 0, 90), 4, every: 100, then: t => (int)(t / 1.2) % 2 == 0 ? Running : Jogging);
        c.Check(S, tries.All(g => !Stands(g.State)), "each time it sets out at another speed it is given a second and a half again");
        var turns = Goes(Running, _ => (0, 0, 90), 4, every: 100, then: t => (int)(t / 0.4) % 2 == 0 ? Running : Running with { Turn = 0x6500_000D });
        c.Check(S, turns.Any(g => Stands(g.State)) && turns.First(g => Stands(g.State)).At < 2, "but not each time it turns");
        var loops = Goes(Jogging with { Turn = 0x6500_000D, TurnSpeed = 2 }, t => PhantomMotion.Arc((4, 0), 3 * 180 / Math.PI, t) is var (e, n) ? (e, n, H(90 + 3 * 180 / Math.PI * t)) : default, 8);
        c.Check(S, loops.All(g => !Stands(g.State)), "running round and round in a small circle, never far from where it was: on its way");

        // Seen no more while it runs against something, and seen again: it is as one just come.
        var hidden = Goes(Running, _ => (0, 0, 90), 4, sees: (t, ann) => ann.AppearOffline = t is > 3 and < 3.4);
        c.Check(S, Stands(hidden.Last(g => g.At <= 3).State) && !Stands(hidden.First(g => g.At > 3).State), "one seen no more, then again, is told of as it moves, and given a second and a half again");

        var (w, link, clock) = World();
        Hub(link, new PhaseWatched([0xA9B4]));
        Step(w, clock);
        Step(w, clock, 5);
        var ann = w.Host.Characters[Ann];
        var at = ann.Place!.Value;

        var gesture = PhaseMotion.Standing with { Forward = MagicHeal, ForwardSpeed = 2.0 };
        c.Check(S, NetworkWorld.StandingAgainst(gesture) == gesture
            && NetworkWorld.StandingAgainst(PhaseMotion.Standing with { Forward = 0x4500_0006, ForwardSpeed = 1.2 }) == PhaseMotion.Standing,
            "a gesture is held where it stands all the same; a walk backwards is none");
        c.Check(S, !NetworkWorld.Moved(at, at with { X = at.X + 0.04, Heading = at.Heading + 0.4 }) && NetworkWorld.Moved(at, at with { X = at.X + 0.06 })
            && NetworkWorld.Moved(at, at with { Heading = at.Heading - 0.6 }) && NetworkWorld.Moved(at, at with { Cell = 0xA9B4_0011 }),
            "a move of more than five centimeters, a turn of more than half a degree or another cell is a change of place");

        // The world itself moves her, to use something: her places carry her.
        w.World.Reported(Ann, at, stands: true);
        Shows(w, Ann, Running);
        Step(w, clock, 0.01);
        Step(w, clock, 0.5);
        var mark = link.Sent.Count;
        w.World.MovedToSomething(Ann, Magic);
        Step(w, clock, 0.01);
        c.Check(S, StatesSince(link, mark) is [{ Motion: var m }] && m == new PhaseMotion(Magic), "moved by its world to something it uses: standing in its stance, its places carrying it");
    }

    // ---- again every minute --------------------------------------------------------------------------------

    private static void SaidAgain(Checks c)
    {
        var (w, link, clock) = World(before: t =>
        {
            for (uint i = 0; i < 31; i++)
                t.Host.Add(0x5000_0100 + i, "Phased" + Letters((int)i)).Held = [Staff];
        });
        for (uint i = 0; i < 31; i++)
            w.World.Dn(0x5000_0100 + i, ["on"]);
        Hub(link, new PhaseWatched([0xA9B4]));
        for (var i = 0; i < 20; i++)
            Step(w, clock, 0.25);
        var mark = link.Sent.Count;
        c.Check(S, link.SentPhase().OfType<PhaseLooks>().Sum(l => l.Looks.Count) == 32, "thirty-two characters told of");
        var (most, at) = (0, new Dictionary<string, List<double>>());
        for (var i = 0; i < 540; i++)
        {
            var before = link.Sent.Count;
            Step(w, clock, 0.25);
            var looks = link.SentPhase(before).OfType<PhaseLooks>().SelectMany(l => l.Looks).ToList();
            most = Math.Max(most, looks.Count);
            foreach (var l in looks)
            {
                if (!at.TryGetValue(l.Who.Key, out var times))
                    at[l.Who.Key] = times = [];
                times.Add(clock.Now);
            }
        }
        c.Check(S, at.Count == 32 && at.Values.All(t => t.Count is 2 or 3 && t.Zip(t.Skip(1)).All(p => Math.Abs(p.Second - p.First - 60) < 1)),
            "unchanged, each character's look goes again every minute, so that one lost on the way is made good");
        c.Check(S, most <= 2, $"each at a moment of its own, never a whole crowd's at once (at most {most} in a quarter second)");
        var again = link.SentPhase(mark);
        c.Check(S, again.OfType<PhaseHeldMessage>().Sum(h => h.Held.Count) == at.Values.Sum(t => t.Count) && again.OfType<PhaseDetailsMessage>().Sum(d => d.Details.Count) == at.Values.Sum(t => t.Count),
            "and with it what it holds, and its details");
    }

    // ---- a link that is behind ----------------------------------------------------------------------------

    private static void Behind(Checks c)
    {
        var (w, link, clock) = World();
        Hub(link, new PhaseWatched([0xA9B4]));
        Step(w, clock);
        var ann = w.Host.Characters[Ann];
        var at = ann.Place!.Value;
        link.Unsent = NetworkWorld.PhaseMostUnsent;
        var mark = link.Sent.Count;
        Shows(w, Ann, Running, new PhaseAction(Wave));
        w.World.LocalSaid(Ann, PhaseSpeech.Say, "too late");
        Step(w, clock, 1);
        for (var x = 1; x <= 9; x++)
        {
            ann.Place = at with { X = at.X + x };
            w.World.Reported(Ann, ann.Place.Value, stands: true);
            Step(w, clock, 1);
        }
        w.Host.Characters[Cy].Place = new PhasePlace(0xA9B7_0019, 1, 1, 1, 0);
        w.World.Dn(Cy, ["on"]);
        w.World.LocalSaid(Ann, PhaseSpeech.Say, "in time");
        w.World.TellByName(Ann, "Bob@bravo", "still there?");
        Step(w, clock, 1);
        c.Check(S, link.SentPhase(mark).Count == 0 && link.SentMessages().Skip(mark).OfType<Tell>().Count() == 1,
            "while the hub, or the line to it, is behind, nothing of phasing goes to it, and all else does");
        link.Unsent = 0;
        Step(w, clock, 0.01);
        c.Check(S, link.SentPhase(mark) is [PhaseView { Off: false }, PhaseSay { Text: "in time" }, PhaseStates { States: [{ Actions.Count: 1 } state] }]
            && state.Place.X == at.X + 9 && Math.Abs(state.Age - 2.01) < 0.01,
            "once it has caught up: the view as it is now, the lines said less than ten seconds ago, and one state of each character, its latest, with what it began meanwhile");
        CatchingUp(c);
    }

    /// <summary>A look as large as a player's: a robe's colors, every texture and part a player's armor changes.</summary>
    private static Appearance PlayerSized(int n, int change) => FakeHost.Human with
    {
        Subpalettes = Enumerable.Range(0, 12).Select(i => new PhaseSubpalette(0x0400_1000u + (uint)(n * 16 + i), (byte)(i * 8), 8)).ToList(),
        Textures = Enumerable.Range(0, 40).Select(i => new PhaseTexture((byte)(i % 20), 0x0500_1000u + (uint)i, 0x0500_8000u + (uint)(n * 64 + i + change))).ToList(),
        Parts = Enumerable.Range(0, 20).Select(i => new PhasePart((byte)i, 0x0100_1000u + (uint)(n * 32 + i))).ToList(),
    };

    /// <summary>The bytes of phasing's frames given to the link from the `from`th frame on.</summary>
    private static List<int> PhaseBytes(MemoryLink link, int from) =>
        link.Sent.Skip(from).Where(s => PhaseWire.Read(s.Frame).Status == ReadStatus.Ok).Select(s => Encoding.UTF8.GetByteCount(s.Frame)).ToList();

    /// <summary>
    /// Two hundred characters dressed as players, their looks changing while the link is behind: once it
    /// catches up, each pump gives it phasing's frames only while less than 64 KiB wait on it, with what
    /// the pump gave it already.
    /// </summary>
    private static void CatchingUp(Checks c)
    {
        const uint first = 0x5000_0100;
        var (w, link, clock) = World(before: t =>
        {
            for (var i = 0; i < 200; i++)
            {
                var x = t.Host.Add(first + (uint)i, "Crowd" + Letters(i));
                (x.Look, x.Place) = (PlayerSized(i, 0), new PhasePlace(Here, 10 + i * 0.5, 30, 60, 0));
            }
        });
        for (var i = 0; i < 200; i++)
            w.World.Dn(first + (uint)i, ["on"]);
        link.Unsent = NetworkWorld.PhaseMostUnsent;
        Hub(link, new PhaseWatched([0xA9B4]));
        var mark = link.Sent.Count;
        for (var s = 1; s <= 10; s++)
        {
            for (var i = 0; i < 200; i++)
            {
                w.Host.Characters[first + (uint)i].Look = PlayerSized(i, s);
                w.World.LookChanged(first + (uint)i);
            }
            for (var k = 0; k < 4; k++)
                Step(w, clock, 0.25);
        }
        c.Check(S, PhaseBytes(link, mark).Count == 0, "while 64 KiB wait on the link, nothing of phasing goes");
        var waits = 20 * 1024;
        link.Unsent = waits;
        var caught = mark = link.Sent.Count;
        Step(w, clock, 0.01);
        var bytes = PhaseBytes(link, mark);
        c.Check(S, bytes.Count > 1 && waits + bytes.SkipLast(1).Sum() < NetworkWorld.PhaseMostUnsent && waits + bytes.Sum() >= NetworkWorld.PhaseMostUnsent,
            $"with 20 KiB waiting, a pump gives it phasing's frames only while less than 64 KiB wait, with its own: {bytes.Count} frames, {bytes.Sum()} bytes");
        // What the link holds now, as long as the hub takes none of it.
        link.Unsent = waits + bytes.Sum();
        mark = link.Sent.Count;
        Step(w, clock, 0.01);
        c.Check(S, PhaseBytes(link, mark).Count == 0, "and while the hub takes none of it, the next pump gives it none");
        link.Unsent = NetworkWorld.PhaseMostUnsent - 1;
        mark = link.Sent.Count;
        Step(w, clock, 0.01);
        c.Check(S, PhaseBytes(link, mark).Count == 1, $"with room for a byte more, one frame ({PhaseBytes(link, mark).Count})");
        var most = 0;
        for (var i = 0; i < 40; i++)
        {
            link.Unsent = 0;
            var before = link.Sent.Count;
            Step(w, clock, 0.25);
            most = Math.Max(most, PhaseBytes(link, before).SkipLast(1).Sum());
        }
        var looks = link.SentPhase(caught).OfType<PhaseLooks>().SelectMany(l => l.Looks).Select(l => l.Who.Name)
            .Where(n => n.StartsWith("Crowd", StringComparison.Ordinal)).ToHashSet();
        c.Check(S, most < NetworkWorld.PhaseMostUnsent && looks.Count == 200,
            $"as the hub takes it, the rest follows, no pump giving it 64 KiB before its last frame ({most} bytes at most), until every character's latest look went ({looks.Count})");
    }
}
