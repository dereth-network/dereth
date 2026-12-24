// The network's world half, hosted in ACE: who is online, what they are, where they stand, and how
// to show them something, through ACE's own players, sessions, messages, landblocks and files.
// Every call is on the world thread. Beside it, the game messages the mod writes itself.

using ACE.DatLoader;
using ACE.Entity;
using ACE.Entity.Enum;
using ACE.Entity.Enum.Properties;
using ACE.Server.Entity;
using ACE.Server.Managers;
using ACE.Server.Network;
using ACE.Server.Network.GameEvent;
using ACE.Server.Network.GameEvent.Events;
using ACE.Server.Network.GameMessages;
using ACE.Server.Network.GameMessages.Messages;
using ACE.Server.WorldObjects;

namespace Dereth.Network;

internal sealed class AceHost : IWorldHost
{
    private static Player? P(uint character) => PlayerManager.GetOnlinePlayer(character);

    private static Session? S(uint character) => P(character)?.Session;

    public string? OnlineName(uint character) => P(character)?.Name;

    public uint? OnlineByName(string name) => PlayerManager.GetOnlinePlayer(name)?.Guid.Full;

    public (uint Id, string Name)? FindCharacter(string name)
    {
        var p = PlayerManager.FindByName(name);
        return p is null ? null : (p.Guid.Full, p.Name);
    }

    public IReadOnlyList<uint> OnlineCharacters() => PlayerManager.GetAllOnline().Select(p => p.Guid.Full).ToList();

    public int OnlineCount() => PlayerManager.GetOnlineCount();

    public bool WorldOpen() => WorldManager.WorldStatus == WorldManager.WorldStatusState.Open;

    /// <summary>A character of this world, in the world or not; null for one ACE does not have.</summary>
    private static IPlayer? Anyone(uint character) => PlayerManager.FindByGuid(character);

    public int? AgeSeconds(uint character) => P(character)?.Age ?? Anyone(character)?.GetProperty(PropertyInt.Age);

    public bool AppearsOffline(uint character) => P(character)?.GetAppearOffline() ?? false;

    public bool IsGagged(uint character) => P(character)?.IsGagged ?? Anyone(character)?.GetProperty(PropertyBool.IsGagged) ?? false;

    /// <summary>As ACE refuses a login: the account's ban not yet over.</summary>
    public bool IsBanned(uint character) =>
        Anyone(character)?.Account is { BanExpireTime: DateTime until } && DateTime.UtcNow < until;

    /// <summary>
    /// ACE's own rules for a line in a room every player may use, as its room handling applies them
    /// to a line the character says itself, in the world or not: an Olthoi player may not speak
    /// there; a room ACE only echoes back to its speaker carries no line; and the account's age, the
    /// character's time played and its level that ACE's settings ask for.
    /// </summary>
    public string? RoomRefusal(uint character, RoomSlot slot)
    {
        if (((IPlayer?)P(character) ?? Anyone(character)) is not { } p)
            return SayReasons.NoCharacter;
        if (p.Heritage is int h && (h == (int)HeritageGroup.Olthoi || h == (int)HeritageGroup.OlthoiAcid))
            return SayReasons.NotAllowed;
        if (PropertyManager.GetBool("chat_echo_only").Item)
            return SayReasons.RoomOff;
        var accountAge = p.Account is { } account ? DateTime.UtcNow - account.CreateTime : TimeSpan.Zero;
        if (PropertyManager.GetBool("chat_requires_account_15days").Item
            && !(p.GetProperty(PropertyBool.Account15Days) ?? false) && accountAge.TotalDays < 15)
            return SayReasons.TooNew;
        var accountSeconds = PropertyManager.GetLong("chat_requires_account_time_seconds").Item;
        if (accountSeconds > 0 && accountAge.TotalSeconds < accountSeconds)
            return SayReasons.TooNew;
        var played = PropertyManager.GetLong("chat_requires_player_age").Item;
        if (played > 0 && (AgeSeconds(character) ?? 0) < played)
            return SayReasons.TooNew;
        var level = PropertyManager.GetLong("chat_requires_player_level").Item;
        if (level > 0 && (p.Level ?? 0) < level)
            return SayReasons.NotAllowed;
        return null;
    }

