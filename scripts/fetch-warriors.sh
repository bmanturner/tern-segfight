#!/bin/sh
# Downloads published Core War warriors into target/ext/warriors/<hill>/ and checks those listed in
# crates/pmars-check/warriors.tsv against their SHA-256. The warriors belong to their authors, so only
# names, links and checksums are kept in this repository.
#
# usage: scripts/fetch-warriors.sh [--refresh]    --refresh downloads archives that are already here
set -eu

site=https://asdflkj.net/COREWAR
root="$(cd "$(dirname "$0")/.." && pwd)"
manifest="$root/crates/pmars-check/warriors.tsv"
out="$root/target/ext/warriors"
mkdir -p "$out/archives"
[ "${1:-}" != --refresh ] || rm -f "$out"/archives/*.tar.gz

for path in 88/88 94/94 ICWS/icws ICWS64/icws64 LP/lp NANO/nano ODD/odd TINY/tiny X/x; do
    hill="${path#*/}"
    archive="$out/archives/$hill.tar.gz"
    if [ ! -f "$archive" ]; then
        echo "$site/$path.tar.gz"
        curl -fsSL --retry 3 -A 'segfight fetch-warriors' -o "$archive.part" "$site/$path.tar.gz"
        mv "$archive.part" "$archive"
        sleep 1
    fi
    rm -rf "$out/$hill" "$out/unpack"
    mkdir "$out/unpack"
    tar -xzf "$archive" -C "$out/unpack"
    find "$out/unpack" -name '._*' -exec rm -f {} +
    mv "$out/unpack"/HILL* "$out/$hill"
    rm -rf "$out/unpack"
done

if [ -f "$manifest" ]; then
    if command -v sha256sum >/dev/null; then sum=sha256sum; else sum='shasum -a 256'; fi
    cd "$out"
    if awk -F '\t' '!/^#/ { print $6 "  " $1 }' "$manifest" | $sum -c - >check.log 2>&1; then
        echo "all $(grep -c ': OK$' check.log) listed warriors match their checksums"
    else
        grep -v ': OK$' check.log
        echo 'some warriors changed since they were listed' >&2
        exit 1
    fi
fi
