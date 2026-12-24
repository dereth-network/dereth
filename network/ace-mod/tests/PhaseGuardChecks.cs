// What phasing does when it is not to go on (docs/network/03-world-behaviour.md section 11, "When
// something goes wrong"): the settings that keep it off, and nothing else; the operator's switch
// (`@dn admin phase`), kept across restarts, and what it answers; a fault, which takes every phantom
// down and stops phasing alone, for a moment or, the third within an hour, until the operator
// switches it on; and the mod's end, which leaves no phantom with any client.

namespace Dereth.Network.Harness;

internal static partial class PhaseChecks
{
    /// <summary>Whether `text` is JSON as every reader of it takes it: the mod itself also takes comments and a comma too many.</summary>
    private static bool PlainJson(string text)
    {
        try
        {
            using var _ = System.Text.Json.JsonDocument.Parse(text);
            return true;
        }
        catch (System.Text.Json.JsonException)
        {
            return false;
        }
    }

    private static void Settings(Checks c)
    {
        PhaseConfig Read(string json) => ModSettings.FromJson(json).Phase();
        var p = Read("""{"Phasing":true,"PhasingTranslucency":0.3,"PhasingRadarColor":2,"PhasingMost":12,"PhasingOffBlocks":["0xA9B4","a9b5"," 0x00ff ","0X7"]}""");
        c.Check(S, p.Served && p.Translucency == 0.3 && p.RadarColor == 2 && p.Most == 12
            && p.OffBlocks.Order().SequenceEqual(new ushort[] { 0x0007, 0x00FF, 0xA9B4, 0xA9B5 }), "the phasing settings read");
        var quoted = Read("""{"Phasing":true,"PhasingTranslucency":"0.25","PhasingRadarColor":"2","PhasingMost":"30"}""");
        c.Check(S, quoted is { Served: true, Translucency: 0.25, RadarColor: 2, Most: 30 },
            $"each number may be written as text holding it alone, as ACE's own settings may ({quoted.Wrong})");
        var d = Read("""{"Phasing":true}""");
        c.Check(S, d.Served && d.Translucency == 0 && d.RadarColor == 7 && d.Most == 30 && d.OffBlocks.Count == 0,
            "solid, green and thirty unless set");
        c.Check(S, !Read("{}").On && !Read("""{"Phasing":null}""").On && !Read("""{"Phasing":false,"PhasingMost":0}""").On && Read("""{"Phasing":false,"PhasingMost":0}""").Wrong is null,
            "phasing is off unless set, whatever else the file says of it");
        if (UnitChecks.ShippedExample() is { } shipped)
        {
            var on = Read(shipped.Replace("\"Phasing\": false", "\"Phasing\": true", StringComparison.Ordinal));
            c.Check(S, !Read(shipped).On && on is { Served: true, OffBlocks.Count: 0 } && on with { OffBlocks = d.OffBlocks } == d,
                $"the shipped Settings.json.example leaves phasing off, and holds its defaults ({on.Wrong})");
            c.Check(S, PlainJson(shipped), "and is plain JSON, with no comments: other tools read and edit a world's settings too");
        }
        else
            c.NotRun(S, "Settings.json.example not found beside the harness's sources");
        foreach (var (setting, value, why) in new[]
                 {
                     ("Phasing", "\"yes\"", "true or false"),
                     ("Phasing", "1", "true or false"),
                     ("PhasingTranslucency", "1.5", "between 0.0 (solid) and 1.0 (unseen)"),
                     ("PhasingTranslucency", "-0.1", "between 0.0 (solid) and 1.0 (unseen)"),
                     ("PhasingTranslucency", "\"half\"", "a number"),
                     ("PhasingTranslucency", "\"1.5\"", "between 0.0 (solid) and 1.0 (unseen)"),
                     ("PhasingRadarColor", "0", "one of the radar's colors, 1 to 10"),
                     ("PhasingRadarColor", "11", "one of the radar's colors, 1 to 10"),
                     ("PhasingRadarColor", "\"green\"", "a number"),
                     ("PhasingRadarColor", "\"11\"", "one of the radar's colors, 1 to 10"),
                     ("PhasingMost", "0", "between 1 and 2000"),
                     ("PhasingMost", "2001", "between 1 and 2000"),
                     ("PhasingMost", "12.5", "between 1 and 2000"),
                     ("PhasingMost", "\" 30\"", "a number"),
                     ("PhasingMost", "\"30 \"", "a number"),
                     ("PhasingMost", "\"0x1E\"", "a number"),
                     ("PhasingMost", "\"\"", "a number"),
                     ("PhasingMost", "true", "a number"),
                     ("PhasingOffBlocks", "\"0xA9B4\"", "a list of blocks, as [\"0xA9B4\"]"),
                 })
        {
            var json = setting == "Phasing" ? $"{{\"Phasing\":{value}}}" : $"{{\"Phasing\":true,\"{setting}\":{value}}}";
            var read = Read(json);
            c.Check(S, read is { On: true, Served: false } && read.Wrong == $"{setting} {value} is not {why}", $"{json} keeps phasing off, and says why: {read.Wrong}");
        }
        foreach (var block in new[] { "43444", "\"43444\"", "\"7\"", "\"0x1FFFF\"", "\"A9B4x\"", "-1", "\"\"", "\"0x\"" })
        {
            var read = Read($"{{\"Phasing\":true,\"PhasingOffBlocks\":[\"0xA9B4\",{block}]}}");
            c.Check(S, !read.Served && read.Wrong == $"PhasingOffBlocks {block} is not a block in hex, as \"0xA9B4\"",
                $"a block that is not hex keeps phasing off, never read as another: {read.Wrong}");
        }

        // The network goes on without it, and its operator is told what is wrong.
        var (w, link, clock) = World(Read("""{"Phasing":true,"PhasingMost":0}"""));
        Hand(link, "Bob@bravo", 80, 10);
        Step(w, clock);
        c.Check(S, w.World.Link == LinkState.Up && w.World.Phasing == PhaseStanding.Wrong && link.SentPhase().Count == 0 && w.Host.Game.Count == 0
            && w.World.SettingsOf(Ann) is { On: true }, "a setting of phasing's that cannot be served keeps phasing off, and the rest of the network goes on");
        c.Check(S, w.World.Admin(["phase"]) == "Phasing is off: PhasingMost 0 is not between 1 and 2000. Set that right in the mod's Settings.json and start the server again."
            && w.World.Admin(["phase", "on"]) == w.World.Admin(["phase"]) && !w.World.StoreJson().Contains("phasing_off", StringComparison.Ordinal),
            "and dn admin phase says which, whatever it is asked");
        var (lacking, _, _) = World(PhaseConfig.Default with { Lacks = "Method not found: 'Int32 Player.Of(Int32)'." });
        c.Check(S, lacking.World.Phasing == PhaseStanding.Lacking && lacking.World.Admin(["phase", "on"])
                == "Phasing is off: this server lacks what it needs (Method not found: 'Int32 Player.Of(Int32)'.).",
            "as it says what of the server's phasing lacks");
        var (off, _, _) = World(PhaseConfig.Off);
        c.Check(S, off.World.Phasing == PhaseStanding.Off
            && off.World.Admin(["phase", "on"]) == "Phasing is off. To turn it on, set \"Phasing\": true in the mod's Settings.json and start the server again.",
            "and where the settings do not turn it on, how to");
    }

