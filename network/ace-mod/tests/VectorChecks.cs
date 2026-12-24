// The conformance vectors, run against the mod's own code.

using System.Text.Json;

namespace Dereth.Network.Harness;

internal static class VectorChecks
{
    public static void Run(Checks c, string? dir)
    {
        if (dir is null)
        {
            c.NotRun("vectors", "network/conformance/vectors not found; pass --vectors");
            return;
        }
        Addresses(c, Path.Combine(dir, "addresses.json"));
        TextRulesVectors(c, Path.Combine(dir, "text.json"));
        Messages(c, Path.Combine(dir, "messages.json"));
        Challenges(c, Path.Combine(dir, "challenge.json"));
        Directory(c, Path.Combine(dir, "directory.json"));
        Reach(c, Path.Combine(dir, "reach.json"));
        Say(c, Path.Combine(dir, "say.json"));
        Rooms(c, Path.Combine(dir, "rooms.json"));
        Phase(c, Path.Combine(dir, "phase.json"));
    }

    /// <summary>
    /// One field of a phase message, by its path (`states.0.motion.forward`): a list by its length,
    /// but `blocks`, `blocked`, `worlds`, `who` and `jump`, which stand for the list itself.
    /// </summary>
    private static object? PhaseField(PhaseMessage m, string name)
    {
        static double? N(uint? v) => v;
        var p = name.Split('.');
        int At(int i) => int.Parse(p[i], System.Globalization.CultureInfo.InvariantCulture);
        switch (m)
        {
            case PhaseView v when name == "blocks":
                return Parse("[" + string.Join(",", v.Blocks) + "]");
            case PhaseView v when name == "blocked":
                return Parse("[" + string.Join(",", v.Blocked.Select(Json.Str)) + "]");
            case PhaseView v when name == "off":
                return v.Off;
            case PhaseWatched w when name == "blocks":
                return Parse("[" + string.Join(",", w.Blocks) + "]");
            case PhaseWatched w when name == "worlds":
                return Parse("[" + string.Join(",", w.Worlds.Select(Json.Str)) + "]");
            case PhaseGone g when name == "who":
                return Parse("[" + string.Join(",", g.Who.Select(a => Json.Str(a.ToString()))) + "]");
            case PhaseStates s when p[0] == "states":
            {
                if (p.Length == 1)
                    return (double)s.States.Count;
                var st = s.States[At(1)];
                return p[2..] switch
                {
                    ["who"] => st.Who.ToString(),
                    ["cell"] => (double)st.Place.Cell,
                    ["x"] => st.Place.X,
                    ["y"] => st.Place.Y,
                    ["z"] => st.Place.Z,
                    ["heading"] => st.Place.Heading,
                    ["motion", "stance"] => (double)st.Motion.Stance,
                    ["motion", "forward"] => N(st.Motion.Forward),
                    ["motion", "forward_speed"] => st.Motion.ForwardSpeed,
                    ["motion", "side"] => N(st.Motion.Side),
                    ["motion", "side_speed"] => st.Motion.SideSpeed,
                    ["motion", "turn"] => N(st.Motion.Turn),
                    ["motion", "turn_speed"] => st.Motion.TurnSpeed,
                    ["actions"] => (double)st.Actions.Count,
                    ["actions", _, "command"] => (double)st.Actions[At(3)].Command,
                    ["actions", _, "speed"] => st.Actions[At(3)].Speed,
                    ["grounded"] => st.Grounded,
                    ["jump"] => st.Jump is { } j ? Parse("[" + Json.F64(j.X) + "," + Json.F64(j.Y) + "," + Json.F64(j.Z) + "]") : null,
                    ["effects"] => (double)st.Effects.Count,
                    ["effects", _, "script"] => (double)st.Effects[At(3)].Script,
                    ["effects", _, "intensity"] => st.Effects[At(3)].Intensity,
                    ["sounds"] => (double)st.Sounds.Count,
                    ["sounds", _, "sound"] => (double)st.Sounds[At(3)].Sound,
                    ["sounds", _, "volume"] => st.Sounds[At(3)].Volume,
                    ["age"] => st.Age,
                    _ => "(no such field)",
                };
            }
            case PhaseDetailsMessage d when p[0] == "details":
            {
                if (p.Length == 1)
                    return (double)d.Details.Count;
                var x = d.Details[At(1)];
                return p[2..] switch
                {
                    ["who"] => x.Who.ToString(),
                    ["level"] => N(x.Level),
                    ["heritage"] => N(x.Heritage),
                    ["gender"] => N(x.Gender),
                    ["title"] => x.Title,
                    ["face", _] when x.Face is null => null,
                    ["face", "eyes_texture"] => (double)x.Face!.Value.EyesTexture,
                    ["face", "nose_texture"] => (double)x.Face!.Value.NoseTexture,
                    ["face", "mouth_texture"] => (double)x.Face!.Value.MouthTexture,
                    ["face", "eyes_palette"] => (double)x.Face!.Value.EyesPalette,
                    ["face", "hair_palette"] => (double)x.Face!.Value.HairPalette,
                    ["face", "skin_palette"] => (double)x.Face!.Value.SkinPalette,
                    _ => "(no such field)",
                };
            }
            case PhaseSay y:
                return name switch
                {
                    "who" => y.Who.ToString(),
                    "how" => y.How switch
                    {
                        PhaseSpeech.Say => "say",
                        PhaseSpeech.Emote => "emote",
                        _ => "soul_emote",
                    },
                    "text" => y.Text,
                    _ => "(no such field)",
                };
            case PhaseLooks l when p[0] == "looks":
            {
                if (p.Length == 1)
                    return (double)l.Looks.Count;
                var lk = l.Looks[At(1)];
                var a = lk.Appearance;
                return p[2..] switch
                {
                    ["who"] => lk.Who.ToString(),
                    ["setup"] => (double)a.Setup,
                    ["motion_table"] => (double)a.MotionTable,
                    ["sound_table"] => N(a.SoundTable),
                    ["effect_table"] => N(a.EffectTable),
                    ["palette"] => N(a.Palette),
                    ["scale"] => a.Scale,
                    ["subpalettes"] => (double)a.Subpalettes.Count,
                    ["subpalettes", _, "id"] => (double)a.Subpalettes[At(3)].Id,
                    ["subpalettes", _, "offset"] => (double)a.Subpalettes[At(3)].Offset,
                    ["subpalettes", _, "length"] => (double)a.Subpalettes[At(3)].Length,
                    ["textures"] => (double)a.Textures.Count,
                    ["textures", _, "part"] => (double)a.Textures[At(3)].Part,
                    ["textures", _, "old"] => (double)a.Textures[At(3)].Old,
                    ["textures", _, "new"] => (double)a.Textures[At(3)].New,
                    ["parts"] => (double)a.Parts.Count,
                    ["parts", _, "part"] => (double)a.Parts[At(3)].Part,
                    ["parts", _, "id"] => (double)a.Parts[At(3)].Id,
                    _ => "(no such field)",
                };
            }
            case PhaseHeldMessage h when p[0] == "held":
            {
                if (p.Length == 1)
                    return (double)h.Held.Count;
                var x = h.Held[At(1)];
                if (p[2..] is ["who"])
                    return x.Who.ToString();
                if (p[2..] is ["items"])
                    return (double)x.Items.Count;
                if (p.Length < 5 || p[2] != "items")
                    return "(no such field)";
                var i = x.Items[At(3)];
                return p[4..] switch
                {
                    ["location"] => (double)i.Location,
                    ["placement"] => (double)i.Placement,
                    ["setup"] => (double)i.Setup,
                    ["palette"] => N(i.Palette),
                    ["scale"] => i.Scale,
                    ["translucency"] => i.Translucency,
                    ["name"] => i.Name,
                    ["subpalettes"] => (double)i.Subpalettes.Count,
                    ["subpalettes", _, "id"] => (double)i.Subpalettes[At(5)].Id,
                    ["subpalettes", _, "offset"] => (double)i.Subpalettes[At(5)].Offset,
                    ["subpalettes", _, "length"] => (double)i.Subpalettes[At(5)].Length,
                    ["textures"] => (double)i.Textures.Count,
                    ["textures", _, "part"] => (double)i.Textures[At(5)].Part,
                    ["textures", _, "old"] => (double)i.Textures[At(5)].Old,
                    ["textures", _, "new"] => (double)i.Textures[At(5)].New,
                    ["parts"] => (double)i.Parts.Count,
                    ["parts", _, "part"] => (double)i.Parts[At(5)].Part,
                    ["parts", _, "id"] => (double)i.Parts[At(5)].Id,
                    _ => "(no such field)",
                };
            }
        }
        return "(no such field)";
    }

