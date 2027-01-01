//! Keys in real maps, checked against a model, and with hashers that collide.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher, Hasher, RandomState};
use std::net::{Ipv4Addr, Ipv6Addr};

use rustc_hash::FxBuildHasher;
use slash_hash::{Path, V4Path, V4Prefix, V6Addr, V6Path, V6Prefix};

/// SplitMix64, seeded so that a failure repeats.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

/// Gives every key the same digest.
#[derive(Default)]
struct Same;

impl Hasher for Same {
    fn write(&mut self, _: &[u8]) {}
    fn finish(&self) -> u64 {
        0
    }
}

/// The identity of a route, apart from the library: family, network, length, path ID.
type Identity = (u8, u128, u8, u32);

/// A route from a small space, so that keys repeat.
fn route(random: &mut Random) -> (Path, Identity) {
    let bits = random.next();
    let id = (bits % 3) as u32;
    let net = bits >> 8 & 0x3f;
    if bits & 0x80 == 0 {
        let len = 20 + (bits >> 16 & 3) as u8;
        let addr = 0x0a00_0000 | (net as u32) << 12;
        let network = addr >> (32 - len) << (32 - len);
        let prefix = V4Prefix::new(Ipv4Addr::from(addr | 1), len).unwrap();
        (V4Path::new(prefix, id).into(), (4, network.into(), len, id))
    } else {
        let len = 44 + (bits >> 16 & 7) as u8;
        let addr = 0x2001_0db8 << 96 | u128::from(net) << 78;
        let network = addr >> (128 - len) << (128 - len);
        let prefix = V6Prefix::new(Ipv6Addr::from(addr | 1), len).unwrap();
        (V6Path::new(prefix, id).into(), (6, network, len, id))
    }
}

fn matches_model<S: BuildHasher + Default>(steps: u32) {
    let mut random = Random(1);
    let mut map: HashMap<Path, u32, S> = HashMap::default();
    let mut model: BTreeMap<Identity, u32> = BTreeMap::new();
    for step in 0..steps {
        let (key, identity) = route(&mut random);
        match random.next() % 4 {
            0 | 1 => assert_eq!(map.insert(key, step), model.insert(identity, step)),
            2 => assert_eq!(map.get(&key), model.get(&identity)),
            _ => assert_eq!(map.remove(&key), model.remove(&identity)),
        }
        assert_eq!(map.len(), model.len());
    }
    assert!(model.len() > 100, "the test must keep a real table");
}

#[test]
fn maps_match_a_model() {
    matches_model::<RandomState>(50_000);
    matches_model::<FxBuildHasher>(50_000);
    matches_model::<BuildHasherDefault<Same>>(10_000);
}

/// 4,096 addresses built to share one Fx digest, as in design section 4.
#[test]
#[cfg(target_pointer_width = "64")]
fn colliding_keys_still_look_up() {
    let key = |i: u64| {
        let network = 0x2001_0db8_0000_0000 + i;
        V6Addr::new(Ipv6Addr::from(
            u128::from(network) << 64 | 0x4473_7003_2e8a_1913,
        ))
    };
    let digests = |hash: &dyn Fn(V6Addr) -> u64| -> usize {
        (0..4096)
            .map(|i| hash(key(i)))
            .collect::<HashSet<_>>()
            .len()
    };
    assert_eq!(digests(&|key| FxBuildHasher.hash_one(key)), 1);
    assert_eq!(
        digests(&|key| BuildHasherDefault::<DefaultHasher>::default().hash_one(key)),
        4096
    );

    let map: HashMap<V6Addr, u64, FxBuildHasher> = (0..4096).map(|i| (key(i), i)).collect();
    assert_eq!(map.len(), 4096);
    assert!((0..4096).all(|i| map.get(&key(i)) == Some(&i)));
    assert!(!map.contains_key(&key(4096)));
}

/// 4,096 short IPv6 paths built to share one Fx digest, as in design section 4.
#[test]
#[cfg(target_pointer_width = "64")]
fn colliding_short_paths_still_look_up() {
    let prefix = V6Prefix::new("d308:a385:886a:3f24::".parse().unwrap(), 64).unwrap();
    let key = |i: u32| V6Path::new(prefix, i);
    let digests = |hash: &dyn Fn(V6Path) -> u64| -> usize {
        (0..4096)
            .map(|i| hash(key(i)))
            .collect::<HashSet<_>>()
            .len()
    };
    assert_eq!(digests(&|key| FxBuildHasher.hash_one(key)), 1);
    assert_eq!(
        digests(&|key| BuildHasherDefault::<DefaultHasher>::default().hash_one(key)),
        4096
    );
    let map: HashMap<V6Path, u32, FxBuildHasher> = (0..4096).map(|i| (key(i), i)).collect();
    assert_eq!(map.len(), 4096);
    assert!((0..4096).all(|i| map.get(&key(i)) == Some(&i)));
    assert!(!map.contains_key(&key(4096)));
}
