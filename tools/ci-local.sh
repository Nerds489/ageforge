#!/usr/bin/env bash
# Each check is a function that `step` calls by name, which shellcheck cannot follow.
# shellcheck disable=SC2329
# Run here what CI runs (.github/workflows/ci.yml), before pushing: the same commands, in the same order.
#
#     tools/ci-local.sh               every job CI runs on a push: rust, deny, scripts
#     tools/ci-local.sh rust scripts  only the jobs named
#     tools/ci-local.sh --reference   also the frozen Python reference check (CI runs it only when asked)
#
# Every step runs even when an earlier one failed, so one pass shows every failure. The last line is
# "RESULT: pass" or "RESULT: fail", and the exit status says the same.
#
# Nothing in the working tree is left changed: Python's compiled files, the world grown for `verify` and the
# reference check's runs go to temporary folders.
#
# The workflow file itself is checked with actionlint when it is installed. CI's runners do not carry actionlint,
# so it is the one step here that CI does not have; without it the step is skipped and the summary says so.

# The steps below are functions handed to `step` by name, which shellcheck reads as code that is never reached.
# shellcheck disable=SC2317

set -u
cd "$(dirname "$0")/.." || exit 2
[ -d "$HOME/.cargo/bin" ] && PATH="$HOME/.cargo/bin:$PATH"

# Python's compiled files go to a folder of this run's own, not into __pycache__ beside the sources.
PYTHONPYCACHEPREFIX="$(mktemp -d)" || exit 2
export PYTHONPYCACHEPREFIX
trap 'rm -rf "$PYTHONPYCACHEPREFIX"' EXIT

jobs=()
reference=0
for a in "$@"; do
    case "$a" in
        --reference) reference=1 ;;
        rust | deny | scripts) jobs+=("$a") ;;
        -h | --help) sed -n '4,17p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "ci-local: unknown argument: $a (jobs are rust, deny, scripts; the option is --reference)" >&2; exit 2 ;;
    esac
done
[ "${#jobs[@]}" -eq 0 ] && jobs=(rust deny scripts)

failed=0
summary=()

# step NAME COMMAND...: run it, time it, remember how it went
step() {
    local name="$1" t0=$SECONDS rc
    shift
    printf '\n==> %s\n' "$name"
    "$@"
    rc=$?
    if [ "$rc" -eq 0 ]; then
        summary+=("pass  $(printf '%4d' $((SECONDS - t0))) s  $name")
    else
        summary+=("FAIL  $(printf '%4d' $((SECONDS - t0))) s  $name (exit $rc)")
        failed=1
    fi
}

# A tool CI has and this machine lacks is a failure, not a skip: the check was not made.
need() {
    command -v "$1" > /dev/null 2>&1 && return 0
    echo "ci-local: $1 is not installed: $2" >&2
    return 127
}

python_ready() {
    need python3 "the reference check needs Python 3.10 or later" || return
    python3 -c 'import numpy, scipy' || { echo "ci-local: install the Python packages first: pip install -r requirements.txt" >&2; return 1; }
}

# The game as built grows a full-size world, closes it, opens it again, and verify replays its record against the
# saved snapshot (CI's "A saved world verifies against its record").
world_verifies() {
    local world bin rc=0
    world="$(mktemp -d)" || return 2
    bin="${CARGO_TARGET_DIR:-target}/release/ageforge"
    cargo build --locked --release -p ageforge \
        && "$bin" run --years 60 --seed 7 --dir "$world/w" \
        && "$bin" run --years 40 --seed 7 --dir "$world/w" \
        && "$bin" verify --dir "$world/w" || rc=$?
    rm -rf "$world"
    return "$rc"
}

reference_check() {
    local out rc=0
    out="$(mktemp -d)" || return 2
    cargo build --locked --release -p ageforge \
        && AGEFORGE_BIN="${CARGO_TARGET_DIR:-target}/release/ageforge" python3 tools/reference_check.py --seeds 1 --years 100 --out "$out/ref" || rc=$?
    rm -rf "$out"
    return "$rc"
}

for job in "${jobs[@]}"; do
    case "$job" in
        rust)
            step "rust: cargo is installed" need cargo "get Rust from rustup.rs"
            step "rust: clippy" cargo clippy --locked --workspace --release --all-targets -- -D warnings
            step "rust: tests" cargo test --locked --workspace --release
            step "rust: THIRD-PARTY-NOTICES.md lists what the binary links" python3 tools/third_party_notices.py --check
            step "rust: a saved world verifies against its record" world_verifies
            ;;
        deny)
            if need cargo-deny "cargo install cargo-deny --locked (CI uses 0.22.3)"; then
                step "deny: licences, bans and sources" cargo deny --locked check bans licenses sources
                step "deny: advisories" cargo deny --locked check advisories
            else
                summary+=("FAIL     0 s  deny: cargo deny (not installed)")
                failed=1
            fi
            ;;
        scripts)
            if need shellcheck "get it from your distribution (apt install shellcheck)"; then
                step "scripts: shellcheck" shellcheck bin/realm-tui tools/ci-local.sh
            else
                summary+=("FAIL     0 s  scripts: shellcheck (not installed)")
                failed=1
            fi
            if need python3 "the Python tools need Python 3.10 or later"; then
                step "scripts: the Python tools and the frozen reference engine compile" python3 -m compileall -q realm_of_ages tools core/gen_tables.py
            else
                summary+=("FAIL     0 s  scripts: Python compile check (python3 not installed)")
                failed=1
            fi
            if command -v actionlint > /dev/null 2>&1; then
                step "scripts: actionlint (local only)" actionlint .github/workflows/ci.yml
            else
                summary+=("skip     0 s  scripts: actionlint (local only; not installed)")
            fi
            ;;
    esac
done
if [ "$reference" -eq 1 ]; then
    step "reference: Python, NumPy and SciPy are installed" python_ready
    step "reference: the frozen Python engine against the Rust world" reference_check
fi

printf '\n'
printf '%s\n' "${summary[@]}"
if [ "$failed" -eq 0 ]; then echo "RESULT: pass"; else echo "RESULT: fail"; fi
exit "$failed"
