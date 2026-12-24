// Applies every hook of the built mod to the ACE method it patches, with the server's own Harmony,
// in a process that loads ACE's assemblies and runs none of ACE: it shows each patch can be made on
// this runtime, then takes them all off again. Every hook is one the mod applies on a world that
// phases (a world that does not leaves phasing's out).
//
// Then it asks the mod, as it does when it starts, what a server lacks that it needs: of this server,
// nothing; and of copies of it in memory, each with one member under another name, as a fork may have
// it, exactly the features that need that member, found out before anything is patched.
//
// Then it has the mod let go of all that a player had selected, as it does when the player selects a
// player of another world; and asks it, of a player ACE has online, whether ACE shows that player to
// nobody around it, for each way ACE has of hiding one.
//
// Last, it has ACE handle each request that can name a player, with the mod's hooks on, for a player
// of another world and for anything else: what the network is asked, what of ACE's the request leads
// to, and what the client is sent. What they lead to is written down instead of run. A request that
// names a player of another world is ACE's as for an id it has no object for, and the network is asked
// after it; examining or selecting one is the network's.
//
// Usage: Dereth.Network.PatchApply --ace <ACE server folder> --mod <the built Dereth.Network.dll>

using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.Metadata.Ecma335;
using System.Reflection.PortableExecutable;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Loader;

string? ace = null, mod = null;
for (var i = 0; i + 1 < args.Length; i += 2)
{
    if (args[i] == "--ace")
        ace = Path.GetFullPath(args[i + 1]);
    else if (args[i] == "--mod")
        mod = Path.GetFullPath(args[i + 1]);
}
if (ace is null || mod is null)
{
    Console.WriteLine("usage: Dereth.Network.PatchApply --ace <ACE server folder> --mod <Dereth.Network.dll>");
    return 2;
}
AssemblyLoadContext.Default.Resolving += (ctx, name) =>
{
    var f = Path.Combine(ace, name.Name + ".dll");
    return File.Exists(f) ? ctx.LoadFromAssemblyPath(f) : null;
};
var failed = Dereth.Network.PatchApply.Apply.Run(ace, mod);
failed += Dereth.Network.PatchApply.Forks.Run(ace, mod);
failed += Dereth.Network.PatchApply.Selection.Run(ace, mod);
failed += Dereth.Network.PatchApply.Hidden.Run(ace, mod);
failed += Dereth.Network.PatchApply.Requests.Run(ace, mod);
Console.WriteLine(failed == 0 ? "all checks passed" : $"{failed} check(s) failed");
return failed == 0 ? 0 : 1;