    /// <summary>
    /// As ACE's own room handling asks of a local line's listener: a squelch of the speaker's account
    /// or character in every room, or of everyone; for a speaker in the world, ACE's own check.
    /// </summary>
    public bool SquelchesLocal(uint listener, uint speaker) => SquelchesLocalIn(listener, speaker, ChatMessageType.AllChannels);

    public bool SquelchesLocalTells(uint listener, uint speaker) => SquelchesLocalIn(listener, speaker, ChatMessageType.Tell);

    public string? AccountOf(uint character) => Anyone(character)?.Account?.AccountName;

    /// <summary>
    /// Whether `listener`, in the world, squelches `speaker`, in the world or not, for `type`: as
    /// ACE asks of a speaker in the world, and otherwise by its account, the character itself, or
    /// everyone.
    /// </summary>
    private static bool SquelchesLocalIn(uint listener, uint speaker, ChatMessageType type)
    {
        if (P(listener)?.SquelchManager.Squelches is not { } squelches)
            return false;
        if (P(speaker) is { } online)
            return squelches.Contains(online, type);
        var mask = type.ToMask();
        if (Anyone(speaker)?.Account?.AccountName is { } account && squelches.Accounts.ContainsKey(account))
            return true;
        if (squelches.Characters.TryGetValue(speaker, out var info) && info.Filters.Count > 0 && info.Filters[0].HasFlag(mask))
            return true;
        return squelches.Globals.Filters.Count > 0 && squelches.Globals.Filters[0].HasFlag(mask);
    }

    public void ShowGagged(uint character) => P(character)?.SendGagError();

    public string? AwayMessage(uint character)
    {
        var p = P(character);
        if (p is null || !p.IsAfk)
            return null;
        return string.IsNullOrWhiteSpace(p.AfkMessage) ? Player.DefaultAFKMessage : p.AfkMessage;
    }

    public string DefaultAwayText => Player.DefaultAFKMessage;

    private static CharacterOption ListenOption(RoomSlot slot) => slot switch
    {
        RoomSlot.General => CharacterOption.ListenToGeneralChat,
        RoomSlot.Trade => CharacterOption.ListenToTradeChat,
        RoomSlot.Lfg => CharacterOption.ListenToLFGChat,
        _ => CharacterOption.ListenToRoleplayChat,
    };

    private static ChatType ChatTypeOf(RoomSlot slot) => slot switch
    {
        RoomSlot.General => ChatType.General,
        RoomSlot.Trade => ChatType.Trade,
        RoomSlot.Lfg => ChatType.LFG,
        _ => ChatType.Roleplay,
    };

    public bool ListensToRoom(uint character, RoomSlot slot)
    {
        var p = P(character);
        return p is not null && !p.IsOlthoiPlayer && p.GetCharacterOption(ListenOption(slot));
    }

    public bool RoomOpen(RoomSlot slot)
    {
        var disabled = slot switch
        {
            RoomSlot.General => "chat_disable_general",
            RoomSlot.Trade => "chat_disable_trade",
            RoomSlot.Lfg => "chat_disable_lfg",
            _ => "chat_disable_roleplay",
        };
        return PropertyManager.GetBool("use_turbine_chat").Item && !PropertyManager.GetBool(disabled).Item;
    }

    public void ShowTell(uint character, string senderName, uint senderId, string text)
    {
        var s = S(character);
        s?.Network.EnqueueSend(new GameEventTell(s, text, senderName, senderId, character, ChatMessageType.Tell));
    }

    public void ShowEcho(uint character, string to, string text) =>
        S(character)?.Network.EnqueueSend(new GameMessageSystemChat($"You tell {to}, \"{text}\"", ChatMessageType.OutgoingTell));

    public void ShowNotAvailable(uint character)
    {
        var s = S(character);
        s?.Network.EnqueueSend(new GameEventWeenieError(s, WeenieError.CharacterNotAvailable));
    }

    /// <summary>The error the retail client gives for a full friends list.</summary>
    public void ShowFriendsFull(uint character)
    {
        var s = S(character);
        s?.Network.EnqueueSend(new GameEventWeenieError(s, WeenieError.MaxFriendsExceeded));
    }

    public void ShowAway(uint character, string text)
    {
        var s = S(character);
        s?.Network.EnqueueSend(new GameEventWeenieErrorWithString(s, WeenieErrorWithString.AFK, text));
    }

