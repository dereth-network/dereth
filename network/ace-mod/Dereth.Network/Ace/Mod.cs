// The Dereth Network for ACE: links this world to other worlds through a hub, so that its players
// can tell, befriend and talk with characters on other worlds with the unmodified retail client.
//
// ACE's mod loader creates `Dereth.Network.Mod` and calls Initialize once. Initialize never throws
// and never blocks: it reads Settings.json, starts the link on a task of its own, and patches ACE
// one feature at a time, each only if every method it patches is there (see PatchTargets) and its
// own code names nothing this server lacks (see Ready), found out for all of them before any is
// patched. Without a Settings.json, or with one that cannot be used, nothing is patched and the
// world behaves as ACE always does. The character screen's message is the world's own: it is sent
// whenever it is set, even when a network setting keeps the network off. A setting of phasing's that
// cannot be used keeps phasing off, and nothing else.

using System.Diagnostics;
using System.Reflection;
using ACE.Server;
using ACE.Server.Managers;
using ACE.Server.Mods;
using HarmonyLib;

namespace Dereth.Network;

/// <summary>The running network: the world half, its link, its store and its host.</summary>
internal sealed class Runtime
{
    public required NetworkWorld World { get; init; }
    public required HubLink Link { get; init; }
    public required StoreWriter Writer { get; init; }
    public required AceHost Host { get; init; }

    private int started;

    /// <summary>
    /// Starts the link on the world thread's first tick: ACE loads mods before its world exists, and
    /// the link has nothing to say until the world runs.
    /// </summary>
    public void StartLinkOnce()
    {
        if (Interlocked.Exchange(ref started, 1) == 0)
            Link.Start();
    }

    /// <summary>Logs a fault in one place at most once a minute.</summary>
    public void Fault(string where, Exception e) => Mod.Fault(where, e, LogLevel.Error);
}

public sealed class Mod : IHarmonyMod
{
    /// <summary>The mod's own version, as its assembly has it.</summary>
    public static readonly string Version = typeof(Mod).Assembly.GetName().Version?.ToString(3) ?? "unknown";

    private const string HarmonyId = "network.dereth.ace-mod";

    private static Runtime? current;

    internal static Runtime? Current => Volatile.Read(ref current);

    private static string? offReason;

    /// <summary>The error that kept the network off, for `/dn admin`; null when none was logged.</summary>
    internal static string? OffReason => Volatile.Read(ref offReason);

    private static string? screenMessage;

    /// <summary>The character screen's message sent at every login, or null for none.</summary>
    internal static string? ScreenMessage => Volatile.Read(ref screenMessage);

    private static readonly Dictionary<string, long> Faults = new();

    private Harmony? harmony;

    /// <summary>The character screen's patch, apart from the network's: the network stopping leaves it.</summary>
    private Harmony? screenHarmony;

    private const string ScreenHarmonyId = HarmonyId + ".character-screen";

    /// <summary>Logs a fault in one place at most once a minute.</summary>
    internal static void Fault(string where, Exception e, LogLevel level)
    {
        var now = Stopwatch.GetTimestamp();
        lock (Faults)
        {
            if (Faults.TryGetValue(where, out var at) && Stopwatch.GetElapsedTime(at, now) < TimeSpan.FromMinutes(1))
                return;
            Faults[where] = now;
        }
        Log(level, $"{where} failed and was left to ACE: {e.GetType().Name}: {e.Message}");
    }

    public void Initialize()
    {
        try
        {
            Start();
        }
        catch (Exception e)
        {
            Log(LogLevel.Error, $"the network could not start and stays off: {e.GetType().Name}: {e.Message}");
            Stop();
        }
    }

    public void Dispose()
    {
        try
        {
            StopScreenMessage();
            Stop();
        }
        catch (Exception e)
        {
            Log(LogLevel.Error, $"stopping: {e.GetType().Name}: {e.Message}");
        }
    }

