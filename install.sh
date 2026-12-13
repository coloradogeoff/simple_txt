#!/bin/sh
set -eu
cd "$(dirname "$0")"
if [ "$(uname -s)" != Darwin ]; then
    printf 'On Linux, use cargo install --path . --locked\n' >&2
    exit 1
fi
cargo build --release --locked
sh scripts/bundle.sh release
mkdir -p "$HOME/Applications" "$HOME/bin"
ditto dist/txt.app "$HOME/Applications/txt.app"
cp scripts/txt "$HOME/bin/txt"
chmod +x "$HOME/bin/txt"
printf 'Installed ~/Applications/txt.app and ~/bin/txt\nRun: txt file.txt\n'