    /// <summary>As ACE answers a tell to a local character that squelches the sender: the echo, then the refusal.</summary>
    public void ShowSquelched(uint character, string to, string text)
    {
        var s = S(character);
        if (s is null)
            return;
        ShowEcho(character, to, text);
        s.Network.EnqueueSend(new GameEventWeenieErrorWithString(s, WeenieErrorWithString.MessageBlocked_, $"{to} has you squelched."));
    }

    public void ShowSystem(uint character, string text) =>
        S(character)?.Network.EnqueueSend(new GameMessageSystemChat(text, ChatMessageType.Broadcast));

    public void ShowFriendRow(uint character, FriendRowKind kind, uint id, string name, bool online)
    {
        var s = S(character);
        s?.Network.EnqueueSend(new FriendRowEvent(s, kind, id, name, online));
    }

    public void ShowRoomLine(uint character, RoomSlot slot, string senderName, uint senderId, string text) =>
        S(character)?.Network.EnqueueSend(new GameMessageTurbineChat(ChatNetworkBlobType.NETBLOB_EVENT_BINARY,
            ChatNetworkBlobDispatchType.ASYNCMETHOD_SENDTOROOMBYNAME, RoomSlots.Channel(slot), senderName, text, senderId,
            ChatTypeOf(slot)));

    /// <summary>
    /// A line in the room in `slot`, through ACE's own room handling as if the client had sent it:
    /// ACE's room rules decide who hears it, and the Global room's patch hands it to the network.
    /// </summary>
    public void SayInRoom(uint character, RoomSlot slot, string text)
    {
        var p = P(character);
        if (p?.Session is not { } session)
            return;
        var bytes = Payload.TurbineRoomRequest(RoomSlots.Channel(slot), (uint)ChatTypeOf(slot), character, text);
        ACE.Server.Network.Handlers.TurbineChatHandler.TurbineChatReceived(new ClientMessage(bytes), session);
    }

    /// <summary>A local tell to `name`, answered exactly as ACE answers `@tell name, text`.</summary>
    public void LocalTell(uint character, string name, string text)
    {
        var p = P(character);
        var session = p?.Session;
        if (p is null || session is null)
            return;
        var target = PlayerManager.GetOnlinePlayer(name);
        if (target is null)
        {
            session.Network.EnqueueSend(new GameEventWeenieError(session, WeenieError.CharacterNotAvailable));
            return;
        }
        if (p != target)
            session.Network.EnqueueSend(new GameMessageSystemChat($"You tell {target.Name}, \"{text}\"", ChatMessageType.OutgoingTell));
        if (target.SquelchManager.Squelches.Contains(p, ChatMessageType.Tell))
        {
            session.Network.EnqueueSend(new GameEventWeenieErrorWithString(session, WeenieErrorWithString.MessageBlocked_, $"{name} has you squelched."));
            return;
        }
        if (target.IsAfk)
            session.Network.EnqueueSend(new GameEventWeenieErrorWithString(session, WeenieErrorWithString.AFK,
                $"{target.Name} is away: " + (string.IsNullOrWhiteSpace(target.AfkMessage) ? Player.DefaultAFKMessage : target.AfkMessage)));
        target.Session.Network.EnqueueSend(new GameEventTell(target.Session, text, p.GetNameWithSuffix(), p.Guid.Full, target.Guid.Full, ChatMessageType.Tell));
    }

    public void LocalAddFriend(uint character, string name) => P(character)?.HandleActionAddFriend(name);

    // ---- the directory -------------------------------------------------------------------------

    public CharacterFacts? Facts(uint character)
    {
        if (P(character) is not { } p)
            return null;
        try
        {
            return FactsOf(p);
        }
        catch (Exception e)
        {
            // A character the mod cannot read is not listed, and the rest of the network carries on.
            Mod.Fault("a profile for the directory", e, LogLevel.Warn);
            return null;
        }
    }

    /// <summary>
    /// The tell squelches a player has of this world's characters, as ACE holds them: characters
    /// whose squelch covers tells, accounts, and everyone when a squelch of all covers tells.
    /// </summary>
    public static LocalSquelches? TellSquelchesOf(Player p)
    {
        if (p.SquelchManager?.Squelches is not { } squelches)
            return null;
        var mask = ChatMessageType.Tell.ToMask();
        var characters = squelches.Characters
            .Where(c => c.Value.Filters.Count > 0 && c.Value.Filters[0].HasFlag(mask))
            .Select(c => c.Key)
            .ToHashSet();
        var accounts = squelches.Accounts.Keys.ToHashSet(StringComparer.Ordinal);
        var everyone = squelches.Globals.Filters.Count > 0 && squelches.Globals.Filters[0].HasFlag(mask);
        return new LocalSquelches(characters, accounts, everyone);
    }

