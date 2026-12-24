#!/usr/bin/env bash
# Packs the built release executable of one target with all licence texts into target/dist.
# Usage: package.sh TARGET
set -euo pipefail

target=$1
version=$(cargo metadata --format-version 1 --no-deps --locked | jq -r '.packages[0].version' | tr -d '\r')
name="decision-memory-$version-$target"
dist=target/dist
dir="$dist/$name"
licences="$dir/third-party-licences"

exe=decision-memory
case $target in *windows*) exe=decision-memory.exe ;; esac

rm -rf "$dir"
mkdir -p "$licences/rust-standard-library"
cp "target/$target/release/$exe" README.md LICENSE-APACHE LICENSE-MIT "$dir/"
sysroot=$(rustc --print sysroot | tr -d '\r' | tr '\\' '/')
cp "$sysroot/share/doc/rust/COPYRIGHT-library.html" "$licences/rust-standard-library/"

cargo metadata --format-version 1 --locked --filter-platform "$target" |
    jq -r '.resolve.nodes[].id as $id | .packages[] | select(.id == $id and .source != null)
        | "\(.name)-\(.version)|\(.manifest_path | gsub("\\\\"; "/"))"' |
    tr -d '\r' |
    while IFS='|' read -r crate manifest; do
        mkdir "$licences/$crate"
        find "$(dirname "$manifest")" -maxdepth 1 -type f \
            \( -iname 'licen[cs]e*' -o -iname 'unlicen[cs]e*' -o -iname 'copying*' -o -iname 'notice*' \) \
            -exec cp {} "$licences/$crate/" \;
        if [ -z "$(ls -A "$licences/$crate")" ]; then
            echo "no licence text found for $crate" >&2
            exit 1
        fi
    done

cd "$dist"
case $target in
*windows*) 7z a -tzip "$name.zip" "$name" >/dev/null ;;
*) tar -czf "$name.tar.gz" "$name" ;;
esac
rm -rf "$name"
ls -l