    /// <summary>The operator's switch.</summary>
    private static void Switched(Checks c)
    {
        var (w, link, clock) = World();
        c.Check(S, w.Logs.Contains("Info: phasing is on: players of other worlds are shown where they stand"), "once welcomed, the log says that the world phases");
        c.Check(S, w.World.Admin(["phase"]) == "Phasing is on. No other world phases with this one now.", "dn admin phase, no other world phasing with this one");
        Hub(link, new PhaseWatched([0xA9B4]) { Worlds = ["bravo", "charlie"] });
        Hand(link, "Bob@bravo", 80, 10);
        Step(w, clock);
        c.Check(S, w.Logs.Contains("Info: phasing with bravo, charlie"), "the log names the worlds this one phases with, when they change");
        c.Check(S, w.World.Admin(["phase"]) == "Phasing is on, with bravo, charlie. 1 player of this world's seen there, 1 of theirs here.",
            "dn admin phase, with other worlds: " + w.World.Admin(["phase"]));
        Hand(link, "Dee@charlie", 81, 10);
        Hand(link, "Eve@charlie", 82, 10);
        Step(w, clock);
        c.Check(S, w.World.Admin(["phase"]) == "Phasing is on, with bravo, charlie. 1 player of this world's seen there, 3 of theirs here (bravo 1, charlie 2).",
            "and how many of each when more than one has any here: " + w.World.Admin(["phase"]));
        var ids = w.World.PhantomsShownTo(Ann);
        var (mark, sent, logged) = (w.Host.Game.Count, link.Sent.Count, w.Logs.Count);
        c.Check(S, w.World.Admin(["phase", "off"]) == "Phasing is off, and stays off until you type dn admin phase on." && w.World.Phasing == PhaseStanding.SwitchedOff
            && w.Host.Game.Count == mark, "dn admin phase off, typed at the console: the switch alone, which may come on a thread of its own");
        w.Pump();
        c.Check(S, Deletes(w, Ann, mark).Order().SequenceEqual(ids.Order()) && w.World.PhantomCount == 0, "every phantom goes from every client at the next turn of the world");
        c.Check(S, link.SentPhase(sent) is [PhaseView { Off: true, Blocks.Count: 0 }], "and the hub is told that the world phases no more");
        sent = link.Sent.Count;
        Hand(link, "Bob@bravo", 80, 10);
        Step(w, clock, 61);
        c.Check(S, link.SentPhase(sent).Count == 0 && w.World.PhantomCount == 0, "once; nothing more goes to it, and nothing is taken from it");
        c.Check(S, w.World.Admin(["phase"], Ann) == "Phasing is off, and stays off until you type @dn admin phase on.", "as typed in game, the answer names the command as typed there");
        c.Check(S, w.World.Admin(["phase", "sideways"], Ann)
                == "@dn admin phase <on|off> - stop showing players of other worlds here and this world's there, or start again"
            && w.World.Admin(["phase", "on", "now"]) == "dn admin phase <on|off> - stop showing players of other worlds here and this world's there, or start again",
            "a word it does not know shows its line");

        // Kept across a restart, and undone by the switch alone.
        var store = NetworkStore.FromJson(w.World.StoreJson());
        c.Check(S, store.PhasingOff, "the switch is kept in the store");
        var again = TestWorld.Make("alpha", new MemoryLink(), () => clock.Now, store: store, phasing: PhaseConfig.Default);
        c.Check(S, again.World.Phasing == PhaseStanding.SwitchedOff, "and holds after a restart");
        var againLink = (MemoryLink)again.Link;
        againLink.Up(1);
        again.Pump();
        againLink.Frame(1, new Welcome(Wire.Protocol, "alpha", "hub test", [new WorldInfo("bravo", "Bravo", true)], [Wire.GlobalRoom], Limits.Default));
        again.Pump();
        c.Check(S, again.Logs.Count(l => l == "Info: phasing is switched off until dn admin phase on") == 1 && !again.Logs.Any(l => l.Contains("phasing is on", StringComparison.Ordinal)),
            "and once it links, the log says it is switched off until dn admin phase on");

        sent = link.Sent.Count;
        c.Check(S, w.World.Admin(["phase", "on"]) == "Phasing is on. No other world phases with this one now." && !w.World.StoreJson().Contains("phasing_off", StringComparison.Ordinal),
            "dn admin phase on");
        w.Pump();
        c.Check(S, link.SentPhase(sent) is [PhaseView { Off: false, Blocks.Count: 9 }], "the view goes again at once, as after a welcome");
        Hub(link, new PhaseWatched([0xA9B4]) { Worlds = ["bravo"] });
        mark = w.Host.Game.Count;
        Hand(link, "Bob@bravo", 80, 10);
        Step(w, clock);
        c.Check(S, Creates(w, Ann, mark).Select(m => m.Name).SequenceEqual(["Bob@bravo"]) && link.SentPhase(sent).OfType<PhaseLooks>().Any(),
            "and players of other worlds are shown here, and this world's there, afresh");
        (mark, sent) = (w.Host.Game.Count, link.Sent.Count);
        w.World.Admin(["phase", "off"]);
        w.World.Admin(["phase", "on"]);
        w.Pump();
        c.Check(S, link.SentPhase(sent) is [PhaseView { Off: true }, PhaseView { Off: false, Blocks.Count: 9 }] && Deletes(w, Ann, mark).Count == 1 && w.World.PhantomCount == 0,
            "off and on again before the world's next turn: every phantom goes, and the hub is told that it stopped, then its view, as after any stop");
        Hub(link, new PhaseWatched([0xA9B4]) { Worlds = ["bravo"] });
        Hand(link, "Bob@bravo", 80, 10);
        Step(w, clock);
        c.Check(S, !w.Logs.Skip(logged).Any(l => l.StartsWith("Error", StringComparison.Ordinal)), "without a fault in the log");
        link.Down(1);
        w.Pump();
        c.Check(S, w.World.Admin(["phase"]) == "Phasing is on. The hub is not connected, so no player of another world is shown.", "dn admin phase while the hub is away");
        c.Check(S, NetworkWorld.AdminHelp("dn").Split('\n')[^3..] is
                ["dn admin phase - show how phasing stands: with which worlds, and how many players are shown",
                    "dn admin phase <on|off> - stop showing players of other worlds here and this world's there, or start again", _],
            "the operator's help names both");
    }