    /// <summary>
    /// A player's facts for its profile in the directory, all without the effects of spells, as ACE
    /// keeps them; null for one without a level, heritage or gender.
    /// </summary>
    public static CharacterFacts? FactsOf(Player p)
    {
        if (p.Level is not int level || level < 1 || p.Heritage is not int heritage || heritage < 1 || p.Gender is not int gender
            || gender < 1)
            return null;
        static ulong? Amount(long? v) => v is long n && n >= 0 ? (ulong)n : null;
        static uint? Count(int? v) => v is int n && n >= 0 ? (uint)n : null;
        string? title = p.CharacterTitleId is int t && t > 0 ? p.GetTitle((CharacterTitle)t) : null;
        if (title is not null && !DirectoryWire.IsShownText(title, DirectoryWire.MaxTitleChars))
            title = null;
        AttributeValue? A(PropertyAttribute a) => p.Attributes.TryGetValue(a, out var x) ? new AttributeValue(x.StartingValue, x.Base) : null;
        uint? V(PropertyAttribute2nd v) => p.Vitals.TryGetValue(v, out var x) ? x.Base : null;
        Attributes? attributes = A(PropertyAttribute.Strength) is { } str && A(PropertyAttribute.Endurance) is { } end
            && A(PropertyAttribute.Coordination) is { } coo && A(PropertyAttribute.Quickness) is { } qui
            && A(PropertyAttribute.Focus) is { } foc && A(PropertyAttribute.Self) is { } sel
            ? new Attributes(str, end, coo, qui, foc, sel)
            : null;
        Vitals? vitals = V(PropertyAttribute2nd.MaxHealth) is uint h && V(PropertyAttribute2nd.MaxStamina) is uint st
            && V(PropertyAttribute2nd.MaxMana) is uint m
            ? new Vitals(h, st, m)
            : null;
        var skills = p.Skills
            .Where(s => (int)s.Key is >= 1 and <= 255
                && s.Value.AdvancementClass is SkillAdvancementClass.Untrained or SkillAdvancementClass.Trained
                    or SkillAdvancementClass.Specialized)
            .Select(s => new ProfileSkill((uint)s.Key, s.Value.AdvancementClass switch
            {
                SkillAdvancementClass.Untrained => Training.Untrained,
                SkillAdvancementClass.Trained => Training.Trained,
                _ => Training.Specialized,
            }, s.Value.Base))
            .OrderBy(s => s.Id)
            .ToList();
        var augmentations = NetworkWorld.Augmentations
            .Select(n => (Id: (uint)n, Times: p.GetProperty((PropertyInt)n)))
            .Where(x => x.Times is >= 1 and <= (int)DirectoryWire.MaxAugmentationTimes)
            .Select(x => new ProfileAugmentation(x.Id, (uint)x.Times!.Value))
            .ToList();
        var own = new Profile
        {
            Level = (uint)level,
            Heritage = (uint)heritage,
            Gender = (uint)gender,
            Title = title,
            Experience = Amount(p.TotalExperience) is ulong total ? (total, Amount(p.AvailableExperience) ?? 0) : null,
            Credits = Count(p.AvailableSkillCredits),
            Luminance = Amount(p.MaximumLuminance) is ulong max ? (Amount(p.AvailableLuminance) ?? 0, max) : null,
            Attributes = attributes,
            Vitals = vitals,
            Skills = skills,
            Augmentations = augmentations,
        };
        var values = new Seeable(
            Amount(p.GetProperty(PropertyInt.CreationTimestamp)),
            Amount(p.GetProperty(PropertyInt.Age)),
            Count(p.GetProperty(PropertyInt.ChessRank)),
            Count(p.GetProperty(PropertyInt.FakeFishingSkill)),
            Count(p.GetProperty(PropertyInt.NumDeaths)),
            Count(p.GetProperty(PropertyInt.NumCharacterTitles)));
        // The test ACE's appraisal makes before it shows each field to another player.
        var allowed = new OthersSee(
            p.GetCharacterOption(CharacterOption.AllowOthersToSeeYourDateOfBirth),
            p.GetCharacterOption(CharacterOption.AllowOthersToSeeYourAge),
            p.GetCharacterOption(CharacterOption.AllowOthersToSeeYourChessRank),
            p.GetCharacterOption(CharacterOption.AllowOthersToSeeYourFishingSkill),
            p.GetCharacterOption(CharacterOption.AllowOthersToSeeYourNumberOfDeaths),
            p.GetCharacterOption(CharacterOption.AllowOthersToSeeYourNumberOfTitles));
        return new CharacterFacts(own, values, allowed, AllegianceOf(p));
    }

