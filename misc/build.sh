#!/usr/bin/env bash
# Compila Rondine nel modo più rapido e, se chiesto, fa pulizia e installa.
#
#   misc/build.sh                 GUI (gui+whatsapp) col profilo `fast`
#   misc/build.sh --release       build completa (LTO): lenta, per i rilasci
#   misc/build.sh --check         solo `cargo check`, nessun binario
#   misc/build.sh --tui           la TUI `rondine` invece della GUI
#   misc/build.sh --install       copia il binario in ~/.local/bin (con .bak)
#   misc/build.sh --clean         prima cancella le build vecchie: gli altri
#                                 profili (debug, release o fast) e i file
#                                 incrementali stantii di quello che si usa
#   misc/build.sh --clean-only    pulisce e basta
#   misc/build.sh --purge         `cargo clean`: cancella tutto target/
#
# Le opzioni si combinano: `misc/build.sh --clean --install`.
# Se c'è mold (pacman -S mold) lo usa come linker: il link si fa in un attimo.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
export PATH="$HOME/.cargo/bin:$PATH"

profile=fast mode=build clean=0 purge=0 install=0 tui=0
for a in "$@"; do
  case $a in
    --release) profile=release ;;
    --fast) profile=fast ;;
    --check) mode=check ;;
    --tui) tui=1 ;;
    --install) install=1 ;;
    --clean) clean=1 ;;
    --clean-only) clean=1 mode=none ;;
    --purge) purge=1 mode=none ;;
    -h|--help) sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "opzione sconosciuta: $a (vedi --help)" >&2; exit 2 ;;
  esac
done

size() { du -sh "$1" 2>/dev/null | cut -f1; }

if (( purge )); then
  echo "cancello target/ ($(size target))"
  cargo clean
  exit 0
fi

if (( clean )); then
  [[ -d target ]] && echo "target/ prima: $(size target)"
  # gli altri profili: si rifanno da capo se servono
  for p in debug release fast; do
    [[ $p == "$profile" ]] && continue
    [[ -d target/$p ]] && { echo "  via target/$p ($(size target/$p))"; rm -rf "target/$p"; }
  done
  # nel profilo che resta: le sessioni incrementali vecchie (cargo ne lascia
  # una per ogni combinazione di opzioni) e i binari di test
  if [[ -d target/$profile/incremental ]]; then
    find "target/$profile/incremental" -mindepth 1 -maxdepth 1 -mtime +2 -exec rm -rf {} +
  fi
  find "target/$profile/deps" -maxdepth 1 -type f -name 'rondine*' -mtime +2 -delete 2>/dev/null || true
  [[ -d target ]] && echo "target/ dopo: $(size target)"
fi

[[ $mode == none ]] && exit 0

if command -v mold >/dev/null; then
  export RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-fuse-ld=mold"
fi

if (( tui )); then
  bin=rondine
  args=(--features whatsapp --bin rondine)
else
  bin=rondine-gui
  args=(--features gui,whatsapp --bin rondine-gui)
fi

start=$SECONDS
if [[ $mode == check ]]; then
  cargo check --profile "$profile" "${args[@]}"
  echo "check ok in $((SECONDS - start)) s"
  exit 0
fi
cargo build --profile "$profile" "${args[@]}"
out="target/$profile/$bin"
echo "pronto in $((SECONDS - start)) s: $out"

if (( install )); then
  dest="$HOME/.local/bin/$bin"
  mkdir -p "$HOME/.local/bin"
  day=-
  # .bak è sempre la versione appena sostituita; la prima di ogni giorno
  # resta anche come .bak-AAAAMMGG (le build di prova non la cancellano)
  if [[ -f $dest ]]; then
    cp -f "$dest" "$dest.bak"
    day="$dest.bak-$(date +%Y%m%d)"
    [[ -f $day ]] || cp -f "$dest" "$day"
  fi
  # copia su un file nuovo e rinomina: il binario in uso non si tocca
  cp -f "$out" "$dest.new" && mv -f "$dest.new" "$dest"
  echo "installato in $dest (precedente: $dest.bak, del giorno: $day)"
fi