    /// <summary>A fault in phasing.</summary>
    private static void Faults(Checks c)
    {
        var (w, link, clock) = World();
        void Seen()
        {
            Hub(link, new PhaseWatched([0xA9B4]) { Worlds = ["bravo"] });
            Hand(link, "Bob@bravo", 80, 10);
            Step(w, clock);
        }
        void Fault()
        {
            // The phantom takes a new look, and whether the world has a file it names cannot be read.
            w.Host.Broken.Add(nameof(FakeHost.HasFile));
            Hub(link, new PhaseLooks([Look("Bob@bravo", FakeHost.Human with { Textures = [] })]));
            w.Pump();
            w.Host.Broken.Clear();
        }
        Seen();
        var (mark, sent) = (w.Host.Game.Count, link.Sent.Count);
        c.Check(S, w.World.PhantomsShownTo(Ann).Count == 1, "a phantom is shown before a fault");
        Fault();
        c.Check(S, Deletes(w, Ann, mark).Count == 1 && w.World.PhantomCount == 0 && w.World.Phasing == PhaseStanding.Paused,
            "a fault takes every phantom down at once, and phasing stops for a moment");
        c.Check(S, w.Logs.Single(l => l.StartsWith("Error", StringComparison.Ordinal)) is var said
            && said.StartsWith("Error: phasing failed while taking a message: InvalidOperationException: HasFile is broken (in ", StringComparison.Ordinal)
            && said.EndsWith(". It goes on in 10 seconds", StringComparison.Ordinal), "the log says what it was, and that it goes on: " + w.Logs.Last());
        c.Check(S, link.SentPhase(sent).OfType<PhaseView>().LastOrDefault() is { Off: true }, "the hub is told that the world phases no more");
        c.Check(S, w.World.Admin(["phase"]) == "Phasing met a fault and goes on in a few seconds. The log says what it was.", "dn admin phase says so");
        sent = link.Sent.Count;
        w.World.TellByName(Ann, "Bob@bravo", "still there?");
        Step(w, clock, 0.1);
        c.Check(S, w.World.Link == LinkState.Up && link.SentMessages().Skip(sent).OfType<Tell>().Count() == 1, "and the rest of the network goes on");
        Step(w, clock, 10);
        c.Check(S, w.World.Phasing == PhaseStanding.On && link.SentPhase(sent).OfType<PhaseView>().Any(v => !v.Off), "ten seconds later it goes on by itself, as after a welcome");
        mark = w.Host.Game.Count;
        Seen();
        c.Check(S, Creates(w, Ann, mark).Count == 1, "and phantoms are shown again");

        Step(w, clock, 3500);
        Seen();
        Fault();
        Step(w, clock, 200);
        c.Check(S, w.World.Phasing == PhaseStanding.On, "a second fault, and it goes on again");
        Seen();
        Fault();
        Step(w, clock, 11);
        c.Check(S, w.World.Phasing == PhaseStanding.On, "a third more than an hour after the first is the second within one, and it goes on again");
        Seen();
        Fault();
        Step(w, clock, 11);
        c.Check(S, w.World.Phasing == PhaseStanding.Stopped
            && w.Logs.Last(l => l.StartsWith("Error", StringComparison.Ordinal)).EndsWith(". It is off now, after 3 faults within an hour: type `dn admin phase on` to turn it on again", StringComparison.Ordinal),
            "the third within an hour stops it: " + w.Logs.Last(l => l.StartsWith("Error", StringComparison.Ordinal)));
        Step(w, clock, 7200);
        c.Check(S, w.World.Phasing == PhaseStanding.Stopped
            && w.World.Admin(["phase"], Ann) == "Phasing is off after several faults; the log says what they were. Type @dn admin phase on to turn it on again.",
            "for good, as dn admin phase says");
        c.Check(S, w.World.Admin(["phase", "on"]).StartsWith("Phasing is on.", StringComparison.Ordinal) && w.World.Phasing == PhaseStanding.On, "until its operator switches it on");

        // A request that names a phantom, and a client that cannot be sent to.
        Hand(link, "Bob@bravo", 80, 10);
        Step(w, clock);
        var id = w.World.PhantomsShownTo(Ann).Single();
        w.Host.Broken.Add(nameof(FakeHost.HeritageName));
        Hub(link, new PhaseDetailsMessage([new PhaseDetails(A("Bob@bravo"), Heritage: 1)]));
        Step(w, clock, 0.01);
        c.Check(S, !w.World.AppraisePhantom(Ann, id) && w.World.Phasing == PhaseStanding.Paused, "a fault in what a player asks of a phantom is phasing's too, never the world's");
        w.Host.Broken.Add(nameof(FakeHost.SendGameMessage));
        w.Pump();
        w.Host.Broken.Clear();
        c.Check(S, w.World.PhantomCount == 0 && w.Logs.Last().StartsWith("Error: taking phasing down failed too: ", StringComparison.Ordinal),
            "and when even taking the phantoms down fails, they are let go all the same: " + w.Logs.Last());
    }