namespace Dereth.Network.PatchApply
{
    internal static class Apply
    {
        /// <summary>Every hook applied and taken off again; how many could not be.</summary>
        [MethodImpl(MethodImplOptions.NoInlining)]
        public static int Run(string ace, string mod)
        {
            var server = AssemblyLoadContext.Default.LoadFromAssemblyPath(Path.Combine(ace, "ACE.Server.dll"));
            var hooks = AssemblyLoadContext.Default.LoadFromAssemblyPath(mod).GetType("Dereth.Network.Patches")
                ?? throw new InvalidOperationException("no Dereth.Network.Patches in " + mod);
            var harmony = new HarmonyLib.Harmony("network.dereth.ace-mod.patch-check");
            int applied = 0, failed = 0;
            // What the mod patches on a world that phases: the network's features and the character screen's.
            var phasing = PatchTargets.Network(phasing: true).Append(PatchTargets.CharacterScreen).ToHashSet();
            foreach (var t in PatchTargets.All)
            {
                if (!phasing.Contains(t.Feature))
                {
                    Console.WriteLine($"FAILED {t.Feature}: {t}: the mod never patches it");
                    failed++;
                    continue;
                }
                var original = PatchTargets.Resolve(server, t, out var why);
                if (original is null)
                {
                    Console.WriteLine($"FAILED {t.Feature}: {t}: {why}");
                    failed++;
                    continue;
                }
                HarmonyLib.HarmonyMethod? Hook(string? name) =>
                    name is null ? null : new HarmonyLib.HarmonyMethod(hooks.GetMethod(name, BindingFlags.Public | BindingFlags.Static)
                        ?? throw new MissingMethodException("Dereth.Network.Patches", name));
                try
                {
                    harmony.Patch(original, prefix: Hook(t.Prefix), postfix: Hook(t.Postfix));
                    var info = HarmonyLib.Harmony.GetPatchInfo(original);
                    var ok = (t.Prefix is null || info?.Prefixes.Any(p => p.PatchMethod.Name == t.Prefix) == true)
                        && (t.Postfix is null || info?.Postfixes.Any(p => p.PatchMethod.Name == t.Postfix) == true);
                    Console.WriteLine($"{(ok ? "patched" : "FAILED")} {t.Feature}: {t}");
                    if (ok)
                        applied++;
                    else
                        failed++;
                }
                catch (Exception e)
                {
                    Console.WriteLine($"FAILED {t.Feature}: {t}: {e.GetType().Name}: {e.Message}");
                    failed++;
                }
            }
            harmony.UnpatchAll(harmony.Id);
            var left = PatchTargets.All.Select(t => PatchTargets.Resolve(server, t, out _)).Where(m => m is not null)
                .Count(m => HarmonyLib.Harmony.GetPatchInfo(m!) is { } i && (i.Prefixes.Count > 0 || i.Postfixes.Count > 0));
            Console.WriteLine($"{applied} patched, {failed} failed; {left} still patched after unpatching");
            return failed + left;
        }
    }

    /// <summary>What the mod finds a server lacks: this one, and forks of it.</summary>
    internal static class Forks
    {
        /// <summary>
        /// A fork: a type, or its members of one name, under another, the features the mod must find off
        /// for it, and whether the mod must find it lacks something asked of a server for the network
        /// itself, or for phasing.
        /// </summary>
        private sealed record Fork(string Type, string? Member, string[] Off, bool Network = false, bool Phasing = false)
        {
            public override string ToString() => "a server without " + Type + (Member is null ? "" : "." + Member);
        }

        private static readonly Fork[] All =
        [
            // A method a hook goes on.
            new("ACE.Server.Managers.PlayerManager", "Tick", [PatchTargets.Core]),
            new("ACE.Server.WorldObjects.Player", "Teleport", [PatchTargets.PhaseTeleports]),
            // What only the code of a hook names, or something the hook leads to.
            new("ACE.Server.Network.GameMessages.GameMessage", "get_Data", [PatchTargets.Friends, PatchTargets.PhaseEffects]),
            new("ACE.Server.Entity.Motion", "MovementType", [PatchTargets.PhaseMotions]),
            // The answers to a request naming a player of another world, which phasing cannot go without.
            new("ACE.Server.WorldObjects.Player", "HandleActionIdentifyObject", [PatchTargets.Phasing], Phasing: true),
            new("ACE.Server.Network.GameAction.Actions.GameActionFellowshipRecruit", null, [PatchTargets.Phasing], Phasing: true),
            // Features of their own, whose loss phasing goes on without.
            new("ACE.Server.Network.GameEvent.Events.GameEventFriendsListUpdate", "WriteEventBody", [PatchTargets.Friends]),
            new("ACE.Server.Network.GameAction.Actions.GameActionJump", null, [PatchTargets.PhaseJumps]),
            // What phasing cannot go without: where a client says its player is, and its logins and logouts.
            new("ACE.Server.Network.GameAction.Actions.GameActionAutonomousPosition", null, [PatchTargets.PhasePlaces], Phasing: true),
            new("ACE.Server.Managers.PlayerManager", "SwitchPlayerFromOfflineToOnline", [PatchTargets.Friends, PatchTargets.PhasePlaces], Phasing: true),
            // What the mod asks of a server for phasing.
            new("ACE.Server.Managers.LandblockManager", "IsLoaded", [], Phasing: true),
            new("ACE.Server.Physics.Common.LandCell", null, [], Phasing: true),
            new("ACE.Server.Physics.Common.ObjCell", "RestrictionObj", [], Phasing: true),
            // And for the network itself.
            new("ACE.Server.WorldObjects.Player", "HandleActionAddFriend", [], Network: true),
        ];