    public AllegianceFacts? AllegianceOf(uint character) =>
        PlayerManager.FindByGuid(character) is { } p ? AllegianceOf(p) : null;

    /// <summary>
    /// A player's allegiance as ACE has it loaded: its name only as the monarch set it (the
    /// allegiance's own property, never the monarch's name ACE shows in its place).
    /// </summary>
    private static AllegianceFacts? AllegianceOf(IPlayer p)
    {
        var node = AllegianceManager.GetAllegianceNode(p);
        if (node?.Allegiance is not { } a || node.Monarch is null)
            return null;
        return new AllegianceFacts(node.Monarch.PlayerGuid.Full, node.Patron?.PlayerGuid.Full, a.AllegianceName,
            (uint)Math.Max(0, a.TotalMembers), node.Rank);
    }

    public IReadOnlyList<uint> Followers(uint character)
    {
        if (PlayerManager.FindByGuid(character) is not { } p || AllegianceManager.GetAllegianceNode(p) is not { } node)
            return [];
        if (node.IsMonarch)
            return node.Allegiance?.Members?.Keys.Select(g => g.Full).Where(g => g != character).ToList() ?? [];
        return node.Vassals?.Values.Select(v => v.PlayerGuid.Full).ToList() ?? [];
    }

    public string? NameOf(uint character) =>
        PlayerManager.FindByGuid(character) is { } p && !p.IsDeleted && !p.IsPendingDeletion ? p.Name : null;

    // ---- phasing ---------------------------------------------------------------------------------

    /// <summary>Where a player stands, as ACE has applied it; in portal space, where it is being put.</summary>
    public PhasePlace? PlaceOf(uint character) => P(character) is { Location: { } l } && l.Cell != 0 ? PlaceFrom(l) : null;

    /// <summary>
    /// Where a player's client last said it stands, which ACE keeps aside until the player's next
    /// physics step applies it: none once applied, or while it is in portal space.
    /// </summary>
    public PhasePlace? ReportedPlaceOf(uint character) =>
        P(character) is { Teleporting: false, RequestedLocation: { } r } && r.Cell != 0 ? PlaceFrom(r) : null;

    /// <summary>
    /// Whether a player is in portal space, as ACE has it from its login or its teleport until its
    /// client has the world it arrives in.
    /// </summary>
    public bool BetweenPlaces(uint character) => P(character) is not { Teleporting: false };

    /// <summary>
    /// Whether ACE draws a player for none of the players around it as the player it is: a cloaked
    /// admin or sentinel, or one disguised as a creature (whom other worlds would show as a player, by
    /// name); one an operator made invisible; or one whose body ACE has hidden or undrawn, but for as
    /// long as it is in portal space, when ACE hides every player's.
    /// </summary>
    public bool Unseen(uint character) =>
        P(character) is not { } p || p.CloakStatus is CloakStatus.On or CloakStatus.Creature || p.Visibility
        || !p.Teleporting && (p.Cloaked == true || p.NoDraw == true || p.Hidden == true);

    /// <summary>A player's teleport stamp, as ACE moves it on each time it puts the player somewhere.</summary>
    public ushort? TeleportStampOf(uint character) =>
        P(character)?.Sequences.GetCurrentSequence(ACE.Server.Network.Sequence.SequenceType.ObjectTeleport) is { Length: >= 2 } b
            ? BitConverter.ToUInt16(b, 0)
            : null;

    /// <summary>An ACE position as a place: its cell, its place in its block, and the way it faces.</summary>
    public static PhasePlace PlaceFrom(ACE.Entity.Position l) =>
        new(l.Cell, l.PositionX, l.PositionY, l.PositionZ, PhaseWire.HeadingOf(l.RotationW, l.RotationX, l.RotationY, l.RotationZ));

