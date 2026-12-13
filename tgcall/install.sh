#!/bin/sh
# Compila rondine-tgcall (motore delle chiamate Telegram) in ~/.local/bin.
# Il primo build scarica le librerie precompilate di NTgCalls da GitHub.
set -eu
cd "$(dirname "$0")"
cargo build --release
mkdir -p "$HOME/.local/bin"
install -m755 target/release/rondine-tgcall "$HOME/.local/bin/rondine-tgcall.new"
mv -f "$HOME/.local/bin/rondine-tgcall.new" "$HOME/.local/bin/rondine-tgcall"
