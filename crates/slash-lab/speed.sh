#!/usr/bin/env bash
# Builds and runs the speed test of design section 6. Building and measuring are separate
# steps, because no compiler may run during a measurement. Linux only.
#
#   speed.sh build BUILDS
#   speed.sh run BUILDS RESULTS CORE [--smoke] [FILE...]
#
# BUILDS holds the three builds, and RESULTS is a new directory for what they print. Each FILE
# holds public routes, one prefix per line, with both families among them.
set -euo pipefail

aligns=(4 5 6)
# Process names, and not command lines: Rust, C and C++ compilers, assemblers and linkers, with
# a version or a target such as x86_64-linux-gnu-gcc. The kernel cuts names at 15 characters.
compilers='cargo|cargo-.*|rustc|rustdoc|clippy-driver'
compilers+='|(cc|c\+\+|gcc|g\+\+|cc1|cc1plus|clang|clang\+\+|lto1|collect2|as)(-[0-9.]+)?'
compilers+='|(ld|ld\.(bfd|gold|lld|mold)|lld|ld\.lld|rust-lld|mold)(-[0-9.]+)?|.*-linux-g.*'
here=$(cd "$(dirname "$0")" && pwd)

usage() {
    sed -n '5,9s/^# \{0,1\}//p' "$0" >&2
    exit 2
}

# Design section 6 wants every arm's hash inlined, or none. Fx always should be, in the timed
# loops and in the table code made for them. The std hasher is called, by every arm alike.
check_inlining() {
    objdump -d --no-show-raw-insn -C "$1" | awk '
        /^[0-9a-f]+ <.*>:$/ {
            finish()
            std = /RandomState/
            # Table code that the std hasher shares with inserts is not timed.
            timed = /speed::timed_/ && !/speed::Stored/ && (!std || / <slash_lab::speed::timed_/)
        }
        timed && $2 ~ /^(call|bl)/ && /BuildHasher>::|Hasher>::|Hash>::|hash_bytes/ { called = 1 }
        function finish() { if (timed) { loops[std]++; calls[std] += called }; called = 0 }
        END {
            finish()
            printf "inlining: %d of %d functions call Fx, and %d of %d call the std hasher\n",
                calls[0], loops[0], calls[1], loops[1]
            exit !(loops[0] && loops[1] && !calls[0] && calls[1] == loops[1])
        }'
}

build() {
    mkdir -p "$1"
    local builds commit align
    builds=$(cd "$1" && pwd)
    rm -f "$builds/binaries.txt"
    cd "$here/../.."
    commit=$(git rev-parse HEAD)
    [ -z "$(git status --porcelain)" ] || commit="$commit, with changes"
    for align in "${aligns[@]}"; do
        RUSTFLAGS="-C llvm-args=-align-all-functions=$align" \
            cargo build --release --locked -p slash-lab --target-dir "$builds/align-$align"
    done
    cd "$builds"
    sha256sum align-*/release/slash-lab >sums.txt
    if [ "$(cut -d' ' -f1 sums.txt | sort -u | wc -l)" -ne "${#aligns[@]}" ]; then
        echo "two builds are the same, so they say nothing about code layout" >&2
        exit 1
    fi
    {
        echo "commit $commit"
        rustc --version
        cat sums.txt
        for align in "${aligns[@]}"; do
            check_inlining "align-$align/release/slash-lab"
        done
    } | tee unchecked.txt
    # A build that failed a check has no binaries.txt, and can't be run.
    mv unchecked.txt binaries.txt
}

# The other half of a core, or nothing if it has none. Fails if that can't be read.
sibling_of() {
    local list part cpus=()
    list=$(<"/sys/devices/system/cpu/cpu$1/topology/thread_siblings_list") || return 1
    [[ $list =~ ^[0-9]+([-,][0-9]+)*$ ]] || return 1
    for part in ${list//,/ }; do
        mapfile -t -O "${#cpus[@]}" cpus < <(seq "${part%-*}" "${part#*-}" | grep -vx "$1")
    done
    [ "${#cpus[@]}" -le 1 ] || return 1
    echo "${cpus[*]}"
}

# Once a second: the time, the load, how many compilers run, and how long the sibling core has
# been busy, or "none" without a sibling. It stays off the measured core and its sibling.
watch() {
    local sibling=$1 load running busy
    while :; do
        read -r load _ </proc/loadavg
        running=$(pgrep -xc "$compilers") || true
        busy=none
        if [ -n "$sibling" ]; then
            busy=$(awk -v cpu="cpu$sibling" '$1 == cpu { print $2 + $3 + $4 + $7 + $8 + $9 }' /proc/stat) || true
            busy=${busy:-unknown}
        fi
        printf '%s\t%s\t%s\t%s\n' "$(date +%s%3N)" "$load" "$running" "$busy"
        sleep 1
    done
}

run() {
    local builds results=$2 core=$3 sibling others align binary
    builds=$(cd "$1" && pwd)
    shift 3
    [ -f "$builds/binaries.txt" ] || { echo "no finished builds in $builds" >&2; exit 1; }
    (cd "$builds" && sha256sum --quiet -c sums.txt)
    if ! sibling=$(sibling_of "$core"); then
        echo "can't tell which core is the sibling of core $core" >&2
        exit 1
    fi
    echo "core $core, sibling ${sibling:-none}" >&2
    # Fails if it exists, so that no earlier result is lost.
    mkdir "$results"
    cp "$builds/binaries.txt" "$results/"
    : >"$results/inputs.txt"
    local file
    for file in "$@"; do
        [ "$file" = --smoke ] || (cd "$(dirname "$file")" && sha256sum "$(basename "$file")") \
            >>"$results/inputs.txt"
    done

    others=$(seq 0 $(($(nproc --all) - 1)) | grep -vxe "$core" -e "${sibling:-$core}" | paste -sd,)
    watch "$sibling" >"$results/watch.tsv" &
    local watcher=$!
    taskset -a -cp "$others" "$watcher" >/dev/null
    # shellcheck disable=SC2064 # The watcher is known now.
    trap "kill $watcher 2>/dev/null || true" EXIT
    sleep 1.5
    for align in "${aligns[@]}"; do
        echo "build $align" >&2
        binary="$builds/align-$align/release/slash-lab"
        # The report refuses a file that came from another build.
        {
            echo "# function alignment: $align"
            echo "# binary: $(sha256sum "$binary" | cut -d' ' -f1)"
            taskset -c "$core" "$binary" speed "$@"
        } >"$results/build-$align.tsv"
    done
    # The log has to go past the end of the last cell.
    sleep 1.5
    kill "$watcher"
    "$builds/align-${aligns[0]}/release/slash-lab" report "$results" | tee "$results/report.txt"
}

case "${1:-}" in
    build) [ $# -eq 2 ] || usage; build "$2" ;;
    run) [ $# -ge 4 ] || usage; run "${@:2}" ;;
    *) usage ;;
esac
