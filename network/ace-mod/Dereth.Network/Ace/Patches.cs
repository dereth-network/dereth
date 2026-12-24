// The patches: each reads what ACE was handed, asks the network's world half whether it is the
// network's, and either answers itself (a prefix returning false) or lets ACE run as it always does.
// A few only tell the world half what happened (a postfix).
// Arguments are taken by position, so a fork that renames a parameter still patches. Nothing here
// may throw into ACE: a fault is logged and ACE carries on as if the mod were not there.

using ACE.Entity;
using ACE.Entity.Enum;
using ACE.Server.Network;
using ACE.Server.Network.Enum;
using ACE.Server.Network.GameEvent.Events;
using ACE.Server.Network.GameMessages;
using ACE.Server.Network.GameMessages.Messages;
using ACE.Server.WorldObjects;
using ACE.Server.WorldObjects.Managers;

namespace Dereth.Network;

internal static class Patches
{
    private static Runtime? R => Mod.Current;

    // ---- the pump ------------------------------------------------------------------------------

    /// <summary>After `PlayerManager.Tick`, on the world thread, every loop.</summary>
    public static void TickPostfix()
    {
        var r = R;
        if (r is null)
            return;
        try
        {
            r.StartLinkOnce();
            r.World.Pump(r.Link);
        }
        catch (Exception e)
        {
            r.Fault("the network's world tick", e);
        }
    }

    // ---- the character screen ------------------------------------------------------------------

    /// <summary>
    /// After `AuthenticationHandler.SendConnectResponse`, which sends a login its character list:
    /// the character screen's message, when one is set. It is the world's own, sent whether or not
    /// the network is on.
    /// </summary>
    public static void ConnectResponsePostfix(Session __0)
    {
        if (Mod.ScreenMessage is not { } text || __0 is null)
            return;
        try
        {
            __0.Network.EnqueueSend(new GameMessageCharacterScreenMessage(text));
        }
        catch (Exception e)
        {
            // Not the network's, so never the reason `/dn admin` gives for it being off.
            Mod.Fault("the character screen's message", e, LogLevel.Warn);
        }
    }

    // ---- verification in game -------------------------------------------------------------------

    /// <summary>
    /// Before `ClientPacket.Unpack`, on the listener's receive thread, for every datagram the game
    /// ports receive: the hub's challenge (the world's verification in game) goes to the network's
    /// world half and is not unpacked, as ACE's own size check would drop it anyway. Anything else
    /// is ACE's, untouched.
    /// </summary>
    public static bool ChallengePrefix(byte[] __0, int __1, ref bool __result)
    {
        if (__0 is null || __1 < Challenge.HeaderLength + 2 || __1 > __0.Length || __0[0] != (byte)'D' || __0[1] != (byte)'N')
            return true;
        var r = R;
        if (r is null)
            return true;
        try
        {
            if (!r.World.OnChallengeDatagram(__0.AsSpan(0, __1)))
                return true;
            __result = false;
            return false;
        }
        catch (Exception e)
        {
            r.Fault("the hub's challenge", e);
            return true;
        }
    }

    // ---- tells ---------------------------------------------------------------------------------

    /// <summary>
    /// Before `GameActionTell.Handle` (`Communication_TalkDirectByName`, `0x005D`): a target holding
    /// `@` is a network address, and one given with the mark a line said from Discord shows beside
    /// its speaker (`Ann (Discord)`) names the character without it. The payload is read and put
    /// back, so ACE reads it again when the tell is not the network's.
    /// </summary>
    public static bool TellPrefix(ClientMessage __0, Session __1)
    {
        var r = R;
        if (r is null || __1?.Player is not { } player)
            return true;
        try
        {
            var reader = __0.Payload;
            var start = reader.BaseStream.Position;
            string text, target;
            try
            {
                text = Payload.ReadString16L(reader);
                target = Payload.ReadString16L(reader).Trim();
            }
            finally
            {
                reader.BaseStream.Position = start;
            }
            if (player.IsGagged)
                return true;
            var routed = r.World.TellByName(player.Guid.Full, target, text);
            switch (routed.Kind)
            {
                case RouteKind.Handled:
                    return false;
                case RouteKind.Local:
                    r.Host.LocalTell(player.Guid.Full, routed.LocalName, text);
                    return false;
                default:
                    return true;
            }
        }
        catch (Exception e)
        {
            r.Fault("a tell by name", e);
            return true;
        }
    }

