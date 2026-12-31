//! The link -- the handshake, what the client does when the shard goes quiet, and what the
//! link-status panel tells the player about it.
//!
//! The connection, goodbye and packet-loss rows live here rather than under the shell.
//!
//! The one subject in this registry whose claims are about the connection rather than about
//! anything a player points at. They are still behaviour: a player whose shard has stopped
//! answering sees a dead link or a reconnect, and which one he sees is what these rows say.
//!
//! One file per subject, so that two changes adding rows at the same time do not edit the same
//! file. [`ROWS`] is in id order; the registry's own test asserts that, and that no id and no
//! evidence handle is repeated anywhere in it.

// `behaviour!` is `#[macro_export]`ed by `mod.rs` above this module's declaration, so it is in
// textual scope here and needs no import.
use super::{Behaviour, Evidence, Tier, RETAIL, THIS_CLIENT, TOOLING};

/// This subject's rows, in id order.
pub static ROWS: &[Behaviour] = &[
    behaviour! {
        id: "data-request.missing-landblock.a-record-that-is-there-but-unreadable-is-not-asked-for",
        says: "A piece of the world that is present in the player's own data files but will not \
               decode is a different failure from one that is missing, and the client does not ask \
               the shard for it: the shard would only send the bytes that are already there.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P4-1B2-UNDECODABLE"),
        station: "dereth-testkit::dat::net::scenario_a_record_that_is_present_but_unreadable_is_not_asked_for",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "data-request.missing-landblock.a-refusal-lets-the-client-ask-for-it-again",
        says: "When the shard refuses a request for a missing piece of the world, the client stops \
               counting that request as outstanding, so the next time the player walks into that \
               ground it asks again. Without that a single refusal would silence the request for \
               the rest of the session.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P4-1B2-RETRY"),
        station: "dereth-testkit::dat::net::scenario_a_refusal_lets_the_client_ask_again",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "data-request.missing-landblock.is-asked-for-once-and-the-answer-builds-the-ground",
        says: "Ground the player's own data files do not carry is asked for from the shard exactly \
               once however many times the client walks into it, and the shard's answer is written \
               into the player's own files, after which that ground builds and can be stood on.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P4-1B2"),
        station: "dereth-testkit::dat::net::scenario_a_missing_landblock_is_asked_for_once_and_then_builds",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "data-request.missing-landblock.with-no-link-the-miss-is-kept-rather-than-asked-for",
        says: "A piece of the world found missing while the client has no shard to ask is \
               remembered rather than dropped, so the first connected moment afterwards asks for \
               it. Nothing is sent while there is nowhere to send it.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P4-1B2-NO-LINK"),
        station: "dereth-testkit::dat::net::scenario_a_miss_with_no_link_is_kept",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "link.connected.the-lamp-lights-when-the-handshake-finishes-and-not-when-the-shard-first-answers",
        says: "The link is reported as up only once an ordinary datagram from the shard has been \
               accepted: the shard's opening answer puts the client into the middle of the \
               handshake and no further. The edge is reported exactly once and is withdrawn \
               unconsumed if the link is torn down before anything reads it, and the lamp goes out \
               again when the link goes down.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P1-13-EDGE"),
        station: "dereth-testkit::dat::net::scenario_the_link_lamp_lights_on_the_finished_handshake",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "link.dropped.a-goodbye-is-answered-once-and-the-link-is-taken-down-on-the-next-pass",
        says: "A shard that says goodbye with no complaint is not an error: the link stays up \
               until the client has sent its own goodbye back, exactly one of them however many \
               times the shard repeats itself, and only the pass after that takes the link down \
               and tells the player the shard has gone.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P1-13-GRACEFUL"),
        station: "dereth-testkit::cpu::net::scenario_a_goodbye_with_no_complaint_is_answered_once_and_then_the_link_goes_down",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.dropped.a-refusal-after-the-login-window-closes-is-a-lost-shard-and-not-a-login-failure",
        says: "A refusal that arrives while the client is still logging in is shown to the player \
               as the reason the login failed; the same refusal after the login is over logs the \
               client off and is shown as the shard having gone, because there is no login left \
               to fail. A refusal that arrives before the link is even up is still read.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P1-13-LATE-ERROR"),
        station: "dereth-testkit::cpu::net::scenario_a_refusal_after_the_login_is_over_is_a_lost_shard",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.dropped.a-shard-that-says-why-keeps-that-reason-while-the-goodbye-completes",
        says: "When the shard drops the player for a reason it names -- a full world, say -- the \
               player is told that reason, and it stays the reason they are shown even after the \
               ordinary goodbye that follows has run its course and taken the link down.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P1-13-REASON"),
        station: "dereth-testkit::cpu::net::scenario_a_named_reason_survives_the_goodbye_that_follows_it",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.dropped.a-tampered-datagram-changes-nothing-and-another-recipient-leaving-is-not-the-shard",
        says: "A datagram whose contents do not match what it claims is thrown away whole -- the \
               readable reason inside it is not acted on -- and the link is still up afterwards. \
               And a second party on the same link saying goodbye takes only that party away: the \
               player's own shard connection is untouched and nobody is told anything.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P1-13-GUARDS"),
        station: "dereth-testkit::cpu::net::scenario_a_tampered_datagram_changes_nothing_and_another_party_leaving_is_not_the_shard",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.dropped.only-real-silence-takes-the-link-down-and-a-stalled-client-is-not-silence",
        says: "The link is dropped after more than the silence the client allows, strictly more, \
               and a client that was itself frozen for that long does not count its own stall as \
               the shard having gone quiet -- the next ordinary frame after it looks again and \
               drops the link only if the silence was real.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P1-13-SILENCE"),
        station: "dereth-testkit::cpu::net::scenario_only_real_silence_takes_the_link_down",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.first-connection.a-refusal-before-the-link-is-up-is-an-error-box-and-then-the-client-exits",
        says: "When the shard refuses the first connection before it is up -- a client of the \
               wrong version, say -- the player is shown one modal error box, captioned Game \
               Error, whose text says the connection could not be established and quotes that \
               refusal's own sentence from the client's connection-error strings. When the box is \
               closed the client exits: nothing more is drawn and there is no login screen to go \
               back to. A refusal after the link has been up is not this.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-RR78-BOX"),
        station: "dereth-testkit::dat::net::scenario_a_wrong_version_refusal_is_an_error_box_and_then_the_client_exits",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "link.first-connection.every-refusal-reads-its-own-sentence-from-the-connection-error-strings",
        says: "Each reason the first connection can fail for is shown with its own sentence from \
               the client's connection-error strings -- the full world, the account in use, the \
               wrong version, the timed-out shard -- and not with a code or a generic line.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-RR78-ROWS"),
        station: "dereth-testkit::dat::net::scenario_every_refusal_reads_its_own_sentence",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "link.flow.a-packet-stays-resendable-while-the-connection-can-last",
        says: "A sent packet not yet acknowledged can be sent again for as long as the connection \
               can last: a peer back from a dropout just under the 140-second timeout has it sent \
               again when it asks, and is not told it is gone.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-FLOW-RESEND-KEEP"),
        station: "dereth-transport::lib::flow::tests::a_packet_is_sent_again_after_a_dropout_just_under_the_timeout",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.flow.each-closed-server-interval-is-reported-with-its-byte-count",
        says: "Each time a datagram from the shard opens a newer half-second interval of the \
               shard's, the client reports back how many bytes it received in the interval just \
               closed, headers included, and that interval's number; the report rides the next \
               packet the client sends. Every such report the recorded client sent is sent again, \
               from the shard's datagrams alone.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-FLOW-REPORT"),
        station: "dereth-client-net::cpu::net::flow_report::every_recorded_flow_report_is_reproduced_from_the_server_datagrams",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.flow.sent-cache-bounds",
        says: "The sent-packet cache holds at most 32,768 packets or 8 MiB, its oldest going first, and finds a sequence across a wrap in time that doesn't grow with what it holds.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-FLOW-SENT-CACHE-BOUNDS"),
        station: "dereth-transport::lib::session::tests::the_cache_holds_no_more_than_its_limit_in_bytes",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.goodbye.the-client-sends-one-disconnect-per-connection-and-then-goes-silent",
        says: "Logging off sends one goodbye datagram on each open connection, each addressed with \
               that connection's own id and iteration rather than the first connection's.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-O269-GOODBYE"),
        station: "dereth-client-net::cpu::net::disconnect::every_connection_gets_its_own_packet",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.handshake.answers-the-shard-on-the-next-port-and-echoes-its-cookie",
        says: "The shard answers a login by naming the port it will really talk on and a cookie \
               of its own. The client replies on that next port and sends the cookie back \
               unchanged, and only then does it consider itself connecting rather than \
               connected.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P4-7B-HANDSHAKE"),
        station: "dereth-testkit::cpu::net::scenario_the_handshake_answers_on_the_next_port",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.header.the-recipient-is-the-net-id-the-server-assigned",
        says: "Every ordinary datagram the client sends carries, as its recipient, the connection \
               id the server assigned when the link was set up, and two otherwise identical \
               datagrams sent under different assigned ids differ only in that field and its \
               checksum.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-O471-HEADER"),
        station: "dereth-client-net::cpu::net::recipient_id::the_flow_queue_stamps_the_assigned_net_id_on_every_packet",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.keep-alive.the-recipient-is-always-zero",
        says: "The keep-alive the client sends every 110 seconds carries a recipient and an \
               iteration of zero whatever connection id the server assigned, goes to the server's \
               next port up, and is sent unsequenced.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-O471-KEEP-ALIVE"),
        station: "dereth-client-net::cpu::net::recipient_id::the_keep_alive_recipient_is_a_hard_zero_in_retail",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.packet-loss.a-burst-ages-out-of-a-window-far-longer-than-the-line-says",
        says: "A burst of loss shows up in the figure at once, is diluted as clean readings pile \
               up behind it, and finally leaves the figure altogether -- forty readings later, \
               which is a window of over a minute rather than the ten seconds the line beside it \
               claims. The wording is the original's and is left alone.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P1-16-WINDOW"),
        station: "dereth-testkit::cpu::net::scenario_a_burst_of_loss_ages_out_of_the_window",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.packet-loss.a-client-that-has-heard-nothing-reads-as-total-loss-until-the-first-reading",
        says: "Before the first reading has been taken the packet-loss line reads as complete \
               loss rather than as none, which is what the client starts it at; a link that has \
               simply never been touched contributes nothing rather than that figure, so the two \
               are different states and the line says which one the player is in.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P1-16-SENTINEL"),
        station: "dereth-testkit::dat::net::scenario_a_client_that_has_heard_nothing_reads_as_total_loss",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "link.packet-loss.counts-what-the-client-sent-as-well-as-what-it-received",
        says: "The packet-loss figure is twice the datagrams the two ends asked to have sent \
               again, over everything that crossed the link in both directions -- so the same \
               number of lost datagrams reads as less loss on a busier link, which is what a \
               proportion means.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P1-16-BOTH-WAYS"),
        station: "dereth-testkit::cpu::net::scenario_the_packet_loss_figure_counts_both_directions",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.packet-loss.the-line-always-carries-a-number-and-it-is-the-ping-that-can-be-unknown",
        says: "The packet-loss line on the link-status panel always shows a figure, to two \
               decimal places, whatever that figure is -- it is never shown as unknown. The line \
               above it, the round trip to the shard, is the one that genuinely can be unknown \
               and says so until the shard answers.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P1-16"),
        station: "dereth-testkit::dat::net::scenario_the_packet_loss_line_always_carries_a_number",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "link.packet-loss.what-the-panel-shows-is-the-links-own-figure-on-a-lossy-link-and-zero-on-a-clean-one",
        says: "The figure the panel shows a player is the link's own arithmetic and not a second \
               copy of it: a link really losing datagrams moves it off the starting figure to \
               something between none and all, and a clean link reads exactly none once the first \
               reading has landed.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P1-16-WIRED"),
        station: "dereth-testkit::dat::net::scenario_the_panel_shows_the_links_own_packet_loss_figure",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "link.reading.is-taken-every-two-seconds-and-the-counters-start-again-after-it",
        says: "The client takes a reading of the link every two seconds whether or not anything \
               arrived in between, counts it once and not twice, and starts its counters again \
               afterwards -- so a quiet stretch is a reading of nothing rather than no reading at \
               all, and it carries how long it has been since anything came.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P1-13-HEARTBEAT"),
        station: "dereth-testkit::cpu::net::scenario_a_link_reading_is_taken_every_two_seconds",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.referral-cookie.outlives-the-handshake-that-carried-it",
        says: "The cookie the shard sent while the connection was being made is kept with the \
               connection itself, so it is still there once the link is up -- which is the only \
               moment it is ever needed. The copy the handshake used is thrown away at that \
               point.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P4-7B"),
        station: "dereth-testkit::cpu::net::scenario_the_cookie_outlives_the_handshake",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.replay.every-recorded-client-datagram-is-reproduced-byte-for-byte",
        says: "Every datagram the recorded client sent in every recorded session is produced again \
               by this client in order and byte for byte, checksum included, even through a \
               heavily lossy session in which datagrams had to be sent again.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-REPLAY-REPLAY"),
        station: "dereth-client-net::cpu::net::replay::replay_every_recorded_capture",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.retransmit.a-datagram-lost-before-a-quiet-spell-is-recovered",
        says: "When the last datagram before a quiet spell is lost, the client's next periodic \
               packet shows the other end the gap, which it asks for, and the client sends it \
               again within a few seconds.",
        since: TOOLING,
        evidence: Evidence::Private("AC-EVID-NET-IDLE-LOSS"),
        station: "dereth-client-net::cpu::net::retransmit::a_datagram_lost_before_a_quiet_spell_is_recovered_by_the_next_periodic_packet",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.retransmit.a-lost-datagram-is-naked-and-resent",
        says: "When a datagram is lost on the way, the other end asks for that one sequence number \
               once, the client sends its saved copy again, and once everything has arrived nobody \
               asks again.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-O193-RETRANSMIT"),
        station: "dereth-client-net::cpu::net::retransmit::a_single_dropped_datagram_is_naked_and_resent",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.retransmit.a-reject-retransmit-ends-the-retry-and-keeps-the-key-stream",
        says: "A side that keeps asking for a lost datagram stops asking for good once it is told \
               the datagram cannot be sent again, instead of repeating the request until the link \
               times out.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-O193-RETRANSMIT-REJECT"),
        station: "dereth-client-net::cpu::net::retransmit::a_reject_retransmit_ends_the_peers_retry_loop",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.session-replay.every-recorded-client-blob-is-re-originated-byte-for-byte",
        says: "Every recorded session replays through the client with every shard message \
               delivered, and every message the recorded client sent is produced again by this \
               client byte for byte, including its action-order stamp; no recorded client message \
               is left that the client cannot produce.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-REPLAY-SESSION-REPLAY"),
        station: "dereth-client-net::cpu::net::corpus_conformance::replay_every_scenario",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.silent-shard.a-recorded-silence-ends-the-link-and-says-the-shard-died",
        says: "A shard that stops answering for longer than the client gives it ends the link, and \
               the player is told the shard died rather than left in a world that has quietly \
               stopped changing. The recordings this is read off are sessions where that really \
               happened, and the silence that ends them is the recording's own.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P1-110-SILENCE"),
        station: "dereth-testkit::cpu::net::scenario_a_recorded_silence_ends_the_link",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.silent-shard.logs-in-again-once-with-the-cookie-it-was-given",
        says: "When a shard that handed out a cookie stops answering for long enough, the client \
               drops that connection, tells the player the shard died, and builds exactly one \
               fresh login for the same shard carrying the same cookie -- counted as one attempt, \
               and, on a client that has only ever talked to this one shard, never actually sent.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P4-7B-SELF-REFERRAL"),
        station: "dereth-testkit::cpu::net::scenario_a_silent_shard_is_logged_into_again",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.silent-shard.with-no-cookie-is-an-ordinary-timeout",
        says: "A shard that handed out no cookie and then goes quiet is an ordinary lost \
               connection: the client queues no second login, keeps the connection in the state \
               the timeout left it in, and does not log itself off.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P4-7B-NO-COOKIE"),
        station: "dereth-testkit::cpu::net::scenario_a_silent_shard_with_no_cookie_just_drops",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.time-sync.a-client-running-fast-accuses-itself-once-per-sync-until-it-is-back-in-the-window",
        says: "When the shard's time sync finds the client's clock more than 60 seconds out, the \
               client first only notes the time; if it is still out more than 60 seconds later it \
               reports itself to the shard as running a speed hack, repeats that on every later \
               sync, and one sync back in tolerance clears it so the next lapse starts over.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P48-TIME-SYNC"),
        station: "dereth-client-net::cpu::net::time_sync_speed_check::the_accusation_repeats_until_a_sync_lands_inside_the_window",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.time-sync.the-periodic-sections-wait-for-the-next-packet-the-client-sends",
        says: "Every three seconds the client queues its time report and echo request, and they \
               wait, with any byte-count report, for the next packet it sends -- the two-second \
               acknowledgement or a data packet -- rather than going alone; when they go they \
               carry the time they are sent at.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-FLOW-PERIODIC-SECTIONS"),
        station: "dereth-transport::lib::flow::tests::the_periodic_sections_wait_for_an_acknowledgement_and_carry_the_send_time",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "link.world-view.an-all-zero-server-blob-is-refused-as-retail-refuses-it",
        says: "A world message from the shard that is nothing but zeros is refused and dropped as \
               a message nothing handles, without being held for any object, while a real position \
               update of the same size on the same channel is handled normally.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P1190-WORLD-VIEW"),
        station: "dereth-client-net::cpu::net::all_zero_blob::the_world_view_dispatcher_refuses_it_exactly_as_retail_does",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "net.dat-patch.a-broken-bulk-stream-is-declined-with-what-is-pending-and-completes-the-old-way",
        says: "A patch stream that breaks part way is declined, once what it brought is applied, with \
               exactly the records still pending, on the patch's own queue and split into several \
               declines when the list is long; those come the old way and the patch completes \
               with every record in the overlay.",
        since: THIS_CLIENT,
        divergence: "CD-bulk-patch",
        evidence: Evidence::Private("AC-EVID-BULK-PATCH-BROKEN-STREAM"),
        station: "dereth-client-runtime::lib::app::tests::bulk_patch::a_stream_that_breaks_is_declined_with_what_is_pending_and_the_patch_completes_the_old_way",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.a-bulk-stream-brings-every-record-and-tells-its-end-from-a-break",
        says: "A patch stream opens with its magic, version and token, then brings every record the \
               server sends, in order, and ends at a length of 0.",
        since: THIS_CLIENT,
        divergence: "CD-bulk-patch",
        evidence: Evidence::Private("AC-EVID-BULK-PATCH-STREAM"),
        station: "dereth-client-runtime::lib::bulk_patch::stream::tests::a_stream_brings_every_record_in_order_after_its_hello_then_ends",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "net.dat-patch.a-bulk-stream-can-bring-the-manifest-ahead-of-its-records",
        says: "A client that takes the world's manifest from the patch stream reads it there ahead \
               of the records, behind the patch's start. A stream that ends before the manifest is \
               whole is declined at once, and the manifest and the records come the old way; one \
               that breaks behind it is declined with the records still pending alone. The patch \
               completes each way.",
        since: THIS_CLIENT,
        divergence: "CD-bulk-patch",
        evidence: Evidence::Private("AC-EVID-BULK-PATCH-MANIFEST-STREAM"),
        station: "dereth-client-runtime::lib::app::tests::bulk_patch::a_stream_that_carries_the_manifest_completes_the_patch_wherever_it_breaks",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.a-bulk-stream-holds-a-bounded-number-of-bytes-for-the-frame-loop",
        says: "The records a patch stream has read and the frame loop has not yet applied are bounded \
               by their bytes: past the bound the stream waits, and goes on as they are applied.",
        since: THIS_CLIENT,
        divergence: "CD-bulk-patch",
        evidence: Evidence::Private("AC-EVID-BULK-PATCH-BOUNDED"),
        station: "dereth-client-runtime::lib::bulk_patch::stream::tests::a_stream_holds_no_more_bytes_than_its_bound_until_the_frame_loop_drains_them",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "net.dat-patch.a-bulk-stream-is-applied-a-frame-share-at-a-time",
        says: "A frame applies a patch stream's records only for its share of the frame, by the clock                it is given, and at least one, each told to the patch screen, so the client keeps                drawing the patch's progress while it is written.",
        since: THIS_CLIENT,
        divergence: "CD-bulk-patch",
        evidence: Evidence::Private("AC-EVID-BULK-PATCH-FRAME-SHARE"),
        station: "dereth-client-runtime::lib::app::tests::bulk_patch::a_streamed_patch_is_applied_a_frames_share_at_a_time",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.a-bulk-stream-is-held-up-while-it-waits-for-room-or-has-ended",
        says: "A patch stream is held up, bringing nothing more until records are taken from it, \
               while its reader waits for room and once it has ended, and not while records can \
               still come; how long it has been held up is counted by the caller's clock.",
        since: THIS_CLIENT,
        divergence: "CD-bulk-patch",
        evidence: Evidence::Private("AC-EVID-BULK-PATCH-HELD-UP"),
        station: "dereth-client-runtime::lib::bulk_patch::stream::tests::a_stream_is_held_up_while_its_reader_waits_for_room_and_once_it_has_ended",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "net.dat-patch.a-bulk-stream-nobody-answers-fails-so-the-patch-falls-back",
        says: "A patch stream whose port is refused, or that a firewall keeps from opening, fails at \
               once, so the patch comes the old way.",
        since: THIS_CLIENT,
        divergence: "CD-bulk-patch",
        evidence: Evidence::Private("AC-EVID-BULK-PATCH-REFUSED"),
        station: "dereth-client-runtime::lib::bulk_patch::stream::tests::a_stream_refused_or_blocked_fails_at_once",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "net.dat-patch.a-bulk-stream-the-client-stops-reading-closes",
        says: "A patch stream the client stops reading stops its reader and closes its connection.",
        since: THIS_CLIENT,
        divergence: "CD-bulk-patch",
        evidence: Evidence::Private("AC-EVID-BULK-PATCH-DROPPED"),
        station: "dereth-client-runtime::lib::bulk_patch::stream::tests::a_stream_dropped_by_the_client_stops_its_reader_and_closes_the_connection",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "net.dat-patch.a-bulk-stream-waits-for-the-manifest",
        says: "A patch stream's records that arrive before the world's manifest wait for it, and are                applied once it is in: the patch completes with every record in the world's overlay                and nothing refused, and the next login answers with the revision recorded.",
        since: THIS_CLIENT,
        divergence: "CD-bulk-patch",
        evidence: Evidence::Private("AC-EVID-BULK-PATCH-WAITS-FOR-MANIFEST"),
        station: "dereth-client-runtime::lib::app::tests::bulk_patch::a_streamed_patch_whose_manifest_comes_after_the_stream_waits_for_it_and_is_kept",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.a-bulk-stream-whose-manifest-never-comes-is-declined",
        says: "A patch stream that has brought all it can while the world's manifest has not come \
               waits a minute by the patch's clock, applying nothing, and a minute more after each \
               part of a manifest sent in parts, then is declined with every record still \
               pending; they come the old way and the patch completes.",
        since: THIS_CLIENT,
        divergence: "CD-bulk-patch",
        evidence: Evidence::Private("AC-EVID-BULK-PATCH-LOST-MANIFEST"),
        station: "dereth-client-runtime::lib::app::tests::bulk_patch::a_streamed_patch_whose_manifest_never_comes_is_declined_a_minute_after_the_stream_has_all_it_can_bring",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.a-deletion-the-manifest-names-hides-that-record-alone",
        says: "A deletion the world's overlay manifest names hides that one record, where a \
               shard's purge of the cell file takes a whole landblock; the installed file keeps it.",
        since: THIS_CLIENT,
        divergence: "CD-031",
        evidence: Evidence::Private("AC-EVID-DAT-OVERLAY-TOMBSTONES"),
        station: "dereth-client::dat::net::dat_patch_apply::a_deletion_the_manifest_names_hides_that_record_alone",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.a-downloaded-record-is-written-and-seen-after-reopen",
        says: "A data file the shard sends during the update exchange is written into that world's \
               overlay over the client's data files and is there, unchanged, when the files are \
               opened again afterwards with the overlay over them.",
        since: THIS_CLIENT,
        divergence: "CD-031",
        evidence: Evidence::Private("AC-EVID-P41B-DAT-PATCH"),
        station: "dereth-client::dat::net::dat_patch_apply::a_patched_record_survives_a_fresh_open",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.a-malformed-or-older-record-writes-nothing",
        says: "A downloaded data file that is malformed in any of several ways is refused and the \
               client's data files are left exactly as they were, not one byte changed.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P41B-DAT-PATCH-MALFORMED"),
        station: "dereth-client::dat::net::dat_patch_apply::a_malformed_record_is_refused_and_not_one_byte_is_written",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.a-manifest-sent-in-parts-is-joined-in-any-order",
        says: "A world's overlay manifest sent in parts is taken only once every part has come, in \
               whatever order, and is then the manifest it was cut from; a part naming an index \
               past its count is dropped.",
        since: THIS_CLIENT,
        divergence: "CD-031",
        evidence: Evidence::Private("AC-EVID-MANIFEST-PARTS"),
        station: "dereth-client-runtime::lib::ddd::tests::a_manifest_sent_in_parts_is_taken_once_every_part_has_come_in_any_order",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "net.dat-patch.a-manifests-deletions-are-written-once-whichever-comes-first",
        says: "The deletions a world's overlay manifest names are written once whether it comes \
               before the patch's start, after it, in parts on either side of it, or after the \
               patch's end; the client's end of a patch waits for the rest of a manifest sent in \
               parts, and one that comes after the end has the files read again.",
        since: THIS_CLIENT,
        divergence: "CD-031",
        evidence: Evidence::Private("AC-EVID-MANIFEST-LATE-DELETIONS"),
        station: "dereth-client-runtime::lib::ddd::tests::a_manifests_deletions_are_written_once_whichever_comes_first",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "net.dat-patch.a-patch-waits-a-minute-at-most-for-a-manifests-missing-parts",
        says: "The client's end of a patch waits for a world's overlay manifest that is still to \
               come, or for the rest of one sent in parts, a minute at most from the last part \
               that came; then the parts held are dropped, the end goes once, and the patch ends \
               without the manifest's checks and deletions.",
        since: THIS_CLIENT,
        divergence: "CD-031",
        evidence: Evidence::Private("AC-EVID-MANIFEST-PARTS-STALL"),
        station: "dereth-client-runtime::lib::ddd::tests::a_patch_waits_a_minute_at_most_for_the_rest_of_a_manifest_sent_in_parts",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "net.dat-patch.a-record-sent-in-parts-is-joined-in-any-order",
        says: "A record too long for one message, sent in parts, is taken only once every part \
               has come, in whatever order, and is then the record it was cut from, written as \
               one that came whole; a part naming an index past its count, or parts that make \
               another record than the one they name, are dropped.",
        since: THIS_CLIENT,
        divergence: "CD-031",
        evidence: Evidence::Private("AC-EVID-RECORD-PARTS"),
        station: "dereth-client-runtime::lib::ddd::tests::a_record_sent_in_parts_is_taken_whole_once_every_part_has_come_in_any_order",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "net.dat-patch.a-record-that-cannot-be-saved-ends-the-game",
        says: "A data record the update sends that the client cannot save (no data file is open \
               for it, its version is 0, or writing it fails, as when the disk is full) ends the \
               game: the player is told \"Failed to save data. Out of disk space? The game will \
               now end.\" and the client closes, writing nothing after it. A record that is saved \
               ends nothing, and the last one the patch waits for ends the patch.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-DDD-FAILED-SAVE"),
        station: "dereth-client-runtime::lib::app::tests::a_record_that_cannot_be_saved_ends_the_run_with_string_207",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.a-record-the-client-cannot-read-ends-the-game",
        says: "A data record the update sends that the client cannot read (its payload is shorter \
               or longer than it says, its compressed flag is neither 0 nor 1, or, sent in parts, \
               its parts make another record or none) ends the game: the player is told \"This \
               world sent data the game can't read. The game will now end.\" and the client \
               closes, writing nothing after it. The records of a world whose overlay the client \
               refused end nothing: the refusal ends the session.",
        since: THIS_CLIENT,
        divergence: "CD-unreadable-update-ends-the-game",
        evidence: Evidence::Private("AC-EVID-DDD-UNREADABLE-ENDS"),
        station: "dereth-client-runtime::lib::app::tests::refused_records::a_record_the_client_cannot_read_ends_the_run_in_its_own_words",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.a-record-the-client-will-not-write-ends-the-game",
        says: "A data record the update sends that the original would have saved but this client \
               will not write (its compressed data does not inflate, it belongs in another data \
               file, it is one of the overlay's own records, its version is too large, or its \
               bytes are not the ones the world's overlay manifest names) ends the game the same \
               way: the player is told \"This world sent data the game can't read. The game will \
               now end.\" and the client closes, writing nothing after it.",
        since: THIS_CLIENT,
        divergence: "CD-refused-update-ends-the-game",
        evidence: Evidence::Private("AC-EVID-DDD-REFUSED-ENDS"),
        station: "dereth-client-runtime::lib::app::tests::refused_records::a_record_the_client_will_not_write_ends_the_run_in_its_own_words",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.a-record-the-manifest-does-not-name-is-refused",
        says: "With the world's overlay manifest in hand, a downloaded record whose bytes are not \
               the ones the manifest names is refused and not written, and the one it names is.",
        since: THIS_CLIENT,
        divergence: "CD-031",
        evidence: Evidence::Private("AC-EVID-DAT-OVERLAY-HASHES"),
        station: "dereth-client::dat::net::dat_patch_apply::a_record_whose_bytes_are_not_the_manifests_is_refused",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.a-relays-patch-fills-the-bar-once-as-it-comes",
        says: "When a relay says how much of a patch it has still to receive, the update bar \
               starts at that size, fills as the rest comes in and never goes back; the relay \
               handing the patch over afterwards does not start it again. A patch nobody \
               announced fills the bar as its records are saved.",
        since: THIS_CLIENT,
        divergence: "CD-031",
        evidence: Evidence::Private("AC-EVID-RELAY-PATCH-PROGRESS"),
        station: "dereth-client-runtime::lib::app::tests::relayed_patch::a_patch_a_relay_is_still_receiving_fills_the_bar_as_it_comes_and_only_once",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.a-server-that-never-offers-a-stream-sees-only-the-flag",
        says: "A server that never offers a patch stream (ACE as recorded, GDLE, an Empyrean with the \
               stream off or from before it) patches a client that asks for one exactly as it \
               patches one that does not: what the client sends differs by the flag alone, the \
               patch ends the same, and no stream is opened.",
        since: THIS_CLIENT,
        divergence: "CD-bulk-patch",
        evidence: Evidence::Private("AC-EVID-BULK-PATCH-NEVER-OFFERED"),
        station: "dereth-client-runtime::lib::app::tests::bulk_patch::a_server_that_never_offers_a_stream_sees_only_the_flag_and_patches_as_before",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.a-world-sized-manifest-arrives-and-the-patch-ends",
        says: "A world's overlay manifest as long as a whole converted world's, past eight \
               megabytes, still reaches the client: the streamed patch waiting on it is applied \
               and ends, the patch screen gives way to character select, and a client told to \
               enter the world goes on to ask to.",
        since: THIS_CLIENT,
        divergence: "CD-bulk-patch",
        evidence: Evidence::Private("AC-EVID-BULK-PATCH-WORLD-MANIFEST"),
        station: "dereth-client::dat::login::world_sized_patch::a_world_sized_patch_ends_and_the_client_goes_on_to_character_select_and_into_the_world",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.an-offer-not-asked-for-or-unusable-is-declined-whole",
        says: "A patch stream offered when the client did not ask (--no-bulk-patch, the browser), or \
               naming no port it can reach, is declined whole at once; a second offer while one is \
               read is left; an offer that does not read is dropped and the patch goes on.",
        since: THIS_CLIENT,
        divergence: "CD-bulk-patch",
        evidence: Evidence::Private("AC-EVID-BULK-PATCH-DECLINED"),
        station: "dereth-client-runtime::lib::app::tests::bulk_patch::an_offer_not_asked_for_or_unusable_is_declined_whole_and_a_malformed_one_is_dropped",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.an-overlay-made-for-other-files-is-thrown-away-and-patched-afresh",
        says: "A world's overlay is only ever read over the data files it was made against. When \
               the files in use are others (another set chosen for the world, or the same set \
               downloaded again), the overlay the client kept for the world is thrown away \
               unread, before the client connects or as soon as the world is named, and the \
               world is not refused: the client answers the update question with its files as \
               installed, and the world patches them afresh. Changed back, the same happens the \
               other way.",
        since: THIS_CLIENT,
        divergence: "CD-031",
        evidence: Evidence::Private("AC-EVID-DAT-OVERLAY-OTHER-BASE"),
        station: "dereth-client-runtime::lib::world_overlay::tests::a_worlds_overlay_is_thrown_away_when_its_files_change_and_the_world_patches_them_afresh",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "net.dat-patch.an-overlay-the-client-cannot-take-is-refused-and-nothing-is-written",
        says: "A world's overlay is refused and reported, and nothing of it is written, when the \
               world's manifest names another base than the data file the client holds, when \
               the world is on the player's overlay blocklist, when its folder holds another \
               world's overlay or cannot be read, or when a record is not the one the manifest \
               names. The world is not played: refused when the client starts, it is never \
               connected to; refused during the update exchange, the session ends there, before \
               the character list, and no character goes in. The player is told why, as for any \
               session's end.",
        since: THIS_CLIENT,
        divergence: "CD-031",
        evidence: Evidence::Private("AC-EVID-DAT-OVERLAY-REFUSALS"),
        station: "dereth-client::dat::net::dat_patch_apply::an_overlay_made_against_another_base_or_for_a_blocked_or_other_world_is_refused",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.each-world-a-server-serves-keeps-its-own-folder",
        says: "A client keeping a folder for a server keeps one in it for each world the server \
               serves, starts on the folder of the world the server served last, and names that \
               world when it answers the update question. A world that names itself as another \
               is read and written in its own folder from then on, made when it is new, and the \
               client answers the server's second question from it, so going back to a world \
               sends nothing it already has; a server that patches it as the world the answer \
               named is refused. The folder an earlier client kept for the server, holding one \
               world's overlay, becomes that world's folder.",
        since: THIS_CLIENT,
        divergence: "CD-031",
        evidence: Evidence::Private("AC-EVID-DAT-OVERLAY-EACH-WORLD"),
        station: "dereth-client-runtime::lib::app::tests::world_refusal::a_world_naming_itself_as_another_is_read_and_answered_for_from_its_own_folder",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.every-view-reads-the-patched-records",
        says: "When the update exchange ends having changed the data files, everything the client \
               had read from them before is let go and read again: an interface already built \
               over the files draws a picture the shard sent, not the one the files held before.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-DDD-PATCH-REREAD"),
        station: "dereth-client-shell::lib::front_end::patch_reread_tests::the_classic_interface_draws_a_portal_record_patched_after_it_was_built",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.every-way-a-bulk-stream-fails-is-a-failure-the-patch-falls-back-from",
        says: "A patch stream cut part way, closed early or at once, carrying a record too large or a \
               length its body does not fill, stalled, or trickling, fails, keeping the records that \
               came before, so the rest come the old way.",
        since: THIS_CLIENT,
        divergence: "CD-bulk-patch",
        evidence: Evidence::Private("AC-EVID-BULK-PATCH-FAILURES"),
        station: "dereth-client-runtime::lib::bulk_patch::stream::tests::every_way_a_stream_can_fail_ends_it_as_failed_with_what_came_before",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "net.dat-patch.known-objects-stand-in-the-world-built-again",
        says: "A data patch that ends while the player is in the world takes nothing out of it: \
               where the world is built again from the patched files, every object the client \
               knows stands in it as the server last said, an open door still open, and the \
               player keeps their stance.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-PATCH-KNOWN-OBJECTS"),
        station: "dereth-client-runtime::lib::app::tests::patch_objects::every_known_object_stands_in_the_world_built_again_after_a_patch",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.records-that-come-one-at-a-time-are-applied-a-frame-share-at-a-time",
        says: "Records that come as update messages wait for the frame's share of the patch: a \
               frame applies them only for its share, by the clock it is given, and at least one, \
               each told to the patch screen, and the end request goes once the last is applied; \
               another of the patch's messages that comes while records wait has them all \
               applied first.",
        since: THIS_CLIENT,
        divergence: "CD-031",
        evidence: Evidence::Private("AC-EVID-RECORDS-FRAME-SHARE"),
        station: "dereth-client-runtime::lib::app::tests::bulk_patch::records_that_come_one_at_a_time_are_applied_a_frames_share_at_a_time",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.the-iteration-list-counts-as-delivered",
        says: "When the shard sends its copy of a data file's version list during an update, the \
               client counts it as delivered so the update can finish, but keeps its own list plus \
               the new version rather than writing the shard's copy.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-P41B-DAT-PATCH-ITERATION"),
        station: "dereth-client::dat::net::dat_patch_apply::the_servers_iteration_list_counts_as_delivered_and_is_not_written",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.dat-patch.the-overlay-extension-is-offered-only-with-an-overlay-kept",
        says: "The client answers the shard's update question with the overlay extension, and the \
               base files it holds, only when it keeps an overlay folder for the world (on disk, \
               or in a browser's own storage); a client that keeps none answers with neither, \
               and what it writes into a folder its host keeps is read over the data files at \
               the next open.",
        since: THIS_CLIENT,
        divergence: "CD-031",
        evidence: Evidence::Private("AC-EVID-WEB-OVERLAY"),
        station: "dereth-client-runtime::lib::world_overlay::tests::a_host_kept_overlay_folder_is_written_and_laid_and_only_a_run_keeping_one_offers_the_extension",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "net.dat-patch.the-owners-client-directory-is-never-written",
        says: "Downloaded data never goes into the installed data files: it is written to the \
               world's overlay folder, the installed files are byte for byte as they were, the \
               data folder is never taken as an overlay folder, and a client with no overlay \
               folder writes nothing and says so.",
        since: THIS_CLIENT,
        divergence: "CD-031",
        evidence: Evidence::Private("AC-EVID-P41B-DAT-PATCH-OWNERS"),
        station: "dereth-client::dat::net::dat_patch_apply::a_patch_never_writes_the_installed_files",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.game-actions.every-retail-action-is-reproduced-byte-for-byte",
        says: "Every game action the recorded retail clients sent that this client also sends -- \
               uses, inventory moves, combat mode changes, targeted melee attacks, wields and the \
               rest -- comes out byte for byte the same, on the same ordered queue, differing only \
               in the running action number.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-INTERACTION-GAME-ACTIONS"),
        station: "dereth-client::gpu::net::game_action_wire::every_retail_game_action_is_reproduced_byte_for_byte",
        tier: Tier::Gpu,
    },
    behaviour! {
        id: "net.player-count.a-count-that-cannot-be-so-is-not-passed-on",
        says: "A count below zero, above a maximum the world names, or zero with no maximum, is no count, and is not passed \
               on to the hub.",
        since: THIS_CLIENT,
        divergence: "CD-reports-player-count",
        evidence: Evidence::Private("AC-EVID-PLAYER-COUNT-INVALID"),
        station: "dereth-client-runtime::lib::app::session::world_players_tests::a_count_below_zero_or_over_the_worlds_maximum_is_no_count",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "net.player-count.a-login-tells-the-hub-the-worlds-count-and-nothing-else",
        says: "A login tells the Dereth Network's hub the world's address and port and the count the \
               world said, and nothing else: no account, no character and no id of this client.",
        since: THIS_CLIENT,
        divergence: "CD-reports-player-count",
        evidence: Evidence::Private("AC-EVID-PLAYER-COUNT-WHAT-IT-SAYS"),
        station: "dereth-client::lib::player_count::tests::a_report_says_the_worlds_address_and_the_count_and_nothing_else",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "net.player-count.a-report-that-fails-is-forgotten",
        says: "A hub that is gone or refuses a report is nobody's concern: the report ends, with \
               nothing shown and nothing retried.",
        since: THIS_CLIENT,
        divergence: "CD-reports-player-count",
        evidence: Evidence::Private("AC-EVID-PLAYER-COUNT-FAILS"),
        station: "dereth-client::lib::player_count::tests::a_hub_that_is_gone_or_refuses_is_nobodys_concern",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "net.player-count.a-world-on-a-private-network-is-never-reported",
        says: "A world on this computer or a private network is never reported under its own address.",
        since: THIS_CLIENT,
        divergence: "CD-reports-player-count",
        evidence: Evidence::Private("AC-EVID-PLAYER-COUNT-PRIVATE"),
        station: "dereth-client::lib::player_count::tests::only_a_world_on_the_internet_is_reported_under_its_own_address",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "net.player-count.the-count-a-world-gives-at-login-is-passed-on",
        says: "The count a world gives at login reaches what listens for it once, from a whole \
               recorded login through the client's own endpoint.",
        since: THIS_CLIENT,
        divergence: "CD-reports-player-count",
        evidence: Evidence::Private("AC-EVID-PLAYER-COUNT-PASSED-ON"),
        station: "dereth-testkit::dat::login::scenario_the_count_a_world_gives_at_login_is_passed_on",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.plugin-audit.with-no-plugins-the-answer-is-that-no-third-party-interface-is-in-use",
        says: "When the server asks which plugins are running and none is, the client answers \
               that no third-party interface is in use; asked about one plugin by name, it \
               answers that it failed, with the name it was asked and Unknown for the author, \
               the email and the web page.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-PLUGIN-AUDIT-NOT-IN-USE"),
        station: "dereth-testkit::cpu::net::scenario_with_no_plugins_the_audit_says_no_third_party_interface_is_in_use",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "net.socket.the-receive-buffer-asked-for-is-four-mebibytes",
        says: "The client asks its network stack for a 4 MiB receive buffer, settling on the \
               largest size the stack grants up to that.",
        since: THIS_CLIENT,
        divergence: "CD-larger-receive-buffer",
        evidence: Evidence::Private("AC-EVID-RECEIVE-BUFFER-4-MIB"),
        station: "dereth-client-net::lib::socket::tests::the_receive_buffer_search_asks_for_4_mib",
        tier: Tier::Cpu,
    },
    behaviour! {
        id: "net.world-lists.a-server-that-publishes-no-lists-sees-only-the-flag",
        says: "A server that never says it publishes its portals and places (ACE as recorded, \
               GDLE, an Empyrean that publishes none or from before it could) sees one more flag \
               in the client's answer and nothing else: the client asks it nothing and keeps \
               nothing.",
        since: THIS_CLIENT,
        divergence: "CD-world-lists",
        evidence: Evidence::Private("AC-EVID-WORLD-LISTS-NEVER-OFFERED"),
        station: "dereth-client-runtime::lib::app::tests::world_lists::a_server_that_never_offers_its_lists_sees_only_the_flag",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "net.world-lists.the-lists-a-server-publishes-are-read-once-and-kept",
        says: "The portals and places a world publishes are asked for once the world has named \
               itself and its data patch is over, a part at a time, and taken in for the routes \
               and the maps; the next time, the client names the copies it kept and is sent \
               neither again.",
        since: THIS_CLIENT,
        divergence: "CD-world-lists",
        evidence: Evidence::Private("AC-EVID-WORLD-LISTS-READ-AND-KEPT"),
        station: "dereth-client-runtime::lib::app::tests::world_lists::the_lists_a_server_publishes_are_read_into_the_travel_and_kept_until_they_change",
        tier: Tier::Dat,
    },
    behaviour! {
        id: "objects.ordered-replies.every-recorded-reply-reaches-a-consumer",
        says: "Every kind of ordered reply this client has a receiver for is carried by the recordings and is \
               handed to that receiver, and between them the receivers take the great majority of the ordered \
               traffic the recorded shards sent rather than a handful of rare messages.",
        since: RETAIL,
        evidence: Evidence::Private("AC-EVID-O135"),
        station: "dereth-testkit::cpu::objects::scenario_every_recorded_reply_reaches_a_consumer",
        tier: Tier::Cpu,
    },
];
