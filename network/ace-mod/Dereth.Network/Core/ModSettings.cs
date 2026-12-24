// The mod's settings (`Settings.json` in the mod's folder) and the checks that decide whether the
// network can start, and the character screen's message, which the world sends whether or not it
// does. The world's registry key is never in the file: an environment variable holds it, so it
// stays out of anything an operator might share.

using System.Globalization;
using System.Text.Json;

namespace Dereth.Network;

public sealed class ModSettings
{
    /// <summary>The hub: `wss://host[:port][/prefix]`; plain `ws://` only on loopback, and only with <see cref="AllowLocalWs"/>.</summary>
    public string HubUrl { get; set; } = "wss://hub.dereth.network";

    /// <summary>Allows a plain `ws://` hub on this machine, for testing.</summary>
    public bool AllowLocalWs { get; set; }

    /// <summary>The world's slug in the hub's registry: the world half of its characters' addresses.</summary>
    public string Slug { get; set; } = "";

    /// <summary>The environment variable that holds the world's registry key (`drth_...`).</summary>
    public string KeyEnvironmentVariable { get; set; } = "DERETH_NETWORK_KEY";

    /// <summary>
    /// The TurbineChat room that carries the Global room (General, Trade, LFG, Roleplay, or empty for
    /// none) until the hub keeps one for the world: a hub that holds none is told this one, once, and
    /// keeps it; after that the hub's holds, set on its operator page or with `/dn admin global`.
    /// Null (not in the file): Roleplay. To go in a later release.
    /// </summary>
    public string? GlobalRoom { get; set; }

    /// <summary>Seconds a character must have played before it may send to the network.</summary>
    public uint MinCharacterAgeSeconds { get; set; }

    /// <summary>Where the network's records are kept, relative to the mod's folder.</summary>
    public string StorePath { get; set; } = "Dereth.Network.store.json";

    /// <summary>
    /// The world's message on the character screen, sent after the character list at every login
    /// (`Login_CharacterScreenMessage`, `0xF65A`), whether or not the network is on; empty for none.
    /// </summary>
    public string CharacterScreenMessage { get; set; } = "";

    /// <summary>The longest character screen message: the 16-bit length its string carries, a byte a character.</summary>
    public const int MaxScreenMessageChars = ushort.MaxValue;

    /// <summary>The character screen's message to send at login: null when it is unset or blank.</summary>
    public string? ScreenMessage() => string.IsNullOrWhiteSpace(CharacterScreenMessage) ? null : CharacterScreenMessage;

    // Phasing's settings are read as they come, whatever their type, so that a mistyped one keeps
    // phasing off and not the whole network (see Phase).

    /// <summary>
    /// `true` when the world shows its players the characters of other phasing worlds where they
    /// stand, and is seen in them; off unless set.
    /// </summary>
    public JsonElement? Phasing { get; set; }

    /// <summary>How translucent a player of another world is drawn: 0.0, solid, to 1.0, unseen; solid unless set.</summary>
    public JsonElement? PhasingTranslucency { get; set; }

    /// <summary>
    /// The color of a player of another world on the radar, one of the radar's ten: 1 blue (the game's
    /// lifestones), 2 gold (creatures), 3 white (players), 4 purple (portals), 5 red (player killers),
    /// 6 pink (PK-lite players), 7 green, 8 yellow (NPCs and vendors), 9 cyan (staff) or 10 bright
    /// green (fellows); 7 unless set, which the game uses for nothing else.
    /// </summary>
    public JsonElement? PhasingRadarColor { get; set; }

    /// <summary>The most players of other worlds one player is shown at once, the nearest first: 1 to 2,000; 30 unless set.</summary>
    public JsonElement? PhasingMost { get; set; }

    /// <summary>
    /// The blocks of the map kept out of phasing, each in hex, as `"0xA9B4"`: a character standing in
    /// one neither sees players of other worlds nor is seen by them.
    /// </summary>
    public JsonElement? PhasingOffBlocks { get; set; }

