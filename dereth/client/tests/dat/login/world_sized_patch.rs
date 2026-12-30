//! A data patch as large as a whole converted world's, taken by the modern interface at login: the
//! world's overlay manifest (`0xF7EC`) runs past eight megabytes, the records come as a patch stream,
//! and the patch still ends, so the patch screen gives way to the intro and character select, and a
//! client told to enter the world (`--enter-world`) goes on to ask to.
//!
//! Fixture: the retail dats and a headless desktop `App` with its UI, its link a socket-free
//! endpoint fed whole datagrams (the handshake, then each message cut into 448-byte fragments) by
//! a stand-in server that answers as Empyrean does: `0xF7EA` only after the client's own. The
//! stream's records come from a stand-in on a loopback port of the system's choosing. The frames
//! run on the headless fixed-step clock; the only wait is for the stream's thread, guarded.

use crate::common::client_dir;

use dereth_client::app::App;
use dereth_client_runtime::config::Config;
use dereth_client_runtime::net::ClientNetwork;
use dereth_protocol::admin::{
    DddBeginDdd, DddBulkOffer, DddData, DddEndDdd, DddInterrogation, DddInterrogationResponse,
    DddOverlayManifest, OverlayFileManifest, OverlayRecord, PatchRevision,
};
use dereth_protocol::login::{CharacterIdentity, LoginCharacterSet, LoginSendEnterWorldRequest};
use dereth_protocol::Message as _;
use dereth_ui::framework::mode;

/// Queue 9 carries the login replies, queue 5 the data patch.
const UI_QUEUE: u16 = 9;
const DATABASE_QUEUE: u16 = 5;
/// The bytes one fragment carries.
const FRAGMENT: usize = 448;
/// The first of the pictures the test's world adds.
const FIRST: u32 = 0x0600_E000;
/// The records a converted world's manifest names besides the ones this patch brings: enough to
/// take the manifest past eight megabytes, as a whole world's does.
const WORLD_RECORDS: u32 = 200_000;
/// A guard against a hang, never the expected time: frames for one step of the login.
const FRAMES: usize = 3_000;
/// A guard against a hang while the stream's thread reads.
const GUARD: std::time::Duration = std::time::Duration::from_secs(60);

/// The server's end of a socket-free link.
struct Shard {
    crypto: dereth_transport::CryptoSystem,
    sequence: u32,
    blob: u32,
    from: std::net::SocketAddr,
}

impl Shard {
    /// Attach the link and complete the handshake: the connect request, then a first ordinary
    /// datagram.
    fn attach(app: &mut App) -> Self {
        let net = ClientNetwork::new("127.0.0.1:19000", 7304, "builder", "unused", 0)
            .expect("a socket-free endpoint");
        app.attach_replay_network(net)
            .expect("a headless App with no link");
        let mut shard = Self {
            crypto: dereth_transport::CryptoSystem::new(0xDEAD_BEEF),
            sequence: 1,
            blob: 0,
            from: "127.0.0.1:19000".parse().expect("the peer address"),
        };
        let mut packet = dereth_transport::OutPacket::new(shard.header(0));
        packet
            .add_optional_header(
                dereth_transport::wire::PacketFlags::CONNECT_REQUEST,
                dereth_transport::conn::ConnectRequest {
                    server_time: 0.0,
                    cookie: 0,
                    net_id: 0,
                    outgoing_seed: 0xDEAD_BEEF,
                    incoming_seed: 0x1234_5678,
                }
                .to_bytes()
                .to_vec(),
            )
            .expect("one optional header");
        shard.feed(app, &packet.serialize(None).expect("a packet"));
        shard.sequence += 1;
        let mut packet = dereth_transport::OutPacket::new(shard.header(shard.sequence));
        packet
            .add_optional_header(
                dereth_transport::wire::PacketFlags::ECHO_REQUEST,
                0f32.to_le_bytes().to_vec(),
            )
            .expect("one optional header");
        let raw = packet
            .serialize(Some(shard.crypto.next()))
            .expect("a packet");
        shard.feed(app, &raw);
        assert_eq!(
            app.replay_network_mut().expect("the endpoint").status(),
            dereth_client_runtime::net::LinkStatus::Connected,
            "the link is up"
        );
        app.replay_network_mut()
            .expect("the endpoint")
            .session
            .keep_sent(true);
        shard
    }

    fn header(&self, seq_id: u32) -> dereth_transport::ProtoHeader {
        dereth_transport::ProtoHeader {
            seq_id,
            rec_id: 0xB,
            interval: 0x100,
            iteration: 1,
            ..Default::default()
        }
    }

    fn feed(&self, app: &mut App, raw: &[u8]) {
        let now = dereth_primitives::LocalTime(app.clock().local_time);
        app.replay_network_mut()
            .expect("the endpoint")
            .feed(raw, self.from, now);
    }

