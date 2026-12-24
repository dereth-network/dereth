// A world without ACE: a list of characters, and a record of everything shown to them. It hosts the
// mod's own world half, so the harness drives exactly the code the mod runs inside ACE.

namespace Dereth.Network.Harness;

internal sealed record Shown(uint To, string Kind, string Name = "", uint Id = 0, string Text = "", bool Online = false,
    FriendRowKind Row = 0, RoomSlot? Room = null);

/// <summary>A world's own answers of what stands where: its land, what stands on it, its rooms and the cells it fences for houses.</summary>
internal sealed record WorldGround(Func<uint, double, double, LandPoint?> Land, Func<PhasePlace, double, UnderPoint?> Under,
    Func<PhasePlace, uint?> Room, Func<PhasePlace, bool> InRoom, Func<uint, bool> Restricted);

internal sealed class FakeCharacter
{
    public required uint Id { get; init; }
    public required string Name { get; set; }
    public bool Online { get; set; } = true;
    public int? Age { get; set; } = 100_000;
    public bool AppearOffline { get; set; }
    public string? Away { get; set; }
    public bool ListensToRoom { get; set; } = true;
    /// <summary>The rooms it listens to, while it listens at all; every room when null.</summary>
    public HashSet<RoomSlot>? Rooms { get; set; }
    public bool Gagged { get; set; }
    public bool Banned { get; set; }
    /// <summary>An Olthoi player, whom the world's rooms every player may use do not take.</summary>
    public bool Olthoi { get; set; }
    /// <summary>The characters of this world it squelches in every room, by id.</summary>
    public HashSet<uint> SquelchedLocals { get; } = [];
    /// <summary>The accounts of this world's characters it squelches, by name.</summary>
    public HashSet<string> SquelchedAccounts { get; } = [];
    /// <summary>Whether it squelches everyone.</summary>
    public bool SquelchesEveryone { get; set; }
    /// <summary>The name of its account.</summary>
    public string? Account { get; set; }

    // What the directory's profile is made of.
    public uint Level { get; set; } = 10;
    public Seeable Values { get; set; }
    public OthersSee Allowed { get; set; }
    /// <summary>The character's patron, by id; none for a monarch or a character in no allegiance.</summary>
    public uint? Patron { get; set; }
    /// <summary>The name its monarch gave its allegiance (kept on the monarch); none for an unnamed one.</summary>
    public string? AllegianceName { get; set; }
    public bool Deleted { get; set; }

    /// <summary>Where it stands in the world, when it is in it.</summary>
    public PhasePlace? Place { get; set; } = new(0xA9B4_0019, 84.0, 12.0, 50.0, 90.0);

    /// <summary>Where its client last said it stands, while the world has yet to apply that.</summary>
    public PhasePlace? Reported { get; set; }

    /// <summary>Its teleport stamp, which moves on each time the world puts it somewhere.</summary>
    public ushort? TeleportStamp { get; set; } = 1;

    /// <summary>Whether it is between places: in portal space, or on its way in at a login.</summary>
    public bool BetweenPlaces { get; set; }

    /// <summary>Whether the world draws it for nobody around it: cloaked, hidden, undrawn or made invisible.</summary>
    public bool Unseen { get; set; }

    /// <summary>What it holds, as the world draws it on it.</summary>
    public List<PhaseHeldItem> Held { get; set; } = [];

    /// <summary>Its motion as the world shows it.</summary>
    public PhaseMotion? Motion { get; set; } = PhaseMotion.Standing;

    /// <summary>How it looks.</summary>
    public Appearance? Look { get; set; } = FakeHost.Human;

    /// <summary>Whether it stands on walkable ground.</summary>
    public bool OnGround { get; set; } = true;

    /// <summary>Whether it is a player killer: the world half asks nothing of it, as a player killer phases as any player does.</summary>
    public bool PlayerKiller { get; set; }

    /// <summary>What the world shares of it with players of other worlds who examine it.</summary>
    public SharedDetails? Details { get; set; } = new SharedDetails(126, 1, 2, "the Bloodletter");
}

internal sealed class FakeHost : IWorldHost
{
    public readonly Dictionary<uint, FakeCharacter> Characters = new();
    public readonly List<Shown> Shown = [];

    /// <summary>The world half this host carries, for the lines its rooms let through.</summary>
    public NetworkWorld? World { get; set; }

    public FakeCharacter Add(uint id, string name)
    {
        var c = new FakeCharacter { Id = id, Name = name };
        Characters[id] = c;
        return c;
    }

