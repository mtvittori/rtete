#!/usr/bin/env python3
"""Due rondine-tgcall che si chiamano fra loro su questo computer.

Microfono e webcam sono finti (un tono e un video di prova), nessuno viene
chiamato e Telegram non c'entra. Esce con 0 se audio e video arrivano in
tutte e due le direzioni.  Uso: prova_locale.py [binario] [secondi]
"""
import base64, collections, json, os, subprocess, sys, tempfile, threading, time

BIN = sys.argv[1] if len(sys.argv) > 1 else os.path.expanduser("~/.local/bin/rondine-tgcall")
SECS = float(sys.argv[2]) if len(sys.argv) > 2 else 12
# il primo di Telegram (g = 3)
P = bytes.fromhex(
    "C71CAEB9C6B1C9048E6C522F70F13F73980D40238E3E21C14934D037563D930F48198A0AA7C14058229493D22530F4DB"
    "FA336F6E0AC925139543AED44CCE7C3720FD51F69458705AC68CD4FE6B6B13ABDC9746512969328454F18FAF8C595F64"
    "2477FE96BB2A941D5BCD1D4AC8CC49880708FA9B378E3C4F3A9060BEE67CF9A4A4A695811051907E162753B56B0F6B41"
    "0DBA74D8A84B2A14B3144E0EF1284754FD17ED950D5965B4B9DD46582DB1178D169C6BC465B0D6FF9CA3928FEF5B9AE4"
    "E418FC15E83EBEA0F87FA9FF5EED70050DED2849F47BF959D956850CE929851F0D8115F635B105EE2E4E15D04B2454BF"
    "6F4FADF034B10403119CD8E3B92FCC5B")
b64 = lambda b: base64.b64encode(b).decode()
tmp = tempfile.mkdtemp(prefix="tgcall-prova-")


class Side:
    def __init__(self, name, tone):
        self.name, self.peer, self.seen, self.states = name, None, collections.Counter(), []
        self.replies, self.cv, self.n = {}, threading.Condition(), 0
        self.wav = f"{tmp}/{name}.raw"
        env = dict(os.environ,
            RONDINE_TGCALL_MIC=f"exec ffmpeg -v quiet -re -f lavfi -i sine=frequency={tone}:sample_rate=48000 -ac 1 -f s16le -",
            RONDINE_TGCALL_SPK=f"exec cat > {self.wav}",
            RONDINE_TGCALL_CAM="exec ffmpeg -v quiet -re -f lavfi -i testsrc=size=640x480:rate=15 -pix_fmt yuv420p -f rawvideo -")
        self.log = open(f"{tmp}/{name}.log", "w")
        self.p = subprocess.Popen([BIN], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.log, text=True, env=env)
        threading.Thread(target=self.read, daemon=True).start()

    def write(self, m):
        self.p.stdin.write(json.dumps(m) + "\n")
        self.p.stdin.flush()

    def read(self):
        for line in self.p.stdout:
            m = json.loads(line)
            ev = m.get("ev")
            if ev == "signaling":
                self.peer.write({"id": 0, "op": "signaling", "user": 1, "data": m["data"]})
            elif ev == "state":
                self.states.append(m["state"])
            elif ev == "video":
                self.seen[m["slot"]] += 1
            elif m.get("id"):
                with self.cv:
                    self.replies[m["id"]] = m
                    self.cv.notify_all()

    def send(self, op, **kw):
        self.n += 1
        n = self.n
        self.write({"id": n, "op": op, "user": 1, **kw})
        return n

    def wait(self, n, op="?"):
        with self.cv:
            if not self.cv.wait_for(lambda: n in self.replies, 20):
                raise SystemExit(f"{self.name}: {op} non risponde, vedi {tmp}")
        r = self.replies[n]
        if "err" in r:
            raise SystemExit(f"{self.name}: {op}: {r['err']} (registri in {tmp})")
        return r

    def call(self, op, **kw):
        return self.wait(self.send(op, **kw), op)


a, b = Side("a", 440), Side("b", 880)
a.peer, b.peer = b, a
try:
    print("versione", a.call("ping").get("version"))
    proto = a.call("protocol")
    for s in (a, b):
        s.call("create")
    dh = lambda: dict(g=3, p=b64(P), random=b64(os.urandom(256)))
    ga_hash = a.call("init_exchange", **dh())["data"]
    gb = b.call("init_exchange", g_a_hash=ga_hash, **dh())["data"]
    ka = a.call("exchange_keys", g_a_or_b=gb, fingerprint=0)
    b.call("exchange_keys", g_a_or_b=ka["g_a_or_b"], fingerprint=ka["fingerprint"])
    ids = [(s, s.send("connect", servers=[], versions=proto["versions"], p2p=True)) for s in (a, b)]
    for s, n in ids:
        s.wait(n, "connect")
    time.sleep(1)
    for s in (a, b):
        s.call("video", on=True)
    time.sleep(SECS)
    ok = True
    for s in (a, b):
        sound = os.path.getsize(s.wav) / 96000 if os.path.exists(s.wav) else 0
        print(f"{s.name}: stati {s.states}, audio ricevuto {sound:.1f} s, video ricevuto {s.seen['remote']}, anteprima {s.seen['local']}")
        ok &= sound > SECS / 2 and s.seen["remote"] > SECS * 4
    for s in (a, b):
        s.call("stop")
    print("OK" if ok else f"NON VA: registri in {tmp}")
finally:
    for s in (a, b):
        s.p.stdin.close()
        try:
            s.p.wait(3)
        except subprocess.TimeoutExpired:
            s.p.kill()
sys.exit(0 if ok else 1)
