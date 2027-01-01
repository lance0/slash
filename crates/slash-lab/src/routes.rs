//! Seeded synthetic keys, and a reader for public routing tables. The structured and hostile
//! sets are in design section 4, and the scattered routes in section 6.

use std::collections::HashSet;
use std::hash::Hash;
use std::net::{Ipv4Addr, Ipv6Addr};

use ipnet::IpNet;
use slash_hash::{Addr, Path, Prefix, V4Path, V4Prefix, V6Addr, V6Path, V6Prefix};

/// Enough keys to fill the largest table and still have some left to look up as misses.
/// A run of IPv4 /16s is shorter, because only 65,536 exist.
const RUN: u32 = 80 * 1024;

/// SplitMix64, seeded so that every run repeats.
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number below `limit`. The bias is far too small to matter here.
    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for last in (1..items.len()).rev() {
            items.swap(last, self.below(last + 1));
        }
    }

    fn v4(&mut self) -> u32 {
        self.next() as u32
    }

    fn v6(&mut self) -> u128 {
        u128::from(self.next()) << 64 | u128::from(self.next())
    }
}

/// Any slash key. The baselines are built from the same ones.
#[derive(Clone, Copy)]
pub enum Key {
    Addr(Addr),
    Prefix(Prefix),
    Path(Path),
}

type Keys = dyn Fn(&mut Random) -> Vec<Key> + Sync;

/// One structured set. `keys` builds it from a random starting address.
pub struct Set {
    pub name: &'static str,
    /// The prefix length. `None` for a public table, which has many.
    pub len: Option<u8>,
    keys: Box<Keys>,
}

impl Set {
    fn new(name: &'static str, len: u8, keys: fn(&mut Random, u8) -> Vec<Key>) -> Self {
        Self {
            name,
            len: Some(len),
            keys: Box::new(move |random| keys(random, len)),
        }
    }

    pub fn keys(&self, random: &mut Random) -> Vec<Key> {
        (self.keys)(random)
    }
}

/// Every structured set except the public routing table.
pub fn structured() -> Vec<Set> {
    let set = Set::new;
    let mut sets = Vec::new();
    for len in [20, 24, 29, 32, 36, 40, 44, 48, 56, 64, 96, 128] {
        sets.push(set("sequential IPv6 networks", len, v6_run));
    }
    for len in [16, 20, 24, 32] {
        sets.push(set("sequential IPv4 networks", len, v4_run));
    }
    sets.extend([
        set("sequential IPv6 addresses", 128, v6_addresses),
        set("sequential IPv4 addresses", 32, v4_addresses),
        set("one IPv6 prefix, many paths", 48, v6_one_prefix),
        set("one IPv4 prefix, many paths", 24, v4_one_prefix),
        set("IPv6 prefixes, 64 paths each", 48, v6_many_prefixes),
        set("IPv4 prefixes, 64 paths each", 24, v4_many_prefixes),
        set("one IPv6 address, every length", 128, v6_every_length),
        set("one IPv4 address, every length", 32, v4_every_length),
    ]);
    sets
}

/// The set that an IPv6 address written as two plain words must fail.
pub fn v6_twenties() -> Set {
    Set::new("sequential IPv6 networks", 20, v6_run)
}

/// The fewest networks of a family that still fill the smallest simulated table.
const LEAST: usize = 4;

/// Routes from files: one prefix per line, each network once, in the order they came.
pub struct Public {
    pub v4: Vec<V4Prefix>,
    pub v6: Vec<V6Prefix>,
}

impl Public {
    /// Reads every file. An empty list of files is no table, and not an empty one.
    pub fn read(files: &[&str]) -> Result<Option<Self>, String> {
        if files.is_empty() {
            return Ok(None);
        }
        let mut lines = Vec::new();
        for file in files {
            let text = std::fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?;
            for (index, line) in text.lines().enumerate() {
                let prefix = parse(line)
                    .ok_or_else(|| format!("{file}, line {}: not a prefix: {line:?}", index + 1))?;
                lines.push(prefix);
            }
        }
        let mut public = Self {
            v4: Vec::new(),
            v6: Vec::new(),
        };
        for prefix in distinct(lines.into_iter()) {
            match prefix {
                Prefix::V4(prefix) => public.v4.push(prefix),
                Prefix::V6(prefix) => public.v6.push(prefix),
            }
        }
        for (family, count) in [("IPv4", public.v4.len()), ("IPv6", public.v6.len())] {
            if count < LEAST {
                return Err(format!(
                    "the public table has {count} {family} networks, and needs at least {LEAST}"
                ));
            }
        }
        Ok(Some(public))
    }

