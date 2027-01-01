#!/usr/bin/env bash
# Builds normal and PGO variants of the focused lookup benchmark (pgo_bench), trains the PGO
# profile on a separate synthetic seed, and measures both across three function alignments.
# No library code or hash words change.
#
#   crates/slash-lab/pgo.sh OUTDIR
#
# OUTDIR is a new directory. Each build gets its own cargo target directory and checksum.
# ROUNDS (default 4), PASSES (default 5), ALIGNS (default "4 5 6") may be set in the environment.
# On macOS this uses the llvm-profdata shipped in the Rust toolchain; run
# `rustup component add llvm-tools-preview` first. Timings are for direction only unless the
# machine is quiet and the process is isolated.
set -euo pipefail

out=${1:?usage: pgo.sh OUTDIR}
root=$(cd "$(dirname "$0")/../.." && pwd)
out=$(mkdir -p "$out" && cd "$out" && pwd)
rounds=${ROUNDS:-4}
passes=${PASSES:-5}
read -r -a aligns <<<"${ALIGNS:-4 5 6}"

sysroot=$(rustc --print sysroot)
profdata=$(find "$sysroot" -name llvm-profdata -type f | head -1)
if [ -z "$profdata" ]; then
    echo "no llvm-profdata in $sysroot; run: rustup component add llvm-tools-preview" >&2
    exit 1
fi
sums() {
    if command -v sha256sum >/dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi
}

cd "$root"
rm -rf "$out/profraw" "$out/bin"
mkdir -p "$out/profraw" "$out/bin"
RUSTFLAGS="-Cprofile-generate=$out/profraw" \
    cargo build --release --locked -p slash-lab --bin pgo_bench \
    --target-dir "$out/target-instr"
LLVM_PROFILE_FILE="$out/profraw/train-%p.profraw" \
    "$out/target-instr/release/pgo_bench" --train >/dev/null
"$profdata" merge -sparse "$out/profraw"/train-*.profraw -o "$out/merged.profdata"

for align in "${aligns[@]}"; do
    RUSTFLAGS="-C llvm-args=-align-all-functions=$align" \
        cargo build --release --locked -p slash-lab --bin pgo_bench \
        --target-dir "$out/target-base-$align" >/dev/null
    RUSTFLAGS="-Cprofile-use=$out/merged.profdata -C llvm-args=-align-all-functions=$align" \
        cargo build --release --locked -p slash-lab --bin pgo_bench \
        --target-dir "$out/target-pgo-$align" >/dev/null
    cp "$out/target-base-$align/release/pgo_bench" "$out/bin/base$align"
    cp "$out/target-pgo-$align/release/pgo_bench" "$out/bin/pgo$align"
done
sums "$out"/bin/* >"$out/sums.txt"

names=()
for align in "${aligns[@]}"; do names+=("base$align"); done
for align in "${aligns[@]}"; do names+=("pgo$align"); done
for round in $(seq 1 "$rounds"); do
    echo "round $round: $(uptime)" >&2
    order=("${names[@]}")
    if [ $((round % 2)) -eq 0 ]; then
        order=()
        for ((i = ${#names[@]} - 1; i >= 0; i--)); do order+=("${names[i]}"); done
    fi
    for name in "${order[@]}"; do
        "$out/bin/$name" --passes "$passes" >"$out/$name-r$round.tsv"
    done
done
echo "wrote $out; checksums in $out/sums.txt" >&2