    /// <summary>
    /// Before `GameActionTalkDirect.Handle` (`Communication_TalkDirect`, `0x0032`): a reply by id to
    /// a stand-in id goes back to the remote correspondent it stands for.
    /// </summary>
    public static bool TalkDirectPrefix(ClientMessage __0, Session __1)
    {
        var r = R;
        if (r is null || __1?.Player is not { } player)
            return true;
        try
        {
            var reader = __0.Payload;
            var start = reader.BaseStream.Position;
            string text;
            uint target;
            try
            {
                text = Payload.ReadString16L(reader);
                target = reader.ReadUInt32();
            }
            finally
            {
                reader.BaseStream.Position = start;
            }
            if (!StandIns.IsStandIn(target) && !StandIns.IsHeld(target))
                return true;
            if (player.IsGagged)
            {
                player.SendGagError();
                return false;
            }
            return !r.World.TellById(player.Guid.Full, target, text);
        }
        catch (Exception e)
        {
            r.Fault("a tell by id", e);
            return true;
        }
    }

    // ---- friends -------------------------------------------------------------------------------

    /// <summary>
    /// Before `GameActionAddFriend.Handle` (`Social_AddFriend`, `0x0018`, which carries the name
    /// only): an address is a remote friend, and a name given with the mark a line said from Discord
    /// shows names the character without it.
    /// </summary>
    public static bool AddFriendPrefix(ClientMessage __0, Session __1)
    {
        var r = R;
        if (r is null || __1?.Player is not { } player)
            return true;
        try
        {
            var reader = __0.Payload;
            var start = reader.BaseStream.Position;
            string name;
            try
            {
                name = Payload.ReadString16L(reader).Trim();
            }
            finally
            {
                reader.BaseStream.Position = start;
            }
            return !r.World.AddFriend(player.Guid.Full, name);
        }
        catch (Exception e)
        {
            r.Fault("adding a friend", e);
            return true;
        }
    }

    /// <summary>
    /// Before `GameActionRemoveFriend.Handle` (`Social_RemoveFriend`, `0x0017`, which carries the id):
    /// a stand-in id is a remote friend.
    /// </summary>
    public static bool RemoveFriendPrefix(ClientMessage __0, Session __1)
    {
        var r = R;
        if (r is null || __1?.Player is not { } player)
            return true;
        try
        {
            var reader = __0.Payload;
            var start = reader.BaseStream.Position;
            uint id;
            try
            {
                id = reader.ReadUInt32();
            }
            finally
            {
                reader.BaseStream.Position = start;
            }
            return !StandIns.IsStandIn(id) || !r.World.RemoveFriend(player.Guid.Full, id);
        }
        catch (Exception e)
        {
            r.Fault("removing a friend", e);
            return true;
        }
    }

    /// <summary>After `GameActionRemoveAllFriends.Handle`: the remote friends go too.</summary>
    public static void RemoveAllFriendsPostfix(Session __1)
    {
        var r = R;
        if (r is null || __1?.Player is not { } player)
            return;
        try
        {
            r.World.RemoveAllFriends(player.Guid.Full);
        }
        catch (Exception e)
        {
            r.Fault("clearing the friends list", e);
        }
    }

    /// <summary>
    /// After a friends list is written (`GameEventFriendsListUpdate.WriteEventBody`): a full list
    /// gains the remote friends after the local ones. A single row is left as it is.
    /// </summary>
    public static void FriendsListPostfix(GameEventFriendsListUpdate __instance)
    {
        var r = R;
        if (r is null || __instance?.Data is not { } data)
            return;
        try
        {
            if (!Payload.IsFullFriendsList(data, out var character))
                return;
            var rows = r.World.FriendRows(character);
            if (rows.Count > 0 && !Payload.AppendFriendRows(data, rows))
                r.Fault("the full friends list", new InvalidDataException("the list is not laid out as expected"));
        }
        catch (Exception e)
        {
            r.Fault("the full friends list", e);
        }
    }

    /// <summary>After `PlayerManager.SwitchPlayerFromOfflineToOnline`: a character entered the world.</summary>
    public static void LoginPostfix(Player __0, bool __result)
    {
        var r = R;
        if (r is null || !__result || __0 is null)
            return;
        try
        {
            r.World.OnLogin(__0.Guid.Full);
        }
        catch (Exception e)
        {
            r.Fault("a login", e);
        }
    }