    /// <summary>
    /// The world's phasing as the settings give it. One of them that cannot be served (mistyped, out
    /// of its bounds, a block that is none) is named in <see cref="PhaseConfig.Wrong"/>, and keeps
    /// phasing off and nothing else.
    /// </summary>
    public PhaseConfig Phase()
    {
        if (Given(Phasing) is not { } on || on.ValueKind == JsonValueKind.False)
            return PhaseConfig.Off;
        var c = PhaseConfig.Default;
        PhaseConfig Wrong(string setting, JsonElement value, string why)
        {
            var raw = value.GetRawText();
            return PhaseConfig.Default with { Wrong = $"{setting} {(raw.Length <= 40 ? raw : raw[..40] + "...")} is not {why}" };
        }
        if (on.ValueKind != JsonValueKind.True)
            return Wrong(nameof(Phasing), on, "true or false");
        if (Given(PhasingTranslucency) is { } translucency)
        {
            if (Number(translucency) is null)
                return Wrong(nameof(PhasingTranslucency), translucency, "a number");
            if (Number(translucency) is not (double t and >= 0 and <= 1))
                return Wrong(nameof(PhasingTranslucency), translucency, "between 0.0 (solid) and 1.0 (unseen)");
            c = c with { Translucency = t };
        }
        if (Given(PhasingRadarColor) is { } color)
        {
            if (Number(color) is null)
                return Wrong(nameof(PhasingRadarColor), color, "a number");
            if (Whole(color) is not (int n and >= 1 and <= 10))
                return Wrong(nameof(PhasingRadarColor), color, "one of the radar's colors, 1 to 10");
            c = c with { RadarColor = (byte)n };
        }
        if (Given(PhasingMost) is { } most)
        {
            if (Number(most) is null)
                return Wrong(nameof(PhasingMost), most, "a number");
            if (Whole(most) is not (int n and >= 1 and <= PhaseWire.MaxHanded))
                return Wrong(nameof(PhasingMost), most, $"between 1 and {PhaseWire.MaxHanded}");
            c = c with { Most = n };
        }
        if (Given(PhasingOffBlocks) is { } list)
        {
            if (list.ValueKind != JsonValueKind.Array)
                return Wrong(nameof(PhasingOffBlocks), list, "a list of blocks, as [\"0xA9B4\"]");
            var off = new HashSet<ushort>();
            foreach (var b in list.EnumerateArray())
            {
                if (Block(b) is not ushort block)
                    return Wrong(nameof(PhasingOffBlocks), b, "a block in hex, as \"0xA9B4\"");
                off.Add(block);
            }
            c = c with { OffBlocks = off };
        }
        return c;
    }

    /// <summary>A setting the file gives: null when it leaves it out, or gives null.</summary>
    private static JsonElement? Given(JsonElement? e) => e is { ValueKind: not (JsonValueKind.Null or JsonValueKind.Undefined) } ? e : null;

    /// <summary>
    /// A number as the settings give it: a JSON number, or text that holds one alone (`"30"`), as ACE's
    /// own settings take them; text with anything else in it, spaces around it too, is none.
    /// </summary>
    private static double? Number(JsonElement e) => e.ValueKind switch
    {
        JsonValueKind.Number when e.TryGetDouble(out var n) && double.IsFinite(n) => n,
        JsonValueKind.String when double.TryParse(e.GetString(), NumberStyles.AllowLeadingSign | NumberStyles.AllowDecimalPoint | NumberStyles.AllowExponent,
            CultureInfo.InvariantCulture, out var n) && double.IsFinite(n) => n,
        _ => null,
    };

    private static int? Whole(JsonElement e) => Number(e) is double n and > int.MinValue and < int.MaxValue && Math.Floor(n) == n ? (int)n : null;