        /// <summary>How many of them, or this server, the mod finds something else of.</summary>
        public static int Run(string ace, string mod)
        {
            var file = File.ReadAllBytes(Path.Combine(ace, "ACE.Server.dll"));
            var failed = Finds("this server", mod, file, [], network: false, phasing: false) ? 0 : 1;
            foreach (var fork in All)
                failed += Finds(fork.ToString(), mod, Renamed(file, fork.Type, fork.Member), fork.Off, fork.Network, fork.Phasing) ? 0 : 1;
            return failed;
        }

        /// <summary>Whether the mod finds exactly the features `off` to be off on `server`, and that it lacks something for the network itself, or for phasing, just when `network` or `phasing` says so.</summary>
        private static bool Finds(string what, string mod, byte[] server, string[] off, bool network, bool phasing)
        {
            const BindingFlags any = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.Instance;
            var context = new ForkContext(server);
            var its = context.LoadFromAssemblyPath(mod);
            Type Of(string name) => its.GetType("Dereth.Network." + name, throwOnError: true)!;
            object? Call(string type, string method, object? on, params object?[] with) =>
                (Of(type).GetMethod(method, any) ?? throw new MissingMethodException(type, method)).Invoke(on, with);
            var ready = Activator.CreateInstance(Of("Ready"), nonPublic: true);
            var features = PatchTargets.Network(phasing: true).Append(PatchTargets.CharacterScreen).ToList();
            var ace = context.LoadFromAssemblyName(new AssemblyName("ACE.Server"));
            var missing = new SortedDictionary<string, string>(StringComparer.Ordinal);
            var all = Call("Mod", "Find", null, ace, features, ready)!;
            foreach (var found in (System.Collections.IEnumerable)all)
                if (Of("Mod").GetNestedType("Found", any)!.GetProperty("Missing")!.GetValue(found) is string lacks)
                    missing[(string)Of("Mod").GetNestedType("Found", any)!.GetProperty("Feature")!.GetValue(found)!] = lacks;
            // Phasing stays off for what the server lacks of what phasing asks of it, and for a feature it cannot go without.
            var (forNetwork, forPhasing) = ((string?)Call("Ready", "LacksFor", ready, Of("IWorldHost")),
                (string?)Call("Ready", "LacksFor", ready, Of("IPhaseHost")) ?? (string?)Call("Mod", "PhaseLacks", null, all));
            var ok = missing.Keys.SequenceEqual(off.Order(StringComparer.Ordinal)) && forNetwork is not null == network && forPhasing is not null == phasing;
            Console.WriteLine($"{(ok ? "ok    " : "FAILED")} {what}: {(missing.Count == 0 && forNetwork is null && forPhasing is null ? "lacks nothing" : "")}");
            foreach (var (feature, lacks) in missing)
                Console.WriteLine($"         feature {feature} is off: it has {lacks}");
            if (forNetwork is not null)
                Console.WriteLine($"         for the network: {forNetwork}");
            if (forPhasing is not null)
                Console.WriteLine($"         phasing is off: {forPhasing}");
            return ok;
        }