    /// <summary>
    /// After `PlayerManager.SwitchPlayerFromOnlineToOffline`: a character left the world, with its
    /// profile for the directory and its tell squelches as it left.
    /// </summary>
    public static void LogoutPostfix(Player __0, bool __result)
    {
        var r = R;
        if (r is null || !__result || __0 is null)
            return;
        CharacterFacts? facts = null;
        try
        {
            facts = AceHost.FactsOf(__0);
        }
        catch (Exception e)
        {
            Mod.Fault("a profile for the directory", e, LogLevel.Warn);
        }
        LocalSquelches? squelches = null;
        try
        {
            squelches = AceHost.TellSquelchesOf(__0);
        }
        catch (Exception e)
        {
            Mod.Fault("the squelches a character left with", e, LogLevel.Warn);
        }
        try
        {
            r.World.OnLogout(__0.Guid.Full, __0.Name, facts, squelches);
        }
        catch (Exception e)
        {
            r.Fault("a logout", e);
        }
    }

    /// <summary>
    /// After `PlayerManager.HandlePlayerDelete`, when a character is deleted on the character screen:
    /// a listed one leaves the directory.
    /// </summary>
    public static void PlayerDeletePostfix(uint __0)
    {
        var r = R;
        if (r is null)
            return;
        try
        {
            r.World.OnDeleted(__0);
        }
        catch (Exception e)
        {
            r.Fault("a deletion", e);
        }
    }

    [ThreadStatic]
    private static bool settingAppearOffline;

    /// <summary>
    /// Before `GameActionSetSingleCharacterOption.Handle`: whether the option is the one that makes a
    /// character appear offline.
    /// </summary>
    public static void CharacterOptionPrefix(ClientMessage __0)
    {
        settingAppearOffline = false;
        if (R is null)
            return;
        try
        {
            var reader = __0.Payload;
            var start = reader.BaseStream.Position;
            try
            {
                settingAppearOffline = reader.ReadUInt32() == Payload.AppearOfflineOption;
            }
            finally
            {
                reader.BaseStream.Position = start;
            }
        }
        catch (Exception)
        {
            settingAppearOffline = false;
        }
    }

    /// <summary>After it: the character's remote watchers see what they may see now.</summary>
    public static void CharacterOptionPostfix(Session __1)
    {
        var r = R;
        if (!settingAppearOffline || r is null || __1?.Player is not { } player)
            return;
        settingAppearOffline = false;
        try
        {
            r.World.SettingsChanged(player.Guid.Full);
        }
        catch (Exception e)
        {
            r.Fault("appearing offline", e);
        }
    }

    // ---- squelch -------------------------------------------------------------------------------

    /// <summary>
    /// Before `SquelchManager.HandleActionModifyCharacterSquelch`
    /// (`Communication_ModifyCharacterSquelch`, `0x0058`): a name given with the mark a line said from
    /// Discord shows names the character without it, for ACE too; an address or a stand-in id is a
    /// remote squelch.
    /// </summary>
    public static bool SquelchPrefix(SquelchManager __instance, bool __0, uint __1, ref string __2, ChatMessageType __3)
    {
        var r = R;
        if (r is null || __instance?.Player is not { } player)
            return true;
        if (__2 is not null)
            __2 = NetworkWorld.GivenName(__2);
        if (!StandIns.IsStandIn(__1) && !StandIns.IsHeld(__1) && !Address.LooksRemote(__2))
            return true;
        try
        {
            return !r.World.Squelch(player.Guid.Full, __0, __1, __2 ?? "");
        }
        catch (Exception e)
        {
            r.Fault("a squelch", e);
            return true;
        }
    }

    // ---- the Global room -----------------------------------------------------------------------

    [ThreadStatic]
    private static Session? speaking;

    /// <summary>Before `TurbineChatHandler.TurbineChatReceived`: who is speaking.</summary>
    public static void TurbineChatPrefix(Session __1) => speaking = __1;

    /// <summary>After it: nobody is.</summary>
    public static void TurbineChatPostfix() => speaking = null;

    /// <summary>
    /// Before `TurbineChatHandler.LogTurbineChat`, which ACE reaches only for a room line it has let
    /// through to its local listeners: the line goes on to the network if it is the Global room's.
    /// </summary>
    public static void RoomLinePrefix(uint __0, string __1, string __2)
    {
        var r = R;
        var s = speaking;
        if (r is null || s?.Player is not { } player || player.Name != __1)
            return;
        try
        {
            r.World.RoomSaid(player.Guid.Full, __0, __2 ?? "");
        }
        catch (Exception e)
        {
            r.Fault("a room line", e);
        }
    }

