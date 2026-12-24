// Stand-in ids: the object id a world gives each remote correspondent.
//
// A tell, a room line and a friends row each carry a sender id beside the name, and the retail
// client makes a sender's name clickable, and the sender its reply target, only for ids in the
// player range. A remote character has no object on this world, so the world gives it an id of its
// own, from a block it gives none of its own objects an id in, and keeps it:
//
// - one id per remote identity (a character's address, or a channel's), the same for every local
//   player, so a reply by id, a stored friend and a squelch all name the same correspondent;
// - persisted, so the id survives a relog, a restart and a lost hub link; but a phantom's is kept in
//   memory alone, so that characters of other worlds only seen here leave nothing in the store. Once a
//   name meets one (a friend, a squelch, a tell from the character), the character gets an id of its
//   own, written down: ids are given in order, and the phantom's would tell when the character was first
//   shown here. The phantom's stays the phantom's while it is shown, and is forgotten as ids kept in
//   memory alone are;
// - never reused while the server runs, even after the correspondent is forgotten; and after a
//   restart only an id that was never written down, which nothing kept names.
//
// The top of the block (HeldFirst to HeldLast) is never given to an identity: the world numbers the
// objects its phantoms hold from it.

namespace Dereth.Network;

public sealed class StandIns
{
    public const uint First = 0x6000_0001;
    public const uint Last = 0x6EFF_FFFF;

    /// <summary>The block kept for the objects phantoms hold, never given to an identity.</summary>
    public const uint HeldFirst = 0x6F00_0000;
    public const uint HeldLast = 0x6FFF_FFFF;

    /// <summary>
    /// How far past the next id a saved table says the next id is. A save is written a moment after
    /// the change it records; ids given in that moment, before a crash, are then never given again.
    /// </summary>
    public const uint SaveMargin = 1024;

    private uint next = First;
    private readonly Dictionary<string, uint> byKey = new(StringComparer.Ordinal);
    private readonly SortedDictionary<uint, Address> byId = new();

    /// <summary>The ids kept in memory alone, never written down.</summary>
    private readonly HashSet<uint> unkept = [];

    /// <summary>Counts every change to what is written down of the table, so a copy of it can be kept until it changes.</summary>
    public long Version { get; private set; }

    public static bool IsStandIn(uint id) => id is >= First and <= Last;

    /// <summary>Whether `id` is in the block kept for the objects phantoms hold.</summary>
    public static bool IsHeld(uint id) => id is >= HeldFirst and <= HeldLast;

    /// <summary>Whether `id` is in the block of the world's own players' ids, below the stand-ins'.</summary>
    public static bool MayBePlayer(uint id) => id is >= 0x5000_0001 and < First;

    /// <summary>The next id to give out.</summary>
    public uint Next => next;

    public int Count => byKey.Count;

    /// <summary>
    /// The id of `who`, given now if it has none; null when the block is used up. The address is
    /// remembered as written, so a later spelling with other capitals updates the display and keeps
    /// the id. `keep`: it is written down; one it has that is kept in memory alone (a phantom's) is not,
    /// and it is given one of its own instead, which it keeps from then on; the phantom's still names it.
    /// Else one given now is kept in memory alone.
    /// </summary>
    public uint? IdFor(Address who, bool keep = true)
    {
        var key = who.Key;
        if (byKey.TryGetValue(key, out var id))
        {
            if (keep && unkept.Contains(id))
                return Give(who, keep: true);
            if (byId[id].ToString() != who.ToString())
            {
                byId[id] = who;
                if (!unkept.Contains(id))
                    Version++;
            }
            return id;
        }
        return Give(who, keep);
    }

    /// <summary>A new id for `who`, which names it from now on; null when the block is used up.</summary>
    private uint? Give(Address who, bool keep)
    {
        if (next > Last || next < First)
            return null;
        var id = next;
        next = id + 1;
        byKey[who.Key] = id;
        byId[id] = who;
        if (keep)
            Version++;
        else
            unkept.Add(id);
        return id;
    }

    /// <summary>Whether `id` names someone, and is written down.</summary>
    public bool IsKept(uint id) => byId.ContainsKey(id) && !unkept.Contains(id);

    /// <summary>
    /// Forgets the identity `id` stands for. The id is never given again: one a client still holds
    /// names no one, never someone else, and the identity gets a new id if it is seen again.
    /// </summary>
    public Address? Forget(uint id)
    {
        if (!byId.Remove(id, out var who))
            return null;
        // A phantom's old id, its character's name since given one of its own, leaves that one be.
        if (byKey.TryGetValue(who.Key, out var named) && named == id)
            byKey.Remove(who.Key);
        if (!unkept.Remove(id))
            Version++;
        return who;
    }

    /// <summary>The id `who` already has, if any.</summary>
    public uint? Get(Address who) => byKey.TryGetValue(who.Key, out var id) ? id : null;

    /// <summary>The identity an id stands for, if it is one this world gave.</summary>
    public Address? Who(uint id) => byId.TryGetValue(id, out var a) ? a : null;

    /// <summary>Every id given and not forgotten, those kept in memory alone too.</summary>
    public IEnumerable<KeyValuePair<uint, Address>> All => byId;

    /// <summary>The ids written down.</summary>
    public IEnumerable<KeyValuePair<uint, Address>> Kept => byId.Where(p => !unkept.Contains(p.Key));

    /// <summary>A table as it was saved. Ids already given are kept; the next id is past all of them.</summary>
    public static StandIns Restore(uint savedNext, IEnumerable<KeyValuePair<uint, Address>> given)
    {
        var t = new StandIns { next = savedNext };
        foreach (var (id, who) in given)
        {
            if (!IsStandIn(id))
                continue;
            t.byKey[who.Key] = id;
            t.byId[id] = who;
            if (id >= t.next)
                t.next = id + 1;
        }
        if (t.next < First)
            t.next = First;
        return t;
    }

    /// <summary>The next id as a save records it: moved on by <see cref="SaveMargin"/>, within the block's end.</summary>
    public uint NextForSave()
    {
        var n = (ulong)next + SaveMargin;
        return n > (ulong)Last + 1 ? Last + 1 : (uint)n;
    }

    /// <summary>A copy of what is written down, which shares nothing with this table: the ids kept, and the next id.</summary>
    public StandIns Copy()
    {
        var t = new StandIns { next = next };
        foreach (var (id, who) in Kept)
        {
            t.byKey[who.Key] = id;
            t.byId[id] = who;
        }
        return t;
    }

    /// <summary>For tests: a table whose next id is `next`.</summary>
    public static StandIns StartingAt(uint next) => new() { next = next };
}