    /// <summary>The mod ends while the world runs on: a restart of the mod.</summary>
    private static void Ending(Checks c)
    {
        var (w, link, clock) = World();
        w.Host.Characters[Cy].Place = new PhasePlace(Here, 90, 20, 60, 0);
        w.World.Dn(Cy, ["on"]);
        Hand(link, "Bob@bravo", 80, 10);
        Hub(link, new PhaseHeldMessage([new PhaseHeld(A("Bob@bravo"), [Staff])]));
        Step(w, clock);
        var (id, mark) = (w.World.PhantomsShownTo(Ann).Single(), w.Host.Game.Count);
        w.World.PhaseEnd();
        c.Check(S, new[] { Ann, Cy }.All(p => Deletes(w, p, mark) is [var item, var body] && StandIns.IsHeld(item) && body == id),
            "as the mod ends, every phantom goes from every client, what it holds first");
        mark = w.Host.Game.Count;
        Hand(link, "Dee@bravo", 80, 10);
        Step(w, clock, 1);
        c.Check(S, w.Host.Game.Count == mark && w.World.Phasing == PhaseStanding.Off, "and none is shown after");
    }

    /// <summary>The instance stamp in an object's create or in its delete, as the client compares it.</summary>
    private static ushort InstanceOf(byte[] delete) => BitConverter.ToUInt16(delete, 4);

