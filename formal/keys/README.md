# Key model

Run `just check-keys` from the repository root to check the proofs about the [keys](Keys/Spec.lean) in Lean, and to replay generated cases through `slash-hash`. This is a local check, not a CI gate.

It needs [elan](https://github.com/leanprover/elan), Bash and the Rust toolchain. `lean-toolchain` pins the Lean version, which elan downloads once. The project uses only Lean's core library. Set `KEYS_SEED` to a number to replay another set of cases.

## Proofs

[Proofs.lean](Keys/Proofs.lean) covers every address, length and path ID. It uses no `sorry` and only Lean's standard axioms, which the check confirms.

- `new_eq_iff`: with one length, two addresses build the same prefix exactly when they share the network bits.
- `new_valid`, `rebuild`: `new` always gives a canonical prefix, and rebuilding a key from its parts changes nothing.
- `strict_eq_some_iff`: `strict` accepts exactly the input that `new` leaves alone.
- `writes_injective`: two keys feed a hasher the same writes only if they are the same key, across all six kinds.
- `prefix_free`: the writes of one key never start the writes of another.
- `later_key_never_clashes`: a key added later under an unused tag can't clash with any of these.

`untagged_would_clash` shows why the tag is there: without it, `0.0.0.0` and `0.0.0.0/0` would feed a hasher the same input.

## Replay

The proofs are about the model. The replay connects it to Rust, and it samples: [Vectors.lean](Vectors.lean) writes 100,000 cases with the spec's answers, and [the Rust test](../../crates/slash-hash/tests/model.rs) compares each one. The check then breaks the spec in five ways and requires a difference each time.

Nothing here is about spread. Different writes can still get the same hash, and how often that happens is measured instead.