    internal static void Log(LogLevel level, string message)
    {
        var line = "[Dereth.Network] " + message;
        if (level == LogLevel.Error && Current is null)
            Volatile.Write(ref offReason, message);
        switch (level)
        {
            case LogLevel.Debug:
                ModManager.Log(line, ModManager.LogLevel.Debug);
                break;
            case LogLevel.Warn:
                ModManager.Log(line, ModManager.LogLevel.Warn);
                break;
            case LogLevel.Error:
                ModManager.Log(line, ModManager.LogLevel.Error);
                break;
            default:
                ModManager.Log(line, ModManager.LogLevel.Info);
                break;
        }
    }

    private void Start()
    {
        var folder = this.GetFolder();
        if (string.IsNullOrEmpty(folder))
            folder = Path.GetDirectoryName(typeof(Mod).Assembly.Location) ?? ".";
        var settingsPath = Path.Combine(folder, "Settings.json");
        if (!File.Exists(settingsPath))
        {
            Log(LogLevel.Info, "no Settings.json beside the mod; the network is off (copy Settings.json.example to start)");
            return;
        }
        var settingsText = File.ReadAllText(settingsPath);
        if (ModSettings.Problem(settingsText) is { } problem)
        {
            Log(LogLevel.Error, problem + "; the network is off");
            return;
        }
        foreach (var note in ModSettings.Notes(settingsText))
            Log(LogLevel.Info, note);
        var settings = ModSettings.FromJson(settingsText);
        StartScreenMessage(settings.ScreenMessage());
        var slug = Text.AsciiLower(settings.Slug.Trim());
        if (!Address.IsNetworkSlug(slug))
        {
            Log(LogLevel.Error, $"Slug \"{slug}\" is not a network slug (2-12 lowercase letters, digits and inner hyphens, not reserved); the network is off");
            return;
        }
        if (!HubUrl.TryLink(settings.HubUrl, slug, settings.AllowLocalWs, out var link, out var why))
        {
            Log(LogLevel.Error, why + "; the network is off");
            return;
        }
        var key = Environment.GetEnvironmentVariable(settings.KeyEnvironmentVariable)?.Trim();
        if (!HubUrl.IsKey(key))
        {
            Log(LogLevel.Error, $"the environment variable {settings.KeyEnvironmentVariable} holds no registry key (drth_...); the network is off");
            return;
        }
        // Where the Global room is carried until the hub keeps a room for the world, and what a hub
        // that keeps none is told: Roleplay unless the file names another, or none.
        RoomSlot? room = RoomSlot.Roleplay;
        if (settings.GlobalRoom is { } named)
        {
            room = null;
            if (!string.IsNullOrWhiteSpace(named))
            {
                if (!RoomSlots.TryParse(named, out var slot))
                {
                    Log(LogLevel.Error, $"GlobalRoom \"{named}\": General, Trade, LFG, Roleplay or empty; the network is off");
                    return;
                }
                room = slot;
            }
        }
        var storePath = Path.IsPathRooted(settings.StorePath) ? settings.StorePath : Path.Combine(folder, settings.StorePath);
        NetworkStore store;
        try
        {
            store = NetworkStore.Load(storePath);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or FormatException)
        {
            // Starting over would give a stand-in id twice; the network stays off until the file is fixed.
            Log(LogLevel.Error, $"the network store {storePath} cannot be read ({e.GetType().Name}); the network is off");
            return;
        }

        var ace = typeof(PlayerManager).Assembly;
        var ready = new Ready();
        if (ready.LacksFor(typeof(IWorldHost)) is { } less)
            Log(LogLevel.Warn, $"this server lacks something the network asks of it, and what needs it will not work: {less}");
        // Players of other worlds where its players stand, as the operator sets it.
        var phasing = settings.Phase();
        if (phasing.Served && ready.LacksFor(typeof(IPhaseHost)) is { } lacks)
            phasing = phasing with { Lacks = lacks };
        var resolved = new Dictionary<string, List<(PatchTarget Target, MethodBase Method)>>();
        // The character screen's is the world's own, patched already; phasing's only on a world that phases.
        var features = Find(ace, PatchTargets.Network(phasing.Served), ready);
        foreach (var found in features)
        {
            if (found.Missing is not null)
                Log(LogLevel.Warn, $"feature {found.Feature} is off: this server has {found.Missing}");
            else
                resolved[found.Feature] = found.Targets;
        }
        if (phasing.Served && PhaseLacks(features) is { } needs)
            phasing = phasing with { Lacks = needs };
        if (!resolved.ContainsKey(PatchTargets.Core))
        {
            Log(LogLevel.Error, "the world tick cannot be patched on this server; the network is off");
            return;
        }
        if (!resolved.ContainsKey(PatchTargets.Names))
        {
            // A local name holding `@` could pass for a character of another world.
            Log(LogLevel.Error, "names holding @ cannot be refused on this server; the network is off");
            return;
        }

        harmony = new Harmony(HarmonyId);
        var on = new List<string>();
        // What phasing cannot go without goes on first, before there is a world half its hooks would tell
        // anything: without all of it phasing stays off, and none of it stays on.
        if (phasing.Served)
        {
            var needed = new List<(string Feature, List<(PatchTarget Target, MethodBase Method)> Targets)>();
            foreach (var feature in PatchTargets.PhaseNeeds)
            {
                if (!resolved.Remove(feature, out var targets))
                    break;
                if (!Apply(harmony, feature, targets))
                {
                    phasing = phasing with { Lacks = $"for feature {feature}: hooks that could not be patched" };
                    break;
                }
                needed.Add((feature, targets));
            }
            if (phasing.Served)
                on.AddRange(needed.Select(n => n.Feature));
            else
                foreach (var (_, targets) in needed)
                    Unapply(harmony, targets);
        }
        if (!phasing.Served)
            foreach (var feature in PatchTargets.PhaseFeatures)
                resolved.Remove(feature);

        var writer = new StoreWriter(storePath, m => Log(LogLevel.Error, m));
        var host = new AceHost();
        var software = $"Dereth.Network {Version} (ACE {SafeAceVersion()})";
        var world = new NetworkWorld(
            new WorldConfig
            {
                Slug = slug,
                GlobalRoom = room,
                GlobalRoomNamed = settings.GlobalRoom is not null,
                MinCharacterAgeSeconds = settings.MinCharacterAgeSeconds,
                Software = software,
                Phasing = phasing,
            },
            store, host, (l, m) => Log(l, m), Monotonic, DateTimeOffset.UtcNow.ToUnixTimeSeconds(), writer.Save);
        var hubLink = new HubLink(link, key!, (l, m) => Log(l, m));
        // `/dn verify` goes to the hub's verification route, over HTTPS, with the world's key.
        var verifyRoute = HubVerify.RouteFor(link);
        world.Verifier = request => HubVerify.SendAsync(VerifyHttp, verifyRoute, key!, request, CancellationToken.None);
        Volatile.Write(ref current, new Runtime { World = world, Link = hubLink, Writer = writer, Host = host });

        foreach (var (feature, targets) in resolved)
        {
            if (Apply(harmony, feature, targets))
                on.Add(feature);
            else if (feature is PatchTargets.Core or PatchTargets.Names)
            {
                Log(LogLevel.Error, $"feature {feature} could not be patched; the network is off");
                Stop();
                return;
            }
        }
        if (on.Contains(PatchTargets.Verify))
        {
            // The hub's challenge, heard on the game port, is answered over HTTPS with the same key.
            var answerRoute = HubVerify.AnswerRouteFor(verifyRoute);
            world.Answerer = nonce => HubVerify.AnswerAsync(VerifyHttp, answerRoute, key!, nonce, CancellationToken.None);
        }
        else
            Log(LogLevel.Warn, "the hub's challenge cannot be heard on this server's game port: @dn verify cannot verify this world in game");
        if ((phasing.Wrong ?? phasing.Lacks) is { } offWhy)
            Log(LogLevel.Error, $"phasing stays off: {offWhy}");
        if (phasing.Served && !on.Contains(PatchTargets.PhaseMotions))
            Log(LogLevel.Warn, "this world's players are seen in other worlds without the emotes they begin or the casts the world plays for them");
        if (phasing.Served && !on.Contains(PatchTargets.PhaseJumps))
            Log(LogLevel.Warn, "this world's players are seen in other worlds without their jumps");
        if (phasing.Served && !on.Contains(PatchTargets.PhaseEffects))
            Log(LogLevel.Warn, "this world's players are seen in other worlds without the effects and sounds it plays on them");
        if (phasing.Served && !on.Contains(PatchTargets.PhaseResend))
            Log(LogLevel.Warn, "a client that lacks a player of another world it was shown cannot ask for it again on this server");
        if (phasing.Served && !on.Contains(PatchTargets.PhaseSpeech))
            Log(LogLevel.Warn, "this world's players are not heard in other worlds: their local lines cannot be taken from this server");
        if (!on.Contains(PatchTargets.GlobalRoom))
        {
            // A room this world could hear but not speak in is not carried at all, whatever the hub says.
            Log(LogLevel.Warn, "neither the Global room nor a room for Discord is carried: their lines cannot be taken from this server's chat");
            world.Config.RoomsOff = true;
        }
        Log(LogLevel.Info, $"on as {slug}, linking to {link.GetLeftPart(UriPartial.Authority)} once the world runs; features: {string.Join(", ", on)}; " +
            $"the Global room carried in {(world.GlobalSlot is RoomSlot s ? RoomSlots.Name(s) : "no room")} until the hub says otherwise; " +
            $"rooms mirrored into Discord as the hub says: {(world.MirroredSlots.Count == 0 ? "none yet" : string.Join(", ", world.MirroredSlots.Select(RoomSlots.Name)))}; " +
            (phasing.Served && !store.PhasingOff
                ? $"players of other worlds shown where they stand, at most {phasing.Most} to a player"
                    + (phasing.OffBlocks.Count == 0 ? "" : $", but in {phasing.OffBlocks.Count} block(s) kept out")
                : phasing.Served ? "players of other worlds not shown until `dn admin phase on`"
                : "players of other worlds not shown (Phasing is off)"));
    }

