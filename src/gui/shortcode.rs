//! Emoji scritte per nome: `:cuo` propone, `:heart:` si converte da sola.
//! I nomi inglesi sono quelli di GitHub e Slack (crate `emojis`), quelli
//! italiani delle emoji più usate stanno in `IT`.

use unicode_segmentation::UnicodeSegmentation;

/// proposte mostrate al massimo
const MAX: usize = 6;
/// dopo i due punti servono almeno due caratteri: «:D» e «:)» restano tali
const MIN: usize = 2;

/// Nomi italiani delle emoji più usate, in ordine di preferenza: a parità
/// di nome vengono prima delle altre anche con quelli inglesi.
const IT: &[(&str, &str)] = &[
    ("❤️", "cuore amore"),
    ("😂", "risata ridere lacrime"),
    ("🤣", "rotolare risata"),
    ("👍", "pollice ok bene"),
    ("👎", "pollice_giu male"),
    ("😊", "sorriso felice"),
    ("🙂", "sorriso_lieve"),
    ("😉", "occhiolino"),
    ("😍", "innamorato occhi_cuore"),
    ("🥰", "affetto innamorato"),
    ("😘", "bacio bacino"),
    ("😁", "sorriso_largo"),
    ("😅", "sudore sollievo"),
    ("😎", "occhiali figo"),
    ("🤔", "pensare penso boh"),
    ("🙄", "occhi_al_cielo uffa"),
    ("😏", "furbo malizioso"),
    ("😐", "neutro"),
    ("😴", "sonno dormire"),
    ("😢", "triste lacrima"),
    ("😭", "piangere pianto"),
    ("😡", "rabbia arrabbiato"),
    ("🤬", "parolacce"),
    ("😱", "urlo paura"),
    ("😳", "imbarazzo"),
    ("🥺", "supplica cucciolo ti_prego"),
    ("🤯", "esplode sconvolto"),
    ("🥳", "festa festeggiare"),
    ("🤗", "abbraccio"),
    ("🤫", "silenzio zitto"),
    ("🤭", "ops"),
    ("🤢", "nausea schifo"),
    ("🤮", "vomito"),
    ("🤒", "malato febbre"),
    ("🥶", "freddo congelato"),
    ("🥵", "caldo"),
    ("😈", "diavolo"),
    ("💀", "teschio morto"),
    ("💩", "cacca"),
    ("🤡", "pagliaccio"),
    ("👻", "fantasma"),
    ("🤖", "robot"),
    ("👋", "ciao saluto mano"),
    ("🙏", "grazie prego preghiera"),
    ("👏", "applauso bravo"),
    ("💪", "muscolo forza"),
    ("🤞", "dita_incrociate speriamo"),
    ("🤌", "mano_italiana ma_che_vuoi"),
    ("👌", "perfetto"),
    ("✌️", "vittoria pace"),
    ("🤝", "stretta_di_mano accordo"),
    ("🤷", "spallucce non_so"),
    ("🤦", "facepalm"),
    ("👀", "occhi guarda"),
    ("🧡", "cuore_arancione"),
    ("💛", "cuore_giallo"),
    ("💚", "cuore_verde"),
    ("💙", "cuore_blu"),
    ("💜", "cuore_viola"),
    ("🖤", "cuore_nero"),
    ("🤍", "cuore_bianco"),
    ("💔", "cuore_spezzato"),
    ("🔥", "fuoco"),
    ("✨", "scintille brillante"),
    ("⭐", "stella"),
    ("💯", "cento"),
    ("🎉", "festa coriandoli auguri"),
    ("🎂", "torta compleanno"),
    ("🎁", "regalo"),
    ("🎄", "albero natale"),
    ("🎅", "babbo_natale"),
    ("☀️", "sole"),
    ("🌙", "luna"),
    ("🌧️", "pioggia"),
    ("❄️", "neve fiocco"),
    ("🌈", "arcobaleno"),
    ("🌹", "rosa fiore"),
    ("🐶", "cane"),
    ("🐱", "gatto"),
    ("🍕", "pizza"),
    ("🍝", "pasta spaghetti"),
    ("🍦", "gelato"),
    ("☕", "caffe"),
    ("🍺", "birra"),
    ("🍷", "vino"),
    ("🥂", "brindisi cin_cin"),
    ("🏠", "casa"),
    ("🚗", "macchina auto"),
    ("🚆", "treno"),
    ("✈️", "aereo volo"),
    ("🏖️", "spiaggia mare"),
    ("⚽", "calcio pallone"),
    ("🎵", "musica nota"),
    ("📷", "foto fotocamera"),
    ("📞", "telefono chiamata"),
    ("💻", "computer portatile"),
    ("💰", "soldi"),
    ("⏰", "sveglia"),
    ("📅", "calendario"),
    ("📌", "puntina"),
    ("🔗", "collegamento"),
    ("💡", "idea lampadina"),
    ("🚀", "razzo"),
    ("✅", "fatto spunta"),
    ("❌", "no croce"),
    ("⚠️", "attenzione"),
    ("❓", "domanda"),
    ("❗", "esclamativo"),
    ("🇮🇹", "italia"),
];