    public List<Shown> To(uint character) => Shown.Where(s => s.To == character).ToList();

    public string? OnlineName(uint character) =>
        Characters.TryGetValue(character, out var c) && c.Online ? c.Name : null;

    public uint? OnlineByName(string name) =>
        Characters.Values.FirstOrDefault(c => c.Online && string.Equals(c.Name, name, StringComparison.OrdinalIgnoreCase))?.Id;

    public (uint Id, string Name)? FindCharacter(string name)
    {
        var c = Characters.Values.FirstOrDefault(c => string.Equals(c.Name, name, StringComparison.OrdinalIgnoreCase));
        return c is null ? null : (c.Id, c.Name);
    }

    public IReadOnlyList<uint> OnlineCharacters() => Characters.Values.Where(c => c.Online).Select(c => c.Id).ToList();

    public int OnlineCount() => Characters.Values.Count(c => c.Online);

    public bool WorldOpen() => true;

    public int? AgeSeconds(uint character) => Characters.TryGetValue(character, out var c) ? c.Age : null;

    public bool AppearsOffline(uint character) => Characters.TryGetValue(character, out var c) && c.AppearOffline;

    public bool IsGagged(uint character) => Characters.TryGetValue(character, out var c) && c.Gagged;

    public bool IsBanned(uint character) => Characters.TryGetValue(character, out var c) && c.Banned;

    public bool SquelchesLocal(uint listener, uint speaker) =>
        Characters.TryGetValue(listener, out var c) && c.SquelchedLocals.Contains(speaker);

    public string? AccountOf(uint character) => Characters.TryGetValue(character, out var c) ? c.Account : null;

    /// <summary>The tell squelches a character has of this world's characters, as a host takes them as it leaves.</summary>
    public LocalSquelches KeptSquelches(uint character)
    {
        var c = Characters[character];
        return new LocalSquelches(c.SquelchedLocals.ToHashSet(), c.SquelchedAccounts.ToHashSet(StringComparer.Ordinal), c.SquelchesEveryone);
    }

    public string? RoomRefusal(uint character, RoomSlot slot) =>
        Characters.TryGetValue(character, out var c) && c.Olthoi ? SayReasons.NotAllowed : null;

    public void ShowGagged(uint character) => Shown.Add(new(character, "gagged"));

    public string? AwayMessage(uint character) =>
        Characters.TryGetValue(character, out var c) && c.Away is not null
            ? string.IsNullOrWhiteSpace(c.Away) ? DefaultAwayText : c.Away
            : null;

    public string DefaultAwayText => "I am currently away from the keyboard.";

    public bool ListensToRoom(uint character, RoomSlot slot) =>
        Characters.TryGetValue(character, out var c) && c.ListensToRoom && (c.Rooms is null || c.Rooms.Contains(slot));

    public bool RoomOpen(RoomSlot slot) => true;

    public void ShowTell(uint character, string senderName, uint senderId, string text) =>
        Shown.Add(new(character, "tell", senderName, senderId, text));

    public void ShowEcho(uint character, string to, string text) => Shown.Add(new(character, "echo", to, 0, text));

    public void ShowNotAvailable(uint character) => Shown.Add(new(character, "not-available"));

    public void ShowFriendsFull(uint character) => Shown.Add(new(character, "friends-full"));

    public void ShowAway(uint character, string text) => Shown.Add(new(character, "away", "", 0, text));

    // As ACE answers a tell to a local character that squelches the sender.
    public void ShowSquelched(uint character, string to, string text)
    {
        Shown.Add(new(character, "echo", to, 0, text));
        Shown.Add(new(character, "squelched", to, 0, $"{to} has you squelched."));
    }

    public void ShowSystem(uint character, string text) => Shown.Add(new(character, "system", "", 0, text));

    public void ShowFriendRow(uint character, FriendRowKind kind, uint id, string name, bool online) =>
        Shown.Add(new(character, "friend", name, id, "", online, kind));

    public void ShowRoomLine(uint character, RoomSlot slot, string senderName, uint senderId, string text) =>
        Shown.Add(new(character, "room", senderName, senderId, text, Room: slot));

    // As a world's room handling takes a line: a gagged speaker is refused, every listener is shown
    // it, and the line goes on to the network half.
    public void SayInRoom(uint character, RoomSlot slot, string text)
    {
        if (IsGagged(character))
        {
            ShowGagged(character);
            return;
        }
        var name = OnlineName(character) ?? "";
        foreach (var listener in OnlineCharacters().Where(c => ListensToRoom(c, slot)))
            ShowRoomLine(listener, slot, name, character, text);
        World?.RoomSaid(character, RoomSlots.Channel(slot), text);
    }

