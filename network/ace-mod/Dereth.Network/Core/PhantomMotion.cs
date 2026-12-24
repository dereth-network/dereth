// How a phantom moves here, as its client moves it (docs/network/03-world-behaviour.md section 11,
// "How a phantom moves"): the speed a motion carries a body at, the arc a turn carries it on, how it
// is brought to a new place, and the places all of that is measured in. Nothing here reads the world
// or a clock.

namespace Dereth.Network;

/// <summary>A place on the map as a whole, in meters east and north of its corner, and its height.</summary>
internal readonly record struct MapPoint(double X, double Y, double Z);

/// <summary>
/// How a motion carries a body over the ground: its velocity, east and north in meters a second, and
/// how fast a turn turns it and the way it goes, in degrees a second clockwise.
/// </summary>
internal readonly record struct Course((double E, double N) V, double Spin)
{
    /// <summary>How fast it goes, in meters a second.</summary>
    public double Speed => Math.Sqrt(V.E * V.E + V.N * V.N);
}

/// <summary>What a phantom's motion does as a new place comes.</summary>
internal enum Going
{
    /// <summary>Its motion moves it (walking, running, stepping aside, or turning): the client carries it along, and its places only correct it.</summary>
    Moving,

    /// <summary>It just stopped, changed its motion or landed: its stop carried it on to wherever its place says.</summary>
    Settling,

    /// <summary>It has stood still a while.</summary>
    Standing,
}

/// <summary>How the clients that hold a phantom are brought to its new place.</summary>
internal enum Step
{
    /// <summary>Nothing: they have it there already, facing that way, or its motion carries it there.</summary>
    Stay,

    /// <summary>Its new place on the ground: the client slides it there, or turns it when it only turned.</summary>
    Slide,

    /// <summary>Walked there (or run) with the game's own movement, ending facing its character's way.</summary>
    Walk,

    /// <summary>Put there at once.</summary>
    Place,
}

internal static class PhantomMotion
{
    /// <summary>The length of a block's side, in meters, and of an outdoor cell's.</summary>
    private const double BlockMeters = 192, CellMeters = 24;

    /// <summary>Two places no farther apart than this, in meters (height included), are one place.</summary>
    public const double StayMeters = 0.05;

    /// <summary>Two headings no farther apart than this, in degrees, are one heading.</summary>
    public const double TurnDegrees = 0.5;

    /// <summary>
    /// Up to this far, in meters, a phantom standing still slides to its new place; a moving one's place
    /// may be this far ahead of where its motion carried it and send nothing.
    /// </summary>
    public const double SlideMeters = 1.0;

    /// <summary>Up to this far, in meters, a phantom is walked to a new place ahead of it: outdoors, and indoors. Farther, it is put there.</summary>
    public const double WalkMetersOutdoors = 10.0, WalkMetersIndoors = 5.0;

    /// <summary>Faster than this, in meters a second, the way a phantom went is run rather than walked.</summary>
    public const double WalkSpeed = 3.5;

    /// <summary>The run rates a phantom is run at when its character's own is not known: as far as keeps up, within these.</summary>
    private const double MinRunRate = 1.0, MaxRunRate = 4.5;

    /// <summary>For this long after a phantom stopped or landed, in seconds, a new place slides it and never walks it: its stop carried it there.</summary>
    public const double SettleSecs = 2.0;

    /// <summary>How far behind where its motion carried it a moving phantom's place may be and send nothing, in seconds of its travel: what a state is late on the way.</summary>
    public const double BehindSecs = 0.5;

    /// <summary>The longest a place is carried on by the motion of its character, in seconds: a place its world sends is up to a second old, and later again here.</summary>
    public const double LagSecs = 1.5;

    /// <summary>How far from the way its motion carries it, in meters, a moving phantom's place may be and send nothing.</summary>
    public const double OffPathMeters = 1.0;

    /// <summary>
    /// How far a client carries another player's body on by itself before it slows it, in meters, outdoors
    /// and indoors: measured from the last position it was sent for it, however the body went since. Past
    /// five times that (four, indoors) it carries it nowhere at all.
    /// </summary>
    public const double LeashMetersOutdoors = 10.0, LeashMetersIndoors = 5.0;

    /// <summary>A walk arrives this near its place, in meters, measured between points.</summary>
    public const double WalkArriveMeters = 0.3;

