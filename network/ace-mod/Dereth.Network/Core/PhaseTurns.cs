// Whose turn it is, on a phasing world: the players online, a few in each pass of the world, so that
// each has its turn every so often and no pass has them all.

namespace Dereth.Network;

/// <summary>Turns each player has once every `everySecs` seconds.</summary>
internal sealed class PhaseTurns(double everySecs)
{
    /// <summary>Those online as of the start of the round, by character id, and the place of the next one in it.</summary>
    private List<uint> round = [];

    private int next;

    /// <summary>Turns owed, a part of one kept for the next pass.</summary>
    private double owed;

    private double at;

    /// <summary>
    /// Whose turns are taken in the pass at `t`: as many as the time since the last pass owes, each
    /// player at most once, however long that was. One that comes during a round (`online`, asked as a
    /// round starts) has its turn in the next.
    /// </summary>
    public IReadOnlyList<uint> Take(double t, Func<IReadOnlyCollection<uint>> online)
    {
        var elapsed = Math.Clamp(t - at, 0, everySecs);
        at = t;
        if (next >= round.Count)
        {
            round = online().Order().ToList();
            next = 0;
        }
        owed = Math.Min(owed + round.Count * elapsed / everySecs, round.Count);
        var turns = round.GetRange(next, Math.Min((int)owed, round.Count - next));
        owed -= turns.Count;
        next += turns.Count;
        return turns;
    }
}