    public void LocalTell(uint character, string name, string text) => Shown.Add(new(character, "local-tell", name, 0, text));

    public void LocalAddFriend(uint character, string name) => Shown.Add(new(character, "local-friend", name));

    // ---- the directory -------------------------------------------------------------------------

    public CharacterFacts? Facts(uint character) =>
        Characters.TryGetValue(character, out var c) && c.Online && !c.Deleted ? FactsOf(character) : null;

    /// <summary>A character's facts whether it is in the world or not, as a host has them for one just logged out.</summary>
    public CharacterFacts FactsOf(uint character)
    {
        var c = Characters[character];
        return new CharacterFacts(new Profile { Level = c.Level, Heritage = 1, Gender = 2, Title = "the Bloodletter" }, c.Values, c.Allowed,
            AllegianceOf(character));
    }

    /// <summary>The top of `character`'s chain of patrons.</summary>
    private uint MonarchOf(uint character)
    {
        var at = character;
        for (var i = 0; i < 100 && Characters.TryGetValue(at, out var c) && c.Patron is uint p; i++)
            at = p;
        return at;
    }

    /// <summary>A character's rank: one more than its highest-ranked vassal's, 1 with none.</summary>
    private uint RankOf(uint character) =>
        1 + Characters.Values.Where(v => v.Patron == character).Select(v => RankOf(v.Id)).DefaultIfEmpty(0u).Max();

    public AllegianceFacts? AllegianceOf(uint character)
    {
        if (!Characters.TryGetValue(character, out var c) || c.Deleted)
            return null;
        var monarch = MonarchOf(character);
        var members = Characters.Values.Count(x => !x.Deleted && MonarchOf(x.Id) == monarch);
        if (members < 2)
            return null;
        return new AllegianceFacts(monarch, c.Patron, Characters.GetValueOrDefault(monarch)?.AllegianceName, (uint)members,
            RankOf(character));
    }

    public IReadOnlyList<uint> Followers(uint character)
    {
        if (!Characters.TryGetValue(character, out var c))
            return [];
        return c.Patron is null
            ? Characters.Values.Where(x => x.Id != character && MonarchOf(x.Id) == character).Select(x => x.Id).ToList()
            : Characters.Values.Where(x => x.Patron == character).Select(x => x.Id).ToList();
    }

    public string? NameOf(uint character) =>
        Characters.TryGetValue(character, out var c) && !c.Deleted ? c.Name : null;

    // ---- phasing ---------------------------------------------------------------------------------

    /// <summary>A character's look: a setup, a motion table, its tables, a robe's colors and a head.</summary>
    public static readonly Appearance Human = new(0x0200_0001, 0x0900_0001, 0x2000_0001, 0x3400_0004, 0x0400_007E,
        [new PhaseSubpalette(0x0400_02BD, 0x18, 0x08)], [new PhaseTexture(16, 0x0500_0CAD, 0x0500_0CB2)],
        [new PhasePart(16, 0x0100_0E5C)], null);

    /// <summary>
    /// A world's own answers of what stands where, in place of the heights and lists below (an instrument on
    /// the game's files gives ACE's own); none by default.
    /// </summary>
    public WorldGround? Real { get; set; }

    /// <summary>The height of the ground, by the outdoor cell and the place in its block; null where the world cannot say.</summary>
    public Func<uint, double, double, double?> Ground { get; set; } = (_, _, _) => 60.0;

    /// <summary>How steep what a body stands on is, by the outdoor cell, the place and the height: the upward part of its normal.</summary>
    public Func<uint, double, double, double, double?> GroundNormal { get; set; } = (_, _, _, _) => 1.0;

    /// <summary>The indoor cells this world has, and those of them seen from outside (a building's).</summary>
    public readonly HashSet<uint> Indoors = [];

    public readonly HashSet<uint> SeenOutside = [];

    /// <summary>The cells each dungeon cell sees beside itself.</summary>
    public readonly Dictionary<uint, HashSet<uint>> Sees = new();

    /// <summary>Buildings outdoors, their rooms at every height: a block's cell, and the corners of the place within its block they stand on.</summary>
    public readonly List<(ushort Block, double X0, double Y0, double X1, double Y1)> Buildings = [];