    /// <summary>An indoor cell of this world's files, or null.</summary>
    private static ACE.DatLoader.FileTypes.EnvCell? EnvCellOf(uint cell) =>
        (cell & 0xFFFF) >= 0x100 && DatManager.CellDat.AllFiles.ContainsKey(cell)
            ? DatManager.CellDat.ReadFromDat<ACE.DatLoader.FileTypes.EnvCell>(cell)
            : null;

    public bool SeesOutdoors(uint cell) => PhaseWire.IsOutdoors(cell) || EnvCellOf(cell)?.SeenOutside == true;

    /// <summary>The cells each indoor cell sees, by its id: read once.</summary>
    private readonly Dictionary<uint, HashSet<uint>> visible = new();

    public IReadOnlyCollection<uint> VisibleCells(uint cell)
    {
        if (!visible.TryGetValue(cell, out var cells))
        {
            cells = EnvCellOf(cell)?.VisibleCells.Select(c => (cell & 0xFFFF_0000) | c).ToHashSet() ?? [];
            visible[cell] = cells;
        }
        return cells;
    }

    /// <summary>
    /// A player's motion as ACE keeps it: its stance, and what it moves by forward, to the side and
    /// turning. The motions ACE broadcasts for it go to the network as they go out (Patches), and
    /// come first; this is for a player none has gone out for yet.
    /// </summary>
    public PhaseMotion? MotionOf(uint character)
    {
        if (P(character)?.CurrentMotionState is not { } m)
            return null;
        var s = m.MotionState;
        var motion = MotionFrom(m.Stance, s.ForwardCommand, s.ForwardSpeed, s.SidestepCommand, s.SidestepSpeed, s.TurnCommand, s.TurnSpeed);
        // A one-shot motion held as the forward command (an emote) is no way of moving.
        return motion.Forward is uint f && (f & (uint)CommandMask.SubState) == 0 ? motion with { Forward = null, ForwardSpeed = null } : motion;
    }

    /// <summary>
    /// A motion as ACE writes one: its stance (the peaceful one when it names none), and its commands
    /// forward, to the side and turning, each with its speed when that is not 1; standing and no
    /// command are left out.
    /// </summary>
    public static PhaseMotion MotionFrom(MotionStance stance, MotionCommand forward, float forwardSpeed, MotionCommand side, float sideSpeed,
        MotionCommand turn, float turnSpeed)
    {
        static uint? Steady(MotionCommand c) => c != MotionCommand.Invalid && c != MotionCommand.Ready ? (uint)c : null;
        static double? Speed(uint? c, float speed) => c is not null && speed != 1.0f && float.IsFinite(speed) ? speed : null;
        var f = Steady(forward);
        var sd = Steady(side);
        var t = Steady(turn);
        return new PhaseMotion(stance is MotionStance.Invalid or 0 ? PhaseWire.NonCombat : (uint)stance, f, Speed(f, forwardSpeed), sd,
            Speed(sd, sideSpeed), t, Speed(t, turnSpeed));
    }

    /// <summary>Whether ACE has a player on the ground: its own physics has ended the player's jump.</summary>
    public bool OnGround(uint character)
    {
        try
        {
            return P(character) is not { } p || !p.IsJumping;
        }
        catch (Exception e)
        {
            Mod.Fault("a player's footing for phasing", e, LogLevel.Debug);
            return true;
        }
    }

    /// <summary>
    /// A player's level, heritage group, gender, the title it shows and its face (the textures of
    /// its eyes, nose and mouth and the palettes of its eyes, hair and skin), as ACE keeps them.
    /// </summary>
    public SharedDetails? DetailsOf(uint character)
    {
        if (P(character) is not { } p)
            return null;
        try
        {
            static uint? Positive(int? v) => v is int n && n > 0 ? (uint)n : null;
            var title = p.CharacterTitleId is int t && t > 0 ? p.GetTitle((CharacterTitle)t) : null;
            var face = new SharedFace(p.EyesTextureDID, p.NoseTextureDID, p.MouthTextureDID, p.EyesPaletteDID, p.HairPaletteDID,
                p.SkinPaletteDID);
            return new SharedDetails(Positive(p.Level), Positive(p.Heritage), Positive(p.Gender), title, face);
        }
        catch (Exception e)
        {
            Mod.Fault("a player's details for phasing", e, LogLevel.Debug);
            return null;
        }
    }

