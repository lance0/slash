# Slash specification

**Status:** proposed, round 3 · 2026-12-23
**Names:** project Slash · repository `slash` · package `slash-hash` · import `slash_hash`
**Tagline:** Hashing for network keys

Slash gives Rust programs checked keys for IPv6 and IPv4 addresses, prefixes and routes. They work in any Rust map with any hasher.

- **Part 1 is the contract for v0.1.** Build from this part.
- **Part 2 is the roadmap.** It is a proposal. Nothing in it belongs in v0.1.

[DESIGN.md](DESIGN.md) says why, and how to measure it. [CRATE_MAP.md](CRATE_MAP.md) says what to build, in what order.

---

# Part 1: v0.1 contract

## 1. What v0.1 promises

1. **IPv6 and IPv4 as equals.** Every key, test and benchmark covers both.
2. **Canonical.** A key that exists is valid, and one network has exactly one key. Bad lengths are errors and are never clamped.
3. **Exact.** Different keys always feed a hasher different words. SPEC 4 defines those words, so tests can check them.
4. **Fast-hasher ready.** Runs of neighboring IPv6 networks spread well under Fx on 64-bit machines, where plain `Ipv6Addr` keys cluster.
5. **Tight paths.** A route plus its Add-Path ID has no padding.
6. **Drop-in and plain.** Ordinary `Hash` and `Eq`, `no_std`, no dependencies, no unsafe code, no feature flags.

### What it adds over what you already have

A bare prefix is **not** smaller than the alternatives. `(Ipv4Addr, u8)` and `ipnet::Ipv4Net` are already 5 bytes, and their IPv6 versions are already 17.

| | Address and `u8` tuple | `ipnet` | Slash |
|---|---|---|---|
| IPv4 / IPv6 prefix | 5 / 17 bytes | 5 / 17 bytes | 5 / 17 bytes |
| Prefix + path ID | 12 / 24 bytes | 12 / 24 bytes | **9 / 21 bytes** |
| Rejects a bad length | no | yes | yes |
| `192.0.2.1/24` equals `192.0.2.0/24` | no | no, it keeps host bits | **yes** |
| Consecutive IPv6 `/64`s under Fx | cluster | cluster | **spread** |
| Hash words defined and tested | no | no | **yes** |
| `no_std`, no dependencies | yes | yes, with default features off | yes |
| Subnet math, parsing, iteration | no | **yes** | no |

Use `ipnet` to work with networks. Use Slash to look them up. A program can use both.

### Not in v0.1

Anything in Part 2, plus a new hash function, a map type, an engine, seed handling and longest-prefix match.

## 2. Keys

| Type | Identity | Size |
|---|---|---|
| `V6Addr` | 128 address bits | 16 |
| `V4Addr` | 32 address bits | 4 |
| `V6Prefix` | network address + length 0 to 128 | 17 |
| `V4Prefix` | network address + length 0 to 32 | 5 |
| `V6Path` | `V6Prefix` + 32-bit path ID | 21 |
| `V4Path` | `V4Prefix` + 32-bit path ID | 9 |
| `Addr`, `Prefix`, `Path` | either family | 17, 18, 22 |

A table that holds one family should use that family's type. The mixed enums are as large as their IPv6 side.

### Layout

- Structs are `#[repr(C)]` with byte-array and `u8` fields only.
- Mixed enums are `#[repr(u8)]`, with `V4 = 4` and `V6 = 6`.
- **Promised:** the sizes above, alignment 1 and no padding. Compile-time assertions check size and alignment.
- **Not promised yet:** the order of the bytes, and the size of `Option<Key>`. The byte layout becomes public in v0.6.
- Never use `#[repr(C)]` alone on the enums. It makes the tag a C `int`, and `Prefix` grows from 18 to 24 bytes.

### Identity rules