    /// <summary>Buildings' rooms outdoors, from their floor to their ceiling: what a place is inside of at a height.</summary>
    public readonly List<(ushort Block, double X0, double Y0, double X1, double Y1, double Floor, double Ceiling)> Rooms = [];

    /// <summary>Things to stand on above the ground (a roof, a bridge): where they are in their block, and their height.</summary>
    public readonly List<(ushort Block, double X0, double Y0, double X1, double Y1, double Z)> Surfaces = [];

    /// <summary>The heights the world was asked to look down from for something to stand on.</summary>
    public readonly List<double> Drops = [];

    /// <summary>The blocks this world has loaded; every one when null.</summary>
    public HashSet<ushort>? Loaded { get; set; }

    /// <summary>The blocks phasing asked what stands in though this world does not have them loaded: a real one would load them.</summary>
    public readonly HashSet<ushort> AskedUnloaded = [];

    /// <summary>The cell that holds a point in an indoor cell this world has; the cell itself when a check does not say.</summary>
    public Func<PhasePlace, uint?> Holds { get; set; } = at => at.Cell;

    /// <summary>The files this world lacks, and the commands its motion tables lack.</summary>
    public readonly HashSet<uint> Lacks = [];

    public readonly HashSet<uint> MotionsLacked = [];

    /// <summary>The game messages sent, each with its player, opcode and body.</summary>
    public readonly List<(uint To, uint Opcode, byte[] Body)> Game = [];

    /// <summary>The members of the host, by name, that fail when phasing calls them.</summary>
    public readonly HashSet<string> Broken = [];

    private void Breaks([System.Runtime.CompilerServices.CallerMemberName] string member = "")
    {
        if (Broken.Contains(member))
            throw new InvalidOperationException($"{member} is broken");
    }

    public PhasePlace? PlaceOf(uint character) =>
        Characters.TryGetValue(character, out var c) && c.Online ? c.Place : null;

    public PhasePlace? ReportedPlaceOf(uint character) =>
        Characters.TryGetValue(character, out var c) && c.Online ? c.Reported : null;

    public bool BetweenPlaces(uint character) => !Characters.TryGetValue(character, out var c) || !c.Online || c.BetweenPlaces;

    public bool Unseen(uint character) => !Characters.TryGetValue(character, out var c) || !c.Online || c.Unseen;

    public ushort? TeleportStampOf(uint character) =>
        Characters.TryGetValue(character, out var c) && c.Online ? c.TeleportStamp : null;

    public IReadOnlyList<PhaseHeldItem>? HeldOf(uint character) =>
        Characters.TryGetValue(character, out var c) && c.Online ? c.Held.ToList() : null;

    /// <summary>As a world keeps it: which items, and where; not how they look.</summary>
    public string? HeldKeyOf(uint character) =>
        Characters.TryGetValue(character, out var c) && c.Online ? string.Join(",", c.Held.Select(i => $"{i.Setup:x}:{i.Location}")) : null;

    public bool SeesOutdoors(uint cell) => PhaseWire.IsOutdoors(cell) || SeenOutside.Contains(cell);

    public IReadOnlyCollection<uint> VisibleCells(uint cell) => Sees.TryGetValue(cell, out var s) ? s : [];

    public PhaseMotion? MotionOf(uint character) => Characters.TryGetValue(character, out var c) ? c.Motion : null;

    public bool OnGround(uint character) => !Characters.TryGetValue(character, out var c) || c.OnGround;

    public SharedDetails? DetailsOf(uint character) => Characters.TryGetValue(character, out var c) && c.Online ? c.Details : null;

    /// <summary>The heritage groups this world's files name, by number.</summary>
    public readonly Dictionary<uint, string> Heritages = new() { [1] = "Aluvian" };

    public string? HeritageName(uint heritage)
    {
        Breaks();
        return Heritages.TryGetValue(heritage, out var n) ? n : null;
    }

    public Appearance? LookOf(uint character)
    {
        Breaks();
        return Characters.TryGetValue(character, out var c) && c.Online ? c.Look : null;
    }

    /// <summary>Which way up the land faces where a body stands on it: level unless a check says.</summary>
    public Func<uint, double, double, double, (double X, double Y, double Z)?> Slope { get; set; } = (_, _, _, _) => null;

    public bool BlockHeld(ushort block) => Loaded?.Contains(block) != false;

    /// <summary>The block of `cell`, noted when this world does not have it loaded.</summary>
    private ushort Asked(uint cell)
    {
        var block = (ushort)(cell >> 16);
        if (!BlockHeld(block))
            AskedUnloaded.Add(block);
        return block;
    }