    /// Both families in one list, IPv4 first.
    pub fn mixed(&self) -> Vec<Prefix> {
        let v4 = self.v4.iter().map(|&prefix| prefix.into());
        v4.chain(self.v6.iter().map(|&prefix| prefix.into()))
            .collect()
    }

    /// The public sets of design section 4. Each start shuffles the table again.
    pub fn sets(&self) -> Vec<Set> {
        let mixed = self.mixed();
        let (v4, v6) = mixed.split_at(self.v4.len());
        let set = |name, prefixes: &[Prefix]| {
            let prefixes = prefixes.to_vec();
            Set {
                name,
                len: None,
                keys: Box::new(move |random| {
                    let mut keys: Vec<Key> = prefixes.iter().copied().map(Key::Prefix).collect();
                    random.shuffle(&mut keys);
                    keys
                }),
            }
        };
        vec![
            set("public IPv6 table", v6),
            set("public IPv4 table", v4),
            set("public table, both families", &mixed),
        ]
    }
}

fn parse(line: &str) -> Option<Prefix> {
    Some(match line.trim().parse().ok()? {
        IpNet::V4(net) => Prefix::V4(v4(net.addr().to_bits(), net.prefix_len())),
        IpNet::V6(net) => Prefix::V6(v6(net.addr().to_bits(), net.prefix_len())),
    })
}

/// Drops repeats and keeps the order.
fn distinct<T: Copy + Eq + Hash>(items: impl Iterator<Item = T>) -> impl Iterator<Item = T> {
    let mut seen = HashSet::new();
    items.filter(move |&item| seen.insert(item))
}

/// Distinct IPv4 networks at random places, with lengths close to those of a real table.
pub fn scattered_v4(random: &mut Random, count: usize) -> Vec<V4Prefix> {
    const LENGTHS: [u8; 10] = [24, 24, 24, 24, 24, 24, 23, 22, 21, 20];
    let route = || v4(random.v4(), LENGTHS[random.below(LENGTHS.len())]);
    distinct(std::iter::repeat_with(route))
        .take(count)
        .collect()
}

/// Distinct IPv6 networks at random places in 2000::/3, with lengths close to those of a
/// real table.
pub fn scattered_v6(random: &mut Random, count: usize) -> Vec<V6Prefix> {
    const LENGTHS: [u8; 10] = [48, 48, 48, 48, 48, 44, 40, 36, 32, 29];
    let route = || {
        let addr = 1 << 125 | random.v6() >> 3;
        v6(addr, LENGTHS[random.below(LENGTHS.len())])
    };
    distinct(std::iter::repeat_with(route))
        .take(count)
        .collect()
}

/// `count` routes in random order. Each prefix has one to four path IDs, counted from 1.
/// Gives fewer if the prefixes run out.
pub fn paths(random: &mut Random, prefixes: &[Prefix], count: usize) -> Vec<Path> {
    let mut paths = Vec::with_capacity(count + 3);
    for &prefix in prefixes {
        if paths.len() >= count {
            break;
        }
        for id in 1..=1 + random.below(4) as u32 {
            paths.push(match prefix {
                Prefix::V4(prefix) => V4Path::new(prefix, id).into(),
                Prefix::V6(prefix) => V6Path::new(prefix, id).into(),
            });
        }
    }
    paths.truncate(count);
    random.shuffle(&mut paths);
    paths
}

/// `count` consecutive networks. The run wraps at the end of the address space.
pub fn v6_networks(start: u128, len: u8, count: u32) -> impl Iterator<Item = V6Prefix> {
    let host_bits = 128 - u32::from(len);
    let first = start >> host_bits;
    (0..count).map(move |i| v6(first.wrapping_add(i.into()) << host_bits, len))
}

/// `count` consecutive networks. The run wraps at the end of the address space.
pub fn v4_networks(start: u32, len: u8, count: u32) -> impl Iterator<Item = V4Prefix> {
    let host_bits = 32 - u32::from(len);
    let first = start >> host_bits;
    (0..count).map(move |i| v4(first.wrapping_add(i) << host_bits, len))
}

/// Long IPv6 keys built to share one Fx digest: the upper half cancels Fx's public constant.
pub fn hostile_addresses() -> impl Iterator<Item = V6Addr> {
    let network = 0x2001_0db8_0000_0000_u128;
    (0..4096).map(move |i| {
        V6Addr::new(Ipv6Addr::from_bits(
            0x4473_7003_2e8a_1913 << 64 | (network + i),
        ))
    })
}

/// Short IPv6 paths built to share one Fx digest: the top 64 address bits cancel the constant.
pub fn hostile_paths() -> impl Iterator<Item = V6Path> {
    let first = 0xd308_a385_886a_3f24_u128 << 64;
    let prefix = V6Prefix::new(Ipv6Addr::from_bits(first), 64).expect("a /64 prefix");
    (0..4096).map(move |id| V6Path::new(prefix, id))
}

