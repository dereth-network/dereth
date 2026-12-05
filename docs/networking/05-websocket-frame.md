# The WebSocket frame

**Provenance: this project's own extension.** Retail speaks UDP only. Nothing here is retail's or
ACE's: it is how a browser client, which cannot send UDP, carries the same datagrams, and how a
server with WebSocket enabled takes them. The datagrams themselves (their header,
checksums, ISAAC and everything above) are exactly those of `01-packet-format.md` onward.

The code is `dereth_transport::web_frame`.

## Summary

One binary WebSocket message carries one datagram, behind a two-byte big-endian port. A
connection names the server's two ports by the first datagram it sends, and port 0 carries the
session's **will**: the datagrams to deliver for it if its WebSocket closes.

Two things speak it on the server side:

- **An Empyrean or Yalain server** with `[server.websocket]` enabled accepts the connection itself.
  Each WebSocket is one client endpoint of the server, beside its UDP clients.
- **`dereth-web-relay`**, a proxy run beside a server that speaks only UDP (ACE, GDLE, or an
  Empyrean without WebSocket) by its operator, or on a player's own machine, carries the datagrams
  to that server.

The client does the same thing in both cases.

## 1. A message

| Bytes | Meaning |
|---|---|
| 0–1 | The port, big-endian `u16`. |
| 2… | One datagram, as it would be sent over UDP: header, optional sections, fragments. |

- **Only binary messages carry frames.** Text messages are ignored, but for the relay's place
  notice (§5).
- **A message shorter than two bytes is ignored.**
- **One message per datagram,** in both directions. Nothing is batched and nothing is split.

## 2. The two ports

A session uses two server ports: the logon port **P**, where its datagrams go, and **P + 1**,
which the connect response comes from and the client's reply to it goes to (see
`03-connection-state-machine.md`). The frame keeps the two apart by number:

- **The first datagram a connection sends** is the login, so its port is the logon port *as the
  client numbers it*. From then on that port and the one above it are the connection's two ports.
  Any other port is dropped.
- **A datagram coming back** carries the port it came from, in the same numbering: P for the logon
  port and P + 1 for the one above.
- **The server or relay maps the pair onto its real ports.** A client may number them as it likes;
  the browser client uses 9000 and 9001 whatever the server listens on. So a page needs a URL and
  nothing else.

**A server of Asheron's Call 2** has four ports, its login service's pair and its world service's,
and one connection numbers them all in a row:

| Port | Is |
|---|---|
| P | the login service's even port |
| P + 1 | the login service's odd port |
| P + 2 | the world service's even port |
| P + 3 | the world service's odd port |
| P + 4 | the friends service's stream: its bytes in order, not datagrams, and an empty message for its end ([08-friends-stream.md](../network/08-friends-stream.md) section 9) |

The first datagram is the login, as above, so its port is P. A client told to go to the world gets a
referral naming **P + 2**, in the connection's own numbering, whatever port the world service really
has, and sends its world login there over the same connection. Whatever address the referral names
beside the port means nothing on a connection. One connection means one URL, one count against
the per-address limit, one will for both sessions, and a world login from its login's address, as
the login's cookie asks. Any other port is dropped.

## 3. The will (port 0)

A message addressed to port 0 is not a datagram. Its body lists the datagrams to deliver for the
session when its WebSocket closes, however it closes: a close handshake, a dropped connection or an
idle timeout. Each entry is:

| Bytes | Meaning |
|---|---|
| 0–1 | The datagram's length *n*, big-endian `u16`. |
| 2–3 | Its port, big-endian `u16`, in the connection's numbering (§2). |
| 4…4+*n* | The datagram. |

The rules:

- **A later will replaces an earlier one,** and a will with no entries clears it.
- **Malformed entries:** a trailing entry that claims more bytes than follow is dropped. An entry
  to a port outside the pair is dropped.
- **Delivery on close:** the will's datagrams are delivered exactly as if the client had sent them,
  in order, and only once.

The client keeps its will current with the datagrams that log it off and disconnect, so a page
that is closed or crashes still leaves the world at once, rather than after the session timeout.

## 4. Where it is served

**An Empyrean or Yalain server** serves the frame on the path of its choosing (any request path is
accepted) at `wss://host:port/`, or at `ws://` where plain WebSocket is allowed. Each's `SETUP.md`
describes the configuration, a reverse proxy in front of it, and the limits it applies. The server's
status endpoint reports the URL as `websocket_url`, so a launcher or a page can find it.

**The patch stream.** An Empyrean server whose world serves its data patch as a stream also serves
that stream, not the frame, to a connection whose path ends in `/patch` (see
[the patch messages](messages/12-admin-and-misc.md)); a server with no stream, and Yalain, refuse
that path with HTTP 404.

**`dereth-web-relay`** serves it on any path: on a player's machine at `ws://127.0.0.1:<port>/`
and only there; beside a server at the `wss://` address its operator gives it, through a TLS proxy
or with its own certificate.

**Refusals.** Both refuse a browser page whose `Origin` they were not told to accept. A
connection without an `Origin` header is not a browser page: the servers and a player's relay accept
it, and a relay beside a server refuses it. The browser client refuses a `ws://`
URL to anything but the loopback address, because the game protocol is not encrypted: ISAAC only
keys the checksums, and the login carries the account's password.

## 5. The relay's place notice

A `dereth-web-relay` that serves its era's place package (`/places/<era>/portals` and
`/places/<era>/places` on its own address, for the client's map and journeys) says so once, as the
first message on each connection, before any frame: one **text** message, `dereth-places`. A
client that gets it may read the package from the relay's address, and takes it as hints. A
relay started with `--no-places` does not send it.

A server never sends it, so a client connected straight to an Empyrean or Yalain server reads
nothing there; it reads what the world publishes from the documents its status names instead.
Nothing else about the connection changes: the handshake is the plain one, with no subprotocol, and
every frame is as above.