    /// `message` on `queue`, one fragment a datagram.
    fn send<M: dereth_protocol::Message>(&mut self, app: &mut App, queue: u16, message: &M) {
        let bytes = dereth_protocol::write_blob(message).expect("the message encodes");
        self.blob += 1;
        let count = u16::try_from(bytes.len().div_ceil(FRAGMENT)).expect("the wire can say it");
        for (i, part) in bytes.chunks(FRAGMENT).enumerate() {
            self.sequence += 1;
            let mut packet = dereth_transport::OutPacket::new(self.header(self.sequence));
            packet
                .add_fragment(dereth_transport::Fragment::new(
                    dereth_transport::FragmentHeader {
                        blob_id_low: self.blob,
                        blob_id_high: 0x8000_0000,
                        num_frags: count,
                        blob_frag_size: 0,
                        blob_num: u16::try_from(i).expect("within the count"),
                        queue_id: queue,
                    },
                    part.to_vec(),
                ))
                .expect("one fragment fits");
            let raw = packet
                .serialize(Some(self.crypto.next()))
                .expect("the envelope serialises");
            self.feed(app, &raw);
        }
    }
}

/// The opcodes the client has sent since the last call.
fn sent(app: &mut App) -> Vec<u32> {
    app.replay_network_mut()
        .expect("the endpoint")
        .session
        .take_sent()
        .iter()
        .map(|b| u32::from_le_bytes(b[..4].try_into().expect("an opcode")))
        .collect()
}

/// Frames until `done`, keeping what the client sent; false when the guard ran out first.
fn frames_until(
    app: &mut App,
    out: &mut Vec<u32>,
    mut done: impl FnMut(&mut App, &[u32]) -> bool,
) -> bool {
    for _ in 0..FRAMES {
        if done(app, out) {
            return true;
        }
        assert!(app.frame(), "the client keeps running");
        out.extend(sent(app));
    }
    done(app, out)
}

/// The patch the stand-in server sends: three new pictures, and a manifest that names them among
/// a whole world's records.
fn world(app: &App) -> (DddOverlayManifest, DddBeginDdd, Vec<DddData>) {
    let store = std::sync::Arc::clone(&app.store);
    let records: Vec<DddData> = (0..3u32)
        .map(|i| {
            let data = vec![u8::try_from(i).expect("small"); 64 + i as usize];
            DddData {
                dat_file_type: 0,
                dat_file_id: 1,
                resource_type: 6,
                resource_id: FIRST + i,
                iteration: 1,
                compressed: 0,
                version: 1,
                data_size: u32::try_from(data.len() + 4).expect("small"),
                data,
            }
        })
        .collect();
    let named = records.iter().map(|d| OverlayRecord {
        id: d.resource_id,
        iteration: 1,
        size: u32::try_from(d.data.len()).expect("small"),
        sha256: dereth_dat::overlay::record_hash(&d.data),
    });
    let rest = (0..WORLD_RECORDS).map(|i| OverlayRecord {
        id: 0x0100_0000 + i,
        iteration: 1,
        size: 100,
        sha256: [7; 32],
    });
    let manifest = DddOverlayManifest {
        world_key: "a whole world".into(),
        total_bytes: 0,
        files: vec![OverlayFileManifest {
            dat_file_type: 0,
            dat_file_id: 1,
            base_name: "client_portal.dat".into(),
            base_fingerprint: dereth_dat::overlay::fingerprint(store.portal()),
            base_records: None,
            base_iterations: 0,
            exact_iterations: false,
            revisions: Vec::new(),
            records: named.chain(rest).collect(),
            tombstones: Vec::new(),
        }],
        part: None,
    };
    let next = dereth_dat::overlay::base_iterations(store.portal())
        .last()
        .copied()
        .unwrap_or(0)
        + 1;
    let begin = DddBeginDdd {
        data_expected: 4096,
        revisions: vec![PatchRevision {
            dat_file_type: 0,
            dat_file_id: 1,
            iteration: next,
            ids_to_download: records.iter().map(|d| d.resource_id).collect(),
            ids_to_purge: Vec::new(),
        }],
    };
    (manifest, begin, records)
}

/// What one login through a world-sized patch came to.
struct Login {
    /// The client answered the patch with its own `0xF7EA`.
    patch_ended: bool,
    /// The patch screen gave way to character select.
    character_select: bool,
    /// `0xF7C8 Login_SendEnterWorldRequest` went out.
    asked_to_enter: bool,
}