    /// <summary>A walk is given up this much farther than its place, in meters, from where it set out.</summary>
    public const double WalkFailMeters = 5.0;

    /// <summary>
    /// The time a walk is given beyond its length at its speed, in seconds: to turn first, and to
    /// spare. Once it is up with no other motion since, the walk is ended by a motion and a slide.
    /// </summary>
    public const double WalkTurnSecs = 3.0, WalkSpareSecs = 1.0;

    /// <summary>The slowest a walk is taken to go, in meters a second, whatever its motion table says, so that its time is up some time.</summary>
    public const double MinWalkMps = 0.5;

    /// <summary>The highest a body steps up, and the farthest it steps down, in meters (a human's), and how far over a step still is one.</summary>
    private const double StepUpMeters = 0.6, StepDownMeters = 1.5, StepSpareMeters = 0.1;

    /// <summary>The steepest ground a body walks up or down, as its rise over its run (a slope of about 48 degrees).</summary>
    private const double WalkableSlope = 1.1256;

    /// <summary>The least upward part of a surface's normal a body walks on: the same slope.</summary>
    public const double WalkableNormalZ = 0.66417;

    /// <summary>Farther than this, in meters, from where the clients have it, a phantom leaving the ground is put where it leaves from first.</summary>
    public const double TakeOffNearMeters = 1.0;

    /// <summary>
    /// How long after a phantom left the ground a change of its motion waits, in seconds: the client
    /// keeps the velocity it is given only once it has left the ground.
    /// </summary>
    public const double AirMotionAfterSecs = 0.1;

    /// <summary>
    /// How much later than its character a phantom may land by its own flight, in seconds: as late as its
    /// jump was told of, say. One with longer to fly is put where its character stands.
    /// </summary>
    public const double LandsLateSecs = 0.3;

    /// <summary>How fast a body goes backwards, as a share of its walk.</summary>
    private const double BackwardsShare = 0.65;

    /// <summary>
    /// Farther than this from its player, in meters, a client moves nothing: an object there stands
    /// still, whatever its motion, until it is sent a place, which puts it there.
    /// </summary>
    public const double ActiveRangeMeters = 96.0;

    /// <summary>How fast a body in the air falls faster, in meters a second each second.</summary>
    private const double GravityMps2 = 9.8;

    // The commands that carry a body or turn it, as the final client numbers them.
    public const uint WalkForward = 0x4500_0005, WalkBackwards = 0x4500_0006, SideStepRight = 0x6500_000F, SideStepLeft = 0x6500_0010,
        TurnRight = 0x6500_000D, TurnLeft = 0x6500_000E;

    // ---- places --------------------------------------------------------------------------------------

    /// <summary>A place in meters from the map's corner.</summary>
    public static MapPoint Global(PhasePlace p) =>
        new((p.Block >> 8) * BlockMeters + p.X, (p.Block & 0xFF) * BlockMeters + p.Y, p.Z);

    /// <summary>How far apart two points are, in meters, height included.</summary>
    public static double Apart(MapPoint a, MapPoint b) =>
        Math.Sqrt((a.X - b.X) * (a.X - b.X) + (a.Y - b.Y) * (a.Y - b.Y) + (a.Z - b.Z) * (a.Z - b.Z));

    /// <summary>How far apart two places are, in meters, across block edges, height included.</summary>
    public static double Distance(PhasePlace a, PhasePlace b) => Apart(Global(a), Global(b));

    /// <summary>How far apart two places are across the ground, in meters, across block edges.</summary>
    public static double Across(PhasePlace a, PhasePlace b) => Distance(a with { Z = 0 }, b with { Z = 0 });

    /// <summary>How far apart two headings are, in degrees, the short way round.</summary>
    public static double Turned(double a, double b) => Math.Abs(((b - a) % 360 + 540) % 360 - 180);

    /// <summary>A heading turned `degrees` clockwise, at least 0 and below 360.</summary>
    private static double Wrapped(double degrees) => (degrees % 360 + 360) % 360;

    /// <summary>
    /// `p` moved `by` meters east and north and turned `degrees` clockwise, in the same cell: its spot
    /// may lie past its block's edge, and is measured, never sent (<see cref="OnMap"/>).
    /// </summary>
    public static PhasePlace MovedBy(PhasePlace p, (double E, double N) by, double degrees = 0) =>
        p with { X = p.X + by.E, Y = p.Y + by.N, Heading = degrees == 0 ? p.Heading : Wrapped(p.Heading + degrees) };