    /// <summary>A heritage group's name in the portal file's character creation table, as ACE names a new character's.</summary>
    public string? HeritageName(uint heritage)
    {
        try
        {
            return DatManager.PortalDat.CharGen?.HeritageGroups.TryGetValue(heritage, out var g) == true
                && g.Name is { Length: > 0 } name ? name : null;
        }
        catch (Exception e)
        {
            Mod.Fault("a heritage group's name", e, LogLevel.Debug);
            return null;
        }
    }

    /// <summary>A player's look, as ACE describes it to other players.</summary>
    public Appearance? LookOf(uint character)
    {
        if (P(character) is not { } p)
            return null;
        try
        {
            var d = p.CalculateObjDesc();
            return new Appearance(p.SetupTableId, p.MotionTableId, p.SoundTableId != 0 ? p.SoundTableId : null,
                p.PhysicsTableId != 0 ? p.PhysicsTableId : null, d.PaletteID != 0 ? d.PaletteID : null,
                d.SubPalettes.Select(s => new PhaseSubpalette(s.SubPaletteId, (byte)s.Offset, (byte)s.Length)).ToList(),
                d.TextureChanges.Select(t => new PhaseTexture(t.PartIndex, t.OldTexture, t.NewTexture)).ToList(),
                d.AnimPartChanges.Select(a => new PhasePart(a.Index, a.AnimationId)).ToList(),
                p.ObjScale is float scale ? scale : null);
        }
        catch (Exception e)
        {
            // Its equipment changing on another thread: read again next time.
            Mod.Fault("a look for phasing", e, LogLevel.Debug);
            return null;
        }
    }

    /// <summary>
    /// What a player holds, as ACE draws it on the player for others: each item among its children,
    /// at its holding place in its placement frame, with its setup, its look as ACE describes it, its
    /// scale, translucency and name.
    /// </summary>
    public IReadOnlyList<PhaseHeldItem>? HeldOf(uint character)
    {
        if (P(character) is not { } p)
            return null;
        try
        {
            var o = new List<PhaseHeldItem>();
            foreach (var child in p.Children.ToList())
            {
                if (!p.EquippedObjects.TryGetValue(new ObjectGuid(child.Guid), out var item))
                    continue;
                var d = item.CalculateObjDesc();
                o.Add(new PhaseHeldItem((uint)child.LocationId, (uint)(item.Placement ?? Placement.Default), item.SetupTableId,
                    d.PaletteID != 0 ? d.PaletteID : null,
                    d.SubPalettes.Select(s => new PhaseSubpalette(s.SubPaletteId, (byte)s.Offset, (byte)s.Length)).ToList(),
                    d.TextureChanges.Select(t => new PhaseTexture(t.PartIndex, t.OldTexture, t.NewTexture)).ToList(),
                    d.AnimPartChanges.Select(a => new PhasePart(a.Index, a.AnimationId)).ToList(),
                    item.ObjScale is float scale ? scale : null, item.Translucency is float tr ? tr : null, item.Name ?? ""));
            }
            return o;
        }
        catch (Exception e)
        {
            // Its equipment changing on another thread: read again next time.
            Mod.Fault("what a player holds for phasing", e, LogLevel.Debug);
            return null;
        }
    }

    /// <summary>Which items a player holds, and where: its children as ACE keeps them.</summary>
    public string? HeldKeyOf(uint character)
    {
        try
        {
            return P(character) is { } p ? string.Join(",", p.Children.ToList().Select(c => $"{c.Guid:x8}:{c.LocationId}")) : null;
        }
        catch (Exception e)
        {
            Mod.Fault("what a player holds for phasing", e, LogLevel.Debug);
            return null;
        }
    }

    public bool BlockHeld(ushort block) => LandblockManager.IsLoaded(new LandblockId(((uint)block << 16) | 0xFFFF));

    /// <summary>An answer of ACE's physics or files; `without` when it failed, which the log says.</summary>
    private static T Asked<T>(string what, T without, Func<T> ask)
    {
        try
        {
            return ask();
        }
        catch (Exception e)
        {
            Mod.Fault(what, e, LogLevel.Debug);
            return without;
        }
    }

    public LandPoint? LandAt(uint cell, double x, double y) =>
        Asked("the land under a player of another world", (LandPoint?)null, () => AceGround.Land(cell, x, y));

    public UnderPoint? UnderAt(PhasePlace at, double lowest) =>
        Asked("what a player of another world stands on", (UnderPoint?)null, () => AceGround.Under(at, lowest));

    public uint? RoomOf(PhasePlace at) => Asked("the room of a player of another world", (uint?)null, () => AceGround.Room(at));

