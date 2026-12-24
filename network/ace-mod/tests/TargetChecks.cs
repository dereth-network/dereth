// Every ACE method the mod patches, resolved in an ACE.Server.dll on disk by the same table and
// resolver the mod uses at load; that a cast's windups and gesture go through the method the motion
// hook patches, which the runtime cannot inline; and, given the built mod, every hook checked
// against its target the way Harmony binds it (by argument position, `__instance` and `__result`),
// a refused attack ending as ACE ends an attack, a phantom selected or examined letting go of what
// was before it, and the mod's own list of its types that name ACE's, which says how far it looks
// for what a server lacks. Nothing here runs ACE: its assemblies are only loaded for reading, in a
// context of their own.

using System.Reflection;
using System.Reflection.Emit;
using System.Runtime.Loader;

namespace Dereth.Network.Harness;

internal sealed class AceContext : AssemblyLoadContext
{
    private readonly string dir;
    private readonly AssemblyDependencyResolver resolver;

    public AceContext(string dir) : base("ace-for-reading", isCollectible: true)
    {
        this.dir = dir;
        resolver = new AssemblyDependencyResolver(Path.Combine(dir, "ACE.Server.dll"));
    }

    protected override Assembly? Load(AssemblyName name)
    {
        var p = resolver.ResolveAssemblyToPath(name);
        if (p is not null)
            return LoadFromAssemblyPath(p);
        var f = Path.Combine(dir, name.Name + ".dll");
        return File.Exists(f) ? LoadFromAssemblyPath(f) : null;
    }
}

internal static class TargetChecks
{
    public static void Run(Checks c, string aceDir, string? modDll)
    {
        const string s = "targets";
        var acePath = Path.GetFullPath(Path.Combine(aceDir, "ACE.Server.dll"));
        if (!File.Exists(acePath))
        {
            c.Fail(s, "no ACE.Server.dll in " + aceDir);
            return;
        }
        var ctx = new AceContext(Path.GetFullPath(aceDir));
        try
        {
            var ace = ctx.LoadFromAssemblyPath(acePath);
            var resolved = new Dictionary<PatchTarget, MethodBase>();
            foreach (var t in PatchTargets.All)
            {
                var m = PatchTargets.Resolve(ace, t, out var why);
                c.Check(s, m is not null, $"{t.Feature}: {t} {(m is null ? "does not resolve: " + why : "resolves")}");
                if (m is not null)
                    resolved[t] = m;
            }
            modDll ??= FindMod();
            if (modDll is null || !File.Exists(modDll))
            {
                c.NotRun("targets/hooks", "the built Dereth.Network.dll was not found; pass --mod");
                return;
            }
            MagicPath(c, resolved);
            Hooks(c, ctx, modDll, resolved);
        }
        finally
        {
            ctx.Unload();
        }
    }

    private static string? FindMod()
    {
        // The harness and the mod build side by side under the same artifacts folder.
        var bin = new DirectoryInfo(AppContext.BaseDirectory);
        while (bin is not null && bin.Name != "bin")
            bin = bin.Parent;
        if (bin is null)
            return null;
        foreach (var config in new[] { "release", "debug" })
        {
            var p = Path.Combine(bin.FullName, "Dereth.Network", config, "Dereth.Network.dll");
            if (File.Exists(p))
                return p;
        }
        return null;
    }

