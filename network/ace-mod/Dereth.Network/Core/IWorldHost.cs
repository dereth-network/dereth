// What the network's world half needs of the world it runs in: who is here, what they are, where
// they stand, and how to show them something. The ACE side implements it over ACE's players and sessions; a test
// implements it over a list. Every call is made on the world thread.

namespace Dereth.Network;

/// <summary>A friends-list row's kind, as the client reads it.</summary>
public enum FriendRowKind : uint
{
    Added = 0x1,
    Removed = 0x2,
    Status = 0x4,
}

public interface IWorldHost : IPhaseHost
{
    /// <summary>The name of a character online now, or null.</summary>
    string? OnlineName(uint character);

    /// <summary>The character online under `name` (matched without regard to case), or null.</summary>
    uint? OnlineByName(string name);

    /// <summary>A character of this world by name, online or not: its id and name, or null.</summary>
    (uint Id, string Name)? FindCharacter(string name);

    /// <summary>Every character online now.</summary>
    IReadOnlyList<uint> OnlineCharacters();

    int OnlineCount();

    /// <summary>Whether the world is open to ordinary logins.</summary>
    bool WorldOpen();

    /// <summary>Seconds the character has played, in the world or not, if the world knows.</summary>
    int? AgeSeconds(uint character);

    /// <summary>Whether the character chose to appear offline.</summary>
    bool AppearsOffline(uint character);

    /// <summary>Whether the character is gagged (may not chat), in the world or not.</summary>
    bool IsGagged(uint character) => false;

    /// <summary>Whether the character's account is banned now, the character in the world or not.</summary>
    bool IsBanned(uint character) => false;

    /// <summary>Whether `listener`, in the world, squelches `speaker`, a character of this world in the world or not, in every room.</summary>
    bool SquelchesLocal(uint listener, uint speaker) => false;

    /// <summary>Whether `listener`, in the world, squelches tells from `speaker`, a character of this world in the world or not.</summary>
    bool SquelchesLocalTells(uint listener, uint speaker) => SquelchesLocal(listener, speaker);

    /// <summary>The name of the account a character of this world belongs to, in the world or not; null when the world cannot tell.</summary>
    string? AccountOf(uint character) => null;

    /// <summary>
    /// Why the world's own rules for the room in `slot` keep the character, in the world or not, from
    /// saying a line there, as a say's refusal names it (<see cref="SayReasons"/>); null when none does.
    /// </summary>
    string? RoomRefusal(uint character, RoomSlot slot) => null;

    /// <summary>What the world shows a gagged character that tries to talk.</summary>
    void ShowGagged(uint character) =>
        ShowSystem(character, "You are unable to talk locally, globally, or send tells because you have been gagged.");

    /// <summary>The character's away text when it is away (the default text if it set none), else null.</summary>
    string? AwayMessage(uint character);

    /// <summary>The away text a character that set none shows.</summary>
    string DefaultAwayText { get; }

    /// <summary>Whether the character listens to the room in `slot` (and may hear it at all).</summary>
    bool ListensToRoom(uint character, RoomSlot slot);

    /// <summary>Whether the world has the room in `slot` open.</summary>
    bool RoomOpen(RoomSlot slot);

    /// <summary>A tell to the character from `senderName` under `senderId`.</summary>
    void ShowTell(uint character, string senderName, uint senderId, string text);

    /// <summary>The outgoing-tell echo: `You tell {to}, "{text}"`.</summary>
    void ShowEcho(uint character, string to, string text);

    /// <summary>`Character not available`.</summary>
    void ShowNotAvailable(uint character);

    /// <summary>The away message a tell's recipient gave.</summary>
    void ShowAway(uint character, string text);

    /// <summary>What the world shows a sender whom a local character squelches.</summary>
    void ShowSquelched(uint character, string to, string text);

    /// <summary>A line of the server's own text.</summary>
    void ShowSystem(uint character, string text);

