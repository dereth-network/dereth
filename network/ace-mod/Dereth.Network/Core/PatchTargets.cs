// The ACE methods the mod patches, named rather than referenced, and the one resolver that finds
// them. The mod resolves each feature's targets in the running server before it patches anything;
// a feature with a target the server does not have (a fork renamed it) stays off and the server
// behaves for it as it always did. The same table and resolver run against a server's assembly on
// disk, so a build can be checked before it is installed.

using System.Reflection;

namespace Dereth.Network;

/// <summary>
/// One method or constructor to patch: its type, name and parameter types, by full name, and the
/// names of the mod's prefix and postfix for it.
/// </summary>
public sealed record PatchTarget(string Feature, string Type, string Member, string[] Parameters, string? Prefix,
    string? Postfix)
{
    public bool IsConstructor => Member == ".ctor";

    public override string ToString() => $"{Type}.{Member}({string.Join(", ", Parameters)})";
}

public static class PatchTargets
{
    public const string Core = "core";
    public const string Tells = "tells";
    public const string Replies = "replies";
    public const string Friends = "friends";
    public const string AppearOffline = "appear-offline";
    public const string Squelch = "squelch";
    public const string GlobalRoom = "global-room";
    public const string Names = "names";
    public const string Verify = "verify";
    public const string Directory = "directory";
    public const string Phasing = "phasing";
    public const string PhasePlaces = "phase-places";
    public const string PhaseMotions = "phase-motions";
    public const string PhaseTeleports = "phase-teleports";
    public const string PhaseJumps = "phase-jumps";
    public const string PhaseEffects = "phase-effects";
    public const string PhaseSpeech = "phase-speech";
    public const string PhaseResend = "phase-resend";

    /// <summary>The character screen's message: the world's own, patched whether or not the network starts.</summary>
    public const string CharacterScreen = "character-screen";

    private const string Session = "ACE.Server.Network.Session";
    private const string ClientMessage = "ACE.Server.Network.ClientMessage";
    private const string Player = "ACE.Server.WorldObjects.Player";
    private const string PlayerManager = "ACE.Server.Managers.PlayerManager";
    private const string Actions = "ACE.Server.Network.GameAction.Actions.";
    private const string WorldObject = "ACE.Server.WorldObjects.WorldObject";
    private const string GameMessages = "ACE.Server.Network.GameMessages.GameMessage[]";

