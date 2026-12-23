#!/bin/sh
# Fetches pMARS, the reference Core War simulator, and builds it twice for `cargo run -p pmars-check`:
#   target/ext/pmars/src/pmars       server build, for assembling and for results
#   target/ext/pmars-cdb/src/pmars   with the cdb debugger, for reading memory and processes
# pMARS is GPL-2.0. It is only run as a program here; none of it is part of Segfight.
set -eu

commit=950cb17d74f77360e7b7d298f574d76a51bf9d42
ext="$(cd "$(dirname "$0")/.." && pwd)/target/ext"
mkdir -p "$ext"

build() { # folder, make target
    dir="$ext/$1"
    if [ "$(git -C "$dir" rev-parse HEAD 2>/dev/null)" != "$commit" ] || [ ! -d "$dir/.git" ]; then
        rm -rf "$dir"
        git init -q "$dir"
        git -C "$dir" fetch -q --depth 1 https://github.com/pmars-org/pmars "$commit"
        git -C "$dir" checkout -q FETCH_HEAD
    fi
    # The sources are C89, which new compilers no longer accept by default.
    (cd "$dir/src" && make -s clean && rm -f pmars && CFLAGS='-std=gnu89 -w' make -s "$2")
    test -x "$dir/src/pmars"
    echo "$dir/src/pmars"
}

build pmars server
build pmars-cdb default