    /// <summary>
    /// The client `/dn verify` and the answer to the hub's challenge call the hub with: no redirects,
    /// and a bounded wait, longer than the hub holds a verification while it looks the world's host
    /// up and waits for the answer.
    /// </summary>
    private static readonly HttpClient VerifyHttp = new(new SocketsHttpHandler { AllowAutoRedirect = false })
    {
        Timeout = TimeSpan.FromSeconds(60),
    };

    private static double Monotonic() => Stopwatch.GetTimestamp() / (double)Stopwatch.Frequency;

    private static string SafeAceVersion()
    {
        try
        {
            return ServerBuildInfo.GetServerVersion().ToString();
        }
        catch (Exception)
        {
            return "unknown";
        }
    }

    private static MethodInfo HookNamed(string name) =>
        typeof(Patches).GetMethod(name, BindingFlags.Public | BindingFlags.Static) ?? throw new MissingMethodException(nameof(Patches), name);

    private static HarmonyMethod? Hook(string? name) => name is null ? null : new HarmonyMethod(HookNamed(name));

    /// <summary>
    /// What keeps phasing off on a server, of `found`, the features as it has them: the feature phasing
    /// cannot go without (<see cref="PatchTargets.PhaseNeeds"/>), the first of them that is off; null when
    /// none is.
    /// </summary>
    internal static string? PhaseLacks(IEnumerable<Found> found) =>
        PatchTargets.PhaseNeeds.Select(n => found.FirstOrDefault(f => f.Feature == n) is { Missing: { } missing } ? $"for feature {n}: {missing}" : null)
            .FirstOrDefault(l => l is not null);