    /// <summary>Every target, by feature. A feature is on only when all of its targets resolve.</summary>
    public static readonly IReadOnlyList<PatchTarget> All =
    [
        // The world-thread pump: without it nothing else can run.
        new(Core, PlayerManager, "Tick", [], null, "TickPostfix"),
        // Tells by name, and replies by a stand-in id.
        new(Tells, "ACE.Server.Network.GameAction.Actions.GameActionTell", "Handle", [ClientMessage, Session], "TellPrefix", null),
        new(Replies, "ACE.Server.Network.GameAction.Actions.GameActionTalkDirect", "Handle", [ClientMessage, Session],
            "TalkDirectPrefix", null),
        // Remote friends, their rows, and the logins and logouts that drive their status. The
        // client's requests are taken where ACE dispatches them, which the runtime never inlines.
        new(Friends, "ACE.Server.Network.GameAction.Actions.GameActionAddFriend", "Handle", [ClientMessage, Session],
            "AddFriendPrefix", null),
        new(Friends, "ACE.Server.Network.GameAction.Actions.GameActionRemoveFriend", "Handle", [ClientMessage, Session],
            "RemoveFriendPrefix", null),
        new(Friends, "ACE.Server.Network.GameAction.Actions.GameActionRemoveAllFriends", "Handle", [ClientMessage, Session],
            null, "RemoveAllFriendsPostfix"),
        new(Friends, "ACE.Server.Network.GameEvent.Events.GameEventFriendsListUpdate", "WriteEventBody", [], null,
            "FriendsListPostfix"),
        new(Friends, PlayerManager, "SwitchPlayerFromOfflineToOnline", [Player], null, "LoginPostfix"),
        new(Friends, PlayerManager, "SwitchPlayerFromOnlineToOffline", [Player], null, "LogoutPostfix"),
        // A character deleted on the character screen leaves the directory at once (without it, the
        // directory's own look over its listed characters finds it within half a minute).
        new(Directory, PlayerManager, "HandlePlayerDelete", ["System.UInt32"], null, "PlayerDeletePostfix"),
        new(AppearOffline, "ACE.Server.Network.GameAction.Actions.GameActionSetSingleCharacterOption", "Handle",
            [ClientMessage, Session], "CharacterOptionPrefix", "CharacterOptionPostfix"),
        // Squelching a remote character.
        new(Squelch, "ACE.Server.WorldObjects.Managers.SquelchManager", "HandleActionModifyCharacterSquelch",
            ["System.Boolean", "System.UInt32", "System.String", "ACE.Entity.Enum.ChatMessageType"], "SquelchPrefix", null),
        // The Global room and the rooms for Discord: who is speaking, and the line once the world
        // has let it through.
        new(GlobalRoom, "ACE.Server.Network.Handlers.TurbineChatHandler", "TurbineChatReceived", [ClientMessage, Session],
            "TurbineChatPrefix", "TurbineChatPostfix"),
        new(GlobalRoom, "ACE.Server.Network.Handlers.TurbineChatHandler", "LogTurbineChat",
            ["System.UInt32", "System.String", "System.String", "System.UInt32", "ACE.Entity.Enum.ChatType"], "RoomLinePrefix", null),
        // No local character's name may hold the address separator.
        new(Names, "ACE.Server.Network.Handlers.CharacterHandler", "CharacterCreateEx", [ClientMessage, Session],
            "CharacterCreatePrefix", null),
        new(Names, "ACE.Server.Command.Handlers.AdminCommands", "HandleRename", [Session, "System.String[]"], "RenamePrefix", null),
        // The hub's challenge on the game port, when its operator verifies the world in game: read
        // where every datagram the listener receives is unpacked, before ACE's own parsing.
        new(Verify, "ACE.Server.Network.ClientPacket", "Unpack", ["System.Byte[]", "System.Int32"], "ChallengePrefix", null),
        // Nothing touches a player of another world: a request naming one is ACE's as for any id it has
        // no object for, and then the player is told whose it is; examining one shows what its world
        // shares of it, and selecting one shows it at full health. Each where ACE dispatches the
        // client's request.
        new(Phasing, Actions + "GameActionUseItem", "Handle", [ClientMessage, Session], "UsePrefix", "RefusedPostfix"),
        new(Phasing, Actions + "GameActionUseWithTarget", "Handle", [ClientMessage, Session], "UseWithTargetPrefix", "RefusedPostfix"),
        new(Phasing, Actions + "GameActionGiveObjectRequest", "Handle", [ClientMessage, Session], "GivePrefix", "RefusedPostfix"),
        new(Phasing, Actions + "GameActionIdentifyObject", "Handle", [ClientMessage, Session], "AppraisePrefix", null),
        new(Phasing, Actions + "GameActionTargetedMeleeAttack", "Handle", [ClientMessage, Session], "MeleePrefix", "RefusedPostfix"),
        new(Phasing, Actions + "GameActionTargetedMissileAttack", "Handle", [ClientMessage, Session], "MissilePrefix", "RefusedPostfix"),
        new(Phasing, Actions + "GameActionMagicCastTargetedSpell", "Handle", [ClientMessage, Session], "CastPrefix", "RefusedPostfix"),
        new(Phasing, Actions + "GameActionOpenTradeNegotiations", "Handle", [ClientMessage, Session], "TradePrefix", "RefusedPostfix"),
        new(Phasing, Actions + "GameActionFellowshipRecruit", "Handle", [ClientMessage, Session], "RecruitPrefix", "RefusedPostfix"),
        new(Phasing, Actions + "GameActionAllegianceSwearAllegiance", "Handle", [ClientMessage, Session], "SwearPrefix", "RefusedPostfix"),
        new(Phasing, Actions + "GameActionQueryHealth", "Handle", [ClientMessage, Session], "HealthPrefix", null),
        // What phasing cannot go without: where a player's client says it is as it moves, which it says
        // only here while its keys stay as they are, and a player's coming into the world and leaving
        // it, after which its client holds no phantom and it is seen elsewhere no more.
        new(PhasePlaces, Actions + "GameActionAutonomousPosition", "Handle", [ClientMessage, Session], null, "AutonomousPositionPostfix"),
        new(PhasePlaces, PlayerManager, "SwitchPlayerFromOfflineToOnline", [Player], null, "EnteredWorldPostfix"),
        new(PhasePlaces, PlayerManager, "SwitchPlayerFromOnlineToOffline", [Player], null, "LeftWorldPostfix"),
        // The motions the players around a player are shown, and the one-shot motions it begins (an
        // emote, a wave), which its next state carries to the worlds that see it: from its own keys,
        // and those the world plays for it (a cast's windups and its gesture among them).
        new(PhaseMotions, Player, "BroadcastMovement", ["ACE.Server.Network.Structure.MoveToState"], null, "MovementPostfix"),
        new(PhaseMotions, WorldObject, "EnqueueBroadcastMotion",
            ["ACE.Server.Entity.Motion", "System.Nullable`1[System.Single]", "System.Nullable`1[System.Boolean]"], null, "MotionPostfix"),
        // A player put somewhere else (a portal, a recall, an operator's teleport), which is gone for
        // the worlds that see it at once. (Without it, it is gone once its teleport stamp is seen to
        // have moved on.)
        new(PhaseTeleports, Player, "Teleport", ["ACE.Entity.Position", "System.Boolean"], null, "TeleportPostfix"),
        // A jump: where the client says the player leaves the ground, and the velocity it leaves with
        // once ACE has applied its jump.
        new(PhaseJumps, Actions + "GameActionJump", "Handle", [ClientMessage, Session], "JumpPrefix", null),
        new(PhaseJumps, Player, "HandleActionJump", ["ACE.Server.Network.Structure.JumpPack"], null, "JumpPostfix"),
        // The effects and sounds the world plays on a player, and each new look it shows of one,
        // where ACE sends them to the players around: whichever object sends them, they name the
        // player they play on.
        new(PhaseEffects, WorldObject, "EnqueueBroadcast", ["System.Boolean", GameMessages], null, "BroadcastPostfix"),
        new(PhaseEffects, WorldObject, "EnqueueBroadcast",
            ["System.Collections.Generic.List`1[ACE.Server.WorldObjects.Player]", "System.Boolean", GameMessages], null,
            "BroadcastExceptPostfix"),
        new(PhaseEffects, WorldObject, "EnqueueBroadcast",
            ["ACE.Server.Network.GameMessages.GameMessage", "System.Single", "System.Nullable`1[ACE.Entity.Enum.ChatMessageType]"], null,
            "BroadcastNearPostfix"),
        // What a player says where it stands: aloud, as a text emote and as a soul emote, once ACE
        // has let it through to the players around.
        new(PhaseSpeech, Player, "HandleActionTalk", ["System.String"], null, "TalkPostfix"),
        new(PhaseSpeech, Player, "HandleActionEmote", ["System.String"], null, "EmotePostfix"),
        new(PhaseSpeech, Player, "HandleActionSoulEmote", ["System.String"], null, "SoulEmotePostfix"),
        // A client's request to be sent an object again that it lacks, for a player of another world it holds.
        new(PhaseResend, "ACE.Server.Network.Handlers.ControlHandler", "ControlResponse", [ClientMessage, Session], "ResendPrefix", null),
        // The character screen's message, after the character list sent at login.
        new(CharacterScreen, "ACE.Server.Network.Handlers.AuthenticationHandler", "SendConnectResponse",
            [Session, "System.Collections.Generic.List`1[ACE.Database.Models.Shard.Character]"], null, "ConnectResponsePostfix"),
    ];