        /// <summary>
        /// The server's file with a type, or each of its members of one name, under another: the name
        /// without its first letter, which the file holds already.
        /// </summary>
        private static byte[] Renamed(byte[] file, string type, string? member)
        {
            var fork = (byte[])file.Clone();
            using var pe = new PEReader(new MemoryStream(file));
            var m = pe.GetMetadataReader();
            var start = pe.PEHeaders.MetadataStartOffset;
            var wide = m.GetHeapSize(HeapIndex.String) > ushort.MaxValue;
            // A row's name is where in the file's names it starts: one farther drops its first letter.
            void Rename(TableIndex table, int row, int nameAt)
            {
                var at = start + m.GetTableMetadataOffset(table) + (row - 1) * m.GetTableRowSize(table) + nameAt;
                if (wide)
                    BitConverter.TryWriteBytes(fork.AsSpan(at), BitConverter.ToUInt32(fork, at) + 1);
                else
                    BitConverter.TryWriteBytes(fork.AsSpan(at), (ushort)(BitConverter.ToUInt16(fork, at) + 1));
            }
            var renamed = 0;
            foreach (var handle in m.TypeDefinitions)
            {
                var t = m.GetTypeDefinition(handle);
                if (m.GetString(t.Namespace) + "." + m.GetString(t.Name) != type)
                    continue;
                if (member is null)
                {
                    Rename(TableIndex.TypeDef, MetadataTokens.GetRowNumber(handle), 4);
                    renamed++;
                    continue;
                }
                foreach (var h in t.GetMethods().Where(h => m.GetString(m.GetMethodDefinition(h).Name) == member))
                {
                    Rename(TableIndex.MethodDef, MetadataTokens.GetRowNumber(h), 8);
                    renamed++;
                }
                foreach (var h in t.GetFields().Where(h => m.GetString(m.GetFieldDefinition(h).Name) == member))
                {
                    Rename(TableIndex.Field, MetadataTokens.GetRowNumber(h), 2);
                    renamed++;
                }
            }
            return renamed > 0 ? fork : throw new InvalidOperationException($"no {type}.{member} to rename");
        }

        /// <summary>The mod beside one copy of the server's own assembly, and all else as this process has it.</summary>
        private sealed class ForkContext(byte[] server) : AssemblyLoadContext("a fork of the server")
        {
            private Assembly? loaded;

            protected override Assembly? Load(AssemblyName name) =>
                name.Name == "ACE.Server" ? loaded ??= LoadFromStream(new MemoryStream(server)) : null;
        }
    }

    internal static class Selection
    {
        /// <summary>What ACE keeps of what a player selected, by its operators' commands' names for it.</summary>
        private static readonly string[] Kept = ["HealthQueryTarget", "ManaQueryTarget", "RequestedAppraisalTarget", "CurrentAppraisalTarget"];

        [MethodImpl(MethodImplOptions.NoInlining)]
        public static int Run(string ace, string mod)
        {
            const BindingFlags any = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.Instance;
            var type = AssemblyLoadContext.Default.LoadFromAssemblyPath(Path.Combine(ace, "ACE.Server.dll")).GetType("ACE.Server.WorldObjects.Player", throwOnError: true)!;
            // A player as ACE makes one takes a database; what is kept of a selection does not.
            var player = RuntimeHelpers.GetUninitializedObject(type);
            var kept = Kept.Select(name => type.GetProperty(name, any) ?? throw new MissingMemberException(type.FullName, name)).ToList();
            foreach (var p in kept)
                p.SetValue(player, 0x7000_0001u);
            var had = kept.Count(p => p.GetValue(player) is 0x7000_0001u);
            AssemblyLoadContext.Default.LoadFromAssemblyPath(mod).GetType("Dereth.Network.Patches", throwOnError: true)!.GetMethod("LetGo", any)!.Invoke(null, [player]);
            var ok = had == Kept.Length && kept.All(p => p.GetValue(player) is null);
            Console.WriteLine($"{(ok ? "ok    " : "FAILED")} selecting a player of another world lets go of what was selected and examined before");
            return ok ? 0 : 1;
        }
    }

