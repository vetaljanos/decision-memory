#!/usr/bin/env bash
# Runs the checks of ci.yml on this Mac and sets their result as a status of the HEAD commit on GitHub.
# Usage: check-macos.sh
set -euo pipefail

refuse() {
    echo "check-macos: $1" >&2
    exit 1
}

set_status() {
    trap '' INT TERM HUP # the checks are over; an interrupted request could have set the status or not
    gh api "repos/{owner}/{repo}/statuses/$sha" -f state="$1" -f context='check (macos-local)' >/dev/null
    echo "check-macos: $1 set on $sha"
}

# Without this, bash goes on when a signal reaches it but not the running check.
trap 'refuse "interrupted, no status set"' INT TERM HUP

[ "$(uname -s)" = Darwin ] || refuse "this check runs only on macOS"
command -v cargo >/dev/null || refuse "cargo is not on PATH"
cd "$(git rev-parse --show-toplevel)"
sha=$(git rev-parse HEAD)
changes=$(git status --porcelain --untracked-files=normal)
[ -z "$changes" ] || refuse "the working tree is not clean; commit or remove the changes first"
gh api "repos/{owner}/{repo}/commits/$sha" >/dev/null ||
    refuse "commit $sha was not found on GitHub; push it first, and check that gh is logged in"

if ! {
    cargo fmt --all --check &&
        cargo clippy --workspace --all-targets --locked -- -D warnings &&
        cargo test --workspace --no-fail-fast --locked
}; then
    set_status failure
    exit 1
fi

head=$(git rev-parse HEAD)
changes=$(git status --porcelain --untracked-files=normal)
[ "$head" = "$sha" ] && [ -z "$changes" ] ||
    refuse "HEAD or the working tree changed during the run, no status set; run it again"
set_status success
