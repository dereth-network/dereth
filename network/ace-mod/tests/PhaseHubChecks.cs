// Phasing end to end against a real hub, over loopback only: two world halves that phase, Ann on one
// and Bob on the other standing at the same place. Each is shown the other as a phantom, its look
// handed before its state; a move is a position event; a change of motion is a motion message at
// once; a jump flies, and its landing is a motion and a place; an effect plays; a cast's gesture
// his world plays reaches Ann, and a staff he wields; what Bob's world shares of him reaches Ann's,
// and examining him shows it; what Bob says aloud and as an emote Ann hears from his phantom; and
// the phantom goes, both ways where it should, when its character turns phasing off, appears
// offline, goes off the network or logs out, when the player squelches it, and when the operator
// blocks its whole world, and comes back when that ends. A
// character off the network sees nothing; a player is shown at most the operator's number; a
// request naming a phantom is answered with its line. The hub is stopped at the end.

using System.Diagnostics;

namespace Dereth.Network.Harness;

internal static class PhaseHubChecks
{
    private const string S = "hub/phase";

    private static readonly LinkTiming Fast = new()
    {
        Backoff = [TimeSpan.FromMilliseconds(200), TimeSpan.FromMilliseconds(300), TimeSpan.FromMilliseconds(500)],
        RefusedWait = TimeSpan.FromSeconds(2),
        ConnectTimeout = TimeSpan.FromSeconds(5),
    };

    /// <summary>A link that keeps every frame the world took from it.</summary>
    private sealed class Recording(ILink inner) : ILink
    {
        public readonly List<string> Taken = [];

        public bool TryTake(out LinkEvent e)
        {
            if (!inner.TryTake(out e))
                return false;
            if (e.Kind == LinkEventKind.Frame)
                lock (Taken)
                    Taken.Add(e.Text);
            return true;
        }

        public void Send(long epoch, string frame) => inner.Send(epoch, frame);

        public long Unsent => inner.Unsent;
    }

    private const uint Here = 0xA9B4_0019;