    // ---- players of other worlds ---------------------------------------------------------------

    /// <summary>The phantom a request names, as its prefix read it, for its postfix: each request on the thread that takes it.</summary>
    [ThreadStatic]
    private static uint naming;

    /// <summary>
    /// The `n`th id (counting from 0) of a request's payload, read and put back: when it may be a
    /// phantom's or an item's one holds, it is kept for <see cref="RefusedPostfix"/>. ACE handles the
    /// request in any case, as it handles one naming an id it has no object for (a phantom is none of
    /// its objects): it ends the player's move to where it was going and the use the client waits on,
    /// returns an item offered, ends a missile attack (a melee attack already under way goes on), and
    /// queues a cast during a windup, which fails for want of a target when its turn comes. True, for
    /// ACE to run.
    /// </summary>
    private static bool Refused(ClientMessage message, Session session, int n, string what)
    {
        naming = 0;
        var r = R;
        if (r is null || message is null || session?.Player is null)
            return true;
        try
        {
            var reader = message.Payload;
            var start = reader.BaseStream.Position;
            try
            {
                for (var i = 0; i < n; i++)
                    reader.ReadUInt32();
                var target = reader.ReadUInt32();
                if (Phantoms(target))
                    naming = target;
            }
            finally
            {
                reader.BaseStream.Position = start;
            }
        }
        catch (Exception e)
        {
            r.Fault(what, e);
        }
        return true;
    }

    /// <summary>
    /// After ACE handled a request that names a phantom its player's client holds (or an item one holds),
    /// as for an id it has no object for: the player is told that player is on another world.
    /// </summary>
    public static void RefusedPostfix(Session __1)
    {
        var (r, target) = (R, naming);
        naming = 0;
        if (r is null || target == 0 || __1?.Player is not { } player)
            return;
        try
        {
            r.World.RefusePhantom(player.Guid.Full, target);
        }
        catch (Exception e)
        {
            r.Fault("a request naming a player of another world", e);
        }
    }

    /// <summary>
    /// Before `ControlHandler.ControlResponse` (`Object_SendForceObjdesc`, `0xF6EA`), a client's request to
    /// be sent again an object it lacks: for a player of another world its client holds (or an item one
    /// holds), that player is created afresh for it, with what it holds. Anything else is ACE's. On the
    /// world thread.
    /// </summary>
    public static bool ResendPrefix(ClientMessage __0, Session __1)
    {
        var r = R;
        if (r is null || __0 is null || __1?.Player is not { } player)
            return true;
        try
        {
            var reader = __0.Payload;
            var start = reader.BaseStream.Position;
            uint target;
            try
            {
                target = reader.ReadUInt32();
            }
            finally
            {
                reader.BaseStream.Position = start;
            }
            return !Phantoms(target) || !r.World.Resend(player.Guid.Full, target);
        }
        catch (Exception e)
        {
            r.Fault("sending a player of another world again", e);
            return true;
        }
    }

    /// <summary>Whether an id may be a phantom's: a stand-in id, or one of the items phantoms hold.</summary>
    private static bool Phantoms(uint id) => StandIns.IsStandIn(id) || StandIns.IsHeld(id);

    /// <summary>
    /// Before `GameActionUseItem.Handle` (`Inventory_UseEvent`, `0x0036`). While the player trades, ACE's
    /// handler fails on an id it has no object for (it asks the object it did not find whether it is being
    /// traded), and the client is answered nothing: for one that may be a phantom it is answered here as ACE
    /// answers any other use of an object it does not find, its move ended and the use done.
    /// </summary>
    public static bool UsePrefix(ClientMessage __0, Session __1)
    {
        Refused(__0, __1, 0, "using a player of another world");
        if (naming == 0 || __1?.Player is not { IsTrading: true, PKLogout: false } player)
            return true;
        try
        {
            player.StopExistingMoveToChains();
            player.SendUseDoneEvent();
            return false;
        }
        catch (Exception e)
        {
            R?.Fault("using a player of another world", e);
            return true;
        }
    }

    /// <summary>Before `GameActionUseWithTarget.Handle` (`Inventory_UseWithTargetEvent`, `0x0035`): the target is the second id.</summary>
    public static bool UseWithTargetPrefix(ClientMessage __0, Session __1) => Refused(__0, __1, 1, "using something on a player of another world");

