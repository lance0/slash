//! A map of any keys answers like a model keyed by what the keys mean.
#![no_main]

mod raw;

use std::collections::{BTreeMap, HashMap};

use libfuzzer_sys::arbitrary::{self, Arbitrary};
use libfuzzer_sys::fuzz_target;
use raw::{Identity, Key, Raw};
use rustc_hash::FxBuildHasher;

#[derive(Arbitrary, Debug)]
enum Do {
    Insert,
    Get,
    Remove,
}

#[derive(Arbitrary, Debug)]
enum Which {
    New(Raw),
    /// An earlier key, or one a single bit away from it.
    Again {
        index: u8,
        flip: Option<u8>,
    },
}

fuzz_target!(|ops: Vec<(Do, Which)>| {
    let mut map: HashMap<Key, usize, FxBuildHasher> = HashMap::default();
    let mut model: BTreeMap<Identity, usize> = BTreeMap::new();
    let mut seen: Vec<Raw> = Vec::new();
    for (step, (action, which)) in ops.into_iter().enumerate() {
        let raw = match which {
            Which::New(raw) => raw,
            Which::Again { .. } if seen.is_empty() => continue,
            Which::Again { index, flip } => {
                let raw = seen[usize::from(index) % seen.len()];
                flip.map_or(raw, |bit| raw.flip(bit))
            }
        };
        seen.push(raw);
        let Some((key, identity)) = raw.build() else {
            continue;
        };
        match action {
            Do::Insert => assert_eq!(map.insert(key, step), model.insert(identity, step)),
            Do::Get => assert_eq!(map.get(&key), model.get(&identity)),
            Do::Remove => assert_eq!(map.remove(&key), model.remove(&identity)),
        }
        assert_eq!(map.len(), model.len());
    }
});
