#!/usr/bin/env bash
# Run from the workspace root. KEYS_SEED selects another set of cases.
set -euo pipefail
seed=${KEYS_SEED:-1}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
PATH=$PATH:$HOME/.elan/bin
command -v lake >/dev/null || {
    echo "lake is required: install elan, https://github.com/leanprover/elan" >&2
    exit 127
}
# From the project directory, so elan reads its pinned toolchain.
# A warning fails the build, which includes any use of `sorry`.
(cd formal/keys && lake build --wfail && lake env lean Axioms.lean) | tee "$work/proofs.log"
[[ $(grep -c 'axioms' "$work/proofs.log") == $(grep -c '^#print axioms' formal/keys/Axioms.lean) ]]
axiom='(propext|Classical\.choice|Quot\.sound)'
if grep 'depends on axioms' "$work/proofs.log" |
    grep -vE "axioms: \[$axiom(, $axiom)*\]\$"; then
    echo "unexpected axiom" >&2
    exit 1
fi

replay() {
    formal/keys/.lake/build/bin/vectors "$seed" "$@" >"$work/cases"
    KEYS_VECTORS="$work/cases" cargo test --locked -p slash-hash --test model -- \
        --ignored --exact replay_lean_cases --nocapture >"$work/replay.log" 2>&1
}
replay 100000 || { cat "$work/replay.log"; exit 1; }
grep -E '^checked' "$work/replay.log"
grep -q '^test result: ok. 1 passed;' "$work/replay.log"

# A broken spec must disagree with Rust. A replay that stops for another reason
# is not a detected difference.
for broken in host length id family low; do
    if replay 3000 "$broken" || ! grep -q 'Rust keys differ from the Lean spec' "$work/replay.log"; then
        cat "$work/replay.log"
        echo "$broken: expected a difference" >&2
        exit 1
    fi
    echo "Rejected: $broken ($(grep -E '^checked' "$work/replay.log"))"
done