    private static void Hooks(Checks c, AceContext ctx, string modDll, Dictionary<PatchTarget, MethodBase> resolved)
    {
        const string s = "targets/hooks";
        var mod = ctx.LoadFromAssemblyPath(Path.GetFullPath(modDll));
        Type[] types;
        try
        {
            types = mod.GetTypes();
            c.Pass(s, "every type of the mod loads beside ACE (as ACE's command registration reads them)");
        }
        catch (ReflectionTypeLoadException e)
        {
            c.Fail(s, "the mod's types do not all load: " + string.Join("; ", e.LoaderExceptions.Select(x => x?.Message)));
            return;
        }
        var entry = mod.GetType("Dereth.Network.Mod");
        var iface = entry?.GetInterfaces().FirstOrDefault(i => i.FullName == "ACE.Server.Mods.IHarmonyMod");
        c.Check(s, entry is not null && iface is not null && entry.GetConstructor(Type.EmptyTypes) is not null,
            "Dereth.Network.Mod is the IHarmonyMod ACE's loader looks for, with a constructor it can call");
        var patches = mod.GetType("Dereth.Network.Patches");
        if (patches is null)
        {
            c.Fail(s, "no Dereth.Network.Patches");
            return;
        }
        foreach (var (t, original) in resolved)
        {
            foreach (var (kind, name) in new[] { ("prefix", t.Prefix), ("postfix", t.Postfix) })
            {
                if (name is null)
                    continue;
                var hook = patches.GetMethod(name, BindingFlags.Public | BindingFlags.Static);
                if (hook is null)
                {
                    c.Fail(s, $"{t}: no {kind} {name}");
                    continue;
                }
                var why = Binds(hook, original, kind);
                c.Check(s, why is null, $"{t}: {kind} {name} {(why is null ? "binds" : "does not bind: " + why)}");
            }
        }
        AttackRefusal(c, ctx, patches);
        Selection(c, ctx, patches);
        AceSide(c, types);
        var commandAttr = ctx.LoadFromAssemblyName(new AssemblyName("ACE.Server")).GetType("ACE.Server.Command.CommandHandlerAttribute");
        var rows = types.SelectMany(x => x.GetMethods())
            .SelectMany(m => m.GetCustomAttributesData().Where(a => a.AttributeType == commandAttr).Select(a => (m, a)))
            .ToList();
        foreach (var (m, a) in rows)
        {
            var ps = m.GetParameters();
            var ok = m.IsStatic && m.ReturnType == typeof(void) && ps.Length == 2
                && ps[0].ParameterType.FullName == "ACE.Server.Network.Session" && ps[1].ParameterType == typeof(string[]);
            c.Check(s, ok, $"the command {a.ConstructorArguments[0].Value} is a handler ACE can register");
        }
        var names = rows.Select(r => r.a.ConstructorArguments[0].Value as string ?? "").Order(StringComparer.Ordinal).ToList();
        c.Check(s, names.SequenceEqual(["derethnetwork", "dn", "dng"]),
            $"the command is registered as dn and as derethnetwork, and its Global room line as dng (found {string.Join(", ", names)})");
        // ACE's AccessLevel.Player and CommandHandlerFlag.None are both 0: every player, and the console.
        c.Check(s, rows.All(r => Convert.ToInt32(r.a.ConstructorArguments[1].Value) == 0
                && Convert.ToInt32(r.a.ConstructorArguments[2].Value) == 0),
            "every name is every player's and the console's, with the operator's words checked by the handler");
    }

    /// <summary>The most bytes of IL the runtime inlines into a caller by default.</summary>
    private const int MostInlined = 100;

    /// <summary>
    /// A cast's windups and its gesture reach the motion hook: ACE's magic path plays them through
    /// `WorldObject.EnqueueBroadcastMotion`, from a closure of its own, and that method is larger than
    /// the runtime inlines into a caller by default (and Harmony keeps a method it patches from being
    /// inlined after), so its patch sees every call.
    /// </summary>
    private static void MagicPath(Checks c, Dictionary<PatchTarget, MethodBase> resolved)
    {
        const string s = "targets";
        if (resolved.FirstOrDefault(r => r.Key.Postfix == "MotionPostfix").Value is not MethodInfo motion)
            return;
        var il = motion.GetMethodBody()?.GetILAsByteArray();
        var aggressive = (motion.MethodImplementationFlags & MethodImplAttributes.AggressiveInlining) != 0;
        c.Check(s, il is { Length: > MostInlined } && !aggressive,
            $"WorldObject.EnqueueBroadcastMotion is {il?.Length ?? 0} bytes of IL, more than the runtime inlines by default ({MostInlined}): its hook sees every call");
        const BindingFlags all = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.Instance | BindingFlags.DeclaredOnly;
        var magic = motion.DeclaringType!.GetNestedTypes(all).SelectMany(t => t.GetMethods(all))
            .Where(m => m.Name.Contains("EnqueueMotionMagic", StringComparison.Ordinal)).ToList();
        c.Check(s, magic.Any(m => Calls(m, motion)),
            "ACE's magic path plays a cast's windups and gesture through WorldObject.EnqueueBroadcastMotion, which the motion hook patches");
    }

