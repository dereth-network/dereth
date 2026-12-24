//! A client logged in to the world at Holtburg by a peer with no socket.
//!
//! Behaviour: none (shared fixture)

use dereth_client::app::App;
use dereth_client_runtime::net::ClientNetwork;
use dereth_client_runtime::scene::SceneConfig;
use dereth_primitives::ObjectId;
use dereth_protocol::login::{LoginEnterGameServerReady, LoginPlayerDescription};
use dereth_protocol::objects::{ItemCreateObject, LoginCreatePlayer, ObjectCreatePayload};
use dereth_protocol::types::physicsdesc::flags;
use dereth_protocol::types::PositionWire;
use dereth_protocol::Message;
use dereth_ui::framework::mode;

/// Holtburg, and the player put there.
const CELL: u32 = 0xA9B4_001D;
const POS: (f32, f32, f32) = (60.0, 80.0, 42.0);
pub const PLAYER: ObjectId = ObjectId(0x5000_0001);
/// The most bytes of a message one packet's fragment carries.
const MAX_FRAGMENT: usize = 448;
const UI_QUEUE: u16 = 9;
const SMARTBOX_QUEUE: u16 = 10;

/// The socket-free peer, in the shape `panels/character_options.rs` logs in with: the server's side
/// of the connection.
#[derive(Debug)]
pub struct Peer {
    crypto: dereth_transport::CryptoSystem,
    sequence: u32,
    blob: u32,
    player: ObjectId,
    /// How many of the player's events were sent: each carries the next number.
    events: u32,
}

impl Peer {
    fn new(player: ObjectId) -> (Self, ClientNetwork) {
        let mut net = ClientNetwork::new("127.0.0.1:19000", 7304, "p165", "unused", 0)
            .expect("a socket-free network client");
        net.session.transport.add_connection(
            0xB,
            0,
            1,
            0xDEAD_BEEF,
            0x1234_5678,
            Some("127.0.0.1:19000".parse().expect("a literal address")),
        );
        (
            Self {
                crypto: dereth_transport::CryptoSystem::new(0xDEAD_BEEF),
                sequence: 1,
                blob: 0,
                player,
                events: 0,
            },
            net,
        )
    }

    /// A message about the world, with its opcode in front.
    pub fn world(&mut self, app: &mut App, message: &impl Message) {
        let bytes = dereth_protocol::write_blob(message).expect("the message encodes");
        self.send(app, SMARTBOX_QUEUE, bytes);
    }

    /// A message for the interface, with its opcode in front.
    pub fn interface(&mut self, app: &mut App, message: &impl Message) {
        let bytes = dereth_protocol::write_blob(message).expect("the message encodes");
        self.send(app, UI_QUEUE, bytes);
    }

    /// An event of the player's own, in the envelope that carries those.
    pub fn event<M: Message>(&mut self, app: &mut App, event: &M) {
        let mut bytes = 0xF7B0_u32.to_le_bytes().to_vec();
        bytes.extend_from_slice(&self.player.0.to_le_bytes());
        self.events += 1;
        bytes.extend_from_slice(&self.events.to_le_bytes());
        bytes.extend_from_slice(&M::OPCODE.0.to_le_bytes());
        bytes.extend_from_slice(&dereth_protocol::write_body(event).expect("the event encodes"));
        self.send(app, UI_QUEUE, bytes);
    }

    fn send(&mut self, app: &mut App, queue: u16, bytes: Vec<u8>) {
        self.blob += 1;
        let parts = bytes.chunks(MAX_FRAGMENT);
        let count = u16::try_from(parts.len()).expect("a message of few parts");
        for (part, data) in (0..).zip(parts) {
            self.send_part(app, queue, (part, count), data.to_vec());
        }
    }

    fn send_part(&mut self, app: &mut App, queue: u16, (part, of): (u16, u16), bytes: Vec<u8>) {
        self.sequence += 1;
        let mut packet = dereth_transport::OutPacket::new(dereth_transport::ProtoHeader {
            seq_id: self.sequence,
            rec_id: 0xB,
            interval: 0x100,
            iteration: 1,
            ..Default::default()
        });
        packet
            .add_fragment(dereth_transport::Fragment::new(
                dereth_transport::FragmentHeader {
                    blob_id_low: self.blob,
                    blob_id_high: 0x8000_0000,
                    num_frags: of,
                    blob_frag_size: 0,
                    blob_num: part,
                    queue_id: queue,
                },
                bytes,
            ))
            .expect("one fragment fits");
        let raw = packet
            .serialize(Some(self.crypto.next()))
            .expect("the envelope serialises");
        app.replay_network_mut()
            .expect("an explicitly socket-free endpoint")
            .session
            .transport
            .feed(&raw, None, dereth_primitives::LocalTime(0.0))
            .expect("the transport accepts its own envelope");
    }
}

/// `x` meters east and `y` meters north of where the player stands.
pub fn beside_the_player(x: f32, y: f32) -> PositionWire {
    PositionWire {
        objcell_id: CELL,
        frame: dereth_protocol::types::Frame {
            origin: dereth_protocol::types::Vec3 {
                x: POS.0 + x,
                y: POS.1 + y,
                z: POS.2,
            },
            ..Default::default()
        },
    }
}

/// A bare human body with no name, no clothes and nothing else said about it.
pub fn bare_player() -> ObjectCreatePayload {
    let mut p = ObjectCreatePayload {
        id: PLAYER,
        ..Default::default()
    };
    p.physicsdesc.bitfield |= flags::SETUP;
    p.physicsdesc.setup_id = Some(0x0200_0001);
    p.physicsdesc.timestamps.instance = 1;
    p
}

/// Log `player`, described by `description`, in to `app`, whose shell is up, in the world `scene`
/// describes. `before` is done to the client just before the game screen is built.
pub fn log_in(
    app: &mut App,
    mut player: ObjectCreatePayload,
    description: &LoginPlayerDescription,
    scene: SceneConfig,
    before: impl FnOnce(&mut App),
) -> Peer {
    let frames = |app: &mut App, n: usize| {
        for _ in 0..n {
            app.frame();
        }
    };
    let id = player.id;
    player.physicsdesc.bitfield |= flags::POSITION;
    player.physicsdesc.position = Some(beside_the_player(0.0, 0.0));
    let (mut peer, net) = Peer::new(id);
    app.attach_replay_network(net)
        .expect("a headless App with no live link");
    app.defer_static_scene(scene);
    app.replay_network_mut()
        .expect("the endpoint")
        .enter_world(id, "p165");
    frames(app, 1);
    peer.interface(app, &LoginEnterGameServerReady);
    frames(app, 2);
    peer.world(app, &LoginCreatePlayer { player_id: id });
    peer.world(app, &ItemCreateObject(player));
    frames(app, 2);
    // The character's description, which puts the client in the world.
    peer.event(app, description);
    frames(app, 5);
    before(app);
    app.queue_ui_mode(mode::GAME_PLAY);
    frames(app, 8);
    peer
}