    /// <summary>
    /// The phase messages, as <see cref="Rooms"/> holds the rooms messages: each `ok` frame reads as
    /// its type, is written back holding every field it had and reads back unchanged, with the values
    /// `expect` gives; each `partial` frame reads without its entries out of their bounds; each
    /// `later` frame reads, leaving out what it adds; a reader of the phase messages alone skips each
    /// `unknown` frame, and the other families' readers skip the phase messages; and each `malformed`
    /// frame is refused.
    /// </summary>
    private static void Phase(Checks c, string path)
    {
        const string s = "vectors/phase";
        using var doc = Load(c, s, path);
        var root = doc.RootElement;
        var count = 0;
        foreach (var v in root.GetProperty("ok").EnumerateArray())
        {
            count++;
            var type = v.GetProperty("type").GetString()!;
            var frame = Expand(v.GetProperty("frame").GetString()!);
            var r = PhaseWire.Read(frame);
            if (r.Status != ReadStatus.Ok)
            {
                c.Fail(s, $"{type} frame reads ({r.Status}: {r.Why}): {(frame.Length > 200 ? frame[..200] + "..." : frame)}");
                continue;
            }
            c.Check(s, r.Message!.Type == type, $"{type} frame reads as {type} (got {r.Message!.Type})");
            var written = PhaseWire.Write(r.Message!);
            var again = PhaseWire.Read(written);
            c.Check(s, again.Status == ReadStatus.Ok && PhaseWire.Write(again.Message!) == written,
                $"{type} survives a write and a read: {written}");
            c.Check(s, Covers(Parse(written), Parse(frame)), $"{type}: every field of the vector is written with its value: {written}");
            if (v.TryGetProperty("expect", out var expect))
                foreach (var want in expect.EnumerateObject())
                {
                    var got = PhaseField(r.Message!, want.Name);
                    c.Check(s, Same(got, want.Value), $"{type}: {want.Name} reads as {want.Value} (got {got})");
                }
            c.Check(s, Wire.Read(frame).Status == ReadStatus.Unknown && DirectoryWire.Read(frame).Status == ReadStatus.Unknown
                && ReachWire.Read(frame).Status == ReadStatus.Unknown && SayWire.Read(frame).Status == ReadStatus.Unknown
                && RoomsWire.Read(frame).Status == ReadStatus.Unknown,
                $"the link's, the directory's, the reach, the say and the rooms messages' readers skip {type}");
        }
        foreach (var v in root.GetProperty("partial").EnumerateArray())
        {
            count++;
            var type = v.GetProperty("type").GetString()!;
            var note = v.GetProperty("note").GetString();
            var r = PhaseWire.Read(Expand(v.GetProperty("frame").GetString()!));
            c.Check(s, r.Status == ReadStatus.Ok && r.Message!.Type == type && r.Why != "",
                $"{type} with {note} reads without that entry, and says why ({r.Status}: {r.Why})");
            if (r.Message is null)
                continue;
            foreach (var want in v.GetProperty("expect").EnumerateObject())
            {
                var got = PhaseField(r.Message, want.Name);
                c.Check(s, Same(got, want.Value), $"{type} with {note}: {want.Name} reads as {want.Value} (got {got})");
            }
        }
        foreach (var v in root.GetProperty("later").EnumerateArray())
        {
            count++;
            var frame = Expand(v.GetString()!);
            var r = PhaseWire.Read(frame);
            c.Check(s, r.Status == ReadStatus.Ok && PhaseWire.Write(r.Message!).Length < frame.Length,
                $"a later version's frame reads, leaving out what it adds: {frame} ({r.Status}: {r.Why})");
        }
        foreach (var v in root.GetProperty("unknown").EnumerateArray())
        {
            count++;
            var frame = Expand(v.GetString()!);
            c.Check(s, PhaseWire.Read(frame).Status == ReadStatus.Unknown, $"{frame} is skipped as unknown");
        }
        foreach (var v in root.GetProperty("malformed").EnumerateArray())
        {
            count++;
            var frame = Expand(v.GetString()!);
            var r = PhaseWire.Read(frame);
            c.Check(s, r.Status == ReadStatus.Malformed, $"{(frame.Length > 200 ? frame[..200] + "..." : frame)} is malformed (got {r.Status})");
        }
        c.Check(s, count > 0, $"{count} phase vectors ran");
    }

