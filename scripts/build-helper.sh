#!/bin/sh
# Builds the plugin's helper into plugin/bin: for this computer, or with --all for macOS and Linux on
# arm64 and x86_64. --all needs Docker, and works on any computer.
set -eu
cd "$(dirname "$0")/.."

# cargo-zigbuild 0.25.1, which links for all four from Linux.
IMAGE=ghcr.io/rust-cross/cargo-zigbuild@sha256:e98041d7748fa23021dc2ceabd710cf86548bdec7e934da7cc6c152f15566e69

if [ "${1:-}" != --all ]; then
	# Without this, the program would name folders on the computer that built it.
	export RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=$PWD=segfight"
	cargo build --release --quiet -p segfight-helper
	cp target/release/segfight "plugin/bin/segfight-$(uname -s)-$(uname -m)"
	exit 0
fi

mkdir -p target/helpers
docker run --rm -v "$PWD:/src:ro" -v "$PWD/target/helpers:/target" -w /src -e CARGO_TARGET_DIR=/target \
	-e RUSTFLAGS="--remap-path-prefix=/usr/local/cargo=cargo --remap-path-prefix=/src=segfight" \
	"$IMAGE" sh -euc '
		# musl makes the Linux programs static, so that they run on any distribution.
		for target in aarch64-apple-darwin x86_64-apple-darwin aarch64-unknown-linux-musl x86_64-unknown-linux-musl; do
			rustup --quiet target add $target
			cargo zigbuild --release --quiet --locked -p segfight-helper --target $target
		done'
built() { cp "target/helpers/$1/release/segfight" "plugin/bin/segfight-$2"; }
built aarch64-apple-darwin Darwin-arm64
built x86_64-apple-darwin Darwin-x86_64
built aarch64-unknown-linux-musl Linux-aarch64
built x86_64-unknown-linux-musl Linux-x86_64
