// What this world's portal file says of the setups, models, motion tables and animations other worlds
// name for their players. ACE keeps every file it reads for good; another world may name any of them, so
// here each is read, measured and let go, unless ACE has it already. On the world thread.

using System.Numerics;
using ACE.DatLoader;
using ACE.DatLoader.Entity;
using ACE.DatLoader.FileTypes;
using ACE.Entity.Enum;

namespace Dereth.Network;

internal static class AceFiles
{
    /// <summary>The file `id`, as ACE reads it; null when the portal file has none.</summary>
    private static T? Read<T>(uint id) where T : FileType, new()
    {
        var portal = DatManager.PortalDat;
        if (portal.FileCache.TryGetValue(id, out var kept))
            return kept as T;
        if (!portal.AllFiles.ContainsKey(id) || portal.GetReaderForFile(id) is not { } file)
            return null;
        var read = new T();
        using var reader = new BinaryReader(new MemoryStream(file.Buffer));
        read.Unpack(reader);
        return read;
    }

    /// <summary>The parts of the setup `id`, placed as it rests (else as it is by default, or in the first way it names); null when there is none.</summary>
    public static IReadOnlyList<SetupPart>? Parts(uint id)
    {
        if (Read<SetupModel>(id) is not { } setup)
            return null;
        var places = setup.PlacementFrames;
        var rests = places.GetValueOrDefault((int)Placement.Resting) ?? places.GetValueOrDefault((int)Placement.Default) ?? places.Values.FirstOrDefault();
        var frames = rests?.AnimFrame.Frames;
        return setup.Parts.Select((model, i) =>
        {
            var scale = i < setup.DefaultScale.Count ? Vector3.Abs(setup.DefaultScale[i]) : Vector3.One;
            return new SetupPart(model, frames is not null && i < frames.Count ? frames[i].Origin.Length() : 0, Math.Max(scale.X, Math.Max(scale.Y, scale.Z)));
        }).ToList();
    }

    /// <summary>How far the farthest corner of the model `id` is from its origin, in meters; 0 when there is none.</summary>
    public static double Reach(uint id) =>
        Read<GfxObj>(id)?.VertexArray.Vertices.Values.Select(v => v.Origin.Length()).DefaultIfEmpty(0).Max() ?? 0;

    /// <summary>What the motion table `id` plays; null when there is none.</summary>
    public static Motions? Table(uint id) => Read<MotionTable>(id) is { } table ? new Motions(table) : null;

    /// <summary>What a motion table plays: the stances and motions it names, and how fast it carries and turns a body.</summary>
    internal sealed class Motions
    {
        // The motions that carry or turn a body, as a motion table keys them under their stance.
        private const ushort Walk = (ushort)((uint)MotionCommand.WalkForward & 0xFFFF), Run = (ushort)((uint)MotionCommand.RunForward & 0xFFFF),
            Aside = (ushort)((uint)MotionCommand.SideStepRight & 0xFFFF), Turn = (ushort)((uint)MotionCommand.TurnRight & 0xFFFF);

        /// <summary>The low halves of all it names.</summary>
        private readonly HashSet<ushort> names;

        /// <summary>The stance whose motions a body plays where its own stance has none.</summary>
        private readonly uint usual;

        /// <summary>Those motions by their keys: each on its own, and as it is added to another.</summary>
        private readonly Dictionary<uint, MotionData> alone, added;

        /// <summary>How fast they go in each stance asked for so far.</summary>
        private readonly Dictionary<uint, Strides> strides = new();

        public Motions(MotionTable table)
        {
            names = table.StyleDefaults.Keys.Concat(table.Cycles.Keys).Concat(table.Modifiers.Keys).Concat(table.Links.Values.SelectMany(l => l.Keys))
                .Select(key => (ushort)key).ToHashSet();
            usual = table.DefaultStyle;
            (alone, added) = (Moving(table.Cycles), Moving(table.Modifiers));
        }

        private static Dictionary<uint, MotionData> Moving(Dictionary<uint, MotionData> motions) =>
            motions.Where(m => (ushort)m.Key is Walk or Run or Aside or Turn).ToDictionary(m => m.Key, m => m.Value);

        public bool Has(uint command) => names.Contains((ushort)command);

        /// <summary>How fast its motions carry and turn a body in `stance`: nothing for one it names nowhere, a human's turn when it names none.</summary>
        public Strides StridesIn(uint stance)
        {
            if (strides.TryGetValue(stance, out var known))
                return known;
            MotionData? Alone(ushort motion) => alone.GetValueOrDefault((stance << 16) | motion) ?? alone.GetValueOrDefault((usual << 16) | motion);
            MotionData? Added(ushort motion) => added.GetValueOrDefault((stance << 16) | motion) ?? added.GetValueOrDefault(motion);
            static double? Turning(MotionData? m) => m is { Omega.Z: var z } && z != 0 ? Math.Abs((double)z) : null;
            var (aside, too) = (Alone(Aside), Added(Aside));
            return strides[stance] = new Strides(Speed(Alone(Walk)).Y, Speed(Alone(Run)).Y, Speed(aside ?? too).X, Speed(too).X,
                Turning(Added(Turn)) ?? Turning(Alone(Turn)) ?? Strides.Human.Turn);
        }

        /// <summary>
        /// How far a motion carries a body in a second at speed 1, to its right and ahead, in meters: the
        /// steps of its animations, over the time they play, and its own velocity.
        /// </summary>
        private static Vector3 Speed(MotionData? motion)
        {
            if (motion is null)
                return Vector3.Zero;
            var (way, secs) = (Vector3.Zero, 0f);
            foreach (var a in motion.Anims)
            {
                if (a.Framerate == 0 || Read<Animation>(a.AnimId) is not { } plays)
                    continue;
                var (first, last) = (Math.Max(a.LowFrame, 0), (int)plays.NumFrames - 1);
                if (a.HighFrame >= 0)
                    last = Math.Min(a.HighFrame, last);
                for (var i = first; i <= last && i < plays.PosFrames.Count; i++)
                    way += plays.PosFrames[i].Origin;
                secs += (last - first + 1) / Math.Abs(a.Framerate);
            }
            return Vector3.Abs((secs > 0 ? way / secs : Vector3.Zero) + motion.Velocity);
        }
    }
}