    /// <summary>
    /// A phantom's other sequence numbers start where the world picks, at random: one shown a phantom that
    /// has moved for other clients cannot tell from them that some other client holds it.
    /// </summary>
    private static void Starts(Checks c)
    {
        var (w, link, clock) = World(before: t => t.World.StampStart = most => most == 0x8000 ? 0x1234 : 0xBEEF);
        Hand(link, "Bob@bravo", 80, 10);
        Step(w, clock);
        var made = Creates(w, Ann).Single();
        var at = w.Host.Game.Count;
        Hub(link, new PhaseStates([State("Bob@bravo", 80.5, 10)]));
        Step(w, clock, 0.01);
        var glide = w.Host.GameTo(Ann, at).Single(g => g.Opcode == PhantomOpcodes.Position).Body;
        c.Check(S, made.Stamps.Take(8).All(s => s == 0xBEEF) && made.Stamps[8] != 0xBEEF
            && BitConverter.ToUInt16(glide, glide.Length - 6) == 0xBEEF + 1 && BitConverter.ToUInt16(glide, glide.Length - 4) == 0xBEEF,
            "a new phantom's sequence numbers start where the world picks, its instance stamp aside, and go on from there");
        var picks = Enumerable.Range(0, 20).Select(_ => TestWorld.Make("alpha", null, () => 0, randomStamps: true).World.StampStart(0x1_0000)).ToList();
        c.Check(S, picks.Distinct().Count() > 10 && picks.All(p => p is >= 0 and < 0x1_0000), "and the world picks them at random");

        // Its one-shot motions are numbered from 1 however the others start: a client just shown it takes one
        // numbered no more than a quarter of their range ahead of none.
        var (w2, link2, clock2) = World(before: t => t.World.StampStart = most => most - 1);
        Hand(link2, "Bob@bravo", 80, 10);
        Step(w2, clock2);
        var at2 = w2.Host.Game.Count;
        Hub(link2, new PhaseStates([State("Bob@bravo", 80, 10, actions: [new PhaseAction(Wave)])]));
        Step(w2, clock2, 0.01);
        var waves = w2.Host.GameTo(Ann, at2).Where(g => g.Opcode == PhantomOpcodes.Motion).Select(g => ReadMotion(g.Body).Motion.ActionStamps).ToList();
        c.Check(S, waves is [[1]], $"a new phantom's first one-shot motion is numbered 1, within reach of a client just shown it, however high its other numbers start ({string.Join(", ", waves.Select(s => string.Join("/", s ?? [])))})");
    }

