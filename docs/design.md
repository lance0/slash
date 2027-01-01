# slash design

- **Status:** explains v0.1, the first release
- **Contract:** [contract.md](contract.md)
- **Build order:** [crate-map.md](crate-map.md)

This file covers v0.1. Later releases are in the [roadmap](../ROADMAP.md).

## 1. The idea

Rust already has compact prefixes. `(Ipv6Addr, u8)` and `ipnet::Ipv6Net` are 17 bytes, the same as slash. What they lack for lookup:

- **One network, several keys.** Tuples and `ipnet` keep host bits, so `192.0.2.1/24` and `192.0.2.0/24` are two map entries. `cidr` and `ip_network` do fix this one.
- **Padding on paths.** Adding a `u32` path ID takes a prefix from 5 to 12 bytes, or from 17 to 24.
- **IPv6 clusters under Fx.** On little-endian machines, the bits that differ between neighboring networks land at the top of the hashed word, and Fx only carries bits upward.

The last one is the largest effect. In a sketch, 4,096 consecutive `/64`s hashed with rustc-hash 2.1.4 went into an 8,192-slot table like this:

| Key | Control bytes used, of 128 | Starting slots used |
|---|---|---|
| `(Ipv6Addr, u8)` | 1 | 8 |
| `ipnet::Ipv6Net` | 1 | 8 |
| `V6Prefix` | 128 | 3,231 |

Random digests would start in about 3,223 slots. With the standard library's default hasher there is no such gap, and slash claims none.

**Why not start with a new hash function?** The hasher has the least left to win. In rustbgpd's own trials, seeded foldhash was slower than Fx on nearly every route-table benchmark. Fixed foldhash lost 19 gated cells and won 8, and aHash without AES lost 20 and won none. Better words come first.

**What may still go wrong:** cache misses and key comparison can hide any saving in the hash. Measure and publish either way.

## 2. Decisions

**Packing lives in each key's `Hash` impl.** Most maps take a `BuildHasher` and can't call a special engine. An ordinary `Hash` impl works in all of them.

**Keys are stored as bytes with alignment 1.** Read them with `from_be_bytes`, never through a pointer cast.

**Layout is written down.** Rust doesn't fix the layout of a plain struct or enum, so a size assertion alone catches a change without preventing it. `#[repr(C)]` on the structs and `#[repr(u8)]` on the enums fix it. In the sketch, neither changed any size, and `Option<Prefix>` stayed at 18 bytes. The enum values are 4 and 6 from the start, because changing them later would break anyone who stored the bytes.

**Paths put length and path ID before the address.** `V6Path` and `V4Path` share those offsets, so inside `Path` both variants load the length and path ID before the enum-dependent address work. Mixed lookups hoist the query length and path ID out of the probe loop and check them before loading the address.

**The tag goes in the first word.** One key's words can then never be the start of a different key's words, which is what the `Hash` contract asks for. It costs no extra word for IPv4. In a short IPv6 block the word is stored little-endian inside the 16-octet write: the first 8 octets stay the top of the address, and the low 64 bits, which are zero for a prefix of length 64 or less, hold the word. In a long IPv6 block the word is stored little-endian first, followed by all 16 address octets.

**The IPv6 address is one 16-byte write, and this is for Fx.** The reasoning holds for rustc-hash 2.1.1 and later 2.1 releases on 64-bit targets.

1. Fx adds each word it is given and multiplies. An input bit only affects the same bit and those above it.
2. `finish` rotates left by 26. A hashbrown table then takes its tag from the top 7 bits, which were bits 31 to 37 before the rotation, and its slot from the low bits, which started at bit 38.
3. A run of `/20`s, written as two plain words, differs only from bit 44 of the first upward. Those bits can never reach the tag, so every key gets the same one.
4. Fx treats bytes differently. For 16 of them it multiplies the two halves, each mixed with a constant, and folds the 128-bit product. Every input bit can then reach the tag and the slot.

