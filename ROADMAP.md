# slash roadmap

[v0.1](docs/contract.md) is being built now.

**Everything here is a proposal.** Each release has a reason to exist, a condition to start and its own identity rules. Skip a release if nobody needs it. The numbers show a suggested order.

## Releases

| Release | Adds | For | Start when |
|---|---|---|---|
| **v0.1 Core** | Addresses, prefixes and paths | Route tables, per-network counters | Now |
| **v0.2 Everyday IPv6 and IPv4** | Scoped IPv6 addresses, parsing, ordering, `serde` and `ipnet` conversions | Any service that reads config or logs | v0.1 is published and used in one real program |
| **v0.3 VPN** | Route distinguishers, VPN prefixes and paths | BGP speakers, route reflectors | A real VPN table wants them |
| **v0.4 Flows** | 5-tuples, two-way conversations, IPv6 flow-label keys | Flow collectors, load balancers, DDoS tools | One such program will try them |
| **v0.5 Ethernet and EVPN** | MAC, MAC + VLAN, EVPN route types 1 to 5 | Data-center fabrics | v0.3 has shipped, since EVPN needs route distinguishers |
| **v0.6 Bytes** | Public byte layout, checked reads from bytes, `zerocopy` support | eBPF maps, C code, shared memory | The key set has been stable for a release |
| **v1.0 Stable** | No new keys. API, sizes, byte layout and tags are frozen | Everyone | Two outside users, and no breaking change for a release |

**Mixer track, outside the numbers.** A new hash function would ship as a separate crate, so the keys never depend on it. It starts only if the headroom test in design section 6 shows room.

## v0.2: everyday IPv6 and IPv4

**`V6Scoped`:** an IPv6 address plus its zone, 20 bytes.

