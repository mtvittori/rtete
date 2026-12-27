# Chiamate e videochiamate: consegne per il prossimo agente

## Aggiornamento del 27 dicembre 2026 (vale su quanto segue)

- **WhatsApp:** whatsapp-rust 0.9.0. Le videochiamate partono e si accettano
  come tali (prima: voce, poi webcam); in arrivo si sceglie «Rispondi» o
  «Solo voce». Spegnere la webcam non spegne il video dell'altro. L'immagine
  si raddrizza se l'altro gira il telefono; i fotogrammi portano l'ora di
  ripresa; se se ne perde uno si chiede subito un fotogramma intero.
- La 0.9 aggiorna il formato di `whatsapp.db`: al primo avvio se ne salva una
  copia in `prima-0.9/`, accanto. Per tornare a un binario vecchio vanno
  rimessi quei file (a Rondine chiusa). Migrazione provata su una copia
  dell'archivio vero (test `archivio_vero_si_aggiorna`).
- **Telegram:** ntgcalls 4.0.0-rc04, video dell'altro fino a 640 px (prima
  320) e raddrizzato. `tgcall/prova_locale.py` fa chiamarsi due motori in
  locale con microfono e webcam finti: audio e video passano nei due versi.
- **Eco e rumore:** durante una chiamata `EchoCancel` (`src/call_audio.rs`)
  carica il filtro WebRTC di PipeWire (`module-echo-cancel`) e i due servizi
  usano `rondine_mic`/`rondine_spk`. Misurato: fruscio -15 dB, eco simulata
  sparita, voce -1 dB. Non può togliere l'eco che passa da un *altro*
  apparecchio nella stessa stanza.
- **Da provare dal vivo:** tutto il resto; nessuna chiamata vera fatta con
  queste versioni. `calls.log` ora chiude ogni chiamata WhatsApp coi contatori.
- Librerie nuove: Impostazioni → Librerie, oppure `misc/librerie.py`.

## Stato al 13 dicembre 2026

Scritto, compilato, test passati, installato in `~/.local/bin`. **Nessuna
chiamata reale è ancora stata provata** (l'utente l'ha rimandata).

| Cosa | Dove | Verificato |
|---|---|---|
| Voce WhatsApp 1:1 | `src/backend/wa/call.rs`, `src/call_audio.rs` | test unitari, loopback audio locale |
| Video WhatsApp 1:1 | `src/call_video.rs` + `set_video` in `wa/call.rs` | codifica/decodifica locale, webcam reale (ffmpeg) |
| Voce Telegram 1:1 | `src/backend/tg/call.rs` + programma `tgcall/` (NTgCalls) | scambio DH fra due motori locali: impronte uguali |
| GUI | `call_banner` in `src/gui/ui.rs`, `Msg::Call*` in `main.rs` | compila; non vista dal vivo |

- `tgcall/`: `rondine-tgcall`, programma separato (NTgCalls è LGPL e porta
  WebRTC in C++). Parla a righe JSON su stdin/stdout; `--devices` elenca
  microfoni e altoparlanti e mostra quelli scelti (i predefiniti di
  PipeWire via `pactl`). Si installa con `tgcall/install.sh`.
- Video WhatsApp: webcam MJPEG 640x480 → libx264 baseline 15 fps con `aud=1`
  e divisione in access unit; il video dell'altro si decodifica in RGBA
  640x640 e la GUI lo ridisegna ogni 66 ms. Una richiesta video dell'altro
  mostra «Accetta video».
- **Limiti noti:** whatsapp-rust 0.7 ha il bug
  [#1917](https://github.com/oxidezap/whatsapp-rust/issues/1917) (il video
  1:1 in uscita può non decodificarsi su Android; risolto nella 0.8). Una
  chiamata WhatsApp in arrivo come video si risponde solo in voce. Niente
  video su Telegram. Niente cancellazione dell'eco: usare le cuffie.
- Prossimi passi: prova reale (prima WhatsApp voce, poi Telegram, poi video)
  con una persona scelta dall'utente; poi whatsapp-rust 0.8 per il video.