    /// <summary>One ACE cannot say of is taken to be in one: it is not shown there.</summary>
    public bool InRoom(PhasePlace at) => Asked("the rooms of a building", true, () => AceGround.InRoom(at));

    /// <summary>A cell of a block ACE has not loaded, or one it cannot say of, is taken to be fenced; nothing here loads a block.</summary>
    public bool Restricted(uint cell) =>
        !BlockHeld(PhaseWire.BlockOf(cell)) || Asked("whether a cell is a house's", true, () => AceGround.Restricted(cell));

    public bool HasFile(uint id) => DatManager.PortalDat.AllFiles.ContainsKey(id);

    /// <summary>What each motion table named so far plays, by its id: read once.</summary>
    private readonly Dictionary<uint, AceFiles.Motions?> motions = new();

    private AceFiles.Motions? MotionsOf(uint table)
    {
        if (!motions.TryGetValue(table, out var plays))
            motions[table] = plays = Asked("a motion table", (AceFiles.Motions?)null, () => AceFiles.Table(table));
        return plays;
    }

    /// <summary>A table this world cannot read decides nothing.</summary>
    public bool MotionTableHas(uint table, uint command) => MotionsOf(table)?.Has(command) ?? true;

    public Strides? StridesOf(uint table, uint stance) => Asked("how a motion table moves a body", (Strides?)null, () => MotionsOf(table)?.StridesIn(stance));

    public IReadOnlyList<SetupPart>? SetupParts(uint setup) =>
        Asked("a setup another world names", (IReadOnlyList<SetupPart>?)null, () => AceFiles.Parts(setup));

    public double ModelReach(uint model) => Asked("a model another world names", 0.0, () => AceFiles.Reach(model));

    public void SendGameMessage(uint character, uint opcode, byte[] body) =>
        S(character)?.Network.EnqueueSend(new GameMessageBody(opcode, body));

    public void SendGameEvent(uint character, uint eventType, byte[] body)
    {
        var s = S(character);
        s?.Network.EnqueueSend(new GameEventBody(s, eventType, body));
    }

    /// <summary>A local line from a player of another world, as ACE sends its own players' local speech and emotes.</summary>
    public void ShowLocalLine(uint character, PhaseSpeech how, string senderName, uint senderId, string text)
    {
        GameMessage m = how switch
        {
            PhaseSpeech.Say => new GameMessageHearSpeech(text, senderName, senderId, ChatMessageType.Speech),
            PhaseSpeech.Emote => new GameMessageEmoteText(senderId, senderName, text),
            _ => new GameMessageSoulEmote(senderId, senderName, text),
        };
        S(character)?.Network.EnqueueSend(m);
    }
}

/// <summary>A game event the mod laid out itself (a phantom's appraisal, from the network's world half).</summary>
internal sealed class GameEventBody : GameEventMessage
{
    public GameEventBody(Session session, uint eventType, byte[] body)
        : base((GameEventType)eventType, GameMessageGroup.UIQueue, session)
    {
        Writer.Write(body);
    }
}

/// <summary>A game message the mod laid out itself (a phantom's, from the network's world half), on the object queue.</summary>
internal sealed class GameMessageBody : GameMessage
{
    public GameMessageBody(uint opcode, byte[] body)
        : base((GameMessageOpcode)opcode, GameMessageGroup.SmartboxQueue)
    {
        Writer.Write(body);
    }
}

/// <summary>`Login_CharacterScreenMessage` (`0xF65A`): the world's message on the character screen.</summary>
internal sealed class GameMessageCharacterScreenMessage : GameMessage
{
    public GameMessageCharacterScreenMessage(string text)
        : base((GameMessageOpcode)Payload.CharacterScreenMessageOpcode, GameMessageGroup.UIQueue)
    {
        Payload.WriteCharacterScreenMessage(Writer, text);
    }
}

/// <summary>`Social_FriendsUpdate` (`0x0021`) with one row, for a remote friend under its stand-in id.</summary>
internal sealed class FriendRowEvent : GameEventMessage
{
    public FriendRowEvent(Session session, FriendRowKind kind, uint id, string name, bool online)
        : base(GameEventType.FriendsListUpdate, GameMessageGroup.UIQueue, session)
    {
        Writer.Write(1u);
        Payload.WriteFriendRow(Writer, id, name, online);
        Writer.Write((uint)kind);
    }
}