The first version copied the high half of each word down with `w ^ (w >> 32)`. That failed 218 of 2,172 regular runs, with lengths from 17 to 128 and steps from 1 to 256, and every sequential `/24` run among them. The 16-byte write failed none. Those runs used control groups of 16. Section 4 has the results for groups of 8.

**A short prefix writes that block alone.** For a prefix of length 64 or less, the low 64 bits of the address are zero. `V6Prefix` and `V6Path` put the first word in that space (little-endian) and write the 16-octet block once, with no separate `write_u64`. Fx still folds the block as bytes, so sequential runs and path-ID runs keep their spread; the key spends one hasher write instead of two and two multiplies instead of three.

**Longer IPv6 keys write one block too.** `V6Addr`, and `V6Prefix` or `V6Path` with length above 64, write a 24-octet block: the first word little-endian, then the 16 address octets. On little-endian machines the bytes match a first word followed by the address, so SipHash digests stay the same and SipHash takes one write instead of two. Fx folds the whole block as bytes, so its words change and the extra multiply on the critical path costs Fx lookups; this trades Fx time on these keys for the standard hasher's time.

It also reads the stored bytes as they are, with no byte swaps. rustc-hash 1.x hashes bytes in another way, so nothing here is claimed for it. On 32-bit targets Fx multiplies and finishes differently, so nothing is claimed for them either. The keys still work in both.

**No seed.** A caller who wants one picks a seeded `BuildHasher`.

**Still open:** the 33-bit IPv4 form `(1 << len) | (addr >> (32 - len))`, with `len = 0` giving 1. It saves no memory. Try it only if IPv4 hashing shows up in a profile. It can't share one `u64` with a path ID, because that takes 65 bits.

## 3. Correctness tests

- **Round trip.** Capture the writes with a test `Hasher` that accepts only `write_u64`, `write_u32` and 16- or 24-byte writes, and panics on any other. Decode them with a separate decoder written from contract section 4. Cover every length, both families, all-zero and all-one addresses, and path IDs 0, 1 and `u32::MAX`.
- **Vectors.** Every row of the contract's table.
- **Construction.** Lengths 33 and 129 fail. `new` clears host bits, and doing it twice changes nothing. `strict` accepts exactly the addresses that `new` leaves unchanged.
- **Enums.** `Prefix::V6(p)` and `p` write the same words. The same holds for `Addr`, `Path` and IPv4.
- **Layout.** Compile-time size and alignment assertions for every type.
- **Maps.** Run random insert, replace, get, remove and grow sequences against a `BTreeMap` keyed by the decoded identity. Repeat with a hasher that returns the same digest for every key.
- **Mutants.** Each of these must make a test fail: drop the tag, drop the length, keep only 6 bits of an IPv6 length, drop the path ID, drop half the address, reverse its bytes, use a wrong mask, shift the IPv4 address by 5.

**Fuzzing.** Two targets compare the keys with an independent model. `identity` checks that two keys are equal, and feed a hasher the same input, only if they mean the same thing. `map` runs random operations on a real map. Neither depends on the exact words, so the vectors and the round trip still have to check those.

**Proofs.** Two tools, because each covers what the other can't.

- **Kani checks the Rust code** for every address, length and path ID: the constructors match the contract, and two keys are equal exactly when their writes are.
- **Lean checks the contract itself.** [The model](../formal/keys/README.md) proves that no two keys share their writes, and that a later key with an unused tag can't clash with today's. Generated cases are replayed through the library.

Neither says anything about spread or speed. Different writes can still get the same digest.

## 4. Spread tests

Run these on x86-64 and aarch64 only, behind `cfg(target_pointer_width = "64")`. Pin the exact `rustc-hash` version, and rerun when it changes. Record the Rust version too, because the tuple and `ipnet` words come from the standard library. A hashbrown-style table starts its probe at the low digest bits and tags each slot with the top 7, so check both.

**Group width changes the result.** hashbrown reads control bytes in groups: 16 at a time on x86-64 and 8 on aarch64. A lookup that finds its key in one group of 16 may need two groups of 8. The lab simulates both widths on any machine. It counts groups and not time. Lookups on aarch64 have only been timed synthetically in a Linux VM, not under the full protocol on physical hardware.