    /// <summary>
    /// A block as the settings name it: up to four hex digits, `"0xA9B4"`, or without the `0x` when a
    /// letter among them says they are hex. A number, or decimal digits alone, may be a block counted
    /// in tens: it is refused rather than taken for another.
    /// </summary>
    private static ushort? Block(JsonElement e)
    {
        if (e.ValueKind != JsonValueKind.String)
            return null;
        var s = e.GetString()!.Trim();
        var marked = s.StartsWith("0x", StringComparison.OrdinalIgnoreCase);
        var digits = marked ? s[2..] : s;
        return digits.Length is >= 1 and <= 4 && digits.All(char.IsAsciiHexDigit) && (marked || digits.Any(char.IsAsciiLetter))
            ? Convert.ToUInt16(digits, 16)
            : null;
    }

    /// <summary>
    /// Settings renamed before any release read them under the old name: the old name is refused,
    /// naming the new one, so a setting is never silently dropped.
    /// </summary>
    private static readonly (string Old, string New)[] Refused = [("EventsRoom", "GlobalRoom")];

    /// <summary>
    /// Settings no longer read, and why: a file that still has one is used without it, and the log
    /// says so once.
    /// </summary>
    private static readonly (string Name, string Why)[] Retired =
    [
        ("DiscordMirrors", "the world's own rooms are mirrored into Discord as its operator sets them on the hub's operator page"),
    ];

    /// <summary>The lines the log says once of a file that has settings no longer read.</summary>
    public static IReadOnlyList<string> Notes(string text)
    {
        using var doc = JsonDocument.Parse(text, new JsonDocumentOptions
        {
            AllowTrailingCommas = true,
            CommentHandling = JsonCommentHandling.Skip,
        });
        var notes = new List<string>();
        if (doc.RootElement.ValueKind != JsonValueKind.Object)
            return notes;
        foreach (var p in doc.RootElement.EnumerateObject())
            foreach (var (name, why) in Retired)
                if (p.Name.Equals(name, StringComparison.OrdinalIgnoreCase))
                    notes.Add($"{name} in Settings.json is not read: {why}");
        return notes;
    }

    /// <summary>
    /// Why the file cannot be used as it is: a refused old setting name, or a character screen
    /// message that is not text the client can show; else null.
    /// </summary>
    public static string? Problem(string text)
    {
        using var doc = JsonDocument.Parse(text, new JsonDocumentOptions
        {
            AllowTrailingCommas = true,
            CommentHandling = JsonCommentHandling.Skip,
        });
        if (doc.RootElement.ValueKind != JsonValueKind.Object)
            return null;
        foreach (var p in doc.RootElement.EnumerateObject())
        {
            foreach (var (old, now) in Refused)
                if (p.Name.Equals(old, StringComparison.OrdinalIgnoreCase))
                    return $"unknown setting {p.Name} in Settings.json: it is now {now}; rename it (the old name is not read)";

            if (!p.Name.Equals(nameof(CharacterScreenMessage), StringComparison.OrdinalIgnoreCase)
                || p.Value.ValueKind == JsonValueKind.Null)
                continue;
            if (p.Value.ValueKind != JsonValueKind.String)
                return $"{p.Name} in Settings.json is not text: put the message in quotes";
            if (ScreenMessageProblem(p.Value.GetString() ?? "") is { } why)
                return why;
        }
        return null;
    }


    /// <summary>
    /// Why `text` cannot be the character screen's message, or null: the client shows Windows-1252
    /// text, with line breaks and tabs but no other control character, and its length is 16 bits.
    /// </summary>
    public static string? ScreenMessageProblem(string text)
    {
        var count = 0;
        foreach (var r in text.EnumerateRunes())
        {
            count++;
            var c = r.Value;
            if (c is '\r' or '\n' or '\t')
                continue;
            if (c is < 0x20 or (>= 0x7F and <= 0x9F))
                return $"CharacterScreenMessage holds the control character U+{c:X4}; only line breaks and tabs may be in it";
            if (!TextRules.Cp1252Exact(c))
                return $"CharacterScreenMessage holds U+{c:X4}, which the client cannot show: it shows Windows-1252 text only";
        }
        if (count > MaxScreenMessageChars)
            return $"CharacterScreenMessage is {count} characters long; the client takes at most {MaxScreenMessageChars}";
        return null;
    }

