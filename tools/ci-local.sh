#!/usr/bin/env bash
# Each check is a function that `step` calls by name, which shellcheck cannot follow.
# shellcheck disable=SC2329
# Run here what CI runs (.github/workflows/ci.yml), before pushing: the same commands, in the same order.
#
#     tools/ci-local.sh               every job CI runs on a push: rust, tables, scripts
#     tools/ci-local.sh rust tables   only the jobs named
#     tools/ci-local.sh --reference   also the Python reference check (CI runs it only when asked; minutes a seed)
#
# Every step runs even when an earlier one failed, so one pass shows every failure. The last line is
# "RESULT: pass" or "RESULT: fail", and the exit status says the same.
#
# Nothing in the working tree is left changed: core/src/tables.rs is put back after the tables check, Python's
# compiled files and the reference check's runs go to temporary folders.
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
        rust | tables | scripts) jobs+=("$a") ;;
        -h | --help) sed -n '2,15p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "ci-local: unknown argument: $a (jobs are rust, tables, scripts; the option is --reference)" >&2; exit 2 ;;
    esac
done
[ "${#jobs[@]}" -eq 0 ] && jobs=(rust tables scripts)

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

tables_match() {
    local kept rc=0
    kept="$(mktemp)" || return 2
    # kept and put back with its time (-p): a newer time on a source file makes cargo build the whole core again
    cp -p core/src/tables.rs "$kept"
    (cd core && python3 gen_tables.py) || rc=$?
    if [ "$rc" -eq 0 ] && ! diff -u "$kept" core/src/tables.rs; then
        echo "core/src/tables.rs is not what gen_tables.py makes from the Python data" >&2
        rc=1
    fi
    cp -p "$kept" core/src/tables.rs
    rm -f "$kept"
    return "$rc"
}

python_ready() {
    need python3 "the tables job needs Python 3.10 or later" || return
    python3 -c 'import numpy, scipy' || { echo "ci-local: install the Python packages first: pip install -r requirements.txt" >&2; return 1; }
}

reference_check() {
    local out rc=0
    out="$(mktemp -d)" || return 2
    cargo build --release -p ageforge \
        && AGEFORGE_BIN="${CARGO_TARGET_DIR:-target}/release/ageforge" python3 tools/reference_check.py --seeds 1 --years 100 --out "$out/ref" || rc=$?
    rm -rf "$out"
    return "$rc"
}

for job in "${jobs[@]}"; do
    case "$job" in
        rust)
            step "rust: cargo is installed" need cargo "get Rust from rustup.rs"
            step "rust: clippy" cargo clippy --workspace --release --all-targets -- -D warnings
            step "rust: tests" cargo test --workspace --release
            ;;
        tables)
            step "tables: Python, NumPy and SciPy are installed" python_ready
            step "tables: core/src/tables.rs is what gen_tables.py makes" tables_match
            step "tables: the Python reference engine compiles" python3 -m compileall -q realm_of_ages tools core/gen_tables.py
            ;;
        scripts)
            if need shellcheck "get it from your distribution (apt install shellcheck)"; then
                step "scripts: shellcheck" shellcheck bin/build-core bin/realm-tui tools/ci-local.sh
            else
                summary+=("FAIL     0 s  scripts: shellcheck (not installed)")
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
[ "$reference" -eq 1 ] && step "reference: Python reference against the Rust world" reference_check

printf '\n'
printf '%s\n' "${summary[@]}"
if [ "$failed" -eq 0 ]; then echo "RESULT: pass"; else echo "RESULT: fail"; fi
exit "$failed"