    /// <summary>Whether the mod finds a player ACE has online hidden from the players around it, as phasing asks it.</summary>
    internal static class Hidden
    {
        private const uint Who = 0x5000_0042;

        [MethodImpl(MethodImplOptions.NoInlining)]
        public static int Run(string ace, string mod)
        {
            const BindingFlags any = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.Instance;
            var server = AssemblyLoadContext.Default.LoadFromAssemblyPath(Path.Combine(ace, "ACE.Server.dll"));
            var entity = AssemblyLoadContext.Default.LoadFromAssemblyPath(Path.Combine(ace, "ACE.Entity.dll"));
            var its = AssemblyLoadContext.Default.LoadFromAssemblyPath(mod);
            Type Of(Assembly from, string name) => from.GetType(name, throwOnError: true)!;
            void Set(object on, string member, object? value)
            {
                for (var type = on.GetType(); type is not null; type = type.BaseType)
                    if ((type.GetField($"<{member}>k__BackingField", any | BindingFlags.DeclaredOnly) ?? type.GetField(member, any | BindingFlags.DeclaredOnly)) is { } field)
                    {
                        field.SetValue(on, value);
                        return;
                    }
                throw new MissingFieldException(on.GetType().FullName, member);
            }
            var (playerType, propertyBool, propertyInt, physicsState) = (Of(server, "ACE.Server.WorldObjects.Player"),
                Of(entity, "ACE.Entity.Enum.Properties.PropertyBool"), Of(entity, "ACE.Entity.Enum.Properties.PropertyInt"), Of(entity, "ACE.Entity.Enum.PhysicsState"));
            // A player as ACE makes one takes a database; what ACE keeps of how it is drawn does not.
            var player = RuntimeHelpers.GetUninitializedObject(playerType);
            var bools = (System.Collections.IDictionary)Activator.CreateInstance(typeof(Dictionary<,>).MakeGenericType(propertyBool, typeof(bool)))!;
            var ints = (System.Collections.IDictionary)Activator.CreateInstance(typeof(Dictionary<,>).MakeGenericType(propertyInt, typeof(int)))!;
            var biota = Activator.CreateInstance(Of(entity, "ACE.Entity.Models.Biota"))!;
            biota.GetType().GetProperty("PropertiesBool")!.SetValue(biota, bools);
            biota.GetType().GetProperty("PropertiesInt")!.SetValue(biota, ints);
            var physics = RuntimeHelpers.GetUninitializedObject(Of(server, "ACE.Server.Physics.PhysicsObj"));
            Set(player, "Guid", Activator.CreateInstance(playerType.GetProperty("Guid")!.PropertyType, Who));
            Set(player, "Biota", biota);
            Set(player, "BiotaDatabaseLock", new ReaderWriterLockSlim());
            Set(player, "PhysicsObj", physics);
            var online = (System.Collections.IDictionary)Of(server, "ACE.Server.Managers.PlayerManager").GetField("onlinePlayers", any)!.GetValue(null)!;
            var host = Activator.CreateInstance(Of(its, "Dereth.Network.AceHost"), nonPublic: true)!;
            bool Unseen() => (bool)host.GetType().GetMethod("Unseen")!.Invoke(host, [Who])!;
            void Drawn(string state) => physics.GetType().GetField("State")!.SetValue(physics, Enum.Parse(physicsState, state));
            var failed = 0;
            void Case(string what, bool unseen, Action how)
            {
                bools.Clear();
                ints.Clear();
                Drawn("Gravity");
                playerType.GetProperty("Teleporting")!.SetValue(player, false);
                online[Who] = player;
                how();
                var ok = Unseen() == unseen;
                Console.WriteLine($"{(ok ? "ok    " : "FAILED")} {what}: {(unseen ? "seen by no other world" : "seen in other worlds")}");
                failed += ok ? 0 : 1;
            }
            void Cloak(int status) => ints[Enum.Parse(propertyInt, "CloakStatus")] = status;
            try
            {
                Case("a player as any", false, () => { });
                Case("cloaked", true, () => Cloak(2));
                Case("disguised as a creature", true, () => Cloak(4));
                Case("cloaked as a player, seen as one", false, () => Cloak(3));
                Case("the cloak off", false, () => Cloak(1));
                Case("made invisible", true, () => bools[Enum.Parse(propertyBool, "Visibility")] = true);
                Case("undrawn", true, () => bools[Enum.Parse(propertyBool, "NoDraw")] = true);
                Case("its body hidden", true, () => Drawn("Hidden"));
                Case("its body cloaked", true, () => Drawn("Cloaked"));
                Case("in portal space, where ACE hides every player's body", false, () =>
                {
                    Drawn("Hidden");
                    playerType.GetProperty("Teleporting")!.SetValue(player, true);
                });
                Case("cloaked in portal space", true, () =>
                {
                    Cloak(2);
                    playerType.GetProperty("Teleporting")!.SetValue(player, true);
                });
                Case("not in the world", true, () => online.Remove(Who));
            }
            finally
            {
                online.Remove(Who);
            }
            return failed;
        }
    }

