#!/bin/sh
# Builds the plugin's helper into plugin/bin: for this computer, or for release
#   --all    macOS and Linux on arm64 and x86_64; needs macOS and Docker
#   --mac    macOS on both; needs macOS
#   --linux  Linux on this computer's processor; needs Docker
set -eu
cd "$(dirname "$0")/.."

# Without this, the programs would name folders on the computer that built them.
export RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=$PWD=segfight"

mac() {
	cargo build --release --quiet -p segfight-helper --target "$1-apple-darwin"
	cp "target/$1-apple-darwin/release/segfight" "plugin/bin/segfight-Darwin-$2"
}

# Static, so that it runs on any distribution.
linux() {
	docker run --rm --platform "linux/$1" -v "$PWD:/src:ro" -v "$PWD/target/linux-$2:/target" \
		-w /src -e CARGO_TARGET_DIR=/target rust:1-alpine \
		cargo build --release --quiet --locked -p segfight-helper
	cp "target/linux-$2/release/segfight" "plugin/bin/segfight-Linux-$2"
}

case "${1:-}" in
--all)
	mac aarch64 arm64
	mac x86_64 x86_64
	linux arm64 aarch64
	linux amd64 x86_64
	;;
--mac)
	mac aarch64 arm64
	mac x86_64 x86_64
	;;
--linux)
	case "$(uname -m)" in
	arm64 | aarch64) linux arm64 aarch64 ;;
	*) linux amd64 x86_64 ;;
	esac
	;;
*)
	cargo build --release --quiet -p segfight-helper
	cp target/release/segfight "plugin/bin/segfight-$(uname -s)-$(uname -m)"
	;;
esac