    public LandPoint? LandAt(uint cell, double x, double y)
    {
        Asked(cell);
        if (Real is { } real)
            return real.Land(cell, x, y);
        return Ground(cell, x, y) is double z ? new LandPoint(z, Slope(cell, x, y, z) ?? (0, 0, GroundNormal(cell, x, y, z) ?? 1)) : null;
    }

    public UnderPoint? UnderAt(PhasePlace at, double lowest)
    {
        var block = Asked(at.Cell);
        Drops.Add(at.Z);
        if (Real is { } real)
            return real.Under(at, lowest);
        double? z = Surfaces.Where(b => b.Block == block && at.X >= b.X0 && at.X <= b.X1 && at.Y >= b.Y0 && at.Y <= b.Y1 && b.Z >= lowest && b.Z <= at.Z + 0.5)
            .OrderBy(b => Math.Abs(b.Z - at.Z)).Select(b => (double?)b.Z).FirstOrDefault();
        return new UnderPoint(z, z is double on ? GroundNormal(at.Cell, at.X, at.Y, on) ?? 1 : 0);
    }

    public uint? RoomOf(PhasePlace at)
    {
        Asked(at.Cell);
        if (Real is { } real)
            return real.Room(at);
        return Indoors.Contains(at.Cell) ? Holds(at) : null;
    }

    /// <summary>The cells the game fences for a house in this world.</summary>
    public readonly HashSet<uint> Fenced = [];

    public bool Restricted(uint cell)
    {
        Asked(cell);
        if (Real is { } real)
            return real.Restricted(cell);
        return Fenced.Contains(cell);
    }

    public bool InRoom(PhasePlace at)
    {
        var block = Asked(at.Cell);
        if (Real is { } real)
            return real.InRoom(at);
        return Buildings.Any(b => b.Block == block && at.X >= b.X0 && at.X <= b.X1 && at.Y >= b.Y0 && at.Y <= b.Y1)
            || Rooms.Any(b => b.Block == block && at.X >= b.X0 && at.X <= b.X1 && at.Y >= b.Y0 && at.Y <= b.Y1 && at.Z >= b.Floor && at.Z < b.Ceiling);
    }

    /// <summary>The parts of each setup, as this world's files say them: none of one a check does not name, and null for one they cannot say.</summary>
    public readonly Dictionary<uint, List<SetupPart>?> Setups = new();

    /// <summary>How far each model reaches; nothing for one a check does not name.</summary>
    public readonly Dictionary<uint, double> Reaches = new();

    public IReadOnlyList<SetupPart>? SetupParts(uint setup) => Setups.TryGetValue(setup, out var parts) ? parts : [];

    public double ModelReach(uint model) => Reaches.GetValueOrDefault(model);

    public bool HasFile(uint id)
    {
        Breaks();
        return !Lacks.Contains(id);
    }

    public bool MotionTableHas(uint table, uint command) => !MotionsLacked.Contains(command);

    /// <summary>How fast the motion tables carry and turn a body, by the table and the stance; null: the tables cannot be read.</summary>
    public Func<uint, uint, Strides?> Goes { get; set; } = (_, _) => null;

    public Strides? StridesOf(uint table, uint stance) => Goes(table, stance);

    public void SendGameMessage(uint character, uint opcode, byte[] body)
    {
        Breaks();
        Game.Add((character, opcode, body));
    }

    /// <summary>The game events sent, each with its player, event type and body.</summary>
    public readonly List<(uint To, uint Event, byte[] Body)> Events = [];

    public void SendGameEvent(uint character, uint eventType, byte[] body) => Events.Add((character, eventType, body));

    public void ShowLocalLine(uint character, PhaseSpeech how, string senderName, uint senderId, string text) =>
        Shown.Add(new(character, how switch
        {
            PhaseSpeech.Say => "hear-speech",
            PhaseSpeech.Emote => "hear-emote",
            _ => "hear-soul-emote",
        }, senderName, senderId, text));

    /// <summary>The game messages `character` was sent, from the `from`th on, with their opcodes.</summary>
    public List<(uint Opcode, byte[] Body)> GameTo(uint character, int from = 0) =>
        Game.Skip(from).Where(g => g.To == character).Select(g => (g.Opcode, g.Body)).ToList();
}

/// <summary>A link in memory: what the world sends is kept, what the test hands it is received.</summary>
internal sealed class MemoryLink : ILink
{
    private readonly Queue<LinkEvent> events = new();
    public readonly List<(long Epoch, string Frame)> Sent = [];