    /// <summary>`WeenieError.ActionCancelled`: the error with which ACE ends an attack sequence.</summary>
    private const int ActionCancelled = 0x36;

    /// <summary>
    /// A melee or missile attack on a player of another world is ACE's, as an attack on an id it has no object
    /// for: ACE ends it as it ends any attack sequence (`Player.OnAttackDone`, which sends `Combat_AttackDone`
    /// with `ActionCancelled`, a non-zero error that stops the client's auto-repeat, and lets go of the
    /// player's targets), and only then is the player told whose it is.
    /// </summary>
    private static void AttackRefusal(Checks c, AceContext ctx, Type patches)
    {
        const string s = "targets/hooks";
        const BindingFlags all = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.Instance | BindingFlags.DeclaredOnly;
        var ace = ctx.LoadFromAssemblyName(new AssemblyName("ACE.Server"));
        var player = ace.GetType("ACE.Server.WorldObjects.Player");
        var onAttackDone = player?.GetMethod("OnAttackDone", all);
        var attackDone = ace.GetType("ACE.Server.Network.GameEvent.Events.GameEventAttackDone")?.GetConstructors(all).SingleOrDefault();
        if (onAttackDone is null || attackDone is null)
        {
            c.Fail(s, $"the attack's end: Player.OnAttackDone {(onAttackDone is null ? "missing" : "found")}, "
                + $"GameEventAttackDone's constructor {(attackDone is null ? "missing" : "found")}");
            return;
        }
        c.Check(s, CallsWith(onAttackDone, attackDone, ActionCancelled),
            "ACE's Player.OnAttackDone sends Combat_AttackDone with ActionCancelled");
        foreach (var name in new[] { "HandleActionTargetedMeleeAttack", "HandleActionTargetedMissileAttack" })
            c.Check(s, player?.GetMethod(name, all) is { } attack && Calls(attack, onAttackDone),
                $"ACE's Player.{name} ends an attack on an id it has no object for with Player.OnAttackDone");
        foreach (var t in PatchTargets.Of(PatchTargets.Phasing).Where(t => t.Prefix is "MeleePrefix" or "MissilePrefix"))
            c.Check(s, t.Postfix == "RefusedPostfix" && patches.GetMethod(t.Postfix, all) is not null,
                $"{t.Prefix} leaves the attack to ACE, and the player is told whose it is after");
    }

    /// <summary>
    /// ACE's operators' commands act on what their player last selected or examined: a player of another
    /// world, selected or examined, lets go of what was before it, by ACE's own ways to.
    /// </summary>
    private static void Selection(Checks c, AceContext ctx, Type patches)
    {
        const string s = "targets/hooks";
        const BindingFlags all = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.Instance | BindingFlags.DeclaredOnly;
        var player = ctx.LoadFromAssemblyName(new AssemblyName("ACE.Server")).GetType("ACE.Server.WorldObjects.Player");
        var letGo = patches.GetMethod("LetGo", all);
        foreach (var name in new[] { "HealthPrefix", "AppraisePrefix" })
            c.Check(s, letGo is not null && patches.GetMethod(name, all) is { } prefix && Calls(prefix, letGo),
                $"{name} lets go of what the player selected or examined before a player of another world");
        foreach (var name in new[] { "HandleActionQueryHealth", "HandleActionQueryItemMana", "HandleActionIdentifyObject" })
            c.Check(s, letGo is not null && player?.GetMethod(name, all) is { } action && Calls(letGo, action), $"by Player.{name}");
    }

