# vhrd_cli: library crates for Rust CLIs, plus the CLI UX guide (docs/ux-guide.md).

# `just jobs=N RECIPE` caps build and test parallelism for that run; unset leaves what the environment says, or the
# CPU count
jobs := ""
export CARGO_BUILD_JOBS := if jobs != "" { jobs } else { env_var_or_default('CARGO_BUILD_JOBS', num_cpus()) }
export NEXTEST_TEST_THREADS := if jobs != "" { jobs } else { env_var_or_default('NEXTEST_TEST_THREADS', 'num-cpus') }

# Bare `just` only lists the recipes
default:
    @just --list

# The tests. `just test`: all of them (test-all). `just test --changed`: only the workspace crates changed against
# main and the crates that depend on them (needs tpm on PATH: `tpm test changed`); without tpm it runs them all.
test *flags:
    {{ if flags == "--changed" { "changedtests run" } else if flags == "" { just_executable() + " test-all" } else { error("just test: unknown " + flags + " (--changed or nothing)") } }}

# Every test through nextest, then the doc tests (nextest doesn't run those)
test-all:
    cargo nextest run --workspace
    cargo test --workspace --doc

# Checks only, never edits: clippy (warnings are errors; vc_settings on wasm32 too), formatting, no unused dependency
lint:
    cargo clippy --workspace --all-targets -- -D warnings
    cargo clippy -p vc_settings --target wasm32-unknown-unknown -- -D warnings
    cargo fmt --all --check
    cargo machete

# Build with the deploy profile. The crates are libraries that CLIs depend on, so nothing goes on PATH yet; the
# example CLI (vc_template, v0.2) will be installed here.
install:
    cargo build --profile deploy --locked --workspace

# Bring this checkout up to main and build it
deploy:
    test -z "$(git status --porcelain)" || { echo "local changes, commit or move them first:" >&2; git status --short >&2; exit 1; }
    git pull --ff-only
    just install
