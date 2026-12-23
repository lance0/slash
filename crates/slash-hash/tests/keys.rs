//! Construction, identity, errors and text.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use slash_hash::{
    Addr, Path, Prefix, PrefixError, V4Addr, V4Path, V4Prefix, V6Addr, V6Path, V6Prefix,
};

const V4: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 1);
const V6: Ipv6Addr = Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1);

// Construction works in const context.
const DOCS: V6Prefix = match V6Prefix::strict(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 0), 32) {
    Ok(key) => key,
    Err(_) => panic!("valid prefix"),
};

#[test]
fn bad_lengths_are_errors() {
    for len in 33..=u8::MAX {
        for result in [V4Prefix::new(V4, len), V4Prefix::strict(V4, len)] {
            let error = result.unwrap_err();
            assert!(matches!(error, PrefixError::LengthOutOfRange { len: l, max: 32 } if l == len));
        }
    }
    for len in 129..=u8::MAX {
        for result in [V6Prefix::new(V6, len), V6Prefix::strict(V6, len)] {
            let error = result.unwrap_err();
            assert!(
                matches!(error, PrefixError::LengthOutOfRange { len: l, max: 128 } if l == len)
            );
        }
    }
}

#[test]
fn strict_refuses_host_bits() {
    assert!(matches!(
        V6Prefix::strict(V6, 64),
        Err(PrefixError::HostBitsSet)
    ));
    assert!(matches!(
        V4Prefix::strict(V4, 24),
        Err(PrefixError::HostBitsSet)
    ));
}

#[test]
fn new_is_idempotent_and_strict_accepts_exactly_what_it_leaves_unchanged() {
    for addr in [V4, Ipv4Addr::UNSPECIFIED, Ipv4Addr::BROADCAST] {
        for len in 0..=32 {
            let key = V4Prefix::new(addr, len).unwrap();
            assert_eq!(V4Prefix::new(key.addr(), len).unwrap(), key);
            assert_eq!(V4Prefix::strict(key.addr(), len).unwrap(), key);
            assert_eq!(V4Prefix::strict(addr, len).is_ok(), key.addr() == addr);
            assert_eq!(key.prefix_len(), len);
        }
    }
    for addr in [V6, Ipv6Addr::UNSPECIFIED, Ipv6Addr::from(u128::MAX)] {
        for len in 0..=128 {
            let key = V6Prefix::new(addr, len).unwrap();
            assert_eq!(V6Prefix::new(key.addr(), len).unwrap(), key);
            assert_eq!(V6Prefix::strict(key.addr(), len).unwrap(), key);
            assert_eq!(V6Prefix::strict(addr, len).is_ok(), key.addr() == addr);
            assert_eq!(key.prefix_len(), len);
        }
    }
}

#[test]
fn length_is_part_of_the_identity() {
    let zero = Ipv6Addr::UNSPECIFIED;
    assert_ne!(
        V6Prefix::new(zero, 0).unwrap(),
        V6Prefix::new(zero, 1).unwrap()
    );
    let zero = Ipv4Addr::UNSPECIFIED;
    assert_ne!(
        V4Prefix::new(zero, 0).unwrap(),
        V4Prefix::new(zero, 1).unwrap()
    );
}

#[test]
fn display_and_debug_print_the_same_text() {
    let v4 = V4Prefix::new(V4, 24).unwrap();
    assert_eq!(
        (v4.to_string(), format!("{v4:?}")),
        ("192.0.2.0/24".into(), "192.0.2.0/24".into())
    );
    assert_eq!(
        (DOCS.to_string(), format!("{DOCS:?}")),
        ("2001:db8::/32".into(), "2001:db8::/32".into())
    );
}

#[test]
fn errors_explain_themselves() {
    let error: Box<dyn std::error::Error> = Box::new(V4Prefix::new(V4, 33).unwrap_err());
    assert_eq!(
        error.to_string(),
        "prefix length 33 is out of range, the maximum is 32"
    );
    assert_eq!(
        PrefixError::HostBitsSet.to_string(),
        "address has host bits set"
    );
}

#[test]
fn paths_keep_every_field() {
    let net = V4Prefix::new(V4, 24).unwrap();
    for id in [0, 1, u32::MAX] {
        let (v4, v6) = (V4Path::new(net, id), V6Path::new(DOCS, id));
        assert_eq!((v4.prefix(), v4.path_id()), (net, id));
        assert_eq!((v6.prefix(), v6.path_id()), (DOCS, id));
        assert_ne!(v4, V4Path::new(net, id ^ 1));
        assert_ne!(v6, V6Path::new(DOCS, id ^ 1));
    }
}

#[test]
fn families_never_mix() {
    let mapped = Ipv4Addr::to_ipv6_mapped(&V4);
    assert_ne!(Addr::from(IpAddr::V6(mapped)), Addr::from(IpAddr::V4(V4)));
    assert_eq!(
        Addr::from(IpAddr::V6(mapped).to_canonical()),
        Addr::from(V4Addr::new(V4))
    );
    assert_eq!(Addr::from(IpAddr::V6(V6)), Addr::from(V6Addr::new(V6)));
}

#[test]
fn every_key_prints_like_its_debug() {
    let net = V4Prefix::new(V4, 24).unwrap();
    let texts = [
        (format!("{0} {0:?}", V4Addr::new(V4)), "192.0.2.1"),
        (format!("{0} {0:?}", V6Addr::new(V6)), "2001:db8::1"),
        (format!("{0} {0:?}", Prefix::from(net)), "192.0.2.0/24"),
        (
            format!("{0} {0:?}", Path::from(V4Path::new(net, 7))),
            "192.0.2.0/24 path 7",
        ),
        (
            format!("{0} {0:?}", Path::from(V6Path::new(DOCS, 7))),
            "2001:db8::/32 path 7",
        ),
        (
            format!("{0} {0:?}", Addr::from(V6Addr::new(V6))),
            "2001:db8::1",
        ),
    ];
    for (printed, text) in texts {
        assert_eq!(printed, format!("{text} {text}"));
    }
}