    /// <summary>One field of a rooms message, by its name.</summary>
    private static object? RoomsField(RoomsMessage m, string name) => (m, name) switch
    {
        (RoomsSetup r, "id") => r.Id,
        (RoomsSetup r, "global") => r.Global,
        (RoomsSetup r, "mirrored") => Parse("[" + string.Join(",", r.Mirrored.Select(Json.Str)) + "]"),
        (RoomsGlobal g, "id") => g.Id,
        (RoomsGlobal g, "room") => g.Room,
        (RoomsGlobal g, "seed") => g.Seed,
        _ => "(no such field)",
    };

    /// <summary>
    /// The rooms messages, as <see cref="Say"/> holds the say messages: each `ok` frame reads as its
    /// type, is written back holding every field it had and reads back unchanged, with the values
    /// `expect` gives; each `later` frame reads, leaving out what it adds; a reader of the rooms
    /// messages alone skips each `unknown` frame, and the other families' readers skip the rooms
    /// messages; and each `malformed` frame is refused.
    /// </summary>
    private static void Rooms(Checks c, string path)
    {
        const string s = "vectors/rooms";
        using var doc = Load(c, s, path);
        var root = doc.RootElement;
        var count = 0;
        foreach (var v in root.GetProperty("ok").EnumerateArray())
        {
            count++;
            var type = v.GetProperty("type").GetString()!;
            var frame = Expand(v.GetProperty("frame").GetString()!);
            var r = RoomsWire.Read(frame);
            if (r.Status != ReadStatus.Ok)
            {
                c.Fail(s, $"{type} frame reads ({r.Status}: {r.Why}): {(frame.Length > 200 ? frame[..200] + "..." : frame)}");
                continue;
            }
            c.Check(s, r.Message!.Type == type, $"{type} frame reads as {type} (got {r.Message!.Type})");
            var written = RoomsWire.Write(r.Message!);
            var again = RoomsWire.Read(written);
            c.Check(s, again.Status == ReadStatus.Ok && RoomsWire.Write(again.Message!) == written,
                $"{type} survives a write and a read: {written}");
            c.Check(s, Covers(Parse(written), Parse(frame)), $"{type}: every field of the vector is written with its value: {written}");
            if (v.TryGetProperty("expect", out var expect))
                foreach (var want in expect.EnumerateObject())
                {
                    var got = RoomsField(r.Message!, want.Name);
                    c.Check(s, Same(got, want.Value), $"{type}: {want.Name} reads as {want.Value} (got {got})");
                }
            c.Check(s, Wire.Read(frame).Status == ReadStatus.Unknown && DirectoryWire.Read(frame).Status == ReadStatus.Unknown
                && ReachWire.Read(frame).Status == ReadStatus.Unknown && SayWire.Read(frame).Status == ReadStatus.Unknown,
                $"the link's, the directory's, the reach and the say messages' readers skip {type}");
        }
        foreach (var v in root.GetProperty("later").EnumerateArray())
        {
            count++;
            var frame = Expand(v.GetString()!);
            var r = RoomsWire.Read(frame);
            c.Check(s, r.Status == ReadStatus.Ok && RoomsWire.Write(r.Message!).Length < frame.Length,
                $"a later version's frame reads, leaving out what it adds: {frame} ({r.Status}: {r.Why})");
        }
        foreach (var v in root.GetProperty("unknown").EnumerateArray())
        {
            count++;
            var frame = Expand(v.GetString()!);
            c.Check(s, RoomsWire.Read(frame).Status == ReadStatus.Unknown, $"{frame} is skipped as unknown");
        }
        foreach (var v in root.GetProperty("malformed").EnumerateArray())
        {
            count++;
            var frame = Expand(v.GetString()!);
            var r = RoomsWire.Read(frame);
            c.Check(s, r.Status == ReadStatus.Malformed, $"{(frame.Length > 200 ? frame[..200] + "..." : frame)} is malformed (got {r.Status})");
        }
        c.Check(s, count > 0, $"{count} rooms vectors ran");
    }

