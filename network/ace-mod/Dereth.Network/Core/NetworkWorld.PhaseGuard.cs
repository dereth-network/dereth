// Whether phasing goes on this world, and what keeps it from hurting anything else
// (docs/network/03-world-behaviour.md section 11, "When something goes wrong"). Phasing is an extra:
// the world comes first, and the rest of the network after it. So every part of it that the world or
// the link calls is guarded: a fault is logged, every phantom goes from every client, and phasing
// goes on by itself a moment later; after a third within an hour it stays off until its operator
// switches it on or the server starts again. Its operator can switch it off at any time, at once and
// kept across restarts.
//
// Threads. All that phasing keeps is the network's world half's, read and written only under its
// lock. The pump, and what a client sends (its movement, its lines, its commands), come on ACE's
// world thread, where phasing may ask the world anything and send a client anything. What the world
// shows the players around a character (a motion, an effect, a sound, a new look, a teleport) may
// come on a thread of its landblock groups, several at once, while the world thread waits for them;
// and the server console's commands come on a thread of their own. Those only write down what
// happened, or set the switch, and the next pump does the rest: they ask the world nothing and send
// nothing. The one exception is the mod's own end, which may come on the console's thread and takes
// the phantoms from the clients there and then: sending a client a message is safe from any thread.

namespace Dereth.Network;

/// <summary>How phasing stands in a world.</summary>
public enum PhaseStanding
{
    On,

    /// <summary>The settings do not turn it on.</summary>
    Off,

    /// <summary>The settings turn it on, but one of its settings cannot be served (<see cref="PhaseConfig.Wrong"/>).</summary>
    Wrong,

    /// <summary>The settings turn it on, but this server lacks something it needs (<see cref="PhaseConfig.Lacks"/>).</summary>
    Lacking,

    /// <summary>Its operator switched it off (`/dn admin phase off`).</summary>
    SwitchedOff,

    /// <summary>It stopped after a fault, and goes on in a moment.</summary>
    Paused,

    /// <summary>It stopped after faults, until its operator switches it on or the server starts again.</summary>
    Stopped,
}

public sealed partial class NetworkWorld
{
    /// <summary>How long phasing stops after a fault, in seconds.</summary>
    public const double PhasePauseSecs = 10;

    /// <summary>How many faults within <see cref="PhaseFaultsWithinSecs"/> stop phasing until its operator switches it on.</summary>
    public const int PhaseMostFaults = 3;

    /// <inheritdoc cref="PhaseMostFaults"/>
    public const double PhaseFaultsWithinSecs = 3600;

    /// <summary>When phasing had its faults, the last hour's.</summary>
    private readonly List<double> phaseFaults = [];

    private double? phasePausedUntil;
    private bool phaseStopped;

    /// <summary>Phasing stops, if only for a moment: the next pump takes down all it holds, also when it goes on by then.</summary>
    private bool phaseStops;

    /// <summary>The mod ends: phasing does nothing more.</summary>
    private bool phaseEnded;

    /// <summary>Phasing has something under way: when it stops, for whatever reason, all of it is taken down, once.</summary>
    private bool phaseUp;

    /// <summary>How phasing stands in this world, and why when it is not on.</summary>
    public PhaseStanding Phasing
    {
        get
        {
            lock (gate)
                return PhaseStands();
        }
    }

    private PhaseStanding PhaseStands()
    {
        var c = Config.Phasing;
        return !c.On || phaseEnded ? PhaseStanding.Off
            : c.Wrong is not null ? PhaseStanding.Wrong
            : c.Lacks is not null ? PhaseStanding.Lacking
            : store.PhasingOff ? PhaseStanding.SwitchedOff
            : phaseStopped ? PhaseStanding.Stopped
            : phasePausedUntil is double until && Now < until ? PhaseStanding.Paused
            : PhaseStanding.On;
    }

    /// <summary>Whether this world phases now.</summary>
    private bool Phases => Config.Phasing.On && PhaseStands() == PhaseStanding.On;

    /// <summary>
    /// The operator switches phasing off, or on again: at once, and kept across restarts. It only sets
    /// the switch (it may come on the console's thread): the next pump takes everything down, or
    /// starts afresh.
    /// </summary>
    private void SwitchPhasing(bool on)
    {
        if (store.PhasingOff == on)
        {
            store.PhasingOff = !on;
            dirty = true;
        }
        phaseStops |= !on;
        if (on)
        {
            phaseFaults.Clear();
            phasePausedUntil = null;
            phaseStopped = false;
        }
    }

    // ---- the guard -----------------------------------------------------------------------------

    /// <summary>
    /// Does `part`, a part of phasing (`doing`, for the log), under the lock. A fault in it is
    /// phasing's alone: it stops for <see cref="PhasePauseSecs"/>, or at the third within an hour
    /// until its operator switches it on, and the next pump takes everything it holds down.
    /// </summary>
    private void PhaseSafely(string doing, Action part) => PhaseSafely(doing, false, () =>
    {
        part();
        return true;
    });

    /// <inheritdoc cref="PhaseSafely(string,Action)"/>
    private T PhaseSafely<T>(string doing, T otherwise, Func<T> part)
    {
        try
        {
            return part();
        }
        catch (Exception e)
        {
            var t = Now;
            phaseFaults.RemoveAll(at => t - at >= PhaseFaultsWithinSecs);
            phaseFaults.Add(t);
            phasePausedUntil = t + PhasePauseSecs;
            phaseStopped = phaseFaults.Count >= PhaseMostFaults;
            phaseStops = true;
            log(LogLevel.Error, $"phasing failed while {doing}: {What(e)}. " + (phaseStopped
                ? $"It is off now, after {PhaseMostFaults} faults within an hour: type `dn admin phase on` to turn it on again"
                : $"It goes on in {PhasePauseSecs} seconds"));
            return otherwise;
        }
    }

    /// <summary>A fault for the log: what it was, and the method of the mod's it came in.</summary>
    private static string What(Exception e)
    {
        var at = new System.Diagnostics.StackTrace(e, false).GetFrames().Select(f => f.GetMethod())
            .FirstOrDefault(m => m?.DeclaringType?.Assembly == typeof(NetworkWorld).Assembly);
        return $"{e.GetType().Name}: {e.Message}" + (at is null ? "" : $" (in {at.DeclaringType!.Name}.{at.Name})");
    }

    /// <summary>
    /// Phasing stopped: every phantom goes from every client, and what the hub was told is as never
    /// told. On the world thread, or as the mod ends.
    /// </summary>
    private void PhaseDown()
    {
        if (!phaseUp)
            return;
        phaseUp = false;
        try
        {
            PhaseClear();
        }
        catch (Exception e)
        {
            // What was left is let go without another word to the clients.
            log(LogLevel.Error, $"taking phasing down failed too: {What(e)}");
            PhaseDrop();
        }
    }

    /// <summary>
    /// The mod ends while the world may run on (a restart of the mod, say): every phantom goes from
    /// every client first, and none is shown after.
    /// </summary>
    public void PhaseEnd()
    {
        lock (gate)
        {
            phaseEnded = true;
            PhaseDown();
        }
    }
}