    /// <summary>
    /// Before it patches, the mod compiles each hook and all that it leads to, within the types it lists
    /// as naming ACE's: a type missing there would be one whose code a fork could still break in use.
    /// </summary>
    private static void AceSide(Checks c, Type[] types)
    {
        const string s = "targets/hooks";
        var ready = types.SingleOrDefault(t => t.FullName == "Dereth.Network.Ready");
        if (ready?.GetField("AceSide", BindingFlags.NonPublic | BindingFlags.Static)?.GetValue(null) is not IEnumerable<Type> listed)
        {
            c.Fail(s, "the mod lists none of its types as naming ACE's");
            return;
        }
        static Type Outermost(Type t) => t.DeclaringType is { } outer ? Outermost(outer) : t;
        var naming = types.Where(NamesAce).Select(Outermost).ToHashSet();
        var missing = naming.Except(listed).Select(t => t.Name).ToList();
        c.Check(s, naming.Count > 0 && missing.Count == 0,
            $"every type of the mod that names one of ACE's ({naming.Count} do) is one it looks through for what a server lacks"
                + (missing.Count == 0 ? "" : ": not " + string.Join(", ", missing)));
    }

    private const BindingFlags Own =
        BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.Instance | BindingFlags.DeclaredOnly;

    private static bool IsAce(Type? t) => t is not null
        && (t.HasElementType ? IsAce(t.GetElementType())
            : t.Assembly.GetName().Name!.StartsWith("ACE.", StringComparison.Ordinal) || t.IsGenericType && t.GetGenericArguments().Any(IsAce));

    /// <summary>Whether anything of `t` names a type or a member of ACE's: what it is made of, its members, or their code.</summary>
    private static bool NamesAce(Type t) => IsAce(t.BaseType) || t.GetInterfaces().Any(IsAce) || t.GetFields(Own).Any(f => IsAce(f.FieldType))
        || t.GetMethods(Own).Cast<MethodBase>().Concat(t.GetConstructors(Own)).Any(m => NamesAce(t, m));

    private static bool NamesAce(Type t, MethodBase m)
    {
        if (IsAce((m as MethodInfo)?.ReturnType) || m.GetParameters().Any(p => IsAce(p.ParameterType)))
            return true;
        if (m.GetMethodBody() is not { } body)
            return false;
        var ofType = t.IsGenericType ? t.GetGenericArguments() : null;
        var ofMethod = m.IsGenericMethod ? m.GetGenericArguments() : null;
        return body.LocalVariables.Any(l => IsAce(l.LocalType)) || Tokens(body.GetILAsByteArray() ?? [])
            .Select(token => m.Module.ResolveMember(token, ofType, ofMethod))
            .Any(named => IsAce(named as Type ?? named?.DeclaringType)
                || named is MethodInfo { IsGenericMethod: true } made && made.GetGenericArguments().Any(IsAce));
    }

    private static readonly Dictionary<short, OpCode> ByValue =
        typeof(OpCodes).GetFields(BindingFlags.Public | BindingFlags.Static).Select(f => (OpCode)f.GetValue(null)!).ToDictionary(o => o.Value);

    /// <summary>The tokens of the types, fields and methods that a body's code names.</summary>
    private static IEnumerable<int> Tokens(byte[] il)
    {
        for (var i = 0; i < il.Length;)
        {
            var op = ByValue[il[i] == 0xFE ? (short)(0xFE00 | il[i + 1]) : il[i]];
            i += op.Size;
            if (op.OperandType is OperandType.InlineMethod or OperandType.InlineField or OperandType.InlineType or OperandType.InlineTok)
                yield return BitConverter.ToInt32(il, i);
            i += op.OperandType switch
            {
                OperandType.InlineNone => 0,
                OperandType.ShortInlineBrTarget or OperandType.ShortInlineI or OperandType.ShortInlineVar => 1,
                OperandType.InlineVar => 2,
                OperandType.InlineI8 or OperandType.InlineR => 8,
                OperandType.InlineSwitch => 4 + 4 * BitConverter.ToInt32(il, i),
                _ => 4,
            };
        }
    }

    /// <summary>The method or constructor whose token follows the opcode at `at` in `m`'s body, when it names one.</summary>
    private static MethodBase? Called(MethodInfo m, byte[] il, int at)
    {
        if (at + 4 >= il.Length)
            return null;
        var token = BitConverter.ToInt32(il, at + 1);
        if ((uint)token >> 24 is not (0x06 or 0x0A or 0x2B))
            return null;
        try
        {
            return m.Module.ResolveMethod(token);
        }
        catch (ArgumentException)
        {
            // Not a method this module resolves on its own.
            return null;
        }
    }

