// What ACE's world has where a player of another world is to stand, read from what its physics keeps of
// a landblock it has loaded: the land, the faces of buildings and fixed objects that a body stands on,
// and the rooms. No body is moved to find any of it, and no landblock is loaded for it: the network
// asks only of one ACE has (AceHost.BlockHeld). On the world thread, while no landblock group runs.

using System.Numerics;
using ACE.DatLoader;
using ACE.Entity.Enum;
using ACE.Server.Physics;
using ACE.Server.Physics.BSP;
using ACE.Server.Physics.Common;
using ACE.Server.Physics.Extensions;

namespace Dereth.Network;

internal static class AceGround
{
    /// <summary>The length of an outdoor cell's side, in meters.</summary>
    private const double CellMeters = 24;

    /// <summary>
    /// The radius of the ball a player's body stands on, in meters: it stands on what that touches, up to
    /// this far past an edge, and over a slope as much higher than the face under its middle as the ball
    /// needs.
    /// </summary>
    private const float FootMeters = 0.48f;

    /// <summary>A place's point in its block.</summary>
    private static Vector3 Point(PhasePlace at) => new((float)at.X, (float)at.Y, (float)at.Z);

    /// <summary>
    /// The land at `x`, `y` in the outdoor cell `cell`, as high as a body stands on it: in water, as deep as
    /// it wades there; null where ACE has none.
    /// </summary>
    public static LandPoint? Land(uint cell, double x, double y)
    {
        if (LScape.get_landcell(cell) is not LandCell land)
            return null;
        var p = new Vector3((float)x, (float)y, 0);
        // A cell's land is two faces. Rounding may have a point right between them in neither: a hair to
        // the side it is in one.
        var aside = p + new Vector3(x % CellMeters < CellMeters / 2 ? 0.001f : -0.001f, y % CellMeters < CellMeters / 2 ? 0.002f : -0.002f, 0);
        Polygon? face = null;
        if (!land.find_terrain_poly(p, ref face) && !land.find_terrain_poly(aside, ref face) || face?.Plane.set_height(ref p) != true)
            return null;
        var n = face.Plane.Normal;
        return new LandPoint(p.Z - land.get_water_depth(p) / n.Z, (n.X, n.Y, n.Z));
    }

    /// <summary>
    /// What buildings and fixed objects have for a body to stand on at the outdoor place `at`, down to
    /// `lowest`: what has it stand nearest its own height; null where ACE has no such cell.
    /// </summary>
    public static UnderPoint? Under(PhasePlace at, double lowest)
    {
        if (LScape.get_landcell(at.Cell) is not LandCell)
            return null;
        var under = new Below(at.Cell, Point(at), (float)lowest);
        // ACE keeps a building with one cell and a fixed object with each it is in: a body meets those of
        // every cell its foot is in (here, of its own block's: the next may not be loaded).
        for (var x = CellOf(at.X - FootMeters); x <= CellOf(at.X + FootMeters); x++)
            for (var y = CellOf(at.Y - FootMeters); y <= CellOf(at.Y + FootMeters); y++)
                if (LScape.get_landcell((at.Cell & 0xFFFF_0000) | (uint)(x * 8 + y + 1)) is LandCell land)
                {
                    if (land.Building?.PartArray?.Parts is { Count: > 0 } shell)
                        under.Look(shell[0]);
                    for (var i = land.ShadowObjectList.Count - 1; i >= 0; i--)
                        if (land.ShadowObjectList[i]?.PhysicsObj is { Parent: null, PartArray: not null } o)
                            under.Look(o);
                }
        return under.Found;
    }

    /// <summary>Which of a block's 8 rows or columns of outdoor cells `v` meters along it is in; the nearest for one past its edge.</summary>
    private static int CellOf(double v) => Math.Clamp((int)(v / CellMeters), 0, 7);

    /// <summary>
    /// The indoor cell that holds `at`: its own, or one its own sees; the first outdoor cell of its block
    /// when none does and its own is seen from outside, as ACE takes a body past the door of one; null
    /// when none does, or ACE has no such cell.
    /// </summary>
    public static uint? Room(PhasePlace at)
    {
        // ACE makes up an empty cell for one its files lack, and keeps it: that one is not asked for.
        if (!DatManager.CellDat.AllFiles.ContainsKey(at.Cell) || LScape.get_landcell(at.Cell) is not EnvCell room)
            return null;
        return room.find_visible_child_cell(Point(at), searchCells: true)?.ID ?? (room.SeenOutside ? (at.Cell & 0xFFFF_0000) | 1 : null);
    }

    /// <summary>
    /// Whether ACE keeps a cell to those its house admits, as its own movement asks of a cell: it has a
    /// restriction object, which ACE sets from the cell's own data as it loads it (a room's from its file,
    /// a yard's from its block's restriction table as the block loads), whether or not the house is there
    /// yet. A room the files lack is no house's.
    /// </summary>
    public static bool Restricted(uint cell) =>
        ((cell & 0xFFFF) < 0x100 || DatManager.CellDat.AllFiles.ContainsKey(cell)) && LScape.get_landcell(cell) is { RestrictionObj: not 0 };