/// Una proposta: l'emoji e il nome che ha risposto.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub emoji: &'static str,
    pub name: &'static str,
}

/// Le proposte aperte sopra il campo di scrittura.
#[derive(Clone, Debug)]
pub struct Popup {
    pub hits: Vec<Hit>,
    pub sel: usize,
    /// da «:» al cursore, in caratteri
    start: usize,
    end: usize,
    /// il testo per cui valgono: se cambia per altre vie si chiudono
    pub text: String,
}

/// Cosa fare dopo una modifica al testo.
#[derive(Debug)]
pub enum Edit {
    /// `:nome:` completato: testo nuovo e cursore (in grafemi)
    Replace(String, usize),
    Suggest(Popup),
    None,
}

/// Il cursore dopo la modifica: iced non lo dice, ma sta alla fine del
/// pezzo cambiato.
fn cursor(old: &[char], new: &[char]) -> usize {
    let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let room = old.len().min(new.len()) - head;
    let tail = old.iter().rev().zip(new.iter().rev()).take(room).take_while(|(a, b)| a == b).count();
    new.len() - tail
}

fn is_name(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '+' | '-')
}

/// Dove comincia il «:» del nome che finisce a `end`; non dentro una parola
/// («10:30», «https://»).
fn colon(text: &[char], end: usize) -> Option<usize> {
    let name = text[..end].iter().rev().take_while(|c| is_name(**c)).count();
    let at = (end - name).checked_sub(1)?;
    (text[at] == ':' && (at == 0 || !(is_name(text[at - 1]) || text[at - 1] == ':'))).then_some(at)
}

fn fold(s: impl Iterator<Item = char>) -> String {
    s.flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'á' => 'a',
            'è' | 'é' => 'e',
            'ì' | 'í' => 'i',
            'ò' | 'ó' => 'o',
            'ù' | 'ú' => 'u',
            c => c,
        })
        .collect()
}

fn splice(text: &[char], start: usize, end: usize, emoji: &str) -> (String, usize) {
    let mut out: String = text[..start].iter().collect();
    out.push_str(emoji);
    let at = out.graphemes(true).count();
    out.extend(&text[end..]);
    (out, at)
}

/// Il testo è passato da `old` a `new`: c'è un'emoji da mettere o proporre?
pub fn on_edit(old: &str, new: &str) -> Edit {
    let (o, n): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
    let end = cursor(&o, &n);
    // i due punti che chiudono, scritti adesso
    if n.len() == o.len() + 1 && end > 0 && n[end - 1] == ':' {
        if let Some(start) = colon(&n, end - 1) {
            let name = fold(n[start + 1..end - 1].iter().copied());
            if let Some(e) = exact(&name) {
                let (text, at) = splice(&n, start, end, e);
                return Edit::Replace(text, at);
            }
        }
        return Edit::None;
    }
    let Some(start) = colon(&n, end).filter(|s| end - s > MIN) else {
        return Edit::None;
    };
    let hits = search(&fold(n[start + 1..end].iter().copied()));
    if hits.is_empty() {
        return Edit::None;
    }
    Edit::Suggest(Popup { hits, sel: 0, start, end, text: new.to_string() })
}

fn exact(name: &str) -> Option<&'static str> {
    emojis::get_by_shortcode(name)
        .map(|e| e.as_str())
        .or_else(|| IT.iter().find(|(_, names)| names.split(' ').any(|n| n == name)).map(|(e, _)| *e))
}