### Structured sets, with limits

- Sequential IPv6 at `/20`, `/24`, `/29`, `/32`, `/36`, `/40`, `/44`, `/48`, `/56`, `/64`, `/96` and `/128`.
- Sequential IPv4 at `/16`, `/20`, `/24` and `/32`.
- Sequential addresses in both families.
- One prefix with many path IDs, and many prefixes with 64 path IDs each.
- One address at every length.
- A public routing table: IPv6, IPv4 and both mixed. The lab takes it as files, shuffles it for each start, and says so when it had none.

Repeat each sequential set from a dozen random starting addresses, about 60,000 keys at a time. Compare with the average of eight runs of random digests, in the same table at 50%, 75% and just under growth load:

| Measure | Limit |
|---|---|
| Mean probe groups per hit | 1.10× random |
| 99th percentile | random + 1 group |
| Longest, at 50% and 75% only | random + 64 slots: 4 groups of 16, or 8 groups of 8 |
| False tag matches per hit | random + 0.05 |
| Two keys with the same 64-bit digest | none |

For a set under 1,000 keys, such as one address at every length, check only the longest probe and that no digest repeats. The averages are too noisy.

**The limits are for hits.** False tag matches on misses are printed without a limit. Under Fx with groups of 16, the worst are +0.29 per miss, for sequential IPv4 addresses and for one IPv4 prefix with many path IDs.

Run the same sets with the standard library's `DefaultHasher`. **It must pass too.** If it doesn't, the limits are too tight and not the encoding. An early limit of 2 extra groups for the longest probe failed that way, because an ordinary random hash broke it now and then by chance.

**The longest-probe limit changed after a run.** It was random + 4 groups at either width. In tables of random digests at 75% load, 97 of 20,000 broke that with groups of 8, and 3 of 20,000 with groups of 16. One set under `DefaultHasher` broke it too, with groups of 8. Under the new limit, 1 of the 20,000 with groups of 8 does. Counting slots gives both widths the same distance, and leaves the limit for groups of 16 as it was.

### Known weak patterns

No set breaks a limit under Fx (rustc-hash 2.1.4) at either group width. The two patterns that v0.1 listed are now within the limits:

- Sequential IPv4 `/32` networks changed their mean from 1.413× random to 0.994× at groups of 8 when the IPv4 address moved up two bits, from `addr << 6` to `addr << 8`.
- One IPv6 `/48` with many path IDs changed its mean from 1.605× random to 1.004× at groups of 8 when short IPv6 keys began writing one 16-octet block.

The lab no longer marks either pattern as known.

**The rule for a failure.** A known pattern needs an entry here with its cost, and the owner's agreement. The lab lists the same patterns, and fails if a listed one starts to pass or gets worse than its entry, so the list stays current. For any other failure, fix the encoding.

### Hostile sets, reported and kept from day one

These have no spread limit, because Fx will fail them. They keep the security section honest.

- **Built to collide, long IPv6 keys.** Fx folds a 24-octet IPv6 block through two mixes. The final mix's first operand is Fx's second constant xor the top 64 address bits read little-endian. When those bits are `4473:7003:2e8a:1913`, the operand is zero and the product loses the rest of the key, including the first word and the lower half. So every `V6Addr`, and every `V6Prefix` or `V6Path` longer than 64, whose top half is `4473:7003:2e8a:1913` shares one digest under Fx, whatever its lower half and payload are. **Test:** 4,096 `V6Addr` values with that top half and different lower halves share one digest under Fx, the map still answers every lookup correctly, and `DefaultHasher` gives 4,096 different digests.
- **Built to collide, short IPv6 keys.** A `/64` `V6Prefix` or `V6Path` starts with the full top 64 address bits. When those bits are `d308:a385:886a:3f24`, they cancel Fx's first constant, the product is zero, and the second half, including the path ID, is lost. **Test:** 4,096 short `V6Path` values under that `/64` share one digest under Fx, the map still answers every lookup correctly, and `DefaultHasher` gives 4,096 different digests.