    public static ModSettings FromJson(string text) =>
        JsonSerializer.Deserialize<ModSettings>(text, new JsonSerializerOptions
        {
            PropertyNameCaseInsensitive = true,
            AllowTrailingCommas = true,
            ReadCommentHandling = JsonCommentHandling.Skip,
        }) ?? new ModSettings();
}

/// <summary>The room slots the Global room may be carried in, and the world's own rooms that may be mirrored into Discord.</summary>
public enum RoomSlot
{
    General,
    Trade,
    Lfg,
    Roleplay,
}

public static class RoomSlots
{
    public static bool TryParse(string s, out RoomSlot slot)
    {
        switch (Text.AsciiLower(s.Trim()))
        {
            case "general": slot = RoomSlot.General; return true;
            case "trade": slot = RoomSlot.Trade; return true;
            case "lfg": slot = RoomSlot.Lfg; return true;
            case "roleplay": slot = RoomSlot.Roleplay; return true;
            default: slot = default; return false;
        }
    }

    /// <summary>The room's TurbineChat channel number.</summary>
    public static uint Channel(RoomSlot s) => s switch
    {
        RoomSlot.General => 2,
        RoomSlot.Trade => 3,
        RoomSlot.Lfg => 4,
        _ => 5,
    };

    /// <summary>The name the world carries the room under on the link, as one of its own rooms.</summary>
    public static string Room(RoomSlot s) => s switch
    {
        RoomSlot.General => "general",
        RoomSlot.Trade => "trade",
        RoomSlot.Lfg => "lfg",
        _ => "roleplay",
    };

    public static string Name(RoomSlot s) => s switch
    {
        RoomSlot.General => "General",
        RoomSlot.Trade => "Trade",
        RoomSlot.Lfg => "LFG",
        _ => "Roleplay",
    };
}

/// <summary>A hub address, checked.</summary>
public static class HubUrl
{
    /// <summary>
    /// The link's address for `slug` at `hub`: `wss://` anywhere, `ws://` only to a loopback host
    /// and only when allowed. No user, query or fragment.
    /// </summary>
    public static bool TryLink(string hub, string slug, bool allowLocalWs, out Uri link, out string why)
    {
        link = null!;
        if (!Uri.TryCreate(hub.Trim(), UriKind.Absolute, out var root))
        {
            why = "HubUrl is not an address";
            return false;
        }
        if (root.Scheme != "wss" && !(root.Scheme == "ws" && allowLocalWs && root.IsLoopback))
        {
            why = root.Scheme == "ws"
                ? "plain ws:// is for a hub on this machine only, with AllowLocalWs; use wss://"
                : "HubUrl must be wss://host";
            return false;
        }
        if (root.UserInfo.Length != 0 || root.Query.Length != 0 || root.Fragment.Length != 0)
        {
            why = "HubUrl holds a user, a query or a fragment";
            return false;
        }
        var prefix = root.AbsolutePath.TrimEnd('/');
        link = new Uri(root.GetLeftPart(UriPartial.Authority) + prefix + "/v1/servers/" + slug + "/link");
        why = "";
        return true;
    }

    /// <summary>Whether `key` is a registry key: `drth_` and 43 characters of base64url.</summary>
    public static bool IsKey(string? key)
    {
        if (key is null || key.Length != 48 || !key.StartsWith("drth_", StringComparison.Ordinal))
            return false;
        for (var i = 5; i < key.Length; i++)
        {
            var c = key[i];
            if (!(c is >= 'a' and <= 'z' || c is >= 'A' and <= 'Z' || c is >= '0' and <= '9' || c is '-' or '_'))
                return false;
        }
        return true;
    }
}
