// Where a character of another world stands in this one (docs/network/03-world-behaviour.md section
// 11, "Where a phantom stands"). The two worlds may differ in what stands there, so its own height is
// a wish, and what this world has under it decides. Nothing is asked of a block the world has not
// loaded, and so nothing here loads one. All of it on the world thread.

using static Dereth.Network.PhantomMotion;

namespace Dereth.Network;

public sealed partial class NetworkWorld
{
    /// <summary>How far down from its own height what a phantom stands on is looked for, in meters: past that it stands on the land.</summary>
    public const double MostDropMeters = 10.0;

    /// <summary>
    /// How far above a character's own height the test for a room looks, in meters, so that the point is
    /// inside a room rather than on its floor.
    /// </summary>
    private const double AboveFloorMeters = 0.5;

    /// <summary>
    /// How far apart the places are, in meters, that are looked at along the way a moving character has
    /// gone on since it was where its state says, and how many at most for one state: a state carries it
    /// no farther than that many of them, and what lies beyond waits for its next state.
    /// </summary>
    private const double LookAheadMeters = 2.0;

    /// <inheritdoc cref="LookAheadMeters"/>
    public const int MostLookAhead = 8;

    /// <summary>
    /// How many times the world looks down for what phantoms stand on, all of them together: at once,
    /// and then a second. Each look counts one, whatever it finds or costs. Hundreds of them walking a
    /// city's roofs and bridges use a small part of it.
    /// </summary>
    public static readonly Rate LookDowns = new(1_000.0, 1_000.0);

    /// <summary>What is left of those looks, as of when.</summary>
    private (double Left, double At) lookDown = (LookDowns.Burst, 0);

    /// <summary>Whether the world may look down for one more phantom at `t`: while a look is left.</summary>
    private bool MayLookDown(double t)
    {
        lookDown = (Math.Min(lookDown.Left + Math.Max(0, t - lookDown.At) * LookDowns.PerSec, LookDowns.Burst), t);
        return lookDown.Left >= 1;
    }

    /// <summary>
    /// Where the latest state of `p` puts it here, if anywhere: worked out once for each state, and only
    /// in a block the world has loaded; in another it waits, and is asked for again.
    /// </summary>
    private Footing? FootingOf(double t, Phantom p)
    {
        if (p.FootingKnown || p.State is not { } s)
            return p.Footing;
        var place = Proper(s.Place);
        if (place is not null && !host.BlockHeld(s.Place.Block))
            return null;
        p.Footing = place is { } at ? Stands(t, at) : null;
        p.FootingKnown = true;
        return p.Footing;
    }

    /// <summary>
    /// Where a character standing at `at` in its own world stands in this one, if anywhere. Outdoors, at
    /// its own height where this world has something there to stand on within <see cref="MostDropMeters"/>
    /// under it (a roof, a bridge, a ledge), else on this world's land, and never below it; nowhere when
    /// that is inside a building's room, at its own height or where it comes to stand. Indoors, at its
    /// own place in the room that holds it (its own, or one its own sees), outdoors when it is past a
    /// door of its room; nowhere when none does. Nowhere in a cell this world fences for a house, which is
    /// private.
    /// </summary>
    private Footing? Stands(double t, PhasePlace at)
    {
        if (!PhaseWire.IsOutdoors(at.Cell))
        {
            if (host.RoomOf(at with { Z = at.Z + AboveFloorMeters }) is not uint room)
                return null;
            if (!PhaseWire.IsOutdoors(room))
                return host.Restricted(room) ? null : new Footing(at with { Cell = room }, true, null);
            if (OnMap(at with { Cell = room }) is not { } outside)
                return null;
            at = outside;
        }
        if (OnLand(at) is not { } land)
            return null;
        var (ground, above) = (land.At.Z, at.Z - land.At.Z);
        if (above < StayMeters)
            return land;
        if (MayLookDown(t))
        {
            lookDown.Left--;
            if (host.UnderAt(at, Math.Max(ground, at.Z - MostDropMeters)) is { Z: double z } under && z - ground >= StayMeters
                && Math.Abs(z - at.Z) <= above)
                return new Footing(land.At with { Z = z }, under.NormalZ >= WalkableNormalZ, null);
        }
        else if (above <= MostDropMeters)
            // The world has looked down enough for now: it is shown as it says, but never far up in the air.
            return new Footing(land.At with { Z = at.Z }, true, null);
        // On the land, then, unless that is under a building's floor.
        return OnLand(land.At);
    }

    /// <summary>Where a character standing at `at` stands that walks this world's land, whatever else is over it: nowhere when that is inside a building's room, at its own height or on the land.</summary>
    private Footing? OnLandAlone(PhasePlace at) => OnLand(at) is { } land ? OnLand(land.At) : null;

    /// <summary>
    /// Where a character standing at the outdoor place `at` stands on this world's land: nowhere inside a
    /// building's room at the character's height, nor in a yard fenced for a house, nor where the land is
    /// not loaded.
    /// </summary>
    private Footing? OnLand(PhasePlace at)
    {
        if (!host.BlockHeld(at.Block) || host.Restricted(at.Cell) || host.LandAt(at.Cell, at.X, at.Y) is not { } land)
            return null;
        return host.InRoom(at with { Z = Math.Max(at.Z, land.Z) + AboveFloorMeters })
            ? null
            : new Footing(at with { Z = land.Z }, land.Normal.Z >= WalkableNormalZ, land.Normal);
    }

    /// <summary>
    /// Where the character of `p` is by `t`, as late as its motion is shown here, from `at`, where its
    /// latest state puts it here: while it moves on ground a body walks outdoors, that place carried on
    /// by its motion, at the speed the client moves a body by it and along the arc its turn carries it
    /// on, facing as far round, for as long as its character has gone on since (<see
    /// cref="Phantom.GoneOn"/>), standing on what this world has there, as far as a body walks that way:
    /// looked at every <see cref="LookAheadMeters"/>, at <see cref="MostLookAhead"/> places at most (so no
    /// farther than 16 meters on: what lies beyond waits for its next state), and no farther than the last
    /// place before one this world shows it nowhere, or that no body walks to (past an edge, or over ground
    /// too steep).
    /// </summary>
    private Footing Aimed(double t, Phantom p, Footing at)
    {
        if (!p.Goes || !PhaseWire.IsOutdoors(at.At.Cell) || p.State is not { } s)
            return at;
        var way = p.CourseFacing(at.At.Heading);
        var secs = p.GoneOn(t);
        if (secs == 0)
            return at;
        const double most = MostLookAhead * LookAheadMeters;
        if (way.Speed * secs > most)
            secs = most / way.Speed;
        // Each from its own height again: it may go up a ramp, or down off a bridge.
        var from = at.At with { Z = s.Place.Z };
        var looks = Math.Clamp((int)Math.Ceiling(way.Speed * secs / LookAheadMeters - 1e-9), 1, MostLookAhead);
        for (var i = 1; i <= looks; i++)
        {
            var gone = secs * i / looks;
            if (OnMap(MovedBy(from, Arc(way.V, way.Spin, gone), way.Spin * gone)) is not { } ahead
                || (at.Land is not null ? OnLandAlone(ahead) : Stands(t, ahead)) is not { Walkable: true } there || !InStep(at.At, there.At))
                break;
            at = there;
        }
        return at;
    }
}