    /// <summary>One feature's targets as this server has them, or what it is missing that keeps the feature off.</summary>
    internal sealed record Found(string Feature, List<(PatchTarget Target, MethodBase Method)> Targets, string? Missing);

    /// <summary>
    /// Each of `features` as the server `ace` can have it: whether every method it patches is there,
    /// and whether its hooks, and what of the mod they lead to, name only what the server has.
    /// </summary>
    internal static List<Found> Find(Assembly ace, IEnumerable<string> features, Ready ready)
    {
        var all = new List<Found>();
        foreach (var feature in features)
        {
            var targets = new List<(PatchTarget, MethodBase)>();
            var missing = new List<string>();
            foreach (var t in PatchTargets.Of(feature))
            {
                if (PatchTargets.Resolve(ace, t, out var reason) is { } m)
                    targets.Add((t, m));
                else
                    missing.Add(reason);
                foreach (var name in new[] { t.Prefix, t.Postfix })
                    if (name is not null && ready.Lacks(HookNamed(name)) is { } lacks)
                        missing.Add($"not all that {name} needs ({lacks})");
            }
            all.Add(new Found(feature, targets, missing.Count == 0 ? null : string.Join("; ", missing)));
        }
        return all;
    }

    /// <summary>Patches every target of one feature with `h`, or none of them.</summary>
    private static bool Apply(Harmony h, string feature, List<(PatchTarget Target, MethodBase Method)> targets)
    {
        var done = new List<(PatchTarget Target, MethodBase Method)>();
        try
        {
            foreach (var (t, m) in targets)
            {
                h.Patch(m, prefix: Hook(t.Prefix), postfix: Hook(t.Postfix));
                done.Add((t, m));
            }
            return true;
        }
        catch (Exception e)
        {
            Log(LogLevel.Warn, $"feature {feature} is off: patching failed ({e.GetType().Name}: {e.Message})");
            Unapply(h, done);
            return false;
        }
    }