    /// <summary>What the world shows a character whose friends list is full.</summary>
    void ShowFriendsFull(uint character) => ShowSystem(character, "Your friends list is full.");

    /// <summary>One friends-list row.</summary>
    void ShowFriendRow(uint character, FriendRowKind kind, uint id, string name, bool online);

    /// <summary>A room line in the room in `slot`.</summary>
    void ShowRoomLine(uint character, RoomSlot slot, string senderName, uint senderId, string text);

    /// <summary>
    /// A line the character says in the room in `slot`, taken exactly as the client's own line there:
    /// shown to the room's local listeners under the room's rules, then handed to
    /// <see cref="NetworkWorld.RoomSaid"/> as any line the world let through.
    /// </summary>
    void SayInRoom(uint character, RoomSlot slot, string text);

    /// <summary>A tell to the local character `name`, answered as the world answers any local tell.</summary>
    void LocalTell(uint character, string name, string text);

    /// <summary>Adds the local character `name` to the character's own friends list, as the world does.</summary>
    void LocalAddFriend(uint character, string name);

    // ---- the directory -------------------------------------------------------------------------

    /// <summary>
    /// What the directory's profile of a character in the world is made from, as the world keeps
    /// it; null for a character it has none for. A world that keeps no profiles lists nobody.
    /// </summary>
    CharacterFacts? Facts(uint character) => null;

    /// <summary>A character's allegiance, in the world or not, as far as the world has it loaded; null for none.</summary>
    AllegianceFacts? AllegianceOf(uint character) => null;

    /// <summary>
    /// The characters whose patron is `character`, or, when it is a monarch, every other member of
    /// its allegiance, as far as the world has the allegiance loaded.
    /// </summary>
    IReadOnlyList<uint> Followers(uint character) => [];

    /// <summary>The name of a character of this world, in the world or not; null for one that does not exist or is being deleted.</summary>
    string? NameOf(uint character) => OnlineName(character);
}

/// <summary>
/// What phasing needs of the world beside the rest: where its characters stand and how they look and
/// move, what stands where, what its files hold, and how to send a client a game message. Apart, so
/// that a world that cannot give all of it (<see cref="PhaseConfig.Lacks"/>) keeps phasing off and
/// nothing else.
/// </summary>
public interface IPhaseHost
{
    /// <summary>
    /// Where the world has a character: where it stands, or, between places
    /// (<see cref="BetweenPlaces"/>), where it is being put; null while it is in no cell.
    /// </summary>
    PhasePlace? PlaceOf(uint character) => null;

    /// <summary>
    /// Where a character's client last said it stands, and which way it faces, when the world has
    /// not yet applied it to the character; null when it has, or the world cannot say. A world that
    /// applies a client's place a moment after it is reported (in its next physics step, say) answers
    /// this in between, so that what is published is the place of the client's own change.
    /// </summary>
    PhasePlace? ReportedPlaceOf(uint character) => null;

    /// <summary>Whether a character is between places: in portal space, or on its way in at a login. The players around it see nothing of it.</summary>
    bool BetweenPlaces(uint character) => false;

    /// <summary>
    /// Whether the world draws a character for none of the players around it: cloaked, hidden, undrawn or
    /// made invisible. One hidden only while it is between places is not.
    /// </summary>
    bool Unseen(uint character) => false;

    /// <summary>
    /// A character's teleport stamp, which moves on each time the world puts it somewhere rather
    /// than moving it there (a portal, a recall, a teleport); null where the world cannot say.
    /// </summary>
    ushort? TeleportStampOf(uint character) => null;

    /// <summary>
    /// Whether a cell sees outdoors: an outdoor cell, or an indoor one seen from outside (a
    /// building's); a dungeon's does not.
    /// </summary>
    bool SeesOutdoors(uint cell) => PhaseWire.IsOutdoors(cell);

    /// <summary>The other cells a cell that sees nothing outdoors (a dungeon's) sees.</summary>
    IReadOnlyCollection<uint> VisibleCells(uint cell) => [];