    /// <summary>One field of a say message, by its name.</summary>
    private static object? SayField(SayMessage m, string name) => (m, name) switch
    {
        (SayAsk a, "id") => a.Id,
        (SayAsk a, "room") => a.Room,
        (SayAsk a, "who") => a.Who.ToString(),
        (SayAsk a, "text") => a.Text,
        (SayAsk a, "via") => a.Via,
        (SayResult r, "id") => r.Id,
        (SayResult r, "outcome") => r.Outcome == SayOutcome.Said ? "said" : "refused",
        (SayResult r, "reason") => r.Reason,
        _ => "(no such field)",
    };

    /// <summary>
    /// The say messages: each `ok` frame reads as its type, is written back holding every field it
    /// had and reads back unchanged, with the values `expect` gives; each `later` frame reads, leaving
    /// out what it adds; a reader of the say messages alone skips each `unknown` frame, and the
    /// link's, the directory's and the reach messages' readers skip the say messages; and each
    /// `malformed` frame is refused.
    /// </summary>
    private static void Say(Checks c, string path)
    {
        const string s = "vectors/say";
        using var doc = Load(c, s, path);
        var root = doc.RootElement;
        var count = 0;
        foreach (var v in root.GetProperty("ok").EnumerateArray())
        {
            count++;
            var type = v.GetProperty("type").GetString()!;
            var frame = Expand(v.GetProperty("frame").GetString()!);
            var r = SayWire.Read(frame);
            if (r.Status != ReadStatus.Ok)
            {
                c.Fail(s, $"{type} frame reads ({r.Status}: {r.Why}): {(frame.Length > 200 ? frame[..200] + "..." : frame)}");
                continue;
            }
            c.Check(s, r.Message!.Type == type, $"{type} frame reads as {type} (got {r.Message!.Type})");
            var written = SayWire.Write(r.Message!);
            var again = SayWire.Read(written);
            c.Check(s, again.Status == ReadStatus.Ok && SayWire.Write(again.Message!) == written,
                $"{type} survives a write and a read: {written}");
            c.Check(s, Covers(Parse(written), Parse(frame)), $"{type}: every field of the vector is written with its value: {written}");
            if (v.TryGetProperty("expect", out var expect))
                foreach (var want in expect.EnumerateObject())
                {
                    var got = SayField(r.Message!, want.Name);
                    c.Check(s, Same(got, want.Value), $"{type}: {want.Name} reads as {want.Value} (got {got})");
                }
            c.Check(s, Wire.Read(frame).Status == ReadStatus.Unknown && DirectoryWire.Read(frame).Status == ReadStatus.Unknown
                && ReachWire.Read(frame).Status == ReadStatus.Unknown,
                $"the link's, the directory's and the reach messages' readers skip {type}");
        }
        foreach (var v in root.GetProperty("later").EnumerateArray())
        {
            count++;
            var frame = Expand(v.GetString()!);
            var r = SayWire.Read(frame);
            c.Check(s, r.Status == ReadStatus.Ok && SayWire.Write(r.Message!).Length < frame.Length,
                $"a later version's frame reads, leaving out what it adds: {frame} ({r.Status}: {r.Why})");
        }
        foreach (var v in root.GetProperty("unknown").EnumerateArray())
        {
            count++;
            var frame = Expand(v.GetString()!);
            c.Check(s, SayWire.Read(frame).Status == ReadStatus.Unknown, $"{frame} is skipped as unknown");
        }
        foreach (var v in root.GetProperty("malformed").EnumerateArray())
        {
            count++;
            var frame = Expand(v.GetString()!);
            var r = SayWire.Read(frame);
            c.Check(s, r.Status == ReadStatus.Malformed, $"{(frame.Length > 200 ? frame[..200] + "..." : frame)} is malformed (got {r.Status})");
        }
        foreach (var v in root.GetProperty("names").EnumerateArray())
        {
            count++;
            var (given, want) = (v.GetProperty("given").GetString()!, v.GetProperty("names").GetString()!);
            var got = SayWire.WithoutMark(given);
            c.Check(s, got == want, $"\"{given}\" names \"{got}\", not \"{want}\"");
        }
        c.Check(s, count > 0, $"{count} say vectors ran");
    }

    /// <summary>One field of a reach message, by its name.</summary>
    private static object? ReachField(ReachMessage m, string name) => (m, name) switch
    {
        (ReachAsk a, "id") => a.Id,
        (ReachAsk a, "from") => a.From.ToString(),
        (ReachAsk a, "to") => a.To.ToString(),
        (ReachResult r, "id") => r.Id,
        (ReachResult r, "reachable") => r.Reachable,
        _ => "(no such field)",
    };

