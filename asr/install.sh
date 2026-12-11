#!/bin/sh
# Compila rondine-asr in ~/.local/bin e scarica il modello (inglese,
# spagnolo, italiano, portoghese) nei dati di Rondine.
set -eu
cd "$(dirname "$0")"
rev=5144cc9dc6251fc6f451d59f3431e1664ab07fc3
url=https://raw.githubusercontent.com/dkaraush/tinyasr/$rev/models
dir="${XDG_DATA_HOME:-$HOME/.local/share}/rondine/asr"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
curl -fsSL "$url/en-es-it-pt.tzf.gz" -o "$tmp/model.tzf.gz"
curl -fsSL "$url/silero_vad.onnx.gz" -o "$tmp/vad.onnx.gz"
(cd "$tmp" && sha256sum -c --quiet <<'SUM'
7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20  model.tzf.gz
4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13  vad.onnx.gz
SUM
)
gunzip "$tmp"/*.gz
cargo build --release --locked
mkdir -p "$dir" "$HOME/.local/bin"
cp "$tmp/model.tzf" "$tmp/vad.onnx" "$dir/"
install -m755 target/release/rondine-asr "$HOME/.local/bin/rondine-asr"