    /// <summary>Before `GameActionGiveObjectRequest.Handle` (`Inventory_GiveObjectRequest`, `0x00CD`).</summary>
    public static bool GivePrefix(ClientMessage __0, Session __1) => Refused(__0, __1, 0, "a gift to a player of another world");

    /// <summary>
    /// Before `GameActionIdentifyObject.Handle` (`Item_Appraise`, `0x00C8`): a player of another
    /// world is answered with an appraisal of what its world shares of it.
    /// </summary>
    public static bool AppraisePrefix(ClientMessage __0, Session __1)
    {
        var r = R;
        if (r is null || __0 is null || __1?.Player is not { } player)
            return true;
        try
        {
            var reader = __0.Payload;
            var start = reader.BaseStream.Position;
            uint target;
            try
            {
                target = reader.ReadUInt32();
            }
            finally
            {
                reader.BaseStream.Position = start;
            }
            if (!Phantoms(target) || !r.World.AppraisePhantom(player.Guid.Full, target))
                return true;
            LetGo(player);
            return false;
        }
        catch (Exception e)
        {
            r.Fault("appraising a player of another world", e);
            return true;
        }
    }

    /// <summary>Before `GameActionTargetedMeleeAttack.Handle` (`Combat_TargetedMeleeAttack`, `0x0008`).</summary>
    public static bool MeleePrefix(ClientMessage __0, Session __1) => Refused(__0, __1, 0, "attacking a player of another world");

    /// <summary>Before `GameActionTargetedMissileAttack.Handle` (`Combat_TargetedMissileAttack`, `0x000A`).</summary>
    public static bool MissilePrefix(ClientMessage __0, Session __1) => Refused(__0, __1, 0, "shooting at a player of another world");

    /// <summary>Before `GameActionMagicCastTargetedSpell.Handle` (`Magic_CastTargetedSpell`, `0x004A`).</summary>
    public static bool CastPrefix(ClientMessage __0, Session __1) => Refused(__0, __1, 0, "casting at a player of another world");

    /// <summary>Before `GameActionOpenTradeNegotiations.Handle` (`Trade_OpenTradeNegotiations`, `0x01F6`).</summary>
    public static bool TradePrefix(ClientMessage __0, Session __1) => Refused(__0, __1, 0, "trading with a player of another world");

    /// <summary>Before `GameActionFellowshipRecruit.Handle` (`Fellowship_Recruit`, `0x00A5`).</summary>
    public static bool RecruitPrefix(ClientMessage __0, Session __1) => Refused(__0, __1, 0, "recruiting a player of another world");

    /// <summary>Before `GameActionAllegianceSwearAllegiance.Handle` (`Allegiance_SwearAllegiance`, `0x001D`).</summary>
    public static bool SwearPrefix(ClientMessage __0, Session __1) => Refused(__0, __1, 0, "swearing to a player of another world");

    /// <summary>
    /// What ACE keeps of what the player selected and examined last is let go, as it is when the player
    /// selects something ACE has no creature for: its operators' commands act on it, and would act on what
    /// was selected before a player of another world.
    /// </summary>
    private static void LetGo(Player player)
    {
        player.HandleActionQueryHealth(0);
        player.HandleActionQueryItemMana(0);
        player.HandleActionIdentifyObject(0);
    }

    /// <summary>
    /// Before `GameActionQueryHealth.Handle` (`Combat_QueryHealth`, `0x01BF`), sent when a player
    /// selects anything: the network hears what is selected, and a player of another world is answered
    /// at full health, what was selected before it let go.
    /// </summary>
    public static bool HealthPrefix(ClientMessage __0, Session __1)
    {
        var r = R;
        if (r is null || __0 is null || __1?.Player is not { } player)
            return true;
        try
        {
            var reader = __0.Payload;
            var start = reader.BaseStream.Position;
            uint target;
            try
            {
                target = reader.ReadUInt32();
            }
            finally
            {
                reader.BaseStream.Position = start;
            }
            if (!r.World.Selected(player.Guid.Full, target))
                return true;
            LetGo(player);
            __1.Network.EnqueueSend(new GameEventUpdateHealth(__1, target, 1.0f));
            return false;
        }
        catch (Exception e)
        {
            r.Fault("selecting a player of another world", e);
            return true;
        }
    }