### Prima prova reale (13/12 sera)

Le chiamate si connettono su WhatsApp e Telegram, ma l'utente non sentiva
l'audio. WhatsApp: con la sola feature `voip-mlow`, l'audio che le app
ufficiali mandano in Opus (anche «escape» dentro MLOW) arriva come
`CallEvent::ForeignAudio` e veniva ignorato → silenzio. Ora `voip-libopus` +
`decode_foreign` in `wa/call.rs` (test `opus_dentro_mlow_diventa_audio`).
Telegram: causa non trovata; attivati `enable_glib_loop(true)` e il log di
NTgCalls. Registro delle chiamate in `calls.log` nella cartella dati (eventi,
stati, conteggi; stderr di `rondine-tgcall`): leggerlo dopo la prossima prova.

Seconda prova (13/12, 20:58): su Telegram il registro mostrava «Unable to set
playout device» e «Failed to initialize recording» (modulo audio interno di
WebRTC). Ora `rondine-tgcall` usa sorgenti `External`: microfono e
altoparlante via `pw-cat` 48 kHz mono (`tgcall/src/io.rs`), webcam via ffmpeg
I420 640x480@15; i fotogrammi (rimpiccioliti a 320) tornano a Rondine come
eventi `video` in base64. Videochiamate: pulsante telecamera nell'intestazione
(Telegram: `requestCall video=true`; WhatsApp: voce, poi webcam a chiamata
connessa) e «Video» nel banner per tutti e due. Provato in locale: microfono
→ motore senza errori, webcam 13 fps. WhatsApp con la correzione Opus non
ancora riprovato.

Sotto, le consegne originali dell'11 dicembre (per il contesto).

## Obiettivo

Telefonate, e poi videochiamate, dentro Rondine (GUI iced 0.14), su WhatsApp e
Telegram. Ordine proposto:

1. voce WhatsApp (la più semplice)
2. voce Telegram
3. video, prima sul servizio che funziona meglio

## Regole

- **Non far squillare nessuno senza l'ok dell'utente**: ogni chiamata di prova
  ha bisogno di una persona che risponda, scelta dall'utente.
- Non avviare un secondo client sulla sessione già aperta: chiudere prima
  Rondine, e solo con l'accordo dell'utente.
- WhatsApp è un client non ufficiale: la libreria avverte che l'account può
  essere sospeso. Non si sa se le chiamate aumentino il rischio: dirlo
  all'utente prima della prima prova.
- Commit e push solo su richiesta. Non modificare `openwiki/` (generata).
- Niente GPL dentro il binario di Rondine senza parlarne: `asr/` è un
  programma separato anche per questo. NTgCalls è LGPL-3.0.

## Architettura utile

- La GUI manda `Request` (`src/send.rs`) al worker del servizio, che risponde
  con `Response`, applicate in `src/sync.rs` allo stato `App` (`src/app.rs`).
- Worker: `src/backend/tg/worker.rs`, `src/backend/wa/worker.rs`.
- Eventi in arrivo: `src/backend/wa/live.rs` (match su `Event::…`, riga ~189);
  `src/backend/tg/live.rs` (`Update::Raw`, riga ~49).
- Pulsanti in testa alla chat: `src/gui/ui.rs`, riga ~1463 (Cerca e pannello
  info): lì vanno quelli di chiamata.
