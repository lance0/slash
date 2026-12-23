# Comparison

slash does one job: it makes network prefixes and routes good hash map keys. It doesn't
parse, iterate or do subnet math. v0.1 is being prepared and isn't
published yet.

## Which one to use

| You want to | Use |
|---|---|
| Parse, split, combine or iterate networks | [`ipnet`](https://crates.io/crates/ipnet) or [`cidr`](https://crates.io/crates/cidr) |
| Find the longest matching prefix | [`prefix-trie`](https://crates.io/crates/prefix-trie) or [`ip_network_table`](https://crates.io/crates/ip_network_table) |
| Look up runs of neighboring IPv6 networks, such as consecutive `/64`s, with Fx | slash |
| Store many routes with Add-Path IDs in a hash map | slash |
| Count per network with the standard hasher | Any of these. `cidr` or slash gives each network one key |

You can use them together: parse and calculate with `ipnet` or `cidr`, then look up with
slash.

## Rust types side by side

| | Address and `u8` tuple | `ipnet` | `cidr` | slash |
|---|---|---|---|---|
| IPv4 / IPv6 prefix | 5 / 17 bytes | 5 / 17 bytes | 5 / 17 bytes | 5 / 17 bytes |
| Prefix + path ID | 12 / 24 bytes | 12 / 24 bytes | 12 / 24 bytes | **9 / 21 bytes** |
| Rejects a bad length | no | yes | yes | yes |
| One network has one key | no | no, it keeps host bits | yes, it refuses host bits | yes, it clears or refuses them |
| Consecutive IPv6 `/64`s under Fx | cluster | cluster | cluster | **spread** |
| Hash words defined and tested | no | no | no | **yes** |
| `no_std`, no dependencies | yes | yes, with default features off | yes, with default features off | yes |
| Subnet math, parsing, iteration | no | **yes** | **yes** | no |

[`ip_network`](https://crates.io/crates/ip_network) is close to `cidr` here. It can refuse
host bits or clear them.

- **Keeping host bits is a feature elsewhere.** `ipnet` can hold an interface address such
  as `192.0.2.1/24`. As a map key, that makes two entries for one network.
- **The spread row is about Fx on 64-bit machines.** The standard library's default hasher
  spreads all four well.
- **Another hasher also fixes the clustering.** `ipnet` keys with foldhash, hashbrown's
  default, don't cluster on consecutive `/64`s. slash helps when you want Fx, or don't
  control which hasher is used.
- **slash is often slower with Fx.** On x86-64 with `rustc-hash` 2.1.4, it lost to `ipnet`
  on scattered IPv6 networks, on scattered IPv4 misses, on paths of both families in one
  table, and in most tables of 4,096 keys. On public tables it won some lookups and lost
  others. Two patterns also spread worse than `ipnet` in simulated aarch64
  tables. The design lists these [known weak patterns](design.md#known-weak-patterns).
- **With the standard hasher, plain prefixes are about as fast as `ipnet`'s.** Paths of both
  families in one table are faster than `(IpNet, u32)`. In a rough separate check, a table
  of one family gained only 3 to 15%. A faster hasher removes the difference.
- **The numbers** are in the [README](../README.md#speed), losses included.
- **Path sizes** are for a prefix next to a `u32`. The extra bytes are alignment padding.

## How routers and kernels do it

| Software | Approach |
|---|---|
| [rustbgpd](https://github.com/lance0/rustbgpd/blob/v0.89.1/crates/wire/src/nlri.rs) | Clears host bits when a prefix is built, and hashes IPv6 addresses as bytes so that consecutive networks don't cluster under Fx. Best routes are in a hash map, and per-peer prefix indexes are tries, one for each family |
| [FRR](https://github.com/FRRouting/frr/blob/master/lib/prefix.c) | Copies the prefix into a zeroed struct before hashing, so padding never matters |
| [BIRD](https://gitlab.nic.cz/labs/bird/-/blob/master/lib/net.h) | Hashes the address, then mixes in the prefix length |
| [GoBGP](https://github.com/osrg/gobgp/blob/master/internal/pkg/table/table.go) | Hashes the address and length bytes, with the route distinguisher first for VPN routes |
| [Linux eBPF hash maps](https://github.com/torvalds/linux/blob/master/kernel/bpf/hashtab.c) | Hash and compare the raw key bytes, padding included |

rustbgpd is by the same author as slash.

They all need the same things: one form per network, the full prefix length in the key,
and no stray padding. slash builds those into the key type.

Compared on 2026-12-23 with `ipnet` 2.12, `cidr` 0.3.2, `ip_network` 0.4.1, `rustc-hash`
2.1.4 and rustbgpd 0.89.1. Corrections are welcome as issues.