    /// <summary>The one-shot motions a motion lists, as the network carries them (an emote, a wave), each with its speed when it is not 1.</summary>
    private static List<PhaseAction> Begun(IEnumerable<ACE.Server.Network.Structure.MotionItem>? items)
    {
        var o = new List<PhaseAction>();
        foreach (var i in items ?? [])
            if (i is not null && i.MotionCommand != MotionCommand.Invalid)
                o.Add(new PhaseAction((uint)i.MotionCommand, i.Speed != 1 ? i.Speed : null));
        return o;
    }

    /// <summary>A stance a motion names, or the one ACE keeps for the player when it names none.</summary>
    private static MotionStance StanceOr(MotionStance stance, Player player) =>
        stance is MotionStance.Invalid || (uint)stance == 0 ? player.CurrentMotionState?.Stance ?? MotionStance.NonCombat : stance;

    // Which thread each of these runs on, as ACE calls it. The world thread, where a client's messages
    // are taken: a movement (Player.BroadcastMovement, which only GameActionMoveToState calls), a jump
    // and a position message, and what a player says. Any thread of ACE's landblock groups, several at
    // once, or the world thread: a motion, an effect, a sound or a look the world broadcasts, and a
    // teleport, whoever starts them. The network only writes those down (NetworkWorld.PhaseGuard.cs).

    /// <summary>
    /// After `Player.BroadcastMovement`, which shows the players around how the player's own keys
    /// move it: where its client said it is, and whether it stands on the ground there; that motion;
    /// and the one-shot motions it began. On the world thread.
    /// </summary>
    public static void MovementPostfix(Player __instance, ACE.Server.Network.Structure.MoveToState __0)
    {
        var r = R;
        if (r is null || __instance is null)
            return;
        try
        {
            if (!__instance.Teleporting && __0?.Position is { } at)
                r.World.Reported(__instance.Guid.Full, AceHost.PlaceFrom(at), __0.Contact);
            if (__instance.CurrentMovementData?.Invalid?.State is { } st)
                r.World.MotionShown(__instance.Guid.Full, AceHost.MotionFrom(StanceOr(st.CurrentStyle, __instance), st.ForwardCommand,
                    st.ForwardSpeed, st.SidestepCommand, st.SidestepSpeed, st.TurnCommand, st.TurnSpeed), Begun(st.Commands));
        }
        catch (Exception e)
        {
            r.Fault("the motions of a player for phasing", e);
        }
    }

    /// <summary>
    /// After `WorldObject.EnqueueBroadcastMotion`, which every motion the world plays for a player
    /// goes through (an emote, a stance, a cast's windups and its gesture, which ACE shows without
    /// keeping it as the player's motion): the motion as it went out, and the one-shot motions it
    /// lists. A move to a place or an object (to use an item) is no motion of its own: the player
    /// stands, in its stance, and is followed by its places. On any thread.
    /// </summary>
    public static void MotionPostfix(WorldObject __instance, ACE.Server.Entity.Motion __0)
    {
        var r = R;
        if (r is null || __instance is not Player player || __0 is null)
            return;
        try
        {
            if (__0.MovementType != MovementType.Invalid)
                r.World.MovedToSomething(player.Guid.Full, (uint)StanceOr(__0.Stance, player));
            else if (__0.MotionState is { } state)
                r.World.MotionShown(player.Guid.Full, AceHost.MotionFrom(StanceOr(__0.Stance, player), state.ForwardCommand, state.ForwardSpeed,
                    state.SidestepCommand, state.SidestepSpeed, state.TurnCommand, state.TurnSpeed), Begun(state.Commands));
        }
        catch (Exception e)
        {
            r.Fault("the motions of a player for phasing", e);
        }
    }

    /// <summary>
    /// After `Player.Teleport`, which puts a player somewhere (a portal, a recall, a lifestone, an
    /// operator's command), unless ACE put the teleport off (it clears a fog first, and comes back):
    /// the player is gone from where it was. On any thread.
    /// </summary>
    public static void TeleportPostfix(Player __instance)
    {
        var r = R;
        if (r is null || __instance is not { Teleporting: true })
            return;
        try
        {
            r.World.WasPut(__instance.Guid.Full);
        }
        catch (Exception e)
        {
            r.Fault("a player's teleport for phasing", e);
        }
    }

    /// <summary>The jump message's length before the place it leaves the ground from: the power bar's extent and the velocity.</summary>
    private const int JumpPlaceAt = 16;