    /// <summary>
    /// The reach messages: each `ok` frame reads as its type, is written back holding every field it
    /// had and reads back unchanged, with the values `expect` gives; each `later` frame reads, leaving
    /// out what it adds; a reader of the reach messages alone skips each `unknown` frame, and the
    /// link's and the directory's readers skip the reach messages; and each `malformed` frame is
    /// refused.
    /// </summary>
    private static void Reach(Checks c, string path)
    {
        const string s = "vectors/reach";
        using var doc = Load(c, s, path);
        var root = doc.RootElement;
        var count = 0;
        foreach (var v in root.GetProperty("ok").EnumerateArray())
        {
            count++;
            var type = v.GetProperty("type").GetString()!;
            var frame = Expand(v.GetProperty("frame").GetString()!);
            var r = ReachWire.Read(frame);
            if (r.Status != ReadStatus.Ok)
            {
                c.Fail(s, $"{type} frame reads ({r.Status}: {r.Why}): {frame}");
                continue;
            }
            c.Check(s, r.Message!.Type == type, $"{type} frame reads as {type} (got {r.Message!.Type})");
            var written = ReachWire.Write(r.Message!);
            var again = ReachWire.Read(written);
            c.Check(s, again.Status == ReadStatus.Ok && ReachWire.Write(again.Message!) == written,
                $"{type} survives a write and a read: {written}");
            c.Check(s, Covers(Parse(written), Parse(frame)), $"{type}: every field of the vector is written with its value: {written}");
            if (v.TryGetProperty("expect", out var expect))
                foreach (var want in expect.EnumerateObject())
                {
                    var got = ReachField(r.Message!, want.Name);
                    c.Check(s, Same(got, want.Value), $"{type}: {want.Name} reads as {want.Value} (got {got})");
                }
            c.Check(s, Wire.Read(frame).Status == ReadStatus.Unknown && DirectoryWire.Read(frame).Status == ReadStatus.Unknown,
                $"the link's and the directory's readers skip {type}");
        }
        foreach (var v in root.GetProperty("later").EnumerateArray())
        {
            count++;
            var frame = Expand(v.GetString()!);
            var r = ReachWire.Read(frame);
            c.Check(s, r.Status == ReadStatus.Ok && ReachWire.Write(r.Message!).Length < frame.Length,
                $"a later version's frame reads, leaving out what it adds: {frame} ({r.Status}: {r.Why})");
        }
        foreach (var v in root.GetProperty("unknown").EnumerateArray())
        {
            count++;
            var frame = Expand(v.GetString()!);
            c.Check(s, ReachWire.Read(frame).Status == ReadStatus.Unknown, $"{frame} is skipped as unknown");
        }
        foreach (var v in root.GetProperty("malformed").EnumerateArray())
        {
            count++;
            var frame = Expand(v.GetString()!);
            var r = ReachWire.Read(frame);
            c.Check(s, r.Status == ReadStatus.Malformed, $"{(frame.Length > 200 ? frame[..200] + "..." : frame)} is malformed (got {r.Status})");
        }
        c.Check(s, count > 0, $"{count} reach vectors ran");
    }

    /// <summary>One field of a directory message, by what the field means: a profile's by its path, a list's by its length.</summary>
    private static object? DirectoryField(DirectoryMessage m, string name) => (m, name) switch
    {
        (Listing l, "id") => l.Id,
        (Listing l, "who") => l.Who.ToString(),
        (Listing l, "on") => l.On,
        (Listing { Profile: null }, "profile") => null,
        (Listing { Profile: { } p }, "level") => (double)p.Level,
        (Listing { Profile: { } p }, "heritage") => (double)p.Heritage,
        (Listing { Profile: { } p }, "gender") => (double)p.Gender,
        (Listing { Profile: { } p }, "title") => p.Title,
        (Listing { Profile: { } p }, "skills") => (double)p.Skills.Count,
        (Listing { Profile: { } p }, "augmentations") => (double)p.Augmentations.Count,
        (Listing { Profile: { } p }, "deaths") => (double?)p.Deaths,
        (Listing { Profile: { } p }, "birth") => (double?)p.Birth,
        (Listing { Profile: { } p }, "attributes.self.base") => (double?)p.Attributes?.Self.Base,
        (Listing { Profile: { } p }, "allegiance.name") => p.Allegiance?.Name,
        (Listing { Profile: { } p }, "allegiance.patron") => p.Allegiance?.Patron?.ToString(),
        (ListingResult r, "id") => r.Id,
        (ListingResult r, "outcome") => DirectoryWire.Word(r.Outcome),
        (ListingResult r, "reason") => r.Reason is { } x ? DirectoryWire.Word(x) : null,
        (ListingResult r, "url") => r.Url,
        (ListingOff o, "who") => o.Who.ToString(),
        (ListingOff o, "by") => DirectoryWire.Word(o.By),
        _ => "(no such field)",
    };