    public void Up(long epoch) => events.Enqueue(new LinkEvent(LinkEventKind.Up, epoch, "", 0));

    public void Down(long epoch) => events.Enqueue(new LinkEvent(LinkEventKind.Down, epoch, "", 0));

    public void Frame(long epoch, WireMessage m) => events.Enqueue(new LinkEvent(LinkEventKind.Frame, epoch, Wire.Write(m), 0));

    public void FrameText(long epoch, string text) => events.Enqueue(new LinkEvent(LinkEventKind.Frame, epoch, text, 0));

    public bool TryTake(out LinkEvent e) => events.TryDequeue(out e);

    public void Send(long epoch, string frame) => Sent.Add((epoch, frame));

    /// <summary>How much of what was sent the hub has yet to take, as the test has it.</summary>
    public long Unsent { get; set; }

    /// <summary>
    /// The link messages sent, one for each frame, so that a count of <see cref="Sent"/> marks a place
    /// in it: a frame of another family (the directory's, the reach answers) is an <see cref="OtherFrame"/>.
    /// </summary>
    public List<WireMessage> SentMessages() =>
        Sent.Select(s => Wire.Read(s.Frame) is { Status: ReadStatus.Ok } r ? r.Message! : new OtherFrame(s.Frame)).ToList();

    /// <summary>The phase messages sent from the frame `from` on.</summary>
    public List<PhaseMessage> SentPhase(int from = 0) =>
        Sent.Skip(from).Select(s => PhaseWire.Read(s.Frame)).Where(r => r.Status == ReadStatus.Ok).Select(r => r.Message!).ToList();

    /// <summary>The directory's messages sent from the frame `from` on.</summary>
    public List<DirectoryMessage> SentListings(int from = 0) =>
        Sent.Skip(from).Select(s => DirectoryWire.Read(s.Frame)).Where(r => r.Status == ReadStatus.Ok).Select(r => r.Message!).ToList();
}

/// <summary>A frame the link carried that is not one of the link messages: the directory's, or a reach answer.</summary>
internal sealed record OtherFrame(string Frame) : WireMessage
{
    public override string Type => "(another family)";
}

/// <summary>One world under test: its host, its world half, its link and everything it logged.</summary>
internal sealed class TestWorld
{
    public required string Slug { get; init; }
    public required FakeHost Host { get; init; }
    public required NetworkWorld World { get; init; }
    public required ILink Link { get; set; }
    public required List<string> Logs { get; init; }
    public string? Saved;

    public void Pump() => World.Pump(Link);

    /// <summary>
    /// A world carrying the Global room in `room` until a hub says otherwise (`named`: its settings
    /// name it), whose own rooms `mirrored` a hub last said it mirrors into Discord. The sequence numbers
    /// of the objects it creates start at 0, so that checks can read them, unless `randomStamps`.
    /// </summary>
    public static TestWorld Make(string slug, ILink? link, Func<double> clock, RoomSlot? room = RoomSlot.Roleplay,
        List<string>? sharedLog = null, NetworkStore? store = null, uint minAge = 0,
        IReadOnlyList<RoomSlot>? mirrored = null, bool named = false, PhaseConfig? phasing = null, long unixStart = 1_790_000_000,
        bool randomStamps = false)
    {
        var host = new FakeHost();
        var logs = new List<string>();
        TestWorld? tw = null;
        store ??= new NetworkStore();
        if (mirrored is { Count: > 0 })
            store.Rooms = new KeptRooms(store.Rooms?.Global, mirrored.Select(RoomSlots.Room).ToList());
        var world = new NetworkWorld(
            new WorldConfig
            {
                Slug = slug, GlobalRoom = room, GlobalRoomNamed = named, Software = "Dereth.Network harness",
                MinCharacterAgeSeconds = minAge, Phasing = phasing ?? PhaseConfig.Off,
            },
            store, host,
            (l, m) =>
            {
                lock (logs)
                    logs.Add($"{l}: {m}");
                if (sharedLog is not null)
                    lock (sharedLog)
                        sharedLog.Add($"[{slug}] {l}: {m}");
            },
            clock, unixStart, s => { if (tw is not null) tw.Saved = s.ToJson(); });
        host.World = world;
        if (!randomStamps)
            world.StampStart = _ => 0;
        tw = new TestWorld { Slug = slug, Host = host, World = world, Link = link ?? new MemoryLink(), Logs = logs };
        return tw;
    }
}