    /// <summary>
    /// A character's motion as the world keeps it: its stance and its commands, in the final client's
    /// numbers. The motions the world shows the players around it, as <see cref="NetworkWorld.MotionShown"/>
    /// hands them, come first; this is for a character the world has shown none of yet.
    /// </summary>
    PhaseMotion? MotionOf(uint character) => null;

    /// <summary>
    /// Whether the world itself has a character on the ground. Its client's word decides whether it is
    /// (<see cref="NetworkWorld.Reported"/>); this is asked only to end a jump its client says nothing more of.
    /// </summary>
    bool OnGround(uint character) => true;

    /// <summary>
    /// What the world shares of a character in the world with the players who examine its phantom
    /// on another world: its level, heritage group, gender, title and face; null when it can say
    /// nothing now.
    /// </summary>
    SharedDetails? DetailsOf(uint character) => null;

    /// <summary>This world's name for the heritage group `heritage`, as its files name a character's; null when they name none.</summary>
    string? HeritageName(uint heritage) => null;

    /// <summary>How a character in the world looks; null when the world cannot say now.</summary>
    Appearance? LookOf(uint character) => null;

    /// <summary>
    /// What a character in the world holds, as the world draws it on the character: each item's
    /// holding place, placement frame, setup, palette and changes, scale, translucency and name; null
    /// when the world cannot say now.
    /// </summary>
    IReadOnlyList<PhaseHeldItem>? HeldOf(uint character) => null;

    /// <summary>
    /// A cheap token of what a character holds (which items, where), that changes when it wields or
    /// puts away anything, so that what it holds is read again at once; null when the world has none.
    /// </summary>
    string? HeldKeyOf(uint character) => null;

    /// <summary>
    /// Whether the world has the block `block` loaded. Phasing asks what stands where, below, only of a
    /// block it has: none of the answers may load one.
    /// </summary>
    bool BlockHeld(ushort block) => false;

    /// <summary>
    /// This world's land at `x`, `y` in the block of the outdoor cell `cell`, as high as a body stands on
    /// it: in water, as deep as it wades there; null where the world cannot say.
    /// </summary>
    LandPoint? LandAt(uint cell, double x, double y) => null;

    /// <summary>
    /// What this world has for a body at the outdoor place `at` to stand on beside its land (a roof, a
    /// bridge, a rock): of what a player's body would stand on between half a meter over its own height
    /// and `lowest`, the nearest to its own height; null where the world cannot look.
    /// </summary>
    UnderPoint? UnderAt(PhasePlace at, double lowest) => null;

    /// <summary>
    /// The cell of this world that holds the point `at`, in its indoor cell: that cell, or one it sees;
    /// or an outdoor cell of the same block, when the point is past a door of one seen from outside; null
    /// when the world has no such cell, or none of those holds it.
    /// </summary>
    uint? RoomOf(PhasePlace at) => null;

    /// <summary>Whether the point `at`, in an outdoor cell, is inside a room of one of this world's buildings.</summary>
    bool InRoom(PhasePlace at) => false;

    /// <summary>
    /// Whether the game fences the cell `cell` for a house (a house's rooms, the yard of a larger one): it
    /// keeps out of it every player the house does not admit. Phasing keeps such a cell out, as it does a
    /// block its operator keeps out. Asked only of a cell in a block the world has loaded; one the world
    /// cannot say of is taken to be fenced.
    /// </summary>
    bool Restricted(uint cell) => false;

    /// <summary>Whether this world's files have the file `id` (a setup, a motion table, a palette ...).</summary>
    bool HasFile(uint id) => true;

    /// <summary>Whether this world's motion table `table` has `command`, a stance or a motion.</summary>
    bool MotionTableHas(uint table, uint command) => true;

    /// <summary>How fast the motions of the motion table `table` carry and turn a body in `stance`; null when the table cannot be read.</summary>
    Strides? StridesOf(uint table, uint stance) => null;

