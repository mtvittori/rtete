#!/usr/bin/env python3
"""Le librerie di Telegram, WhatsApp e delle chiamate: cosa c'è di nuovo.

  misc/librerie.py                  versioni in uso e ultime uscite
  misc/librerie.py --pull tg        passa Telegram all'ultima (anche: wa,
                                    chiamate, tutte) e prova a compilare

--pull cambia solo Cargo.toml e Cargo.lock, senza commit né installazione, e
vuole che siano puliti: così per tornare indietro basta un `git checkout`.
"""
import json, os, re, subprocess, sys, urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
os.environ["PATH"] = f"{Path.home()}/.cargo/bin:{os.environ['PATH']}"
# nome breve: (cartella, crate da guardare, tutti i crate da cambiare insieme)
LIBS = {
    "tg": (".", "grammers-client", ["grammers-client", "grammers-session"]),
    "wa": (".", "whatsapp-rust", ["whatsapp-rust", "whatsapp-rust-sqlite-storage"]),
    "chiamate": ("tgcall", "ntgcalls", ["ntgcalls"]),
}


def key(v):
    nums, _, pre = v.split("+")[0].partition("-")
    word, num = re.fullmatch(r"(.*?)\.?(\d*)", pre).groups()
    return [int(n) for n in nums.split(".")], not pre, word, int(num or 0)


def in_use(folder, crate):
    lock = (ROOT / folder / "Cargo.lock").read_text()
    return re.search(rf'^name = "{crate}"\nversion = "(.+)"', lock, re.M)[1]


def latest(crate, current):
    req = urllib.request.Request(
        f"https://index.crates.io/{crate[:2]}/{crate[2:4]}/{crate}", headers={"User-Agent": "cargo-index-check"}
    )
    rows = [json.loads(r) for r in urllib.request.urlopen(req, timeout=20).read().splitlines()]
    good = [r for r in rows if not r["yanked"] and ("-" in current or "-" not in r["vers"])]
    top = max(good, key=lambda r: key(r["vers"]))
    return top["vers"], (top.get("pubtime") or "")[:10]


def pull(names):
    todo = []
    for n in names:
        folder, main, crates = LIBS[n]
        old = in_use(folder, main)
        new, _ = latest(main, old)
        if key(new) > key(old):
            todo.append((n, folder, crates, old, new))
        else:
            print(f"{n}: già all'ultima ({old})")
    if not todo:
        return 0
    files = sorted({f"{f}/{x}" for _, f, *_ in todo for x in ("Cargo.toml", "Cargo.lock")})
    if subprocess.run(["git", "status", "--porcelain", "--", *files], cwd=ROOT, capture_output=True, text=True, check=True).stdout:
        print("Cargo.toml o Cargo.lock hanno modifiche non salvate: prima un commit.", file=sys.stderr)
        return 1
    for n, folder, crates, old, new in todo:
        toml = ROOT / folder / "Cargo.toml"
        s = toml.read_text()
        for c in crates:
            s, k = re.subn(rf'^({c} = (?:{{ version = )?"=?)[^"]+', rf"\g<1>{new}", s, flags=re.M)
            assert k == 1, f"{c} non trovato in {toml}"
        toml.write_text(s)
        print(f"{n}: {old} → {new}", flush=True)
    ok = True
    for folder in sorted({f for _, f, *_ in todo}):
        cmd = ["misc/build.sh", "--check"] if folder == "." else ["cargo", "check", "--release"]
        ok &= subprocess.run(cmd, cwd=ROOT / folder).returncode == 0
    back = "git checkout -- " + " ".join(files)
    if ok:
        print(f"\nCompila. Ora i test e `misc/build.sh --install` (chiamate: `tgcall/install.sh`).\nPer tornare indietro: {back}")
        return 0
    print(f"\nLa versione nuova ha cambiato qualcosa: il codice va adattato (errori qui sopra).\nPer tornare indietro: {back}")
    return 1


def main():
    args = sys.argv[1:]
    if not args:
        for n, (folder, crate, _) in LIBS.items():
            old = in_use(folder, crate)
            new, date = latest(crate, old)
            print(f"{n:9} {crate:16} {old:12} " + (f"→ {new} ({date})" if key(new) > key(old) else "aggiornata"))
        return 0
    names = list(LIBS) if args[1:] == ["tutte"] else args[1:]
    if args[0] != "--pull" or not names or not set(names) <= set(LIBS):
        print(__doc__)
        return 0 if args[0] in ("-h", "--help") else 2
    return pull(names)


sys.exit(main())