- A prefix is stored with its host bits cleared. `/0` stores an all-zero address.
- An IPv4-mapped IPv6 address such as `::ffff:192.0.2.1` stays IPv6. If your input mixes both forms, call the standard library's `IpAddr::to_canonical` before you build the key.
- A path ID is any `u32`, zero included. "No path ID" is a different key type, not path ID zero.
- Path IDs are chosen by each sender ([RFC 7911](https://www.rfc-editor.org/rfc/rfc7911.html), section 2). A table that holds more than one peer needs the peer in the key: `(peer, V6Path)`.
- **Link-local addresses are not unique across interfaces.** `fe80::1` can be a different host on every link. Until v0.2 adds a scoped key, use `(interface, V6Addr)`.

## 3. API

```rust
use core::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[repr(C)]
pub struct V6Addr(/* [u8; 16] */);
impl V6Addr {
    pub const fn new(addr: Ipv6Addr) -> Self;
    pub const fn addr(self) -> Ipv6Addr;
}
impl From<Ipv6Addr> for V6Addr {}

#[repr(C)]
pub struct V6Prefix { /* addr: [u8; 16], len: u8 */ }
impl V6Prefix {
    /// Clears host bits. Fails only on a bad length.
    pub const fn new(addr: Ipv6Addr, len: u8) -> Result<Self, PrefixError>;
    /// Also refuses an address with host bits set.
    pub const fn strict(addr: Ipv6Addr, len: u8) -> Result<Self, PrefixError>;
    pub const fn addr(self) -> Ipv6Addr;
    pub const fn prefix_len(self) -> u8;
}

#[repr(C)]
pub struct V6Path { /* prefix: V6Prefix, path_id: [u8; 4] */ }
impl V6Path {
    pub const fn new(prefix: V6Prefix, path_id: u32) -> Self;
    pub const fn prefix(self) -> V6Prefix;
    pub const fn path_id(self) -> u32;
}

// V4Addr, V4Prefix and V4Path mirror these with Ipv4Addr.

#[repr(u8)]
pub enum Addr   { V4(V4Addr) = 4,   V6(V6Addr) = 6 }    // also From<IpAddr>
#[repr(u8)]
pub enum Prefix { V4(V4Prefix) = 4, V6(V6Prefix) = 6 }
#[repr(u8)]
pub enum Path   { V4(V4Path) = 4,   V6(V6Path) = 6 }
// Each enum has From for both of its variants.

#[non_exhaustive]
pub enum PrefixError {
    LengthOutOfRange { len: u8, max: u8 },
    HostBitsSet,
}
```

- Every key is `Copy + Eq + Hash + Debug + Display`. `Debug` prints the same text as `Display`: `2001:db8::/32`, `2001:db8::/32 path 7`.
- `PrefixError` implements `Display` and `core::error::Error`.
- Fields are private.

```rust
// Count requests per IPv6 customer network. Host bits are cleared for you.
let mut hits: HashMap<V6Prefix, u32> = HashMap::new();
*hits.entry(V6Prefix::new(client, 64)?).or_default() += 1;

// A route table with both families and Add-Path IDs.
let mut routes: HashMap<Path, RouteId> = HashMap::new();
routes.insert(V6Path::new(V6Prefix::new(net, 48)?, 7).into(), id);
```

## 4. Hash encoding

Each key writes one to three `u64` words with `Hasher::write_u64`, and nothing else. **The first word always carries the tag in its top 8 bits.** The tag names the type and fixes the word count.

| Tag | Type | First word, below the tag | Then |
|---|---|---|---|
| 1 | `V4Addr` | `addr` | |
| 2 | `V6Addr` | `0` | `fold(hi)`, `fold(lo)` |
| 3 | `V4Prefix` | `addr << 6 \| len` | |
| 4 | `V6Prefix` | `len` | `fold(hi)`, `fold(lo)` |
| 5 | `V4Path` | `addr << 6 \| len` | `path_id` |
| 6 | `V6Path` | `path_id << 8 \| len` | `fold(hi)`, `fold(lo)` |

Tag 0 is never used. Tags 7 and up are for Part 2.

- `addr` is the IPv4 address as a number, first octet highest. `hi` and `lo` are the two halves of the IPv6 address, read the same way.
- `fold(w) = w ^ (w >> 32)`. It loses nothing, because applying it twice gives `w` back. DESIGN 2 says which hasher it is for.
- The enums write exactly what the key inside them writes. Implement their `Hash` by hand, because a derived one adds a discriminant. The enum's 4 or 6 is never hashed.
- The tag is written in single-family tables too. Without it, the address `0.0.0.24` and the prefix `0.0.0.0/24` would be the same word.

### Test vectors

Unchanged since round 2.

| Key | Words |
|---|---|
| `192.0.2.1` | `01000000c0000201` |
| `2001:db8::1` | `0200000000000000 20010db820010db8 0000000000000001` |
| `0.0.0.0/0` | `0300000000000000` |
| `192.0.2.0/24` | `0300003000008018` |
| `::/0` | `0400000000000000 0000000000000000 0000000000000000` |
| `2001:db8::/32` | `0400000000000020 20010db820010db8 0000000000000000` |
| `192.0.2.0/24` path 7 | `0500003000008018 0000000000000007` |
| `2001:db8::/32` path 7 | `0600000000000720 20010db820010db8 0000000000000000` |
| `2001:db8::/32` path 4294967295 | `060000ffffffff20 20010db820010db8 0000000000000000` |

The words are the same on every platform. The digest depends on the hasher. Neither is a storage or wire format, and both may change before 1.0.

## 5. Gates

| Gate | v0.1 needs |
|---|---|
| **G0 Build** | Format, clippy, docs and tests pass. Builds for x86-64, aarch64 and one target with no std. No unsafe, no dependencies. |
| **G1 Keys** | Every size in section 2 is a compile-time assertion. Every key decodes back from its words. The mutants in DESIGN 3 all fail a test. |
| **G2 Spread** | On 64-bit targets, with one pinned Fx version, packed keys meet the limits in DESIGN 4 on every structured set. The hostile sets are run and reported. |
| **G3 Memory** | Allocated table bytes are published against the tuple and `ipnet`, both families. Prefix tables are no larger. Path tables are smaller. |
| **G4 Speed** | Packed keys are no slower than `ipnet` keys under the same hasher, by the rules in DESIGN 6. |
| **G5 Publish** | README and docs match what was measured, losses included. Licenses in place. Package name checked again. |

Two later steps have gates of their own. Neither blocks v0.1.

| Gate | Needs |
|---|---|
| **M Mixer** | A new hash function beats **packed keys with plain Fx** by at least 10% on a deciding cell named in advance (DESIGN 5). |
| **R rustbgpd** | A separate decision, with a bar set in rustbgpd's own tracker (DESIGN 7). |

Write the limits down before measuring. If one changes afterwards, say so and rerun.

## 6. Security

Slash provides no additional collision-resistance guarantee; security depends on the chosen hasher and workload.

In practice, if someone you don't trust can choose the keys, use a randomly seeded hasher built for that, such as the standard library's default. Colliding keys for Fx are easy to construct, and the test suite includes a set of them (DESIGN 4). The README puts this section next to its first Fx example.

---

# Part 2: Roadmap

**Everything here is a proposal.** Each release has a reason to exist, a condition to start and its own identity rules. Skip a release if nobody needs it. The numbers show a suggested order.

## 7. Releases

| Release | Adds | For | Start when |
|---|---|---|---|
| **v0.1 Core** | Addresses, prefixes and paths | Route tables, per-network counters | Now |
| **v0.2 Everyday IPv6 and IPv4** | Scoped IPv6 addresses, parsing, ordering, `serde` and `ipnet` conversions | Any service that reads config or logs | v0.1 is published and used in one real program |
| **v0.3 VPN** | Route distinguishers, VPN prefixes and paths | BGP speakers, route reflectors | A real VPN table wants them |
| **v0.4 Flows** | 5-tuples, two-way conversations, IPv6 flow-label keys | Flow collectors, load balancers, DDoS tools | One such program will try them |
| **v0.5 Ethernet and EVPN** | MAC, MAC + VLAN, EVPN route types 1 to 5 | Data-center fabrics | v0.3 has shipped, since EVPN needs route distinguishers |
| **v0.6 Bytes** | Public byte layout, checked reads from bytes, `zerocopy` support | eBPF maps, C code, shared memory | The key set has been stable for a release |
| **v1.0 Stable** | No new keys. API, sizes, byte layout and tags are frozen | Everyone | Two outside users, and no breaking change for a release |

**Mixer track, outside the numbers.** A new hash function would ship as a separate crate, so the keys never depend on it. It starts only if the headroom test in DESIGN 6 shows room.

## 8. v0.2: everyday IPv6 and IPv4

**`V6Scoped`:** an IPv6 address plus its zone, 20 bytes.

- Zone numbers mean something only on the machine that assigned them ([RFC 4007](https://www.rfc-editor.org/rfc/rfc4007), section 6). Never share or store these keys across hosts.
- The same link-local address in two zones is two keys.
- RFC 4007 reserves zone 0 for "use the default zone". A link-local address with zone 0 is refused, because the default can change under the key.
- A global address with a non-zero zone is refused, so that it can't have two keys. Unique local addresses (`fc00::/7`) count as global here.
- **To decide:** which zones multicast scopes accept, and whether `::1` is allowed.

**Parsing.** `FromStr` accepts what the standard library accepts, plus `/len`. Host bits are an error, as in `strict`, and `new` stays the way to clear them. `V6Scoped` reads a numeric zone, `fe80::1%3`. Interface names need the operating system, so the caller looks them up.

**Ordering.** Address first, then length, then path ID. IPv4 sorts before IPv6. `ipnet` uses the same order for prefixes.

**Conversions.** Optional features `ipnet` and `serde`. Converting from `ipnet` clears host bits, and says so. `serde` writes text in readable formats and rejects host bits when reading.

## 9. v0.3: VPN

| Key | Identity | Size |
|---|---|---|
| `V4Vpn`, `V6Vpn` | route distinguisher + prefix | 13, 25 |
| `V4VpnPath`, `V6VpnPath` | the same + path ID | 17, 29 |

- The route distinguisher is 8 opaque bytes. BGP compares it without looking at its structure ([RFC 4364](https://www.rfc-editor.org/rfc/inline-errata/rfc4364.html), section 4.1). So `65000:1` written as type 0 and as type 2 are two different keys.
- A VPN prefix and a plain prefix are never equal, even with an all-zero distinguisher.
- MPLS labels are not part of any key. Routes that differ only in label are comparable ([RFC 8277](https://datatracker.ietf.org/doc/html/rfc8277), section 3.1).

**Labeled unicast needs no new key.** Use `Prefix` or `Path`, and keep the label in the value.

## 10. v0.4: flows

| Key | Identity | Size |
|---|---|---|
| `V4Flow`, `V6Flow` | both addresses, protocol, both ports, "has ports" flag | 14, 38 |
| `V4Conversation`, `V6Conversation` | the same, with the two ends sorted | 14, 38 |
| `V6LabelFlow` | both addresses + 20-bit flow label | 35 |

- `V4Flow` and `V6Flow` have a direction. A reply is a different key. The conversation types ignore direction and never equal a one-way key.
- Later fragments, encrypted payloads and ICMP have no ports. "No ports" is its own state and not port 0.
- For tunnels, the key is the outer or the inner header. The caller chooses and never mixes them.
- `V6LabelFlow` is the 3-tuple from [RFC 6437](https://www.rfc-editor.org/rfc/rfc6437.html). Label 0 means unlabeled, so it is refused. The label isn't protected in transit, so treat this key as a hint.
- These keys come straight from outside traffic. Their docs must lead with section 6.

## 11. v0.5: Ethernet and EVPN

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

## 12. v0.6: bytes

The fields are already padding-free. This release makes their order a promise: network byte order, in the order that section 2 lists them, with the enum's 4 or 6 first.

- `as_bytes` and `from_bytes`. Reading always checks the length and the host bits, so bytes from outside can't create an invalid key.
- An optional `zerocopy` feature: safe to view as bytes, checked when reading.
- An eBPF example. Kernel hash maps compare raw key bytes, so stray padding there means missed lookups.
- A small C header for the same structs.

The hash words stay separate and are still not a storage format.

## 13. Draft words for later keys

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

## 14. Firm no

| Not in Slash | Why |
|---|---|
| FlowSpec keys | Rules have variable length, and [RFC 8955](https://www.rfc-editor.org/rfc/rfc8955.html) lets one number be written at several widths. They need a parser to make them canonical first, so the key belongs with that parser. |
| BGP-LS, AS paths, attribute sets | Variable length, and their meaning belongs to the BGP implementation. |
| AS number and community keys | `u32`, `u64` and `[u32; 3]` already have one form each. A wrapper adds nothing for a map. |
| Maps, tables and sharding | hashbrown and the standard library do this well. |
| Longest-prefix match and tries | A different problem, with good crates already. |
| Packet and message parsing | Slash takes values that are already parsed. |
| Subnet math and iteration | `ipnet` does it. |
| Peer, VRF or tenant types | They are local to each program. Use a tuple. |
| Digests as stored or sent IDs | Hashes collide and change. Store the key. |
| Cryptographic hashing | Use a reviewed library. |

## References

- [Rust `Hash` contract](https://doc.rust-lang.org/stable/std/hash/trait.Hash.html)
- [Rust type layout](https://doc.rust-lang.org/reference/type-layout.html)
- [rustc-hash source](https://github.com/rust-lang/rustc-hash/blob/main/src/lib.rs), the Fx hasher
- [hashbrown](https://github.com/rust-lang/hashbrown), the table behind std's `HashMap`
- [ipnet source](https://docs.rs/ipnet/latest/src/ipnet/ipnet.rs.html)

On 2026-12-23 crates.io had an unrelated `slash` package, and `slash-hash` was free. Check again before publishing.