    /// <summary>
    /// The parts of the setup `setup`, each with how far its origin lies from the setup's own as the
    /// setup rests; null when the world cannot read it.
    /// </summary>
    IReadOnlyList<SetupPart>? SetupParts(uint setup) => null;

    /// <summary>How far the model `model` reaches from its origin, in meters; 0 for one the world cannot read, which a client draws nothing of.</summary>
    double ModelReach(uint model) => 0;

    /// <summary>Sends a character's client one game message: its opcode, and its body after it.</summary>
    void SendGameMessage(uint character, uint opcode, byte[] body)
    {
    }

    /// <summary>Sends a character's client one game event: its type, and its body after the event's header.</summary>
    void SendGameEvent(uint character, uint eventType, byte[] body)
    {
    }

    /// <summary>
    /// A local line to a character from a character of another world, under its name and stand-in
    /// id: said aloud, a text emote or a soul emote, as the world shows its own players' local lines.
    /// </summary>
    void ShowLocalLine(uint character, PhaseSpeech how, string senderName, uint senderId, string text)
    {
    }
}

/// <summary>A world's land at a spot: the height a body stands at there, and the normal of the ground.</summary>
public readonly record struct LandPoint(double Z, (double X, double Y, double Z) Normal);

/// <summary>What a world has under a place.</summary>
/// <param name="Z">The height a body comes to stand at; null when there is nothing.</param>
/// <param name="NormalZ">The upward part of the normal of what it stands on: 1 for something level.</param>
public readonly record struct UnderPoint(double? Z, double NormalZ);

/// <summary>
/// How fast the motions of a motion table carry a body in one stance at speed 1, in meters a second, and
/// turn it, in radians a second. Each stance has its own: a walk is half as fast in a fight as at peace.
/// </summary>
/// <param name="Walk">Walking ahead.</param>
/// <param name="Run">Running.</param>
/// <param name="Aside">Stepping aside and nothing else.</param>
/// <param name="AsideToo">Stepping aside while it goes ahead or back, which is added to that.</param>
/// <param name="Turn">Turning.</param>
public readonly record struct Strides(double Walk, double Run, double Aside, double AsideToo, double Turn)
{
    /// <summary>A human's at peace: a body's whose motion table this world cannot read.</summary>
    public static readonly Strides Human = new(2.6, 4.0, 1.2, 1.25, 1.5);

    /// <summary>Those of a body drawn `scale` times the size, which its motions carry as many times as far.</summary>
    public Strides Of(double scale) => this with { Walk = Walk * scale, Run = Run * scale, Aside = Aside * scale, AsideToo = AsideToo * scale };
}

/// <summary>What a world shares of a character: its level, heritage group, gender, title and face, each where it has one.</summary>
public readonly record struct SharedDetails(uint? Level, uint? Heritage, uint? Gender, string? Title, SharedFace Face = default);

/// <summary>
/// A character's face as a world keeps it: the textures of its eyes, nose and mouth and the
/// palettes of its eyes, hair and skin, each where it has one.
/// </summary>
public readonly record struct SharedFace(uint? EyesTexture, uint? NoseTexture, uint? MouthTexture, uint? EyesPalette, uint? HairPalette,
    uint? SkinPalette);

/// <summary>
/// What the directory's profile of a character is made from, as its world keeps it: the profile of
/// its own, without its allegiance and without the six fields its options govern; those six fields'
/// values and its "Allow others to see your ..." options for them; and its allegiance.
/// </summary>
public sealed record CharacterFacts(Profile Own, Seeable Values, OthersSee Allowed, AllegianceFacts? Allegiance);

/// <summary>
/// A character's allegiance as its world keeps it: its monarch's and its patron's character ids, the
/// name its monarch gave it (null when it gave none, never a name made up in its place), how many
/// characters it holds, and the character's rank in it.
/// </summary>
public readonly record struct AllegianceFacts(uint Monarch, uint? Patron, string? Name, uint Members, uint Rank);