/// Le emoji per un nome cominciato: prima i nomi uguali, poi quelli che
/// iniziano così, poi quelli con una parola che inizia così.
fn search(q: &str) -> Vec<Hit> {
    let rank = |name: &str| {
        if name == q {
            Some(0)
        } else if name.starts_with(q) {
            Some(1)
        } else {
            name.split('_').any(|w| w.starts_with(q)).then_some(2)
        }
    };
    // (nome, preferenza, ordine): più basso = prima
    let mut found: Vec<((u8, usize), Hit)> = Vec::new();
    for e in emojis::iter() {
        let emoji = e.as_str();
        let liked = IT.iter().position(|(x, _)| *x == emoji);
        let italian = liked.into_iter().flat_map(|i| IT[i].1.split(' '));
        let best = e.shortcodes().chain(italian).filter_map(|n| rank(n).map(|r| (r, n))).min_by_key(|(r, _)| *r);
        if let Some((r, name)) = best {
            found.push(((r, liked.unwrap_or(usize::MAX)), Hit { emoji, name }));
        }
    }
    // ordinamento stabile: a parità resta l'ordine di Unicode
    found.sort_by_key(|(k, _)| *k);
    found.into_iter().take(MAX).map(|(_, h)| h).collect()
}

impl Popup {
    /// Su e giù fra le proposte, girando in tondo.
    pub fn step(&mut self, down: bool) {
        let n = self.hits.len();
        self.sel = (self.sel + if down { 1 } else { n - 1 }) % n;
    }

    /// Il testo con la proposta `i` al posto del nome, e il cursore.
    pub fn accept(&self, i: usize) -> Option<(String, usize)> {
        let text: Vec<char> = self.text.chars().collect();
        Some(splice(&text, self.start, self.end, self.hits.get(i)?.emoji))
    }

    /// Il cursore com'era, in grafemi.
    pub fn cursor(&self) -> usize {
        self.text.chars().take(self.end).collect::<String>().graphemes(true).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Scrive `s` in `at` (caratteri) un tasto alla volta.
    fn typing(text: &str, at: usize, s: &str) -> (String, Edit) {
        let mut now: Vec<char> = text.chars().collect();
        let mut last = Edit::None;
        for (i, c) in s.chars().enumerate() {
            let old: String = now.iter().collect();
            now.insert(at + i, c);
            last = on_edit(&old, &now.iter().collect::<String>());
        }
        (now.iter().collect(), last)
    }

    fn first(s: &str) -> Option<&'static str> {
        match typing("", 0, s).1 {
            Edit::Suggest(p) => Some(p.hits[0].emoji),
            _ => None,
        }
    }

    #[test]
    fn propone_in_inglese_e_in_italiano() {
        assert_eq!(first(":heart"), Some("❤️"));
        assert_eq!(first("ciao :cuo"), Some("❤️"));
        assert_eq!(first(":caffè"), Some("☕"));
        assert_eq!(first(":fuoco"), Some("🔥"));
        assert_eq!(first(":+1"), Some("👍"));
    }

    #[test]
    fn non_disturba_il_testo_normale() {
        for s in [":D", ":)", ":-)", "10:30", "ore 9:45", "https://a.it", "nota:cuore", "a::cuore", ":zzqx"] {
            assert!(matches!(typing("", 0, s).1, Edit::None), "{s}");
        }
    }

    #[test]
    fn i_due_punti_finali_convertono() {
        let Edit::Replace(t, at) = typing("a  b", 2, ":heart:").1 else { panic!() };
        assert_eq!((t.as_str(), at), ("a ❤️ b", 3));
        assert!(matches!(typing("", 0, ":nonesiste:").1, Edit::None));
    }

    #[test]
    fn accetta_in_mezzo_al_testo() {
        let Edit::Suggest(mut p) = typing("a  b", 2, ":heart").1 else { panic!() };
        assert_eq!(p.accept(0), Some(("a ❤️ b".to_string(), 3)));
        assert_eq!(p.cursor(), 8);
        p.step(false);
        assert_eq!(p.sel, p.hits.len() - 1);
        p.step(true);
        assert_eq!(p.sel, 0);
        assert_eq!(p.accept(99), None);
    }

    /// Ogni emoji della tabella esiste davvero, scritta come in Unicode.
    #[test]
    fn la_tabella_italiana_e_giusta() {
        for (e, _) in IT {
            assert_eq!(emojis::get(e).map(|x| x.as_str()), Some(*e), "{e}");
        }
    }
}