    private static bool Same(MethodBase a, MethodBase b) =>
        a.MetadataToken == b.MetadataToken && a.Module.ModuleVersionId == b.Module.ModuleVersionId;

    /// <summary>Whether `m`'s body calls or constructs `target` with `value`, a constant, as its last argument.</summary>
    private static bool CallsWith(MethodInfo m, MethodBase target, int value)
    {
        var il = m.GetMethodBody()?.GetILAsByteArray();
        if (il is null)
            return false;
        for (var i = 0; i + 4 < il.Length; i++)
        {
            // `call`, `callvirt` and `newobj`, right after `ldc.i4.s` or `ldc.i4` of the value.
            if (il[i] is not (0x28 or 0x6F or 0x73))
                continue;
            var loaded = (i >= 2 && il[i - 2] == 0x1F && (sbyte)il[i - 1] == value)
                || (i >= 5 && il[i - 5] == 0x20 && BitConverter.ToInt32(il, i - 4) == value);
            if (loaded && Called(m, il, i) is { } called && Same(called, target))
                return true;
        }
        return false;
    }

    /// <summary>Whether `m`'s body takes `target` as a delegate (`ldftn`).</summary>
    private static bool Takes(MethodInfo m, MethodBase target)
    {
        var il = m.GetMethodBody()?.GetILAsByteArray();
        if (il is null)
            return false;
        for (var i = 0; i + 5 < il.Length; i++)
            if (il[i] == 0xFE && il[i + 1] == 0x06 && Called(m, il, i + 1) is { } taken && Same(taken, target))
                return true;
        return false;
    }

    /// <summary>Whether `m`'s body calls `target`.</summary>
    private static bool Calls(MethodInfo m, MethodBase target)
    {
        var il = m.GetMethodBody()?.GetILAsByteArray();
        if (il is null)
            return false;
        for (var i = 0; i + 4 < il.Length; i++)
        {
            // `call` and `callvirt`, then a method's token.
            if (il[i] is not (0x28 or 0x6F))
                continue;
            var token = BitConverter.ToInt32(il, i + 1);
            if ((uint)token >> 24 is not (0x06 or 0x0A or 0x2B))
                continue;
            try
            {
                if (m.Module.ResolveMethod(token) is { } called && called.MetadataToken == target.MetadataToken
                    && called.Module.ModuleVersionId == target.Module.ModuleVersionId)
                    return true;
            }
            catch (ArgumentException)
            {
                // Not a method this module resolves on its own.
            }
        }
        return false;
    }

    /// <summary>Null when Harmony can bind `hook` to `original`; else why not.</summary>
    private static string? Binds(MethodInfo hook, MethodBase original, string kind)
    {
        if (kind == "prefix" && hook.ReturnType != typeof(void) && hook.ReturnType != typeof(bool))
            return "a prefix returns void or bool";
        if (kind == "postfix" && hook.ReturnType != typeof(void))
            return "a postfix returns void";
        var ps = original.GetParameters();
        foreach (var p in hook.GetParameters())
        {
            var n = p.Name ?? "";
            if (n == "__instance")
            {
                if (original.IsStatic)
                    return "__instance on a static method";
                if (!p.ParameterType.IsAssignableFrom(original.DeclaringType))
                    return $"__instance is {p.ParameterType}, the target is on {original.DeclaringType}";
                continue;
            }
            if (n == "__result")
            {
                // A prefix that sets the result takes it by reference.
                var type = p.ParameterType.IsByRef ? p.ParameterType.GetElementType() : p.ParameterType;
                if (original is not MethodInfo mi || mi.ReturnType != type)
                    return "__result does not match the return type";
                continue;
            }
            if (n.StartsWith("__", StringComparison.Ordinal) && int.TryParse(n[2..], out var i))
            {
                if (i >= ps.Length)
                    return $"{n}: the target has {ps.Length} argument(s)";
                // A hook may take an argument by reference, to change it for the method.
                var type = p.ParameterType.IsByRef ? p.ParameterType.GetElementType() : p.ParameterType;
                if (ps[i].ParameterType != type)
                    return $"{n} is {p.ParameterType}, the target's is {ps[i].ParameterType}";
                continue;
            }
            return $"{n} is not an argument Harmony gives by position";
        }
        return null;
    }
}