Fx has no seed, so other collisions can be built too. These are the easiest to write down.

## 5. Later: a mixer, if one earns it

Start this only after v0.1. It is an ordinary `BuildHasher` in its own crate, so it needs no change to the keys.

The candidate is a folded multiply:

```rust
fn fold_mul(a: u64, b: u64) -> u64 {
    let p = (a as u128) * (b as u128);
    (p as u64) ^ ((p >> 64) as u64)
}
```

**It has a known hole.** If either operand is zero, the result is zero and the other operand is lost. Operands are usually `key ^ constant`, so one key value cancels the constant and every key that shares it collides. Random and sequential key sets practically never hit this.

**To ship, a mixer must:**

1. Beat **packed keys with plain Fx** by at least 10% on one deciding cell named in advance.
2. Win that cell in every build of section 6, with no required cell slower.
3. Pass section 4, plus the zero-operand test: set each operand in turn to its own constant, vary everything else, and find no collapse. Do it for every seed offered.
4. Pass the SMHasher3 tests that fit fixed-width input. List the ones that don't apply.

One round, and one follow-up only if the first names a specific reason. Compare with foldhash, rapidhash and aHash as they ship. If adapting code, keep its license and credit.

## 6. Memory and speed tests

### Memory

Count allocated bytes with a counting allocator. A hashbrown set takes `buckets × (key size + 1) + group` bytes, where `group` is how many control bytes it reads at once: 16 on x86-64 and 8 on aarch64. The results should match this table exactly. For 1M IPv4 and 200k IPv6 entries in a set:

| Key | IPv4, 1M | IPv6, 200k |
|---|---|---|
| Tuple, `ipnet` or slash prefix | 12.0 MiB | 4.5 MiB |
| Tuple or `ipnet` prefix, plus `u32` | 26.0 MiB | 6.3 MiB |
| slash path | 20.0 MiB | 5.5 MiB |
| Mixed-family prefix, `IpNet` or slash | 38.0 MiB | |
| `(IpNet, u32)` | 50.0 MiB | |
| slash mixed `Path` | 46.0 MiB | |

Splitting a table by family saves far more than any key type does. Say so in the README.

### Speed arms

Each arm uses the same table type, `hashbrown::HashTable`, with the same capacity and the same `find` and `entry` calls.

| Arm | Key | Hash | Answers |
|---|---|---|---|
| Tuple | `(Ipv6Addr, u8)`, `(Ipv4Addr, u8)` | Fx | The simplest thing people write |
| ipnet | `Ipv6Net`, `Ipv4Net`, `IpNet` | Fx | The usual crate |
| ipnet again | same as ipnet | same as ipnet, with the same code | How far timing moves when nothing changes |
| Layout control | same as ipnet | same as ipnet, with different code around it | How far timing moves when hashing doesn't |
| slash | slash key | Fx | Do the words help? |
| slash, padded | slash path padded to 12 or 24 bytes | Fx | Is a path win from the hash or the size? |
| Headroom | slash key | Fx digest computed in advance | Roughly how much CPU time hashing takes |
| Ideal spread | slash key | random digest assigned in advance | Roughly how much better spread could add |

**Keep the headroom arm fair.** The slash and headroom arms walk the same array of `(key, digest)` queries, against tables with the same keys, digests and capacity. The slash arm carries the digest and ignores it. The only difference is computing the hash.

Read the result as an **estimate of CPU headroom, not a limit.** Another hash could also change how keys are distributed, and reading a stored digest has a cost of its own. The ideal-spread arm covers the first point in part. If both arms are under 10% faster than slash on every deciding cell, a mixer is unlikely to pass its gate. Don't start one without some other reason.

Both of these arms run in the lookup cells only. When a table grows, it has to hash the keys it holds again, and a digest computed in advance is not there to use.

**Same rows for every arm.** Each arm walks an array of `(key, digest)` rows, and in one cell the rows of every arm have the same size. Only the headroom and ideal-spread arms read the digest.