    /// <summary>
    /// Before `GameActionJump.Handle` (`Movement_Jump`, `0xF61B`): where the client says the player
    /// leaves the ground, the full position after the extent and the velocity, which ACE does not
    /// read. The payload is read and put back. On the world thread.
    /// </summary>
    public static void JumpPrefix(ClientMessage __0, Session __1)
    {
        var r = R;
        if (r is null || __0 is null || __1?.Player is not { } player)
            return;
        try
        {
            var reader = __0.Payload;
            var start = reader.BaseStream.Position;
            if (reader.BaseStream.Length - start < JumpPlaceAt + 32)
                return;
            PhasePlace place;
            try
            {
                reader.BaseStream.Position = start + JumpPlaceAt;
                var cell = reader.ReadUInt32();
                float x = reader.ReadSingle(), y = reader.ReadSingle(), z = reader.ReadSingle();
                float w = reader.ReadSingle(), qx = reader.ReadSingle(), qy = reader.ReadSingle(), qz = reader.ReadSingle();
                place = new PhasePlace(cell, x, y, z, PhaseWire.HeadingOf(w, qx, qy, qz));
            }
            finally
            {
                reader.BaseStream.Position = start;
            }
            r.World.TookOff(player.Guid.Full, place);
        }
        catch (Exception e)
        {
            r.Fault("a player's takeoff for phasing", e);
        }
    }

    /// <summary>
    /// After `GameActionAutonomousPosition.Handle` (`Movement_AutonomousPosition`, `0xF753`): where
    /// the client said the player is, which ACE has set aside for the player's next physics step, and
    /// whether it stands on the ground there (after a jump, its landing). A client says where it is
    /// while it moves only here, about once a second, and at once on landing and at a new cell. On the
    /// world thread.
    /// </summary>
    public static void AutonomousPositionPostfix(Session __1)
    {
        var r = R;
        if (r is null || __1?.Player is not { Teleporting: false, RequestedLocation: { } at } player)
            return;
        try
        {
            r.World.Reported(player.Guid.Full, AceHost.PlaceFrom(at), player.LastContact);
        }
        catch (Exception e)
        {
            r.Fault("a player's footing for phasing", e);
        }
    }

    /// <summary>After `PlayerManager.SwitchPlayerFromOfflineToOnline`, for phasing: a character entered the world, its client holding no phantom.</summary>
    public static void EnteredWorldPostfix(Player __0, bool __result)
    {
        var r = R;
        if (r is null || !__result || __0 is null)
            return;
        try
        {
            r.World.EnteredWorld(__0.Guid.Full);
        }
        catch (Exception e)
        {
            r.Fault("a login for phasing", e);
        }
    }

    /// <summary>After `PlayerManager.SwitchPlayerFromOnlineToOffline`, for phasing: a character left the world, and is seen elsewhere no more.</summary>
    public static void LeftWorldPostfix(Player __0, bool __result)
    {
        var r = R;
        if (r is null || !__result || __0 is null)
            return;
        try
        {
            r.World.LeftWorld(__0.Guid.Full);
        }
        catch (Exception e)
        {
            r.Fault("a logout for phasing", e);
        }
    }

    /// <summary>After `Player.HandleActionJump`: the velocity the player left the ground with, as ACE's physics has it now. On the world thread.</summary>
    public static void JumpPostfix(Player __instance)
    {
        var r = R;
        if (r is null || __instance?.PhysicsObj is not { } physics)
            return;
        try
        {
            var v = physics.Velocity;
            r.World.Jumped(__instance.Guid.Full, new PhaseVelocity(v.X, v.Y, v.Z));
        }
        catch (Exception e)
        {
            r.Fault("a player's jump for phasing", e);
        }
    }

    /// <summary>
    /// After `WorldObject.EnqueueBroadcast(bool, params GameMessage[])`: the effects, the sounds and
    /// the new looks among what went to the players around. On any thread.
    /// </summary>
    public static void BroadcastPostfix(GameMessage[] __1) => Played(__1);

    /// <summary>After `WorldObject.EnqueueBroadcast(List&lt;Player&gt;, bool, params GameMessage[])`: as <see cref="BroadcastPostfix"/>.</summary>
    public static void BroadcastExceptPostfix(GameMessage[] __2) => Played(__2);

    /// <summary>After `WorldObject.EnqueueBroadcast(GameMessage, float, ChatMessageType?)`: as <see cref="BroadcastPostfix"/>.</summary>
    public static void BroadcastNearPostfix(GameMessage __0)
    {
        if (Plays(__0))
            Played([__0]);
    }