    /// <summary>The hooks `done` put on, taken off again; only those, for another feature's may be on the same method.</summary>
    private static void Unapply(Harmony h, List<(PatchTarget Target, MethodBase Method)> done)
    {
        foreach (var (t, m) in done)
        {
            try
            {
                foreach (var name in new[] { t.Prefix, t.Postfix })
                    if (name is not null)
                        h.Unpatch(m, HookNamed(name));
            }
            catch (Exception)
            {
                // Left as it is; the hooks pass everything to ACE once the network stops.
            }
        }
    }

    /// <summary>
    /// The character screen's message, when one is set: sent after the character list at every
    /// login whether or not the network starts, as it is the world's own.
    /// </summary>
    private void StartScreenMessage(string? text)
    {
        if (text is null)
            return;
        var found = Find(typeof(PlayerManager).Assembly, [PatchTargets.CharacterScreen], new Ready())[0];
        if (found.Missing is not null)
        {
            Log(LogLevel.Warn, $"feature {found.Feature} is off: this server has {found.Missing}; the character screen's message is not sent");
            return;
        }
        Volatile.Write(ref screenMessage, text);
        screenHarmony = new Harmony(ScreenHarmonyId);
        if (Apply(screenHarmony, found.Feature, found.Targets))
            Log(LogLevel.Info, "the character screen's message is sent at every login");
        else
            StopScreenMessage();
    }

    private void StopScreenMessage()
    {
        Volatile.Write(ref screenMessage, null);
        try
        {
            screenHarmony?.UnpatchAll(ScreenHarmonyId);
        }
        catch (Exception e)
        {
            Log(LogLevel.Warn, $"unpatching the character screen's message: {e.GetType().Name}: {e.Message}");
        }
        screenHarmony = null;
    }

    /// <summary>
    /// Stops without waiting on the network: the link closes on its own task. The world may run on (a
    /// restart of the mod), so the players of other worlds go from its players' clients first.
    /// </summary>
    private void Stop()
    {
        var r = Current;
        try
        {
            r?.World.PhaseEnd();
        }
        catch (Exception e)
        {
            Log(LogLevel.Error, $"taking players of other worlds down: {e.GetType().Name}: {e.Message}");
        }
        Volatile.Write(ref current, null);
        try
        {
            harmony?.UnpatchAll(HarmonyId);
        }
        catch (Exception e)
        {
            Log(LogLevel.Warn, $"unpatching: {e.GetType().Name}: {e.Message}");
        }
        harmony = null;
        if (r is null)
            return;
        r.Link.Stop();
        try
        {
            r.World.SaveNow();
            // The store is small; a short wait lets the last change reach the disk at shutdown.
            r.Writer.Flush(TimeSpan.FromSeconds(2));
        }
        catch (Exception e)
        {
            Log(LogLevel.Error, $"saving the network store at stop: {e.GetType().Name}: {e.Message}");
        }
    }
}