    /// <summary>The instance stamps phantoms carry.</summary>
    private static void Instances(Checks c)
    {
        ushort Shown(TestWorld w, MemoryLink link, Clock clock)
        {
            Hand(link, "Bob@bravo", 80, 10);
            Step(w, clock);
            var mark = w.Host.Game.Count;
            Hub(link, new PhaseGone([A("Bob@bravo")]));
            Step(w, clock);
            return InstanceOf(w.Host.GameTo(Ann, mark).Single(g => g.Opcode == PhantomOpcodes.Delete).Body);
        }
        var (w1, link1, clock1) = World();
        var stamps = Enumerable.Range(0, 3).Select(_ => Shown(w1, link1, clock1)).ToList();
        c.Check(S, stamps.Zip(stamps.Skip(1)).All(p => (short)(p.Second - p.First) > 0), $"each phantom's instance stamp is newer than the last's ({string.Join(", ", stamps)})");
        c.Check(S, (short)(stamps[0] - unchecked((ushort)1_790_000_000)) is >= 0 and < 10, "and starts from the clock");
        // Another run of the server, a minute later by the clock.
        var later = TestWorld.Make("alpha", new MemoryLink(), () => clock1.Now, phasing: PhaseConfig.Default, unixStart: 1_790_000_060);
        later.Host.Add(Ann, "Ann");
        var link2 = (MemoryLink)later.Link;
        link2.Up(1);
        later.Pump();
        link2.Frame(1, new Welcome(Wire.Protocol, "alpha", "hub test", [new WorldInfo("bravo", "Bravo", true)], [Wire.GlobalRoom], Limits.Default));
        later.World.Dn(Ann, ["on"]);
        Step(later, clock1);
        c.Check(S, (short)(Shown(later, link2, clock1) - stamps[^1]) > 0, "so that one after a restart is newer than any a client had before it");
    }
}