    /// <summary>The outdoor cell of `cell`'s block that `x`, `y` fall in, both within the block.</summary>
    private static uint OutdoorCell(uint cell, double x, double y) =>
        (cell & 0xFFFF_0000) | (uint)(Math.Min((int)(x / CellMeters), 7) * 8 + Math.Min((int)(y / CellMeters), 7) + 1);

    /// <summary>
    /// The place a state gives, as a place of the game: outdoors in the cell its spot falls in,
    /// whatever cell it names; null when that spot lies outside its block. One right at the block's far
    /// edge, where the link's rounding may bring a spot just short of it, is just short of it.
    /// </summary>
    public static PhasePlace? Proper(PhasePlace p)
    {
        if (!PhaseWire.IsOutdoors(p.Cell))
            return p;
        if (p.X is not (>= 0 and <= BlockMeters) || p.Y is not (>= 0 and <= BlockMeters))
            return null;
        var (x, y) = (Math.Min(p.X, BlockMeters - 0.001), Math.Min(p.Y, BlockMeters - 0.001));
        return p with { Cell = OutdoorCell(p.Cell, x, y), X = x, Y = y };
    }

    /// <summary>
    /// `p` in the block and the cell its spot falls in outdoors, however far past its own block's edge
    /// a motion carried it, and in its own cell indoors; null past the map's edge.
    /// </summary>
    public static PhasePlace? OnMap(PhasePlace p)
    {
        if (!PhaseWire.IsOutdoors(p.Cell))
            return p;
        var g = Global(p);
        if (g.X is not (>= 0 and < 256 * BlockMeters) || g.Y is not (>= 0 and < 256 * BlockMeters))
            return null;
        var (bx, by) = ((int)(g.X / BlockMeters), (int)(g.Y / BlockMeters));
        return Proper(p with { Cell = ((uint)bx << 24) | ((uint)by << 16) | 1, X = g.X - bx * BlockMeters, Y = g.Y - by * BlockMeters });
    }

    /// <summary>
    /// Where a leap from `from` at `v` comes down `secs` later: its place carried by its velocity
    /// across, at the height it left, in a cell of the same block outdoors and in the same cell
    /// indoors; null where it leaves the block.
    /// </summary>
    public static PhasePlace? Ballistic(PhasePlace from, PhaseVelocity v, double secs) => Proper(MovedBy(from, (v.X * secs, v.Y * secs)));

    /// <summary>
    /// How long a body that leaves the ground going up at `up` meters a second is in the air before it comes
    /// down `below` meters under where it left (over it, when negative), in seconds; null when it never
    /// rises that high.
    /// </summary>
    public static double? FlightSecs(double up, double below = 0)
    {
        var rises = up * up + 2 * GravityMps2 * below;
        return rises >= 0 ? Math.Max(0, (up + Math.Sqrt(rises)) / GravityMps2) : null;
    }

    // ---- what a motion does ----------------------------------------------------------------------------

    /// <summary>Whether a motion turns a body.</summary>
    public static bool Turns(PhaseMotion m) => m.Turn is TurnRight or TurnLeft;

    /// <summary>Whether a motion moves a body: walking, running or walking backwards, stepping aside, or turning.</summary>
    public static bool Moves(PhaseMotion m) =>
        m.Forward is WalkForward or PhaseWire.RunForward or WalkBackwards || m.Side is SideStepRight or SideStepLeft || Turns(m);

    /// <summary>
    /// How fast `m` turns a body whose turn turns it `turn` radians a second at speed 1, in degrees a second
    /// clockwise: a turn to the left the other way; not at all when it does not turn it.
    /// </summary>
    public static double Spin(PhaseMotion m, double turn) =>
        !Turns(m) ? 0 : (m.Turn == TurnLeft ? -1 : 1) * (m.TurnSpeed ?? 1.0) * turn * 180.0 / Math.PI;