    /// <summary>
    /// The directory's messages: each `ok` frame reads as its type, is written back holding every
    /// field it had and reads back unchanged, with the values `expect` gives; each `later` frame
    /// reads, leaving out what it adds; a reader of the directory's messages alone skips each
    /// `unknown` frame; and each `malformed` frame is refused.
    /// </summary>
    private static void Directory(Checks c, string path)
    {
        const string s = "vectors/directory";
        using var doc = Load(c, s, path);
        var root = doc.RootElement;
        c.Check(s, root.GetProperty("max_frame_bytes").GetInt32() == Wire.MaxMessageBytes, "the longest frame is the link's");
        var count = 0;
        foreach (var v in root.GetProperty("ok").EnumerateArray())
        {
            count++;
            var type = v.GetProperty("type").GetString()!;
            var frame = Expand(v.GetProperty("frame").GetString()!);
            var r = DirectoryWire.Read(frame);
            if (r.Status != ReadStatus.Ok)
            {
                c.Fail(s, $"{type} frame reads ({r.Status}: {r.Why}): {frame}");
                continue;
            }
            c.Check(s, r.Message!.Type == type, $"{type} frame reads as {type} (got {r.Message!.Type})");
            var written = DirectoryWire.Write(r.Message!);
            var again = DirectoryWire.Read(written);
            c.Check(s, again.Status == ReadStatus.Ok && DirectoryWire.Write(again.Message!) == written,
                $"{type} survives a write and a read: {written}");
            c.Check(s, Covers(Parse(written), Parse(frame)), $"{type}: every field of the vector is written with its value: {written}");
            if (v.TryGetProperty("expect", out var expect))
                foreach (var want in expect.EnumerateObject())
                {
                    var got = DirectoryField(r.Message!, want.Name);
                    c.Check(s, Same(got, want.Value), $"{type}: {want.Name} reads as {want.Value} (got {got})");
                }
        }
        foreach (var v in root.GetProperty("later").EnumerateArray())
        {
            count++;
            var frame = Expand(v.GetString()!);
            var r = DirectoryWire.Read(frame);
            c.Check(s, r.Status == ReadStatus.Ok && DirectoryWire.Write(r.Message!).Length < frame.Length,
                $"a later version's frame reads, leaving out what it adds: {frame} ({r.Status}: {r.Why})");
        }
        foreach (var v in root.GetProperty("unknown").EnumerateArray())
        {
            count++;
            var frame = Expand(v.GetString()!);
            c.Check(s, DirectoryWire.Read(frame).Status == ReadStatus.Unknown, $"{frame} is skipped as unknown");
        }
        foreach (var v in root.GetProperty("malformed").EnumerateArray())
        {
            count++;
            var frame = Expand(v.GetString()!);
            var r = DirectoryWire.Read(frame);
            c.Check(s, r.Status == ReadStatus.Malformed, $"{(frame.Length > 200 ? frame[..200] + "..." : frame)} is malformed (got {r.Status})");
        }
        c.Check(s, count > 0, $"{count} directory vectors ran");
        // A reader of the link's messages alone skips every directory message as a type it does not know.
        foreach (var v in root.GetProperty("ok").EnumerateArray())
        {
            var frame = Expand(v.GetProperty("frame").GetString()!);
            c.Check(s, Wire.Read(frame).Status == ReadStatus.Unknown, $"the link's own reader skips {v.GetProperty("type").GetString()}");
        }
    }

    /// <summary>
    /// The challenge datagrams: each `ok` one reads as its slug and nonce and is written again byte
    /// for byte, each `later` one reads, and no `refused` one reads.
    /// </summary>
    private static void Challenges(Checks c, string path)
    {
        const string s = "vectors/challenge";
        using var doc = Load(c, s, path);
        var root = doc.RootElement;
        bool Reads(JsonElement v, out byte[] bytes)
        {
            bytes = Convert.FromHexString(v.GetProperty("datagram").GetString()!);
            var got = Challenge.TryParse(bytes);
            return got is not null && got.Slug == v.GetProperty("slug").GetString()
                && Challenge.NonceHex(got.Nonce) == v.GetProperty("nonce").GetString();
        }
        var count = 0;
        foreach (var v in root.GetProperty("ok").EnumerateArray())
        {
            var reads = Reads(v, out var bytes);
            var nonce = Challenge.ParseNonceHex(v.GetProperty("nonce").GetString()!);
            var written = nonce is null ? null : new Challenge(v.GetProperty("slug").GetString()!, nonce).Encode();
            c.Check(s, reads && written is not null && written.AsSpan().SequenceEqual(bytes),
                $"{v.GetProperty("slug").GetString()} reads, and is written again byte for byte");
            count++;
        }
        foreach (var v in root.GetProperty("later").EnumerateArray())
        {
            c.Check(s, Reads(v, out _), $"a later version's {v.GetProperty("slug").GetString()} reads");
            count++;
        }
        foreach (var v in root.GetProperty("refused").EnumerateArray())
        {
            var bytes = Convert.FromHexString(v.GetProperty("datagram").GetString()!);
            c.Check(s, Challenge.TryParse(bytes) is null, $"refused: {v.GetProperty("why").GetString()}");
            count++;
        }
        c.Check(s, count > 0, $"{count} challenge vectors ran");
    }

    private static JsonDocument Load(Checks c, string section, string path)
    {
        try
        {
            return JsonDocument.Parse(File.ReadAllText(path));
        }
        catch (Exception e)
        {
            c.Fail(section, $"{Path.GetFileName(path)} does not read as JSON: {e.Message}");
            throw;
        }
    }

    private static void Addresses(Checks c, string path)
    {
        const string s = "vectors/addresses";
        using var doc = Load(c, s, path);
        var root = doc.RootElement;
        foreach (var v in root.GetProperty("ok").EnumerateArray())
        {
            var input = v.GetProperty("input").GetString()!;
            var ok = Address.TryParse(input, out var a, out var err);
            c.Check(s, ok
                && a.Name == v.GetProperty("name").GetString()
                && a.World == v.GetProperty("world").GetString()
                && a.Key == v.GetProperty("key").GetString()
                && a.IsChannel == v.GetProperty("channel").GetBoolean(),
                $"{Show(input)} parses to its halves and key (got {(ok ? $"{a.Name}|{a.World}|{a.Key}|{a.IsChannel}" : err.ToString())})");
        }
        foreach (var v in root.GetProperty("refused").EnumerateArray())
        {
            var input = v.GetString()!;
            c.Check(s, !Address.TryParse(input, out _, out _), $"{Show(input)} is refused");
        }
        var reserved = root.GetProperty("reserved_slugs").EnumerateArray().Select(x => x.GetString()!).ToList();
        foreach (var r in reserved)
            c.Check(s, !Address.IsNetworkSlug(r) && Address.ReservedSlugs.Contains(r), $"{r} is reserved");
        c.Check(s, reserved.Order().SequenceEqual(Address.ReservedSlugs.Order()), "the reserved slugs are exactly the vectors'");
    }

