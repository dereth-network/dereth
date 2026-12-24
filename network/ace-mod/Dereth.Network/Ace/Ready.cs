// Whether this server has all that the mod's code names of it, found out before anything is patched.
// The runtime compiles a method when it is first called, and one that names a method, a field or a
// type the server lacks (a fork changed it) fails right there: a hook inside ACE, before its own
// `try`. So each hook, and every method of the mod's that it leads to, is compiled first; a feature
// with one that cannot be stays off, and the server behaves for it as it always did.

using System.Reflection;
using System.Runtime.CompilerServices;
using HarmonyLib;

namespace Dereth.Network;

/// <summary>What of the mod's code this server can run. What it found of a method it remembers.</summary>
internal sealed class Ready
{
    /// <summary>The mod's types that name ACE's, with what is nested in them; the rest of the mod names none.</summary>
    internal static readonly IReadOnlySet<Type> AceSide = new HashSet<Type>
    {
        typeof(Patches), typeof(AceHost), typeof(AceGround), typeof(AceFiles), typeof(NetCommands), typeof(Mod), typeof(Runtime), typeof(Ready),
        typeof(GameEventBody), typeof(GameMessageBody), typeof(GameMessageCharacterScreenMessage), typeof(FriendRowEvent),
    };

    private readonly Dictionary<MethodBase, (string? Lacks, List<MethodBase> LeadsTo)> known = new();

    /// <summary>
    /// What this server lacks that `method`, or a method of the mod's it leads to, names, in the
    /// runtime's own words; null when it has all of it.
    /// </summary>
    public string? Lacks(MethodBase method)
    {
        var seen = new HashSet<MethodBase>();
        var left = new Stack<MethodBase>([method]);
        while (left.TryPop(out var m))
        {
            if (!seen.Add(m))
                continue;
            var (lacks, leadsTo) = Look(m);
            if (lacks is not null)
                return lacks;
            foreach (var next in leadsTo)
                left.Push(next);
        }
        return null;
    }

    /// <summary>What this server lacks of all that the host's members for `part` (an interface it implements) name; null when it has it.</summary>
    public string? LacksFor(Type part)
    {
        foreach (var m in typeof(AceHost).GetInterfaceMap(part).TargetMethods)
            if (m.DeclaringType == typeof(AceHost) && Lacks(m) is { } lacks)
                return lacks;
        return null;
    }

    private (string? Lacks, List<MethodBase> LeadsTo) Look(MethodBase m)
    {
        if (known.TryGetValue(m, out var k))
            return k;
        var leadsTo = new List<MethodBase>();
        string? lacks = null;
        try
        {
            if (!m.IsAbstract && m.GetMethodBody() is not null)
            {
                // First, as the runtime names what it does not find, and the reader below may not.
                Compile(m);
                foreach (var (_, named) in PatchProcessor.ReadMethodBody(m))
                    if (named is MethodBase next && IsAceSide(next.DeclaringType))
                    {
                        leadsTo.Add(next);
                        // An iterator's body is in the object its call makes.
                        if (next.IsConstructor && next.DeclaringType!.GetMethod("MoveNext", Declared) is { } body)
                            leadsTo.Add(body);
                    }
                if (Outermost(m.DeclaringType)?.TypeInitializer is { } statics && statics != m)
                    leadsTo.Add(statics);
            }
        }
        catch (Exception e)
        {
            lacks = e.GetBaseException().Message;
        }
        return known[m] = (lacks, leadsTo);
    }

    private const BindingFlags Declared = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly;

    private static void Compile(MethodBase m)
    {
        if (m.ContainsGenericParameters)
            return;
        var types = (m.DeclaringType is { IsGenericType: true } t ? t.GetGenericArguments() : [])
            .Concat(m.IsGenericMethod ? m.GetGenericArguments() : []).Select(a => a.TypeHandle).ToArray();
        if (types.Length == 0)
            RuntimeHelpers.PrepareMethod(m.MethodHandle);
        else
            RuntimeHelpers.PrepareMethod(m.MethodHandle, types);
    }

    private static Type? Outermost(Type? t)
    {
        while (t?.DeclaringType is { } outer)
            t = outer;
        return t;
    }

    private static bool IsAceSide(Type? t) => Outermost(t) is { } outer && AceSide.Contains(outer);
}