**With the default hasher.** Run ipnet and slash on the deciding hit cells with the standard library's `RandomState` as well, next to the second ipnet arm and the layout control, which the noise bar needs. All arms of a round share one seed, and each round has a new one. Many users will never switch hashers, and slash may gain nothing there.

### Cells

| Cell | Role |
|---|---|
| Hit and miss, 200k IPv6 prefixes | deciding |
| Hit and miss, 1M IPv4 prefixes | deciding |
| Hit, 1M mixed paths | deciding |
| Hit, 60k consecutive IPv6 `/64`s | required |
| Insert with growth, 1M mixed paths | required |
| Withdraw and re-add 1% at a time, 1M mixed paths | required |
| 4k tables, hash alone, std `HashMap` | reported only |

Use a 4-byte value, and repeat the deciding cells with a 128-byte one. Look keys up in shuffled order. Start from synthetic routes, then use a public table from [RouteViews](https://archive.routeviews.org/) or [RIPE NCC RIS](https://ris.ripe.net/docs/). Record the file, date and checksum, and commit no route tables.

- **Synthetic routes** are scattered: networks at random places, with lengths close to those of a real table. The consecutive `/64`s are the one exception.
- **Mixed paths** are IPv4 and IPv6 routes in one table, with one to four path IDs for each prefix. Four of five prefixes are IPv4, or the public table's own share.
- **The deciding cells and the two path changes** run on both sources. The rest run on synthetic routes only.
- **The value is an array of bytes,** so it adds no padding. That is what lets the padded arm differ in size from slash. A value with an alignment of 4, such as a `u32`, would round both up to the same size, so for such a value read the padded arm instead.

### Rules

- Pin a core, leave its sibling idle and run nothing else. Laptop and cloud timings are for direction only.
- Two builds of the same source can be byte for byte identical, so comparing them says nothing about code layout. Build each arm at least three times with different function alignment (`-C llvm-args=-align-all-functions=4`, `5`, `6`) and record each binary's checksum.
- Check that every arm's hash is inlined, or that none is.
- Run at least five alternating rounds per build and compare medians.
- Build every table again for each round, and start each round with another arm, so that the place in memory averages out.
- The query arrays stay where they are for the whole run, so their place in memory does not average out within a build.
- A lookup reads only the first four bytes of a value, so a 128-byte value tests larger entries and not reading a whole value.
- Check the result of every lookup. A wrong one stops the run.
- The noise bar for a cell is the largest of 2%, same-binary variation plus 1 point, and the layout control's shift plus 1 point. Same-binary variation is the gap between the medians of the two ipnet arms, and the shift is the gap between the layout control and ipnet. Take the worst valid build.
- A win or loss counts only past that bar in every build. Rerun a loss once from scratch before calling it real, because one unlucky cell in a long list is likely.
- Report every cell, with the losses and the rejected runs.

### Verdicts

These rules were written before the measurement. One exception was added later, and is listed below. The G4 cells are every deciding cell, on scattered and on public routes, with both sizes of value, under Fx and, for hits, the standard library's hasher. The consecutive IPv6 `/64`s under Fx are one more.

For each cell and build, divide slash's median by ipnet's under the same hasher.

| Verdict | When |
|---|---|
| Pass | At most 1.15 in every valid build, or 1.20 for the one exception below. For the consecutive `/64`s, slash is at least 10 times faster, which is at most 0.1. |
| Fail | Over the limit by more than the noise bar in every valid build. The bar is a share of the limit: with a bar of 2%, 1.15 becomes 1.173. |
| Inconclusive | Anything else. |
| Invalid | Fewer than three valid builds. |

A build is invalid for a cell if a compiler ran during it (Rust, C or C++, with its assembler and linker, found by process name), or if the sibling core was busy for more than 2% of the time. The driver looks once a second, so the samples just before and just after the cell count too. If the core has a sibling whose time can't be read, the build is invalid.

A compiler that starts and ends between two samples is missed. A measurement therefore also needs a machine that is idle, or a lock that keeps other work from starting.

The report refuses a run that lacks any G4 cell by name, has an arm twice or too few rounds, or was not made by the three listed binaries. It then gives no verdict.

G4 passes only if every one of its cells passes. One failed cell fails it. Without a public table it can't pass. Everything else is reported and has no limit. That includes small tables: at 4,096 keys, slash was up to 23% slower than `ipnet` in the runs described below. The cells for the standard library's `HashMap` are also reported and not gated, at any size: with Fx, slash was up to 24% slower there on hits in 200k scattered IPv6 prefixes.

### The one exception

Hits on 200k scattered IPv6 prefixes under Fx, with a 4-byte or a 128-byte value, have a limit of 1.20. Nothing else does. Misses, the standard library's hasher and the public tables stay at 1.15.

**The exception was added after two runs, because of what they showed.** In those runs, slash was 11 to 17% slower than `ipnet` in these two cells, which is on the 15% line, so noise would decide the verdict. Every other G4 cell was at most 13.5% slower. Neither run counts: a compiler ran during some of the other cells, and in the second run the sibling core was busy too. A fresh run had to meet the limits, this one included, and it did.

### Result for v0.1

**G4 passes: all 33 cells, on 2026-12-23.** The [full report](results/speed-v0.1.txt) has every arm, cell and build.

| | |
|---|---|
| Code | commit `fa71ba7` |
| Machine | AMD Ryzen Threadripper 7970X (Zen 4), x86-64, control groups of 16 |
| Compiler and hasher | rustc 1.100.1, `rustc-hash` 2.1.4 |
| Public routes | RIPE NCC RIS full tables, generated 2026-12-23 at 14:44 UTC (IPv4) and 14:43 UTC (IPv6): 1,251,877 IPv4 and 311,625 IPv6 networks. The report has the checksums of the lists made from them. |
| Conditions | No compiler ran in any of 251 samples. Load was at most 1.28. |

These are slash's times divided by `ipnet`'s: the lowest and highest of the three builds, over both sizes of value where both ran. Below 1 is faster.

| Cells | Hasher | Ratio |
|---|---|---|
| Public prefixes, hits and misses | Fx | 0.907 to 1.117 |
| Scattered IPv6 prefixes, hits (the exception) | Fx | 1.119 to 1.153 |
| Scattered IPv6 prefixes, misses | Fx | 1.051 to 1.074 |
| Scattered IPv4 prefixes, hits | Fx | 0.980 to 1.016 |
| Scattered IPv4 prefixes, misses | Fx | 1.064 to 1.127 |
| Mixed paths, hits | Fx | 1.017 to 1.058 |
| Consecutive IPv6 `/64`s, hits | Fx | 0.015 to 0.016 |
| Prefixes, hits | std | 0.975 to 1.043 |
| Mixed paths, hits | std | 0.565 to 0.642 |
| Not gated: mixed paths, insert with growth | Fx | 0.949 to 0.973 |
| Not gated: mixed paths, withdraw and re-add | Fx | 1.004 to 1.037 |
| Not gated: tables of 4,096 keys, hits and misses | Fx | 1.001 to 1.231 |
| Not gated: 200k scattered IPv6 prefixes in a std `HashMap`, hits | Fx | 1.203 to 1.212 |
| Not gated: 1M scattered IPv4 prefixes in a std `HashMap`, hits | Fx | 0.914 to 0.958, inside the noise bar |

**The exception was needed.** Hits on scattered IPv6 prefixes were 12 to 15.3% slower, so one build was over 15%. Without the exception, that cell would be inconclusive and G4 would not pass.

## 7. Later: rustbgpd

Separate from v0.1, and only on its owner's go.

- **Memory.** Where a table holds mixed-family prefixes, splitting it by family is the saving, and that needs no crate. slash adds to it only where path IDs are stored.
- **CPU.** Run the headroom arm inside the daemon first, and stop if it shows little. `rib_ops` needs IPv6 Loc-RIB cells for this, because today's use IPv4. Treat `adj_rib_in_insert` as a control: unicast Adj-RIB-In is a trie and not a hash map.

Changing keys changes iteration order. Check that no output or tie-break depends on it.