/// Log in to the stand-in server and take its patch, with or without `--enter-world`.
fn log_in_through_a_world_sized_patch(enter_world: bool) -> Login {
    use std::io::{Read, Write};
    let scratch =
        dereth_dat::testing::ScratchDir::new("world-sized-patch").expect("a scratch directory");
    let mut app = crate::common::sim_app::new(Config {
        headless: true,
        sound: false,
        ui: true,
        world: false,
        connect: false,
        enter_world,
        start_char: "Builder".into(),
        account: "builder".into(),
        overlay_dat_dir: Some(scratch.path().join("overlay")),
        preferences_file: scratch.path().join("prefs.ini"),
        dat_dir: client_dir(),
        ..Default::default()
    })
    .expect("the application comes up headless");
    app.start_shell().expect("the UI shell comes up");
    let mut shard = Shard::attach(&mut app);
    let mut out = Vec::new();

    // `0xF658`, then the server asks what the client has.
    let identity = |gid: u32, name: &str| CharacterIdentity {
        gid: dereth_primitives::ObjectId(gid),
        name: name.into(),
        seconds_greyed_out: 0,
    };
    shard.send(
        &mut app,
        UI_QUEUE,
        &LoginCharacterSet {
            characters: vec![
                identity(0x5000_0001, "Other"),
                identity(0x5000_0002, "Builder"),
            ],
            account: "builder".into(),
            num_allowed_characters: 5,
            ..LoginCharacterSet::default()
        },
    );
    shard.send(&mut app, DATABASE_QUEUE, &DddInterrogation::default());
    let answered = frames_until(&mut app, &mut out, |_, out| {
        out.contains(&DddInterrogationResponse::OPCODE.0)
    });
    assert!(answered, "the client answers the interrogation");

    // The manifest, the patch's begin, and its records offered as a stream.
    let (manifest, begin, records) = world(&app);
    assert!(
        dereth_protocol::write_blob(&manifest)
            .expect("the manifest encodes")
            .len()
            > 8 * 1024 * 1024,
        "a whole world's manifest is longer than eight megabytes"
    );
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let port = listener.local_addr().expect("its address").port();
    let stream: Vec<Vec<u8>> = records
        .iter()
        .map(|d| {
            let body = dereth_protocol::write_body(d).expect("the record encodes");
            let mut f = u32::try_from(body.len())
                .expect("small")
                .to_le_bytes()
                .to_vec();
            f.extend_from_slice(&body);
            f
        })
        .collect();
    let server = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().expect("the client connects");
        let mut hello = [0u8; 24];
        s.read_exact(&mut hello).expect("its hello");
        for f in &stream {
            s.write_all(f).expect("a record");
        }
        s.write_all(&0u32.to_le_bytes()).expect("the end");
    });
    shard.send(&mut app, DATABASE_QUEUE, &manifest);
    shard.send(&mut app, DATABASE_QUEUE, &begin);
    shard.send(
        &mut app,
        DATABASE_QUEUE,
        &DddBulkOffer {
            port: u32::from(port),
            token: [5; 16],
            records: u32::try_from(records.len()).expect("small"),
            bytes: 0,
            ..DddBulkOffer::default()
        },
    );
    let streaming = frames_until(&mut app, &mut out, |app, _| app.bulk.is_some());
    assert!(streaming, "the client takes the stream");
    server.join().expect("the stand-in sent its records");

    // The client ends the patch once it has applied every record; the server answers.
    let mut patch_ended = false;
    for _ in 0..FRAMES {
        if let Some(stream) = app.bulk.as_mut() {
            stream.wait(GUARD);
        }
        assert!(app.frame(), "the client keeps running");
        out.extend(sent(&mut app));
        if out.contains(&DddEndDdd::OPCODE.0) {
            patch_ended = true;
            break;
        }
    }
    if patch_ended {
        shard.send(&mut app, DATABASE_QUEUE, &DddEndDdd);
    }

    let character_select = frames_until(&mut app, &mut out, |app, _| {
        app.ui().and_then(|u| u.flow.current_mode()) == Some(mode::CHARACTER_MANAGEMENT)
    });
    let asked_to_enter = enter_world
        && frames_until(&mut app, &mut out, |_, out| {
            out.contains(&LoginSendEnterWorldRequest::OPCODE.0)
        });
    let _cleanup = app.shutdown();
    Login {
        patch_ended,
        character_select,
        asked_to_enter,
    }
}

/// Behaviour: net.dat-patch.a-world-sized-manifest-arrives-and-the-patch-ends
#[test]
fn a_world_sized_patch_ends_and_the_client_goes_on_to_character_select_and_into_the_world() {
    let player = log_in_through_a_world_sized_patch(false);
    assert!(
        player.patch_ended,
        "the patch ends: the client answers with 0xF7EA"
    );
    assert!(
        player.character_select,
        "the patch screen gives way to character select"
    );
    assert!(!player.asked_to_enter, "nothing enters the world unasked");

    let scripted = log_in_through_a_world_sized_patch(true);
    assert!(scripted.patch_ended, "the scripted client's patch ends too");
    assert!(
        scripted.character_select,
        "the scripted client reaches character select"
    );
    assert!(
        scripted.asked_to_enter,
        "--enter-world goes on to ask to enter the world (0xF7C8)"
    );
}