    /// <summary>Whether a message plays an effect or a sound on an object, or shows a new look of it.</summary>
    private static bool Plays(GameMessage? m) => m is GameMessageScript or GameMessageSound or GameMessageObjDescEvent;

    /// <summary>
    /// Each effect (`Effects_PlayScriptType`) and sound (`Effects_SoundEvent`) among `messages` that
    /// plays on a player, and each new look (`Item_ObjDescEvent`) of one. Every broadcast of every
    /// creature comes through here: while no other world sees any of this one's players, there is
    /// nothing to read.
    /// </summary>
    private static void Played(GameMessage[]? messages)
    {
        var r = R;
        if (r is null || messages is null || !r.World.AnySeenElsewhere)
            return;
        foreach (var m in messages)
        {
            if (!Plays(m))
                continue;
            try
            {
                if (!m.Data.TryGetBuffer(out var data))
                    continue;
                if (PhantomMessages.ReadPlayed(data.AsSpan(0, (int)m.Data.Length)) is not { } played || !StandIns.MayBePlayer(played.Object))
                    continue;
                switch (played.Opcode)
                {
                    case PhantomOpcodes.PlayScript:
                        r.World.EffectPlayed(played.Object, new PhaseEffect(played.Type, played.Value));
                        break;
                    case PhantomOpcodes.Sound:
                        r.World.SoundPlayed(played.Object, new PhaseSound(played.Type, played.Value));
                        break;
                    default:
                        r.World.LookChanged(played.Object);
                        break;
                }
            }
            catch (Exception e)
            {
                r.Fault("an effect on a player for phasing", e);
            }
        }
    }

    /// <summary>After `Player.HandleActionTalk`: what the player said aloud, as ACE let it through. On the world thread, as the two after it.</summary>
    public static void TalkPostfix(Player __instance, string __0) => Said(__instance, PhaseSpeech.Say, __0);

    /// <summary>After `Player.HandleActionEmote`: the player's text emote.</summary>
    public static void EmotePostfix(Player __instance, string __0) => Said(__instance, PhaseSpeech.Emote, __0);

    /// <summary>After `Player.HandleActionSoulEmote`: the player's soul emote, which ACE shows nobody of an Olthoi kept from talking.</summary>
    public static void SoulEmotePostfix(Player __instance, string __0)
    {
        if (__instance is { IsOlthoiPlayer: true, NoOlthoiTalk: false })
            return;
        Said(__instance, PhaseSpeech.SoulEmote, __0);
    }

    private static void Said(Player? player, PhaseSpeech how, string? text)
    {
        var r = R;
        if (r is null || player is null || text is null || player.IsGagged)
            return;
        try
        {
            r.World.LocalSaid(player.Guid.Full, how, text);
        }
        catch (Exception e)
        {
            r.Fault("a player's local line for phasing", e);
        }
    }

    // ---- names ---------------------------------------------------------------------------------

    /// <summary>Before `CharacterHandler.CharacterCreateEx`: a new character's name may not hold `@`.</summary>
    public static bool CharacterCreatePrefix(ClientMessage __0, Session __1)
    {
        var r = R;
        if (r is null)
            return true;
        try
        {
            var reader = __0.Payload;
            var start = reader.BaseStream.Position;
            var info = new CharacterCreateInfo();
            try
            {
                info.Unpack(reader);
            }
            finally
            {
                reader.BaseStream.Position = start;
            }
            if (info.Name is null || !info.Name.Contains(Address.Separator))
                return true;
            __1.Network.EnqueueSend(new GameMessageCharacterCreateResponse(CharacterGenerationVerificationResponse.NameBanned,
                default(ObjectGuid), ""));
            return false;
        }
        catch (Exception e)
        {
            r.Fault("a character's creation", e);
            return true;
        }
    }

    /// <summary>Before `AdminCommands.HandleRename`: a new name may not hold `@`.</summary>
    public static bool RenamePrefix(Session __0, string[] __1)
    {
        var r = R;
        if (r is null || __1 is null)
            return true;
        try
        {
            var joined = string.Join(" ", __1);
            var comma = joined.IndexOf(',');
            if (comma < 0 || !joined[(comma + 1)..].Contains(Address.Separator))
                return true;
            NetCommands.Output(__0, "Error, cannot rename: a character's name may not hold @.");
            return false;
        }
        catch (Exception e)
        {
            r.Fault("a rename", e);
            return true;
        }
    }
}
