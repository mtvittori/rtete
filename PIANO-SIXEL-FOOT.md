# Piano: sticker su foot (sixel)

Scritto il 21/10/2026. Stato: da fare.

## Perché

rtete disegna gli sticker solo con il kitty graphics protocol (`src/kitty.rs`).
foot non lo supporta: supporta **sixel**. Oggi su foot rtete funziona, ma gli
sticker restano etichette emoji (`env_terminal_supports()` è false, nessun
escape grafico parte).

jellyfin-tui mostra le copertine su foot perché usa `ratatui-image` (11.0.4,
con `icy_sixel`), che sceglie fra kitty / sixel / iTerm2 / halfblocks.

## Scelta di fondo

Modulo **sixel scritto a mano** accanto a `kitty.rs`, non `ratatui-image`:

- `ratatui-image` 11 chiede probabilmente un ratatui più nuovo del nostro 0.29:
  servirebbe aggiornare ratatui e riscrivere i punti di `view.rs` che emettono
  `Cmd::Place`.
- Il rilevamento con richiesta al terminale su stdin (`Picker::from_query_stdio`)
  non serve, quindi niente rischio di mangiare la prima riga del login:
  - foot si riconosce da `TERM=foot*`, che imposta sempre;
  - la dimensione delle celle in pixel arriva da `crossterm::terminal::window_size()`
    (ioctl `TIOCGWINSZ`, non legge stdin).
- Stesso schema di `kitty.rs`. Unica dipendenza nuova: `icy_sixel`.

## Passi

1. **Rilevamento.** `kitty::startup_detect()` diventa una scelta
   `Kitty | Sixel | None`. Sixel se `TERM` comincia con `foot` oppure con
   `RTETE_FORCE_SIXEL`. Kitty resta prioritario dove c'è.

2. **Dimensione delle celle.** All'avvio e a ogni `Event::Resize`, calcolare
   `CELL_W`/`CELL_H` dai pixel di `window_size()` diviso colonne e righe (oggi
   stime fisse 10×20). Sixel lavora in pixel veri, qui serve precisione.
   `RTETE_CELL_W/H` resta come forzatura.

3. **Nuovo `src/sixel.rs`:**
   - legge il PNG e lo scala a `cols*cell_w × rows*cell_h` (APNG: solo il primo frame);
   - lo codifica con `icy_sixel`;
   - tiene in cache la stringa sixel per `(path, cols, rows)`: una codifica sola;
   - `draw` = `MoveTo(x,y)` + stringa in cache.

4. **Il punto difficile: le immagini vecchie.** Sixel non ha id: i pixel restano
   finché qualcuno riscrive quelle celle, e ratatui riscrive solo le celle che
   cambiano. Scorrendo restano pezzi di sticker vecchi. Rimedio in `frame_end`:
   - confrontare con il frame precedente (come già fa `kitty.rs`);
   - se un'immagine è sparita o si è spostata: cancellare le sue celle con spazi
     scritti a mano, poi forzare ratatui a ridisegnarle. Il modo più semplice è
     `terminal.clear()` solo in quel caso (ridisegno completo, niente flicker a
     ogni frame);
   - riemettere solo le immagini nuove o spostate. Uno sticker fermo non si
     ritrasmette.

5. **Celle sotto l'immagine.** In `view.rs` le celle del rettangolo `Place`
   devono restare vuote e stabili. Se ratatui ci scrive sopra (es. "(in arrivo…)",
   la barra di selezione), i pixel spariscono: in quei casi forzare il ridisegno
   dell'immagine.

6. **Smistamento.** In `main.rs` (ciclo `frame_begin` / `draw_png` / `frame_end`)
   passare da un piccolo modulo `gfx` che smista verso `kitty` o `sixel`.
   In `term.rs`, `clear_all` smista allo stesso modo (per sixel basta uscire
   dallo schermo alternativo).

7. **Launcher.** In `misc/rtete` eseguire direttamente se `TERM` è `foot*`.
   Se foot deve diventare il terminale principale, metterlo prima di kitty
   nell'ordine di scelta.

8. **Verifica.** Su foot: sticker in chat, scorrimento veloce, cambio chat,
   resize, uscita con Ctrl+C senza residui. Poi un giro su kitty per controllare
   che non sia cambiato niente.

## Rischi

- **Flicker o pezzi residui allo scorrimento**: è il passo 4, lì va speso il tempo.
- **Velocità**: molti sticker grandi insieme = parecchi KB per frame. Ci pensano la
  cache del passo 3 e il "riemetti solo se è cambiato".
- **Animazioni**: su sixel solo il primo frame (su kitty oggi probabilmente uguale).

Stima: 200-300 righe nuove, quasi tutte in `sixel.rs`, più piccoli ritocchi a
`main.rs`, `kitty.rs`, `term.rs` e `misc/rtete`.

## Collegato: colori del tema

Indipendente dal sixel. rtete non segue il tema Omarchy perché `src/styles.rs`
usa colori RGB fissi (`Color::Rgb(...)`), che saltano la palette del terminale.
jellyfin-tui (tema `"Dark"`) usa i colori del terminale, e foot li prende da
`~/.local/state/omarchy/current/theme/foot.ini`.

Correzione: `Color::Reset` per `BG`/`FG`, colori ANSI per il resto (es.
`Color::DarkGray` per `FAINT`, `Color::Red`/`Color::LightRed` per `ACCENT` e
`WARNING`), `Modifier::REVERSED` al posto di `SELECT`/`ON_SELECT`.