    /// <summary>The requests that can name a player: of a player of another world, and of anything else.</summary>
    internal static class Requests
    {
        private const uint Asker = 0x5000_0001, Phantom = 0x6000_0001, Other = 0x6000_0002, Someone = 0x5000_0009, Item = 0x8000_0001;

        private const string Actions = "ACE.Server.Network.GameAction.Actions.GameAction";

        /// <summary>
        /// A request: its handler; what its message holds before and after the one it names; what of
        /// ACE's the handler leads to, for the id it names (`{0}`); and, for one the network answers
        /// itself when it names a player of another world, what comes of it then.
        /// </summary>
        private sealed record Request(string Handler, uint[] Before, uint[] After, string Leads, string[]? Network = null)
        {
            public byte[] Naming(uint target) =>
                new uint[] { 0 }.Concat(Before).Append(target).Concat(After).SelectMany(BitConverter.GetBytes).ToArray();

            public string LeadsFor(uint target) => string.Format(System.Globalization.CultureInfo.InvariantCulture, Leads, $"{target:X}");
        }

        /// <summary>What a player had selected and examined is let go of, as ACE does it.</summary>
        private static readonly string[] LetGo = ["HandleActionQueryHealth(0)", "HandleActionQueryItemMana(0)", "HandleActionIdentifyObject(0)"];

        private static readonly Request[] All =
        [
            new("UseItem", [], [], "HandleActionUseItem({0})"),
            new("UseWithTarget", [Item], [], "HandleActionUseWithTarget(80000001, {0})"),
            new("GiveObjectRequest", [], [Item, 1], "HandleActionGiveObjectRequest({0}, 80000001, 1)"),
            new("TargetedMeleeAttack", [], [2, 0], "HandleActionTargetedMeleeAttack({0}, 2, 0)"),
            new("TargetedMissileAttack", [], [2, 0], "HandleActionTargetedMissileAttack({0}, 2, 0)"),
            new("MagicCastTargetedSpell", [], [0x1B], "HandleActionCastTargetedSpell({0}, 1B, nothing)"),
            new("OpenTradeNegotiations", [], [], "HandleActionOpenTradeNegotiations({0}, True)"),
            new("FellowshipRecruit", [], [], "FellowshipRecruit(nothing)"),
            new("AllegianceSwearAllegiance", [], [], "HandleActionSwearAllegiance({0})"),
            new("IdentifyObject", [], [], "HandleActionIdentifyObject({0})", LetGo),
            new("QueryHealth", [], [], "HandleActionQueryHealth({0})", [.. LetGo, "GameEventUpdateHealth(60000001, 3F800000)"]),
        ];