    private static void TextRulesVectors(Checks c, string path)
    {
        const string s = "vectors/text";
        using var doc = Load(c, s, path);
        var root = doc.RootElement;
        var max = root.GetProperty("max_line_chars").GetInt32();
        c.Check(s, max == TextRules.MaxLineChars, "the longest line is " + max);
        foreach (var v in root.GetProperty("lines").EnumerateArray())
        {
            var input = TextOf(v, "input");
            var expected = TextOf(v, "output");
            if (input == "LONG")
            {
                input = new string('x', 300);
                expected = new string('x', max);
            }
            var got = TextRules.SanitizeLine(input);
            c.Check(s, got == expected, $"line {Show(input)} -> {Show(expected)} (got {Show(got)})");
            c.Check(s, TextRules.SanitizeLine(got) == got, $"line {Show(input)} sanitises to itself once sanitised");
        }
        foreach (var v in root.GetProperty("names").EnumerateArray())
        {
            var input = v.GetProperty("input").GetString()!;
            var got = TextRules.SanitizeName(input);
            if (v.TryGetProperty("refused", out var r) && r.GetBoolean())
                c.Check(s, got is null, $"name {Show(input)} is refused (got {Show(got)})");
            else
            {
                var expected = v.GetProperty("output").GetString()!;
                c.Check(s, got == expected, $"name {Show(input)} -> {Show(expected)} (got {Show(got)})");
                c.Check(s, got is not null && TextRules.SanitizeName(got) == got,
                    $"name {Show(input)} sanitises to itself once sanitised");
            }
        }
    }

    /// <summary>A text vector's string: `field` as it is, or `field_parts` joined, each piece repeated its number of times.</summary>
    private static string TextOf(JsonElement v, string field)
    {
        if (v.TryGetProperty(field + "_parts", out var parts))
            return string.Concat(parts.EnumerateArray().Select(p =>
                string.Concat(Enumerable.Repeat(p[0].GetString()!, p[1].GetInt32()))));
        return v.GetProperty(field).GetString()!;
    }

    /// <summary>A frame with every `${c*N}` written out as the character c, N times.</summary>
    private static string Expand(string frame)
    {
        var b = new System.Text.StringBuilder();
        var rest = frame;
        while (true)
        {
            var at = rest.IndexOf("${", StringComparison.Ordinal);
            var end = at < 0 ? -1 : rest.IndexOf('}', at);
            if (at < 0 || end < 0)
            {
                b.Append(rest);
                return b.ToString();
            }
            b.Append(rest[..at]);
            var spec = rest[(at + 2)..end];
            var star = spec.IndexOf('*');
            if (star == 1 && int.TryParse(spec[2..], out var n))
                b.Append(spec[0], n);
            else
                b.Append(rest[at..(end + 1)]);
            rest = rest[(end + 1)..];
        }
    }

    /// <summary>One field of a message, by what the field means: read from the message, never from a writing of it.</summary>
    private static object? Field(WireMessage m, string name) => (m, name) switch
    {
        (Welcome w, "world") => w.World,
        (Welcome w, "worlds") => (double)w.Worlds.Count,
        (Welcome w, "hold_secs") => w.Limits.HoldSecs,
        (Welcome w, "result_timeout_secs") => w.Limits.ResultTimeoutSecs,
        (Welcome w, "tells_per_character.burst") => w.Limits.TellsPerCharacter.Burst,
        (Watch w, "owner") => w.Owner.ToString(),
        (Watch w, "target") => w.Target.ToString(),
        (Watch w, "on") => w.On,
        (Presence p, "to") => p.To.ToString(),
        (Presence p, "of") => p.Of.ToString(),
        (Presence p, "online") => p.Online,
        (Tell t, "id") => t.Id,
        (Tell t, "from") => t.From.ToString(),
        (Tell t, "to") => t.To.ToString(),
        (Tell t, "text") => t.Text,
        (Tell t, "friend") => t.Friend,
        (TellResult r, "id") => r.Id,
        (TellResult r, "outcome") => Wire.Word(r.Outcome),
        (TellResult r, "message") => r.Message,
        (RoomSay r, "id") => r.Id,
        (RoomSay r, "room") => r.Room,
        (RoomSay r, "from") => r.From.ToString(),
        (RoomSay r, "text") => r.Text,
        (RoomSay r, "via") => r.Via,
        (RoomLine r, "room") => r.Room,
        (RoomLine r, "from") => r.From.ToString(),
        (RoomLine r, "text") => r.Text,
        (RoomLine r, "via") => r.Via,
        (ChannelLine l, "channel") => l.Channel,
        (ChannelLine l, "from") => l.From.ToString(),
        (ChannelLine l, "to") => l.To.ToString(),
        (ChannelLine l, "text") => l.Text,
        (PersonRequest p, "id") => p.Id,
        (PersonRequest p, "op") => Wire.Word(p.Op),
        (PersonRequest p, "who") => p.Who.ToString(),
        (PersonRequest p, "target") => p.Target?.ToString(),
        (PersonRequest p, "targets") => Parse(Json.Array(p.TargetList.Select(a => Json.Str(a.ToString())))),
        (PersonRequest p, "shown") => p.Shown,
        (PersonResult r, "id") => r.Id,
        (PersonResult r, "outcome") => Wire.Word(r.Outcome),
        (PersonResult r, "code") => r.Code,
        (PersonResult r, "expires_secs") => (double?)r.ExpiresSecs,
        (PersonResult r, "url") => r.Url,
        (PersonResult r, "characters") => Parse(Json.Array(r.Characters.Select(a => Json.Str(a.ToString())))),
        (PersonWatch w, "who") => w.Who.ToString(),
        (PersonWatch w, "on") => w.On,
        (PersonFriends v, "to") => v.To.ToString(),
        (PersonFriends v, "linked") => v.Linked,
        (PersonFriends v, "alts") => PersonFriends.EarlierAlts,
        (PersonFriends v, "persons") => Parse(Json.Array(v.Persons.Select(p =>
            "{\"handle\":" + Json.Str(p.Handle.ToString()) + ",\"characters\":"
            + Json.Array(p.Characters.Select(a => Json.Str(a.ToString()))) + "}"))),
        _ => "(no such field)",
    };

