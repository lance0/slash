//! Two keys are equal, and feed a hasher the same input, only if they mean the same thing.
#![no_main]

mod raw;

use std::hash::{Hash, Hasher};

use libfuzzer_sys::fuzz_target;
use raw::{Key, Raw};

/// Records each write with its size, so that where one ends is part of the comparison.
#[derive(Default)]
struct Writes(Vec<Vec<u8>>);

impl Hasher for Writes {
    fn write(&mut self, bytes: &[u8]) {
        self.0.push(bytes.to_vec());
    }
    fn finish(&self) -> u64 {
        unreachable!("keys must not call finish")
    }
}

/// What the key inside writes, without `Key`'s own discriminant.
fn writes(key: Key) -> Vec<Vec<u8>> {
    let mut hasher = Writes::default();
    match key {
        Key::Addr(key) => key.hash(&mut hasher),
        Key::Prefix(key) => key.hash(&mut hasher),
        Key::Path(key) => key.hash(&mut hasher),
    }
    hasher.0
}

fuzz_target!(|input: (Raw, Raw, u8)| {
    let (first, second, bit) = input;
    let Some((key, identity)) = first.build() else {
        return;
    };
    for other in [second, first.flip(bit)] {
        let Some((other, other_identity)) = other.build() else {
            continue;
        };
        let same = identity == other_identity;
        assert_eq!(key == other, same);
        let (a, b) = (writes(key), writes(other));
        assert_eq!(a == b, same);
        // The `Hash` contract also asks that neither is the start of the other.
        assert_eq!(a.starts_with(&b) || b.starts_with(&a), same);
    }
});