    public static IEnumerable<string> Features => All.Select(t => t.Feature).Distinct();

    /// <summary>The features that serve phasing alone.</summary>
    public static readonly IReadOnlySet<string> PhaseFeatures =
        new HashSet<string>(StringComparer.Ordinal) { Phasing, PhasePlaces, PhaseMotions, PhaseTeleports, PhaseJumps, PhaseEffects, PhaseSpeech, PhaseResend };

    /// <summary>
    /// The features phasing cannot go without, in the order they are patched: where a client says its player
    /// is and its logins and logouts; and the answers to a request naming a player of another world, without
    /// which ACE would take one for the object examined or selected before. On a server that lacks one,
    /// phasing stays off.
    /// </summary>
    public static readonly IReadOnlyList<string> PhaseNeeds = [PhasePlaces, Phasing];

    /// <summary>
    /// The features the network patches as it starts, in the table's order: each but the character
    /// screen's (the world's own, patched apart), and those of <see cref="PhaseFeatures"/> only when
    /// the world phases. Without phasing their hooks would run on ACE's own threads, and wait on the
    /// network there, for nothing; the setting is read only as the network starts.
    /// </summary>
    public static IEnumerable<string> Network(bool phasing) =>
        Features.Where(f => f != CharacterScreen && (phasing || !PhaseFeatures.Contains(f)));

    public static IEnumerable<PatchTarget> Of(string feature) => All.Where(t => t.Feature == feature);

    private const BindingFlags Any =
        BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.Instance | BindingFlags.DeclaredOnly;

    /// <summary>The method or constructor `t` names in `ace`, or null with the reason.</summary>
    public static MethodBase? Resolve(Assembly ace, PatchTarget t, out string why)
    {
        Type? type;
        try
        {
            type = ace.GetType(t.Type, throwOnError: false);
        }
        catch (Exception e)
        {
            why = $"{t.Type} could not be loaded ({e.GetType().Name})";
            return null;
        }
        if (type is null)
        {
            why = $"no type {t.Type}";
            return null;
        }
        try
        {
            var candidates = t.IsConstructor
                ? type.GetConstructors(Any).Cast<MethodBase>()
                : type.GetMethods(Any).Where(m => m.Name == t.Member);
            var found = candidates.Where(m => Matches(m, t.Parameters)).ToList();
            if (found.Count == 1)
            {
                why = "";
                return found[0];
            }
            why = found.Count == 0 ? $"no {t}" : $"more than one {t}";
            return null;
        }
        catch (Exception e)
        {
            why = $"{t} could not be read ({e.GetType().Name})";
            return null;
        }
    }

    private static bool Matches(MethodBase m, string[] parameters)
    {
        var ps = m.GetParameters();
        if (ps.Length != parameters.Length)
            return false;
        for (var i = 0; i < ps.Length; i++)
            if (NameOf(ps[i].ParameterType) != parameters[i])
                return false;
        return true;
    }

    /// <summary>A type's full name; a constructed generic type's arguments by theirs, without their assemblies.</summary>
    private static string? NameOf(Type t) => t.IsConstructedGenericType
        ? $"{t.GetGenericTypeDefinition().FullName}[{string.Join(",", t.GetGenericArguments().Select(NameOf))}]"
        : t.FullName;
}