    /// <summary>
    /// The velocity `m` carries a body of these `strides` facing `heading` at over level ground, east and
    /// north in meters a second, as the client moves it: ahead or back, and aside, the whole no faster
    /// than its run at `runRate` (its character's when it last ran; at least 1); none for a turn, a
    /// gesture or standing.
    /// </summary>
    public static (double E, double N) Velocity(PhaseMotion m, double heading, Strides strides, double? runRate)
    {
        var fs = m.ForwardSpeed ?? 1.0;
        var forward = m.Forward switch
        {
            WalkForward => strides.Walk * fs,
            PhaseWire.RunForward => strides.Run * fs,
            WalkBackwards => -strides.Walk * BackwardsShare * fs,
            _ => 0.0,
        };
        var aside = (m.Forward is null or PhaseWire.Ready ? strides.Aside : strides.AsideToo) * (m.SideSpeed ?? 1.0);
        var side = m.Side switch
        {
            SideStepRight => aside,
            SideStepLeft => -aside,
            _ => 0.0,
        };
        var (most, whole) = (strides.Run * Math.Max(runRate ?? 1.0, 1.0), Math.Sqrt(forward * forward + side * side));
        if (whole > most)
            (forward, side) = (forward * most / whole, side * most / whole);
        var h = heading * Math.PI / 180.0;
        return (forward * Math.Sin(h) + side * Math.Cos(h), forward * Math.Cos(h) - side * Math.Sin(h));
    }

    /// <summary>
    /// The velocity across the ground (east and north, in meters a second) that a motion carrying a
    /// body at `v` over level ground carries it at over ground facing `normal` (none: level): up a
    /// slope the client keeps a body on the ground by taking off the part of its step that goes into
    /// the ground, so that it goes slower across; down or along a slope, as fast as on the level.
    /// </summary>
    public static (double E, double N) OnGround((double E, double N) v, (double X, double Y, double Z)? normal)
    {
        if (normal is not { } n)
            return v;
        var into = v.E * n.X + v.N * n.Y;
        return into >= 0 ? v : (v.E - n.X * into, v.N - n.Y * into);
    }

    /// <summary>
    /// How far a body carried at `v` (east and north, in meters a second) goes in `secs` (back the way
    /// it came when negative), east and north in meters, while a turn turns it and the way it goes
    /// `spin` degrees a second clockwise: along the arc that turn carries it on, as the client carries
    /// it.
    /// </summary>
    public static (double E, double N) Arc((double E, double N) v, double spin, double secs)
    {
        var w = spin * Math.PI / 180.0;
        if (Math.Abs(w * secs) < 1e-9)
            return (v.E * secs, v.N * secs);
        var (along, round) = (Math.Sin(w * secs) / w, (1 - Math.Cos(w * secs)) / w);
        return (v.E * along + v.N * round, v.N * along - v.E * round);
    }

    /// <summary>`v` (east and north) turned `degrees` clockwise.</summary>
    public static (double E, double N) TurnedBy((double E, double N) v, double degrees)
    {
        var a = degrees * Math.PI / 180.0;
        return (v.E * Math.Cos(a) + v.N * Math.Sin(a), v.N * Math.Cos(a) - v.E * Math.Sin(a));
    }

    /// <summary>
    /// Whether a point `d` meters east and north of where a body is lies on the way `way` carries it:
    /// within <see cref="OffPathMeters"/> of it (while a turn turns it, the circle that turn carries it
    /// round), no farther ahead along it than <see cref="SlideMeters"/>, and no farther behind than that
    /// and <see cref="BehindSecs"/> of its travel. Turning in place, it has no way: within a meter of it.
    /// </summary>
    public static bool OnItsWay(Course way, (double E, double N) d)
    {
        var (v, speed) = (way.V, way.Speed);
        if (speed == 0)
            return Math.Sqrt(d.E * d.E + d.N * d.N) <= OffPathMeters;
        // How far off its way the point is, and how far along it: ahead, and to its right.
        var (ahead, right) = ((d.E * v.E + d.N * v.N) / speed, (d.E * v.N - d.N * v.E) / speed);
        var (most, least) = (SlideMeters, -(SlideMeters + BehindSecs * speed));
        var turn = Math.Abs(way.Spin) * Math.PI / 180.0;
        // So wide a circle is a straight line for as far as it goes.
        if (turn < 1e-6)
            return Math.Abs(right) <= OffPathMeters && ahead <= most && ahead >= least;
        var radius = speed / turn;
        var inward = way.Spin > 0 ? right : -right;
        if (Math.Abs(Math.Sqrt(ahead * ahead + (radius - inward) * (radius - inward)) - radius) > OffPathMeters)
            return false;
        // Along the circle it comes by that point once every round.
        var (along, round) = (Math.Atan2(ahead, radius - inward) * radius, 2 * Math.PI * radius);
        return along + Math.Ceiling((least - along) / round) * round <= most;
    }

