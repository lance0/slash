//! Opt-in replay of the cases written by `formal/keys/Vectors.lean`.

use std::hash::{Hash, Hasher};
use std::net::{Ipv4Addr, Ipv6Addr};

use slash_hash::{V4Addr, V4Path, V4Prefix, V6Addr, V6Path, V6Prefix};

/// Prints each write the way the Lean side does.
#[derive(Default)]
struct Writes(Vec<String>);

/// Big-endian hex of a byte block, without leading zeros, the way Lean's `hex` prints it.
fn hex(bytes: &[u8]) -> String {
    let mut out = String::new();
    for &byte in bytes {
        if out.is_empty() {
            if byte == 0 {
                continue;
            }
            out.push_str(&format!("{byte:x}"));
        } else {
            out.push_str(&format!("{byte:02x}"));
        }
    }
    if out.is_empty() {
        out.push('0');
    }
    out
}

impl Hasher for Writes {
    fn write(&mut self, bytes: &[u8]) {
        let label = match bytes.len() {
            16 => "bytes",
            24 => "long",
            _ => panic!("a 16- or 24-byte write"),
        };
        self.0.push(format!("{label}:{}", hex(bytes)));
    }
    fn write_u64(&mut self, word: u64) {
        self.0.push(format!("u64:{word:x}"));
    }
    fn write_u32(&mut self, word: u32) {
        self.0.push(format!("u32:{word:x}"));
    }
    fn finish(&self) -> u64 {
        unreachable!("keys must not call finish")
    }
}

fn answer(network: u128, strict: bool, key: impl Hash) -> String {
    let mut writes = Writes::default();
    key.hash(&mut writes);
    format!("{network:x} {} {}", u8::from(strict), writes.0.join(" "))
}

fn rust(kind: &str, family: &str, addr: u128, len: u8, id: u32) -> String {
    if family == "v4" {
        let addr = Ipv4Addr::from(u32::try_from(addr).unwrap());
        if kind == "addr" {
            return answer(u32::from(addr).into(), true, V4Addr::new(addr));
        }
        let Ok(prefix) = V4Prefix::new(addr, len) else {
            return "invalid".into();
        };
        let network = u32::from(prefix.addr()).into();
        let strict = V4Prefix::strict(addr, len).is_ok();
        match kind {
            "prefix" => answer(network, strict, prefix),
            _ => answer(network, strict, V4Path::new(prefix, id)),
        }
    } else {
        let addr = Ipv6Addr::from(addr);
        if kind == "addr" {
            return answer(addr.into(), true, V6Addr::new(addr));
        }
        let Ok(prefix) = V6Prefix::new(addr, len) else {
            return "invalid".into();
        };
        let network = prefix.addr().into();
        let strict = V6Prefix::strict(addr, len).is_ok();
        match kind {
            "prefix" => answer(network, strict, prefix),
            _ => answer(network, strict, V6Path::new(prefix, id)),
        }
    }
}

#[test]
#[ignore = "run by formal/keys/check.sh"]
fn replay_lean_cases() {
    let path = std::env::var("KEYS_VECTORS").expect("KEYS_VECTORS names the case file");
    let cases = std::fs::read_to_string(path).unwrap();
    let (mut checked, mut differed) = (0, 0);
    for case in cases.lines() {
        let fields: Vec<&str> = case.splitn(6, ' ').collect();
        let [kind, family, addr, len, id, lean] = fields[..] else {
            panic!("bad case: {case}");
        };
        let addr = u128::from_str_radix(addr, 16).unwrap();
        let rust = rust(
            kind,
            family,
            addr,
            len.parse().unwrap(),
            id.parse().unwrap(),
        );
        checked += 1;
        if rust != lean {
            differed += 1;
            if differed == 1 {
                println!("case: {case}\nrust: {rust}");
            }
        }
    }
    println!("checked {checked}, differed {differed}");
    assert!(checked > 0, "no cases");
    assert_eq!(differed, 0, "Rust keys differ from the Lean spec");
}