- Zone numbers mean something only on the machine that assigned them ([RFC 4007](https://www.rfc-editor.org/rfc/rfc4007), section 6). Never share or store these keys across hosts.
- The same link-local address in two zones is two keys.
- RFC 4007 reserves zone 0 for "use the default zone". A link-local address with zone 0 is refused, because the default can change under the key.
- A global address with a non-zero zone is refused, so that it can't have two keys. Unique local addresses (`fc00::/7`) count as global here.
- **To decide:** which zones multicast scopes accept, and whether `::1` is allowed.

**Parsing.** `FromStr` accepts what the standard library accepts, plus `/len`. Host bits are an error, as in `strict`, and `new` stays the way to clear them. `V6Scoped` reads a numeric zone, `fe80::1%3`. Interface names need the operating system, so the caller looks them up.

**Ordering.** Address first, then length, then path ID. IPv4 sorts before IPv6. `ipnet` uses the same order for prefixes.

**Conversions.** Optional features `ipnet` and `serde`. Converting from `ipnet` clears host bits, and says so. `serde` writes text in readable formats and rejects host bits when reading.

## v0.3: VPN

| Key | Identity | Size |
|---|---|---|
| `V4Vpn`, `V6Vpn` | route distinguisher + prefix | 13, 25 |
| `V4VpnPath`, `V6VpnPath` | the same + path ID | 17, 29 |

- The route distinguisher is 8 opaque bytes. BGP compares it without looking at its structure ([RFC 4364](https://www.rfc-editor.org/rfc/inline-errata/rfc4364.html), section 4.1). So `65000:1` written as type 0 and as type 2 are two different keys.
- A VPN prefix and a plain prefix are never equal, even with an all-zero distinguisher.
- MPLS labels are not part of any key. Routes that differ only in label are comparable ([RFC 8277](https://datatracker.ietf.org/doc/html/rfc8277), section 3.1).

**Labeled unicast needs no new key.** Use `Prefix` or `Path`, and keep the label in the value.

## v0.4: flows

| Key | Identity | Size |
|---|---|---|
| `V4Flow`, `V6Flow` | both addresses, protocol, both ports, "has ports" flag | 14, 38 |
| `V4Conversation`, `V6Conversation` | the same, with the two ends sorted | 14, 38 |
| `V6LabelFlow` | both addresses + 20-bit flow label | 35 |

- `V4Flow` and `V6Flow` have a direction. A reply is a different key. The conversation types ignore direction and never equal a one-way key.
- Later fragments, encrypted payloads and ICMP have no ports. "No ports" is its own state and not port 0.
- For tunnels, the key is the outer or the inner header. The caller chooses and never mixes them.
- `V6LabelFlow` is the 3-tuple from [RFC 6437](https://www.rfc-editor.org/rfc/rfc6437.html). Label 0 means unlabeled, so it is refused. The label isn't protected in transit, so treat this key as a hint.
- These keys come straight from outside traffic. Their docs must lead with the [security section](docs/contract.md#6-security).

## v0.5: Ethernet and EVPN

| Key | Identity | Size |
|---|---|---|
| `Mac` | 48 bits | 6 |
| `MacVlan` | MAC + 12-bit VLAN ID | 8 |

VLAN ID 4095 is reserved and refused. ID 0 marks a frame with a priority and no VLAN, so it is refused too: use `Mac`. Priority bits are never part of the key.

| EVPN type | In the key, after the route distinguisher | Not in the key |
|---|---|---|
| 1 Ethernet A-D | segment ID, Ethernet tag | label |
| 2 MAC/IP | Ethernet tag, MAC, IP or "no IP" | segment ID, labels |
| 3 Multicast | Ethernet tag, originating router IP | tunnel attributes |
| 4 Segment | segment ID, originating router IP | |
| 5 IP prefix | Ethernet tag, prefix | segment ID, gateway, label |

- The field lists come from [RFC 7432](https://www.rfc-editor.org/rfc/rfc7432.html), sections 7.1 to 7.4, and [RFC 9136](https://www.rfc-editor.org/rfc/rfc9136.html), section 3.1.
- RFC 9136 puts the route distinguisher in the key in so many words. RFC 7432's lists don't mention it. This roadmap includes it for all five, so check the current RFC 7432 revision before freezing.
- In type 2, "no IP" is its own state and not `0.0.0.0`.

## v0.6: bytes

The fields are already padding-free. This release makes their order a promise: network byte order, in the order that [contract section 2](docs/contract.md#2-keys) lists them, with the enum's 4 or 6 first.

- `as_bytes` and `from_bytes`. Reading always checks the length and the host bits, so bytes from outside can't create an invalid key.
- An optional `zerocopy` feature: safe to view as bytes, checked when reading.
- An eBPF hash map example. LPM tries need a different layout, with a native `u32` length first. Kernel hash maps compare raw key bytes, so stray padding there means missed lookups.
- A small C header for the same structs.

The hash words stay separate and are still not a storage format.

## Draft words for later keys

These tags are reserved. The words are drafts, and each must pass G1 and G2 before its release. In a quick try of about half of them, most spread well under Fx, but `V6Flow` used few starting slots when only the port changed, so expect its words to change. `ends` is `has_ports << 40 | protocol << 32 | src_port << 16 | dst_port`.

| Tag | Key | First word, below the tag | Then |
|---|---|---|---|
| 7 | `V6Scoped` | `zone` | `fold(hi)`, `fold(lo)` |
| 8 | `V4Vpn` | `addr << 6 \| len` | `rd` |
| 9 | `V6Vpn` | `len` | `rd`, `fold(hi)`, `fold(lo)` |
| 10 | `V4VpnPath` | `addr << 6 \| len` | `rd`, `path_id` |
| 11 | `V6VpnPath` | `path_id << 8 \| len` | `rd`, `fold(hi)`, `fold(lo)` |
| 12, 13 | `V4Flow`, `V4Conversation` | `ends` | `src << 32 \| dst` |
| 14, 15 | `V6Flow`, `V6Conversation` | `ends` | four folded address halves |
| 16 | `V6LabelFlow` | `label` | four folded address halves |
| 17 | `Mac` | `mac` | |
| 18 | `MacVlan` | `vlan` | `mac` |
| 19 to 23 | EVPN types 1 to 5 | Ethernet tag and lengths | drafted in v0.5 |

Rules for any new key: one tag, one word count, tag in the first word, and every identity field present in full. An optional field gets a flag and a fixed place, never a missing word. Never reuse or renumber a tag after release.

## Firm no

| Not in slash | Why |
|---|---|
| FlowSpec keys | Rules have variable length, and [RFC 8955](https://www.rfc-editor.org/rfc/rfc8955.html) lets one number be written at several widths. They need a parser to make them canonical first, so the key belongs with that parser. |
| BGP-LS, AS paths, attribute sets | Variable length, and their meaning belongs to the BGP implementation. |
| AS number and community keys | `u32`, `u64` and `[u32; 3]` already have one form each. A wrapper adds nothing for a map. |
| Maps, tables and sharding | hashbrown and the standard library do this well. |
| Longest-prefix match and tries | A different problem, with good crates already. |
| Packet and message parsing | slash takes values that are already parsed. |
| Subnet math and iteration | `ipnet` does it. |
| Peer, VRF or tenant types | They are local to each program. Use a tuple. |
| Digests as stored or sent IDs | Hashes collide and change. Store the key. |
| Cryptographic hashing | Use a reviewed library. |