- Icone: `src/gui/icons.rs` (variante nell'enum + `ALL` + disegno + `COUNT`).
- Microfono: `src/gui/rec.rs` registra con ffmpeg (`-f pulse`). Buon modello
  per un processo audio; per le chiamate serve PCM a bassa latenza, e
  `pw-record`/`pw-cat` sono un'alternativa da valutare.
- Processo esterno con stdin/stdout: `src/asr.rs`.

Esempio completo di funzione da imitare, dal pulsante al worker e ritorno:
la trascrizione (`grep -rn -i transcri src`).

## WhatsApp

La `whatsapp-rust` **0.7.0 già in uso contiene le chiamate** (verificato nei
sorgenti in `~/.cargo/registry`), dietro feature non attive:

- `voip-mlow`, oppure `voip-libopus` (richiede libopus; sul PC c'è la 1.6.1);
  `voip` = entrambe. Da aggiungere in `Cargo.toml`.
- Trascinano `webrtc-dtls`, `webrtc-sctp`, `webrtc-data` e altre, **non nella
  cache di cargo**: il primo build va fatto senza `--offline`.

API (`src/client/voip.rs`, `src/voip/facade.rs` della libreria):

| Cosa | Come |
|---|---|
| Chiamare | `client.voip().call(&peer).audio(src, sink).start()` → `CallHandle` |
| In arrivo | `Event::IncomingCall`; `accept(&incoming)`, `reject(&incoming)` |
| Altri eventi | `MissedCall`, `CallEndedElsewhere` (non devono squillare) |
| Durante | `set_muted`, `is_muted`, `hangup`, `events()`, `wait_ended` |
| Video | `start_video`, `accept_video`, `stop_video` |
| Altro | gruppi (`group`, `invite_participant`), `start_screen_share` |

- **Audio:** canali `async_channel` di `Vec<i16>`, PCM 16 kHz mono, frame da
  960 campioni (60 ms). `Receiver` e `Sender` implementano già sorgente e uscita.
  Se l'uscita è lenta i frame vengono scartati.
- **Video:** H.264 Annex-B già codificato, un access unit (`Vec<u8>`) alla
  volta; `rtp_timestamp_stride` = 90000 / fps. Codifica e decodifica sono a
  carico nostro (ffmpeg è plausibile), come il disegno dei fotogrammi in iced.
- Leggere `agent_docs/voip_audio_codecs.md` nella libreria. Codec consigliato
  per partire: MLOW, il percorso PCM predefinito.
- La **0.8.0** è uscita. Issue
  [#1917](https://github.com/oxidezap/whatsapp-rust/issues/1917): il video 1:1
  in uscita non veniva decodificato da Android; chiusa a novembre. Per il video
  conviene provare la 0.8; per la voce basta partire dalla 0.7.

## Telegram

Non esiste una soluzione completa in grammers: ci sono solo i metodi MTProto.

**1. Segnalazione e cifratura, da scrivere.** In `grammers-tl-types` 0.11 ci
sono già (verificato): `phone.getCallConfig`, `requestCall` (flag `video`),
`receivedCall`, `acceptCall`, `confirmCall`, `sendSignalingData`,
`discardCall`; aggiornamenti `updatePhoneCall` e `updatePhoneCallSignalingData`,
da intercettare in `live.rs`. Serve lo scambio Diffie-Hellman descritto in
<https://core.telegram.org/api/end-to-end/video-calls>: controllare i parametri
DH, `g_a_hash`, il fingerprint, e mostrare le emoji di verifica.

**2. Motore audio/video: NTgCalls.** Crate
[`ntgcalls`](https://crates.io/crates/ntgcalls) 4.0.0-beta07 (4 dicembre 2026),
LGPL-3.0, progetto <https://github.com/pytgcalls/ntgcalls>. Dichiara chiamate
private e di gruppo, microfono, camera e schermo. Attenzioni:

- beta, pochissimo usato da Rust;
- il build script **scarica librerie statiche precompilate** da GitHub (~32 MB):
  dirlo all'utente prima di compilarlo;
- possibile conflitto di simboli statici con le altre librerie C del binario
  (è già successo con SQLite, vedi `Cargo.toml`): tenere pronta l'idea di un
  processo separato.

Alternativa di riferimento: `gotd/td` (Go) implementa le chiamate 1:1. La crate
`tgcalls` non compilava su docs.rs: scartata.

## Passi consigliati

1. Build con la feature voip di WhatsApp: verificare che compili e linki (LTO
   attivo, `panic = "abort"`).
2. Modello dati: `CallState` in `App` (in uscita, in arrivo, attiva, finita),
   `Request::Call*`, `Response::Call*`.
3. Audio in locale, senza rete: microfono → canale → altoparlante.
4. Interfaccia: pulsante in testa alla chat, pannello chiamata (durata, muto,
   chiudi), avviso per quelle in arrivo con Rispondi/Rifiuta. Suoneria.
5. Prova reale con una persona scelta dall'utente: prima in uscita, poi in arrivo.
6. Eco: con gli altoparlanti serve la cancellazione (PipeWire ha un modulo
   echo-cancel); per le prime prove, cuffie.

Casi da non dimenticare: chiamata persa, risposta da un altro dispositivo,
rifiuto, occupato, rete caduta, Rondine chiusa a chiamata aperta, chiamata
mentre si registra un vocale (il microfono è uno).

## Build, test, installazione

```sh
cargo build --release --features gui,whatsapp --bin rondine-gui   # ~4-7 min
cargo test --features gui,whatsapp --no-fail-fast
```

- `--offline` va bene finché non si aggiungono dipendenze.
- I build sono lunghi: lanciarli in background.
- Test: 62 su 63. Fallisce `ogni_testo_ha_la_traduzione_inglese`, per cinque
  titoli di gruppi di emoji inutilizzati in `locales/en.txt`; preesistente.
- Traduzioni: ogni testo in `tr("…")`/`trf!` vuole la sua voce in
  `locales/en.txt` (italiano, inglese, riga vuota), e nessuna voce di troppo.
- Installata in `~/.local/bin/rondine-gui`. Fare un backup, copiare a fianco e
  rinominare (il file in uso non si sovrascrive), poi riavviare.
- La trascrizione si installa a parte con `asr/install.sh`.

## Non ancora provato su account veri

Invio dei vocali e loro onda, trascrizione di un vocale reale, ricerca persone
nella nuova chat, membri dei gruppi, messaggi fissati. Provati solo con dati finti o un
audiolibro; un problema qui non dipende dalle chiamate.

## Fonti

- [whatsapp-rust](https://github.com/oxidezap/whatsapp-rust)
- [NTgCalls](https://github.com/pytgcalls/ntgcalls)
- [Chiamate Telegram, protocollo](https://core.telegram.org/api/end-to-end/video-calls)

## 13/12 sera — audio Telegram: il motore vuole Opus

Banco di prova locale: due `rondine-tgcall` che si chiamano tra loro
(script in scratchpad, `loop_test.py`), tono a 440 Hz da A, B salva quello
che riceve.

- L'audio dell'altro arriva sul posto **Playback/Microphone**, non
  Playback/Speaker (in `p2p_call.cpp` le tracce di riproduzione sono
  Microphone/Camera/Screen). Prima non arrivava niente.
- NTgCalls 4.0.0-beta07 (le librerie precompilate, più nuove del sorgente
  del tag) lavora in «passthrough»: `on_frames` consegna **pacchetti Opus**,
  non PCM, e `send_external_frame` si
  aspetta Opus. Il PCM grezzo veniva letto come Opus: rumore dall'altra
  parte («si sente glitchato»).
- Correzione: `io::OpusMic` comprime il microfono (20 ms, 32 kbit/s, FEC) e
  manda `Codec::Opus`; l'altoparlante decodifica con libopus (crate `opus`).
  Prova: tono pulito, 7,9 s ricevuti su 8, nessun salto.
- Video (14/12): stesso discorso. In uscita la webcam passa da un secondo
  ffmpeg (`video::H264Enc`: libx264 ultrafast/zerolatency, AUD per dividere
  i fotogrammi, SPS/PPS su ogni chiave) e va al motore come `Codec::H264`
  (il motore la ricodifica nel codec della chiamata, in prova H265). In
  arrivo `video::RemoteDec` decodifica H264/H265 (Annex B) o VP8/VP9/AV1
  (incapsulati in IVF) con ffmpeg → y4m 320 px → Rondine. Prova locale:
  ~11 fotogrammi/s, immagine corretta.
- Variabili per le prove (non servono in uso normale):
  `RONDINE_TGCALL_MIC`/`_SPK` (comando al posto di pw-cat),
  `RONDINE_TGCALL_MIC_SRC`/`_SPK_SRC` (`shell:`/`file:` sorgenti del motore).