    /// <summary>Whether `at`, in an outdoor cell, is in a room of the building ACE keeps with that cell.</summary>
    public static bool InRoom(PhasePlace at)
    {
        if (LScape.get_landcell(at.Cell) is not LandCell { Building: { } building })
            return false;
        var p = Point(at);
        return building.get_building_cells().Any(room => room.point_in_cell(p));
    }

    /// <summary>
    /// A look for what a player's body at a point stands on: of all its foot touches there, from half a
    /// meter above its height down to `lowest`, what has it stand nearest that height.
    /// </summary>
    private sealed class Below(uint cell, Vector3 at, float lowest)
    {
        /// <summary>How far above a body's own height what it stands on may be, in meters.</summary>
        private const float AboveMeters = 0.5f;

        /// <summary>How far past the edge of a face too steep to stand on a body is still over it, in meters: a hair, so that none falls between two.</summary>
        private const float SeamMeters = 0.001f;

        private float? z;

        private float up;

        /// <summary>What it found.</summary>
        public UnderPoint Found => new(z, up);

        /// <summary>Whether something at `height` is near enough the body's own height to stand on, and nearer than what was found before.</summary>
        private bool Nearer(float height) =>
            height <= at.Z + AboveMeters && height >= lowest && (z is not float known || Math.Abs(height - at.Z) < Math.Abs(known - at.Z));

        /// <summary>An object: one that stands where it is for good, and is there to be met, as ACE's physics meets it by its models, its cylinders or its spheres.</summary>
        public void Look(PhysicsObj o)
        {
            if ((o.State & (PhysicsState.Static | PhysicsState.Ethereal)) != PhysicsState.Static)
                return;
            if ((o.State & PhysicsState.HasPhysicsBSP) != 0)
            {
                foreach (var part in o.PartArray.Parts)
                    Look(part);
                return;
            }
            var offset = LandDefs.GetBlockOffset(cell, o.Position.ObjCellID);
            if (o.PartArray.GetNumCylsphere() > 0)
            {
                foreach (var c in o.PartArray.GetCylSphere())
                {
                    var low = o.Position.Frame.LocalToGlobal(c.LowPoint * o.Scale) + offset;
                    var top = low.Z + c.Height * o.Scale;
                    if (Across(low) < c.Radius * o.Scale + FootMeters && Nearer(top))
                        (z, up) = (top, 1);
                }
            }
            else if (o.PartArray.GetNumSphere() > 0)
            {
                foreach (var s in o.PartArray.GetSphere())
                {
                    var center = o.Position.Frame.LocalToGlobal(s.Center * o.Scale) + offset;
                    // The middles of two balls that touch.
                    var (apart, across) = (s.Radius * o.Scale + FootMeters, Across(center));
                    if (across >= apart)
                        continue;
                    var over = MathF.Sqrt(apart * apart - across * across);
                    if (Nearer(center.Z + over - FootMeters))
                        (z, up) = (center.Z + over - FootMeters, over / apart);
                }
            }
        }

        private float Across(Vector3 p) => Vector2.Distance(new Vector2(p.X, p.Y), new Vector2(at.X, at.Y));

        /// <summary>One model of an object, or the shell of a building: its faces, found by the tree ACE's physics keeps them in.</summary>
        public void Look(PhysicsPart part)
        {
            if (part?.GfxObj?.PhysicsBSP?.RootNode is not { } faces || !(part.GfxObjScale.Z > 0))
                return;
            var (frame, scale) = (part.Pos.Frame, part.GfxObjScale.Z);
            var here = frame.GlobalToLocal(at - LandDefs.GetBlockOffset(cell, part.Pos.ObjCellID)) / scale;
            Look(faces, here, frame.GlobalToLocalVec(Vector3.UnitZ), scale);
        }

        /// <summary>The faces of `node` and under it, of a model drawn `scale` times its size: the body is at `here` in the model's own frame, whose way up is `upward`.</summary>
        private void Look(BSPNode? node, Vector3 here, Vector3 upward, float scale)
        {
            if (node is null)
                return;
            if (node.Sphere is { } bounds)
            {
                // Nothing in it is over or under the body.
                var off = bounds.Center - here;
                if ((off - upward * Vector3.Dot(off, upward)).Length() > bounds.Radius + FootMeters / scale)
                    return;
            }
            foreach (var face in node.Polygons ?? [])
            {
                var rise = Vector3.Dot(face.Plane.Normal, upward);
                if (rise <= PhysicsGlobals.EPSILON)
                    continue;
                var over = (Vector3.Dot(face.Plane.Normal, here) + face.Plane.D) / rise;
                var (height, touches, reach) = (at.Z - over * scale, here, SeamMeters);
                if (rise >= PhantomMotion.WalkableNormalZ)
                {
                    // Where the foot touches the slope is not under its middle.
                    height += FootMeters / rise - FootMeters;
                    (touches, reach) = (here + (upward * (1 / rise) - face.Plane.Normal) * (FootMeters / scale), FootMeters);
                }
                if (Nearer(height) && face.check_walkable(new Sphere(touches, reach / scale), upward))
                    (z, up) = (height, rise);
            }
            Look(node.PosNode, here, upward, scale);
            Look(node.NegNode, here, upward, scale);
        }
    }
}
