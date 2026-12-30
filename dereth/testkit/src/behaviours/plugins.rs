//! Plugins: what a plugin can hear, do and show through the client's plugin host, and the limits
//! the host holds it to.
//!
//! Every row here is this client's own rule (the host is an addition to retail, published as a
//! divergence), and each is asserted by running one of the spec's conformance cases
//! (`docs/plugins/conformance/`) over a replayed recording, with no data file. The
//! `plugins.chat-lines` rows are the exception: each is a line the final retail client prints, in
//! its words and its type, as a plugin reads it.

// `behaviour!` is `#[macro_export]`ed by `mod.rs` above this module's declaration, so it is in
// textual scope here and needs no import.
use super::{Behaviour, Evidence, Tier, RETAIL, THIS_CLIENT, TOOLING};

/// This subject's rows, in id order.
pub static ROWS: &[Behaviour] = &[
    behaviour! {
        id: "plugins.actions.a-cast-behind-a-pickup-in-a-stance-goes-when-the-server-lets-the-character-go",
        says: "In a stance where the character's pickup plays longer than at peace, a cast behind the \
               pickup goes once the item has arrived and as long again as the pickup plays at peace \
               (read from the character's motion table), before the character has stood up, and \
               is not refused.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-PICKUP-SERVER-LETS-GO"),
        station: "dereth-testkit::cpu::plugins::pace::scenario_a_cast_behind_a_pickup_in_the_magic_stance_goes_when_the_server_lets_go",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-cast-behind-a-pickup-waits-for-the-characters-pickup-to-end",
        says: "A cast asked for while an item is taken from a corpse waits until the character has \
               stood up from the pickup (or the server has let it go), not only until the item has \
               arrived, and is not refused as too busy; the client reads the pickup's end from the \
               character's own motion.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-PICKUP-CAST-WAITS"),
        station: "dereth-testkit::cpu::plugins::pace::scenario_a_cast_behind_a_pickup_waits_for_the_pickup_to_end",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-cast-behind-one-refused-after-its-windup-waits-for-the-servers-second-end",
        says: "A server that refuses a cast once the character has said its words (the target went out \
               of reach, or the spell can't be cast there) ends it twice: with the refusal, and with \
               no error when the character's motion is over. The next busy-gated action waits for \
               that second end, so no cast is answered by the end of the one before it, and goes \
               after two seconds when none comes. One refused before the words holds nothing up; a \
               wielded caster's own spell, which has no words, is always waited for.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CAST-SECOND-END"),
        station: "dereth-testkit::cpu::plugins::scenario_a_cast_behind_one_refused_after_its_windup_waits_for_the_servers_second_end",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-cast-the-server-refuses-in-words-fails-with-them",
        says: "A cast the server refuses fails its promise though the server acknowledges it with no \
               error: refused in words, as a transient line before the character says the spell's \
               words, it fails with the server's words, and so does a wielded caster's own spell; \
               refused with an error in the same frame as the acknowledgement, it fails with the \
               error. A transient line that comes once the character has said the spell's words, and \
               the word that the character linked with a lifestone or a portal, fail no cast.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CAST-REFUSED-IN-WORDS"),
        station: "dereth-testkit::cpu::plugins::scenario_a_cast_the_server_refuses_in_words_fails_with_them",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-click-loots-a-corpse-one-awaited-request-at-a-time",
        says: "A click on a plugin's button starts a loot: the corpse is opened, only the item the \
               loot profile cannot decide from what every client sees is appraised, and each \
               item kept is moved to the pack only after the one before it has arrived.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LOOT"),
        station: "dereth-testkit::cpu::plugins::scenario_a_click_loots_a_corpse_one_awaited_request_at_a_time",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-craft-question-about-a-plugins-own-combine-is-its-alone-to-answer",
        says: "The server's craft question about a combine a plugin sent goes to that plugin alone, as \
               craft.confirm with the chance the server gives, and act.confirm answers it; no other \
               plugin may answer it, one unanswered for ten seconds is answered No, and a question \
               about the player's own combine is left to the player.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CRAFT-CONFIRM"),
        station: "dereth-testkit::cpu::plugins::crafting::scenario_a_craft_question_about_a_plugins_own_combine_is_its_alone_to_answer",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-fellowship-leadership-the-client-would-not-send-fails-naming-the-check-that-stopped-it",
        says: "A plugin's fellowship leadership the client's own checks would not send fails at \
               once as \"refused by the client\" with nothing sent, naming the check that stopped \
               it: with the character in no fellowship, \"(not in a fellowship)\"; of the \
               character itself, \"(the character itself)\"; of one not in the character's \
               fellowship, \"(not a member)\".",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-FELLOWSHIP-LEADERSHIP"),
        station: "dereth-testkit::cpu::plugins::scenario_a_fellowship_leadership_the_client_would_not_send_fails_naming_the_check_that_stopped_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-fellowship-recruit-the-client-would-not-send-fails-naming-the-check-that-stopped-it",
        says: "A plugin's fellowship recruit the client's own checks would not send fails at once \
               as \"refused by the client\" with nothing sent, naming the check that stopped it: \
               with the character in no fellowship, \"(not in a fellowship)\"; of a target the \
               client does not know as a player, whether out of sight or one the world holds that \
               is not a player, \"(not a player)\".",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-FELLOWSHIP-RECRUIT"),
        station: "dereth-testkit::cpu::plugins::scenario_a_fellowship_recruit_the_client_would_not_send_fails_naming_the_check_that_stopped_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-friend-add-of-a-name-no-character-has-fails-with-the-servers-words",
        says: "A plugin's friend add of a name no character has fails with the server's own \
               words, \"refused (That character does not exist.)\", whether the server says them \
               in a transient line, as the game's own server did, or in a chat line of the default \
               type. An add of the character itself fails the same way, with the chat line \
               \"Sorry, but you can't be friends with yourself.\". The same words with no add \
               out settle nothing, and another transient line while an add is out does not \
               settle it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-FRIEND-UNKNOWN"),
        station: "dereth-testkit::cpu::plugins::scenario_a_friend_add_of_a_name_no_character_has_fails_with_the_servers_words",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-give-to-an-object-the-world-does-not-hold-is-refused-and-the-item-stays",
        says: "A plugin's give to an object the world does not hold is refused by the server, which \
               says the target is not found and that the item's move failed, with no reason: the give \
               fails as refused, the item stays in the pack, and the same item given to an object \
               the world holds goes.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-GIVE-ABSENT"),
        station: "dereth-testkit::cpu::plugins::scenario_a_give_to_an_object_the_world_does_not_hold_is_refused_and_the_item_stays",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-plugin-asks-the-world-what-its-items-make-once-a-second-at-most",
        says: "A plugin's craft.recipes asks a world that offered recipe answers what the character's \
               own items make used on one another, and settles with each recipe's product, chance \
               and losses; a world that offered none is asked nothing, an item not the \
               character's is refused, and one plugin asks at most once a second.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CRAFT-RECIPES"),
        station: "dereth-testkit::cpu::plugins::crafting::scenario_a_plugin_asks_the_world_what_its_items_make_once_a_second_at_most",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-plugin-changes-the-shortcut-bar-only-after-the-players-gesture",
        says: "The shortcut bar is the character's own: a plugin's change without the player's \
               gesture is refused, and after one an object goes into a slot as the player's drop \
               there would put it, and a slot is emptied, each settled when the bar shows it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SHORTCUTS"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_changes_the_shortcut_bar_only_after_the_players_gesture",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-plugin-closes-the-container-it-opened-and-clears-the-selection",
        says: "A plugin closes the corpse or chest that is open, as the window's close button \
               closes it, and clears the selection, as the Escape key clears it; each settles \
               once the client shows it. Closing when none is open, or naming another, fails at \
               the call.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CLOSE-AND-CLEAR"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_closes_the_container_it_opened_and_clears_the_selection",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-plugin-keeps-its-fellows-vitals-live-until-none-wants-them",
        says: "A plugin can want its fellows' vitals live whatever pages are open. The server is \
               asked for them each time a plugin says it wants them, at most once a second for \
               all of them, again each time a character enters the world, and told to stop when \
               the last wants them no more or stops. The fellowship page's own want is kept \
               apart: its closing stops nothing while a plugin wants them, and a plugin's end \
               stops nothing while the page is open.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-FELLOWSHIP-WATCH"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_keeps_its_fellows_vitals_live_until_none_wants_them",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-plugin-reads-a-vendors-terms-and-hears-its-list-change",
        says: "A plugin reads the open vendor's terms: its name, what it charges and pays as \
               multiples of an item's value, the item it takes as payment with what the character \
               can pay, what it buys, and each stock row's amount (unlimited said so); after a \
               purchase the vendor's list sent again is heard as a change, not another opening, \
               with less of a finite row and the currency spent.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-VENDOR-TERMS"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_reads_a_vendors_terms_and_hears_its_list_change",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-plugin-reads-the-shortcut-bar-hears-it-change-and-uses-a-slot-without-a-gesture",
        says: "A plugin reads what each slot of the game's shortcut bar holds, its object's name \
               and icon, and is told whenever that changes; it uses what a slot holds as it uses \
               an object, with no gesture needed. An empty slot, or one out of 1 to 18, fails at \
               the call.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TOOLBAR"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_reads_the_shortcut_bar_hears_it_change_and_uses_a_slot_without_a_gesture",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-plugins-appraisals-go-out-together-and-hold-up-no-cast",
        says: "Actions the server answers without holding the character busy (an appraisal, a \
               selection, an answer to a question) go out on the frame they are asked for, past \
               anything still awaiting its answer: five appraisals asked together go out together, \
               and a cast asked for after an appraisal goes out with it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-IMMEDIATE-ACTIONS"),
        station: "dereth-testkit::cpu::plugins::pace::scenario_a_plugins_appraisals_go_out_together_and_hold_up_no_cast",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-plugins-selection-waits-for-what-goes-at-the-selection",
        says: "A selection a plugin asks for after an action that goes at whatever is selected \
               waits for it: while the plugin's attack is out its selection of another monster is \
               not made, and is made once the attack is answered; behind a cast naming no target \
               that waits its turn, it waits until the cast has gone at what was selected.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SELECTION-WAITS"),
        station: "dereth-testkit::cpu::plugins::pace::scenario_a_plugins_selection_waits_for_what_goes_at_the_selection",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-question-after-a-plugins-own-give-or-use-is-its-alone-to-answer",
        says: "The server's Yes/No question, or its question before an augmentation is used, that \
               follows a give or a use a plugin sent, with nothing else given or used since, goes to \
               that plugin alone as game.confirm, and act.confirm answers it; no other plugin may \
               answer it, one unanswered for ten seconds is answered No, and a question after the \
               player's own give or use is left to the player.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-ACT-CONFIRM"),
        station: "dereth-testkit::cpu::plugins::questions::scenario_a_question_after_a_plugins_own_give_or_use_is_its_alone_to_answer",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-refusal-of-something-the-character-said-settles-no-action",
        says: "A plugin action's promise settles on the answer to that action, never on whichever \
               message comes next: a refusal of something the character said (a tell to someone not \
               there, a channel, a chat emote, a squelch, being gagged or away) settles no action, \
               and a refusal naming an object settles only an action on that object. After a vendor's \
               window closes, a tell's refusal arriving while a buy, a use and a give wait for their \
               answers leaves each to end as the server answers it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-STRAY-REFUSAL"),
        station: "dereth-testkit::cpu::plugins::scenario_a_refusal_of_something_the_character_said_settles_no_action",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-refusal-of-the-action-itself-fails-it-with-its-reason",
        says: "A refusal of the action itself still fails its promise, with the reason the server \
               gave: a buy refused naming the item bought, or refused whole as a failed save of the \
               character with the reason in its acknowledgement; a sale refused naming the item sold; \
               a use on a target refused naming the target; a trade add refused naming the item; and \
               a cast refused outright.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-OWN-REFUSAL"),
        station: "dereth-testkit::cpu::plugins::scenario_a_refusal_of_the_action_itself_fails_it_with_its_reason",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-second-pickup-waits-for-the-characters-first-pickup-to-end",
        says: "A second item taken from a corpse behind the first waits until the character has stood \
               up from the first pickup.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-PICKUP-SECOND-WAITS"),
        station: "dereth-testkit::cpu::plugins::pace::scenario_a_second_pickup_waits_for_the_first_to_end",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-skill-is-trained-only-after-the-players-gesture-at-its-price-in-credits",
        says: "Training an untrained skill is a character's advancement: a plugin's call without \
               the player's gesture is refused, and after one it sends the training at the skill's \
               price in skill credits; a skill the character has trained, or doesn't have, fails \
               at the call.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TRAIN-SKILL"),
        station: "dereth-testkit::cpu::plugins::scenario_a_skill_is_trained_only_after_the_players_gesture_at_its_price_in_credits",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-teleport-notice-leaves-a-use-to-its-own-answer",
        says: "A teleport notice leaves the plugin's use pending until its own answer arrives. A \
               portal's refusal for traveling too soon still fails the use.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-PORTAL-NOTICE"),
        station: "dereth-testkit::cpu::plugins::scenario_a_teleport_notice_leaves_a_use_to_its_own_answer",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.a-trade-and-a-salvage-end-at-the-servers-word",
        says: "A plugin's sale and purchase at an open vendor end when the vendor shows its wares \
               again, five of a stackable bought being five (the stack size the vendor's list \
               gives a stock row is given it first); a salvage ends when the items have left the \
               pack for bags of their material; a loot profile's salvage combining reads as its \
               ranges.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TRADE-SALVAGE"),
        station: "dereth-testkit::cpu::plugins::scenario_a_trade_and_a_salvage_end_at_the_servers_word",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.actions-out-together-each-settle-once-as-their-answers-come",
        says: "Actions out together each settle once, as their own answers come: an appraisal never \
               answered times out without holding up the one asked for after it, which settles \
               first, and two selections asked for together both settle.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-ACTION-ANSWER-ORDER"),
        station: "dereth-testkit::cpu::plugins::pace::scenario_actions_out_together_each_settle_once_as_their_answers_come",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.actions-the-server-is-busy-with-go-one-at-a-time",
        says: "Actions the server holds the character busy for, or refuses while it is, go one at a \
               time: a second use waits until the first is answered, and a cast asked for while an \
               item is taken from a corpse waits until the item has arrived.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-BUSY-GATED-ACTIONS"),
        station: "dereth-testkit::cpu::plugins::pace::scenario_actions_the_server_is_busy_with_go_one_at_a_time",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.an-appraisal-during-a-pickup-goes-at-once",
        says: "An appraisal asked for during a pickup goes out on the frame it is asked for, while the \
               character stoops for the item and while it rises.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-PICKUP-APPRAISAL"),
        station: "dereth-testkit::cpu::plugins::pace::scenario_an_appraisal_during_a_pickup_goes_at_once",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.an-appraisal-settles-its-promise-with-what-it-told",
        says: "A plugin's appraisal settles once the client has the answer, with what the appraisal \
               told, every plugin listening hears that the item was appraised, and an appraisal \
               nobody answers fails after its time runs out.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-APPRAISE"),
        station: "dereth-testkit::cpu::plugins::scenario_an_appraisal_settles_its_promise_with_what_it_told",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.an-item-moved-into-a-container-goes-to-the-place-its-slot-names-counting-from-one",
        says: "items.move's slot counts a container's places from 1: slot 1 sends the move to the \
               first place, a later slot to the place after it, no slot to the first place, and a \
               slot of 0 fails at the call.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-ITEMS-MOVE-SLOT"),
        station: "dereth-testkit::cpu::plugins::scenario_an_item_moved_into_a_container_goes_to_the_place_its_slot_names_counting_from_one",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.an-item-used-on-a-target-sends-one-use-with-target-and-a-wielded-caster-stays-in-hand",
        says: "A plugin's use of an item on a target is the game interface's use of one item on \
               another for plugins: the target taken for the use without changing the player's \
               selection, one use-with-target request (Inventory_UseWithTargetEvent) sent at once \
               and the action settled at the server's acknowledgement. A wielded item is used as \
               the targeted use's second click, so a caster's own spell is cast and the caster \
               stays in hand where a plain use would put it in the pack; an item used on what it \
               does not take is refused by the client with nothing sent.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-USE-ON"),
        station: "dereth-testkit::cpu::plugins::scenario_an_item_used_on_a_target_sends_one_use_with_target_and_a_wielded_caster_stays_in_hand",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.with-no-body-a-cast-behind-a-pickup-goes-when-the-item-arrives",
        says: "A client with no body for the character has no motion to read: a cast behind a pickup \
               goes when the item arrives.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-PICKUP-NO-BODY"),
        station: "dereth-testkit::cpu::plugins::pace::scenario_with_no_body_a_cast_behind_a_pickup_goes_when_the_item_arrives",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.actions.without-a-gesture-an-action-needs-its-domain-and-the-worlds-leave",
        says: "An action a plugin takes on its own needs the world's leave for its kind of \
               automation, and one the world denies is refused with a gesture too; a character's \
               advancement never happens without the player; and for half a minute after the \
               player types one of its commands its actions follow the player.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-GESTURES"),
        station: "dereth-testkit::cpu::plugins::scenario_without_a_gesture_an_action_needs_its_domain_and_the_worlds_leave",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.audio.a-host-without-sound-does-not-offer-audio-play",
        says: "A host without sound does not offer audio.play: a plugin reads that it is not there, \
               and a call is an error naming it, which plays nothing.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-AUDIO-WITHOUT"),
        station: "dereth-testkit::cpu::plugins::audio::scenario_a_host_without_sound_does_not_offer_audio_play",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.audio.a-plugin-plays-a-game-sound-or-a-file-of-its-package-at-a-volume",
        says: "A plugin whose manifest names audio.play plays one of the game's sounds by its id \
               and a WAV file of its package by its path, each once, at the volume it gives, 1 \
               when it gives none; the call answers nothing.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-AUDIO-PLAY"),
        station: "dereth-testkit::cpu::plugins::audio::scenario_a_plugin_plays_a_game_sound_or_a_file_of_its_package_at_a_volume",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.audio.a-plugin-plays-sounds-only-when-its-manifest-names-audio-play",
        says: "A plugin whose manifest does not name audio.play may not play a sound: the call is \
               an error and nothing plays.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-AUDIO-UNNAMED"),
        station: "dereth-testkit::cpu::plugins::audio::scenario_a_plugin_plays_sounds_only_when_its_manifest_names_audio_play",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.audio.a-plugins-sound-reaches-the-desktops-output",
        says: "On the desktop, a plugin's play of one of the game's waves and of a WAV file it \
               ships reaches the client's mixer through its frame, and the device's block carries \
               both audibly; a desktop with no sound does not offer audio.play.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-AUDIO-DESKTOP"),
        station: "dereth-client::dat::audio::plugin_sounds::a_plugins_game_sound_and_its_own_file_reach_the_desktops_output",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.audio.a-sound-the-host-cannot-play-is-refused-and-plays-nothing",
        says: "A sound the host cannot play is refused as an error and plays nothing: a game sound \
               the data does not hold, an id that is no sound, a file the package does not hold, \
               one that is no WAV of 8- or 16-bit PCM, one longer than ten seconds, a volume \
               outside 0 to 1, and a sound that is neither an id nor a path; a plugin starts at \
               most eight sounds a second, and a second later it may play again.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-AUDIO-REFUSED"),
        station: "dereth-testkit::cpu::plugins::audio::scenario_a_sound_the_host_cannot_play_is_refused_and_plays_nothing",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.audit.the-audit-names-each-loaded-plugin-and-the-permissions-its-manifest-names",
        says: "A server that asks which plugins are running is told each loaded plugin's id and \
               version, and asked about one is told its name, authors and the permissions its \
               manifest names.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-AUDIT"),
        station: "dereth-testkit::cpu::plugins::scenario_the_audit_names_each_loaded_plugin_and_the_permissions_its_manifest_names",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.a-heal-is-its-own-domain-and-a-debuff-is-cast-once-per-target",
        says: "A Life spell cast as a heal is automated healing, which a world may allow while it denies \
               buffing; the debuffer casts a debuff on a target once until its recast time has passed.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-HEAL-DEBUFF"),
        station: "dereth-testkit::cpu::plugins::scenario_a_heal_is_its_own_domain_and_a_debuff_is_cast_once_per_target",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.a-large-vtank-meta-loads-over-a-tasks-entries",
        says: "A VTank meta too large to read or compile in one entry's time budget is read and \
               compiled over as many of a task's entries as it takes, when it is loaded inside \
               task.spawn, several of them in a frame while the plugin has spent less than a \
               quarter of the time since the last frame; anywhere else it is one entry's work.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-MET-BUDGET"),
        station: "dereth-plugin-host::lib::tests::a_large_meta_loads_and_reads_over_a_tasks_entries_within_the_budget",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.a-meta-runs-its-states-rules-on-a-timer",
        says: "A meta checks its current state's rules on a timer and runs the action of each rule whose \
               condition holds; its actions change its state and may move the character.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-META"),
        station: "dereth-testkit::cpu::plugins::scenario_a_meta_runs_its_states_rules_on_a_timer",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.a-metas-chat-capture-takes-the-colors-asked-and-its-persistent-seconds-outlast-a-stop",
        says: "A meta's chat capture with a list of chat colors (VTank's ChatMessageCapture) \
               matches only lines of those types and keeps the matched line's type in \
               capturecolor; its persistent seconds-in-state condition counts from when the state \
               was entered through a stop and a start, where the plain one counts again from the \
               start.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-META-CAPTURE-COLOR"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_a_metas_chat_capture_takes_the_colors_asked_and_its_persistent_seconds_outlast_a_stop",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.a-player-killers-automation-stops-where-the-world-says",
        says: "In a world whose policy turns automation off for player killers, a player killer's plugin \
               cannot act on its own, and still acts on the player's command.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-PK"),
        station: "dereth-testkit::cpu::plugins::scenario_a_player_killers_automation_stops_where_the_world_says",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.a-plugin-answers-the-question-after-its-own-give-or-use",
        says: "The server's Yes/No question after the plugin's own give, and its question before \
               an augmentation the plugin used, come to that plugin with what it gave to or used, \
               and act.confirm answers each once.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CONFIRM-CONFORMANCE"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_answers_the_question_after_its_own_give_or_use",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.a-plugin-crafts-by-the-worlds-recipe-answer-and-answers-its-own-craft-question",
        says: "craft.recipes fails until the world offers recipe answers, refuses an item that is not \
               the character's, then settles with the world's answer; the server's craft question \
               about the plugin's own combine comes to it with the chance, and act.confirm answers it \
               once.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CRAFT-CONFORMANCE"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_crafts_by_the_worlds_recipe_answer_and_answers_its_own_craft_question",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.a-plugin-fights-through-the-combat-controls",
        says: "A plugin enters combat through the combat toggle, swings at a target with the combat \
               window's own height and power, and returns to peace; each settles on what the \
               client saw.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-COMBAT"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_fights_through_the_combat_controls",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.a-plugin-may-answer-a-question-put-to-the-character",
        says: "A fellowship invitation, an allegiance sworn to the character and a Yes/No after the \
               player's own act come to every plugin; social.answer answers one once, whoever \
               answers first, and every plugin hears who ended it: a plugin, the player or the server.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-ANSWERS-CONFORMANCE"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_may_answer_a_question_put_to_the_character",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.a-plugins-answer-closes-the-players-box",
        says: "When a plugin answers a question put to the character, the player's box for it \
               closes, or never opens, and the server hears one answer; the player's own answer in \
               the box ends the question for the plugins.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-ANSWERS-BOX"),
        station: "dereth-client-runtime::lib::dialogs::tests::a_plugins_answer_closes_the_players_box_and_the_question_is_answered_once",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.a-vtank-meta-file-imports-and-runs-in-vtanks-order",
        says: "A VTank meta file imports as a meta checked by VTank's rule, each true rule of its \
               state running once per stay in it; its expressions, options, embedded route and meta \
               view work, and what it could not carry is listed.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-MET-IMPORT"),
        station: "dereth-testkit::cpu::plugins::scenario_a_vtank_meta_file_imports_and_runs_in_vtanks_order",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.a-vtank-meta-file-read-as-data-writes-back-as-vtank-writes-it",
        says: "A VTank meta file read as data writes back as VTank writes it, line ends, embedded                route and meta view kept, and a rule added as data runs once written and loaded.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-MET-WRITE"),
        station: "dereth-testkit::cpu::plugins::scenario_a_vtank_meta_file_read_as_data_writes_back_as_vtank_writes_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.a-watchdog-moves-a-still-meta-on",
        says: "A meta's watchdog enters its state when the character has not moved its distance in its \
               time; setting it again does not restart its clock.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-WATCHDOG"),
        station: "dereth-testkit::cpu::plugins::scenario_a_watchdog_moves_a_still_meta_on",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.an-attack-settles-on-what-the-server-does-with-it",
        says: "An attack settles on what the server does with it: the end of the attack sequence \
               after a swing, or a swing begun or ended, is a swing made; a refusal fails with its \
               code; an attack the client did not make fails at once.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-ATTACK-OUTCOMES"),
        station: "dereth-testkit::cpu::plugins::scenario_an_attack_settles_on_what_the_server_does_with_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.an-attacks-swing-goes-only-at-its-target",
        says: "An attack's swing goes only at its target: one whose target stops being the \
               selection before the swing goes out (its body went and the client's automatic \
               targeting picked another monster, or another was selected) is dropped, or \
               cancelled if it went out, and fails target_gone; it is never sent at the new \
               selection.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-ATTACK-TARGET"),
        station: "dereth-testkit::cpu::plugins::scenario_an_attacks_swing_goes_only_at_its_target",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.answering-a-question-put-to-the-character-is-a-social-action",
        says: "Where the world allows social actions only from a gesture, a plugin's own answer to a \
               question put to the character is refused and its answer from the player's command \
               goes; the question after the plugin's own give stays its own.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-ANSWERS-GATED-CONFORMANCE"),
        station: "dereth-testkit::cpu::plugins::scenario_answering_a_question_put_to_the_character_is_a_social_action",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.beneficial-spells-on-another-character-are-their-own-domain",
        says: "A beneficial spell cast on another character is the support domain, apart from combat: \
               a world that denies combat and allows support lets a plugin take up its caster, enter \
               the magic stance and buff another player for support, and refuses its debuff on a \
               monster.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SUPPORT-DOMAIN"),
        station: "dereth-testkit::cpu::plugins::scenario_beneficial_spells_on_another_character_are_their_own_domain",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.expressions-evaluate-in-vtanks-language",
        says: "Expressions in VTank's language evaluate with its operators, precedence, variables, lists, \
               patterns and game functions; an unsupported function or a malformed expression is an \
               error, not a value.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-EXPRESSIONS"),
        station: "dereth-testkit::cpu::plugins::scenario_expressions_evaluate_in_vtanks_language",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.portal-space-and-death-are-heard-in-order",
        says: "Entering and leaving portal space and the character's death are events heard in order, and \
               a meta's portal and death conditions hold at its next check after them.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-PORTAL-DEATH"),
        station: "dereth-testkit::cpu::plugins::scenario_portal_space_and_death_are_heard_in_order",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.read-parity-limits-a-search-to-the-radar-and-the-pack",
        says: "In a world whose policy asks for read parity, a plugin's search finds only what the radar \
               shows and what the character holds.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-PARITY"),
        station: "dereth-testkit::cpu::plugins::scenario_read_parity_limits_a_search_to_the_radar_and_the_pack",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.stopping-an-attack-cancels-it-and-fails-its-promise",
        says: "Stopping an attack cancels at once the attack being charged, or released and waiting for \
               the last swing's answer, as the escape key does, and fails the plugin's attacks in \
               flight or queued as stopped.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-COMBAT-STOP"),
        station: "dereth-testkit::cpu::plugins::scenario_stopping_an_attack_cancels_it_and_fails_its_promise",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.stopping-and-letting-go-are-always-allowed",
        says: "Stopping is always allowed: with no gesture behind it and in a world that stops a \
               player killer's automation, a plugin still stops the attack it started and lets go \
               of the run lock it set, while starting again needs what any action needs.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LET-GO"),
        station: "dereth-testkit::cpu::plugins::scenario_stopping_and_letting_go_are_always_allowed",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.automation.utilitybelts-additions-to-the-expression-language-evaluate-as-documented",
        says: "Expressions in VTank's language take UtilityBelt's additions as it documents them: \
               dictionaries, indexing and slicing, the list library with item expressions, math and \
               bitwise operators, kept and shared variables, stopwatches, a lazy ifthen, exec, the \
               game calendar and the meta's own state and settings; a bracket a meta leaves open at \
               the end is closed there.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-EXPRESSIONS-UB"),
        station: "dereth-testkit::cpu::plugins::scenario_utilitybelts_additions_to_the_expression_language_evaluate_as_documented",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.bindings.a-key-a-plugin-gives-is-saved-in-the-shown-interfaces-key-map-or-the-player-is-told-once",
        says: "Under the modern, the classic and the Horizon interface alike, a key a plugin gives \
               an action or a command is written to that interface's own key map. While the file \
               is read-only the chat says once that the keys cannot be saved, naming it, and the \
               file is left as it is.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-BINDINGS-SAVED"),
        station: "dereth-client-shell::lib::front_end::plugin_tests::a_key_a_plugin_gives_is_saved_in_the_shown_interfaces_key_map_or_the_player_is_told_once",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.bindings.a-key-given-to-a-plugins-command-runs-it-as-a-gesture-and-comes-off-what-had-it",
        says: "A key the player pressed in the host's prompt, given to one of the plugin's own \
               command lines, runs that line as the player typing it would, a gesture; a key \
               given that way comes off the action that had it, and taken off again it runs \
               nothing.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-COMMAND-KEYS"),
        station: "dereth-testkit::cpu::plugins::scenario_a_key_given_to_a_plugins_command_runs_it_as_a_gesture_and_comes_off_what_had_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.bindings.a-key-is-named-as-the-shown-interfaces-key-page-names-it",
        says: "A plugin reads a key by the name the shown interface's key page gives it: under \
               the classic interface that page's own name (Spacebar), where the modern \
               interface names the same key the game's way.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-BINDINGS-NAMES"),
        station: "dereth-client-shell::lib::front_end::plugin_tests::a_key_is_named_as_the_shown_interfaces_key_page_names_it",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.bindings.a-key-pressed-in-the-hosts-prompt-reaches-nothing-else-and-comes-off-a-hotkey-that-had-it",
        says: "While the host's prompt for a key is up, the key the player presses reaches \
               nothing else: a plugin's hotkey on it does not run. The plugin reads that the key \
               would be taken from that hotkey, and once it is given to an action the hotkey has \
               it no longer.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-BINDINGS-PROMPT"),
        station: "dereth-client-shell::lib::front_end::plugin_tests::a_key_pressed_in_the_hosts_prompt_reaches_nothing_else_and_comes_off_a_hotkey_that_had_it",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.bindings.a-plugin-gives-a-key-the-player-pressed-to-an-action-taking-it-from-whatever-had-it",
        says: "A plugin reads the keys on the game's actions as names, never as keys. Only after \
               the player's gesture does it ask for a key, in the host's own prompt, answered \
               with the key's name and a token for it; it reads what the key would be taken \
               from, gives it to an action, and the key comes off whatever had it. A key that an \
               action the player may not change keeps is refused, and Esc cancels the prompt.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-BINDINGS"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_gives_a_key_the_player_pressed_to_an_action_taking_it_from_whatever_had_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.bindings.the-hosts-prompt-takes-only-a-key-pressed-while-it-is-up",
        says: "The host's prompt for a key takes only a key or mouse button pressed while it is \
               up: letting go of one already down as it came up, such as the Enter that sent the \
               typed command asking for it, is passed over, and the next key the player presses \
               and lets go of is taken.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-BINDINGS-HELD-KEYS"),
        station: "dereth-client-shell::lib::front_end::plugin_tests::the_enter_that_sends_a_typed_command_is_not_the_key_its_prompt_takes",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.bindings.under-every-interface-a-key-the-player-presses-in-the-hosts-prompt-goes-where-the-plugin-gives-it",
        says: "Under the modern, the classic and the Horizon interface alike, a plugin asks the \
               player for a key in the host's own prompt and gives it to an action, which then \
               has it in the key map in use; a key given to one of the plugin's commands runs \
               the command; and Esc cancels the prompt.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-BINDINGS-INTERFACES"),
        station: "dereth-client-shell::lib::front_end::plugin_tests::under_every_interface_a_key_the_player_presses_in_the_hosts_prompt_goes_where_the_plugin_gives_it",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.bindings.under-every-interface-the-check-and-the-bind-agree-on-what-a-key-is-taken-from",
        says: "Under the modern, the classic and the Horizon interface alike, a key on one of the \
               game's actions, captured for another, reads as taken from the first when the \
               plugin checks it, and the bind says it took it from there; the first action has \
               the key no longer.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-BINDINGS-AGREE"),
        station: "dereth-client-shell::lib::front_end::plugin_tests::under_every_interface_the_check_and_the_bind_agree_on_what_a_key_is_taken_from",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.character.a-plugin-reads-the-characters-fellowship-titles-augmentations-bars-and-options",
        says: "A plugin reads the character's fellowship with each fellow's vitals and hears it \
               joined, and reads its titles, augmentations, spell bars, options, attributes, \
               allegiance and contracts as the game's own panels show them.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CHARACTER"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_reads_the_characters_fellowship_titles_augmentations_bars_and_options",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-blow-on-you-names-the-body-part-and-the-element",
        says: "A blow on the character reads who struck, the verb, \"your\" and the body part, \
               the points and the element's word: slashing, piercing, bludgeoning, cold, fire, \
               acid, electrical or nether.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-BLOW-ON-YOU"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_blow_on_you_names_the_body_part_and_the_element",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-cast-at-a-creature-reads-casting-and-the-spell",
        says: "When the client starts a cast at a creature, it prints \"Casting\" and the \
               spell's name, an error line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-CASTING"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_cast_at_a_creature_reads_casting_and_the_spell",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-cast-at-the-wrong-kind-of-target-reads-this-spell-cannot-be-cast-on-it",
        says: "When a cast is aimed at the wrong kind of target, the client refuses it itself \
               with \"This spell cannot be cast on\" and the target's name, an error line, and \
               sends nothing.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-CANNOT-BE-CAST-ON"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_cast_at_the_wrong_kind_of_target_reads_this_spell_cannot_be_cast_on_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-cast-on-a-creature-reads-as-the-server-words-it",
        says: "The server's line for a spell cast on a creature reaches a plugin word for word, \
               as the final client prints it: \"You cast Bludgeoning Vulnerability Other VI on \
               Granite Golem\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-CAST-ON-OTHER"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_cast_on_a_creature_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-cast-on-yourself-reads-as-the-server-words-it",
        says: "The server's line for a spell cast on oneself reaches a plugin word for word, as \
               the final client prints it: \"You cast Surge of Protection on yourself\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-CAST-ON-SELF"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_cast_on_yourself_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-cast-refreshing-its-own-reads-as-the-server-words-it",
        says: "The server's line for a spell that refreshes its own reaches a plugin word for \
               word, as the final client prints it: \"You cast Surge of Regeneration on \
               yourself, refreshing Surge of Regeneration\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-CAST-REFRESHING"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_cast_refreshing_its_own_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-cast-surpassed-reads-as-the-server-words-it",
        says: "The server's line for a spell outdone by one already held reaches a plugin word \
               for word, as the final client prints it: \"Drudge Sorcerer cast Might of the \
               Lugians on you, but it is surpassed by Incantation of Strength Self\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-CAST-SURPASSED"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_cast_surpassed_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-critical-blow-on-you-starts-critical-hit-and-one-space",
        says: "A critical blow on the character starts \"Critical hit!\" and one space, unlike \
               the character's own.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-CRITICAL-ON-YOU"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_critical_blow_on_you_starts_critical_hit_and_one_space",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-critical-war-spell-you-land-reads-as-the-server-words-it",
        says: "The server's line for a critical war spell reaches a plugin word for word, as the \
               final client prints it: \"Critical hit! You stab Swarm Demon for 920 points with \
               Incantation of Force Bolt.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-WAR-CRITICAL"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_critical_war_spell_you_land_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-death-without-loss-reads-as-the-server-words-it",
        says: "The server's line for a death that kept everything reaches a plugin word for \
               word, as the final client prints it: \"You have retained all your items. You do \
               not need to recover your corpse!\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-CORPSE-NOT-NEEDED"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_death_without_loss_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-dirty-fighting-blow-reads-as-the-server-words-it",
        says: "The server's line for a dirty fighting blow reaches a plugin word for word, as \
               the final client prints it: \"Dirty Fighting! Tester delivers a Unbalancing Blow \
               to Tusker Guard!\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-DIRTY-FIGHTING"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_dirty_fighting_blow_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-dispel-on-you-reads-as-the-server-words-it",
        says: "The server's line for a dispel on the character reaches a plugin word for word, \
               as the final client prints it: \"Shadow Vortex casts Nullify All Magic Other on \
               you and dispels: Blackmoor’s Favor.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-DISPELS"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_dispel_on_you_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-drain-on-you-reads-as-the-server-words-it",
        says: "The server's line for a drain on the character reaches a plugin word for word, as \
               the final client prints it: \"You lose 93 points of health due to Panumbris \
               Shadow casting Vitality Siphon on you\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-DRAIN-LOSS"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_drain_on_you_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-drain-you-cast-reads-as-the-server-words-it",
        says: "The server's line for a drain the character casts reaches a plugin word for word, \
               as the final client prints it: \"You gain 60 points of health due to casting \
               Drain Health Other I on Olthoi Warrior\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-DRAIN-GAIN"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_drain_you_cast_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-fellowship-line-reads-fellowship-and-a-name-link",
        says: "A fellow's line to the fellowship reads \"[Fellowship]\", the name as a link, \
               \"says,\" and the words in quotes, a fellowship line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-FELLOWSHIP"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_fellowship_line_reads_fellowship_and_a_name_link",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-fizzled-spell-reads-your-spell-fizzled",
        says: "When a cast fizzles, the line reads \"Your spell fizzled.\", a magic line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-FIZZLED"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_fizzled_spell_reads_your_spell_fizzled",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-gift-to-a-frightened-creature-reads-who-cowers-from-you",
        says: "When the one given to cowers, the line reads its name and \"cowers from you!\", a \
               broadcast line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-COWERS"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_gift_to_a_frightened_creature_reads_who_cowers_from_you",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-gift-to-someone-busy-reads-who-is-too-busy-to-accept-it",
        says: "When the one given to is too busy, the line reads its name and \"is too busy to \
               accept gifts right now.\", a broadcast line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-TOO-BUSY-FOR-GIFTS"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_gift_to_someone_busy_reads_who_is_too_busy_to_accept_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-gift-turned-down-reads-who-is-not-accepting-gifts",
        says: "When the one given to takes no gifts, the line reads its name and \"is not \
               accepting gifts right now.\", a broadcast line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-NOT-ACCEPTING-GIFTS"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_gift_turned_down_reads_who_is_not_accepting_gifts",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-give-reads-as-the-server-words-it",
        says: "The server's line for an item given reaches a plugin word for word, as the final \
               client prints it: \"You give Agent of the Arcanum Greater Gem of Knowledge.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-GIVE"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_give_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-harm-on-you-reads-as-the-server-words-it",
        says: "The server's line for a harm on the character reaches a plugin word for word, as \
               the final client prints it: \"Panumbris Shadow casts Heart Rend and drains 26 \
               points of your health.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-HARM-ON-YOU"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_harm_on_you_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-harm-you-cast-reads-as-the-server-words-it",
        says: "The server's line for a harm the character casts reaches a plugin word for word, \
               as the final client prints it: \"With Harm Other I you drain 8 points of health \
               from Drudge Skulker.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-HARM-YOURS"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_harm_you_cast_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-heal-from-another-reads-as-the-server-words-it",
        says: "The server's line for a heal from another reaches a plugin word for word, as the \
               final client prints it: \"Bob casts Incantation of Heal Other and restores 44 \
               points of your health.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-HEALED-BY-OTHER"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_heal_from_another_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-heal-on-someone-unhurt-reads-who-is-already-at-full-health",
        says: "When the one healed is unhurt, the line reads its name and \"is already at full \
               health!\", an error line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-FULL-HEALTH"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_heal_on_someone_unhurt_reads_who_is_already_at_full_health",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-key-used-reads-as-the-server-words-it",
        says: "The server's line for a key used reaches a plugin word for word, as the final \
               client prints it: \"The Grand Casino Chest has been unlocked. / Your key has 14 \
               uses left.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-KEY-USED"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_key_used_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-key-used-up-reads-as-the-server-words-it",
        says: "The server's line for a key's last use reaches a plugin word for word, as the \
               final client prints it: \"The Colosseum Vault has been unlocked. / Your key is \
               used up.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-KEY-USED-UP"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_key_used_up_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-kill-reads-the-servers-death-message",
        says: "When the character kills, the server's death message is printed word for word as \
               a broadcast line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-KILL"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_kill_reads_the_servers_death_message",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-kill-task-done-reads-as-the-server-words-it",
        says: "The server's line for a finished kill task reaches a plugin word for word, as the \
               final client prints it: \"You have killed 50 Paradox-touched Olthoi Eviscerator \
               Grubs! Your task is complete!\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-KILL-TASK-DONE"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_kill_task_done_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-kill-task-step-reads-as-the-server-words-it",
        says: "The server's line for a kill task's count reaches a plugin word for word, as the \
               final client prints it: \"You have killed 2 Voracious Eaters! You must kill 50 to \
               complete your task.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-KILL-TASK-STEP"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_kill_task_step_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-kit-that-failed-reads-as-the-server-words-it",
        says: "The server's line for a kit that failed reaches a plugin word for word, as the \
               final client prints it: \"You fail to heal yourself. Your Treated Healing Kit has \
               4 uses left.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-KIT-FAILED"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_kit_that_failed_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-kit-used-reads-as-the-server-words-it",
        says: "The server's line for a kit used reaches a plugin word for word, as the final \
               client prints it: \"You heal yourself for 110 Health points. Your Treated Healing \
               Kit has 37 uses left.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-KIT-HEAL"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_kit_used_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-kit-used-up-reads-as-the-server-words-it",
        says: "The server's line for a kit's last use reaches a plugin word for word, as the \
               final client prints it: \"You heal yourself for 115 Health points. Your Treated \
               Healing Kit is used up.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-KIT-USED-UP"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_kit_used_up_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-lines-breaks-at-either-end-are-not-part-of-it",
        says: "A plugin reads a line as the chat window prints it: a line break at either end is \
               not part of it, one inside it is.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-TRIMMED"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_lines_breaks_at_either_end_are_not_part_of_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-lock-not-picked-reads-as-the-server-words-it",
        says: "The server's line for a lock not picked reaches a plugin word for word, as the \
               final client prints it: \"You have failed to pick the lock.  It is still locked.  \
               Your lockpicks have 20 uses left.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-LOCK-NOT-PICKED"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_lock_not_picked_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-lock-picked-reads-as-the-server-words-it",
        says: "The server's line for a lock picked reaches a plugin word for word, as the final \
               client prints it: \"You have successfully picked the lock!  It is now unlocked. / \
               Your lockpicks have 31 uses left.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-LOCK-PICKED"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_lock_picked_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-locked-door-reads-the-door-is-locked",
        says: "When the server says a door is locked, the line reads \"The door is locked!\", an \
               error line, as the server words it.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-DOOR-LOCKED"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_locked_door_reads_the_door_is_locked",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-mana-stone-charging-reads-as-the-server-words-it",
        says: "The server's line for a mana stone charging items reaches a plugin word for word, \
               as the final client prints it: \"The Mana Stone gives 5,000 points of mana to the \
               following items: Pants, Cloth Cap, Ring / Your items are fully charged.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-MANA-STONE-GIVES"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_mana_stone_charging_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-mana-stone-draining-reads-as-the-server-words-it",
        says: "The server's line for a mana stone draining an item reaches a plugin word for \
               word, as the final client prints it: \"The Mana Stone drains 9,000 points of mana \
               from the Shield of Yanshi. / The Shield of Yanshi is destroyed.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-MANA-STONE-DRAINS"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_mana_stone_draining_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-mana-stone-spent-reads-as-the-server-words-it",
        says: "The server's line for a mana stone used up reaches a plugin word for word, as the \
               final client prints it: \"The Mana Stone is destroyed.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-MANA-STONE-DESTROYED"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_mana_stone_spent_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-missile-that-hit-the-ground-reads-as-the-server-words-it",
        says: "The server's line for a missile that hit the ground reaches a plugin word for \
               word, as the final client prints it: \"Your missile attack hit the \
               environment.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-ENVIRONMENT"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_missile_that_hit_the_ground_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-pet-device-without-charges-reads-as-the-server-words-it",
        says: "The server's line for an empty summoning device reaches a plugin word for word, \
               as the final client prints it: \"Your summoning device does not have enough \
               charges to function!\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-PET-NO-CHARGES"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_pet_device_without_charges_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-potion-reads-as-the-server-words-it",
        says: "The server's line for a potion reaches a plugin word for word, as the final \
               client prints it: \"The Stamina Tincture restores 60 points of your stamina.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-POTION"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_potion_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-refusal-while-busy-reads-youre-too-busy",
        says: "When the server turns an action down because the character is still busy, the \
               line reads \"You're too busy!\", an error line, word for word.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-TOO-BUSY"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_refusal_while_busy_reads_youre_too_busy",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-salvage-reads-what-you-obtain-using-your-knowledge",
        says: "A salvage's result reads \"You obtain\", the amount, the material and its \
               workmanship as \"(ws 7.00)\", then \"using your knowledge of\" and the skill.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-SALVAGE-RESULT"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_salvage_reads_what_you_obtain_using_your_knowledge",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-scroll-already-known-reads-as-the-server-words-it",
        says: "The server's line for a scroll already known reaches a plugin word for word, as \
               the final client prints it: \"You already know that spell!\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-SCROLL-KNOWN"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_scroll_already_known_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-scroll-read-reads-as-the-server-words-it",
        says: "The server's line for a scroll that taught its spell reaches a plugin word for \
               word, as the final client prints it: \"The scroll is destroyed.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-SCROLL-DESTROYED"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_scroll_read_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-scroll-too-hard-reads-as-the-server-words-it",
        says: "The server's line for a scroll beyond the character's skill reaches a plugin word \
               for word, as the final client prints it: \"You are not skilled enough in Creature \
               Enchantment to learn this spell.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-SCROLL-TOO-HARD"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_scroll_too_hard_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-show-reads-as-the-server-words-it",
        says: "The server's line for an item shown reaches a plugin word for word, as the final \
               client prints it: \"You allow Master Arbitrator to examine your Red Empyrean \
               Ring.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-SHOW"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_show_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-spell-cast-on-you-that-cannot-land-reads-you-are-an-invalid-target",
        says: "When a creature's spell cannot land on the character, the line reads \"You are an \
               invalid target for the spell of\" and its name, a magic line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-INVALID-TARGET"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_spell_cast_on_you_that_cannot_land_reads_you_are_an_invalid_target",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-spell-cast-on-you-with-nothing-to-land-on-reads-no-appropriate-targets",
        says: "When a creature's item spell finds nothing worn to land on, the line reads \"You \
               have no appropriate targets equipped for\", its name and \"'s spell.\", a magic \
               line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-NO-APPROPRIATE-TARGETS"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_spell_cast_on_you_with_nothing_to_land_on_reads_no_appropriate_targets",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-spell-expired-reads-as-the-server-words-it",
        says: "The server's line for a spell that ran out reaches a plugin word for word, as the \
               final client prints it: \"The spell Incantation of Impenetrability on Trousers \
               has expired.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-EXPIRED"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_spell_expired_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-spell-resisted-reads-as-the-server-words-it",
        says: "The server's line for a spell resisted reaches a plugin word for word, as the \
               final client prints it: \"Granite Golem resists your spell\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-RESISTS-YOUR-SPELL"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_spell_resisted_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-spell-without-its-components-reads-you-dont-have-all-the-components",
        says: "When the server refuses a cast for want of its components, the line reads \"You \
               don't have all the components for this spell.\", an error line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-NO-COMPONENTS"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_spell_without_its_components_reads_you_dont_have_all_the_components",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-spell-without-the-mana-reads-you-dont-have-enough-mana",
        says: "When the server refuses a cast for want of mana, the line reads \"You don't have \
               enough Mana to cast this spell.\", an error line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-NO-MANA"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_spell_without_the_mana_reads_you_dont_have_enough_mana",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-spell-you-resist-reads-as-the-server-words-it",
        says: "The server's line for a spell the character resists reaches a plugin word for \
               word, as the final client prints it: \"You resist the spell cast by Fire Wisp\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-YOU-RESIST"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_spell_you_resist_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-tell-sent-reads-as-the-server-words-it",
        says: "The server's line for the character's own tell reaches a plugin word for word, as \
               the final client prints it: \"You tell Bob, \"on my way\"\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-TELL-SENT"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_tell_sent_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-tell-to-you-reads-a-name-link-and-tells-you",
        says: "A tell to the character reads the sender's name as a link, \"tells you,\" and the \
               words in quotes, a tell line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-TELL"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_tell_to_you_reads_a_name_link_and_tells_you",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-tinkering-failure-reads-as-the-server-words-it",
        says: "The server's line for a tinkering that fails reaches a plugin word for word, as \
               the final client prints it: \"Tester fails to apply the Emerald Salvage (100) \
               (workmanship 7.50) to the Copper Acid Staff. The target is destroyed.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-TINKER-FAILURE"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_tinkering_failure_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-tinkering-success-reads-as-the-server-words-it",
        says: "The server's line for a tinkering that lands reaches a plugin word for word, as \
               the final client prints it: \"Tester successfully applies the Steel Salvage (100) \
               (workmanship 7.30) to the Ivory Acid Bow.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-TINKER-SUCCESS"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_tinkering_success_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-war-spell-on-you-reads-as-the-server-words-it",
        says: "The server's line for a war spell on the character reaches a plugin word for \
               word, as the final client prints it: \"Shivering Pillar numbs you for 18 points \
               with Sudden Frost.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-WAR-ON-YOU"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_war_spell_on_you_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.a-war-spell-you-land-reads-as-the-server-words-it",
        says: "The server's line for a war spell the character lands reaches a plugin word for \
               word, as the final client prints it: \"You bash Olthoi Slasher for 405 points \
               with Crushing Shame.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-WAR-YOURS"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_a_war_spell_you_land_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.an-action-soon-after-a-player-killer-battle-reads-too-recently",
        says: "When an action is refused soon after a player killer fight, the line reads \"You \
               have been involved in a player killer battle too recently to do that!\", a magic \
               line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-PK-TOO-RECENTLY"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_an_action_soon_after_a_player_killer_battle_reads_too_recently",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.an-aetheria-sigil-reads-as-the-server-words-it",
        says: "The server's line for an aetheria revealed reaches a plugin word for word, as the \
               final client prints it: \"A sigil rises to the surface as you bathe the aetheria \
               in mana. \".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-SIGIL"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_an_aetheria_sigil_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.an-aetheria-surge-reads-as-the-server-words-it",
        says: "The server's line for an aetheria surge reaches a plugin word for word, as the \
               final client prints it: \"Aetheria surges on Tester with the power of Surge of \
               Protection!\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-AETHERIA-SURGE"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_an_aetheria_surge_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.an-attack-evaded-reads-it-evaded-your-attack",
        says: "When the target evades the character's attack, the line reads its name and \
               \"evaded your attack.\", a combat line of his own.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-EVADED-YOURS"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_an_attack_evaded_reads_it_evaded_your_attack",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.an-attack-you-evade-reads-you-evaded-it",
        says: "When the character evades an attack, the line reads \"You evaded\", the \
               attacker's name and \"!\", an enemy combat line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-YOU-EVADED"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_an_attack_you_evade_reads_you_evaded_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.an-essence-already-full-reads-as-the-server-words-it",
        says: "The server's line for an essence already full reaches a plugin word for word, as \
               the final client prints it: \"This essence is already full.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-ESSENCE-FULL"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_an_essence_already_full_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.an-essence-filled-reads-as-the-server-words-it",
        says: "The server's line for an essence refilled reaches a plugin word for word, as the \
               final client prints it: \"You add the spirit to the essence.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-ESSENCE-FILLED"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_an_essence_filled_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.an-item-low-on-mana-reads-as-the-server-words-it",
        says: "The server's line for an item low on mana reaches a plugin word for word, as the \
               final client prints it: \"Your Lorica Helm is low on Mana.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-LOW-ON-MANA"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_an_item_low_on_mana_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.an-item-out-of-mana-reads-as-the-server-words-it",
        says: "The server's line for an item out of mana reaches a plugin word for word, as the \
               final client prints it: \"Your Ring is out of Mana.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-OUT-OF-MANA"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_an_item_out_of_mana_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.another-speaker-reads-a-name-link-and-says",
        says: "Another character's speech reads the name as a link, \"says,\" and the words in \
               quotes, a speech line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-SPEECH"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_another_speaker_reads_a_name_link_and_says",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.arrows-made-read-as-the-server-words-them",
        says: "The server's line for arrows made reaches a plugin word for word, as the final \
               client prints it: \"You make a bundle of arrows.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-ARROWS-MADE"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_arrows_made_read_as_the_server_words_them",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.arrows-not-made-read-as-the-server-words-them",
        says: "The server's line for arrows not made reaches a plugin word for word, as the \
               final client prints it: \"You fail to make any greater prismatic arrows.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-ARROWS-FAILED"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_arrows_not_made_read_as_the_server_words_them",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.herbs-crumbled-read-as-the-server-words-them",
        says: "The server's line for a kit-making step reaches a plugin word for word, as the \
               final client prints it: \"You crumble the dried and treated leaves together.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-HERBS"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_herbs_crumbled_read_as_the_server_words_them",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.periodic-damage-reads-as-the-server-words-it",
        says: "The server's line for damage over time reaches a plugin word for word, as the \
               final client prints it: \"You receive 18 points of periodic nether damage.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-PERIODIC-DAMAGE"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_periodic_damage_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.periodic-healing-reads-as-the-server-words-it",
        says: "The server's line for healing over time reaches a plugin word for word, as the \
               final client prints it: \"You receive 30 points of periodic healing.\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-PERIODIC-HEALING"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_periodic_healing_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.salvaging-an-invalid-list-reads-the-list-is-invalid",
        says: "When the list of items to salvage is refused, the line reads \"The list of items \
               you are attempting to salvage is invalid.\", a broadcast line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-SALVAGE-INVALID-LIST"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_salvaging_an_invalid_list_reads_the_list_is_invalid",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.salvaging-an-unsuitable-item-reads-which-was-not-suitable",
        says: "When an item cannot be salvaged, the line reads \"The\", its name and \"was not \
               suitable for salvaging.\", an error line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-SALVAGE-UNSUITABLE"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_salvaging_an_unsuitable_item_reads_which_was_not_suitable",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.salvaging-items-being-traded-reads-you-cannot-salvage-them",
        says: "When the items to salvage are in a trade, the line reads \"You cannot salvage \
               items that you are trading!\", a broadcast line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-SALVAGE-TRADING"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_salvaging_items_being_traded_reads_you_cannot_salvage_them",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.salvaging-with-someone-elses-tool-reads-you-do-not-own-that-salvage-tool",
        says: "When a salvage is asked with a tool the character does not own, the line reads \
               \"You do not own that salvage tool!\", a broadcast line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-SALVAGE-NOT-OWNER"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_salvaging_with_someone_elses_tool_reads_you_do_not_own_that_salvage_tool",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.salvaging-with-something-else-reads-that-is-not-a-salvaging-tool",
        says: "When a salvage is asked with something that is no salvaging tool, the line reads \
               \"That is not a salvaging tool.\", an error line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-SALVAGE-NOT-TOOL"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_salvaging_with_something_else_reads_that_is_not_a_salvaging_tool",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.spent-components-read-as-the-server-words-them",
        says: "The server's line for spent components reaches a plugin word for word, as the \
               final client prints it: \"The spell consumed the following components: Prismatic \
               Taper\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-COMPONENTS-SPENT"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_spent_components_read_as_the_server_words_them",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.your-blow-reads-you-hit-it-for-its-points-of-damage",
        says: "A blow the character lands reads \"You\", the verb for its element and share, the \
               target, \"for\", the points and \"of\" the element \"damage!\", a combat line of \
               his own.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-YOUR-BLOW"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_your_blow_reads_you_hit_it_for_its_points_of_damage",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.your-blows-conditions-lead-the-line-in-order",
        says: "A blow of the character's with overpower, a sneak attack and recklessness starts \
               \"Overpower! Sneak Attack! Recklessness!\" in that order.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-YOUR-CONDITIONS"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_your_blows_conditions_lead_the_line_in_order",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.your-corpse-place-reads-as-the-server-words-it",
        says: "The server's line for where the corpse lies reaches a plugin word for word, as \
               the final client prints it: \"Your corpse is located at (42.1N, 33.6E).\".",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-CORPSE-PLACE"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_your_corpse_place_reads_as_the_server_words_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.your-critical-blow-starts-critical-hit-and-two-spaces",
        says: "A critical blow the character lands starts \"Critical hit!\" and two spaces \
               before the rest of the line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-YOUR-CRITICAL"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_your_critical_blow_starts_critical_hit_and_two_spaces",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat-lines.your-own-spell-words-read-you-say",
        says: "The character's own spell words read \"You say,\" and the words in quotes, a \
               spellcasting line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-CHAT-LINES-OWN-INCANTATION"),
        station: "dereth-testkit::cpu::plugins::chat_lines::scenario_your_own_spell_words_read_you_say",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat.a-line-reaches-a-plugin-as-the-player-reads-it",
        says: "A chat line reaches a plugin as the player reads it: a web address in it is the \
               plain text that was written, with no link markup; a Dereth Network channel's line \
               is a channel line, and the player's own line told to a channel is the player's \
               channel line, while a tell from a character stays private.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CHAT-AS-READ"),
        station: "dereth-testkit::cpu::plugins::scenario_a_line_reaches_a_plugin_as_the_player_reads_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat.a-line-the-client-prints-for-a-plugins-action-names-the-action",
        says: "A line the client prints itself as it carries out an action a plugin asked for (a \
               spell's Casting line), or as it reports the server refusing that action's item \
               request, still reaches the player, and reaches the plugins naming that action; the \
               player's own lines, even in the same frame, a server's line, and the client's lines \
               at any other time, name none (a plugin's attack refused for want of power among them: \
               the plugin hears that as its action failing).",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CHAT-OWN-ACTION"),
        station: "dereth-plugin-host::lib::tests::a_line_the_client_prints_for_a_plugins_action_names_the_action",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat.a-plugin-hears-each-line-and-prints-its-own-locally",
        says: "A plugin hears every chat line in the order it arrived, with its kind and its type's \
               number, and a line the plugin prints appears in the chat window without being sent \
               anywhere.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CHAT"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_hears_each_line_and_prints_its_own_locally",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat.a-plugin-hides-incoming-lines",
        says: "A plugin can keep an incoming line from being shown, and the line is not shown.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CHAT-FILTER"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_hides_incoming_lines",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat.a-plugin-tells-an-object-something-by-its-id",
        says: "A plugin tells a player or a creature something by its id, so that a \
               townsperson, whom a tell by name does not reach, hears it. The tell counts in the plugin's chat \
               allowance and is never read as a command. A tell to an object the client does not \
               know, to the character itself or without a line of words is refused and takes \
               nothing of the allowance.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TELL-BY-ID"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_tells_an_object_something_by_its_id",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat.a-plugins-error-line-shows-in-the-status-line-under-the-modern-and-classic-interface",
        says: "A plugin's error line shows in the game's status line centered \
               over the view, as the game's own errors do, under the modern and the classic \
               interface, and the main chat window leaves it out as it leaves out the game's.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-ERROR-LINE"),
        station: "dereth-client-shell::lib::front_end::plugin_tests::a_plugins_error_line_shows_in_the_status_line_under_the_modern_and_classic_interface",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.chat.a-plugins-own-line-is-never-taken-for-a-command",
        says: "A line a plugin sends is never taken for a command, however its verb is spelled (a \
               full-width slash or letters, an @, a comma after the verb) and even when the verb \
               is claimed after the line was sent: it reaches neither a plugin nor the plugin \
               host's own command and opens no thirty seconds of interactive actions, while a \
               command the player types still does.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CHAT-SEND"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugins_own_line_is_never_taken_for_a_command",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.chat.what-a-plugin-prints-and-its-errors-are-told-in-the-chat",
        says: "What a plugin prints is told in the chat under its name, each line on one line, \
               as many a frame as it may print there, the rest kept in the client's log; an \
               error it meets is told by its first line under its name, its traceback written \
               to the client's log. Nothing a plugin printed is kept apart from the chat.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-PRINT-CHAT"),
        station: "dereth-plugin-host::lib::tests::a_plugins_printed_lines_and_errors_are_told_in_the_chat",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.commands.a-claimed-command-reaches-its-plugin-and-the-clients-own-win",
        says: "A slash command a plugin adds reaches that plugin with the words the player typed \
               after it, in any letter case, and a command the client already has cannot be \
               taken over by a plugin.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-COMMANDS"),
        station: "dereth-testkit::cpu::plugins::scenario_a_claimed_command_reaches_its_plugin_and_the_clients_own_win",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.commands.a-typed-line-is-read-as-its-verb-and-its-trimmed-arguments",
        says: "A typed command is read from the line with its ends trimmed: its verb without its sigil and \
               the commas after it, compared without case, and its arguments trimmed and split on spaces \
               and tabs; plugin, a name over 32 letters and one with a space cannot be claimed.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-COMMAND-LINE"),
        station: "dereth-testkit::cpu::plugins::scenario_a_typed_line_is_read_as_its_verb_and_its_trimmed_arguments",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.conformance.a-host-not-started-for-conformance-refuses-the-runner",
        says: "A host in a player's own session refuses the conformance runner's hello (the mode \
               `fixture`) though it proves the token, as not started for conformance: the runner \
               types lines and clicks things as the player, so only a host started for it lets \
               one in.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1853-FIXTURE-REFUSED"),
        station: "dereth-plugin-process::lib::tests::a_host_not_started_for_conformance_refuses_the_runners_hello",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.conformance.a-host-started-for-conformance-serves-one-runner-until-it-says-goodbye",
        says: "A host started for conformance welcomes the first runner that proves its token, \
               answers each of its requests in order, bytes whole, until it says goodbye, and \
               refuses a second runner.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-1853-FIXTURE-SERVED"),
        station: "dereth-plugin-process::lib::tests::a_host_started_for_conformance_serves_the_first_runner_alone_until_it_says_goodbye",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.conformance.a-live-world-is-made-ready-through-portal-space-standing-still-facing-north",
        says: "A live world's making-ready undoes what the last case left, sends the character to the \
               first clear spot with the ground the case asks for by the administrator's command, and \
               calls it ready only once the client has been through portal space and the character \
               has stood still at the spot for a second, facing north.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-1882-LIVE-READY"),
        station: "dereth-plugin-host::lib::live_world::tests::a_live_world_is_made_ready_through_portal_space_standing_still_facing_north",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.conformance.a-live-world-puts-back-the-options-the-first-case-found",
        says: "Before each case in a live world the character's options a case changed are put back as \
               the first case found them, one option at a time.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-1882-LIVE-OPTIONS"),
        station: "dereth-plugin-host::lib::live_world::tests::the_options_a_case_changed_are_put_back_as_the_first_case_found_them",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.conformance.the-desktop-client-serves-the-runner-over-the-plugin-connection",
        says: "The conformance runner, connected to the desktop client started for conformance, \
               plays every case the client can on its own frames over the plugin connection and \
               each passes; the rest are left out for what its fixture lacks, as its claims say.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-1853-DESKTOP-SOCKET"),
        station: "dereth-client::dat::conformance::runner::the_runner_plays_the_desktop_clients_cases_over_the_plugin_connection",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.conformance.the-headless-client-serves-the-runner-over-the-plugin-connection",
        says: "The conformance runner's program, connected to the headless client started for \
               conformance, plays every case the client can over the plugin connection, a recorded \
               session's among them, and each passes; the cases in a scripted world are left out \
               for what its fixture lacks, never failed.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-1853-HEADLESS-SOCKET"),
        station: "dereth-plugin-conformance::dat::headless::the_runner_plays_the_headless_clients_cases_over_the_plugin_connection",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.conformance.the-moves-record-writes-the-clients-own-steering-as-a-cases-moves",
        says: "A fixture's record of the client's own steering writes it as a case's moves: the run lock, \
               each control held and let go (a control let go that was not held is no line), a turn \
               in place, the camera's controls, and a jump's charge and the leap it made with the \
               ways held, or its putting down.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-1882-MOVES"),
        station: "dereth-plugin-host::lib::fixture::tests::the_clients_own_steering_is_written_as_a_cases_moves",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.conformance.this-clients-driver-passes-every-profile-it-claims-through-the-runner",
        says: "Every conformance case runs through the runner with the test kit's driver as its \
               fixture, and every profile the driver claims passes, none incomplete, its report \
               backing its claims.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-1853-DRIVER-PROFILES"),
        station: "dereth-testkit::cpu::plugins::the_driver_passes_every_profile_it_claims_through_the_runner",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.data.a-plugin-reads-a-landblock-and-a-dungeon-cell-of-the-game-data",
        says: "A plugin reads a landblock of the game's data, its heights in metres, terrain, \
               roads and the cells inside it, and a dungeon cell, the cells its portals lead to \
               and those seen from it, its floor's outline and its box; what the data does not \
               hold reads nil.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-GAME-DATA"),
        station: "dereth-testkit::dat::plugins::scenario_a_plugin_reads_a_landblock_and_a_dungeon_cell_of_the_game_data",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.events.a-host-that-cannot-tell-who-changed-the-selection-says-unknown",
        says: "A host that cannot tell who changed the selection, such as one inside another client \
               that learns the selection only after the client changed it, says unknown for every \
               change, and names no plugin.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SELECTION-SOURCE-UNLISTED"),
        station: "dereth-testkit::cpu::plugins::selection_source::scenario_a_host_that_cannot_tell_who_changed_the_selection_says_unknown",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.events.a-plugin-listens-only-for-the-events-and-messages-the-api-names",
        says: "A plugin may listen for an event the API names and a message the opcode table names, by its \
               name, its type, any or raw; listening for any other is refused with an error naming it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-EVENT-NAMES"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_listens_only_for_the_events_and_messages_the_api_names",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.events.a-selection-change-says-who-made-it",
        says: "Each change of the selection a plugin hears says who made it: a plugin (and which \
               one), the player with the mouse or a key, the client itself (the selected object \
               went away), or unknown when the request did not say who asked.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SELECTION-SOURCE"),
        station: "dereth-testkit::cpu::plugins::selection_source::scenario_a_selection_change_says_who_made_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.events.every-event-a-plugin-hears-is-the-shape-the-schema-declares",
        says: "Every event the host delivers to a plugin carries the data the plugin API's schema \
               declares for it: each field it declares, of its type, and no other.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-EVENT-SHAPES"),
        station: "dereth-testkit::cpu::plugins::shapes::scenario_every_event_a_plugin_hears_is_the_shape_the_schema_declares",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.events.state-changes-arrive-in-the-order-the-client-applied-them",
        says: "A plugin hears the login, the entry into the world and then each change of \
               experience in the order the client applied the messages behind them, so a replayed \
               session gives the same events every time.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-EVENTS"),
        station: "dereth-testkit::cpu::plugins::scenario_state_changes_arrive_in_the_order_the_client_applied_them",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.events.the-players-pick-in-the-world-tells-the-object-and-leaves-the-selection",
        says: "This client's Pick for Plugins key, which has no default binding, tells each plugin \
               listening for world.picked the object under the pointer in the world; the selection \
               stays as it was and nothing is used, and a host without world.picks refuses the \
               listening.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-WORLD-PICK"),
        station: "dereth-testkit::cpu::plugins::scenario_the_players_pick_in_the_world_tells_the_object_and_leaves_the_selection",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.faults.a-failing-or-runaway-plugin-is-suspended-and-the-client-carries-on",
        says: "A plugin whose handlers keep failing, or keep running past their time budget, is \
               stopped each time and then suspended, and the player is told; the rest of the \
               client carries on.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-FAULTS"),
        station: "dereth-testkit::cpu::plugins::scenario_a_failing_or_runaway_plugin_is_suspended",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.faults.an-error-names-the-entry-file-by-its-path-and-a-module-by-its-name",
        says: "An error names where it was raised, the entry file by its path in the package and a \
               module by its require name; the host's events name each entry's error, and a \
               task's error is no entry's.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CHUNK-NAMES"),
        station: "dereth-testkit::cpu::plugins::scenario_an_error_names_the_entry_file_by_its_path_and_a_module_by_its_name",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.files.a-file-is-given-only-once-the-player-has-picked-one",
        says: "The client's question for a file cannot be answered yes until the player has \
               picked a file from its list; the answer names the file picked.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-IMPORT-PICK"),
        station: "dereth-plugin-ui::lib::host_tests::a_question_asking_for_a_line_is_answered_yes_only_with_one_picked",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.files.a-file-is-picked-from-the-list-behind-the-question-in-front",
        says: "A file a plugin asks for is a question listing the files it may be given, one \
               picked and given or the request refused; it is answered by the file picked, and \
               the question put stays in front until it is answered, whatever is asked after it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-IMPORT-QUESTION"),
        station: "dereth-plugin-host::lib::tests::the_question_put_stays_in_front_until_it_is_answered_and_a_file_is_picked_from_the_list",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.files.a-file-the-player-picks-reaches-the-plugin-and-nothing-else-does",
        says: "A plugin asks for a file and the host asks the player each time, listing the files \
               of the import folder the plugin takes; the file the player gives reaches the \
               plugin, and a refusal fails the request.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-IMPORT"),
        station: "dereth-testkit::cpu::plugins::scenario_a_file_the_player_picks_reaches_the_plugin_and_nothing_else_does",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.files.an-answer-reaches-only-the-question-it-was-given-to",
        says: "Each dialog the host puts for a file has its own id: an answer with any other id, \
               or the same answer given again, answers nothing, and the next plugin's dialog waits \
               its turn.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-QUESTION-ID"),
        station: "dereth-plugin-host::lib::tests::an_answer_reaches_only_the_question_it_was_given_to",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.files.escape-refuses-the-hosts-question",
        says: "Escape refuses the host's dialog for a file: no file is given by a key.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-QUESTION-KEYS"),
        station: "dereth-plugin-ui::lib::host_tests::escape_refuses_the_question",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.files.every-interface-asks-for-a-file-in-a-dialog-of-its-own",
        says: "Under the modern, the classic and the Horizon interface alike, a file a plugin asks \
               for is asked for in a dialog naming the plugin: its give button gives nothing until \
               a file is picked, and its refuse button or Escape fails the request; then the next \
               plugin's dialog is put.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-HOST-QUESTION"),
        station: "dereth-client-shell::lib::front_end::plugin_tests::under_every_interface_a_plugins_file_is_asked_for_in_a_dialog_its_buttons_and_escape_answer",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.files.the-hosts-dialog-for-a-file-is-drawn-in-the-games-frame-beside-the-plugins",
        says: "On the desktop under the modern interface the host's dialog for a file is drawn in \
               the game's own frame, as a plugin window is, with the plugins' HUDs still drawn \
               beside it, and the player's pick and its first button give the plugin the file.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-FILE-DIALOG-DESKTOP"),
        station: "dereth-client::gpu::ui::plugin_windows::the_hosts_dialog_for_a_file_is_drawn_in_the_games_frame_beside_the_plugins_and_its_buttons_answer",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "plugins.files.the-hosts-question-for-a-file-is-a-dialog-beside-the-plugin-windows",
        says: "The host's dialog for a file is an ordinary dialog of the interface: the plugins' \
               windows are still drawn beside it and take their presses there, and only the \
               dialog's own buttons answer it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-FILE-DIALOG"),
        station: "dereth-plugin-ui::lib::host_tests::the_hosts_question_is_a_dialog_and_the_plugin_windows_are_still_drawn_beside_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.game.a-record-still-being-read-answers-nil-and-pending-until-the-host-has-it",
        says: "A landblock or a cell of the game's data the host is still reading answers nil and \
               pending, asked each frame, until it has it, then the record or plain nil; pending is \
               no error. A host that reads on the call, as this client's does, never answers \
               pending.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-DATA-PENDING"),
        station: "dereth-testkit::cpu::plugins::scenario_a_record_still_being_read_answers_nil_and_pending_until_the_host_has_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.game.a-spell-is-found-by-its-name-known-ones-first",
        says: "A plugin finds a spell by its name, case aside: every spell of the spell table with \
               that name, the ones the character knows first, then the rest, each in id order and \
               each as the spell table gives it; a name no spell has finds none.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SPELL-FIND"),
        station: "dereth-testkit::cpu::plugins::scenario_a_spell_is_found_by_its_name_known_ones_first",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.game.the-spell-book-is-read-whole-or-a-page-at-a-time",
        says: "A plugin reads the character's spell book in id order, whole or a page at a time \
               (from a position counting from 1, so many spells); a page past the end is empty; \
               a spell carries its category and how long it lasts.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SPELL-BOOK"),
        station: "dereth-testkit::cpu::plugins::scenario_the_spell_book_is_read_whole_or_a_page_at_a_time",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.host.a-door-is-open-or-shut-as-the-clients-own-body-of-it-is",
        says: "A door is open or shut, to a plugin's read of it, as the body the client \
               simulates for it is: the server tells a door's opening and closing \
               by its motion alone, and the client's animation of the door makes its body ethereal \
               and solid again. A door the server opened by its motion reads open once its body is \
               ethereal, and shut once the close has made it solid, though the server's description \
               of it says solid throughout; an object the client holds no body for is as the server \
               described it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1801-DESKTOP-DOORS"),
        station: "dereth-client-shell::lib::front_end::plugin_tests::a_door_the_server_opens_by_its_motion_is_open_to_a_plugin_while_its_body_is",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.host.a-host-that-draws-nothing-passes-every-core-case",
        says: "A host that draws nothing (a headless or a terminal client) offers none of the \
               capabilities that need the game drawn (the overlays, presses on the map, picks in \
               the world, the camera, the world's light, the game's pictures and its own panels), \
               and passes every case of the Core conformance profile; a plugin that requires the \
               world's light is refused there.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CORE-NO-DRAWING"),
        station: "dereth-testkit::cpu::plugins::scenario_a_host_that_draws_nothing_passes_every_core_case",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.host.a-plugin-reads-how-far-the-host-backs-each-capability",
        says: "host.capabilities names each capability the host offers with how far it backs it: full, kept \
               and not drawn, or kept in the parts it names; one it does not offer is absent.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-HOST-BACKING"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_reads_how_far_the_host_backs_each_capability",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.host.every-capability-a-host-names-is-backed",
        says: "Each capability a host says it has lets a plugin hear every event that capability \
               brings: a host names none it does not back.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CAPABILITIES-BACKED"),
        station: "dereth-testkit::cpu::plugins::scenario_every_capability_a_host_names_is_backed",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.host.from-one-zero-a-plugin-meets-only-the-contract-it-declares",
        says: "On a host of API 1.0 or later, a plugin meets only the contract its manifest \
               declares, a 0.x draft read as 1.0: an operation or action newer than that answers \
               as unknown, subscribing to a newer event fails and the event never reaches it, and \
               `host.has` answers false for a newer capability, as an older host would, unless \
               the manifest lists that capability (what it brings, or names begin with its name, \
               is then there). Before 1.0 nothing is held back. Each operation, event, action and \
               capability records the contract version that added it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-VERSION-GATE"),
        station: "dereth-testkit::cpu::plugins::scenario_from_one_zero_a_plugin_meets_only_the_contract_it_declares",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.host.the-lua-layers-read-from-their-files-run-alone-and-pass-the-core-and-ui-cases",
        says: "A Lua engine built from its layers' files alone, the bindings every game shares, \
               Dereth's layer over them and the libraries for UtilityBelt's scripts, read as it \
               runs rather than built in, passes every Lua case of the Core and UI profiles.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CONTRACT-LUA-LAYERS"),
        station: "dereth-testkit::cpu::plugins::lua_layers::scenario_the_lua_layers_read_from_their_files_run_alone_and_pass_the_core_and_ui_cases",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.immediate.a-drop-reaches-a-plugins-own-window-only-where-it-is-drawn",
        says: "A game object let go over a plugin's window of its own drawing reaches that plugin \
               only where the window is drawn at least at the visible minimum: over a window that \
               takes the pointer but shows nothing there, or is drawn too faint to see, the drop is \
               the host's, and the plugin hears nothing and has no gesture of it; over a window \
               drawn behind those, the plugin hears the drop as the player's gesture.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-DROP-WHERE-DRAWN"),
        station: "dereth-testkit::cpu::plugins::immediate::scenario_a_drop_reaches_a_plugins_own_window_only_where_it_is_drawn",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.immediate.a-game-object-is-dragged-between-the-hosts-windows-and-a-plugins-own",
        says: "A game object the player carries on the pointer is a frame fact, and let go over \
               one of a plugin's windows of its own drawing it reaches that plugin, with the place; \
               a plugin that starts a drag from a press on its window has the object carried as \
               the player's and hears how it ended (the host's own drop, a plugin's window, or \
               given up); without a press the drag is refused.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-DRAG"),
        station: "dereth-testkit::cpu::plugins::immediate::scenario_a_game_object_is_dragged_between_the_hosts_windows_and_a_plugins_own",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.immediate.a-plugins-own-windows-are-kept-as-its-last-frame-drew-them",
        says: "A host with no screen keeps a plugin's windows of its own drawing as its last frame drew \
               them, with the textures it made, filled and released; a frame or texture past the rules \
               is refused whole and the last one stays; the plugin is told the screen once as it \
               starts.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-IMMEDIATE-FRAMES"),
        station: "dereth-testkit::cpu::plugins::immediate::scenario_a_plugins_own_windows_are_kept_as_its_last_frame_drew_them",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.immediate.a-plugins-own-windows-take-no-input-while-the-host-covers-them",
        says: "While the host's loading screen covers the interface, the plugins' windows of \
               their own drawing are not drawn and take no input: a press where one stands \
               reaches no plugin window; with the interface shown again, it does.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-OWN-WINDOWS-COVERED"),
        station: "dereth-client-shell::lib::front_end::plugin_tests::a_plugins_own_window_takes_no_input_while_the_host_covers_the_interface",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.immediate.a-press-focuses-a-plugins-own-window-and-keys-follow-the-focus",
        says: "A press on a plugin's own window reaches it in its pixels and gives the window the \
               focus; keys reach the focused window while it takes the keyboard; a press where only a \
               window that takes no pointer stands is the game's and takes the focus away; Escape \
               reaches the window once and a second gives the focus back to the game.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-IMMEDIATE-FOCUS"),
        station: "dereth-testkit::cpu::plugins::immediate::scenario_a_press_focuses_a_plugins_own_window_and_keys_follow_the_focus",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.immediate.every-interface-drags-items-between-its-windows-and-a-plugins-own",
        says: "Under the modern, the classic and the Horizon interface alike, an item the player \
               drags from a pack and lets go over a plugin's own window reaches that plugin and \
               moves nowhere; and an item a plugin puts on the pointer from a press on its window is \
               carried as the interface's own drag, which its own drop puts down where it is let go, \
               and the plugin hears it ended there. The drag frame fact names an item from the frame \
               after the one the interface picks it up on.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-DRAG-INTERFACES"),
        station: "dereth-client-shell::lib::front_end::plugin_tests::under_modern_an_item_is_dragged_between_the_pack_and_a_plugins_own_window",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.immediate.text-reaches-a-plugins-own-window-only-while-it-has-the-focus",
        says: "Typed and pasted text reach a plugin's own window only while it has the focus and takes \
               text, the clipboard read only on the player's paste keystroke; the plugin copies to the \
               clipboard only while its window has the focus.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-IMMEDIATE-TEXT"),
        station: "dereth-testkit::cpu::plugins::immediate::scenario_text_reaches_a_plugins_own_window_only_while_it_has_the_focus",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.interfaces.a-plugins-hotkey-and-marks-work-under-every-interface",
        says: "A plugin's hotkey runs its command, and its markers and shapes are drawn in the \
               world, under the modern, the classic and the Horizon interface alike. Control, Shift \
               and Alt are let go when the window loses the focus.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-EVERY-INTERFACE"),
        station: "dereth-client-shell::lib::front_end::plugin_tests::a_plugins_hotkey_runs_its_command_and_its_mark_is_drawn_in_the_world_under_every_interface",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.interfaces.a-plugins-windows-and-huds-are-drawn-under-every-interface",
        says: "A plugin's window, its HUD and the plugin bar are drawn under the modern, the \
               classic and the Horizon interface alike, and a click on the window's button reaches \
               the plugin once under each: Horizon seats the window among its own windows, the \
               others draw it in the game's font and colours over the game.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-WINDOWS-EVERY-INTERFACE"),
        station: "dereth-client-shell::lib::front_end::plugin_tests::a_plugins_window_and_hud_are_drawn_under_every_interface_and_a_click_on_its_button_reaches_it",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.interfaces.a-press-on-each-interfaces-map-is-told-to-the-plugins",
        says: "A press on the world map of the modern, the classic and the Horizon interface \
               reaches the plugins listening with the place under the pointer, the place a map \
               marker of theirs is drawn on there, and the button pressed.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-MAP-CLICKS-EVERY-INTERFACE"),
        station: "dereth-client-shell::lib::front_end::plugin_tests::a_press_on_each_interfaces_map_reaches_the_plugins_with_the_place_under_the_pointer",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.interfaces.switching-interfaces-leaves-no-plugin-surface-behind",
        says: "Switching interfaces with plugins loaded leaves nothing of the last one behind: \
               the question is asked only by the interface shown, the markers stay drawn, a key \
               let go under one interface is not held under the next, and the plugin windows' \
               places among the modern interface's windows go when it does.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SWITCH-CLEAN"),
        station: "dereth-client-shell::lib::front_end::plugin_tests::switching_interfaces_with_plugins_loaded_leaves_nothing_of_the_last_interface_behind",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.interfaces.under-classic-a-plugin-window-and-hud-are-drawn-on-the-device",
        says: "Under the classic interface a plugin's window is drawn on the device over the \
               interface's windows, framed and lettered in the classic interface's own art, text \
               and colours, its HUD with it, and a click on its button reaches the plugin.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-WINDOWS-CLASSIC-DRAWN"),
        station: "dereth-client::gpu::ui::plugin_windows::under_the_classic_interface_a_plugin_window_and_hud_are_drawn_in_its_own_art_and_its_button_reaches_the_plugin",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "plugins.interfaces.under-horizon-a-plugin-window-is-drawn-on-the-device-in-its-art",
        says: "Under Horizon a plugin's window is drawn on the device in Horizon's own art, a click \
               on its button reaches the plugin, and once it is closed nothing of it is drawn.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-WINDOWS-HORIZON-DRAWN"),
        station: "dereth-client::gpu::ui::plugin_windows::under_horizon_a_plugin_window_is_drawn_in_its_art_its_button_reaches_the_plugin_and_closed_it_is_gone",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "plugins.interfaces.under-modern-a-plugin-window-stands-among-the-interfaces-windows",
        says: "Under the modern interface a plugin's window stands among the interface's own \
               windows: one of the interface's opened over it is drawn over it and takes the \
               press there, and a press on the plugin's window brings it in front of that one.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-WINDOWS-INTERLEAVED"),
        station: "dereth-client-shell::lib::front_end::plugin_tests::under_modern_a_plugin_window_stands_among_the_interface_s_windows_and_a_press_brings_it_forward",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.load.a-found-plugin-is-listed-off-until-the-player-ticks-it",
        says: "Every plugin the client finds in its plugins folder or among the ones that come \
               with it is listed, by `/plugin list` and in the plugin panel, and disabled: none \
               is loaded until the player enables it, by `/plugin enable <id>` or the panel's \
               Enable button, and then it loads as any plugin does. The client remembers which \
               are enabled, so it loads those at its next start and no other, and \
               `/plugin disable <id>` unloads one. A plugin of the same id among those named to \
               load is that one. A client built from the repository finds none of the \
               repository's plugins by itself.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-FOUND"),
        station: "dereth-testkit::cpu::plugins::scenario_a_found_plugin_is_listed_off_until_the_player_ticks_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.load.a-manifest-naming-an-x-capability-is-refused",
        says: "A manifest naming a capability that begins with `x-`, required or optional, is \
               refused as naming an unknown capability: no capability's name begins so. The \
               plugin is not loaded, and the player is told which name and why.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-EXTENSIONS"),
        station: "dereth-testkit::cpu::plugins::scenario_a_manifest_naming_an_x_capability_is_refused",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.load.a-one-x-host-runs-a-plugin-for-any-zero-x-as-one-for-one-zero",
        says: "A host of contract 1.x runs a plugin whose manifest declares any 0.x draft as one \
               written for 1.0, and one declaring 1.0 up to its own minor; it refuses a newer \
               minor or another major, naming both versions. A host still on a 0.x draft runs \
               only plugins of 0.x up to its own minor.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-ZERO-AS-ONE"),
        station: "dereth-testkit::cpu::plugins::scenario_a_one_x_host_runs_a_zero_x_plugin_as_one_for_one_zero",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.load.a-plugin-a-launcher-offers-starts-on-and-an-untick-is-kept",
        says: "A plugin the launcher offers the client (one it installed, or one in a folder on \
               this computer it lists) is ticked the first time the client finds it, and loads \
               with no tick from the player; a plugin found any other way waits for its tick. \
               After that the player's tick decides: one they turn off stays off at every start, \
               though the launcher offers it still, and a plugin that replaces one they turned \
               off is not turned on for them. The browser client's start page offers the plugins \
               added and installed there in the same way, and Dereth Plugins in the retail \
               client the launcher's.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-OFFERED"),
        station: "dereth-plugin-host::lib::tests::a_plugin_a_launcher_offers_is_ticked_at_first_and_an_untick_is_kept",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.load.a-plugin-for-a-newer-contract-is-refused-for-its-version-first",
        says: "The client reads a plugin's game and contract version before the rest of its \
               manifest: a plugin for a newer contract than the client's is not loaded, and the \
               player is told the version it needs and the one the client has, though its \
               manifest also holds keys, capabilities or files this client does not know.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-VERSION-FIRST"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_for_a_newer_contract_is_refused_for_its_version_first",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.load.a-plugin-that-needs-what-the-host-lacks-is-refused-with-the-reason",
        says: "A plugin that needs something this client does not offer is not loaded, and the \
               player is told what is missing; one that lists as optional something the client \
               does not know is loaded, and is told the client does not have it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LOAD"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_that_needs_what_the_host_lacks_is_refused",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.load.a-plugin-that-replaces-another-keeps-what-the-player-had-under-it",
        says: "A plugin whose manifest says it replaces another (a plugin renamed to a new id) is \
               turned on where the player had turned the other on, and opens each of its stores \
               from the other's where it has none of its own, keeping it under its own id from \
               then on and leaving the other's as it was.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REPLACES"),
        station: "dereth-plugin-host::lib::tests::a_plugin_that_replaces_another_is_on_where_it_was_and_keeps_its_stores",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.load.plugin-opens-the-panel-with-nothing-to-turn-on-first",
        says: "`/plugin` is a command in every client that runs plugins, from the start and with \
               nothing to turn on first: it opens the plugin panel, which lists the plugins found, \
               even with none loaded or none at all. There is no setting that turns plugins off; \
               a profile written while the client had its Plugins (experimental) setting reads as \
               any other, and its line for the setting is left as it was, unread.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-COMMAND"),
        station: "dereth-plugin-host::lib::tests::the_plugin_command_opens_the_panel_with_nothing_to_turn_on_first",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.load.the-chat-says-when-a-plugin-loads-reloads-unloads-is-enabled-or-disabled",
        says: "The chat says, one line each and by the name the plugin's manifest gives it (its \
               id where it gives none), when a plugin is loaded (at the start, or for any reason \
               but the player's Enable or Reload), reloaded, unloaded (for any reason but \
               Disable), enabled and disabled: `[Plugins] XP Meter enabled.` Reload All says \
               each plugin's reload.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LIFE-LINES"),
        station: "dereth-plugin-host::lib::tests::the_chat_says_when_a_plugin_loads_reloads_unloads_is_enabled_or_disabled",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.load.the-plugin-panel-enables-disables-and-reloads",
        says: "The plugin panel lists every plugin with its version and state, and why the one \
               chosen stopped, under five buttons: Enable, lit for a plugin that is not running, \
               which ticks it and loads it (or starts it again after a fault); Disable, lit for \
               one that is ticked, which unticks it and unloads it; Reload, lit for one running; \
               Reload All, lit while any runs; and Forget, lit for one the player agreed to run \
               outside the sandbox. A plugin disabled and enabled again runs. The panel shows no \
               world policy, console or HUD toggle.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-PANEL-BUTTONS"),
        station: "dereth-plugin-host::lib::tests::the_plugin_panel_lists_the_plugins_and_lights_each_button_for_the_one_chosen",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.load.with-no-plugins-the-panel-says-there-are-none",
        says: "With no plugin loaded and none that comes with the client, the plugin panel and \
               `/plugin list` say \"No plugins yet.\" and nothing more.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NONE"),
        station: "dereth-plugin-host::lib::tests::with_no_plugins_the_panel_and_the_list_say_there_are_none",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.messages.a-plugin-reads-each-message-decoded-and-can-send-none",
        says: "A plugin hears each message the client sent and received, by its name in the opcode \
               table or as any message, with the fields its decoder reads, and the stream has no \
               way to send.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-MESSAGES"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_reads_each_message_decoded_and_can_send_none",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-body-checking-a-route-is-put-down-resting-on-the-floor",
        says: "The body the planner walks a route with is put down at a place as a body standing \
               on that floor is: its feet raised until none of its spheres reaches below them (a \
               person's by 5 mm), since the world refuses a body sunk into its floor wherever it \
               does not lift it out. In Holtburg's Training Academy every clear place is stood \
               on, the hive's floor among them, where a person put with their feet on the floor \
               is refused.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-STANDS"),
        station: "dereth-navigation::dat::standing::a_body_is_put_down_resting_on_the_floor_where_one_with_its_feet_in_it_is_refused",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-body-steps-across-a-narrow-gap-between-floors-a-step-apart",
        says: "Where two floors a step apart in height lie a narrow gap apart (two sampling columns \
               or less, under 0.75 m: a crack between a dais and its steps, a riser between treads), \
               the client's planner joins them, standing the body on the higher edge, as a body far \
               wider than the gap steps across it; a wall in the gap still stops it. In the Holtburg \
               Redoubt, a dais 0.92 m above the floor is planned onto by its steps and off again, and \
               a body walks both.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-NARROW-GAP"),
        station: "dereth-navigation::dat::gaps::the_holtburg_redoubts_dais_is_walked_onto_from_its_floor_and_off_again",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-character-who-dies-on-a-journey-stays-down",
        says: "A journey ends (`dead`) the frame its character dies, and nothing a journey, a \
               plugin's held control or run lock, or the window losing focus presses moves the \
               dead body, at any frame rate: it stays down until the server stands it up, and then \
               runs again.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-DEATH"),
        station: "dereth-client::dat::movement::death_stays_down::a_character_who_dies_on_a_journey_stays_down_and_the_journey_ends",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-characters-recalls-are-learned-where-they-land",
        says: "The character's recalls are learned for it and kept across sessions: where each \
               recall the player or a journey sets off lands it, a tie's recall too the first \
               time it is used; Portal Recall's from each portal taken; a portal tie's from the \
               destination of the portal tied to, and Lifestone Recall's from the lifestone tied \
               to, once the server says the tie took; the lifestone command's from where the \
               character stood when a lifestone took its spirit; the Marketplace recall's from where this world's places name the \
               Marketplace. A recall spell or item whose spell sends to a fixed place (a recall \
               gem's) lands, until it is used, where the world's places say the spell sends. A \
               journey plans with a recall only once its landing is known.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-RECALLS-LEARNED"),
        station: "dereth-client-runtime::lib::travel::recalls::tests::a_recall_used_by_hand_is_learned_where_it_lands_and_kept_for_the_character",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-door-no-use-opens-is-opened-by-its-lever",
        says: "A door that cannot be used, which the server publishes a lever for, is planned                as passable: at it the walk goes to the nearest lever a walk reaches, uses it, whether or not the character can walk through it (a                plate is stepped on), and walks through once the door stands open, going back to                the lever a few times if it shuts first; with no lever reached, the door is                planned round.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-LEVER-DOOR"),
        station: "dereth-client-runtime::lib::travel::tests::a_door_no_use_opens_is_opened_by_walking_to_its_lever_and_using_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-door-no-use-opens-is-planned-round-at-once",
        says: "A closed door whose description says it cannot be used (a prison door a lever                elsewhere opens) is planned round from the start, as a locked one is, unless the server publishes a lever for it: the client                sends no use for it, so no answer would ever say it is locked.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-UNUSABLE-DOOR"),
        station: "dereth-client-runtime::lib::travel::tests::a_door_that_says_it_cannot_be_used_is_planned_round_at_once",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-door-that-will-not-open-ends-the-journey-and-says-so",
        says: "A door on a journey's way that will not open does not hold the journey. One the \
               server answers as locked is used once and planned round; one that stays shut with \
               no answer gets four uses, is planned round, and with no other way gets four more. \
               Where no walk then goes round it, the journey fails naming a shut door.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-DOOR-SHUT"),
        station: "dereth-client-runtime::lib::travel::tests::a_door_that_never_opens_and_never_answers_ends_the_journey_after_a_bounded_number_of_uses",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-drop-is-taken-only-where-the-character-lands-unhurt",
        says: "A journey takes a drop off a ledge only where the character lands from it unhurt: \
               the server hurts a landing faster than about one and a half times the \
               character's own full-power jump speed, which its burden, its jump skill and the \
               world's jump scale set, so the highest drop taken is the one a hop off the ledge \
               with the least jump lands from at one and a half times it. A character whose jump \
               is not known takes none. Colier Mine's floors under its 12-metre holes are \
               reached so by a character jumping at 10.5 metres a second, and not by one at 10. \
               This is the default: a journey's `max_fall_health_share` (the Navigator's Falls \
               setting) lets it take a drop that hurts too, up to that share of the character's \
               health.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-RR1003-FALL-DAMAGE"),
        station: "dereth-navigation::dat::drops::colier_mines_floors_under_its_holes_are_reached_from_its_entrance_by_a_drop",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-drop-that-hurts-is-taken-only-within-the-share-of-health-allowed",
        says: "A journey given a share of the character's health a drop may cost \
               (`max_fall_health_share`, from 0 to 1, refused outside it; the Navigator's Falls \
               setting: none, or up to 10%, 25% or 50% of health) also takes a drop off a ledge \
               that hurts, where what it costs, with the journey's other drops, is at most that \
               share of the character's health now. The cost is retail's server's measured amount for the landing of a hop off the \
               ledge with the least jump: none under one and a half times the character's \
               full-power jump speed, otherwise 0.325 (v - 1.46 vj)^1.5 points for a landing at \
               v by a character jumping at vj, and at least one. With no share, a share worth less \
               than a point, or the character's health not known, only a drop it lands from \
               unhurt. Colier Mine's floor at -12 m, under a 12-metre hole, is reached so by a \
               character jumping at 10 metres a second with 40 points of health at a quarter, and \
               not without a share. A way down by several drops, each within the share and more \
               than it together, is not taken. Ways are weighed by their seconds and ten seconds \
               for each point a fall costs, so where the time is close a journey takes cheaper \
               falls over a dearer one: a 2.9-metre drop that does not hurt and a 6.2-metre one \
               over one of 9.7 metres a few seconds quicker. A journey's seconds are the trip's \
               own.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-RR1004-FALL-DAMAGE-AMOUNT"),
        station: "dereth-navigation::dat::drops::a_drop_that_hurts_reaches_colier_mines_lower_floor_only_within_the_share_of_health_allowed",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-dungeon-walked-into-from-the-land-is-planned-whole",
        says: "A dungeon that goes on under a building is planned over every one of its rooms, \
               though the character walked in from the land and holds only the building's rooms \
               and those in sight: a walk from deep inside it is found.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-DUNGEON-FROM-LAND"),
        station: "dereth-navigation::dat::steering::a_walk_goes_on_inside_a_dungeon_walked_into_from_the_land",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-dungeons-drops-are-links-of-its-mesh-marked-and-never-walked",
        says: "The client's planner finds a dungeon's drops off its ledges when it builds the dungeon's \
               mesh and holds them as links of it, kept with it between sessions: marked, never \
               walked, so that a walk a way only a drop leads on names the drop rather than \
               taking it; a journey takes it only where nothing else leads on.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-DROP-LINKS"),
        station: "dereth-navigation::dat::mesh::a_dungeons_drops_are_links_of_its_mesh_kept_with_it_and_never_walked",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-follow-holds-within-range-until-stopped",
        says: "A follow closes on its object to within range and holds there until it is stopped, which \
               lets the run lock go and fails the follow as stopped.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-FOLLOW"),
        station: "dereth-testkit::cpu::plugins::scenario_a_follow_holds_within_range_until_stopped",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-follow-steers-while-running-and-keeps-pace",
        says: "A follow turns while it runs and stops to turn only where the way turns more than \
               45 degrees; it aims where its object is going, eases off to a walk near its range \
               while the object moves away, stands only within range of an object that is not \
               moving away, stops behind an object that stops without passing it (as soon as its \
               movement says so, before its place does), and goes round the corner the object \
               turned when something stands between them.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-FOLLOW-PACE"),
        station: "dereth-plugin-host::lib::nav::follow_tests::a_follower_runs_a_loop_behind_its_leader_without_stopping_or_falling_behind",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-held-control-runs-on-through-the-plugins-turns",
        says: "In a session the player entered, a plugin that holds the forward key with a motion \
               of no time and corrects its heading every second runs on through every turn: the \
               key stays held, its motion pending, the client sends the key's press and release \
               alone, and the body never slows under 1 m/s.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-HELD-RUN"),
        station: "dereth-headless::dat::presentation::smooth_movement::a_held_forward_key_runs_on_through_the_plugins_turns",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-held-motion-presses-a-movement-control-for-the-time-asked",
        says: "A held motion presses one of the game's movement controls (a step forward or back, \
               a sidestep or a turn), with the walk key when asked, for the time asked and then \
               lets it go; an unknown motion, or one held longer than ten seconds, is refused. \
               One asked for while the server hides the character, as it does from a teleport \
               until the client's portal screen ends, is pressed once it is shown again, and so \
               is a jump; a turn's three seconds are counted from then too. One the character isn't \
               shown for within thirty seconds fails.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-MOTION"),
        station: "dereth-testkit::cpu::plugins::scenario_a_held_motion_presses_a_movement_control_for_the_time_asked",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-journey-a-door-stops-says-which-door-and-goes-through-once-it-is-opened",
        says: "A journey a shut door stops fails saying which door (its object, its name) and                why (locked, no answer, no lever reached, the lever did not open it), with the                lock's resistance once the door is appraised; the door leg says the same. A                plugin that opens the door itself (a key, a lockpick) goes again, and the journey                goes through it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-DOOR-EVENTS"),
        station: "dereth-testkit::cpu::plugins::scenario_a_journey_a_door_stops_says_which_door_and_goes_through_once_it_is_opened",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-journey-between-two-parts-of-a-dungeon-takes-the-portal-inside-it",
        says: "A journey between two parts of a dungeon that no walk joins goes by the portal \
               linking them, however near the two places are, and with no portal known out of \
               the part the character stands in there is no journey: from a new character's first \
               rooms in the Training Academy, its exit portal is not walked to.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-DUNGEON-PARTS"),
        station: "dereth-navigation::dat::parts::a_journey_between_parts_of_a_dungeon_takes_its_portal_and_none_leaves_a_part_with_no_way_out",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-journey-creatures-stop-says-which-and-does-not-go-back-and-forth",
        says: "A journey with a creature standing on each of two ways tries each once and fails, \
               saying `blocked` and which creature stopped the character last; it does not go \
               back and forth between them, however far apart they stand. A way a creature \
               stopped the character on is taken again once that creature has moved or gone.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-CREATURE-BLOCKS"),
        station: "dereth-testkit::cpu::plugins::scenario_a_journey_a_creature_stops_says_which_creature",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-journey-needs-its-domain-and-ends-when-stopped-or-interrupted",
        says: "A journey with no gesture behind it needs the world's leave for navigation; \
               stopping ends it as stopped, and the player's own movement as interrupted.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-JOURNEY-GATE"),
        station: "dereth-testkit::cpu::plugins::scenario_a_journey_needs_its_domain_and_ends_when_stopped_or_interrupted",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-journey-out-of-the-academy-hands-jonathans-token-back",
        says: "From a part of the Training Academy no portal leaves (its first rooms, where a new \
               character starts), a journey out plans Jonathan's token handed back as a leg: \
               walk to him, take his Academy Exit Token, give it back, and arrive where the \
               Academy's own exit portal sends, as the server's published table or a use \
               has told; a portal out of the same part is taken before it, from the exit \
               portal's part the portal is taken, and with no way out known there is no \
               journey. The Academy is known by the character-creation table's starts and \
               Jonathan by his name where the world shows him standing.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-ACADEMY-EXIT"),
        station: "dereth-headless::dat::presentation::navigator_plans_the_academy_exit::a_plan_out_of_a_recorded_academy_hands_jonathans_token_back",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-journey-reaches-a-dungeon-through-the-portal-that-leads-there",
        says: "A journey to a dungeon walks to the portal that leads there, uses it and walks on to the goal; its legs and what the use taught reach the plugin as events, its promise settles on arrival, and the world's store keeps the portal's destination as learned.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-JOURNEY"),
        station: "dereth-testkit::cpu::plugins::scenario_a_journey_reaches_a_dungeon_through_the_portal_that_leads_there",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-journey-reaches-land-walled-off-from-here-through-the-portal-that-leads-in",
        says: "The land is split into the regions a walk joins (read from the player's own \
               landblocks: walkable slopes, and no deep sea), so land walled off from the land \
               round it (a crater, a plateau, an island) is reached through the portal that \
               leads in, as Mt Esper's crater is through the Crater Pathway; where no portal \
               known leads in, the journey says the land there is walled off.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-LAND-REGIONS"),
        station: "dereth-client-runtime::lib::planning::land_region_tests::a_journey_into_mt_espers_crater_goes_through_the_crater_pathway",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-journey-sets-out-in-a-session-the-player-entered",
        says: "A journey a plugin asks for in a session the player entered (not only a scripted \
               run) sets out from where the character stands once it is in the world, is carried \
               out and settles; out of the world none is carried out.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-PLAYER-SESSION"),
        station: "dereth-headless::dat::presentation::navigator_go::the_navigators_go_walks_the_character_to_its_target_in_a_players_own_session",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-journey-to-a-person-named-by-a-place-ends-within-use-range-of-them",
        says: "A journey to an object whose own place no walk gets to ends within its use range, \
               measured between the two bodies as a use is (3 metres where its use radius is not \
               known), and one to a place given a reach ends within that reach: Holtburg's elder \
               shopkeeper, in a booth no walk gets into, is reached at his window, and an object \
               used from nearer than a body gets fails as out of use range.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1840-USE-RANGE"),
        station: "dereth-client-runtime::lib::travel::tests::a_walk_to_use_an_object_ends_inside_its_use_range_between_the_two_bodies",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-journey-to-someone-behind-a-counter-ends-within-reach-of-them",
        says: "A journey to someone no walk reaches, a shopkeeper in a booth with a window onto \
               the street, walks to the place nearest them that a walk reaches, within reach of \
               them, and settles there as arrived.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-APPROACH"),
        station: "dereth-headless::dat::presentation::navigator_go_to_a_booth::the_navigators_go_to_a_shopkeeper_in_a_booth_walks_to_his_window_and_arrives",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-journeys-way-runs-on-past-a-windows-edge",
        says: "The guide drawn along a journey's way runs on ahead of the character all along a \
               walk: a walk too long for one window asks for its route on past the window's edge \
               as it sets out and the way runs on along it, a long straight stretch is shown in \
               short steps (never taken for a portal's jump), and a walk planned again shows the \
               way it followed until the new one comes.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-WAY-AHEAD"),
        station: "dereth-client-runtime::lib::travel::tests::a_walk_asks_for_the_route_past_a_windows_edge_as_it_sets_out_and_shows_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-jump-faces-its-heading-charges-for-the-time-asked-and-leaps-the-way-held",
        says: "A jump turns the character to its heading, presses the jump and charges it for the \
               time asked, holding the walk key and the direction it leaps in, then lets go: the \
               leap; with no direction it goes straight up. The player's own movement while it \
               charges puts it down without a leap, and a charge past the full power bar or an \
               unknown direction is refused.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-JUMP"),
        station: "dereth-testkit::cpu::plugins::scenario_a_jump_faces_its_heading_charges_for_the_time_asked_and_leaps_the_way_held",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-large-object-across-the-way-ahead-is-walked-round",
        says: "An object that comes in sight across the way ahead is found in the way by its own \
               shapes, wherever they reach, not only by where it stands, and the walk is planned \
               again round it before the body walks into it: a fence or a wall in a villa's yard \
               whose middle is well off the way.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-LARGE-OBSTACLE"),
        station: "dereth-client-runtime::lib::travel::tests::a_large_object_whose_shapes_cross_the_way_ahead_sends_the_walk_round_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-learned-store-cut-short-mid-line-reads-its-whole-lines",
        says: "A world's file of learned places or portals whose last line was cut off part way, \
               by a crash as it was written, is read up to that line, and saved whole with what \
               the session learns.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-STORE-CUT-SHORT"),
        station: "dereth-client-runtime::lib::travel::store_files_tests::a_store_file_cut_short_mid_line_reads_its_whole_lines_and_is_saved_with_what_is_learned",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-learned-store-survives-a-write-cut-short",
        says: "The places and portals a world's client learned are kept in files it replaces whole: \
               a save cut short, by a crash or a full disk, leaves the file as it was before \
               that save, and nothing beside it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-STORE-REPLACED-WHOLE"),
        station: "dereth-client-runtime::lib::platform::files::tests::a_replace_cut_short_leaves_the_old_file_whole_and_nothing_beside_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-learned-store-that-does-not-read-is-never-written-over",
        says: "A world's file of learned places or portals that is there but does not read (a \
               later client's, or damaged other than in a last line cut short) is never written \
               over: the session keeps what it learns in memory, says once that it leaves the \
               file as it is, and the file stays byte for byte.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-STORE-UNREAD-KEPT"),
        station: "dereth-client-runtime::lib::travel::store_files_tests::a_store_file_that_does_not_read_is_left_byte_for_byte_and_the_session_keeps_what_it_learns",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-line-into-a-dungeon-room-not-loaded-cannot-be-told",
        says: "In a dungeon, whose rooms are loaded as the player's room sees them, a line of sight \
               or a ray that starts in a room not loaded, gets to one or goes through one cannot be \
               told, and no place to stand there can; one a loaded wall stops first is blocked.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-SIGHT-ROOMS"),
        station: "dereth-client::dat::world::interior_sight_probe::a_line_into_a_room_not_held_cannot_be_told_until_it_is_held",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-list-of-known-places-that-narrows-nothing-answers-a-page-nearest-first",
        says: "nav.known_places and nav.known_portals asked with nothing that narrows them answer \
               a page, the hundred nearest the character unless a limit says, and the next page \
               from where the last ended, an empty one past the end; an ask that narrows answers \
               every match as before, and no ask answers more than 250.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-KNOWN-PLACES-PAGED"),
        station: "dereth-testkit::cpu::plugins::scenario_a_list_of_known_places_that_narrows_nothing_answers_a_page_nearest_first",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-motion-with-no-time-is-held-until-the-plugin-lets-it-go",
        says: "A motion asked for with no time holds its movement control until the plugin lets \
               that control go, then completes saying how long it was held; letting go of another \
               control leaves it held.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-MOTION-HELD"),
        station: "dereth-testkit::cpu::plugins::scenario_a_motion_with_no_time_is_held_until_the_plugin_lets_it_go",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-move-along-the-clients-route-stands-only-to-turn-at-a-sharp-corner",
        says: "In a session the player entered, the client's walking route round a building walked \
               a corner at a time with moves to each corner turns as it runs and stands only to \
               turn at its sharp corner, for under a second in all.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-ROUTE-STANDS"),
        station: "dereth-headless::dat::presentation::smooth_movement::a_route_walked_a_corner_at_a_time_stands_only_to_turn_at_its_sharp_corner",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-move-along-through-packed-places-runs-them-as-the-places-listed",
        says: "A move along through places given packed, as parallel lists of numbers, runs \
               through them as through the same places listed, telling each in order as it is \
               reached as the place the lists' entries make; empty lists and lists of different \
               lengths are refused.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-MOVE-ALONG-PACKED"),
        station: "dereth-testkit::cpu::plugins::scenario_a_move_along_through_packed_places_runs_them_as_the_places_listed",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-move-chained-on-arrival-keeps-the-run-lock",
        says: "A plugin's move to a place started within a frame or two of its last one's arrival \
               takes the run lock over: moves in a row set it once, and it is let go once, after \
               the last. The client sets the run lock to the state asked, so asking twice in a \
               frame or two leaves it in that state, and the later of two asks stands.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-CHAIN"),
        station: "dereth-testkit::cpu::plugins::scenario_a_move_chained_on_arrival_keeps_the_run_lock",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-move-turns-as-it-runs-and-stops-to-turn-only-when-sharp",
        says: "A move turns the character as it runs, a turn key held while the target is more than \
               20° off and the rest set at once, and stops to turn in place only past 45°: moves \
               30° off the way the character faces or runs never stand to turn.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-MOVE-STEER"),
        station: "dereth-testkit::cpu::plugins::scenario_a_move_turns_as_it_runs_and_stops_to_turn_only_when_sharp",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-move-turns-toward-the-place-runs-and-stops-within-range",
        says: "A move to a place turns the character toward it, in place where it is far off to the \
               side, runs with the run lock while it is ahead, and lets the run lock go within \
               range, where its promise settles.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-MOVE"),
        station: "dereth-testkit::cpu::plugins::scenario_a_move_turns_toward_the_place_runs_and_stops_within_range",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-page-of-a-world-sized-list-of-known-places-fits-the-time-budget",
        says: "Over a world as large as the end of retail's, 12,600 places and 4,700 portals, an \
               unfiltered nav.known_places or nav.known_portals builds the values of its page \
               alone and fits half a plugin's default time budget.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-KNOWN-PLACES-BUDGET"),
        station: "dereth-plugin-host::lib::tests::an_unfiltered_list_of_a_world_sized_store_makes_one_page_and_fits_half_the_budget",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-path-move-cuts-no-corner",
        says: "A move along a plugin's own points cuts no corner: however wide its range, the \
               character runs up to each point before it turns for the next, and turns standing \
               at a corner sharper than 45 degrees.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-PATH-NO-CUT"),
        station: "dereth-navigation::lib::follow::tests::a_strict_route_runs_up_to_a_corner_before_it_turns_however_wide_its_range",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-path-move-honors-every-point-within-its-range",
        says: "A move along a plugin's own points comes within its range of every one, in order, \
               at any frame rate, on gentle bends and sharp corners alike; a point something \
               stands on counts reached from within range, and beyond it the move fails stuck.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-PATH-HONORED"),
        station: "dereth-navigation::lib::follow::tests::a_strict_route_comes_within_range_of_every_point_in_order_at_any_frame_rate",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-path-move-opens-a-shut-door-on-its-way",
        says: "A move along stops at a shut door across its way, uses it, and once it stands open \
               runs on through it; a door the server says is locked, or one still shut after four \
               uses, ends the move, saying which door and why.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-PATH-DOORS"),
        station: "dereth-testkit::cpu::plugins::routes::scenario_a_path_move_opens_a_shut_door_across_its_way_and_runs_on",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-path-move-runs-through-bends-without-stopping",
        says: "A move along a plugin's own points runs through bends of less than 45 degrees \
               without letting the forward key go, where the character can turn in them and come \
               within range of the point after.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-PATH-BENDS"),
        station: "dereth-navigation::lib::follow::tests::a_strict_route_runs_through_bends_under_the_sharp_angle_without_stopping",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-path-move-runs-through-its-points-with-the-forward-key",
        says: "A move along runs through each of a plugin's places in turn with the forward key and \
               never the run lock, telling each in order as it is reached; the plugin's next takes \
               the run over, and one that gets no nearer fails stuck with the key let go.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-MOVE-ALONG"),
        station: "dereth-testkit::cpu::plugins::scenario_a_path_move_runs_through_its_points_with_the_forward_key",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-plan-answers-the-journey-without-moving",
        says: "A plan answers a journey's legs and expected seconds without moving the character; with portals left out, a dungeon has no journey.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-JOURNEY-PLAN"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plan_answers_the_journey_without_moving",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-plugins-heading-corrections-while-running-send-only-position-reports",
        says: "In a session the player entered, a plugin running by its run lock that corrects its \
               heading a little every second has each correction set at once and told the server \
               by the position reports: the client sends only the run lock's two movement events, \
               and the body never slows under 1 m/s.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-SMOOTH-RUN"),
        station: "dereth-headless::dat::presentation::smooth_movement::narrow_corrections_while_running_send_no_movement_event_and_never_slow_the_run",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-plugins-movement-gives-way-when-the-server-takes-control",
        says: "When the server takes control of the character's movement, a plugin's movement ends and \
               the run lock the host set is let go.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-SERVER"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugins_movement_gives_way_when_the_server_takes_control",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-plugins-movement-goes-on-when-the-window-loses-focus",
        says: "The window losing focus drops the keyboard's movement commands, and the movement \
               controls the client's own steering holds (a plugin's movement, a journey's keys) are \
               pressed again at once, so the character runs on with the window in the background, \
               at its own frame rate or the background's.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-FOCUS"),
        station: "dereth-client::dat::movement::hook_held_controls::a_hooks_held_forward_key_runs_on_when_the_window_loses_focus",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-portal-no-walk-reaches-is-planned-round",
        says: "A journey takes the land for one place, so it may plan a walk to a portal that the                land does not join to where the character is (a portal on a plateau only other                portals lead to). When the walk finds no route there, the journey is planned again                without that portal; with no other way, it ends saying which portal no walk                reaches.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-UNWALKABLE-PORTAL"),
        station: "dereth-client-runtime::lib::travel::tests::a_portal_no_walk_reaches_is_planned_round_and_named_when_nothing_else_leads_on",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-refused-journey-says-why",
        says: "With no journey for the character, the planner plans once more over the portals                it refuses and names what those on the way ask: the journey ends as                `refused: needs level 15 for Crater Lair`, not only that there is no way.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-REFUSAL-REASON"),
        station: "dereth-client-runtime::lib::planning::refusal_tests::a_journey_a_portal_refuses_answers_with_what_it_asks",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-refused-portal-is-learned-and-the-journey-planned-again",
        says: "A portal that refuses the character is learned as refused, and the journey is planned again by another way, told with the reason.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-JOURNEY-REFUSED"),
        station: "dereth-testkit::cpu::plugins::scenario_a_refused_portal_is_learned_and_the_journey_planned_again",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-route-into-a-room-sunk-below-the-ground-is-found-and-walked",
        says: "The walking route from Shoushi's street to its healer, in a room sunk below the \
               ground the building stands on, goes down into the room and is walked there: the \
               building's shell bounds the walk only outdoors.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-SUNKEN-ROOM"),
        station: "dereth-navigation::dat::interiors::a_route_from_shoushis_street_down_into_its_healers_sunken_room_is_found_and_walked",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-route-is-followed-at-any-frame-rate",
        says: "A walking route is followed with the turn and forward keys at 60, 20, 10 or 5 \
               frames a second alike: the character aims a little ahead along it and runs \
               through its bends, cuts a corner only as far as the line across is walkable, \
               counts a waypoint passed by the ground a frame covered, lets a turn key go before \
               it overshoots, walks a leg it stopped on through the places the planner went \
               through, and plans round where it stopped when that fails too. In Holtburg's \
               Training Academy the walks from both courtyard portals, up the hive's ramp, to a \
               waypoint three metres off and into the woodpile arrive, never stuck.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-FRAME-RATE"),
        station: "dereth-navigation::dat::steering::academy_routes_that_went_wrong_are_driven_to_their_end_at_60_20_10_and_5_frames_a_second",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-route-runs-its-plain-points-as-one-movement",
        says: "A route of plain points is run through, round its wrap too, with the forward key \
               pressed once: no stop, no run lock, and each point told in order.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-ROUTE-RUNS"),
        station: "dereth-testkit::cpu::plugins::routes::scenario_a_route_runs_its_plain_points_as_one_movement",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-route-starts-where-asked-ends-near-and-stops-at-the-loaded-ground",
        says: "A walking route asked for from elsewhere starts there; one asked to end within a \
               distance of a place no walk reaches ends at the nearest place a walk does, within \
               it; one to a place off the loaded ground ends on that ground on the way there, not \
               complete; a distance outside more than 0 to 50 metres is refused.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-PATH-OPTIONS"),
        station: "dereth-testkit::cpu::plugins::queries::scenario_a_route_starts_where_asked_ends_near_and_stops_at_the_loaded_ground",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-route-stops-where-it-has-something-to-do",
        says: "A route stands for a pause and for a point's callback that waits, goes on after, \
               and stops where a callback raises an error.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-ROUTE-STOPS"),
        station: "dereth-testkit::cpu::plugins::routes::scenario_a_route_stops_where_it_has_something_to_do",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-route-to-an-upstairs-room-ends-on-its-floor",
        says: "A walk asked to go to a room, not a place in it, ends on that room's own floor: \
               the bowyer's upstairs room in Holtburg, not the shop under it where the \
               building stands.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-UPSTAIRS-CELL"),
        station: "dereth-client-runtime::lib::travel::tests::a_route_to_an_upstairs_room_goes_up_to_its_floor",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-route-to-someone-walled-off-ends-as-near-them-as-a-body-walks",
        says: "The walking route to someone whose own place no walk reaches ends at the place \
               nearest them that a walk does reach, within reach of them, and is walked there: \
               from the street or from inside his shop, Holtburg's elder shopkeeper is reached at \
               his window.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-APPROACH-ROUTE"),
        station: "dereth-navigation::dat::approach::a_route_to_holtburgs_elder_shopkeeper_ends_outside_his_window_from_the_street_or_the_shop",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-route-walks-round-a-wall-to-a-waypoint-out-of-sight",
        says: "A route of waypoints walks straight to a waypoint in a straight line of sight and along the \
               client's walking route to one behind a wall, round the wall rather than into it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-ROUTE-LEGS-PLANNED"),
        station: "dereth-testkit::cpu::plugins::navigator::scenario_a_route_walks_round_a_wall_to_a_waypoint_out_of_sight",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-routes-stretch-reaches-the-host-packed-not-a-table-a-place",
        says: "A route the routes library walks hands each stretch of up to 256 places to its move \
               along packed, as a few lists of numbers whatever the stretch's length, where the \
               same places listed are a table a place; places of two forms go as they are.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-ROUTE-PACKED"),
        station: "dereth-plugin-lua::lib::tests::a_routes_stretch_of_places_reaches_the_host_as_a_few_lists_not_a_table_a_place",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-search-finds-the-nearest-names-each-word-begins-and-goes-on-from-the-last",
        says: "nav.search finds the portals and places whose names have a word beginning with \
               each word typed, a name equal to the text typed first however far and then the \
               nearest the character, at most its limit (eight unless it \
               says) with the total that match, over the lists it asks for; a kind narrows the \
               places alone; and a search that goes on from the last, a key more, answers what \
               the same search asked afresh does.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-SEARCH"),
        station: "dereth-testkit::cpu::plugins::scenario_a_search_finds_the_nearest_names_each_word_begins_and_goes_on_from_the_last",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-turn-at-once-sets-the-heading-on-the-spot",
        says: "A turn a plugin asks for at once sets the heading on the spot, standing or \
               running: it is done by the next frame, with no turn of the client's and no turn \
               key, and a run lock stays on through it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-FACE-AT-ONCE"),
        station: "dereth-testkit::cpu::plugins::scenario_a_turn_at_once_sets_the_heading_on_the_spot",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-turn-beside-a-held-control-keeps-it-held",
        says: "A turn a plugin asks for while it holds a control with no time turns the character \
               as it moves, with a turn key held for a wide turn and at once for a narrow one, \
               and the control stays held, its motion pending, until the plugin lets it go.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-FACE-HELD"),
        station: "dereth-testkit::cpu::plugins::scenario_a_turn_beside_a_held_control_keeps_it_held",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-turn-while-running-keeps-the-plugins-run-lock",
        says: "A turn a plugin asks for while it runs by the run lock it set turns the character as \
               it runs, with a turn key held for a wide turn and at once for a narrow one, rather \
               than with the game's turn-to-heading, which would stop it: the run lock stays on \
               until the plugin lets it go.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-FACE-RUNNING"),
        station: "dereth-testkit::cpu::plugins::scenario_a_turn_while_running_keeps_the_plugins_run_lock",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-vtank-route-is-walked-point-by-point",
        says: "A route read from a VTank navigation file is walked point by point with the plugin's \
               movement, its pauses slept, and a route that runs once ends at its last point.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAVFILE"),
        station: "dereth-testkit::cpu::plugins::scenario_a_vtank_route_is_walked_point_by_point",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-walk-ends-short-of-a-portal-it-is-not-taking",
        says: "A walk to a place a portal stands on, which the journey is not taking, ends a \
               meter beyond the portal's own reach (how near its body a character comes \
               before it is taken), or six meters short when its body is not known, so the \
               character is not carried off by it; a portal no one is taken by touching is \
               walked up to, and the walk to a portal the journey uses goes onto it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-PORTAL-KEEP-OFF"),
        station: "dereth-client-runtime::lib::travel::tests::a_walk_ends_short_of_a_portal_it_is_not_taking_by_its_own_reach",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-walk-keeps-off-a-portal-it-is-not-taking",
        says: "A walk keeps off every portal in sight that it is not taking, a metre further than \
               a solid object of the same size, and plans round one that comes in sight by its \
               way; a portal the body stands at, or one a walk of the journey goes to, is no \
               obstacle.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-PORTAL-ON-THE-WAY"),
        station: "dereth-client-runtime::lib::travel::tests::a_walk_keeps_off_a_portal_it_is_not_taking_and_not_one_it_starts_or_ends_at",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-walk-meeting-a-closed-door-opens-it-at-once",
        says: "A walk whose route passes a closed door uses the door as soon as it is within \
               1.5 meters of the door's place on its level, also where the route's point before \
               the door lies inside the shut door, nearer than a body stands; it does not press \
               into the door until it is stuck.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-DOOR-REACH"),
        station: "dereth-navigation::lib::follow::tests::a_walk_meeting_a_closed_door_opens_it_at_once",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-walking-route-goes-round-walls-and-through-doors-and-a-line-of-sight-stops-at-them",
        says: "Asked without moving, the client answers a walking route round a wall to a monster \
               behind it, one through a closed door in a wall's gap naming the door to open, and \
               none to a place walled in; a line of sight is blocked by a wall and by a closed \
               door and clear across open ground.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-PATH"),
        station: "dereth-testkit::cpu::plugins::scenario_a_walking_route_goes_round_walls_and_through_doors_and_a_line_of_sight_stops_at_them",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.a-walking-route-on-the-retail-data-goes-round-a-building-and-a-line-of-sight-stops-at-it",
        says: "In a session the player entered, the client's line of sight to a place behind a \
               building is blocked and the one up the open street clear; its walking route there \
               bends round the building, longer than the straight line, and walked corner by \
               corner brings the character there, in sight of it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-PATH-RETAIL"),
        station: "dereth-headless::dat::presentation::path_and_sight::a_route_round_a_building_brings_the_character_behind_it_and_sight_stops_at_its_walls",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-way-only-a-drop-leads-on-is-taken-by-the-drop",
        says: "The client's planner never walks a drop by itself: where no walk reaches a place \
               but a drop off a ledge does (a metre of open air beyond the ledge, nothing to \
               catch the body before the floor below), the walk answers no route and names the \
               drop. A journey takes the drop, one way, only where no walk, portal, recall or \
               hand-back reaches the goal, and only a fall the body lands from unhurt: the body \
               walks to the ledge, hops off it with the least jump (the edge holds a walking \
               body back), and walks on from where it comes down. In the Black Dominion, below \
               the floor its stairs and ramps reach 48 m down from the portal, the way to its \
               bottom is six such drops of 6 to 12 metres; in Colier Mine its floors at -12 m \
               and 12 m are one 12-metre drop down a hole from its entrance. Where a walk \
               reaches, no drop is taken or looked for.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-DROP"),
        station: "dereth-navigation::dat::drops::a_journey_down_the_black_dominion_past_its_ledge_takes_the_drop_no_walk_takes",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.a-wide-turn-while-running-sends-a-key-turns-two-movement-events",
        says: "In a session the player entered, a plugin running by its run lock that turns 60° \
               every second turns with a turn key held, as a player's key turn: two movement \
               events for each (the key down and up), and the body never slows under 1 m/s.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-WIDE-TURN"),
        station: "dereth-headless::dat::presentation::smooth_movement::wide_turns_while_running_send_a_key_turns_two_events_and_never_slow_the_run",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.an-unloaded-or-suspended-plugin-lets-go-of-the-character",
        says: "A plugin unloaded or suspended in the middle of a movement lets go of the character: its \
               movement stops and the run lock it set is let go.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-RELEASE"),
        station: "dereth-testkit::cpu::plugins::scenario_an_unloaded_or_suspended_plugin_lets_go_of_the_character",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.handing-a-token-back-asks-the-player-first",
        says: "A journey that would hand a token back (leaving the Training Academy for good) asks \
               the player first, in the client's own yes-or-no box that every interface \
               shows, saying the Academy cannot be entered again; a yes carries it out, a \
               no, a box taken down unanswered, or no interface to show it ends the journey \
               as declined. A plugin's journey asks no one: it hands the token back only when \
               the plugin said it may, and otherwise ends at once, saying the player must \
               agree to leave the Academy. At the person the token is taken (the person used again a while \
               later when it does not come, a few times at most), given back once they have \
               done talking (again while it stays in the pack), and the journey waits to be \
               sent on once it has left the pack.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-ACADEMY-ASK"),
        station: "dereth-client-runtime::lib::dialogs::tests::a_journeys_question_is_asked_in_a_box_and_its_answer_or_its_loss_goes_back_to_the_journey",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.journeys-reach-a-portal-in-a-building-far-away",
        says: "A journey's planner tells a building's inside from a dungeon for a cell of a                landblock it has not loaded, from the cell file: a portal that stands in a                building far from the character is walked to, and the dungeon it leads to is                reached only through it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-FAR-BUILDINGS"),
        station: "dereth-client-runtime::lib::planning::far_realm_tests::a_far_cell_in_a_building_is_outdoors_and_one_in_a_dungeon_is_its_dungeon",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.landblock-tiles-kept-between-sessions-are-read-back-not-built-again",
        says: "The client's planner keeps each landblock's tile and each dungeon's region it builds \
               in the player's own cache, under the data files' fingerprints and the body's \
               settings, and in a later session reads them back rather than building them again, \
               planning the same routes.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-TILES-KEPT"),
        station: "dereth-navigation::dat::mesh::landblock_tiles_kept_between_sessions_are_read_back_and_plan_the_same_route",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.lines-of-sight-to-many-targets-stop-at-walls-doors-and-creatures-when-asked",
        says: "A plugin looks along lines of sight to many targets in one call: a wall and a closed \
               door block a line, naming where it is blocked and the door, and creatures only when \
               asked; a margin keeps a line clear of a wall's end; a line from elsewhere is looked \
               along from there; a target off the loaded ground cannot be told; past 128 lines a \
               frame a target answers busy and the next frame answers again; more than 64 targets \
               a call is an error.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-SIGHTS"),
        station: "dereth-testkit::cpu::plugins::queries::scenario_lines_of_sight_to_many_targets_stop_at_walls_doors_and_creatures_when_asked",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.movement-without-a-gesture-needs-its-domain-and-the-worlds-leave",
        says: "A movement with no gesture behind it needs the world's leave: a world that allows \
               navigation only after the player's click refuses it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-AUTO"),
        station: "dereth-testkit::cpu::plugins::scenario_movement_without_a_gesture_needs_its_domain_and_the_worlds_leave",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.on-the-retail-data-rays-walks-places-to-stand-and-ground-answer-what-a-plugin-asks",
        says: "In a session the player entered, a ray stops at a building's wall facing back level \
               and on the ground under the character facing up, and passes a vendor; a straight \
               walk up the street gets there and one into a building stops short; a place to stand \
               at the wall is a metre or so off it on the ground, and one high in the air comes down \
               to the ground only when asked within that far; the street, a place behind the \
               building and the building's inside share the land's area, a dungeon has its own; \
               past the loaded ground nothing is told.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-GROUND-RETAIL"),
        station: "dereth-headless::dat::presentation::ground::on_the_retail_data_rays_walks_places_to_stand_and_ground_answer_what_a_plugin_asks",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.on-the-retail-data-shots-and-rooms-answer-at-holtburg-and-in-a-dungeon",
        says: "On the retail data, a shot at Holtburg clears the open street along the closed \
               form's arc, a straight one meets a building's wall the arc clears, one past its \
               speed's reach says so, and the rooms of a building and of a dungeon come back with \
               their ways.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-SHOT-RETAIL"),
        station: "dereth-headless::dat::presentation::ground::on_the_retail_data_shots_and_rooms_answer_at_holtburg_and_in_a_dungeon",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.on-the-retail-data-sights-and-routes-answer-what-a-plugin-asks",
        says: "In a session the player entered, a line of sight behind a vendor is clear, and stops \
               at the vendor once creatures block it; one behind a building stops at its wall; at \
               the building's edge a margin blocks the first clear line; a line far off the loaded \
               ground cannot be told. A route to a place no walk reaches ends within the distance \
               asked; one from a place up the street starts there; one far off the loaded ground \
               ends on the way, not complete.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-QUERIES-RETAIL"),
        station: "dereth-headless::dat::presentation::queries::on_the_retail_data_sights_and_routes_answer_what_a_plugin_asks",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.on-the-retail-data-two-controls-held-together-move-on-a-diagonal",
        says: "On the retail data, forward and a strafe held together carry the character between \
               where forward alone and the strafe alone carry it, and a jump with both held leaps \
               between them too.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-DIAGONAL-RETAIL"),
        station: "dereth-headless::dat::presentation::diagonal::on_the_retail_data_two_controls_held_together_move_on_a_diagonal",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.outdoor-windows-are-put-together-from-landblock-tiles-built-once",
        says: "The client's planner puts an outdoor window together from tiles, one a landblock, each \
               built once and stitched to the others across the landblocks' edges: a walk that goes \
               on into the next window builds only the landblocks new to it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-TILES"),
        station: "dereth-navigation::dat::mesh::a_window_moved_one_landblock_on_builds_only_the_landblocks_new_to_it",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.places-a-walk-joins-share-an-area-and-a-walled-in-place-has-another",
        says: "A plugin asks what ground a place is on: places in the open share an area, a place \
               walled in has another, shared with the places beside it, and a place off the loaded \
               ground is outdoors with no area to tell.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-WHERE"),
        station: "dereth-testkit::cpu::plugins::queries::scenario_places_a_walk_joins_share_an_area_and_a_walled_in_place_has_another",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.planning-never-holds-a-frame",
        says: "Journeys and walking routes are planned off the frame: on a thread of their own, \
               or where there is none a few milliseconds of each frame. Asked for a route through \
               a window of landblocks never built, seconds of work, the client's frames go on \
               (none held 20 ms on a thread) and the route comes some frames later, the same \
               either way; the character stands while it waits.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-OFF-FRAME"),
        station: "dereth-client-runtime::lib::travel::tests::a_route_through_a_window_of_landblocks_never_built_is_answered_without_holding_a_frame",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.rays-straight-walks-and-places-to-stand-meet-walls-doors-ledges-and-the-ground",
        says: "Asked at once, a ray stops at a wall with its face toward the ray, at a closed door \
               naming it and at the ground; a straight walk stops short of a wall and of a closed \
               door, and at a ledge as a drop; a place to stand near a wall is moved clear of it, \
               and none is found nearer than asked; an end off the loaded ground cannot be told; a \
               straight walk costs four lines of sight of the frame's budget.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-GROUND"),
        station: "dereth-testkit::cpu::plugins::queries::scenario_rays_straight_walks_and_places_to_stand_meet_walls_doors_ledges_and_the_ground",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.rooms-of-a-dungeon-walked-into-are-on-the-land-its-way-in-opens-onto",
        says: "A building's rooms, and those of a dungeon that goes on from it, are on the stretch \
               of land their nearest doorway to it opens onto, whatever land lies over them: a \
               journey between two rooms of such a dungeon is a walk.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-DUNGEON-LAND-DOOR"),
        station: "dereth-client-runtime::lib::planning::land_region_tests::a_journey_inside_a_dungeon_walked_into_is_a_walk_whatever_land_lies_over_it",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.routes-are-searched-a-polygon-of-the-navigation-mesh-at-a-time",
        says: "The client's planner makes a region's standing places into a navigation mesh: \
               convex polygons, each over places of one floor that a body walks straight \
               across, linked where a body steps from one into the next. It searches a route a \
               polygon at a time, place by place only round a door, a creature or an object in \
               the way, round the route's ends, and beside a slanting wall a polygon's straight \
               edge leaves out. A ledge higher than a step divides polygons. In a dungeon of many \
               levels, its stairs and ramps, the polygons are a hundredth as many as the places, \
               and the longest walk across it, over a kilometre, is found and walked by the \
               body.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-PATCHES"),
        station: "dereth-navigation::dat::mesh::a_dungeons_places_make_polygons_a_hundredth_as_many_and_its_longest_walk_is_walked",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.nav.shots-reach-as-far-as-their-speed-carries-them-over-a-low-wall-and-onto-a-roof",
        says: "Asked at once, a shot launched at a speed reaches as far as the speed carries it, \
               along the flat arc or the lob the closed form gives; it clears a low wall a straight \
               shot meets, and lands on a roof over the place it is aimed at; past its reach it \
               says so; an end off the loaded ground cannot be told; each part of an arc swept \
               costs a line of sight of the frame's budget.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-SHOT"),
        station: "dereth-testkit::cpu::plugins::queries::scenario_shots_reach_as_far_as_their_speed_carries_them_over_a_low_wall_and_onto_a_roof",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.steering-through-a-bend-never-taps-the-turn-keys",
        says: "Steering at a run, a journey or a move along taps no turn key along a curve: a bend \
               inside twenty degrees is eased through, no faster than the keys turn, and a key \
               pressed for a larger turn is held until it is all but done.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-STEERING-SMOOTH"),
        station: "dereth-navigation::lib::follow::tests::a_curve_is_steered_through_without_tapping_the_turn_keys_or_snapping_round",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.the-players-own-movement-ends-a-plugins-movement-and-comes-first",
        says: "The player's own movement ends a plugin's movement at once and leaves the run lock to the \
               player; for five seconds after it, a movement no gesture asked for is refused.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-PLAYER-FIRST"),
        station: "dereth-testkit::cpu::plugins::scenario_the_players_own_movement_ends_a_plugins_movement_and_comes_first",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.the-rooms-of-an-inside-name-its-doorways-drops-and-ways-out",
        says: "A plugin asks for the rooms of the inside a place is in: each room, and each way \
               between two, a doorway with the closed door standing in it, a ledge dropped off one \
               way from the higher room, a way out to the land, each with its width; one at a time; \
               none outdoors; off the loaded ground it fails.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-ROOMS"),
        station: "dereth-testkit::cpu::plugins::queries::scenario_the_rooms_of_an_inside_name_its_doorways_drops_and_ways_out",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.two-clients-on-one-world-keep-what-both-learned",
        says: "Two clients playing one world from the same folder both keep what they learn: \
               each save reads the world's files again and keeps what the other wrote there \
               since, so the files hold the places and portals both learned.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-STORE-TWO-CLIENTS"),
        station: "dereth-client-runtime::lib::travel::store_files_tests::two_clients_on_one_world_saving_in_turn_leave_files_holding_what_both_learned",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.two-controls-held-together-move-the-character-on-a-diagonal",
        says: "A motion and a jump's direction may name two controls, forward or backward and a \
               strafe, held together: the character goes between the two, a diagonal; letting go \
               of either ends the motion and lets go of both; two controls that make no diagonal \
               are refused.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-DIAGONAL"),
        station: "dereth-testkit::cpu::plugins::scenario_two_controls_held_together_move_the_character_on_a_diagonal",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.nav.what-an-arrival-holds-is-let-go-of",
        says: "What a movement that arrived ran with is let go of within two frames when none \
               follows, at once at a stop or the plugin's unloading, and a frame before a use \
               asked for after it, which is then made standing.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-CHAIN-LET-GO"),
        station: "dereth-testkit::cpu::plugins::routes::scenario_what_an_arrival_holds_is_let_go_of",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.net.requests-reach-only-the-listed-domains-over-https",
        says: "A plugin's HTTPS requests go out only when its manifest names net.http and lists \
               the request's domain (its subdomains too), never over plain http, never to another \
               site by a header and never to a private address, however it is written; any other request \
               fails its promise saying which is missing, and each settles with the answer or with \
               why it failed.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NET"),
        station: "dereth-testkit::cpu::plugins::scenario_requests_reach_only_the_listed_domains_over_https",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.objects.a-plugin-hears-objects-change-and-move-and-finds-them-by-their-properties",
        says: "A plugin hears which of an object's properties changed and that it walked more than \
               a metre; reads its 64-bit, float, string, boolean and data-id properties and what \
               the client knows of a creature's health; and finds objects by property conditions, \
               class, nearness and a predicate of its own, but not one out of the world, though \
               still held by id, until it stands in the world again.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-OBJECTS"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_hears_objects_change_and_move_and_finds_them_by_their_properties",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.objects.a-search-finds-a-server-object-only-while-it-is-drawn",
        says: "On every frame, a plugin's search of the world's objects finds a server object \
               standing in the world exactly while it is drawn: not one left behind when its \
               landblock is let go, one waiting for a landblock still loading, or one sent and \
               not yet standing, and always one drawn, after a walk away and back however long \
               it took.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1690-FOUND-AS-DRAWN"),
        station: "dereth-client-runtime::lib::app::tests::found_as_drawn::a_search_finds_a_server_object_on_every_frame_exactly_while_it_is_drawn",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.objects.an-object-sent-again-while-held-is-still-loose-in-the-world",
        says: "An object on the ground that the server sends again while the client holds it, as \
               it does when the player comes back after it forgot the object, still reads to a \
               plugin as having no container, wielder or slot: a search for what is loose in the \
               world finds it, and the plugin hears no change to any of them.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1690-SENT-AGAIN-LOOSE"),
        station: "dereth-testkit::cpu::plugins::scenario_an_object_sent_again_while_held_is_still_loose_in_the_world",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.overlay.a-floor-under-the-worlds-light-goes-when-the-plugin-that-set-it-stops",
        says: "The floor under the world's light goes when the plugin that set it stops \
               (unloaded, disabled, suspended or its process gone), and the world is drawn with \
               its own light again.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LIGHT-RESET"),
        station: "dereth-testkit::cpu::plugins::scenario_a_floor_under_the_worlds_light_goes_when_the_plugin_that_set_it_stops",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.overlay.a-journey-is-drawn-until-the-plugin-hides-it",
        says: "The host draws a plugin's journey while it runs, an arrow to where the leg goes, the way on the map, the portals ahead on the map and radar, and a wisp in the world along the way ahead as far as where the leg goes (with the selection's marker where the journey ends once it is near), until the plugin hides it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-OVERLAY-JOURNEY"),
        station: "dereth-testkit::cpu::plugins::scenario_a_journey_is_drawn_until_the_plugin_hides_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.overlay.a-mark-may-stay-on-top-of-what-stands-in-front-and-nametags-keep-to-the-nearest",
        says: "A shape, a world marker or a nametags layer may ask to stay on top of whatever stands \
               in front of it, and a nametags layer labels only its nearest objects, nearest first \
               and as many as its limit.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-DEPTH"),
        station: "dereth-testkit::cpu::plugins::scenario_a_mark_may_stay_on_top_of_what_stands_in_front_and_nametags_keep_to_the_nearest",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.overlay.a-packed-point-list-reaches-the-host-as-its-lists-not-a-table-a-point",
        says: "A path or a map marker of 4,096 places given packed reaches the host as its few \
               lists, the same few tables whatever its length, where the same places listed are a \
               table a place: the Lua layer hands the lists on as they are.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-OVERLAY-POINTS-PACKED-COPY"),
        station: "dereth-plugin-lua::lib::tests::a_packed_path_of_4096_points_reaches_the_host_as_a_few_lists_not_a_table_a_point",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.overlay.a-plugin-draws-a-kept-path-in-the-world",
        says: "A plugin hands the host a path once, its points and a style (a glow, a ribbon, \
               dashes or a picture of its own; its width, height, colour, strength, fade, drift \
               and reach): the host keeps it, starts it at the character and draws it a short \
               step apart, held over the ground, as far as its reach. A path of one point, a look \
               not known, a picture the plugin does not have and more than sixteen paths are \
               refused; the host's own journey trail steps aside for a plugin that draws a path, \
               and a path removed goes out where it was over half a second as one drawn comes in.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-OVERLAY-PATH"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_draws_a_kept_path_in_the_world",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.overlay.a-plugin-draws-lines-rings-squares-text-and-nametags-in-the-world",
        says: "A plugin draws lines, rings, squares and floating text in the world, each resolved \
               every frame to an outline where its object or place is, and the nametags layer \
               labels each object of the kinds it names within its range.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SHAPES"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_draws_lines_rings_squares_text_and_nametags_in_the_world",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.overlay.a-plugin-sets-a-floor-under-the-worlds-light-and-reads-the-light-drawn",
        says: "On a host with world.light, a plugin sets a floor under the ambient light the world \
               is drawn (a color): from the next frame each channel is drawn at least that \
               bright, so a dark dungeon is lit evenly and a brighter place is unchanged; it reads \
               the light drawn, the light without the floor and the floor, nothing while no world \
               is drawn. 0 takes the floor away, and a value that is not a color is refused. \
               Drawing only, in this client: nothing goes to the server.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LIGHT-FLOOR"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_sets_a_floor_under_the_worlds_light_and_reads_the_light_drawn",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.overlay.a-plugins-batch-is-drawn-in-the-world-under-every-interface",
        says: "A plugin's batch of world drawing is drawn in the world as filled triangles under every \
               interface: each line a flat band, each ring a flat band and its wall, each triangle as \
               given; a batch of nothing draws none.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-DRAW-BATCH-DRAWN"),
        station: "dereth-client-shell::lib::front_end::plugin_tests::a_plugins_batch_is_drawn_in_the_world_as_filled_triangles_under_every_interface",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.overlay.a-plugins-batch-of-world-drawing-replaces-the-one-before",
        says: "A plugin hands the host its whole batch of world drawing, lines, rings with their walls \
               and filled triangles, at places in its landblock, on the map or in a cell, with widths \
               in metres and colours with their opacity, in one call that replaces the batch before; \
               a batch the host cannot take is refused and leaves the one before.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-DRAW-BATCH"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugins_batch_of_world_drawing_replaces_the_one_before",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.overlay.a-press-on-the-map-is-heard-where-it-falls",
        says: "A press on the game's map reaches every plugin listening with the place under the \
               pointer, one the markers take, the button and the modifiers held; it is no \
               gesture, a press off the world is not heard, and a host that tells no map presses \
               refuses the listening.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-MAP-CLICKS"),
        station: "dereth-testkit::cpu::plugins::scenario_a_press_on_the_map_is_heard_where_it_falls",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.overlay.markers-are-kept-with-what-they-mark-and-go-when-removed-or-due",
        says: "A plugin's markers (in the world, on the radar, on the map, and one arrow) are kept with the \
               object or place they mark and resolved to where it is each frame; a marker goes \
               when the plugin removes it or its time is up, and the arrow's turn and distance \
               are from the character.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-OVERLAYS"),
        station: "dereth-testkit::cpu::plugins::scenario_markers_are_kept_with_what_they_mark_and_go_when_removed_or_due",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.overlay.places-given-packed-draw-the-same-marks-as-the-places-listed",
        says: "A map marker's, a path's or a batch triangle's places given packed, as parallel \
               lists of numbers (map coordinates, or cells and offsets, with heights or without), \
               are kept and drawn as the same places listed; packed lists of different lengths, \
               with a text among their numbers, with a field a place does not have, missing a list, \
               mixing two forms or holding more places than the listed form may are refused.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-OVERLAY-POINTS-PACKED"),
        station: "dereth-testkit::cpu::plugins::scenario_places_given_packed_draw_the_same_marks_as_the_places_listed",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.overlay.the-last-floor-set-under-the-worlds-light-stands-for-every-plugin",
        says: "There is one floor under the world's light for every plugin: the last one set \
               stands, whichever plugin set it, and a plugin whose floor was replaced stopping \
               leaves it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LIGHT-LAST-CALLER"),
        station: "dereth-testkit::cpu::plugins::scenario_the_last_floor_set_under_the_worlds_light_stands_for_every_plugin",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.packages.a-compiled-plugin-counts-what-the-same-lua-plugin-counts",
        says: "A plugin written in Rust and compiled to a WebAssembly component (the XP Meter, as \
               the test suite builds it) runs in the same host as the Lua one, through the same \
               operations: loaded together over a recorded session, each answers its command \
               with the same line and shows the same total.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-WASM"),
        station: "dereth-testkit::cpu::plugins::scenario_a_compiled_plugin_counts_what_the_same_lua_plugin_counts",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.packages.a-package-loads-whatever-signature-file-it-carries",
        says: "A package loads by its manifest and its files alone: a signature file in it is not \
               read, whatever it holds.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-UNSIGNED"),
        station: "dereth-testkit::cpu::plugins::scenario_a_package_loads_whatever_signature_file_it_carries",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.packages.a-package-that-runs-as-a-program-is-listed-and-installed-as-one",
        says: "A package that runs as a program of its own is listed by a plugin source as one, \
               with the systems it runs on, and its download is checked against both. The \
               launcher labels it as running as a program, lists one for another system without \
               installing it, keeps one it installs unpacked in a folder and offers the client \
               that folder; an update the running program keeps from going in waits until the \
               client is closed.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1848-PROGRAM-PACKAGES"),
        station: "dereth-launch::lib::plugins::tests::a_program_from_a_source_is_kept_unpacked_its_folder_offered_and_it_is_labelled",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.packages.a-plugin-imports-the-players-files-it-declares-at-their-word",
        says: "A plugin's manifest may declare sets of the player's own files it can use \
               (`[[import]]`): a name, the folders they may be in, the folder in its data folder \
               they go into, and the kinds of file. The launcher offers each whose folder is on \
               the computer, and copies only when the player asks: the folder's files of those \
               kinds, keeping their places, never moving, linking or deleting one, following no \
               link, and replacing a file already there only with a newer one.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1858-IMPORT"),
        station: "dereth-launch::lib::plugins::tests::an_installed_plugin_offers_its_imports_whose_folders_are_here_and_imports_them_on_asking",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.peers.a-plugin-hears-its-copies-in-the-other-clients",
        says: "A message a plugin sends reaches the same plugin in every other client on the machine, with \
               the sending character, and not the sender; a world may cap how many clients it hears.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-PEERS"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_hears_its_copies_in_the_other_clients",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.permissions.a-plugin-loads-at-once-and-may-do-what-every-permission-covers",
        says: "A plugin loads at once with nothing asked of the player, may do what every \
               permission covers whether its manifest names it or not, and is listed with the \
               permissions its manifest names.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NO-PROMPTS"),
        station: "dereth-plugin-host::lib::tests::a_plugin_naming_permissions_loads_at_once_with_nothing_asked_and_may_do_all_of_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.permissions.a-plugin-that-names-no-permission-may-do-what-each-covers",
        says: "A plugin whose manifest names no permission is asked nothing and may do what every \
               permission but net.http covers, and in a world that publishes no policy it acts \
               without a gesture in every domain.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-UNASKED"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_that_names_no_permission_may_do_what_each_covers",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.player.the-character-reads-animating-while-a-motion-it-was-given-plays",
        says: "A plugin reads the character as animating while a motion its body was given plays \
               out (a change of stance from the server's answer, a pickup's rise) and not once \
               it has, nor while it stands settled; with no body it is never animating.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-PLAYER-ANIMATING"),
        station: "dereth-testkit::cpu::plugins::pace::scenario_the_character_reads_animating_while_a_stance_change_or_a_pickup_plays",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.policy.a-published-policy-sets-each-domains-rule-and-denies-the-rest",
        says: "A world's published policy document sets the rule of each automation domain and of session \
               control, denies what it leaves out, and is what plugins read and hear.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-POLICY"),
        station: "dereth-testkit::cpu::plugins::scenario_a_published_policy_sets_each_domains_rule_and_denies_the_rest",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.policy.a-world-with-no-policy-allows-every-kind-of-automation",
        says: "A world that publishes no policy allows every automation domain and session \
               control, with or without a gesture, while a published policy denies what it does \
               not name.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-POLICY-NONE"),
        station: "dereth-testkit::cpu::plugins::scenario_a_world_with_no_policy_allows_every_kind_of_automation",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.pregame.a-plugin-is-active-only-in-the-parts-of-the-session-it-names",
        says: "A plugin is active only in the contexts its manifest names (the world by default, the \
               character screens, character creation): elsewhere it hears only the session's comings \
               and goings, its timers wait and its windows are hidden, and it hears each context \
               begin and end.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CONTEXTS"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_is_active_only_in_the_parts_of_the_session_it_names",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.pregame.a-plugin-picks-a-character-and-retries-a-refused-entry",
        says: "A plugin loaded before login hears the character list, enters the world as the character it \
               picks, hears why the server refused an entry, and may try again.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-PREGAME"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_picks_a_character_and_retries_a_refused_entry",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.pregame.a-plugins-log-out-can-leave-a-notice-on-the-character-screen",
        says: "A plugin that logs the character out can give a short notice with it. The character \
               screen shows it after the plugin's name, above the world's own message, as one \
               plain line of at most 200 characters, until a world is entered, the connection ends or \
               the player closes the message; a refused entry keeps it. A log-out without a notice \
               shows none.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LOGOUT-NOTICE"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugins_log_out_can_leave_a_notice_on_the_character_screen",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.pregame.a-world-that-denies-session-control-refuses-a-plugins-entry",
        says: "In a world whose policy denies session control, a plugin cannot enter the world for the player.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-PREGAME-DENIED"),
        station: "dereth-testkit::cpu::plugins::scenario_a_world_that_denies_session_control_refuses_a_plugins_entry",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.pregame.every-interface-follows-the-session-into-the-world",
        says: "Under the modern, the classic and the Horizon interface alike, the screen goes to the world \
               once the character is in it, however the entry began: a plugin's entry made as the \
               character list arrives, while the modern interface is still on its intro, as well as \
               the player's own press on the character list. Any screen that comes before the world \
               goes to it: the data patch, the intro, the character list, the creation wizard and \
               the credits; the disconnected screen and the epilogue do not.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SCREEN-FOLLOWS-ENTRY"),
        station: "dereth-client-shell::lib::front_end::plugin_tests::under_every_interface_a_plugin_that_enters_the_world_takes_the_screen_into_it",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.quest-flags.a-plugin-reads-the-servers-quest-flags-asked-for-once-and-kept-out-of-the-chat",
        says: "Asked for the server's quest flags, the host sends @myquests and, behind it, a \
               command no server has, whose answer the server sends after the whole list; two asks \
               at once send one request, and its lines, the bounding answer among them, are kept \
               out of the chat and read once for both, however long the list takes. Each flag \
               reads with its solves, message, limits and when it can be solved again. Before the \
               first answer a read gives nothing; a command the player sent, answered while the \
               request is out, has its answer left in the chat; the player's own @myquests stays \
               in the chat and the flags it names are taken in; a plugin without room for both \
               lines in its chat allowance fails at the call, and neither is sent.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-QUEST-FLAGS-SHARED"),
        station: "dereth-testkit::cpu::plugins::quests::scenario_a_plugin_reads_the_servers_quest_flags_asked_for_once_and_kept_out_of_the_chat",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.quest-flags.a-server-that-answers-nothing-is-taken-as-not-sharing-its-quest-flags",
        says: "A server that answers nothing to the request for its quest flags is taken, ten \
               seconds on the game's clock after it, as not sharing them: unavailable, with no \
               answer.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-QUEST-FLAGS-NO-ANSWER"),
        station: "dereth-testkit::cpu::plugins::quests::scenario_a_server_that_answers_nothing_is_taken_as_not_sharing_its_quest_flags",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.quest-flags.a-server-that-does-not-share-its-quest-flags-answers-as-a-state",
        says: "A server that says it does not share its quest list answers the request as a state, \
               unavailable because it is not enabled, that line kept out of the chat; reads give \
               the same.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-QUEST-FLAGS-NOT-SHARED"),
        station: "dereth-testkit::cpu::plugins::quests::scenario_a_server_that_does_not_share_its_quest_flags_answers_as_a_state",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.quest-flags.an-answer-naming-no-command-is-no-end-of-the-quest-flags",
        says: "On a server whose answer to an unknown command names none, that answer ends no \
               request for the quest flags and stays in the chat, whether it answers a command the \
               player sent or the request's own bound; the list's lines after it are still taken in \
               and kept out of the chat, and the list ends ten seconds after the request.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-QUEST-FLAGS-UNNAMED-END"),
        station: "dereth-testkit::cpu::plugins::quests::scenario_an_answer_naming_no_command_is_no_end_of_the_quest_flags",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.quest-flags.the-quest-flag-expressions-read-the-hosts-flags-as-they-read-the-chat",
        says: "VTank's and UtilityBelt's quest-flag expressions (testquestflag, getqueststatus, \
               getquestktprogress, getquestktrequired, isrefreshingquests) read the server's \
               flags as the host keeps them, and answer as they do on a host without them, where \
               they read the list from the chat: a flag by its name, case aside; one not known \
               ready, with no solves and none required. Asked again, they read refreshing until \
               the list's end is in (the chat's reading stops at its first line), and a flag the \
               new list no longer names is forgotten (the chat's reading keeps it).",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-QUEST-FLAGS-EXPRESSIONS"),
        station: "dereth-testkit::cpu::plugins::quests::scenario_the_quest_flag_expressions_read_the_hosts_flags_as_they_read_the_chat",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.quests.a-contracts-timers-count-down-on-the-games-clock-from-the-servers-word",
        says: "A done contract's time until it can be done again, and a contract's own timer, count \
               down on the game's clock from when the server sent them, and the instant each runs \
               out stays put; once the repeat timer runs out the contract reads available; one \
               sent again starts from its new values; a done contract with no timer reads \
               available when the game's record says it repeats and done otherwise; its progress \
               line is the game's panel's.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-QUESTS-TIMERS"),
        station: "dereth-testkit::cpu::plugins::quests::scenario_a_contracts_timers_count_down_on_the_games_clock_from_the_servers_word",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.quests.a-plugin-abandons-a-contract-only-from-a-gesture-and-hears-it-go",
        says: "A plugin abandons a contract only from the player's click or command: it sends the \
               abandon of that contract, and its promise settles once the server takes the \
               contract away, after quests.changed names it removed; without a gesture the call is \
               refused, and a contract the character does not hold fails with nothing sent, as \
               does any on a world whose game has no contracts.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-QUESTS-ABANDON"),
        station: "dereth-testkit::cpu::plugins::quests::scenario_a_plugin_abandons_a_contract_only_from_a_gesture_and_hears_it_go",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.quests.a-plugin-hears-each-frames-changes-to-the-contracts-as-one-event",
        says: "Each frame's changes to the character's contracts are one quests.changed, naming the \
               contracts added, sent again and taken away, heard after the list shows them; the \
               contracts the server sends at login are announced as added.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-QUESTS-CHANGES"),
        station: "dereth-testkit::cpu::plugins::quests::scenario_a_plugin_hears_each_frames_changes_to_the_contracts_as_one_event",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.quests.a-plugin-reads-the-characters-contracts-with-the-games-text-for-them",
        says: "A plugin reads each contract the character holds, in id order: its stage, state and \
               step, the game's name, description and progress words for it, whom to see and \
               where they stand, and where the quest takes place; a contract the game's data has \
               no record of is still listed, with its numbers and no text.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-QUESTS-LIST"),
        station: "dereth-testkit::cpu::plugins::quests::scenario_a_plugin_reads_the_characters_contracts_with_the_games_text_for_them",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.a-host-frame-too-large-for-one-frame-reaches-a-mirror-plugin-whole",
        says: "A host frame whose messages pass what one frame on the wire may carry (more than \
               1,024 messages, or more than 32 MiB, as a world's first moments can) reaches a \
               plugin in mirror mode whole, as several frames, every one but the last marked \
               `more` and the facts on the last: its messages and events in order, and the \
               plugin kept.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-SPLIT"),
        station: "dereth-testkit::cpu::plugins::remote::scenario_a_host_frame_too_large_for_one_frame_reaches_a_mirror_plugin_whole",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.a-host-whose-plugins-may-join-late-reads-the-message-stream-with-none-listening",
        says: "A host that runs plugins able to join part-way through a session reads the game's \
               message stream from the start, whether or not any plugin listens to it yet, so a \
               mirror plugin enabled with the character already in the world is sent the state so \
               far; a host with no such plugins keeps no copy of the stream while none listens.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-JOINS-LATE"),
        station: "dereth-plugin-host::lib::tests::starting::a_host_whose_plugins_may_join_late_reads_the_message_stream_with_none_listening",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.a-mirror-plugin-is-read-every-frame-whether-or-not-the-host-enters-it",
        says: "A plugin in mirror mode has what it sent read and answered every frame, whether \
               or not the host hands it an event that frame (one active in the world alone, at \
               the character list): a sidecar drawing its windows there, sending more than its \
               connection holds and reading nothing meanwhile, has every call answered, and \
               neither side waits on the other.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-SERVICED"),
        station: "dereth-testkit::cpu::plugins::remote::scenario_a_mirror_plugin_is_read_every_frame_whether_or_not_the_host_enters_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.a-mirror-plugin-is-told-where-the-radar-is",
        says: "A plugin in mirror mode on the desktop client is told, each frame, where the shown \
               interface draws the game's radar: its box on the screen in pixels, in each \
               interface's own place, or nothing while none is shown.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-RADAR-FACT"),
        station: "dereth-client-shell::lib::front_end::plugin_tests::a_mirror_plugin_is_told_where_each_interface_draws_the_radar",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.remote.a-mirror-plugin-joining-late-reads-the-snapshot-before-the-stream",
        says: "A mirror plugin that joins in the world and asks for the snapshot reads it first, as \
               frames marked as the snapshot, then the host's frames from its first; one that joins \
               before the world reads an empty snapshot.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-MIRROR-SNAPSHOT-WIRE"),
        station: "dereth-testkit::cpu::plugins::remote::scenario_a_mirror_plugin_joining_late_reads_the_snapshot_before_the_stream",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.a-mirror-plugin-keeps-its-own-copy-and-its-action-is-carried-out-and-answered",
        says: "A plugin that connects of its own accord in mirror mode is sent, each frame, the game's \
               messages as they crossed the wire (ordered events in their envelopes), the events it \
               hears and the frame's facts; from them it keeps its own copy of the player and the \
               objects, and an action it asks for goes through the host's queue, is carried out, \
               and is answered. The events of its own windows (the area they are drawn in) reach \
               it without its subscribing.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-MIRROR"),
        station: "dereth-testkit::cpu::plugins::remote::scenario_a_mirror_plugin_keeps_its_own_copy_and_its_action_is_carried_out_and_answered",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.a-mirror-plugin-on-the-desktop-is-told-the-window-the-pick-where-input-goes-and-the-camera",
        says: "A plugin in mirror mode on the desktop client is told, each frame, the window (in use or \
               not, minimized or not, its size), the object under the pointer, whether a text field \
               has the keyboard and whether the pointer is over the interface, and the camera: its \
               view and projection in the player's landblock and the viewport, which put the \
               player where the client's own projection does. The welcome lists those facts.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-DESKTOP-FACTS"),
        station: "dereth-client-shell::lib::front_end::plugin_tests::a_mirror_plugin_on_the_desktop_is_told_the_window_the_pick_where_input_goes_and_the_camera",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.remote.a-mirror-plugin-sending-large-calls-while-behind-is-read-and-answered-in-order",
        says: "A plugin in mirror mode that sends calls far larger than its connection holds, \
               reading nothing meanwhile, while the host keeps sending it frames, holds neither \
               side: the host reads its calls every frame before it writes and never waits to \
               write, so its frames go on and every call is answered; once the plugin reads, it is \
               sent every frame and every answer, in order.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-TWO-WAY"),
        station: "dereth-testkit::cpu::plugins::remote::scenario_a_mirror_plugin_sending_large_calls_while_behind_is_read_and_answered_in_order",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.a-mirror-plugin-that-joins-late-is-sent-the-state-so-far",
        says: "A mirror plugin that asks for the snapshot is sent first the received messages that bring a \
               client that has just entered the world to the present, then the stream: on recorded \
               sessions, joined anywhere, a client fed only those holds what the client that played \
               holds, and every message type the client receives has its rule.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-MIRROR-SNAPSHOT"),
        station: "dereth-testkit::cpu::plugins::snapshot::a_client_fed_only_the_snapshot_holds_what_the_client_that_played_holds",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.a-mirror-plugin-that-sends-faster-than-the-host-answers-is-slowed-not-stopped",
        says: "A plugin in mirror mode that sends calls faster than the host answers them is \
               slowed, never suspended or held: each frame the host answers its calls for at most \
               its share of the frame (two entry budgets), finishing the one it started, and the \
               rest wait in its connection; it is handed every game message and every frame's \
               facts all the while, and every call is answered once, in order.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-THROTTLED"),
        station: "dereth-testkit::cpu::plugins::remote::scenario_a_mirror_plugin_that_sends_faster_than_the_host_answers_is_slowed_not_stopped",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.a-mirror-plugin-that-stalls-is-kept-and-catches-up-on-merged-frames",
        says: "A plugin in mirror mode that reads nothing for a while, as in a long first tick in \
               the world, is kept: the host holds what it has not read, merging the frames that \
               wait into one (their messages and events in order, the latest facts and frame \
               number), and once it reads it is sent every message and every event once.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-STALL"),
        station: "dereth-testkit::cpu::plugins::remote::scenario_a_mirror_plugin_that_stalls_is_kept_and_catches_up_on_merged_frames",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.a-mirror-plugin-that-stops-reading-is-dropped-once-its-backlog-passes-the-bound",
        says: "A plugin in mirror mode that never reads again is disconnected, as having stopped \
               reading, once more than the welcome's backlog bound (64 MiB) waits for it, never \
               by a clock and never before; the host's frames go on until then, and no frame is \
               written twice or left half-written for another.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-BACKLOG"),
        station: "dereth-testkit::cpu::plugins::remote::scenario_a_mirror_plugin_that_stops_reading_is_dropped_once_its_backlog_passes_the_bound",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.a-package-that-runs-as-a-program-starts-it-as-it-loads",
        says: "A package whose manifest says how to start it as a program is started in its folder as \
               it loads, given its endpoint and token, nothing asked of the player, and it answers \
               its command.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-PROCESS"),
        station: "dereth-testkit::cpu::plugins::remote::scenario_a_package_that_runs_as_a_program_starts_it_as_it_loads",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.a-packages-program-is-found-in-its-folder-and-never-outside-it",
        says: "A package's program named by a path is the file in the package's own folder, and is \
               refused where that path lands outside the folder or names no file in it; a bare \
               name is the folder's file of that name where there is one (its .exe on Windows), \
               else the system's program. The program opens no console window of its own, and \
               what it writes reaches the plugin's log line by line, never the player's chat.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1857-PROGRAM"),
        station: "dereth-plugin-process::lib::tests::a_packages_program_named_relatively_is_found_in_its_folder_and_never_outside_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.a-plugin-in-its-own-process-logs-the-character-out",
        says: "A plugin in a process of its own logs the character out with session.logout, asked \
               for through act.request as any action is: the call answers the action's id and the \
               client's log-off goes out.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-LOGOUT"),
        station: "dereth-headless::dat::presentation::plugin_sidecar_session::a_sidecar_logs_the_character_out",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.remote.a-plugin-in-lockstep-may-take-longer-than-an-entrys-budget",
        says: "A plugin that keeps its own copy of the game in lockstep may take longer than an \
               entry's budget over a frame, up to five seconds, as tests and replays need: the host \
               waits for it each frame and counts none of that time against it or the frame; one in \
               free pace is held to the budget as before.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-LOCKSTEP"),
        station: "dereth-testkit::cpu::plugins::remote::scenario_a_plugin_in_lockstep_may_take_longer_than_an_entrys_budget",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.a-plugin-whose-program-is-starting-shows-as-starting-and-a-failure-is-told",
        says: "A plugin whose program takes frames to start starts as it is enabled, nothing asked \
               of the player, is listed as starting while the frames go on, and runs once its \
               program is ready; one whose program never starts is stopped as \
               faulted with the reason, and the player is told it failed to start, and why.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-STARTING"),
        station: "dereth-plugin-host::lib::tests::starting::a_plugin_whose_program_is_starting_shows_as_starting_and_a_failure_is_told",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.a-program-that-ended-connects-again-in-its-place-and-one-refused-is-told-why",
        says: "A program the player starts that ended, still listed, connects again with its id and \
               takes its place, run at once on the player's kept yes. A program that connects and \
               is refused (another of its id still runs, say) is told why and its connection \
               closed: it is never left waiting for a welcome.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-REJOIN"),
        station: "dereth-testkit::cpu::plugins::remote::scenario_a_program_that_ended_connects_again_in_its_place_and_one_refused_is_told_why",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.a-program-the-player-starts-connects-to-the-desktop-through-its-endpoint-file-with-its-token",
        says: "The desktop client writes an endpoint file for each client running in its settings \
               folder, where only the player's account can read it, and removes the files of \
               clients no longer running. A program the player starts connects through it; one \
               without the token is closed unanswered, and one that proves it is let in as a \
               plugin, nothing asked of the player, and answers its command. The file goes with \
               the client.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-DESKTOP-ATTACH"),
        station: "dereth-testkit::cpu::plugins::remote::scenario_a_program_the_player_starts_connects_to_the_desktop_through_its_endpoint_file_with_its_token",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.a-programs-output-reaches-its-console-each-frame-and-what-waits-is-capped",
        says: "What a plugin's program writes reaches the plugin's log on the next host frame, \
               whether or not the plugin is entered with an event then, in frame or in mirror \
               mode: its record, and program.log in its data folder, begun afresh at each load. \
               It never reaches the player's chat, where only what the plugin says through the \
               interface goes; a headless host prints it. At most 1,000 lines wait at once: past \
               them the oldest are let go as new ones come, and the log is told how many went.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1859-OUTPUT"),
        station: "dereth-testkit::cpu::plugins::remote::scenario_an_in_frame_programs_output_reaches_its_console_on_the_next_frame_without_an_event",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.a-python-plugin-in-its-own-process-passes-the-core-cases-over-the-socket",
        says: "A Python program in its own process, standing in for each case's Lua over the socket \
               binding, produces what the core cases for commands, chat lines, the order of \
               events and the store expect, through the conformance driver unchanged.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-PYTHON"),
        station: "dereth-testkit::cpu::plugins::remote::scenario_a_python_plugin_in_its_own_process_passes_the_core_cases_over_the_socket",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.a-rust-plugin-in-its-own-process-passes-the-core-cases-over-the-socket",
        says: "A plugin in Rust connecting over the socket binding as a process would, standing in for \
               each case's Lua, produces what the same four core cases expect.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-RUST"),
        station: "dereth-testkit::cpu::plugins::remote::scenario_a_rust_plugin_in_its_own_process_passes_the_core_cases_over_the_socket",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.a-suspended-plugin-in-its-own-process-is-let-go",
        says: "A plugin in its own process in in-frame mode that the host suspends (past its \
               share of a frame, again and again) is told why with a goodbye and its connection \
               closes, though it stays listed as suspended: it is never left waiting on a host \
               that will not enter it again.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-SUSPENDED"),
        station: "dereth-testkit::cpu::plugins::remote::scenario_a_suspended_plugin_in_its_own_process_is_let_go",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.an-entry-past-its-budget-fails-and-its-late-calls-are-answered-late",
        says: "An out-of-process plugin's entry that has not finished within its budget fails as over its \
               budget and the plugin is told; a call it makes from that entry afterwards is answered \
               late, its finish is passed over, and its next entry runs.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-BUDGET"),
        station: "dereth-testkit::cpu::plugins::remote::scenario_an_entry_past_its_budget_fails_and_its_late_calls_are_answered_late",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.only-a-connection-that-proves-the-token-is-let-in",
        says: "A connection to a plugin's endpoint whose hello has a wrong token, or none, is closed \
               with nothing said and has no plugin loaded for it, whether the host started the \
               plugin or waits for one to connect; the connection that proves the token is let in \
               and runs. The endpoint file is the player's alone and goes when the host stops \
               listening.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-TOKEN"),
        station: "dereth-testkit::cpu::plugins::remote::scenario_only_a_connection_that_proves_the_token_is_let_in",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.the-desktop-starts-a-packages-program-as-it-is-enabled-and-it-answers",
        says: "A package in the desktop client's plugins folder that runs as a program starts as it \
               is enabled, nothing asked of the player: its program starts while the frames go on, \
               it runs, and it answers its command. At the next start it starts again.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-DESKTOP-PROCESS"),
        station: "dereth-testkit::cpu::plugins::remote::scenario_the_desktop_starts_a_packages_program_as_it_is_enabled_and_it_answers",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.remote.the-headless-client-ends-with-the-sidecar-it-was-told-to-end-with",
        says: "Told to end with a plugin that connects of its own accord, the headless client, once \
               that plugin has run, ends its run when the plugin goes (its connection lost or its \
               program ended) and logs the character out as it shuts down; a plugin in its own \
               process that goes is suspended at once.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-EXIT"),
        station: "dereth-headless::dat::presentation::plugin_sidecar_session::the_headless_client_ends_when_its_sidecar_goes",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.remote.the-welcome-names-the-hosts-api-version",
        says: "The welcome a plugin in its own process reads names the plugin API version the host \
               implements, and lists no extensions: the desktop and headless hosts offer none.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-REMOTE-WELCOME"),
        station: "dereth-testkit::cpu::plugins::remote::the_welcome_names_the_hosts_api_version",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.results.every-result-a-plugin-reads-is-the-shape-the-schema-declares",
        says: "Every answer of a host operation whose result the plugin API's schema declares is \
               the shape it declares: each field it declares, of its type, and no other but in a \
               map the schema leaves open.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-OP-RESULT-SHAPES"),
        station: "dereth-testkit::cpu::plugins::shapes::scenario_every_result_a_plugin_reads_is_the_shape_the_schema_declares",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.a-client-drag-let-go-over-a-plugin-window-ends-on-nothing",
        says: "In the retail client a drag the client carries (an item from a pack, say), let go over \
               a plugin's window or the host's own, ends on nothing and the item goes back where it \
               was: while the client holds a press of its own it hears every move, one over the \
               plugins' windows as a move off its screen, and every release; its drag's ending is \
               made to find no target where the pointer is over those windows; and the host lets go \
               only of a capture of the pointer it took itself, never the client's for its press.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1797-RETAIL-DRAG"),
        station: "dereth-plugin-host-retail::cpu::windows::a_client_drag_let_go_over_a_plugin_window_ends_on_nothing",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.a-door-is-open-or-shut-as-the-clients-own-body-of-it-is",
        says: "In the retail client a door is open or shut, to a plugin's journey and to a \
               plugin's read of it, as the body the client simulates for it is: the server tells \
               a door's opening and closing by its motion alone, and the client's animation of \
               the door makes its body ethereal and solid again. A door whose body the client has \
               made ethereal is open, and one it has made solid is shut, whatever the server last \
               described; nothing else of the state the server described changes, and an object \
               the client holds no body for keeps it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1800-RETAIL-DOORS"),
        station: "dereth-plugin-host-retail::dat::plans::a_door_is_open_or_shut_to_a_journey_and_a_plugin_as_the_clients_own_body_of_it_is",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.retail.a-key-given-to-a-plugins-command-runs-it-and-the-game-never-hears-it",
        says: "In the retail client a key the player pressed in the host's prompt, given to one of \
               a plugin's command lines, runs that line as the player typing it would, a gesture, \
               and comes off the action that had it: the host takes the key from the client's \
               window before the client hears it, unless the player is typing into one of the \
               client's lines, and the client's own key map, which the player's key map file is \
               written from, keeps the action's key. The keys given to commands are kept in the \
               host's own folder for every character, and taken off again they run nothing.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1796-RETAIL-COMMAND-KEYS"),
        station: "dereth-plugin-host-retail::cpu::keys::the_contracts_command_keys_case_runs_as_its_expectations_say_and_the_game_never_hears_the_key",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.a-plugin-hears-the-messages-the-client-receives-and-sends",
        says: "In the retail client, a plugin that reads the message stream hears each message \
               the client receives and each one it sends, as the client handles it, by name and \
               by direction.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1771-RETAIL-MESSAGES"),
        station: "dereth-plugin-host-retail::cpu::messages::a_plugin_hears_the_messages_the_client_receives_and_sends",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.a-plugin-in-the-retail-client-says-hello-and-answers-its-command",
        says: "Started into the retail client, the plugin host checks that it is the client its hook \
               table is for and hooks it; each frame steps the plugins, what a plugin prints \
               reaches the chat once the game is on screen, and a command it claims, entered in \
               the chat bar, is kept from the client and answered.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1771-RETAIL-HOST-HELLO"),
        station: "dereth-plugin-host-retail::cpu::hello::start_hooks_the_client_and_a_plugin_says_hello_and_answers_its_command",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.a-plugin-reads-and-changes-the-players-keys-on-the-clients-own-key-map",
        says: "In the retail client a plugin reads the keys on each action the game's key page \
               lists, named as the page names them, and after the player's gesture gives a key the \
               player pressed to an action, or takes one off, through the client's own key map and \
               in the order its key page does: whatever the key clashes with in the maps sharing \
               keys is taken off, a row already showing three keys gives up its first, bound to \
               nothing, and a key taken off is bound to nothing; the key page's rows are told each \
               change. A key an action the player may not change holds is refused, nothing changes \
               while the game's key page is on the screen or taking a key, and the host writes no \
               file: the client writes the key map when it ends. Without the client's key map the \
               host does not offer the keys.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1796-RETAIL-BINDINGS"),
        station: "dereth-plugin-host-retail::cpu::keys::the_contracts_key_bindings_case_runs_as_its_expectations_say_on_the_clients_own_key_map",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.a-plugins-action-goes-out-through-the-clients-own-sender",
        says: "In the retail client, a plugin's action goes through Dereth's own interaction step. \
               Selecting, using and appraising an object, closing a vendor, changing the stance, \
               attacking, stopping an attack, casting a spell, turning, the run lock, the \
               movement keys and jumping, and moving, dropping and merging items go through the \
               client's own paths for the player's clicks and keys (a \
               move, a drop or a merge only while the client's split slider would move the count \
               asked for), and the client's selection is the one plugins read; every other \
               request of a plugin's action (using one item on another, giving, splitting, \
               wielding, inscribing, salvaging, buying and selling, trading, the fellowship's, and \
               raising a skill, an attribute or a vital) goes out through the client's own sender \
               of game actions, under the client's next action number, as the bytes Dereth's \
               client sends. A send the client refuses gives the number back, \
               and an action the host can't carry out yet, or whose way into the client wasn't \
               found, fails at once as unavailable.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1771-RETAIL-HOST-ACTIONS"),
        station: "dereth-plugin-host-retail::cpu::actions::the_fellowships_actions_go_out_as_the_retail_clients_own_bytes",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.a-plugins-chat-lines-are-said-and-never-taken-for-a-command",
        says: "In the retail client the lines a plugin sends in the chat (`chat.say`, \
               `chat.command`) go out through the client's own path for a typed line, held to the \
               plugin's chat allowance (a refused line is never said), and none is taken for a \
               command, even one the plugin claimed after sending it: only the player's typing is. \
               None is kept among the lines the chat bar brings back with the up key: the client \
               keeps a line there only after the player enters it, past the path the host says \
               them through.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1791-RETAIL-CHAT"),
        station: "dereth-plugin-host-retail::cpu::chat::a_plugins_chat_lines_are_said_within_its_allowance_and_never_taken_for_a_command",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.a-plugins-option-goes-through-the-clients-own-setter",
        says: "In the retail client, a plugin's on/off character option goes to the client's own \
               setter of options, as the options panel's checkbox does, under the option's own \
               number, so the client's copy, its panel and its own save follow; nothing goes out \
               through the client's sender. The options plugins read are the client's own, read \
               back each frame, so the plugin's promise settles once the client's copy shows the \
               value, an option the client doesn't take fails as it times out, and a change the \
               player makes in the client's panel reaches the plugins. Where the setter wasn't \
               found, an option fails at once as unavailable.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1771-RETAIL-HOST-OPTIONS"),
        station: "dereth-plugin-host-retail::cpu::options::a_plugins_option_goes_through_the_clients_own_setter_and_is_read_back",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.a-plugins-plans-routes-and-journeys-are-carried-out-in-the-retail-client",
        says: "In the retail client a plugin's walking route (`nav.path`), the place a position is \
               on and a dungeon's rooms, the plan of a journey (`nav.plan`) and the journey \
               itself (`nav.path_to`) are the same travel's as in Dereth's own client, planned \
               over the land read from the installed client's data files, round the objects the \
               server put in the world. The land, the spell table, the Training Academy's \
               landblocks and the bodies' shapes are read off the client's thread the first time a \
               plan is asked for, and the requests wait until they are in; the planner is made on \
               a thread of its own, and no frame of the client's waits for it; the land keeps its \
               landblocks within a fixed bound, and the planner the dungeons it has planned in \
               and the cells it reads, each the longest unused let go first and made again, the \
               same, when next needed. A journey's steps are carried out as the client's own \
               movement keys, heading, uses, casts and stance; what it would ask the player is \
               answered no.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1786-RETAIL-PLANS"),
        station: "dereth-plugin-host-retail::dat::plans::a_plugins_route_and_plan_are_answered_and_its_journey_is_walked_there",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.retail.a-plugins-sound-plays-as-the-games-own-interface-sounds-do",
        says: "In the retail client a plugin's sound, one of the game's by its id or a WAV file \
               of its package, plays as the client plays its own interface sounds: a buffer of \
               the host's on the client's own sound device, made once for each sound, and each \
               play on one of the client's own voices at the loudness the client works out for an \
               interface sound of that volume, by the player's sound volume. With the interface's \
               sounds off, or the client behind with sounds playing only while it is in use, the \
               sound is not heard; the plugins hold at most four of the client's voices at once; \
               the buffers are kept within a bound and let go only once no voice holds them. \
               Without a sound device the host does not offer sounds.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1798-RETAIL-SOUNDS"),
        station: "dereth-plugin-host-retail::cpu::sound::the_contracts_sounds_case_plays_a_game_sound_and_a_file_on_the_clients_own_voices",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.a-plugins-window-shows-the-games-icons-from-the-installed-files",
        says: "In the retail client a plugin's window shows a game icon by its id (`ui.icons`), \
               read from the installed client's data files the first time it is shown; an id the \
               data has no picture for shows none. The host offers the icons where it read the \
               data files, and not where they would not open.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1792-RETAIL-ICONS"),
        station: "dereth-plugin-host-retail::dat::skin::the_retail_skin_shows_a_game_icon_from_the_installed_data",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.retail.a-question-a-plugin-answers-opens-no-dialog-in-the-retail-client",
        says: "In the retail client, a question the server asks that is a plugin's to answer by \
               Dereth's own rule (a craft question about the plugin's own combine, or a Yes/No \
               question right after its own give or use, within thirty seconds and with no give or \
               use of the player's since) opens no dialog: the plugin hears it, and its answer, or \
               No once it has waited ten seconds, goes out through the client's own sender of game \
               actions as the bytes Dereth's client sends. Every other question goes on to the \
               client's own dialog, the plugins don't hear it and the host answers nothing. Where \
               the client's handler of questions isn't hooked, every question is the client's and \
               answering one is unavailable.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1771-RETAIL-HOST-QUESTIONS"),
        station: "dereth-plugin-host-retail::cpu::questions::a_question_after_a_plugins_own_use_opens_no_dialog_and_its_answer_goes_out",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.a-question-put-to-the-character-a-plugin-answers-closes-the-games-box",
        says: "In the retail client, a question put to the character (a fellowship invitation, an \
               allegiance sworn to it, or a Yes/No the game shows in its own box) that a plugin \
               answers is answered once: the answer goes out through the client's own sender of \
               game actions as the bytes Dereth's client sends, the game's box for it closes the \
               way the client closes one the server takes back, with nothing more sent, and the \
               host's log says so. The player's own answer in the box, or the server taking the \
               question back, ends it first, and a plugin's later answer is refused; a kind no \
               plugin may answer is not kept. Where the client's way to close the box isn't found, \
               the answer still goes and the box stays up.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1774-RETAIL-QUESTIONS-ANSWERED"),
        station: "dereth-plugin-host-retail::cpu::questions::a_plugins_answer_to_a_question_put_to_the_character_goes_once_and_the_games_box_closes",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.a-retail-client-fix-is-a-switch-of-the-players-and-the-palette-leak-is-mended",
        says: "Started with Dereth's plugin host, the retail client can have faults of its own \
               mended by the host, each fix a switch of the player's (a file in the host's settings \
               folder, or the starter's option for one start) with its own default. A fix changes \
               the client's code at start, before the client runs, only where it finds the \
               client's own bytes: a place already fixed is left as it is, and one it doesn't \
               recognize is left alone and said in the host's log. The palette fix, on by default, \
               mends the client's leak of the modified palettes of creatures, armor and items, \
               which took one reference too many and were never let go. The large-address fix, \
               on by default, mends the client's padding of what it packs and unpacks to four \
               bytes, which went four bytes too far for anything above two gigabytes, where the \
               client may be given memory, at every place the client pads so and nowhere else. \
               The shared-data fix, on by default, lets a client start beside another on one \
               install: the client no longer refuses to run while another does, and it shares its \
               data files for reading and writing, its own choice of access kept.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1771-RETAIL-CLIENT-FIXES"),
        station: "dereth-plugin-host-retail::dat::fixes::every_client_fix_patch_is_where_the_table_says_and_stock_in_the_installed_client",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.retail.a-test-enters-a-named-character-and-logs-it-off-with-no-input",
        says: "Started for a test, the retail client's plugin host takes a test program's request \
               over its loopback socket to enter a character of the account by name, at the \
               character screen only, and to log the character in the world off; each goes \
               through the client's own Enter World or log-off, with no key or click, and a \
               request it cannot carry out is answered with why.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-1771-RETAIL-TEST-ENTER"),
        station: "dereth-plugin-host-retail::cpu::pregame::a_test_enters_a_named_character_and_logs_it_off_with_no_input",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.a-tests-crash-leaves-a-small-dump-and-a-line-saying-the-fault",
        says: "Started for a test with crash dumps on, the retail client's plugin host writes a \
               small dump of the process when the client crashes (its threads, their stacks and \
               its modules, never its command line, environment or memory beyond the stacks) with \
               the system's own dump writer, into the host's settings folder, keeping the newest \
               five, and says in its log the fault by name and where it was, as a module and an \
               offset; the fault then goes on to the filter that was there before. A test may \
               crash the client on purpose through its loopback socket, the system's error \
               reporting kept from showing anything for that process.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-1771-RETAIL-CRASH-DUMP"),
        station: "dereth-plugin-host-retail::cpu::socket::a_tests_crash_says_the_fault_by_name_and_where_it_was",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.at-the-character-screen-a-plugin-reads-the-list-and-enters-a-character",
        says: "In the retail client, the plugin host runs its plugins at the character screen: \
               they hear the account's characters from the server's list as the client receives \
               it, and a plugin's entry into the world as one of them goes through the client's \
               own Enter World.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1771-RETAIL-PREGAME"),
        station: "dereth-plugin-host-retail::cpu::pregame::at_the_character_screen_a_plugin_reads_the_list_and_enters_a_character",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.close-on-disconnect-ends-the-client-on-the-disconnected-screen-only-when-switched-on",
        says: "The retail client waits on the screen it shows when its server is gone until the \
               player presses its one button. With the client fix close-on-disconnect, off unless \
               the player turns it on, the host ends the client as its own close does five seconds \
               into that screen, once more at twenty-five, and at sixty says in its log that it gave \
               up; leaving the screen starts the count again. Each screen the host tells apart is \
               checked where the client queues it, and one not found there is left out alone.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1771-RETAIL-CLOSE-ON-DISCONNECT"),
        station: "dereth-plugin-host-retail::cpu::pregame::switched_on_the_client_is_ended_five_seconds_into_the_disconnected_screen_then_once_more",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.plugin-windows-are-drawn-over-the-retail-client-and-leave-its-device-as-it-was",
        says: "Inside the retail client, plugin windows are drawn by the widget kit with the \
               client's own graphics device at the end of each frame, over everything the client \
               drew; every state the drawing changes is put back, nothing is drawn while the \
               device is lost, and the pictures made on a device the client replaces are let go of.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1771-RETAIL-WINDOWS-DRAWN"),
        station: "dereth-plugin-host-retail::cpu::windows::a_plugin_window_is_drawn_with_the_clients_device_and_leaves_its_state_as_the_client_set_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.recipe-queries-are-offered-only-where-the-server-answers-them",
        says: "In the retail client the plugins' recipe queries (`craft.recipes`) are offered only \
               once the server has said it answers them, in its offer of what it answers beyond the \
               game; a server sends that offer only to a client that asks for it, which the retail \
               client does not, so they stay off, and the host's log says why.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1792-RETAIL-RECIPES"),
        station: "dereth-plugin-host-retail::cpu::actions::recipe_queries_are_offered_only_after_the_servers_offer",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.the-fellowship-withdrawal-fix-closes-a-taken-back-invitations-box-and-sends-nothing",
        says: "When the server takes back a fellowship invitation, the retail client leaves its \
               box up: a later click answers a question that is gone, and while it is up a new \
               invitation gets no box. With the client fix fellowship-withdrawal, on unless the \
               player turns it off, the host closes that invitation's box the client's own way \
               when the server takes it back, and nothing is sent. A take-back naming another \
               invitation closes nothing.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1881-RETAIL-FELLOWSHIP-WITHDRAWAL"),
        station: "dereth-plugin-host-retail::cpu::questions::switched_on_a_fellowship_invitation_the_server_takes_back_has_its_box_closed_and_nothing_sent",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.the-full-screen-fallback-goes-windowed-where-exclusive-full-screen-is-refused",
        says: "Where the system refuses the retail client exclusive full screen, the client gives \
               up with a graphics error and quits. With the client fix full-screen-fallback, on \
               unless the player turns it off, the host takes the client's own two requests of the \
               graphics device, making it and resetting it, passes each on as asked, and where \
               exclusive full screen is refused as an invalid call asks again windowed at the \
               same size, the client going on with a window over the whole screen; every later \
               exclusive request goes windowed at once. Every other answer, a device lost for now \
               among them, is the device's, untouched. A test may refuse every exclusive request \
               without asking the device.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1771-RETAIL-FULL-SCREEN-FALLBACK"),
        station: "dereth-plugin-host-retail::cpu::view::the_full_screen_fallback_asks_again_windowed_where_exclusive_full_screen_is_refused",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.the-host-keeps-dereths-own-model-from-the-clients-messages",
        says: "In the retail client, the plugin host keeps Dereth's own model of the game from \
               the messages the client receives and sends, as the client handles them, so its \
               plugins read the same objects and the same player Dereth's own client would.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1771-RETAIL-MODEL"),
        station: "dereth-plugin-host-retail::model::recordings::the_hosts_model_matches_dereths_own_object_for_object_on_six_recordings",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.the-host-tells-who-changed-the-selection",
        says: "In the retail client `world.selection_changed` says who changed the selection: the \
               player, by the mouse or a key, where the client selected while it handled the \
               player's press; a plugin, named, where its action asked for it; and the client \
               itself for any other change, one after a press that selected something else \
               included.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1792-RETAIL-SELECTION-SOURCE"),
        station: "dereth-plugin-host-retail::cpu::selection::the_host_tells_whether_the_player_a_plugin_or_the_client_changed_the_selection",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.the-key-prompt-takes-the-players-next-key-before-the-game-hears-it",
        says: "In the retail client, while a plugin asks the player for a key, the host's prompt \
               takes every key and button where the game's key page takes its own, before any of \
               the game's key maps, and no typed character reaches anything. The key is the next \
               one pressed and let go, with the keys held as it went down, never the release of a \
               key held from before the prompt; a pointer move and a plain left click are passed \
               over and Esc cancels. The prompt waits while the game's key page is taking a key, \
               and the host's handler is let go once the key is taken, and at any frame that finds \
               it set with no key asked for.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1796-RETAIL-KEY-PROMPT"),
        station: "dereth-plugin-host-retail::cpu::keys::the_prompt_takes_the_next_key_pressed_not_the_release_of_one_held_from_before",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.the-mouse-over-a-plugin-window-is-the-windows-and-the-rest-is-the-clients",
        says: "Inside the retail client, the pointer, its buttons and the wheel over a plugin \
               window are the window's and never reach the client, and so is every move of a drag \
               the window took; everything else, and every key while no line of a plugin window \
               has the keyboard, goes on to the client untouched.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1771-RETAIL-WINDOWS-INPUT"),
        station: "dereth-plugin-host-retail::cpu::windows::the_mouse_over_a_plugin_window_is_the_windows_and_everything_else_goes_on_to_the_client",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.the-plugins-arrow-is-drawn-under-the-retail-clients-interface",
        says: "In the retail client the plugins' arrow is drawn under the client's own interface, \
               as the client starts drawing it over its finished view of the world: with the \
               client's graphics device, in the client's own scene, its state put back after. The \
               arrow (`overlay.arrow`) is offered only where the client's drawing of its \
               interface was hooked, and the host's log says what depth buffer the world was \
               drawn with, there for what is drawn in the world.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1787-RETAIL-OVERLAYS"),
        station: "dereth-plugin-host-retail::cpu::overlays::a_plugins_arrow_is_drawn_under_the_clients_interface_and_leaves_its_state_as_it_was",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.the-plugins-blips-are-drawn-on-the-retail-clients-radar",
        says: "In the retail client the plugins' blips (`overlay.radar`), a journey's among them, \
               are drawn on the client's own radar where it would draw its own: heading-up from \
               the middle of its field of blips, read from the radar on the screen, by the field's \
               radius in pixels over the radar's range where the player stands (75 metres outdoors, \
               25 inside), the sum cut toward zero; left out at or past a metre inside the range \
               and outside the field; at 65% of their colour when 5 metres or more above or below \
               the player; and none while the radar is not shown. Offered only where the radar was \
               found.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1787-RETAIL-RADAR"),
        station: "dereth-plugin-host-retail::cpu::overlays::a_plugins_blips_go_on_the_clients_radar_as_its_own_do",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.the-plugins-hear-the-players-presses-on-the-retail-clients-map",
        says: "In the retail client a press of the player's on the game's map, where the map shows \
               a place in the world, is told to the plugins (`map.clicks`) at the next frame: the \
               place under the pointer (where a marker there is drawn on the pixel pressed), the \
               button and the modifiers held. The press still reaches the map, told as well as, \
               never instead of, what the map does with it; one on a plugin's window over the map, \
               one off the map and any while the map is not shown are told to no one.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1792-RETAIL-MAP-CLICKS"),
        station: "dereth-plugin-host-retail::cpu::windows::the_players_presses_on_the_clients_map_are_told_to_the_plugins_and_still_reach_the_map",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.the-plugins-know-a-worlds-places-in-the-retail-client",
        says: "In the retail client the plugins know a world's places and portals as they do in \
               Dereth's own client, from the same travel: the lifestones, portals, vendors and \
               people the server puts in the world, learned as the character sees them and kept \
               in the host's settings folder under the world's name and the server; the era's \
               place package (the one the starter names, else the newest end-of-retail package \
               the launcher built) as hints; and the portals and places the world's status \
               publishes. The places the game's own data names come in once its files are read.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1786-RETAIL-PLACES"),
        station: "dereth-plugin-host-retail::cpu::intake::the_places_the_server_shows_are_learned_kept_for_the_world_and_read_back",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.the-plugins-map-marks-are-drawn-on-the-retail-clients-map",
        says: "In the retail client the plugins' points and lines on the map (`overlay.map`), a \
               shown journey's line among them, are drawn over the client's own map page where the \
               map would put its own markers: across the area its markers go on, read from the map, \
               by the place's map coordinates (ten to a unit, from 1,024 in, north up), from where \
               the map's markers are held on the screen; a place indoors is off the map; none is \
               drawn while the map is not shown. Offered only where the map was found.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1787-RETAIL-MAP"),
        station: "dereth-plugin-host-retail::cpu::overlays::a_plugins_points_and_line_go_on_the_clients_map_as_its_own_markers_do",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.the-plugins-marks-in-the-world-are-drawn-in-the-retail-clients-view",
        says: "In the retail client the plugins' markers, lines, rings, squares, floating text and \
               nametags in the world are drawn under the client's interface where its own camera \
               sees their places, tested against the depth the world was drawn with: hidden where \
               the world stands in front of them unless drawn over it. A mark farther than 90 \
               metres is held to the depth of 90 metres, so it shows over the client's sky, which \
               the client draws nearer than the farthest of the world. The marks in the world \
               (`overlay.world`) are offered only where the world's part of the screen was found.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1787-RETAIL-WORLD-MARKS"),
        station: "dereth-plugin-host-retail::cpu::overlays::a_far_mark_shows_over_the_sky_and_a_near_mark_behind_a_wall_is_hidden",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.the-plugins-own-drawn-windows-are-drawn-and-heard-in-the-retail-client",
        says: "In the retail client the plugins' windows of their own drawing (`ui.immediate`, and \
               typed text into them with `ui.immediate.textinput`) are drawn over the client with \
               its own graphics device, each command cut to its clip, the plugins' textures kept on \
               the device; and the player's pointer, buttons, wheel, keys and typed text reach them \
               first, as the plugin host routes them (the pointer to the frontmost window drawn \
               under it that takes it, keys and text to the one with the focus while it takes them), \
               kept from the game while a window takes them. A part of a window's rectangle it draws \
               nothing in is the game's, the pointer passing over a window is no gesture of the \
               player's, and a key let go reaches the game whatever kept it going down.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1788-RETAIL-IMMEDIATE"),
        station: "dereth-plugin-host-retail::cpu::windows::a_plugins_own_window_is_drawn_cut_to_its_clip_and_hears_the_players_input",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.the-plugins-paths-and-batches-are-drawn-through-the-retail-clients-view",
        says: "In the retail client a shown journey's way (the wisp and its motes) and its end (the \
               selection's ring and the arrow over it), the plugins' paths in their looks, and each \
               plugin's batch of lines, rings and triangles are drawn under the client's interface \
               where its own camera sees them, in the interface's own pictures: each place held over \
               the land's ground (or its own height where that is higher, or indoors), a band turned \
               across its line on the screen, its width at its distance; tested against the depth the \
               world was drawn with, hidden where the world stands in front of them unless drawn over \
               it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1787-RETAIL-PATHS"),
        station: "dereth-plugin-host-retail::cpu::overlays::a_plugins_path_and_batch_are_drawn_through_the_world_and_hidden_behind_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.the-plugins-read-the-characters-contracts-in-the-retail-client",
        says: "In the retail client the plugins read the character's contracts (`quests`) as the \
               client's own tracker keeps them: the table the server sends as the character \
               enters (`Social_SendClientContractTrackerTable`) and each change it sends \
               (`Social_SendClientContractTracker`), named from the game's data; and ask for \
               the server's quest list (`quests.flags`), its ask and the line bounding its answer \
               said as the client says a line, as every line a plugin sends on the player's behalf \
               is.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1791-RETAIL-QUESTS"),
        station: "dereth-plugin-host-retail::cpu::quests::the_characters_contracts_reach_the_plugins_as_the_server_sends_them",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.the-plugins-read-the-games-data-from-the-installed-clients-files",
        says: "In the retail client a plugin reads the game's data (`game.data`: a landblock, a \
               dungeon or building cell) from the installed client's own files, and is answered \
               what Dereth's own client answers from them. The files are read on a thread of the \
               host's own, never the client's: a landblock or cell not yet read answers pending \
               (`nil, \"pending\"`) and is read, and is answered whole once in; plain nil only \
               where the files hold no such thing. Once a plugin has asked, the landblocks round \
               the character and the cells of the one it stands in are read ahead as it moves. What \
               is read is kept within a fixed bound, the longest unused let go first. Where the \
               files are not read, the game's data is not offered, and the host's log says why.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1790-RETAIL-GAME-DATA"),
        station: "dereth-plugin-host-retail::dat::game_data::a_plugin_reads_the_same_landblock_and_dungeon_cell_as_in_dereths_own_client",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.retail.the-plugins-read-the-shortcut-bar-as-the-player-changes-it",
        says: "In the retail client the plugins read the shortcut bar (`toolbar`): as the \
               character's description gives it at login, and with each object the player drops \
               on it or takes off, as the client tells the server, changed at the next frame for \
               `toolbar.changed` and `toolbar.get` alike.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1792-RETAIL-TOOLBAR"),
        station: "dereth-plugin-host-retail::cpu::actions::the_plugins_read_the_shortcut_bar_as_the_player_changes_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.the-plugins-talk-to-the-players-other-retail-clients-on-this-machine",
        says: "In the retail client a plugin's messages to its copies in the player's other \
               clients on this machine (`peers.local`) go over the loopback bus the desktop's \
               clients use, each client listing its loopback port in a folder they share (the \
               settings folder's own, or the one the starter names): the same plugin in each other \
               client hears them with the sending character, and nothing else hears them. A \
               message the contract refuses (more than twenty a second, more than 64 KiB) is never \
               sent. With a test's depth probe the host's log says each message sent and heard, and \
               whom it came from.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1789-RETAIL-PEERS"),
        station: "dereth-plugin-host-retail::cpu::peers::the_players_retail_clients_on_one_bus_hear_each_others_plugins_and_no_one_else_does",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.the-servers-plugin-audit-is-answered-with-the-hosts-own-answer",
        says: "In the retail client, the server's audit of the plugins (which plugins run, and one \
               plugin by its id or its name) is answered through the client's own sender of game \
               actions with the bytes Dereth's own client sends for the same plugins; the \
               client's own answer, which says no plugins run, never goes out.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1771-RETAIL-HOST-AUDIT"),
        station: "dereth-plugin-host-retail::cpu::questions::the_servers_audit_is_answered_with_dereths_own_answer_never_the_clients",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.retail.the-view-fit-puts-the-view-back-after-a-display-shrink-it-saw",
        says: "The retail client saves the size of its 3D view with the character whenever it \
               changes, and gives it back at every login: after the display shrank, the view \
               shrank with it and stayed small. With the client fix view-fit, on unless the player \
               turns it off, the host looks at the display and the view twice a second in the world; \
               when the display shrinks and the view changes with it, the view as it was is kept, \
               for the character, in the host's settings folder (the view judged against what was \
               seen before the display changed, as it is laid out again a little after); once the \
               display is that size again and the view still isn't back, two seconds after the \
               display changed or at a later login, the view is put back through its own resizing \
               and moving, a few tries at most. A change of the view with no display change around \
               it is the player's: a kept size is let go, and a view nobody shrank is never \
               touched.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1771-RETAIL-VIEW-FIT"),
        station: "dereth-plugin-host-retail::cpu::view::switched_on_the_host_puts_the_3d_view_back_after_a_display_shrink_and_at_the_next_login",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.auto-login-enters-the-chosen-character-and-retries",
        says: "The Auto-login sample logs the chosen character in when the character list comes up, tries \
               again while the server says it is still in the world, and types the listed \
               commands after login.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SAMPLE-AUTOLOGIN"),
        station: "dereth-testkit::cpu::plugins::scenario_auto_login_enters_the_chosen_character_and_retries_while_it_is_still_in_the_world",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.auto-logins-window-chooses-the-character-and-orders-the-lines-typed-after-login",
        says: "The Auto-login sample's window offers the account's characters at the character \
               list; choosing one turns logging in on, as its command does; the lines it types \
               after login are added, removed and put in order there and typed in that order; and \
               its button logs the next character in.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-WINDOW-AUTOLOGIN"),
        station: "dereth-testkit::cpu::plugins::windows::scenario_auto_logins_window_chooses_the_character_and_orders_the_lines_typed_after_login",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.follow-brings-another-client-to-the-leader",
        says: "The Follow sample, leading in one client and following in another on the same machine, \
               brings the follower within range of the leader as it moves.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SAMPLE-FOLLOW"),
        station: "dereth-testkit::cpu::plugins::scenario_follow_brings_another_client_to_the_leader",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.follows-window-lists-the-other-clients-to-follow-and-sends-a-line-to-the-followers",
        says: "The Follow sample's window lists the player's other clients on the machine; it \
               leads, follows the client chosen (which closes on the leader as it moves) and \
               stops by its buttons, says what it is doing, and sends a line from the leader for \
               every follower to type.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-WINDOW-FOLLOW"),
        station: "dereth-testkit::cpu::plugins::windows::scenario_follows_window_lists_the_other_clients_to_follow_and_sends_a_line_to_the_followers",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.id-notices-watches-for-names-and-unknown-scrolls-and-alerts-as-set",
        says: "ID Notices notices the names it watches for (part of a name, or the whole of one in \
               quotes) on items in an opened container and on creatures coming into view, and \
               scrolls of spells the character does not know from a level up, each kind under its \
               own alert: chat, a toast as well, or off.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-IDNOTICES-ALERTS"),
        station: "dereth-testkit::cpu::plugins::windows::scenario_id_notices_watches_for_names_and_unknown_scrolls_and_alerts_as_set",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.id-notices-window-sets-the-value-and-the-spell-words-that-matter",
        says: "The ID Notices sample's settings window sets the value an item must be worth for a \
               notice and the spell words that make one, as its command does; an item worth more \
               is noticed and one worth less is not.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-WINDOW-IDNOTICES"),
        station: "dereth-testkit::cpu::plugins::windows::scenario_id_notices_window_sets_the_value_and_the_spell_words_that_matter",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.only-an-administrator-has-the-admin-window",
        says: "The Admin sample has a window only for a character with the administrator flag: for any \
               other there is no window, no key and nothing on the plugin bar, and /admin says \
               why; with the flag its key opens the window, and when the flag goes the forms and \
               the key go with it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-ADMIN-ONLY-ADMINS"),
        station: "dereth-testkit::cpu::plugins::admin::scenario_only_an_administrator_has_the_admin_window",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.tanks-in-one-fellow-on-a-machine-heal-each-other-and-share-their-debuffs",
        says: "Tanks in two clients on one machine in one fellow of their own (PeerFellow, VI2's \
               fellow) heal each other from the vitals each tells over the machine's bus, with no \
               fellowship between them; a vulnerability one has put on a monster the other does not \
               cast again, and fights that monster before a nearer one; a Tank in no fellow of its \
               own hears none of it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-PEER-FELLOW"),
        station: "dereth-testkit::cpu::plugins::tank_fellows::scenario_tanks_in_one_fellow_on_a_machine_heal_each_other_and_share_their_debuffs",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-admin-window-takes-players-and-places-only-from-the-servers-replies",
        says: "The Admin sample fills its list of players and its location box only from the kinds of \
               line a server answers a command in; another player's speech or emote that reads \
               like a reply fills neither.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-ADMIN-REPLIES"),
        station: "dereth-testkit::cpu::plugins::admin::scenario_the_admin_window_takes_players_and_places_only_from_the_servers_replies",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-admin-windows-buttons-send-the-typed-line-and-what-is-hard-to-undo-takes-a-second-press",
        says: "Each of the Admin sample's buttons sends the chat line an administrator would type; one \
               that is hard to undo sends it only at a second press of the same command on the \
               same selection, and a command on the selection is sent after the server has \
               appraised the selection.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-ADMIN-LINES"),
        station: "dereth-testkit::cpu::plugins::admin::scenario_the_admin_windows_buttons_send_the_typed_line_and_what_is_hard_to_undo_takes_a_second_press",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-buffbot-answers-tells-and-buffs-each-player-in-turn",
        says: "The Buffbot sample, in a world that denies combat and allows support, answers help and \
               list tells and buffs each player who tells it a profile's name in turn: each family of \
               the profile at the highest level it knows, the player told its place in line, and Done \
               when its buffs are cast. A player of another world is told it can't be buffed, and \
               takes no place in the line.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-BUFFBOT-TELLS"),
        station: "dereth-testkit::cpu::plugins::buffbot::scenario_the_buffbot_answers_tells_and_buffs_each_player_in_turn",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-buffbot-buys-its-components-again-when-low-and-goes-back-to-its-post",
        says: "What the Buffbot sample's Restock setting lists (an item, how many to keep, and the \
               vendor that sells it) is bought again when the character holds under RestockAt percent \
               of it: between players, with the line empty or with an item run out, it walks to each \
               vendor it needs, buys up to the counts its pyreals pay for, and walks back to its post \
               (where it was first turned on); a request made while it is away is told to wait in \
               line and is buffed once it is back, and a character moved off its post walks back to \
               it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-BUFFBOT-RESTOCK"),
        station: "dereth-testkit::cpu::plugins::buffbot::scenario_the_buffbot_buys_its_components_again_when_low_and_goes_back_to_its_post",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-buffbot-caps-each-players-requests-and-its-line",
        says: "The Buffbot sample takes at most its cap of requests from a player in an hour and at \
               most its longest line, tells a player already waiting its place again, and lets a \
               player leave the line with cancel.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-BUFFBOT-CAP"),
        station: "dereth-testkit::cpu::plugins::buffbot::scenario_the_buffbot_caps_each_players_requests_and_its_line",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-buffbot-casts-a-fizzle-again-and-waits-for-a-player-out-of-range",
        says: "The Buffbot sample casts a fizzled spell again, three tries at most, and asks a player \
               further than its range to come closer, buffing it once it is near and skipping it when \
               it does not come within the wait.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-BUFFBOT-RANGE"),
        station: "dereth-testkit::cpu::plugins::buffbot::scenario_the_buffbot_casts_a_fizzle_again_and_waits_for_a_player_out_of_range",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-buffbot-casts-its-own-buffs-by-a-self-profile-and-keeps-them-up",
        says: "The Buffbot sample casts the character's own buffs by a self profile, on the \
               character and on the weapon and armor it wields and wears, each at the best level \
               it casts reliably and only when it runs low, and with SelfBuff on keeps them up \
               between players.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-BUFFBOT-SELF"),
        station: "dereth-testkit::cpu::plugins::buffbot::scenario_the_buffbot_casts_its_own_buffs_by_a_self_profile_and_keeps_them_up",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-buffbot-gets-its-mana-back-and-warns-of-low-components",
        says: "The Buffbot sample gets its mana back between players when it runs low (Stamina to \
               Mana, a mana potion, a rest), telling the player waiting, and warns once of each \
               component it is using up and has few of left.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-BUFFBOT-MANA"),
        station: "dereth-testkit::cpu::plugins::buffbot::scenario_the_buffbot_gets_its_mana_back_and_warns_of_low_components",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-chat-filter-takes-up-what-the-chat-logger-kept",
        says: "The Chat Filter takes the place of the Chat Logger: the logger's filter words hide \
               lines as rules of the filter's own, its log is the filter's, and a rule keeping \
               every line keeps on what the logger did.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CHATFILTER-CARRIED"),
        station: "dereth-testkit::cpu::plugins::windows::scenario_the_chat_filter_takes_up_what_the_chat_logger_kept",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-chat-filters-rules-hide-highlight-and-log-lines-and-its-window-edits-them",
        says: "The Chat Filter sample's rules match a line by its words, its channel or its \
               sender, and hide it, highlight it (shown again in the rule's style) or keep it in \
               its log; its window adds, changes, removes and switches the rules, as its command \
               does, and lists what the log kept.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-WINDOW-CHATFILTER"),
        station: "dereth-testkit::cpu::plugins::windows::scenario_the_chat_filters_rules_hide_highlight_and_log_lines_and_its_window_edits_them",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-inventory-logs-each-character-and-finds-items-across-them",
        says: "The Inventory sample logs what each character holds and wears for the world, and \
               another character finds those items by words of their names, spells or sets, reads \
               a logged item's line, and is told what an item it selected is when its appraisal \
               comes.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-INVENTORY-LOG"),
        station: "dereth-testkit::cpu::plugins::inventory::scenario_the_inventory_logs_each_character_and_finds_items_across_them",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-inventory-stacks-packs-puts-gear-on-again-and-trades-by-a-vendors-profile",
        says: "The Inventory sample merges partial stacks, puts items in the packs its rules name, \
               puts a saved set of gear on again, and at a vendor sells and buys by the vendor's \
               own loot profile.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-INVENTORY-TOOLS"),
        station: "dereth-testkit::cpu::plugins::inventory::scenario_the_inventory_stacks_packs_puts_gear_on_again_and_trades_by_a_vendors_profile",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-looter-hears-the-tank-running-on-the-status-board",
        says: "On a host with the status board, the Tank sample publishes whether it runs there \
               and the Looter sample subscribes to it: the Looter hears the Tank start and stop \
               at the next frame, Auto ticked or not, without asking the Tank's running service, \
               and while the Tank runs it leaves the corpses opened to the Tank.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LOOTER-TANK-STATUS"),
        station: "dereth-testkit::cpu::plugins::windows::scenario_the_looter_hears_the_tank_running_on_the_status_board",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-looter-keeps-what-its-profile-keeps-and-id-notices-reports-it",
        says: "The Looter sample, clicked with a corpse selected, opens it, keeps what its loot \
               profile keeps and leaves the rest, while the ID Notices sample appraises what the \
               corpse held and reports the valuable item in the chat window.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SAMPLES"),
        station: "dereth-testkit::cpu::plugins::scenario_the_looter_keeps_what_its_profile_keeps_and_id_notices_reports_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-looter-waits-while-the-tank-runs",
        says: "With Auto ticked the Looter sample loots each corpse the player opens, but while the \
               Tank sample runs (on a host without the status board, its running service says so) \
               it leaves the corpse to the Tank and says why in its window; a click on Loot still \
               loots, and Auto loots again once the Tank stops.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LOOTER-TANK"),
        station: "dereth-testkit::cpu::plugins::windows::scenario_the_looter_waits_while_the_tank_runs",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-looters-window-picks-a-profile-shows-its-rules-and-counts-what-it-kept",
        says: "The Looter sample's window chooses its loot profile among those in its data folder \
               and the one it comes with, as its command does, shows the chosen profile's rules in \
               plain words, and counts what it kept.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-WINDOW-LOOTER"),
        station: "dereth-testkit::cpu::plugins::windows::scenario_the_looters_window_picks_a_profile_shows_its_rules_and_counts_what_it_kept",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-navigator-brings-no-places-of-its-own",
        says: "The Navigator sample comes with no places or routes of its own: it finds only what the client \
               knows of the world (the towns and houses the game's data names, what it learned and \
               what the server publishes) and the places the player saved.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAVIGATOR-NO-SHIPPED-PLACES"),
        station: "dereth-testkit::cpu::plugins::navigator::scenario_the_navigator_brings_no_places_of_its_own",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-navigator-finds-a-place-as-it-is-typed-and-goes-there",
        says: "The Navigator sample's Where to? box lists places as they are typed (by name, by \
               type, coordinates), each with its type and where it is; the one picked is the \
               destination, named on the window's Destination line and marked in the world, and Go \
               travels there, its status line telling the journey; a place saved by the window's \
               Name and Save is in the same list under the Saved filter, a spot right-clicked on \
               the map under the Map filter, and Stop stops.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-WINDOW-NAVIGATOR"),
        station: "dereth-testkit::cpu::plugins::windows::scenario_the_navigator_finds_a_place_as_it_is_typed_and_goes_there",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-navigator-finds-places-by-name-and-type-and-points-at-the-nearest",
        says: "The Navigator sample finds places by a part of their name and by type, nearest \
               first: the towns of its list, the portals the client knows and the dungeons they \
               lead into, and the lifestones and portals the character has seen; it makes the \
               nearest of a type the destination, and goes into a dungeon through its portal.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAVIGATOR-PLACES"),
        station: "dereth-testkit::cpu::plugins::navigator::scenario_the_navigator_finds_places_by_name_and_type_and_points_at_the_nearest",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-navigator-goes-to-someone-a-place-names-within-use-range",
        says: "The Navigator's journey to a shopkeeper or someone else a place names ends within \
               3 metres of them where no walk gets to them, by Go or by name; one to a lifestone \
               goes to its place.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-1840-NAVIGATOR-NEAR"),
        station: "dereth-testkit::cpu::plugins::navigator::scenario_the_navigator_goes_to_someone_a_place_names_within_use_range",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-navigator-in-a-dungeon-lists-it-and-what-is-in-it-first-and-measures-from-where-it-is",
        says: "Inside a dungeon, the Navigator lists the dungeon and what is in it (its exits) \
               first, then the nearest places measured from where the dungeon is in the world, \
               where its portal on the land stands, not from the dungeon's own landblock.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAVIGATOR-IN-DUNGEON"),
        station: "dereth-testkit::cpu::plugins::navigator::scenario_the_navigator_in_a_dungeon_lists_it_and_what_is_in_it_first_and_measures_from_where_it_is",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-navigator-keeps-its-target-map-clicks-and-chat-coordinates-across-a-reload",
        says: "The Navigator sample keeps its destination, the spots picked on the map and the \
               coordinates seen in chat for the character on its world, so a reload puts them \
               back, and another character never sees them, whatever its name or world.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAVIGATOR-KEPT-STATE"),
        station: "dereth-testkit::cpu::plugins::navigator::scenario_the_navigator_keeps_its_target_map_clicks_and_chat_coordinates_across_a_reload",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-navigator-keeps-the-players-own-places-outdoors-and-in-a-dungeon",
        says: "The Navigator sample keeps the places the player saves by name for the world, \
               outdoors by their coordinates and in a dungeon by their cell, makes one the \
               destination from elsewhere, says where the character is, and forgets one when told.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAVIGATOR-SAVED"),
        station: "dereth-testkit::cpu::plugins::navigator::scenario_the_navigator_keeps_the_players_own_places_outdoors_and_in_a_dungeon",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-navigator-lists-coordinates-seen-in-chat-and-points-at-the-one-picked",
        says: "The Navigator sample lists the coordinates heard in chat in its one list, newest \
               first with who said them, and makes the one the player picks the destination, or the \
               newest when told.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAVIGATOR-CHAT"),
        station: "dereth-testkit::cpu::plugins::navigator::scenario_the_navigator_lists_coordinates_seen_in_chat_and_points_at_the_one_picked",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-navigator-maps-the-dungeon-floor-around-the-character",
        says: "The Navigator sample, in a dungeon with the game's data, opens its Dungeon Map in a \
               window of its own, reads the dungeon's rooms a few at a time and draws the outline \
               of the floors at the character's level around it, and dim the levels just above and \
               below, with the character's dot, within a canvas's limit.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAVIGATOR-MAP"),
        station: "dereth-testkit::dat::plugins::scenario_the_navigator_maps_the_dungeon_floor_around_the_character",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.samples.the-navigator-names-and-marks-the-dungeon-map-which-zooms-and-pans",
        says: "The Navigator's Dungeon Map names the dungeon as the portals the client knows into it \
               name it (the landblock only when none does), marks where they set a character down \
               and each portal inside it by its name, shows a Building... bar while the dungeon is \
               read and none once it is, zooms about the pointer under the wheel, moves under a \
               drag, and comes back to the character on Reset.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAVIGATOR-MAP-MARKS"),
        station: "dereth-testkit::dat::plugins::scenario_the_dungeon_map_names_the_dungeon_marks_its_portals_and_zooms_and_pans",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.samples.the-navigator-points-at-a-place-and-walks-there",
        says: "The Navigator sample makes coordinates typed to it the destination, with a world \
               marker and a map marker and no arrow, names it on its window, and walks there when \
               asked.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SAMPLE-NAVIGATOR"),
        station: "dereth-testkit::cpu::plugins::scenario_the_navigator_points_at_a_place_and_walks_there",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-navigator-says-each-way-to-a-place-in-chat-and-goes-the-best",
        says: "The Navigator sample asks the client for each way to its destination (the best one, \
               then without recalls, without portals and on foot, a way the same as one before said \
               once) and says each in chat with its legs; Go goes the best way, telling each leg as \
               it begins until it arrives.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAVIGATOR-ROUTES"),
        station: "dereth-testkit::cpu::plugins::navigator::scenario_the_navigator_says_each_way_to_a_place_in_chat_and_goes_the_best",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-navigator-says-what-it-knows-before-a-search",
        says: "Before a search, the Navigator's status line says how many portals and places the \
               client knows of the world, and /nav known says in chat where each was learned \
               (the era's package, the server, the character's own play, the game's data) and \
               where each of the character's recalls lands it: what the Where to? box has to go \
               on. The window keeps its own width however long its \
               destination and status lines are.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAV-KNOWLEDGE"),
        station: "dereth-testkit::cpu::plugins::navigator::scenario_the_navigator_says_what_it_knows_before_a_search",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-navigator-stops-going-to-a-target-it-was-pointed-away-from-or-cleared",
        says: "Going to a destination, the Navigator sample stops the character when the player \
               gives it another or clears it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAVIGATOR-STOP-ON-RETARGET"),
        station: "dereth-testkit::cpu::plugins::navigator::scenario_the_navigator_stops_going_to_a_target_it_was_pointed_away_from_or_cleared",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-navigator-takes-a-spot-picked-on-the-map-by-a-right-or-double-click",
        says: "A spot on the game's map picked with a right click, or two left clicks there in a \
               row, is the Navigator sample's destination, with its markers there; a single left \
               click, the map's own for dragging it, leaves the destination as it was.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAVIGATOR-MAP-CLICK"),
        station: "dereth-testkit::cpu::plugins::navigator::scenario_the_navigator_takes_a_spot_picked_on_the_map_by_a_right_or_double_click",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-navigator-walks-round-a-wall-where-the-client-makes-no-journeys",
        says: "On a client that plans walking routes but makes no journeys, the Navigator sample's Go \
               follows the client's route round what stands in the way, corner by corner.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAVIGATOR-GO-BY-PATH"),
        station: "dereth-testkit::cpu::plugins::navigator::scenario_the_navigator_walks_round_a_wall_where_the_client_makes_no_journeys",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-navigators-buttons-are-up-only-when-they-can-act",
        says: "The Navigator sample's Stop is up only while it is going somewhere and Clear only \
               while it has a destination; Dungeon Map is up only indoors, and outdoors says so \
               when the pointer rests on it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAVIGATOR-BUTTONS"),
        station: "dereth-testkit::cpu::plugins::navigator::scenario_the_navigators_buttons_are_up_only_when_they_can_act",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-navigators-destination-follows-the-selected-object-and-the-window-shows-where-the-character-is",
        says: "The Navigator sample's window shows where the character is, by its Name box; the \
               selected object made the destination is marked in the world, the marker following \
               the object as it moves, and no arrow is drawn.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAVIGATOR-FOLLOW"),
        station: "dereth-testkit::cpu::plugins::navigator::scenario_the_navigators_destination_follows_the_selected_object_and_the_window_shows_where_the_character_is",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-navigators-one-list-holds-saved-chat-and-map-places-under-its-filter-and-deletes-them",
        says: "The Navigator sample's one list, seven places tall, holds the places found, the \
               player's saved places, the coordinates seen in chat and the spots picked on the map, \
               its Filter showing one of those alone; a saved place, a line of chat and a spot on \
               the map carry a mark in the list's narrow last column, a click on which deletes it, \
               and a click elsewhere on the row picks it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-NAVIGATOR-ONE-LIST"),
        station: "dereth-testkit::cpu::plugins::navigator::scenario_the_navigators_one_list_holds_saved_chat_and_map_places_under_its_filter_and_deletes_them",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-quest-tracker-abandons-a-contract-only-on-a-second-press",
        says: "The Quest Tracker sample abandons the chosen contract only when Abandon is pressed \
               twice: the first press asks again and sends nothing, the second sends the abandon, \
               and the contract leaves the list once the server takes it away.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SAMPLE-QUEST-TRACKER-ABANDON"),
        station: "dereth-testkit::cpu::plugins::quests::scenario_the_quest_tracker_abandons_a_contract_only_on_a_second_press",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-quest-tracker-lists-the-ready-contracts-first-and-counts-down-the-rest",
        says: "The Quest Tracker sample lists the character's contracts ready first, then those \
               waiting by when each is ready with a countdown on the game's clock, then those under \
               way at their step, then those done; one comes ready when its time is up; its filter \
               keeps the names holding its words, it sorts by name on request, and a contract the \
               server sends again is shown as sent; its Character tab names the character's \
               society, rank and enlightenment.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SAMPLE-QUEST-TRACKER-ORDER"),
        station: "dereth-testkit::cpu::plugins::quests::scenario_the_quest_tracker_lists_the_ready_contracts_first_and_counts_down_the_rest",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-quest-tracker-shows-the-other-characters-timers-as-last-seen",
        says: "The Quest Tracker sample keeps each character's contracts for the world as last seen, \
               and another character's window lists those ready or waiting, the ready ones first, \
               with countdowns on the game's clock.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SAMPLE-QUEST-TRACKER-OTHERS"),
        station: "dereth-testkit::cpu::plugins::quests::scenario_the_quest_tracker_shows_the_other_characters_timers_as_last_seen",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-quest-trackers-server-tab-lists-the-servers-quests-ready-first-and-its-flags-apart",
        says: "The Quest Tracker sample's Server tab asks for the server's quest list on Refresh and \
               lists its timed quests ready first, then by when each is ready, then those done for \
               good, solves out of the most there may be, its one-time flags apart; the answer stays \
               out of the chat, and a server that does not share its list is said so in one line.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SAMPLE-QUEST-TRACKER-SERVER"),
        station: "dereth-testkit::cpu::plugins::quests::scenario_the_quest_trackers_server_tab_lists_the_servers_quests_ready_first_and_its_flags_apart",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-suit-builder-finds-the-best-suit-across-characters-with-its-locks",
        says: "The Inventory sample's suit builder finds, from every character's logged gear, the \
               best suit for the character playing by the spells and set asked for, leaving out \
               what it may not use and keeping the pieces locked, and puts on the pieces the \
               character holds.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-INVENTORY-SUITS"),
        station: "dereth-testkit::cpu::plugins::inventory::scenario_the_suit_builder_finds_the_best_suit_across_characters_with_its_locks",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-answers-the-craft-dialog-yes-at-its-chance-and-no-below",
        says: "With the game's craft dialog on, the Tank answers the server's question about its own \
               combine Yes at CraftMinChance or better and No below, leaves a combine it said No \
               to, and with no ammunition goes on to the next heads.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-CRAFT-DIALOG"),
        station: "dereth-testkit::cpu::plugins::tank_crafting::scenario_the_tank_answers_the_craft_dialog_yes_at_its_chance_and_no_below",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-answers-vtanks-information-and-log-commands",
        says: "The Tank answers VTank's information commands: the selected item against the loot \
               profile and its properties, the selected monster against the monster list, a spell \
               against the casting thresholds, that it summons no pets, the monster variables, \
               the game's tables written to its data folder; and its log's types switch off and \
               on.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-INFO-COMMANDS"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_answers_vtanks_information_and_log_commands",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-answers-vtanks-meta-and-profile-commands",
        says: "The Tank answers VTank's meta and profile commands: the meta's state set, a death \
               faked, an expression run and its variables listed, a line echoed, options read \
               back (one it has not got kept for the run), another meta loaded in place of the \
               running one and saved, the loot profile switched and saved, and settings saved as \
               a profile and as one of the character's own that reads back.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-META-COMMANDS"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_answers_vtanks_meta_and_profile_commands",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-answers-vtanks-route-and-jump-commands",
        says: "The Tank answers VTank's route and jump commands as a meta or the player types \
               them: a point and a jump waypoint added, the route saved as a VTank route and run \
               reversed (its points in the order made), a jump made with its heading, walk key, \
               charge and sidestep.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-VT-COMMANDS"),
        station: "dereth-testkit::cpu::plugins::scenario_the_tank_answers_vtanks_route_and_jump_commands",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-asks-its-buffbot-for-buffs-when-they-run-low-and-waits-for-them",
        says: "With no buffs from its buffbot yet, or one of them under BuffbotMinutes or gone, the \
               Tank sample's running macro goes to the buffbot (a journey when it is far), tells it \
               the request, waits while it is told its place in line, keeps the buffs that land until \
               the buffbot says Done, and goes back to where it left.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-BUFFBOT"),
        station: "dereth-testkit::cpu::plugins::tank_buffbot::scenario_the_tank_asks_its_buffbot_for_buffs_when_they_run_low_and_waits_for_them",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-buffs-at-the-level-its-skill-reaches-and-climbs-as-it-rises",
        says: "The Tank casts each buff at the highest level its buffed skill casts reliably (the \
               spell's difficulty and SpellDiffExcessThreshold-Buff more), climbs to a higher \
               level once the skill reaches it, and where its mana allows refills it with Stamina \
               to Mana before a buff would leave too little to cast that.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-PYRAMID"),
        station: "dereth-testkit::cpu::plugins::scenario_the_tank_buffs_at_the_level_its_skill_reaches_and_climbs_as_it_rises",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-builds-its-window-for-a-pack-of-a-thousand-items-within-its-budget",
        says: "The Tank sample builds its window again for a character carrying a thousand items, \
               as each setting changes, with a quarter of each entry's time budget to spare; what \
               its lists show of the pack (how many of each consumable and item to buy it holds \
               and what each is, the weapons and shields a monster row may take, the auras of what \
               it carries) fills in over the next few frames.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-LARGE-PACK-WINDOW"),
        station: "dereth-testkit::cpu::plugins::tank_windows::scenario_the_tank_builds_its_window_for_a_pack_of_a_thousand_items_within_its_budget",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-casts-a-buff-again-until-its-effect-shows",
        says: "The Tank's buff step is done only once the buff's effect shows on its target: a \
               fizzle or a cast that ends with nothing to show casts the same spell again as soon \
               as it can be cast, never the next buff; a refusal casting again cannot mend skips \
               it, said once.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-STRICT-BUFFS"),
        station: "dereth-testkit::cpu::plugins::scenario_the_tank_casts_a_buff_again_until_its_effect_shows",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-casts-random-protections-on-players-nearby",
        says: "With VTank's RandomHelperBuffs on and nothing to fight, the Tank casts a \
               protection it knows on a player nearby every RandomHelperIntervalSeconds, but never \
               on a player of another world, whom no spell reaches; with it off, none.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-HELPER-BUFFS"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_casts_random_protections_on_players_nearby",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-casts-the-protections-and-banes-its-buff-profiles-name-and-uses-buff-items",
        says: "VTank's buff profiles choose the protections and banes the Tank casts (Custom letters SF: \
               blade and fire only; banes B: the bludgeon bane only), a buff added to the \
               default set is cast, and a buff item the Consumables name is used for a buff \
               the character does not cast itself.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-BUFF-PROFILES"),
        station: "dereth-testkit::cpu::plugins::tank_items::scenario_the_tank_casts_the_protections_and_banes_its_buff_profiles_name_and_uses_buff_items",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-casts-void-curses-and-damage-over-time-and-drains-and-harms",
        says: "The Tank casts a row's void curses and damage over time: a curse again \
               DebuffPrecastSeconds before it runs out, damage over time only once it has run \
               its course; a row set to Drain Auto drains the monster's health, or its mana when \
               the character's is under its top-off mark; one set to Harm casts the harm spell.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-VOID"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_casts_void_curses_and_damage_over_time_and_drains_and_harms",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-chooses-its-next-target-itself-when-a-fallen-monsters-body-goes-mid-swing",
        says: "A swing the Tank sent at a monster that has just fallen, still charging when its \
               body goes and the client selects the next monster, is dropped, not sent at that \
               one; the Tank chooses its next target by its own rules and walks within the \
               attack distance of it before swinging, so no charge goes across the room \
               (\"You charged too far!\").",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-RETARGET"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_chooses_its_next_target_itself_when_a_fallen_monsters_body_goes_mid_swing",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-confirms-an-item-buff-by-the-items-appraisal",
        says: "The Tank's buff on an item it wears or wields is done only once the item's \
               appraisal lists the buff's enchantment: a fizzle casts it again at once, a cast \
               that ends with nothing in the appraisal casts it again, and once it shows the \
               next item's buff is cast; where the weapon buffs are auras, the one for the \
               character's caster or weapon is cast on the character and confirmed there.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-ITEM-BUFFS"),
        station: "dereth-testkit::cpu::plugins::scenario_the_tank_confirms_an_item_buff_by_the_items_appraisal",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-crafts-from-heads-and-shafts-that-come-into-the-pack-after-it-starts",
        says: "With CraftAmmo and a launcher in hand, heads or shafts that come into the pack after \
               the Tank starts are used as those it started with: with nothing about to fight, it \
               makes the ammunition they make without waiting for its next shot.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-CRAFT-ARRIVALS"),
        station: "dereth-testkit::cpu::plugins::tank_crafting::scenario_the_tank_crafts_from_heads_and_shafts_that_come_into_the_pack_after_it_starts",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-crafts-nothing-without-the-skill-and-says-why",
        says: "The Tank makes nothing with the combine's skill untrained, and its log says so.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-CRAFT-REFUSED"),
        station: "dereth-testkit::cpu::plugins::tank_crafting::scenario_the_tank_crafts_nothing_without_the_skill_and_says_why",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-crafts-the-best-ammo-its-heads-and-shafts-make-and-readies-it",
        says: "With CraftAmmo and no ammunition for the launcher in hand, the Tank uses the best bundle of \
               heads its launcher's shafts take (ranked by their names; special ammunition only by \
               UseSpecialAmmo) on those shafts, never another launcher's, and readies what it makes.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-CRAFT-AMMO"),
        station: "dereth-testkit::cpu::plugins::tank_crafting::scenario_the_tank_crafts_the_best_ammo_its_heads_and_shafts_make_and_readies_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-debuffs-each-monster-first-with-its-extra-vuln-and-recasts-before-they-end",
        says: "With VTank's DebuffEachFirst at Priority the Tank debuffs every monster of its \
               target's priority in reach before its first attack spell; a monster row's extra \
               vulnerability is cast with its debuffs; and a debuff is cast again \
               DebuffPrecastSeconds before its spell's duration ends.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-DEBUFF-FIRST"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_debuffs_each_monster_first_with_its_extra_vuln_and_recasts_before_they_end",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-debuffs-with-a-wand-before-melee-and-holds-a-shield-beside-its-sword",
        says: "With VTank's SwitchWandsToDebuff the Tank takes up a wand to debuff a monster its \
               row fights with a sword, then the sword again, and the row's offhand shield \
               beside it; without the setting the sword fights at once.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-HYBRID"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_debuffs_with_a_wand_before_melee_and_holds_a_shield_beside_its_sword",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-dispels-a-heavy-vulnerability-with-an-item-or-its-spell",
        says: "With a vulnerability of level 7 on the character, VTank's UseDispelItems has the \
               Tank use a Gem of Stillness and its CastDispelSelf cast Eradicate Life Magic \
               Self; a level 6 vulnerability is left.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-DISPEL"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_dispels_a_heavy_vulnerability_with_an_item_or_its_spell",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-drinks-a-stamina-potion-before-resting",
        says: "A potion (an elixir, a draught, a tincture: of the misc class, its vital told by \
               its appraisal's boost) the Consumables name, or whose name names a vital, is drunk \
               for that vital as a food is, before the Tank rests for it; a potion the \
               Consumables leave out is not.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-POTIONS"),
        station: "dereth-testkit::cpu::plugins::tank_items::scenario_the_tank_drinks_a_stamina_potion_its_consumables_name_before_resting",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-equips-and-fights-in-the-selected-combat-style",
        says: "Tank can fight one-handed, dual wield or use a two-handed weapon, match arrows, bolts and darts to launchers, and choose war, life or void attacks.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Public("AC-EVID-PLUGINS-TANK-STYLES"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_equips_and_fights_in_the_selected_combat_style",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-exports-character-status-only-when-enabled",
        says: "Tank exports a local character status snapshot once a second only when the player turns on monitoring.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Public("AC-EVID-PLUGINS-TANK-MONITOR"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_exports_character_status_only_when_enabled",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-favors-melee-threats-and-wounded-monsters",
        says: "Tank can favor melee threats and wounded monsters across a crowded scan, avoid charging over a drop, keep a caster equipped and switch to melee when ammunition runs out.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Public("AC-EVID-PLUGINS-TANK-THREATS"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_favors_melee_threats_and_wounded_monsters",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-fights-a-monster-in-sight-before-one-behind-a-wall",
        says: "Of two monsters of one priority, the nearer behind a wall that a bolt would hit, \
               the Tank fights the one in a straight line of sight first, as VTank's wall \
               detection chooses another target.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-WALLS"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_fights_a_monster_in_sight_before_one_behind_a_wall",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-fights-by-its-monster-list-with-debuffs-and-spells",
        says: "The Tank sample leaves alone a monster its list says to, fights the one of highest \
               priority first, and with a caster held casts the debuffs the list asks for on it \
               before its attack spell.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-MONSTERS"),
        station: "dereth-testkit::cpu::plugins::scenario_the_tank_fights_by_its_monster_list_with_debuffs_and_spells",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-fights-loots-its-kill-and-walks-its-route",
        says: "The Tank sample, started in a world that allows it, closes on a monster in range and \
               attacks it, counts the kill when its corpse appears, opens the corpse and keeps what \
               its loot profile keeps, then walks its route.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SAMPLE-TANK"),
        station: "dereth-testkit::cpu::plugins::scenario_the_tank_fights_loots_its_kill_and_walks_its_route",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-follows-by-the-clients-follow-turning-as-it-runs",
        says: "Following its leader, the Tank uses the client's own follow: it turns as it runs and \
               keeps the leader's pace, never stopping to turn on the spot when the leader is off to the \
               side. A monster that comes near breaks the follow off for the fight, the follow is taken \
               up again after it, and stopping the macro lets go of the run lock.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-FOLLOW-CLIENT"),
        station: "dereth-testkit::cpu::plugins::tank_fellows::scenario_the_tank_follows_turning_as_it_runs_and_breaks_off_to_fight",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-follows-its-leader-straight-or-around-corners-by-a-follow-route",
        says: "VTank's follow route in the Tank follows the character it names, from a route file, \
               from the selection (VTank's FC, /tank follow) or embedded in a meta: held within \
               NavCloseStopRange of it, straight at it, or with FollowAroundCorners along the \
               places it passed, round a wall a straight walk stops at; saved, it is VTank's follow \
               route file. A player of another world it never follows, nor asks to join.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-FOLLOW"),
        station: "dereth-testkit::cpu::plugins::tank_fellows::scenario_the_tank_follows_its_leader_straight_or_around_corners_by_a_follow_route",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-force-buffs-every-buff-once-held-by-a-pause-and-ended-by-a-cancel",
        says: "VTank's Force Buff in the Tank casts every buff again at once, each once; a pause \
               holds the sequence and the resumed run carries it on without casting again what it \
               cast; a cancel ends it; with the macro stopped, a run for the buffs alone casts \
               them and stops.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-FORCE-BUFF"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_force_buffs_every_buff_once_held_by_a_pause_and_ended_by_a_cancel",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-gives-up-on-a-buffbot-that-is-absent-or-silent-and-carries-on",
        says: "The Tank sample asks a buffbot that does not answer three times, half a minute apart, \
               and waits a minute for one not where it was; then it goes back and carries on, asking \
               again only after BuffbotRetryMinutes.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-BUFFBOT-ABSENT"),
        station: "dereth-testkit::cpu::plugins::tank_buffbot::scenario_the_tank_gives_up_on_a_buffbot_that_is_absent_or_silent_and_carries_on",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-goes-back-to-its-corpse-after-a-death-and-takes-everything-again",
        says: "After a death the Tank sample travels back toward where the character fell, walks the \
               last of the way in the corpse's landblock stopping to fight what comes near, opens the \
               corpse of its own name and takes back everything in it, then carries on; a death the \
               game says left nothing is not gone back for, and three deaths in a row on the way back \
               give the recovery up.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-CORPSE"),
        station: "dereth-testkit::cpu::plugins::tank_buffbot::scenario_the_tank_goes_back_to_its_corpse_after_a_death_and_takes_everything_again",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-goes-somewhere-by-a-journey-with-the-macro-stopped",
        says: "The Tank's go (its own command, and the Run page's Go beside Hunt) stops the macro \
               running and travels to the place by the client's journey, through portals, by \
               recalls or by a token handed back, saying when it arrives; it does not hunt \
               there.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-GO"),
        station: "dereth-testkit::cpu::plugins::tank_quests::scenario_the_tank_goes_somewhere_by_a_journey_with_the_macro_stopped",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-goes-to-its-vendor-when-its-pack-is-full-or-a-meta-says-so",
        says: "With OnFullPack vendor a full pack sends the running Tank to its vendor and back, and it \
               hunts on; a pack still full after the vendor stops it; a meta's chat action \
               typing /tank vendor sends it too.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-VENDOR-TRIGGERS"),
        station: "dereth-testkit::cpu::plugins::tank_items::scenario_the_tank_goes_to_its_vendor_when_its_pack_is_full_or_a_meta_says_so",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-hands-an-item-over-picks-one-up-and-uses-one-on-something-before-its-route-goes-on",
        says: "The Tank's quest steps, its own (VTank gives and uses items only through its meta \
               expressions): typed by a route's chat waypoint, a meta's chat action or the \
               player, it walks to the nearest person of the name given and hands them the \
               item from the pack, giving again a while later while it stays there; walks \
               to the nearest item of the name lying on the ground and picks it up; uses an \
               item from the pack on the nearest object of the name, or on an item it \
               holds. A route waits for each before it goes on. The Route page makes each \
               as a waypoint from the item named and the selection, or does it at once.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-QUEST-STEPS"),
        station: "dereth-testkit::cpu::plugins::tank_quests::scenario_the_tank_hands_an_item_over_picks_one_up_and_uses_one_on_something_before_its_route_goes_on",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-heals-restams-and-gives-mana-to-fellows-within-reach-and-heals-with-a-healers-heart",
        says: "With VTank's DoHelp the Tank heals, gives stamina and gives mana to a fellow under \
               the helper marks (Recharge-Helper-HitP, -Stam, -Mana) and within the helper \
               distances, by Heal Other, Revitalize Other and Mana Boost Other, and leaves a fellow \
               beyond them; with UseHealersHeart a Healer's Heart in hand is used on the fellow, \
               its own heal cast, the heart kept in hand.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-HELP"),
        station: "dereth-testkit::cpu::plugins::tank_fellows::scenario_the_tank_heals_restams_and_gives_mana_to_fellows_within_reach_and_heals_with_a_healers_heart",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-hunts-at-a-dungeon-or-place-named-as-the-navigator-names-it",
        says: "`/tank hunt <name>` (and Go, and the Run page's Hunt) takes the name of a dungeon, a \
               place a portal sends to, a town or a landmark, as the Navigator lists them, without \
               case: a dungeon of the name over a place outdoors of the same name; two of the kind \
               taken, or none, are said with the places they could be, and nothing is hunted.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-HUNT-NAMED"),
        station: "dereth-testkit::cpu::plugins::tank_quests::scenario_the_tank_hunts_at_a_dungeon_named_as_the_navigator_names_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-is-driven-by-a-vtank-meta",
        says: "The Tank sample runs a VTank meta on top of itself: the meta's options switch the \
               macro's parts (combat off, it fights nothing), the VTank commands it types load a \
               route the macro walks, and its states move on as VTank's do.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-METAS"),
        station: "dereth-testkit::cpu::plugins::scenario_the_tank_is_driven_by_a_vtank_meta",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-keeps-a-keep-up-to-rules-items-until-the-pack-holds-its-count",
        says: "A loot profile's keep-up-to rule has the Tank take the rule's items from a corpse \
               until the pack holds the rule's count, counting what it held before, and leave the \
               rest.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-KEEP-UP-TO"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_keeps_a_keep_up_to_rules_items_until_the_pack_holds_its_count",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-keeps-its-buffs-up",
        says: "The Tank sample, with nothing to fight, takes up its caster and enters magic stance, \
               and casts on itself each attribute and protection buff it knows (the best level), \
               once, each only after the one before it shows.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-BUFFS"),
        station: "dereth-testkit::cpu::plugins::scenario_the_tank_keeps_its_buffs_up",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-leaves-a-failed-combine-and-tries-the-next-when-it-has-no-ammo",
        says: "A combine of heads and shafts that made nothing (both bundles gone) is not tried again \
               that run; with no ammunition at all the Tank tries the next heads it holds.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-CRAFT-FAILED"),
        station: "dereth-testkit::cpu::plugins::tank_crafting::scenario_the_tank_leaves_a_failed_combine_and_tries_the_next_when_it_has_no_ammo",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-leaves-a-ghost-monster-alone-for-good",
        says: "The Tank leaves alone for good a ghost (a monster the client shows that the server \
               does not have): one whose health does not change in GhostDeleteHPTrackerSeconds of \
               fighting it with the health tracker on, one whose casts never begin \
               GhostMonsterSpellAttemptCount times running, and one the player marks with VTank's \
               /vt deletemonster.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-GHOSTS"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_leaves_a_ghost_monster_alone_for_good",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-leaves-out-excluded-buffs-scarabs-and-items-and-rebuffs-together",
        says: "The Tank never casts a buff the player excluded, nor a spell of an excluded \
               scarab's level (a lower level of the buff instead), nor buffs an item listed as \
               never buffed; and after a buff it recasts the others BuffCastRecast_Seconds \
               earlier for BuffCastRecastReset_Seconds, those cast meanwhile excepted.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-EXCLUSIONS"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_leaves_out_excluded_buffs_scarabs_and_items_and_rebuffs_together",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-loads-a-meta-of-hundreds-of-rules-and-shows-it-within-its-budget",
        says: "The Tank sample loads a VTank meta of hundreds of rules and lists every rule on its \
               Meta page, refreshed as the meta moves on, with no entry past its time budget.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-LARGE-META"),
        station: "dereth-testkit::cpu::plugins::tank_windows::scenario_the_tank_loads_a_meta_of_hundreds_of_rules_and_shows_it_within_its_budget",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-looks-through-its-pack-once-for-its-whole-buy-list",
        says: "The Tank sample looks through the pack once to list its buy list on /tank buy, and \
               once on each side of a buy at a vendor, however many rows the list has and however \
               full the pack, listing and buying up to the same counts as before.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-BUY-LIST-ONE-LOOK"),
        station: "dereth-testkit::cpu::plugins::tank_items::scenario_the_tank_looks_through_its_pack_once_for_its_whole_buy_list",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-loots-fellows-and-others-corpses-and-only-rare-ones-when-told",
        says: "By a corpse's appraisal (\"Killed by ...\"), VTank's LootFellowCorpses has the Tank loot a \
               fellow's kill and not a stranger's, LootAllCorpses a stranger's too, and \
               LootOnlyRareCorpses only a corpse that generated a rare.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-OTHERS-CORPSES"),
        station: "dereth-testkit::cpu::plugins::tank_items::scenario_the_tank_loots_fellows_and_others_corpses_and_only_rare_ones_when_told",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-makes-a-healing-kit-in-two-combines-when-its-consumables-want-one",
        says: "With AutoCraftItems, a Plentiful Healing Kit in the Consumables and none carried, the \
               Tank puts Treated Hyssop on Treated Mandrake, then the herbs on Soft Bandages, and \
               stops once the kit is made.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-CRAFT-KITS"),
        station: "dereth-testkit::cpu::plugins::tank_crafting::scenario_the_tank_makes_a_healing_kit_in_two_combines_when_its_consumables_want_one",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-makes-a-route-in-the-game-and-walks-it-jumping-and-through-its-portal",
        says: "The Tank makes a route in the game as VTank's Route tab makes one (a point where \
               the character stands, a jump with its heading, walk key and charge, the selected \
               portal), saves it as a VTank route file that reads back, and walks it: at the jump \
               waypoint it jumps, at the portal waypoint it uses the portal and goes on once \
               through.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-ROUTES"),
        station: "dereth-testkit::cpu::plugins::scenario_the_tank_makes_a_route_in_the_game_and_walks_it_jumping_and_through_its_portal",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-makes-each-tier-from-its-least-buffed-skill-when-no-chance-is-told",
        says: "With the craft dialog off and no answer from the world, the Tank makes each tier of \
               ammunition only from its least buffed Fletching (where retail's recipe difficulty, or \
               public data's, puts a 90% chance; or the player's own in CraftSkills), leaves a tier with none and says how to set it, and \
               changes no setting of the player's.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-CRAFT-THRESHOLDS"),
        station: "dereth-testkit::cpu::plugins::tank_crafting::scenario_the_tank_makes_each_tier_from_its_least_buffed_skill_when_no_chance_is_told",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-maps-a-patrol-of-connected-dungeon-rooms",
        says: "Tank maps a circular patrol through two-way room connections, skips outside exits, retries pending reads and replans around blocked passages. Navigator can show its next waypoints.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Public("AC-EVID-PLUGINS-TANK-PATROL"),
        station: "dereth-testkit::dat::plugins::scenario_the_tank_maps_a_patrol_of_connected_dungeon_rooms",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.samples.the-tank-names-ammunition-as-retail-does-and-keeps-wrapped-heads-off-plain-shafts",
        says: "The Tank finds the heads for ammunition named as retail names it (Broad heads make \
               Broadhead ammunition, and some heads on quarrelshafts make a Bolt), and never uses \
               wrapped heads on a plain bundle of shafts, which is no recipe.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-CRAFT-NAMES"),
        station: "dereth-testkit::cpu::plugins::tank_crafting::scenario_the_tank_names_ammunition_as_retail_does_and_keeps_wrapped_heads_off_plain_shafts",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-opens-a-closed-door-across-its-route-before-walking-it",
        says: "Before the Tank sample walks a leg of its route, a closed door standing across it is \
               used and waited for until it stands open; the leg is then walked with no stuck \
               recovery.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-DOOR-OPENED"),
        station: "dereth-testkit::cpu::plugins::windows::scenario_the_tank_opens_a_closed_door_across_its_route_before_walking_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-pauses-a-domain-it-may-not-automate-and-says-why-once",
        says: "The Tank sample pauses an automation domain the world does not allow without a \
               gesture once the player's own start no longer covers it, says once why, and resumes \
               when allowed, with no error repeating.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-DOMAINS"),
        station: "dereth-testkit::cpu::plugins::scenario_the_tank_pauses_a_domain_it_may_not_automate_and_says_why_once",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-pauses-and-resumes-its-run-where-it-was",
        says: "The Tank's pause (VTank's Run Macro switch) stops it doing anything, the plugin \
               bar showing it paused, and starting it again resumes the same run, its tally kept, \
               rather than a new one.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-PAUSE"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_pauses_and_resumes_its_run_where_it_was",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-picks-a-locked-doors-lock-when-its-skill-beats-it",
        says: "A locked door across the Tank's route is looked at and its lock picked with a \
               lockpick when the character's lockpicking and the pick's bonus beat the lock by \
               DoorLockpickDiffExcessThreshold (VTank's lockpicks for doors), then opened and \
               walked through; a lock beyond the character is left, said.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-LOCKPICK"),
        station: "dereth-testkit::cpu::plugins::tank_fellows::scenario_the_tank_picks_a_locked_doors_lock_when_its_skill_beats_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-picks-its-target-by-turning-or-range-and-the-players-selection",
        says: "Of monsters of one priority the Tank fights first, by VTank's TargetSelectMethod, \
               the nearest, the one it turns least to face, or by turning near by; and with \
               TargetLock, the monster the player selects.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-TARGETING"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_picks_its_target_by_turning_or_range_and_the_players_selection",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-readies-the-ammo-it-carries-in-a-fight-rather-than-crafting-better",
        says: "With a monster at hand, the Tank readies the ammunition it carries at once and makes \
               none, though the pack holds the heads and shafts for better.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-CRAFT-IN-A-FIGHT"),
        station: "dereth-testkit::cpu::plugins::tank_crafting::scenario_the_tank_readies_the_ammo_it_carries_in_a_fight_rather_than_crafting_better",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-reads-and-writes-a-vtank-profiles-items-consumables-and-buffs",
        says: "The Tank sample reads and writes a VTank settings profile's other tables as its players' published \
               profiles hold them: kits, stones and buff items as consumables, buffs added and left out by \
               their families' first spells, combat items by their ids with their item buffs or none, and a \
               monster row's rings, streaks, void curses and weapon.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-PROFILE-TABLES"),
        station: "dereth-testkit::cpu::plugins::tank_windows::scenario_the_tank_reads_and_writes_a_vtank_profiles_items_consumables_and_buffs",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-reads-and-writes-vtank-settings-profiles",
        says: "The Tank sample reads a VTank settings profile from its data folder into its settings \
               and monster list, a row's damage type at VTank's default and any unpublished one read \
               as auto, names the settings it does not have, takes its route from the data folder, \
               and saves its own as a profile that reads back the same.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-PROFILES"),
        station: "dereth-testkit::cpu::plugins::scenario_the_tank_reads_and_writes_vtank_settings_profiles",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-reads-its-consumables-once-a-look-for-dispel-items-potions-grenades-and-lockpicks",
        says: "The Tank sample reads its Consumables setting once each time it looks through the \
               pack for a dispel item, a potion, a grenade or a lockpick, as often with hundreds \
               more items in the pack as without them, and still uses the one the setting allows.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-CONSUMABLES-ONCE-ENGINE"),
        station: "dereth-testkit::cpu::plugins::tank_items::scenario_the_tank_reads_its_consumables_once_a_look_for_dispel_items_potions_grenades_and_lockpicks",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-reads-its-consumables-once-a-look-however-full-its-pack",
        says: "The Tank sample reads its Consumables setting once each time it looks through the \
               pack for a buff item, however many items the pack holds, and still finds the \
               buff item the setting names; a look begun with little of its entry's time budget \
               left waits for the next frame rather than run past it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-CONSUMABLES-ONCE"),
        station: "dereth-testkit::cpu::plugins::tank_items::scenario_the_tank_reads_its_consumables_once_a_look_however_full_its_pack",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-reads-the-unknown-scrolls-it-can-learn",
        says: "With VTank's ReadUnknownScrolls the Tank takes and reads, once a corpse is looted, \
               a scroll the loot profile does not keep of a spell the character does not know and \
               can learn, and leaves one it knows; switched off, it reads none.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-SCROLLS"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_reads_the_unknown_scrolls_it_can_learn",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-recharges-by-vtanks-lists-and-refills-worn-mana",
        says: "The Tank sample gets health, stamina and mana back by VTank's lists for the vital \
               and the stance (kits, foods and potions by the vital their spell restores, the \
               restoring spells), and refills a worn item under the refill mark from a charged \
               mana stone used on the character.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-RECHARGE"),
        station: "dereth-testkit::cpu::plugins::scenario_the_tank_recharges_by_vtanks_lists_and_refills_worn_mana",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-recharges-with-its-wands-own-spell-keeping-the-wand-in-hand",
        says: "VTank's wand recharge spells in the Tank: a caster in hand whose own spell restores \
               what is low (the Casting Stein's Stamina to Mana) is used on the character before \
               its own spell, the caster kept in hand.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-WAND-SPELL"),
        station: "dereth-testkit::cpu::plugins::tank_fellows::scenario_the_tank_recharges_with_its_wands_own_spell_keeping_the_wand_in_hand",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-records-a-route-while-the-character-walks",
        says: "The Tank sample, recording while the character walks, adds a point to its route each \
               time the character has gone the distance its window sets from the last point it \
               added, and stops when switched off.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-ROUTE-RECORD"),
        station: "dereth-testkit::cpu::plugins::windows::scenario_the_tank_records_a_route_while_the_character_walks",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-recruits-on-xp-tells-and-answers-vtanks-fellowship-commands",
        says: "With VTank's AutoFellowManagement the Tank, leading a fellowship, recruits a player \
               who tells it xp and stands near, with VTank's own lines; tells one too far so and \
               recruits it on its second chance once near; tells a player of another world it \
               recruits only players of its own world; answers help with the commands; and \
               answers nothing with the option off.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-FELLOW-MANAGER"),
        station: "dereth-testkit::cpu::plugins::tank_fellows::scenario_the_tank_recruits_on_xp_tells_and_answers_vtanks_fellowship_commands",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-renews-its-buffbots-buffs-on-a-vendor-trip-when-they-would-run-low-before-the-next",
        says: "On a vendor trip, buffs from its buffbot with under twice BuffbotMinutes left are \
               renewed while the character is in town: the Tank sample goes on from the vendor to the \
               buffbot, and from there back to where the vendor trip set out; with longer left, the \
               vendor trip goes back as it is; and a buffbot trip under way when the vendor trip \
               comes up goes on from the vendor.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-BUFFBOT-VENDOR"),
        station: "dereth-testkit::cpu::plugins::tank_buffbot::scenario_the_tank_renews_its_buffbots_buffs_on_a_vendor_trip_when_they_would_run_low_before_the_next",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-rings-a-crowd-and-casts-streaks-and-arcs-as-its-rows-and-settings-say",
        says: "A monster row marked for rings has the Tank cast its ring once MinimumRingTargets \
               monsters are within RingDistance and a bolt with fewer, and one marked for rings \
               that does not attack rings with one monster near; a row marked for streaks casts \
               the streak; with UseArcs the arc is cast at monsters ArcRange away or more and \
               the bolt nearer.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-RINGS"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_rings_a_crowd_and_casts_streaks_and_arcs_as_its_rows_and_settings_say",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-runs-a-reversed-route-backwards-and-stops-navigating-far-off-it",
        says: "A route the Tank runs reversed (VTank's reverse route) is run the other way round, \
               from the first point to the last; and further off its route than NavFarStopRange, \
               the Tank turns navigation off.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-REVERSE-FAR"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_runs_a_reversed_route_backwards_and_stops_navigating_far_off_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-runs-through-its-routes-plain-waypoints",
        says: "The Tank sample runs through its route's plain waypoints without letting the \
               forward key go between them, and never by the run lock: waypoints out of a \
               straight line of sight too, each walked along the client's route there.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-ROUTE-RUNS"),
        station: "dereth-testkit::cpu::plugins::routes::scenario_the_tank_runs_through_its_routes_plain_waypoints",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-salvages-what-its-profile-salvages-and-combines-bags-by-its-ranges",
        says: "What a loot profile's Salvage rule takes from a corpse the Tank salvages once the corpse is \
               done (an inscribed item kept), and with CombineSalvage it combines the bags \
               of one material whose workmanship falls in one of the profile's ranges, while \
               they fill no more than a bag.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-SALVAGE"),
        station: "dereth-testkit::cpu::plugins::tank_items::scenario_the_tank_salvages_what_its_profile_salvages_and_combines_bags_by_its_ranges",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-sells-its-loot-and-buys-its-buy-list-on-its-vendor-trip",
        says: "On /tank vendor the Tank walks to the vendor it was given, sells what the loot profile's \
               Sell rules match (never the weapon its settings name nor what a Keep rule \
               keeps), buys its buy list up to the counts with what the pack holds counted, \
               walks back, and says what it sold and bought and the pyreals before and after.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-VENDOR-TRIP"),
        station: "dereth-testkit::cpu::plugins::tank_items::scenario_the_tank_sells_its_loot_and_buys_its_buy_list_on_its_vendor_trip",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-sets-an-option-in-every-profile",
        says: "VTank's /vt opt setinall in the Tank sets the option now and in each settings \
               profile in its data folder, the rest of each profile kept.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-SETINALL"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_sets_an_option_in_every_profile",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-sets-settings-for-a-character-of-many-buffs-within-its-budget",
        says: "The Tank sample changes settings on its All settings page for a character who knows \
               many levels of every buff it keeps up, each change rebuilding its window, with a \
               quarter of each entry's time budget to spare.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-SETTING-BUDGET"),
        station: "dereth-testkit::cpu::plugins::tank_windows::scenario_the_tank_sets_settings_for_a_character_of_many_buffs_within_its_budget",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-side-steps-its-casts-looks-again-after-turning-and-backs-off-to-buff",
        says: "With DoJiggle the Tank side-steps after its casts; with the breakable turn, \
               having turned to a monster off to the side it fights a monster of higher priority \
               that came meanwhile instead; with fast-cast buffs it moves backward while it \
               buffs; with each off, it does none of these.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-JIGGLE-TURN-FASTCAST"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_side_steps_its_casts_looks_again_after_turning_and_backs_off_to_buff",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-stacks-partial-stacks-and-crams-its-main-pack-into-its-side-pack",
        says: "VTank's AutoStack has the Tank merge stacks toward the bottom-most of their kind, the one \
               partial stack left top-most; its AutoCram moves the main pack's items into a \
               side pack.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-STACK-CRAM"),
        station: "dereth-testkit::cpu::plugins::tank_items::scenario_the_tank_stacks_partial_stacks_and_crams_its_main_pack_into_its_side_pack",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-summons-a-pet-of-its-mastery-and-the-monsters-element-once-enough-gather",
        says: "With VTank's SummonPets the Tank uses a summoning device of the character's mastery \
               whose element the monster's row asks for (PetDmg) once PetMonsterDensity monsters \
               its rows summon for are in pet range and no pet of the character's is out; /vt \
               testpet says why none would be.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-SUMMON"),
        station: "dereth-testkit::cpu::plugins::tank_fellows::scenario_the_tank_summons_a_pet_of_its_mastery_and_the_monsters_element_once_enough_gather",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-swings-at-the-power-its-weapon-recklessness-and-attack-bar-say",
        says: "The Tank swings a weapon of a thrust and a slash on the side of the thrust mark that \
               strikes with the monster row's damage type (VTank's AutoAttackPower), keeps the \
               power within Recklessness's band with UseRecklessness and the skill trained, swings \
               at the power VTank's /vt setattackbar sets, and takes a step at a time toward the \
               monster's weapon at its /vt equipitemsfor.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-MELEE-POWER"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_swings_at_the_power_its_weapon_recklessness_and_attack_bar_say",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-takes-the-selected-item-for-a-slot",
        says: "The Tank sample's window takes the item selected in the game for its weapon, bow, \
               wand or ammunition slot at a click, and refuses an item that does not fit, saying \
               why.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-SLOTS"),
        station: "dereth-testkit::cpu::plugins::scenario_the_tank_takes_the_selected_item_for_a_slot",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-takes-the-worlds-recipe-answers-over-the-names-of-its-heads",
        says: "Where the world answers what the pack's items make, the Tank asks it about its heads \
               and shafts and makes the best combine at CraftMinChance or better, though the names \
               alone would have ranked another first.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-CRAFT-WORLD-RECIPES"),
        station: "dereth-testkit::cpu::plugins::tank_crafting::scenario_the_tank_takes_the_worlds_recipe_answers_over_the_names_of_its_heads",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-takes-up-a-route-set-again-mid-leg-from-its-nearest-waypoint",
        says: "A route set again while one of its legs is walked (a meta entering the state it is \
               in anew, which hands the Tank the same route; a death; a vendor trip's end) is \
               taken up from its nearest waypoint once the walk ends, with no error, and runs on \
               to its end.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-ROUTE-RESET"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_takes_up_a_route_set_again_mid_leg_from_its_nearest_waypoint",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-takes-up-the-weapon-for-a-monsters-damage-and-a-striking-one-on-a-vulned-monster",
        says: "For a row whose weapon is auto the Tank takes up, of the weapons its Weapons \
               setting names, the one striking with the row's damage type, a rending one first, \
               and on a monster it has made vulnerable a critical-strike one first, as VTank's \
               automatic weapon choice does.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-WEAPON-CHOICE"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_takes_up_the_weapon_for_a_monsters_damage_and_a_striking_one_on_a_vulned_monster",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-takes-what-sell-read-and-user-rules-match",
        says: "Every loot rule's action takes its item from the corpse: a Sell rule's, a Read rule's (read \
               once the corpse is done) and a User rule's; an item no rule matches is left.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-LOOT-ACTIONS"),
        station: "dereth-testkit::cpu::plugins::tank_items::scenario_the_tank_takes_what_sell_read_and_user_rules_match",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-tells-once-of-a-locked-door-across-its-route",
        says: "A locked door across the Tank sample's route does not open when used: the Tank says \
               once that it blocks the way and skips the waypoint after its stuck recovery, as \
               before; it uses no key or lockpick.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-DOOR-LOCKED"),
        station: "dereth-testkit::cpu::plugins::windows::scenario_the_tank_tells_once_of_a_locked_door_across_its_route",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-throws-grenades-at-a-crowd-casts-fists-ahead-and-picks-a-random-damage-type",
        says: "A fighter whose row is marked for rings throws a grenade its Consumables list \
               names at a crowd and swings with fewer about; a row set to fists has the Tank \
               face the monster and cast Tusker Fists ahead; a row set to random fights with a \
               damage type it has a spell of.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-GRENADES-FISTS"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_throws_grenades_at_a_crowd_casts_fists_ahead_and_picks_a_random_damage_type",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-times-an-item-buff-by-the-characters-age",
        says: "The Tank times an item buff by the character's age (seconds played), as VTank \
               does, against its spell's duration: it is recast once the character has played \
               that long less RebuffTimeRemainingSeconds, and not before.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-ITEM-BUFF-AGE"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_times_an_item_buff_by_the_characters_age",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-trades-by-a-vendors-own-profile-at-a-routes-vendor-waypoint",
        says: "At a route's vendor waypoint the Tank opens the vendor and trades by its own profile \
               (vendors/<name>.utl): its Sell rules sold, its Keep # rule bought up to the \
               count, its Keep rule bought once when the pack has none.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-VENDOR-PROFILE"),
        station: "dereth-testkit::cpu::plugins::tank_items::scenario_the_tank_trades_by_a_vendors_own_profile_at_a_routes_vendor_waypoint",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-travels-to-its-hunting-place-and-hunts-there",
        says: "The Tank sample sent to hunt somewhere far travels there by a journey, through a \
               portal when one is the way, and runs its loop where it arrives.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-TRAVEL"),
        station: "dereth-testkit::cpu::plugins::scenario_the_tank_travels_to_its_hunting_place_and_hunts_there",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-tries-a-corpse-that-will-not-open-again-then-leaves-it",
        says: "A kill's corpse that does not open is tried again by the Tank \
               CorpseOpenTimeoutSeconds later, and after BlacklistCorpseOpenAttemptCount tries \
               left alone for BlacklistCorpseOpenTimeoutSeconds.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-CORPSE-RETRY"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_tries_a_corpse_that_will_not_open_again_then_leaves_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-uses-an-npc-until-it-speaks-and-a-use-npc-waypoints-npc-once",
        says: "At VTank's NPC Talk waypoint the Tank uses the NPC again and again until it tells \
               the character something; at a Use Portal/NPC waypoint naming an NPC it uses it \
               once and goes on, waiting for no teleport.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-NPC-WAYPOINTS"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_uses_an_npc_until_it_speaks_and_a_use_npc_waypoints_npc_once",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-uses-kits-in-peace-and-keeps-recharging-after-switching",
        says: "With GoToPeaceModeToUseKits the Tank drops from its fighting stance to peace mode \
               before a healing kit; after it switches to magic stance for a restoring spell, the \
               recharge boost (RechargeBoostTimeSeconds, RechargeBoostAmount) has it recharge \
               again above its usual mark.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-RECHARGE-BOOST"),
        station: "dereth-testkit::cpu::plugins::tank_items::scenario_the_tank_uses_kits_in_peace_and_keeps_recharging_after_switching",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-waits-at-a-checkpoint-until-the-server-places-it-there",
        says: "At VTank's checkpoint waypoint the Tank waits, stepping forward now and then, \
               until the server's own word on the character's place (Movement_PositionEvent) puts \
               it there, then goes on.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-CHECKPOINT"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_waits_at_a_checkpoint_until_the_server_places_it_there",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-walks-a-route-leg-round-a-corner-along-the-clients-route",
        says: "A route leg whose waypoint is out of a straight line of sight (round the corner of \
               an L-shaped hallway) is walked along the client's own walking route from its \
               start, round the corner and through the doors on the way, and the waypoint is \
               reached never stuck; a leg in sight is walked straight, as VTank walks it, and \
               with the Tank's NavStraightLegs every leg is, into the corner's wall and stuck \
               there first. A monster behind a wall is walked to along the client's whole route \
               the same way, not a corner at a time.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-ROUTE-LEGS"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_walks_a_route_leg_round_a_corner_along_the_clients_route",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-walks-a-route-leg-round-a-retail-dungeon-corner",
        says: "On the retail data, in the Training Academy: a route leg from the room a new \
               character starts in to a waypoint round the corner of the passage out, out of a \
               straight line of sight, is walked along the client's own route, and the waypoint \
               is reached never stuck.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-ROUTE-LEGS-RETAIL"),
        station: "dereth-headless::dat::presentation::tank_corner::the_tank_walks_a_route_leg_round_an_academy_corner_along_the_clients_route",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.samples.the-tank-walks-on-toward-a-monster-it-cannot-see-until-it-does",
        says: "A monster within reach of a walk but out of a straight line of sight that the walk \
               itself does not go round (below the edge of a ramp, which cuts the line but not \
               the way) is walked on toward, as near as melee distance, until it is in sight, \
               then fought: the Tank does not stand at the attack distance waiting for a line of \
               sight, as it stood on the Training Academy's hive ramp.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-SIGHT-WALK"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_walks_on_toward_a_monster_hidden_below_a_ramps_edge_until_it_sees_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-walks-round-a-wall-to-a-monster-a-step-away-across-it-before-attacking",
        says: "A monster within melee distance but out of a straight line of sight (a step away \
               across a wall or a ledge) is walked to along the client's route before the Tank \
               attacks it, as one further off is: the server's charge would go the long way \
               round and give up (\"You charged too far!\"). Walked right up to it once and \
               still out of sight, it is attacked.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-MELEE-SIGHT"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_walks_round_a_wall_to_a_monster_a_step_away_across_it_before_attacking",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-walks-round-someone-in-the-way-of-its-charge-before-attacking",
        says: "With a person (a townsperson, a vendor, a player) standing across the straight \
               line to a monster beyond melee distance, the Tank walks round them along the \
               client's route before attacking: from there the attack would be a charge straight \
               at the monster, which their body stops short. Someone off the line does not hold \
               the attack up, nor does a player of another world on it, whom nothing runs into.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-CHARGE-BLOCKED"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_walks_round_someone_in_the_way_of_its_charge_before_attacking",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-walks-round-walls-and-through-doors-to-a-monster-and-leaves-one-no-route-reaches",
        says: "The Tank walks to a monster behind a wall along the client's walking route round \
               the wall's end, and to one behind a closed door in a wall's gap along the route \
               through the door, opening it on the way, and fights each; a monster walled in, \
               which no route reaches, it leaves alone, and fights one it can reach.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-APPROACH"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tank_walks_round_walls_and_through_doors_to_a_monster_and_leaves_one_no_route_reaches",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-walks-to-its-vendor-from-where-it-was-set-however-far-it-stands-from-there",
        says: "On the vendor trip, from where the player stood when the vendor was set, the Tank \
               sample walks to the vendor however far it stands from there (fifty meters off, across \
               a town square), and trades.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-VENDOR-STAND"),
        station: "dereth-testkit::cpu::plugins::tank_items::scenario_the_tank_walks_to_its_vendor_from_where_it_was_set_however_far_it_stands_from_there",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tank-walks-within-reach-of-what-it-uses-an-item-on",
        says: "Before it uses an item on something in the world (a key on a locked door), the \
               Tank walks to within a metre and a half of it, so the use is made where the \
               character stands, not after a walk of the server's own, which a closed door can \
               stop short.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-USE-REACH"),
        station: "dereth-testkit::cpu::plugins::tank_quests::scenario_the_tank_walks_within_reach_of_a_door_before_using_a_key_on_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tanks-academy-profile-reads-whole-for-every-starting-town",
        says: "The Tank ships a Training Academy profile: a VTank meta for each starting town's \
               Academy (Holtburg, Shoushi, Yaraq, Sanamar), its routes embedded, which runs \
               the Academy's quests in order by what the game says (the item come into the \
               pack, the person's tell, the portal passed) and leaves for the town by a \
               journey; each reads whole, with its loot profile keeping the quest's items.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-ACADEMY"),
        station: "dereth-testkit::cpu::plugins::tank_quests::scenario_the_tanks_academy_profile_reads_whole_for_every_starting_town",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tanks-buffs-page-lists-its-buffs-and-adds-or-leaves-out-one",
        says: "The Tank sample's Buffs page lists the buffs it keeps up with the spell each is cast with, adds one \
               by name as VTank's Buffs tab adds a skill not trained, and leaves one out or takes it back.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-BUFFS-PAGE"),
        station: "dereth-testkit::cpu::plugins::tank_windows::scenario_the_tanks_buffs_page_lists_its_buffs_and_adds_or_leaves_out_one",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tanks-controls-run-vtanks-commands",
        says: "The Tank sample's window runs from its controls what its VTank commands do: pause, \
               Force Buff and its cancel, the meta's state, an expression, the item and monster \
               tests, a setting set in every profile, a log type switched, and the route's \
               portal, NPC talk and vendor waypoints.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-WINDOW-COMMANDS"),
        station: "dereth-testkit::cpu::plugins::windows::scenario_the_tanks_controls_run_vtanks_commands",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tanks-hotkeys-run-and-pause-it-set-the-attack-height-loot-the-open-container-and-enter-meta-states",
        says: "The Tank sample's hotkeys, keys set in its window as VTank's are bound: one runs and pauses the \
               macro, one sets the attack height, one loots the open container by the loot profile, and a \
               meta state bound to a key is entered at it; a key a hotkey cannot take is not bound.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-HOTKEYS"),
        station: "dereth-testkit::cpu::plugins::tank_windows::scenario_the_tanks_hotkeys_run_and_pause_it_set_the_attack_height_loot_the_open_container_and_enter_meta_states",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tanks-items-page-keeps-combat-items-and-consumables-from-the-selection",
        says: "The Tank sample's Items page keeps VTank's Items and Consumables tabs: combat items and pets added \
               from the selection, buffed or not, a consumable added from the selection or by name with \
               its kind and count, and each removed; the monster list takes the selected monster and \
               offers the combat items as a row's weapon.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-ITEMS-PAGE"),
        station: "dereth-testkit::cpu::plugins::tank_windows::scenario_the_tanks_items_page_keeps_combat_items_and_consumables_from_the_selection",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tanks-journey-steps-down-a-ledge-only-a-drop-leads-on-from-when-no-higher-than-a-step-down",
        says: "Where only a drop off a ledge leads on (the client's journeys leave a drop to the \
               player), a journey of the Tank sample's steps down one no higher than the body steps \
               down without falling (1.5 m): it walks to the ledge's edge, steps off and makes the \
               journey again; a higher one it leaves, the journey failing.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-STEP-DOWN"),
        station: "dereth-testkit::cpu::plugins::tank_quests::scenario_the_tanks_journey_steps_down_a_ledge_only_a_drop_leads_on_from_when_no_higher_than_a_step_down",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tanks-litmus-profile-sets-up-travels-to-its-dungeon-and-goes-back-when-far",
        says: "The Tank sample's litmus profile (a VTank meta for Holtburg) reads whole, loads its \
               loot profile, sets the macro up and its vendor, travels by a journey through the \
               Holtburg Redoubt portal into the dungeon and walks its route there; put back in town \
               (a death that left nothing to recover), the macro travels to its hunting place again.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-LITMUS"),
        station: "dereth-testkit::cpu::plugins::tank_quests::scenario_the_tanks_litmus_profile_sets_up_travels_to_its_dungeon_and_goes_back_when_far",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tanks-meta-page-edits-a-metas-rules-and-the-running-meta-follows",
        says: "The Tank sample's Meta page edits the meta's rules as VTank's Meta tab does: a rule chosen is \
               changed, added (an All of conditions edited a part at a time, a route file embedded), moved \
               or removed, the running meta following at once with the rules that ran in its state still \
               run, and the meta saved as a VTank meta; a new meta is made.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-META-EDITOR"),
        station: "dereth-testkit::cpu::plugins::tank_windows::scenario_the_tanks_meta_page_edits_a_metas_rules_and_the_running_meta_follows",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tanks-monster-expressions-read-species-health-shield-and-settings",
        says: "The Tank's monster list expressions read VTank's variables: a species by name and \
               a maximum health from the monster's appraisal pick the row that sends it after a \
               farther monster, and a monster wielding a shield or one a setting rules out is \
               left alone.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-MONSTER-EXPRESSIONS"),
        station: "dereth-testkit::cpu::plugins::tank::scenario_the_tanks_monster_expressions_read_species_health_shield_and_settings",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tanks-remote-control-force-buffs-follows-and-switches-corners-and-target-lock",
        says: "The Tank sample's remote control, a bar on the screen while it is on, has VTank's F, CF, FC, C and \
               lock: Force Buff, its cancel, follow the selected, and the follow-around-corners and \
               target-lock switches, which show their settings however they are set.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-REMOTE"),
        station: "dereth-testkit::cpu::plugins::tank_windows::scenario_the_tanks_remote_control_force_buffs_follows_and_switches_corners_and_target_lock",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tanks-route-page-makes-changes-saves-and-loads-a-vtank-route",
        says: "The Tank sample's Route page makes a route as VTank's Route tab does (new of its \
               kind; a point, a jump at the heading faced, a pause, a chat line, a recall, a \
               checkpoint), moves and removes waypoints, runs it reversed (its points in the \
               order made, as VTank's reverse route), saves it as a VTank route and loads one \
               from the routes it lists, its own among them.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-ROUTE-PAGE"),
        station: "dereth-testkit::cpu::plugins::windows::scenario_the_tanks_route_page_makes_changes_saves_and_loads_a_vtank_route",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tanks-settings-page-finds-a-setting-by-part-of-its-name",
        says: "The Tank sample's Settings page narrows its list of every setting to those whose name                holds what is typed, as VTank's advanced options panel is filterable, and sets the one                picked from it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-SETTINGS-FILTER"),
        station: "dereth-testkit::cpu::plugins::tank_windows::scenario_the_tanks_settings_page_finds_a_setting_by_part_of_its_name",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tanks-settings-page-loads-this-characters-own-profiles-from-a-list",
        says: "The Tank sample's Settings page lists the settings profiles this character saved, as VTank's [Char] \
               profiles, and loads the one chosen.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TANK-CHAR-PROFILES"),
        station: "dereth-testkit::cpu::plugins::tank_windows::scenario_the_tanks_settings_page_loads_this_characters_own_profiles_from_a_list",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-tanks-window-sets-every-setting-edits-the-monster-list-and-hunts",
        says: "The Tank sample's window lists every setting and sets one or puts it back to its \
               default, as its command does; saves and removes monster rows, as its command does; \
               and hunts at a place typed, as its command does.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-WINDOW-TANK"),
        station: "dereth-testkit::cpu::plugins::windows::scenario_the_tanks_window_sets_every_setting_edits_the_monster_list_and_hunts",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-trackers-count-each-creatures-damage-by-element-and-the-share-of-attacks-that-landed",
        says: "The Trackers sample counts the damage dealt to and taken from each creature from \
               the combat lines, by element, with the share of the player's attacks that landed, \
               of the creature's attacks the player evaded and of its spells the player resisted, \
               critical hits, and the killing blows the server tells the player of once the \
               creature's corpse shows; a reset starts the session over and the lifetime kept with \
               the character stays.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TRACKERS-COMBAT"),
        station: "dereth-testkit::cpu::plugins::trackers::scenario_the_trackers_count_each_creatures_damage_by_element_and_the_share_of_attacks_that_landed",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-trackers-count-the-consumables-used-and-warn-when-one-runs-low",
        says: "The Trackers sample counts the spell components, healing kits, mana stones, trade \
               notes and salvage the character holds against the session's start, with the change, \
               its rate per hour and the change in their worth, and warns once when a component \
               the player named falls under the count given.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TRACKERS-ITEMS"),
        station: "dereth-testkit::cpu::plugins::trackers::scenario_the_trackers_count_the_consumables_used_and_warn_when_one_runs_low",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-trackers-keep-each-player-seen-and-where-it-was-last",
        says: "The Trackers sample keeps each player seen this session with when and where it was \
               last seen: here while in view, and for one gone out of view, how long ago and the \
               place it was last seen.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TRACKERS-PLAYERS"),
        station: "dereth-testkit::cpu::plugins::trackers::scenario_the_trackers_keep_each_player_seen_and_where_it_was_last",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-trackers-remember-your-corpse-and-point-the-arrow-at-it",
        says: "The Trackers sample tells where the character's corpse lies when it shows, keeps it \
               with the character, and points the arrow at it on /track corpse, after the corpse \
               is out of view and after the plugin is loaded afresh; the corpses it lists are the \
               player's own, other players', fellows', the player's kills or others'.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TRACKERS-CORPSE"),
        station: "dereth-testkit::cpu::plugins::trackers::scenario_the_trackers_remember_your_corpse_and_point_the_arrow_at_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-trackers-show-experience-and-luminance-per-hour-and-over-the-last-five-minutes",
        says: "The Trackers sample shows the experience and luminance earned this session, per \
               hour since the first gain and per hour over the last five minutes, and the time to \
               the next level at the session's rate where the experience table says how far it is.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TRACKERS-XP"),
        station: "dereth-testkit::cpu::plugins::trackers::scenario_the_trackers_show_experience_and_luminance_per_hour_and_over_the_last_five_minutes",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-trackers-tell-how-long-each-worn-items-mana-lasts-and-warn-before-it-runs-out",
        says: "The Trackers sample appraises the items the character wears and wields a few at a \
               time and lists each one's mana, how long that lasts at its burn, and whether its \
               spells are on the character, warns once when one falls under the minutes the player \
               set, and notes the server's low-on-mana lines.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TRACKERS-MANA"),
        station: "dereth-testkit::cpu::plugins::trackers::scenario_the_trackers_tell_how_long_each_worn_items_mana_lasts_and_warn_before_it_runs_out",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-trackers-window-sets-the-low-warnings-and-clears-the-arrow",
        says: "The Trackers sample's window sets and stops a low warning for an item by name and \
               count, as its command does, and clears the arrow it put on the character's corpse.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-WINDOW-TRACKERS"),
        station: "dereth-testkit::cpu::plugins::windows::scenario_the_trackers_window_sets_the_low_warnings_and_clears_the_arrow",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-xp-meter-counts-the-sessions-kills-deaths-and-luminance-and-keeps-the-monsters-for-the-character",
        says: "The XP Meter sample counts the session's kills, deaths and luminance, each per hour \
               since the first of them, in its window and on /xp; a reset starts them again, and \
               the monster statistics stay with the character into its next session until /xp \
               forget.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-XPMETER-SESSION"),
        station: "dereth-testkit::cpu::plugins::xp_meter::scenario_the_xp_meter_counts_the_sessions_kills_deaths_and_luminance_and_keeps_the_monsters_for_the_character",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-xp-meter-forgets-one-monster-and-keeps-the-others-for-the-character",
        says: "The XP Meter sample's Monsters window forgets the monster picked and shows the row \
               that took its place, /xp forget with a name forgets that one (its name as its row \
               shows it, whatever the case), and the others stay with the character into its \
               next session.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-XPMETER-FORGET"),
        station: "dereth-testkit::cpu::plugins::xp_meter::scenario_the_xp_meter_forgets_one_monster_and_keeps_the_others_for_the_character",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-xp-meter-gives-a-kill-the-experience-and-the-corpse-that-follow-it",
        says: "The XP Meter sample gives a kill the experience that follows its death line within \
               three seconds and the corpse of its name that appears within thirty, and times the \
               fight from its first blow or spell to the kill; plain and critical hits are \
               averaged apart.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-XPMETER-KILL"),
        station: "dereth-testkit::cpu::plugins::xp_meter::scenario_the_xp_meter_gives_a_kill_the_experience_and_the_corpse_that_follow_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.samples.the-xp-meter-learns-what-each-monster-does-from-the-servers-combat-notices",
        says: "The XP Meter sample learns from play, by the monster's name, how often each monster \
               evades the player and the player it, how often it resists the player's spells and \
               the player its, the damage each way, kills, experience, seconds and casts a kill \
               and time to corpse, from the server's combat notices, death lines and spell lines; \
               a kill told only by its death line is named by the monsters known.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-XPMETER-MONSTERS"),
        station: "dereth-testkit::cpu::plugins::xp_meter::scenario_the_xp_meter_learns_what_each_monster_does_from_the_servers_combat_notices",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.sandbox.a-plugin-reaches-nothing-but-its-package-and-the-host",
        says: "A plugin has no file, process or code-loading functions, cannot change the \
               libraries or the plugin interface, and can load only code from its own package.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SANDBOX"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_reaches_nothing_but_its_package_and_the_host",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.sandbox.a-plugins-vm-has-luaus-libraries-and-its-console-cuts-a-long-line",
        says: "A plugin's VM has Luau's standard libraries and no other, its os the API's and its debug \
               only info and traceback; a console line is kept whole up to 4,096 bytes, and a longer one is \
               cut on a character boundary to end with an ellipsis within them.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-VM-LIBRARIES"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugins_vm_has_luaus_libraries_and_its_console_cuts_a_long_line",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.services.a-plugin-calls-a-service-another-plugin-offers",
        says: "A plugin calls a service another plugin in the same client offers and gets its \
               answer or its error as a promise; a call to a plugin or a service that is not \
               there, or one the provider does not let it use, fails at once; and the Tank offers \
               its meta's state and its settings so.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-SERVICES"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_calls_a_service_another_plugin_offers",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.status.a-host-without-the-status-board-refuses-its-operations-and-event",
        says: "On a host without the status board, each of its operations and subscribing to its \
               change event is refused, saying the host has no status, and the host answers that \
               it does not have the capability.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-STATUS-UNLISTED"),
        station: "dereth-plugin-host::lib::tests::a_host_without_the_status_board_refuses_its_operations_and_event",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.status.a-plugins-status-is-withdrawn-when-it-stops-and-its-subscribers-hear-each-key-go",
        says: "When a plugin stops, every value it publishes on the status board is withdrawn: \
               the plugins subscribed to it hear each key go, with no value, at the next frame, and \
               reading it answers nothing.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-STATUS-WITHDRAWN"),
        station: "dereth-testkit::cpu::plugins::status::scenario_a_plugins_status_is_withdrawn_when_it_stops_and_its_subscribers_hear_each_key_go",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.status.a-status-subscriber-hears-each-key-once-at-the-next-frame-with-its-last-value",
        says: "A plugin subscribed to another on the status board hears each change of its values \
               at the frame after the one it was made in: once for each key changed, with the \
               key's value at the end of that frame, and not at all for a key changed and changed \
               back. A plugin does not hear its own changes, and two plugins answering each other's \
               changes go one step a frame.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-STATUS-NEXT-FRAME"),
        station: "dereth-testkit::cpu::plugins::status::scenario_a_status_subscriber_hears_each_key_once_at_the_next_frame_with_its_last_value",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.status.a-status-subscriber-reads-the-board-and-stops-hearing-a-plugin-it-unsubscribes-from",
        says: "A plugin reads the value another publishes under a key, or all of them, as they \
               stand (nothing for a key it does not publish); once it unsubscribes from that \
               plugin it hears none of its changes, though it may still read them.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-STATUS-READ"),
        station: "dereth-testkit::cpu::plugins::status::scenario_a_status_subscriber_reads_the_board_and_stops_hearing_a_plugin_it_unsubscribes_from",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.status.the-status-board-refuses-a-plugins-own-status-and-what-is-past-its-limits-by-name",
        says: "The status board refuses, each by its name, a plugin subscribing to itself \
               (own_status), a key of other characters than letters, digits, _, - and . \
               (bad_key) or over 64 bytes (key_too_long), a value holding bytes (bad_value) or \
               over 1 KiB as JSON (value_too_large), a 65th key of one plugin (too_many_keys) and \
               a 65th subscription (too_many_subscriptions); what is at a limit is taken.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-STATUS-REFUSALS"),
        station: "dereth-testkit::cpu::plugins::status::scenario_the_status_board_refuses_a_plugins_own_status_and_what_is_past_its_limits_by_name",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.store.a-tables-keys-cross-as-text-and-the-character-store-waits-for-login",
        says: "A table handed to the host keeps its whole-number keys as their digits, and one keyed by a \
               boolean or a table, or nested too deeply, is refused; before a character is logged in the \
               world and character stores raise saying so.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-STORE-KEYS"),
        station: "dereth-testkit::cpu::plugins::scenario_a_tables_keys_cross_as_text_and_the_character_store_waits_for_login",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.store.the-character-store-opens-at-login-and-keeps-plain-values",
        says: "A plugin's per-character store opens once a character is logged in and keeps \
               numbers, text, lists and tables, but not functions.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-STORE"),
        station: "dereth-testkit::cpu::plugins::scenario_the_character_store_opens_at_login_and_keeps_plain_values",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.store.the-global-world-and-character-stores-keep-values-within-their-quota",
        says: "A plugin keeps values for everywhere, for the world and for the character, and a write \
               that would take a store past its size limit is refused and changes nothing.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-STORE-SCOPES"),
        station: "dereth-testkit::cpu::plugins::scenario_the_global_world_and_character_stores_keep_values_within_their_quota",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.tasks.timers-and-sleeping-tasks-run-on-the-frame-clock",
        says: "A plugin's repeating timer fires on its period until cancelled, a one-shot timer \
               fires once, and a task that sleeps wakes after its delay, all on the frame clock; \
               each entry, a compiled plugin's too, reads how much of its time budget is left.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TASKS"),
        station: "dereth-testkit::cpu::plugins::scenario_timers_and_sleeping_tasks_run_on_the_frame_clock",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.tasks.timers-due-together-fire-in-the-order-they-were-started",
        says: "Timers fire earliest due first, and timers due at the same time in the order they were \
               started.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TIMER-ORDER"),
        station: "dereth-testkit::cpu::plugins::scenario_timers_due_together_fire_in_the_order_they_were_started",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ubscript.a-named-script-active-before-the-world-logs-in-and-hears-its-end",
        says: "A script in a package that names it a UtilityBelt script, active before the world, \
               starts at the character list, logs a character in with UtilityBelt's action, hears \
               the client's state change, loads a module of its own with its globals, and hears \
               its own end when it is unloaded.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-UBSCRIPT-LIFECYCLE"),
        station: "dereth-testkit::cpu::plugins::ubscript::scenario_a_named_script_active_before_the_world_logs_in_and_hears_its_end",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ubscript.a-script-hears-utilitybelts-events",
        says: "A script hears UtilityBelt's events over the plugin interface's: objects coming and \
               going, the selection and its going with its object, a container opened with its \
               items, a tell, speech and an emote with the speaker and the words, a line eaten, a \
               handler that waits while the next is heard, Once and Until, and the world's tick.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-UBSCRIPT-EVENTS"),
        station: "dereth-testkit::cpu::plugins::ubscript::scenario_a_script_hears_utilitybelts_events",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ubscript.a-script-reaches-utilitybelts-other-modules",
        says: "A script reaches UtilityBelt's other modules and globals over the plugin interface: \
               its own folder read only and its data folder read and written, JSON, dates and \
               spans, regular expressions, coordinates, enumerations and their flags, property \
               tables by typed id or by number, vectors, and the client's message stream.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-UBSCRIPT-MODULES"),
        station: "dereth-testkit::cpu::plugins::ubscript::scenario_a_script_reaches_utilitybelts_other_modules",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ubscript.a-scripts-actions-go-through-utilitybelts-queue",
        says: "A script's actions go through UtilityBelt's queue over the plugin interface's \
               actions: an immediate action at once, the rest one at a time and the highest \
               priority first, each ending with its error and details and its callback heard; an \
               action named and given its own priority; a group run in its own order; a removed \
               action never run; and chat lines typed at the interface's pace.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-UBSCRIPT-ACTIONS"),
        station: "dereth-testkit::cpu::plugins::ubscript::scenario_a_scripts_actions_go_through_utilitybelts_queue",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ubscript.a-scripts-character-reads-its-fellowship-vitals-and-own-properties",
        says: "A script's character, read through UtilityBelt's API, has its fellowship and each \
               fellow's figures, its vitals, its own properties by typed id, its inventory counted \
               by name and class, and its allegiance, trade and vendor as the client knows them; \
               joining a fellowship is heard.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-UBSCRIPT-CHARACTER"),
        station: "dereth-testkit::cpu::plugins::ubscript::scenario_a_scripts_character_reads_its_fellowship_vitals_and_own_properties",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ubscript.a-scripts-imgui-hud-is-a-declared-window",
        says: "A HUD a script draws the immediate way, with UtilityBelt's views and ImGui modules, \
               is a declared window: each render builds its nodes and only what changed is set \
               again, and a click, a toggle, text typed, a number stepped, a choice picked and a \
               tab chosen reach the next render as ImGui reports them.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-UBSCRIPT-HUDS"),
        station: "dereth-testkit::cpu::plugins::ubscript::scenario_a_scripts_imgui_hud_is_a_declared_window",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ubscript.a-scripts-marks-are-world-markers-and-text-shapes",
        says: "A script's marks in the world, UtilityBelt's D3D objects and 3-D text, are the plugin \
               interface's world markers and text shapes, on a host that draws the world.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-UBSCRIPT-MARKS"),
        station: "dereth-testkit::cpu::plugins::ubscript::scenario_a_scripts_marks_are_world_markers_and_text_shapes",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ubscript.a-utilitybelt-script-runs-from-its-folder-and-reads-the-game",
        says: "A script written for UtilityBelt's scripting runs from its folder alone, with \
               UtilityBelt's globals: it reads its character, the world's objects by class and an \
               object's properties by typed id as UtilityBelt answers them, waits on an action and \
               hears an action's callback.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-UBSCRIPT-BASICS"),
        station: "dereth-testkit::cpu::plugins::ubscript::scenario_a_utilitybelt_script_runs_from_its_folder_and_reads_the_game",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ubscript.what-cannot-be-done-here-is-refused-plainly",
        says: "What the plugin interface cannot do for a script written for UtilityBelt's \
               scripting is refused plainly: a member, an event or a module that cannot be \
               answered here raises an error saying why, and an action that cannot be carried out \
               ends failed with the reason.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-UBSCRIPT-REFUSALS"),
        station: "dereth-testkit::cpu::plugins::ubscript::scenario_what_cannot_be_done_here_is_refused_plainly",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-button-or-toggle-shows-a-game-icon-and-a-toggle-its-state",
        says: "A `button` or `toggle` that names a game icon (`icon`) shows it, on a face a \
               control square when it has no text and in a square before its text when it has; \
               an icon toggle is bright and ringed in its `color` while on and dimmed while off, \
               and a click turns it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-ICON-CONTROLS"),
        station: "dereth-testkit::cpu::plugins::scenario_a_button_or_toggle_shows_a_game_icon_and_a_toggle_its_state",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-canvas-and-a-chart-draw-what-a-plugin-gives-them",
        says: "A canvas keeps a plugin's draw commands (lines, rectangles, circles, text) and takes \
               new ones, a chart keeps its series, both draw as solid fills and placed text, and a \
               draw command of no known operation is refused.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CANVAS"),
        station: "dereth-testkit::cpu::plugins::scenario_a_canvas_and_a_chart_draw_what_a_plugin_gives_them",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-canvas-that-fits-takes-the-room-left-and-draws-as-large-as-fits",
        says: "A canvas declared `fit = true` takes the room its window has left and stretches \
               across it, and draws its pixels scaled the same both ways to the largest that fits \
               that room, in its middle, its lines' widths and its text kept: a window the player \
               makes larger draws it larger.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CANVAS-FIT"),
        station: "dereth-testkit::cpu::plugins::scenario_a_canvas_that_fits_takes_the_room_left_and_draws_as_large_as_fits",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-canvas-that-takes-the-pointer-hears-the-wheel-and-a-drag",
        says: "A canvas declared `pointer = true` tells its plugin, as `ui.canvas`, each turn of \
               the wheel over it and each move of a drag begun on it with the left button (followed \
               outside it until the button comes up), with the pointer, the notches and the drag \
               in the canvas's own pixels; a canvas without it takes neither, and the window's body \
               scrolls under the wheel as before.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CANVAS-POINTER"),
        station: "dereth-testkit::cpu::plugins::scenario_a_canvas_that_takes_the_pointer_hears_the_wheel_and_a_drag",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-declared-window-takes-clicks-and-changes",
        says: "A window a plugin declares is kept as a tree of labels, buttons, toggles, meters \
               and lists; a click or a change reaches the plugin, what the plugin changes shows \
               in the window, and a misspelt part, a text over 4,096 characters, a window over \
               64 KiB of text and a canvas over 1,000 commands are refused.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-UI"),
        station: "dereth-testkit::cpu::plugins::scenario_a_declared_window_takes_clicks_and_changes",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-hotkey-runs-its-plugins-command-as-a-gesture",
        says: "A hotkey a plugin declares runs its command as if the player had typed it, a player \
               gesture; a hotkey whose command the plugin has not claimed is told to the player, \
               and a hotkey asking for a key with neither Ctrl nor Alt is refused, so a plain key \
               stays the game's.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-HOTKEYS"),
        station: "dereth-testkit::cpu::plugins::scenario_a_hotkey_runs_its_plugins_command_as_a_gesture",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-hud-is-kept-with-its-anchor-and-changes-like-a-window",
        says: "A plugin's HUD is kept as a tree with the screen corner or edge it asked for, changes \
               like a window, and a HUD with a misspelt anchor, inside a window, or holding a \
               control other than a button, a toggle or a list is refused.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-HUD"),
        station: "dereth-testkit::cpu::plugins::scenario_a_hud_is_kept_with_its_anchor_and_changes_like_a_window",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-list-scrolled-to-its-end-keeps-its-newest-row-in-sight",
        says: "A list scrolled to its end, or with every row in sight, keeps its last row in sight as \
               rows are added at its end: a log shows its newest line.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LAYOUT-LIST-END"),
        station: "dereth-plugin-ui::lib::frame_tests::a_list_at_its_end_keeps_its_newest_row_in_sight_as_rows_are_added",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-lists-columns-are-fixed-or-share-its-width",
        says: "A list's columns share its width: a column of a `width` is that many cells, the \
               growing columns share what is left in proportion to their `grow`, and where no \
               column says grow the last one of no width grows to the list's right edge; a \
               column's `min_width` holds the list, and so its window, at least that wide.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LAYOUT-COLUMNS"),
        station: "dereth-testkit::cpu::plugins::scenario_a_lists_columns_are_fixed_or_share_its_width",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-node-stretches-across-its-container-unless-it-keeps-its-own-size",
        says: "Across a column every node is as wide as the column, and in a row a list, a text box \
               or a container is as tall as the row, but a picture (an image, a canvas, a chart) \
               keeps its own size and a one-line control in a row stands in its middle; a \
               container's `align` keeps its nodes at their own size and its `justify` places \
               the room they leave.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LAYOUT-STRETCH"),
        station: "dereth-testkit::cpu::plugins::scenario_a_node_stretches_across_its_container_unless_it_keeps_its_own_size",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-nodes-own-width-bounds-win-over-its-least-width",
        says: "A node's own `min_width` and `max_width` bound its least, natural and most width, \
               winning over the least it would have of itself: a list is at least 8 cells wide \
               unless its bounds say otherwise.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LAYOUT-WIDTH-FLOOR"),
        station: "dereth-testkit::cpu::plugins::scenario_a_nodes_own_width_bounds_win_over_its_least_width",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-player-gives-a-plugins-hotkey-a-key-of-their-own",
        says: "The player gives any plugin's hotkey a key of their own with /plugin key (or none, or \
               the plugin's own again), held to the keys a hotkey may have; /plugin keys lists \
               each hotkey and its key, and the host keeps the player's keys across a restart.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-HOTKEY-PLAYER-KEYS"),
        station: "dereth-plugin-host::lib::tests::a_player_gives_a_plugins_hotkey_a_key_of_their_own_and_the_host_keeps_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-plugin-hides-and-moves-the-games-panels-and-lets-go-when-it-unloads",
        says: "A plugin hides, shows and moves the game's own panels by name, gives one back with \
               reset, and lets go of them all when it unloads; a panel the game does not have is \
               refused.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-RETAIL-UI"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_hides_and_moves_the_games_panels_and_lets_go_when_it_unloads",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-plugin-hud-is-drawn-at-its-corner-without-a-frame",
        says: "On the desktop a plugin's HUD is drawn at the screen corner it names, in the \
               interface's own font, with no frame, title or close box.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-HUD-DRAWN"),
        station: "dereth-client::gpu::ui::plugin_windows::a_plugin_hud_is_drawn_at_its_corner_without_a_frame",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "plugins.ui.a-plugin-opens-and-closes-the-fellowship-page",
        says: "The fellowship page is one of the game's pages: a plugin opens it after the \
               player's command, closes it, and reads whether it is open.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-UI-FELLOWSHIP-PAGE"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_opens_and_closes_the_fellowship_page",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-plugin-opens-and-closes-the-games-pages-after-the-players-gesture",
        says: "A plugin opens one of the game's own pages (the inventory, the character, the \
               spellbook and the rest) only after the player's click or command, closes one with \
               no gesture behind it, and reads which pages the interface has and which are open; \
               a page the interface lacks answers false.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-RETAIL-PAGES"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_opens_and_closes_the_games_pages_after_the_players_gesture",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-plugin-window-is-drawn-over-the-game-and-its-button-reaches-the-plugin",
        says: "On the desktop a plugin's window is drawn over the game, framed and lettered in the \
               interface's own style, and a click on one of its buttons reaches the plugin, whose \
               change then shows in the window.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-UI-DRAWN"),
        station: "dereth-client::gpu::ui::plugin_windows::a_plugin_window_is_drawn_over_the_game_and_its_button_reaches_the_plugin",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "plugins.ui.a-plugin-window-opens-only-when-the-player-asks",
        says: "A plugin's windows and HUDs start closed and open only when the player asks: from \
               the plugin bar (where a plugin with only a HUD has its HUD), or by the plugin while \
               it answers the player (a press on its window, one of its commands). One a plugin \
               declares or shows as it loads, on a timer or on a game event stays closed, and a \
               window the player had open opens again when its plugin reloads.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-WINDOWS-CLOSED"),
        station: "dereth-plugin-host::lib::tests::a_plugin_window_opens_only_when_the_player_asks",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-plugin-works-the-camera-only-when-its-manifest-names-ui-camera",
        says: "A plugin whose manifest names ui.camera works the game's camera as its own keys do: \
               a turn, a raise or lower or a zoom goes on until let go, the default view and first \
               person act on the press; one whose manifest does not name it is refused.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-CAMERA"),
        station: "dereth-testkit::cpu::plugins::scenario_a_plugin_works_the_camera_only_when_its_manifest_names_ui_camera",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-plugins-own-window-is-drawn-inside-its-rectangle",
        says: "On the desktop, under each interface, a window a plugin draws itself is drawn over \
               the game in its own texture's colours, inside its rectangle and nowhere outside it, \
               and the plugin is told the size of the screen it draws on.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-IMMEDIATE-DRAWN"),
        station: "dereth-client::gpu::ui::plugin_windows::a_plugins_own_window_is_drawn_inside_its_rectangle_under_each_interface",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "plugins.ui.a-press-and-typing-on-a-plugins-own-window-reach-it",
        says: "On the desktop, under each interface, a press on a window a plugin draws itself \
               reaches the plugin in its own pixels and gives the window the focus; keys and typed \
               text then reach it, and a press off the window takes the focus away.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-IMMEDIATE-INPUT"),
        station: "dereth-client::gpu::ui::plugin_windows::a_press_and_typing_on_a_plugins_own_window_reach_it_under_each_interface",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "plugins.ui.a-resizable-window-takes-the-players-size-within-its-bounds",
        says: "A window its plugin declares resizable takes the size the player gives it within the \
               bounds the plugin declared, keeps it when declared again, and the plugin hears the \
               new size.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-RESIZE"),
        station: "dereth-testkit::cpu::plugins::scenario_a_resizable_window_takes_the_players_size_within_its_bounds",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-tooltip-shows-only-while-its-control-is-drawn",
        says: "A control's tooltip shows while the pointer rests on it and the control is drawn: \
               declared away, its window closed or its plugin reloaded or turned off, the tooltip \
               goes at once. Declared again with the same id, the control keeps its tooltip \
               showing, with the text declared now.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TOOLTIP-DRAWN"),
        station: "dereth-plugin-ui::lib::frame_tests::a_tooltip_goes_when_its_control_is_declared_away_or_its_plugin_draws_nothing",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-window-and-the-bar-come-back-where-the-player-left-them-on-the-screen",
        says: "A plugin window opens where and at the size the player left it, and the plugin bar \
               where and as wide as the player left it, remembered for the character; a window \
               closed and opened again comes back where it was left; each is kept on the screen \
               as it opens and whenever the screen or the interface's scale changes.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-PLACES"),
        station: "dereth-plugin-ui::lib::frame_tests::a_window_opens_where_and_at_the_size_left_and_stays_on_the_screen",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-window-as-text-escapes-its-json-and-a-missing-node-is-named",
        says: "A window written as text gives each property as JSON with its text escaped as the spec says; \
               a node reads its own id and kind, and reading or setting a node or a window that is not \
               there raises an error naming it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TREE-TEXT"),
        station: "dereth-testkit::cpu::plugins::scenario_a_window_as_text_escapes_its_json_and_a_missing_node_is_named",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-window-is-never-narrower-than-its-nodes-least-width",
        says: "A plugin window is never narrower than its nodes' least width (its widest line of \
               controls that keep their size, a list's columns at their least) or its title's \
               room: the player's drag stops there.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LAYOUT-LEAST-WIDTH"),
        station: "dereth-plugin-ui::lib::frame_tests::a_window_is_never_dragged_narrower_than_its_nodes_least_width",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-window-shorter-than-its-nodes-scrolls-through-them",
        says: "A window shorter than its nodes' least height scrolls through them: they are laid \
               out at their least height, as wide as the body less the scrollbar's room, and \
               the wheel, the scrollbar and the pad's focus move through them.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LAYOUT-SCROLL"),
        station: "dereth-testkit::cpu::plugins::scenario_a_window_shorter_than_its_nodes_scrolls_through_them",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-window-takes-the-size-the-player-drags-its-edges-to",
        says: "The player sizes a plugin window by its left, right or bottom edge, a bottom corner \
               or its grip, within the screen and the sizes it declares, the edges not held \
               staying put: a window declared resizable is laid out again and its plugin hears \
               the size; one declared neither way is laid out again too, its plugin hearing \
               nothing; one declared `resizable = false` keeps the size its nodes ask for.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-RESIZE-EDGES"),
        station: "dereth-plugin-ui::lib::frame_tests::a_windows_edges_and_corner_take_the_size_the_player_drags_them_to",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-window-with-a-minimize-button-rolls-up-and-back",
        says: "A window its plugin declares with a minimize button rolls up to its title bar at \
               the player's press on it and is shown whole again at the next; it stays rolled up \
               when declared again, the host remembers it for the character, and the plugin hears \
               each.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-MINIMIZE"),
        station: "dereth-testkit::cpu::plugins::scenario_a_window_with_a_minimize_button_rolls_up_and_back",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.a-windows-grip-is-part-of-its-frame",
        says: "A plugin window's grip is part of its frame, in the frame's bottom right corner \
               inside its border (the interface's own mark, or none where the frame's corner is \
               a handle already): it takes no room from the window's body, and a press there \
               sizes the window both ways.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-GRIP"),
        station: "dereth-plugin-ui::lib::frame_tests::a_windows_grip_takes_no_room_from_its_body_and_stands_in_the_frames_corner",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.an-image-shows-a-png-from-the-package-or-one-fetched",
        says: "An image node shows a PNG file from the plugin's package, or one the plugin fetched as an \
               image, by the name the fetch answered; a fetched file that is not a PNG fails, and \
               a picture over 1,024 pixels a side is not kept, from the package or fetched.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-IMAGES"),
        station: "dereth-testkit::cpu::plugins::scenario_an_image_shows_a_png_from_the_package_or_one_fetched",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.controls-are-as-wide-as-their-text-needs",
        says: "A control asks for the width its text needs: a button its label, in the face it is \
               drawn in, with even room at both ends for its art's cap and a gap; a choice its \
               longest option, up to forty cells; and the labelled controls of a column have \
               their labels as wide as the widest, so their boxes line up.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LAYOUT-CONTROLS"),
        station: "dereth-plugin-ui::lib::frame_tests::a_button_is_as_wide_as_its_drawn_label_with_even_room_at_both_ends",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.growing-nodes-share-the-room-left-in-proportion-within-their-bounds",
        says: "The room left along a window, a column or a row goes to its growing nodes in \
               proportion to their `grow`, none past its most size (`max_width`, `max_height`), \
               the room it leaves going to the others; room short is taken from the nodes above \
               their least size in proportion to how far above it they are.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LAYOUT-GROW"),
        station: "dereth-testkit::cpu::plugins::scenario_growing_nodes_share_the_room_left_in_proportion_within_their_bounds",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.logging-out-closes-every-plugin-window",
        says: "Logging out closes every plugin window and HUD that was open, and the plugin panel; \
               logged in again, each stays closed until the player opens it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LOGOUT-CLOSES"),
        station: "dereth-plugin-host::lib::tests::logging_out_closes_every_plugin_window_hud_and_the_panel",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.tabs-a-number-and-a-choice-take-the-players-changes",
        says: "A tabs node of group pages, a number and a choice are kept in the window's tree; the \
               player's change of each reaches the plugin as an event and stays on the node.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-UI-CONTROLS"),
        station: "dereth-testkit::cpu::plugins::scenario_tabs_a_number_and_a_choice_take_the_players_changes",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.text-inputs-sliders-rich-list-cells-tooltips-and-toasts-work-as-declared",
        says: "Text typed in an input or a text box and a slider moved reach the plugin as changes \
               and stay on their nodes; list cells carry their own colour and icon and nodes their \
               tooltips; a toast shows at the top of the screen with the plugin's name and goes \
               when its time is up.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-INPUTS"),
        station: "dereth-testkit::cpu::plugins::scenario_text_inputs_sliders_rich_list_cells_tooltips_and_toasts_work_as_declared",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.the-hosts-own-window-stands-over-every-plugin-window",
        says: "The host's own window (the plugin panel) is drawn as a window of the interface over \
               every plugin window: a press on it there is its own, and the plugin window under it \
               takes nothing.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-HOST-WINDOW"),
        station: "dereth-plugin-ui::lib::host_tests::the_hosts_own_window_stands_over_every_plugin_window_and_takes_the_press_there",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.the-layout-as-text-shows-each-nodes-place-and-size",
        says: "A host with no display lays a window out as text, each character a cell: each node's \
               kind, id, place and size, a labelled control's label, a list's columns and the \
               rows it shows, and the height a scrolling body scrolls through; the headless \
               client prints it with `ui layout`.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LAYOUT-TEXT"),
        station: "dereth-headless::dat::presentation::plugin_layout::ui_layout_prints_each_open_windows_nodes_places_and_sizes",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "plugins.ui.the-plugin-bar-is-drawn-and-a-click-on-its-button-closes-the-main-window",
        says: "On the desktop the plugin bar is drawn over the game with a button carrying each \
               plugin's name, and a click on a plugin's button closes its open main window.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-BAR-DRAWN"),
        station: "dereth-client::gpu::ui::plugin_windows::the_plugin_bar_is_drawn_and_a_click_on_its_button_closes_the_main_window",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "plugins.ui.the-plugin-bar-scrolls-when-its-buttons-do-not-fit-and-takes-the-width-given-it",
        says: "The plugin bar is never wider than the screen: where its buttons do not all fit it \
               scrolls them along, by the wheel over it or its steps, as far as the last; the \
               player widens or narrows it by its grip, and it keeps that width.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-BAR-SCROLL"),
        station: "dereth-plugin-ui::lib::frame_tests::the_plugin_bar_scrolls_when_its_buttons_do_not_fit_and_takes_the_width_given_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.the-plugin-bar-shows-each-plugin-and-toggles-its-main-window",
        says: "The plugin bar lists each plugin active in the session's part with what it says it \
               is doing (running, paused, idle; error when stopped on a fault) and whether its \
               main window is open; a click opens or closes that window and the plugin hears it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-BAR"),
        station: "dereth-testkit::cpu::plugins::scenario_the_plugin_bar_shows_each_plugin_and_toggles_its_main_window",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.the-plugin-panel-is-drawn-as-a-window-of-each-interface",
        says: "On the desktop the plugin panel is drawn as a window of each interface: in the \
               game's own frame under the modern interface, in the classic interface's own art \
               under it, and in Horizon's art under Horizon.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-PANEL-LOOK"),
        station: "dereth-client::gpu::ui::plugin_windows::the_plugin_panel_is_drawn_as_a_window_of_each_interface",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "plugins.ui.under-horizon-the-hosts-question-stands-over-a-plugins-own-window",
        says: "Under Horizon the host's question stands over a window a plugin draws itself, as it \
               stands over the interface's windows, and while it is up a press on the plugin's \
               window does not reach the plugin.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-IMMEDIATE-QUESTION"),
        station: "dereth-client::gpu::ui::plugin_windows::under_horizon_the_hosts_question_stands_over_a_plugins_own_window",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "plugins.ui.unlocked-a-huds-place-is-the-players-kept-on-the-screen",
        says: "While the player has the HUDs unlocked, a press on a plugin's HUD moves it where \
               it is dragged, outlined; its place is kept for the character and given back at the \
               next start, and the HUD is kept wholly on the screen as the screen and the scale \
               change. Locked again, it stays where it was put and only its controls take the \
               pointer.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-HUD-UNLOCK-PLACE"),
        station: "dereth-plugin-ui::lib::frame_tests::an_unlocked_hud_is_dragged_kept_where_it_is_put_and_stays_on_the_screen",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.where-no-plugin-window-is-drawn-a-toast-is-told-in-the-chat",
        says: "Under an interface that draws no plugin windows, each toast is a line in the \
               chat, once.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-TOAST-CHAT"),
        station: "dereth-plugin-host::lib::tests::where_no_plugin_window_is_drawn_a_toast_is_told_in_the_chat_once",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.where-nothing-says-the-last-list-or-text-box-grows",
        says: "Where no node of a window says `grow`, its last list or text box grows, and on each \
               tab's page the same, page by page; what holds a growing node grows with it.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LAYOUT-AUTO-GROW"),
        station: "dereth-testkit::cpu::plugins::scenario_where_nothing_says_the_last_list_or_text_box_grows",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.while-the-huds-are-unlocked-a-huds-controls-take-no-input",
        says: "While the player has the HUDs unlocked (`/plugin huds unlock`; the plugin panel \
               has no toggle for it), a HUD's controls take no input and its plugin hears nothing \
               of a press on one; locked again, they answer.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-HUD-UNLOCK-INPUT"),
        station: "dereth-testkit::cpu::plugins::scenario_while_the_huds_are_unlocked_a_huds_controls_take_no_input",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "plugins.ui.with-tabs-only-the-pages-content-scrolls",
        says: "A window with tabs too short for the chosen page keeps its row of tabs where it is \
               and scrolls the page alone: its nodes are laid out at their least height, as wide \
               as the page less the scrollbar's room, and the wheel, the scrollbar and the pad's \
               focus move through them.",
        since: THIS_CLIENT,
        divergence: "CD-plugins",
        evidence: Evidence::Private("AC-EVID-PLUGINS-LAYOUT-TABS-SCROLL"),
        station: "dereth-testkit::cpu::plugins::scenario_with_tabs_only_the_pages_content_scrolls",
        tier: Tier::Cpu,
    },
];