fn v6(addr: u128, len: u8) -> V6Prefix {
    V6Prefix::new(Ipv6Addr::from_bits(addr), len).expect("a valid IPv6 length")
}

fn v4(addr: u32, len: u8) -> V4Prefix {
    V4Prefix::new(Ipv4Addr::from_bits(addr), len).expect("a valid IPv4 length")
}

fn v6_run(random: &mut Random, len: u8) -> Vec<Key> {
    v6_networks(random.v6(), len, RUN)
        .map(|prefix| Key::Prefix(prefix.into()))
        .collect()
}

fn v4_run(random: &mut Random, len: u8) -> Vec<Key> {
    v4_networks(random.v4(), len, RUN.min(1 << len.min(31)))
        .map(|prefix| Key::Prefix(prefix.into()))
        .collect()
}

fn v6_addresses(random: &mut Random, len: u8) -> Vec<Key> {
    v6_networks(random.v6(), len, RUN)
        .map(|prefix| Key::Addr(Addr::V6(prefix.addr().into())))
        .collect()
}

fn v4_addresses(random: &mut Random, len: u8) -> Vec<Key> {
    v4_networks(random.v4(), len, RUN)
        .map(|prefix| Key::Addr(Addr::V4(prefix.addr().into())))
        .collect()
}

fn v6_one_prefix(random: &mut Random, len: u8) -> Vec<Key> {
    let prefix = v6(random.v6(), len);
    (0..RUN)
        .map(|id| Key::Path(V6Path::new(prefix, id).into()))
        .collect()
}

fn v4_one_prefix(random: &mut Random, len: u8) -> Vec<Key> {
    let prefix = v4(random.v4(), len);
    (0..RUN)
        .map(|id| Key::Path(V4Path::new(prefix, id).into()))
        .collect()
}

fn v6_many_prefixes(random: &mut Random, len: u8) -> Vec<Key> {
    v6_networks(random.v6(), len, RUN / 64)
        .flat_map(|prefix| (0..64).map(move |id| Key::Path(V6Path::new(prefix, id).into())))
        .collect()
}

fn v4_many_prefixes(random: &mut Random, len: u8) -> Vec<Key> {
    v4_networks(random.v4(), len, RUN / 64)
        .flat_map(|prefix| (0..64).map(move |id| Key::Path(V4Path::new(prefix, id).into())))
        .collect()
}

fn v6_every_length(random: &mut Random, longest: u8) -> Vec<Key> {
    let addr = random.v6();
    (0..=longest)
        .map(|len| Key::Prefix(v6(addr, len).into()))
        .collect()
}

fn v4_every_length(random: &mut Random, longest: u8) -> Vec<Key> {
    let addr = random.v4();
    (0..=longest)
        .map(|len| Key::Prefix(v4(addr, len).into()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_has_each_network_once_and_no_bad_line() {
        let file = std::env::temp_dir().join(format!("slash-lab-{}.txt", std::process::id()));
        let read = |text: &str| {
            std::fs::write(&file, text).unwrap();
            Public::read(&[file.to_str().unwrap()])
        };
        let v4 = "10.0.0.0/8\n10.0.0.0/9\n10.0.0.0/10\n";
        let v6 = "2001:db8::/32\n2001:db8::/33\n2001:db8::/34\n2001:db8::/35\n";
        let public = read(&format!("{v4}{v6}192.0.2.0/24\n192.0.2.1/24\n")).unwrap();
        assert_eq!(public.unwrap().mixed().len(), 8);
        // The fourth IPv4 network is a repeat.
        let error = read(&format!("{v4}{v6}10.0.0.1/8\n")).err().unwrap();
        assert!(error.contains("3 IPv4 networks, and needs at least 4"));
        let error = read("192.0.2.0/24\n").err().unwrap();
        assert!(error.contains("needs at least"));
        let error = read("192.0.2.0/24\n2001:db8::/129\n").err().unwrap();
        assert!(error.contains("line 2"));
        std::fs::remove_file(&file).unwrap();
        assert!(Public::read(&[]).unwrap().is_none());
    }

    #[test]
    fn paths_are_distinct_and_as_many_as_asked() {
        let mut random = Random(1);
        let prefixes: Vec<Prefix> = scattered_v6(&mut random, 1000)
            .into_iter()
            .map(Prefix::V6)
            .collect();
        let paths = paths(&mut random, &prefixes, 1001);
        assert_eq!(distinct(paths.into_iter()).count(), 1001);
    }
}