    // ---- to a new place --------------------------------------------------------------------------------

    /// <summary>How far a phantom at `at` may be walked, in meters.</summary>
    public static double WalkRange(PhasePlace at) => PhaseWire.IsOutdoors(at.Cell) ? WalkMetersOutdoors : WalkMetersIndoors;

    /// <summary>How far a client carries a phantom at `at` from the last position it was sent for it before it slows it, in meters.</summary>
    public static double Leash(PhasePlace at) => PhaseWire.IsOutdoors(at.Cell) ? LeashMetersOutdoors : LeashMetersIndoors;

    /// <summary>How soon the next place of a moving character at `at` comes, in seconds, as its world sends them: twice as soon in a building or a dungeon.</summary>
    public static double NextPlaceSecs(PhasePlace at) => PhaseWire.IsOutdoors(at.Cell) ? PhaseWire.MovingEverySecs : PhaseWire.MovingIndoorsEverySecs;

    /// <summary>
    /// Whether a body walks from `from` to `to` as far as their heights go: `to` is no higher or lower than
    /// a step, and the steepest slope it walks all the way there, could bring it.
    /// </summary>
    public static bool InStep(PhasePlace from, PhasePlace to)
    {
        var (rise, spare) = (to.Z - from.Z, StepSpareMeters + Across(from, to) * WalkableSlope);
        return rise <= StepUpMeters + spare && rise >= -(StepDownMeters + spare);
    }

    /// <summary>
    /// How a phantom is brought to `to`: `last` is where its last state put it, `reckoned` where the
    /// clients have it, `onLeash` how far they carried it since the last position they were sent for it,
    /// `going` what its motion does and `way` how it carries it there, `secs` how long ago they were last
    /// sent a place for it, and `runRate` its character's when it last ran. A walk comes with the run rate
    /// it is run at, when it is run.
    /// </summary>
    /// <remarks>
    /// A place no body walks to from `last`, by its height (<see cref="InStep"/>), is put there at once.
    /// Moving: nothing while the place is on its way (<see cref="OnItsWay"/>), so that one a little late
    /// never pulls it back; unless they carried it half as far already as they do before they slow it
    /// (<see cref="Leash"/>), and would slow it before its next place comes (<see cref="NextPlaceSecs"/>).
    /// Else it slides, or is put
    /// there at once past a walk's reach. Otherwise a place past a walk's reach is put there at once.
    /// Settling: within <see cref="StayMeters"/> it stays, or only turns; else it slides. Standing: so
    /// within that; within <see cref="SlideMeters"/> it slides; ahead of it (within a quarter turn of the
    /// way it faces) it is walked to, or run to when it went faster than a walk; behind it, it is put
    /// there at once.
    /// </remarks>
    public static (Step How, double? RunRate) StepTo(PhasePlace last, PhasePlace reckoned, PhasePlace to, double onLeash, Going going, Course way,
        double secs, double? runRate)
    {
        if (!InStep(last, to))
            return (Step.Place, null);
        var (r, g) = (Global(reckoned), Global(to));
        var (dx, dy) = (g.X - r.X, g.Y - r.Y);
        var gap = Math.Sqrt(dx * dx + dy * dy);
        var far = gap > WalkRange(to);
        if (going == Going.Moving)
        {
            var heldBack = onLeash >= Leash(to) / 2 && onLeash + way.Speed * NextPlaceSecs(to) > Leash(to);
            return (OnItsWay(way, (dx, dy)) && !heldBack ? Step.Stay : far ? Step.Place : Step.Slide, null);
        }
        if (far)
            return (Step.Place, null);
        if (Distance(reckoned, to) < StayMeters)
            return (Turned(reckoned.Heading, to.Heading) > TurnDegrees ? Step.Slide : Step.Stay, null);
        if (going == Going.Settling || gap <= SlideMeters)
            return (Step.Slide, null);
        var facing = reckoned.Heading * Math.PI / 180.0;
        if (dx * Math.Sin(facing) + dy * Math.Cos(facing) < 0)
            return (Step.Place, null);
        var went = secs > 0 ? gap / secs : double.PositiveInfinity;
        return (Step.Walk, went > WalkSpeed ? runRate ?? Math.Clamp(went / Strides.Human.Run, MinRunRate, MaxRunRate) : null);
    }
}