        /// <summary>What happened, in its order.</summary>
        private static readonly List<string> Happened = [];

        [MethodImpl(MethodImplOptions.NoInlining)]
        public static int Run(string ace, string mod)
        {
            const BindingFlags any = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.Instance;
            var server = AssemblyLoadContext.Default.LoadFromAssemblyPath(Path.Combine(ace, "ACE.Server.dll"));
            var its = AssemblyLoadContext.Default.LoadFromAssemblyPath(mod);
            Type Of(Assembly from, string name) => from.GetType(name, throwOnError: true)!;
            void Set(object on, string property, object? value)
            {
                for (var type = on.GetType(); type is not null; type = type.BaseType)
                    if (type.GetField($"<{property}>k__BackingField", any | BindingFlags.DeclaredOnly) is { } field)
                    {
                        field.SetValue(on, value);
                        return;
                    }
                throw new MissingFieldException(on.GetType().FullName, property);
            }
            var harmony = new HarmonyLib.Harmony("network.dereth.ace-mod.request-check");
            HarmonyLib.HarmonyMethod Mine(string name) => new(typeof(Requests).GetMethod(name, any)!);
            var (player, network, world) = (Of(server, "ACE.Server.WorldObjects.Player"), Of(server, "ACE.Server.Network.NetworkSession"), Of(its, "Dereth.Network.NetworkWorld"));
            var current = Of(its, "Dereth.Network.Mod").GetField("current", any)!;
            var failed = 0;
            try
            {
                // The mod's hooks on ACE's handlers; and beyond them, on both sides, the names of what is called.
                HarmonyLib.HarmonyMethod? Hook(string? name) => name is null ? null : new(Of(its, "Dereth.Network.Patches").GetMethod(name)!);
                foreach (var t in PatchTargets.Of(PatchTargets.Phasing))
                {
                    harmony.Patch(PatchTargets.Resolve(server, t, out _), prefix: Hook(t.Prefix), postfix: Hook(t.Postfix));
                    if (!All.Any(r => Actions + r.Handler == t.Type))
                    {
                        Console.WriteLine($"FAILED nothing checks what comes of {t}");
                        failed++;
                    }
                }
                foreach (var name in new[] { "RefusePhantom", "AppraisePhantom", "Selected" })
                    harmony.Patch(world.GetMethod(name, any), prefix: Mine(nameof(Ask)));
                foreach (var name in All.Select(r => r.Leads.Split('(')[0]).Append("HandleActionQueryItemMana").Distinct())
                    harmony.Patch(player.GetMethod(name, any), prefix: Mine(nameof(Lead)));
                harmony.Patch(network.GetMethods(any).Single(m => m.Name == "EnqueueSend" && m.GetParameters() is [{ ParameterType: { IsArray: true } p }] && p.GetElementType()!.Name == "GameMessage"),
                    prefix: Mine(nameof(Send)));

                // A player as ACE makes one takes a database, and the network a hub; who it is, and that it runs, do not.
                var asker = RuntimeHelpers.GetUninitializedObject(player);
                Set(asker, "Guid", Activator.CreateInstance(player.GetProperty("Guid")!.PropertyType, Asker));
                var session = RuntimeHelpers.GetUninitializedObject(Of(server, "ACE.Server.Network.Session"));
                Set(session, "Player", asker);
                Set(session, "Network", RuntimeHelpers.GetUninitializedObject(network));
                var running = RuntimeHelpers.GetUninitializedObject(Of(its, "Dereth.Network.Runtime"));
                Set(running, "World", RuntimeHelpers.GetUninitializedObject(world));
                current.SetValue(null, running);

                foreach (var r in All)
                {
                    List<string> Comes(uint target)
                    {
                        Happened.Clear();
                        var message = Activator.CreateInstance(Of(server, "ACE.Server.Network.ClientMessage"), r.Naming(target));
                        Of(server, Actions + r.Handler).GetMethod("Handle")!.Invoke(null, [message, session]);
                        return [.. Happened];
                    }
                    var (refused, taken) = (Comes(Phantom), Comes(Other));
                    var ok = r.Network is { } answer
                        ? refused.SequenceEqual(answer.Prepend("asked of 60000001 for 50000001"))
                            && taken.SequenceEqual(["asked of 60000002 for 50000001", r.LeadsFor(Other)])
                        : refused.SequenceEqual([r.LeadsFor(Phantom), "asked of 60000001 for 50000001"])
                            && taken.SequenceEqual([r.LeadsFor(Other), "asked of 60000002 for 50000001"]) && Comes(Someone).SequenceEqual([r.LeadsFor(Someone)]);
                    Console.WriteLine($"{(ok ? "ok    " : "FAILED")} {r.Handler}: " + (r.Network is null
                        ? "ACE's as it was sent, a player of another world as an id it has no object for, and the network asked after it of one that may be one"
                        : "the network's when it names a player of another world, and ACE's as it was sent for anything else"));
                    if (ok)
                        continue;
                    failed++;
                    Console.WriteLine($"         a player of another world: {string.Join("; ", refused)}");
                    Console.WriteLine($"         anything else: {string.Join("; ", taken)}");
                }

                // A use while the player trades, which ACE's own handler fails on for an id it has no object
                // for: answered as ACE answers a use of any other object it does not find, then the network asked.
                // By its setter: a field of the player's own, set from here, would start ACE's player type, which needs a database.
                var tradesNow = player.GetProperty("IsTrading", any)!;
                tradesNow.SetValue(asker, true);
                foreach (var name in new[] { "StopExistingMoveToChains", "SendUseDoneEvent" })
                    harmony.Patch(player.GetMethod(name, any), prefix: Mine(nameof(Lead)));
                Happened.Clear();
                Of(server, Actions + "UseItem").GetMethod("Handle")!.Invoke(null, [Activator.CreateInstance(Of(server, "ACE.Server.Network.ClientMessage"), All[0].Naming(Phantom)), session]);
                var trading = Happened.SequenceEqual(["StopExistingMoveToChains()", "SendUseDoneEvent(None)", "asked of 60000001 for 50000001"]);
                Console.WriteLine($"{(trading ? "ok    " : "FAILED")} UseItem while trading: its move ended and the use done, as ACE answers a use of an object it does not find, then the network asked");
                if (!trading)
                {
                    failed++;
                    Console.WriteLine($"         {string.Join("; ", Happened)}");
                }
                tradesNow.SetValue(asker, false);
            }
            finally
            {
                current.SetValue(null, null);
                harmony.UnpatchAll(harmony.Id);
            }
            return failed;
        }

        private static string Named(object? o) => o switch { null => "nothing", uint id => $"{id:X}", _ => o.ToString()! };

        /// <summary>The network's answer: that one id is a player of another world's.</summary>
        public static bool Ask(object[] __args, ref bool __result)
        {
            Happened.Add($"asked of {Named(__args[1])} for {Named(__args[0])}");
            __result = __args[1] is Phantom;
            return false;
        }

        public static bool Lead(MethodBase __originalMethod, object?[] __args)
        {
            Happened.Add($"{__originalMethod.Name}({string.Join(", ", __args.Select(Named))})");
            return false;
        }

        /// <summary>Each message for the client: its name, and its words after what every game event begins with.</summary>
        public static bool Send(object[] __args)
        {
            foreach (var m in (Array)__args[0])
            {
                var body = ((MemoryStream)m.GetType().GetProperty("Data")!.GetValue(m)!).ToArray().AsSpan(16);
                Happened.Add($"{m.GetType().Name}({string.Join(", ", MemoryMarshal.Cast<byte, uint>(body).ToArray().Select(w => $"{w:X}"))})");
            }
            return false;
        }
    }
}