    public static async Task Run(Checks c, string exe)
    {
        if (!File.Exists(exe))
        {
            c.Fail(S, "no hub at " + exe);
            return;
        }
        using var hub = new HubProcess(exe);
        var keyA = hub.Register("alpha", "Alpha");
        var keyB = hub.Register("bravo", "Bravo");
        hub.Federation("alpha", "on");
        hub.Federation("bravo", "on");
        hub.Serve();
        var clock = Stopwatch.StartNew();
        var links = new List<HubLink>();
        (TestWorld W, Recording Got) World(string slug, string key, PhaseConfig phasing)
        {
            HubUrl.TryLink($"ws://127.0.0.1:{hub.Port}", slug, true, out var uri, out _);
            var hubLink = new HubLink(uri, key, (_, _) => { }, Fast);
            links.Add(hubLink);
            var got = new Recording(hubLink);
            var w = TestWorld.Make(slug, got, () => clock.Elapsed.TotalSeconds, phasing: phasing);
            hubLink.Start();
            return (w, got);
        }
        var (a, gotA) = World("alpha", keyA, PhaseConfig.Default);
        var (b, gotB) = World("bravo", keyB, PhaseConfig.Default with { Most = 1 });
        var ann = a.Host.Add(0x5000_0001, "Ann").Id;
        var cy = a.Host.Add(0x5000_0002, "Cy");
        cy.Place = new PhasePlace(Here, 150, 150, 50, 0);
        var bob = b.Host.Add(0x5000_0001, "Bob");
        bob.Place = new PhasePlace(Here, 90, 20, 70, 180);
        async Task<bool> Until(Func<bool> cond, double seconds = 15)
        {
            var until = DateTime.UtcNow.AddSeconds(seconds);
            while (DateTime.UtcNow < until)
            {
                a.Pump();
                b.Pump();
                if (cond())
                    return true;
                await Task.Delay(20);
            }
            a.Pump();
            b.Pump();
            return cond();
        }
        try
        {
            c.Check(S, await Until(() => a.World.Link == LinkState.Up && b.World.Link == LinkState.Up), "both worlds are welcomed");
            a.World.Dn(ann, ["on"]);
            b.World.Dn(bob.Id, ["on"]);

            // ---- each sees the other -----------------------------------------------------------
            uint ShownTo(TestWorld w, uint viewer) => w.World.PhantomsShownTo(viewer).FirstOrDefault();
            bool Sees(TestWorld w, uint viewer, string name) =>
                w.World.PhantomsShownTo(viewer).Any(id => w.World.StandInFor(id)?.ToString() == name);
            c.Check(S, await Until(() => Sees(a, ann, "Bob@bravo") && Sees(b, bob.Id, "Ann@alpha")),
                "Ann is shown Bob where she stands, and Bob Ann");
            var bobId = ShownTo(a, ann);
            var annId = ShownTo(b, bob.Id);
            List<string> Taken(Recording r)
            {
                lock (r.Taken)
                    return [.. r.Taken];
            }
            var toB = Taken(gotB);
            var lookAt = toB.FindIndex(f => PhaseWire.Read(f).Message is PhaseLooks l && l.Looks.Any(x => x.Who.ToString() == "Ann@alpha"));
            var stateAt = toB.FindIndex(f => PhaseWire.Read(f).Message is PhaseStates s && s.States.Any(x => x.Who.ToString() == "Ann@alpha"));
            c.Check(S, lookAt >= 0 && stateAt > lookAt, "the hub hands Ann's look before her state");
            c.Check(S, Taken(gotA).Concat(Taken(gotB)).All(f => !f.Contains("\"type\":\"error\"", StringComparison.Ordinal)),
                "the hub finds nothing wrong in what either world sends");
            var created = a.Host.GameTo(ann).Where(g => g.Opcode == PhantomOpcodes.Create).Select(g => g.Body).LastOrDefault();
            c.Check(S, created is not null && BitConverter.ToUInt32(created, 0) == bobId && Contains(created, "Bob@bravo"),
                "under his stand-in id and his address");
            c.Check(S, a.Host.GameTo(cy.Id).Count == 0 && b.World.PhantomsShownTo(bob.Id).Count == 1,
                "a character off the network is neither shown nor seen");

            // ---- a move ----------------------------------------------------------------------------
            var mark = a.Host.Game.Count;
            bob.Place = new PhasePlace(Here, 90.5, 20, 70, 180);
            c.Check(S, await Until(() => a.Host.GameTo(ann, mark).Any(g => g.Opcode == PhantomOpcodes.Position
                    && BitConverter.ToUInt32(g.Body, 0) == bobId && Math.Abs(BitConverter.ToSingle(g.Body, 12) - 90.5) < 0.01)),
                "Bob's short move reaches Ann as a position event");
            mark = a.Host.Game.Count;
            bob.Place = new PhasePlace(Here, 95, 20, 70, 180);
            c.Check(S, await Until(() => a.Host.GameTo(ann, mark).Any(g => g.Opcode == PhantomOpcodes.Motion
                    && BitConverter.ToUInt32(g.Body, 0) == bobId && g.Body[12] == 7 && Math.Abs(BitConverter.ToSingle(g.Body, 20) - 95) < 0.01)),
                "a few meters more, standing, reach her as a walk to where he stands");

            // ---- motion, a jump, an effect --------------------------------------------------------
            List<(uint Opcode, byte[] Body)> Of(TestWorld w, uint viewer, int from, uint id) =>
                w.Host.GameTo(viewer, from).Where(g => g.Body.Length >= 4 && BitConverter.ToUInt32(g.Body, 0) == id).ToList();
            mark = a.Host.Game.Count;
            bob.Motion = PhaseMotion.Standing with { Forward = 0x4400_0007, ForwardSpeed = 2.9 };
            b.World.MotionShown(bob.Id, bob.Motion, []);
            c.Check(S, await Until(() => Of(a, ann, mark, bobId).Any(g => g.Opcode == PhantomOpcodes.Motion && g.Body[12] == 0)),
                "Bob starting to run reaches Ann as a motion message");
            bob.Motion = PhaseMotion.Standing;
            b.World.MotionShown(bob.Id, bob.Motion, []);
            await Until(() => false, 0.6);
            mark = a.Host.Game.Count;
            bob.OnGround = false;
            b.World.Jumped(bob.Id, new PhaseVelocity(0, -3, 6.5));
            c.Check(S, await Until(() => Of(a, ann, mark, bobId).Any(g => g.Opcode == PhantomOpcodes.Vector)),
                "Bob's jump reaches Ann as the velocity he left the ground with");
            var flight = Of(a, ann, mark, bobId);
            var vector = flight.FindIndex(g => g.Opcode == PhantomOpcodes.Vector);
            c.Check(S, vector > 0 && flight[vector - 1].Opcode == PhantomOpcodes.Motion
                && Math.Abs(BitConverter.ToSingle(flight[vector].Body, 12) - 6.5) < 1e-4, "standing first, then the velocity");
            mark = a.Host.Game.Count;
            bob.Place = new PhasePlace(Here, 95, 17, 70, 180);
            bob.OnGround = true;
            c.Check(S, await Until(() => Of(a, ann, mark, bobId).Any(g => g.Opcode == PhantomOpcodes.Position)),
                "his landing reaches her as his place on the ground");
            var landing = Of(a, ann, mark, bobId);
            c.Check(S, landing.FindIndex(g => g.Opcode == PhantomOpcodes.Motion) is >= 0 and var lm
                && landing.FindIndex(g => g.Opcode == PhantomOpcodes.Position) > lm, "his motion first, then his place");
            mark = a.Host.Game.Count;
            b.World.EffectPlayed(bob.Id, new PhaseEffect(138));
            c.Check(S, await Until(() => Of(a, ann, mark, bobId).Any(g => g.Opcode == PhantomOpcodes.PlayScript && BitConverter.ToUInt32(g.Body, 4) == 138)),
                "an effect his world plays on him plays on his phantom");
            mark = a.Host.Game.Count;
            b.World.MotionShown(bob.Id, new PhaseMotion(0x8000_0049, 0x4000_0031, 2.0), []);
            c.Check(S, await Until(() => Of(a, ann, mark, bobId).Any(g => g.Opcode == PhantomOpcodes.Motion && g.Body[12] == 0
                    && BitConverter.ToUInt16(g.Body, 14) == 0x0049 && BitConverter.ToUInt16(g.Body, 22) == 0x0031)),
                "a cast's gesture, which his world plays without keeping it as his motion, reaches Ann as his motion in his stance");
            b.World.MotionShown(bob.Id, PhaseMotion.Standing, []);
            mark = a.Host.Game.Count;
            bob.Held = [new PhaseHeldItem(1, 1, 0x0200_0ABC, null, [], [], [], null, null, "Ebon Staff")];
            uint StaffId() => a.Host.GameTo(ann, mark).Where(g => g.Opcode == PhantomOpcodes.Create && Contains(g.Body, "Ebon Staff"))
                .Select(g => BitConverter.ToUInt32(g.Body, 0)).FirstOrDefault();
            c.Check(S, await Until(() => StaffId() != 0) && StandIns.IsHeld(StaffId()),
                "a staff Bob wields reaches Ann as an item his phantom holds, under an id of the held block");
            var staffId = StaffId();
            bob.Held = [];
            c.Check(S, await Until(() => a.Host.GameTo(ann, mark).Any(g => g.Opcode == PhantomOpcodes.Delete && BitConverter.ToUInt32(g.Body, 0) == staffId)),
                "and putting it away deletes it");

            // ---- what his world shares, and what he says --------------------------------------
            c.Check(S, await Until(() => a.World.AppraisePhantom(ann, bobId) && a.Host.Events.Count > 0
                    && Contains(a.Host.Events[^1].Body, "This player is on another world.")
                    && Contains(a.Host.Events[^1].Body, "the Bloodletter")),
                "examining Bob's phantom says he is on another world, and carries the title his world shares");
            var heardAt = a.Host.Shown.Count;
            b.World.LocalSaid(bob.Id, PhaseSpeech.Say, "evening all");
            b.World.LocalSaid(bob.Id, PhaseSpeech.Emote, "waves.");
            c.Check(S, await Until(() => a.Host.Shown.Skip(heardAt).Count(s => s.To == ann && s.Id == bobId && s.Name == "Bob@bravo") == 2),
                "what Bob says aloud and as an emote Ann hears from his phantom");
            c.Check(S, a.Host.Shown.Skip(heardAt).Where(s => s.To == ann).Select(s => (s.Kind, s.Text))
                .SequenceEqual([("hear-speech", "evening all"), ("hear-emote", "waves.")]), "as said, in order");

            // ---- the ways a phantom goes, and comes back ---------------------------------------
            // `bobSeesAnn`: whether Bob still sees Ann; `bobLeft`: Bob's client is gone, and is sent nothing.
            async Task Goes(string what, Action stop, Action back, bool bobSeesAnn = true, bool bobLeft = false)
            {
                var ma = a.Host.Game.Count;
                var mb = b.Host.Game.Count;
                stop();
                var gone = await Until(() => !Sees(a, ann, "Bob@bravo") && Sees(b, bob.Id, "Ann@alpha") == bobSeesAnn);
                var deleted = a.Host.GameTo(ann, ma).Any(g => g.Opcode == PhantomOpcodes.Delete)
                    && b.Host.GameTo(bob.Id, mb).Any(g => g.Opcode == PhantomOpcodes.Delete) == !(bobSeesAnn || bobLeft);
                c.Check(S, gone && deleted, $"{what}: each player shown it is sent its deletion");
                back();
                c.Check(S, await Until(() => Sees(a, ann, "Bob@bravo") && Sees(b, bob.Id, "Ann@alpha")), $"{what}, then back: shown again");
            }
            await Goes("Bob turns phasing off", () => b.World.Dn(bob.Id, ["phase", "off"]), () => b.World.Dn(bob.Id, ["phase", "on"]),
                bobSeesAnn: false);
            await Goes("Bob goes off the network", () => b.World.Dn(bob.Id, ["off"]), () => b.World.Dn(bob.Id, ["on"]), bobSeesAnn: false);
            await Goes("Bob appears offline", () => bob.AppearOffline = true, () => bob.AppearOffline = false, bobSeesAnn: true);
            await Goes("Ann squelches Bob", () => a.World.Squelch(ann, true, 0, "Bob@bravo"), () => a.World.Squelch(ann, false, 0, "Bob@bravo"));
            await Goes("alpha's operator blocks bravo", () => a.World.Admin(["block", "bravo"]), () => a.World.Admin(["unblock", "bravo"]),
                bobSeesAnn: false);
            await Goes("Bob logs out", () =>
            {
                bob.Online = false;
                b.World.OnLogout(bob.Id, "Bob");
                b.World.LeftWorld(bob.Id);
            }, () =>
            {
                bob.Online = true;
                b.World.OnLogin(bob.Id);
                b.World.EnteredWorld(bob.Id);
            }, bobSeesAnn: false, bobLeft: true);

            // ---- the operator's number ---------------------------------------------------------
            a.World.Dn(cy.Id, ["on"]);
            c.Check(S, await Until(() => b.World.PhantomCount == 2) && Sees(b, bob.Id, "Ann@alpha") && b.World.PhantomsShownTo(bob.Id).Count == 1
                && !b.Host.GameTo(bob.Id).Any(g => g.Opcode == PhantomOpcodes.Create && Contains(g.Body, "Cy@alpha")),
                "Bob's world holds Ann and Cy, but shows him only its number of them, the nearest");

            // ---- nothing touches a phantom -----------------------------------------------------------
            var shown = a.Host.Shown.Count;
            c.Check(S, a.World.RefusePhantom(ann, ShownTo(a, ann)) && a.Host.Shown.Skip(shown).Single().Text == NetworkWorld.OnAnotherWorldLine,
                "a request naming Bob's phantom is answered: That player is on another world.");
            c.Check(S, Taken(gotA).Concat(Taken(gotB)).All(f => !f.Contains("\"type\":\"error\"", StringComparison.Ordinal)),
                "the hub found nothing wrong in anything either world sent: states with jumps and effects, details, lines");
        }
        finally
        {
            foreach (var l in links)
                l.Stop();
            await Task.Delay(300);
            hub.Kill();
        }
    }

    private static bool Contains(byte[] body, string text) =>
        body.AsSpan().IndexOf(TextRules.EncodeCp1252(text)) >= 0;
}