    private static bool Same(object? got, JsonElement want) => want.ValueKind switch
    {
        JsonValueKind.String => got is string s && s == want.GetString(),
        JsonValueKind.Number => got is double d && d == want.GetDouble(),
        JsonValueKind.True => got is true,
        JsonValueKind.False => got is false,
        JsonValueKind.Null => got is null,
        JsonValueKind.Array or JsonValueKind.Object => got is JsonElement e && Covers(e, want) && Covers(want, e),
        _ => false,
    };

    private static void Messages(Checks c, string path)
    {
        const string s = "vectors/messages";
        using var doc = Load(c, s, path);
        var root = doc.RootElement;
        var max = root.GetProperty("max_frame_bytes").GetInt32();
        c.Check(s, max == Wire.MaxMessageBytes, "the longest frame is " + max);
        var identical = 0;
        var ok = 0;
        foreach (var v in root.GetProperty("ok").EnumerateArray())
        {
            ok++;
            var type = v.GetProperty("type").GetString()!;
            var frame = Expand(v.GetProperty("frame").GetString()!);
            var r = Wire.Read(frame);
            if (r.Status != ReadStatus.Ok)
            {
                c.Fail(s, $"{type} frame reads ({r.Status}: {r.Why})");
                continue;
            }
            c.Check(s, r.Message!.Type == type, $"{type} frame reads as {type} (got {r.Message!.Type})");
            var written = Wire.Write(r.Message!);
            var again = Wire.Read(written);
            c.Check(s, again.Status == ReadStatus.Ok && again.Message!.Type == type && Wire.Write(again.Message!) == written,
                $"{type} survives a write and a read: {written}");
            c.Check(s, Covers(Parse(written), Parse(frame)), $"{type}: every field of the vector is written with its value: {written}");
            if (v.TryGetProperty("expect", out var expect))
                foreach (var want in expect.EnumerateObject())
                {
                    var got = Field(r.Message!, want.Name);
                    c.Check(s, Same(got, want.Value), $"{type}: {want.Name} reads as {want.Value} (got {got})");
                }
            if (written == frame)
                identical++;
        }
        c.Note(s, $"{identical} of {ok} ok frames are written back byte for byte (the others differ only by a default the writer spells out)");
        foreach (var v in root.GetProperty("unknown").EnumerateArray())
        {
            var frame = Expand(v.GetString()!);
            c.Check(s, Wire.Read(frame).Status == ReadStatus.Unknown, $"{frame} is skipped as unknown");
        }
        foreach (var v in root.GetProperty("malformed").EnumerateArray())
        {
            var frame = Expand(v.GetString()!);
            var r = Wire.Read(frame);
            c.Check(s, r.Status == ReadStatus.Malformed, $"{frame} is malformed (got {r.Status})");
        }
        var longFrame = "{\"type\":\"status\",\"state\":\"" + new string('x', max) + "\"}";
        c.Check(s, Wire.Read(longFrame).Status == ReadStatus.Malformed, "a frame longer than the limit is malformed");
    }

    private static JsonElement Parse(string json)
    {
        using var d = JsonDocument.Parse(json);
        return d.RootElement.Clone();
    }

    /// <summary>Whether `big` has every field of `small` with an equal value (numbers by value).</summary>
    private static bool Covers(JsonElement big, JsonElement small)
    {
        if (small.ValueKind == JsonValueKind.Object)
        {
            if (big.ValueKind != JsonValueKind.Object)
                return false;
            foreach (var p in small.EnumerateObject())
                if (!big.TryGetProperty(p.Name, out var b) || !Covers(b, p.Value))
                    return false;
            return true;
        }
        if (small.ValueKind == JsonValueKind.Array)
        {
            if (big.ValueKind != JsonValueKind.Array || big.GetArrayLength() != small.GetArrayLength())
                return false;
            return big.EnumerateArray().Zip(small.EnumerateArray()).All(z => Covers(z.First, z.Second));
        }
        if (small.ValueKind == JsonValueKind.Number)
            return big.ValueKind == JsonValueKind.Number && big.GetDouble() == small.GetDouble();
        if (small.ValueKind == JsonValueKind.String)
            return big.ValueKind == JsonValueKind.String && big.GetString() == small.GetString();
        return big.ValueKind == small.ValueKind;
    }

    public static string Show(string? s) =>
        s is null ? "(refused)" : "\"" + string.Concat(s.Select(ch => ch < 0x20 || ch > 0x7E ? $"\\u{(int)ch:x4}" : ch.ToString())) + "\"";
}
