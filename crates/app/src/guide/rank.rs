//! Ranking the guide for a question (issue #417, `docs/spec/ask-bardo.md`,
//! "Retrieval"): every section and every page's introduction is a unit,
//! scored with BM25 over words folded as the Guide folds them, stop words
//! dropped and plurals stemmed per language. No network and no model: the
//! guide is small enough to rank in memory at each keystroke.

use std::collections::{BTreeMap, HashMap, HashSet};

use bardo_domain::UiLanguage;

use super::{GuidePage, GuidePlace, fold, plain_text};

/// How much a word in a section's heading counts against one in its text.
const HEADING_WEIGHT: f32 = 3.0;
/// How much a word in the page's title counts, for each of its units.
const TITLE_WEIGHT: f32 = 1.5;
/// BM25's saturation and length normalization.
const K1: f32 = 1.2;
const B: f32 = 0.75;
/// The score of a unit on the page that explains the place asked from.
const PLACE_BONUS: f32 = 1.35;

/// One unit of the guide, as the ranking sees it.
#[derive(Debug, Clone)]
pub(super) struct Unit {
    /// Index of the page in the guide's pages.
    pub(super) page: usize,
    /// Index of the section in its page; `None` for the introduction.
    pub(super) section: Option<usize>,
    /// Each stem's weighted count: text, heading and title.
    terms: HashMap<String, f32>,
    /// Words of text and heading, for the length normalization.
    length: f32,
    /// The text as a reader sees it, for the snippet.
    pub(super) text: String,
    /// Each word of `text` with the char it starts at, folded and stemmed.
    words: Vec<(usize, String)>,
}

/// The guide's units, ready to rank.
#[derive(Debug, Clone, Default)]
pub(super) struct Index {
    pub(super) units: Vec<Unit>,
    /// How many units hold each stem.
    document_frequency: HashMap<String, usize>,
    /// Every folded word of the guide with its stem, for the word being
    /// typed.
    vocabulary: BTreeMap<String, String>,
    average_length: f32,
}

/// A unit with its score.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Scored {
    pub(super) unit: usize,
    pub(super) score: f32,
    /// The char of the unit's text where the first matched word starts.
    pub(super) first_match: Option<usize>,
}

/// One word of the question: the stems it matches.
struct QueryTerm {
    stems: HashSet<String>,
}

impl Index {
    pub(super) fn build(language: UiLanguage, pages: &[GuidePage]) -> Self {
        let mut units = Vec::new();
        let mut vocabulary = BTreeMap::new();
        for (page_ix, page) in pages.iter().enumerate() {
            let title = words_of(language, &page.title);
            let intro = std::iter::once((None, page.title.as_str(), page.intro.as_str()));
            let sections = page
                .sections
                .iter()
                .enumerate()
                .map(|(ix, section)| (Some(ix), section.title.as_str(), section.body.as_str()));
            for (section, heading, markdown) in intro.chain(sections) {
                let text = plain_text(markdown);
                let words = words_of(language, &text);
                let heading_words = words_of(language, heading);
                let mut terms: HashMap<String, f32> = HashMap::new();
                for (_, raw, stem) in &words {
                    *terms.entry(stem.clone()).or_default() += 1.0;
                    vocabulary.insert(raw.clone(), stem.clone());
                }
                for (_, raw, stem) in &heading_words {
                    *terms.entry(stem.clone()).or_default() += HEADING_WEIGHT;
                    vocabulary.insert(raw.clone(), stem.clone());
                }
                // The introduction's heading is the title already.
                if section.is_some() {
                    for (_, _, stem) in &title {
                        *terms.entry(stem.clone()).or_default() += TITLE_WEIGHT;
                    }
                }
                units.push(Unit {
                    page: page_ix,
                    section,
                    terms,
                    length: (words.len() + heading_words.len()) as f32,
                    text,
                    words: words.into_iter().map(|(at, _, stem)| (at, stem)).collect(),
                });
            }
            for (_, raw, stem) in title {
                vocabulary.insert(raw, stem);
            }
        }
        let mut document_frequency: HashMap<String, usize> = HashMap::new();
        for unit in &units {
            for stem in unit.terms.keys() {
                *document_frequency.entry(stem.clone()).or_default() += 1;
            }
        }
        let average_length = if units.is_empty() {
            1.0
        } else {
            units.iter().map(|unit| unit.length).sum::<f32>() / units.len() as f32
        };
        Self {
            units,
            document_frequency,
            vocabulary,
            average_length: average_length.max(1.0),
        }
    }

    /// The question's words: stop words out, each stemmed and with the
    /// guide's words for what it means. While `typing`, the last word also
    /// stands for every word it starts, even a stop word (*re* on the way
    /// to *render*). A question of stop words alone keeps them, so the
    /// list does not empty while one is typed.
    fn query(&self, language: UiLanguage, question: &str, typing: bool) -> Vec<QueryTerm> {
        let words = tokens(question);
        let typing = typing && question.chars().last().is_some_and(char::is_alphanumeric);
        let all_stop = words.iter().all(|(_, word)| is_stop_word(language, word));
        let mut terms: Vec<QueryTerm> = Vec::new();
        let mut seen: HashSet<Vec<String>> = HashSet::new();
        for (ix, (_, raw)) in words.iter().enumerate() {
            let prefix = typing && ix + 1 == words.len();
            let stop = is_stop_word(language, raw) && !all_stop;
            if stop && !prefix {
                continue;
            }
            let mut stems = HashSet::new();
            if !stop {
                stems.insert(stem(language, raw));
                // A word people say that the guide does not: the guide's
                // words for it stand in too.
                for meant in synonyms(language, raw) {
                    stems.extend(
                        tokens(meant)
                            .into_iter()
                            .filter(|(_, word)| !is_stop_word(language, word))
                            .map(|(_, word)| stem(language, &word)),
                    );
                }
            }
            if prefix {
                stems.extend(
                    self.vocabulary
                        .range(raw.clone()..)
                        .take_while(|(word, _)| word.starts_with(raw.as_str()))
                        // A stop word being typed stands for the longer
                        // words it starts, not for itself.
                        .filter(|(word, _)| !stop || word.len() > raw.len())
                        .map(|(_, stem)| stem.clone()),
                );
            }
            if stems.is_empty() {
                continue;
            }
            // A word asked twice counts once.
            let mut key: Vec<String> = stems.iter().cloned().collect();
            key.sort();
            if seen.insert(key) {
                terms.push(QueryTerm { stems });
            }
        }
        terms
    }

    /// Whether the guide holds `word`, folded, as written.
    #[cfg(test)]
    pub(super) fn holds(&self, word: &str) -> bool {
        self.vocabulary.contains_key(word)
    }

    /// Every unit that holds a word of `question`, best first; equal
    /// scores keep the guide's order.
    pub(super) fn rank(
        &self,
        language: UiLanguage,
        pages: &[GuidePage],
        question: &str,
        place: Option<GuidePlace>,
        typing: bool,
    ) -> Vec<Scored> {
        let terms = self.query(language, question, typing);
        if terms.is_empty() || self.units.is_empty() {
            return Vec::new();
        }
        let total = self.units.len() as f32;
        // Each term's weight: rarer words count more.
        let weights: Vec<f32> = terms
            .iter()
            .map(|term| {
                let holding = if term.stems.len() == 1 {
                    term.stems
                        .iter()
                        .next()
                        .and_then(|stem| self.document_frequency.get(stem))
                        .copied()
                        .unwrap_or(0)
                } else {
                    self.units
                        .iter()
                        .filter(|unit| term.stems.iter().any(|stem| unit.terms.contains_key(stem)))
                        .count()
                } as f32;
                (1.0 + (total - holding + 0.5) / (holding + 0.5)).ln()
            })
            .collect();
        // A Global library tab is explained by the page of the project
        // screen that shows the same items.
        let bonus_page = place.and_then(|place| {
            let explaining =
                |place: GuidePlace| pages.iter().position(|page| page.place == Some(place));
            let screen = match place {
                GuidePlace::Library(tab) => tab.place(),
                place => place.screen(),
            };
            explaining(place).or_else(|| explaining(GuidePlace::Screen(screen)))
        });
        let mut scored: Vec<Scored> = Vec::new();
        for (ix, unit) in self.units.iter().enumerate() {
            let norm = K1 * (1.0 - B + B * unit.length / self.average_length);
            let mut score = 0.0;
            for (term, weight) in terms.iter().zip(&weights) {
                let count: f32 = term
                    .stems
                    .iter()
                    .filter_map(|stem| unit.terms.get(stem))
                    .sum();
                if count > 0.0 {
                    score += weight * count * (K1 + 1.0) / (count + norm);
                }
            }
            if score <= 0.0 {
                continue;
            }
            if bonus_page == Some(unit.page) {
                score *= PLACE_BONUS;
            }
            let first_match = unit
                .words
                .iter()
                .find(|(_, stem)| terms.iter().any(|term| term.stems.contains(stem)))
                .map(|(at, _)| *at);
            scored.push(Scored {
                unit: ix,
                score,
                first_match,
            });
        }
        scored.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.unit.cmp(&b.unit)));
        scored
    }
}

/// The words of `text`, folded, with the char each starts at.
pub(super) fn tokens(text: &str) -> Vec<(usize, String)> {
    let folded = fold(text);
    let mut out = Vec::new();
    let mut start = None;
    for (ix, c) in folded.iter().enumerate() {
        match (c.is_alphanumeric(), start) {
            (true, None) => start = Some(ix),
            (false, Some(from)) => {
                out.push((from, folded[from..ix].iter().collect()));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        out.push((from, folded[from..].iter().collect()));
    }
    out
}

/// The words of `text` worth ranking: no stop words, no single letters;
/// each with where it starts, as folded and as stemmed.
fn words_of(language: UiLanguage, text: &str) -> Vec<(usize, String, String)> {
    tokens(text)
        .into_iter()
        .filter(|(_, word)| !is_stop_word(language, word))
        .filter(|(_, word)| word.chars().count() > 1 || word.chars().all(|c| c.is_ascii_digit()))
        .map(|(at, word)| {
            let stemmed = stem(language, &word);
            (at, word, stemmed)
        })
        .collect()
}

const STOP_WORDS_EN: &[&str] = &[
    "a", "about", "after", "am", "an", "and", "are", "as", "at", "be", "been", "being", "but",
    "by", "can", "cannot", "cant", "could", "d", "did", "do", "does", "doesn", "don", "for",
    "from", "had", "happen", "happened", "has", "have", "he", "her", "here", "his", "how", "i",
    "if", "in", "into", "is", "isn", "it", "its", "just", "ll", "m", "me", "my", "of", "on", "or",
    "our", "re", "s", "see", "she", "should", "so", "t", "than", "that", "the", "their", "them",
    "then", "there", "these", "they", "this", "those", "to", "too", "ve", "very", "want", "was",
    "wasn", "we", "went", "were", "what", "when", "where", "which", "who", "why", "will", "with",
    "won", "would", "you", "your",
];

const STOP_WORDS_PT: &[&str] = &[
    "a",
    "acontece",
    "aconteceu",
    "ao",
    "aos",
    "as",
    "com",
    "como",
    "consigo",
    "da",
    "das",
    "de",
    "deu",
    "do",
    "dos",
    "e",
    "ela",
    "ele",
    "em",
    "entao",
    "essa",
    "esse",
    "esta",
    "estao",
    "este",
    "eu",
    "faco",
    "foi",
    "ha",
    "isso",
    "isto",
    "ja",
    "la",
    "mais",
    "me",
    "meu",
    "meus",
    "minha",
    "minhas",
    "na",
    "nao",
    "nas",
    "no",
    "nos",
    "o",
    "onde",
    "os",
    "ou",
    "para",
    "pela",
    "pelo",
    "pode",
    "por",
    "porque",
    "posso",
    "pra",
    "quais",
    "qual",
    "quando",
    "que",
    "quem",
    "quero",
    "se",
    "ser",
    "seu",
    "seus",
    "sua",
    "suas",
    "tem",
    "um",
    "uma",
    "umas",
    "uns",
    "vejo",
    "ver",
    "voce",
];

/// Words people use for what the guide names otherwise, folded: each
/// stands for the guide's words after it. Kept short and general: a
/// word belongs here only when the guide does not use it (a test holds
/// that) and people commonly say it for that thing, never to make one
/// test question pass.
const SYNONYMS_EN: &[(&str, &str)] = &[
    ("abort", "cancel"),
    ("actor", "character"),
    ("broke", "troubleshooting log"),
    ("broken", "troubleshooting log"),
    ("bug", "troubleshooting log"),
    ("crash", "troubleshooting log"),
    ("crashed", "troubleshooting log"),
    ("crashes", "troubleshooting log"),
    ("erase", "delete"),
    ("freeze", "troubleshooting log"),
    ("frozen", "troubleshooting log"),
    ("horizontal", "long"),
    ("hotkey", "shortcut"),
    ("hotkeys", "shortcut"),
    ("laptop", "computer"),
    ("machine", "computer"),
    ("migrate", "moving computer"),
    ("process", "job"),
    ("quieter", "ducking"),
    ("sell", "product"),
    ("subtitle", "caption"),
    ("subtitles", "caption"),
    ("topic", "theme idea"),
    ("translate", "language version"),
    ("voiceover", "narration"),
];

const SYNONYMS_PT: &[(&str, &str)] = &[
    ("abaixar", "atenuacao"),
    ("ator", "personagem"),
    ("bug", "problema log"),
    ("congelou", "problema log"),
    ("deitado", "longo"),
    ("deletar", "excluir"),
    ("estourei", "atingido orcamento"),
    ("gastei", "gastou custo"),
    ("ias", "provedor"),
    ("interromper", "cancelar"),
    ("locucao", "narracao"),
    ("maquina", "computador"),
    ("migrar", "trocar computador"),
    ("notebook", "computador"),
    ("paguei", "pago"),
    ("pau", "problema log"),
    ("processo", "tarefa"),
    ("traduzir", "idioma versao"),
    ("travou", "problema log"),
];

/// The guide's words for what `word` means in a question.
fn synonyms(language: UiLanguage, word: &str) -> impl Iterator<Item = &'static str> {
    let list = match language {
        UiLanguage::EnUs => SYNONYMS_EN,
        UiLanguage::PtBr => SYNONYMS_PT,
    };
    list.binary_search_by(|(said, _)| (*said).cmp(word))
        .ok()
        .map(|at| list[at].1)
        .into_iter()
}

/// A word too common to tell sections apart, folded.
pub(super) fn is_stop_word(language: UiLanguage, word: &str) -> bool {
    let list = match language {
        UiLanguage::EnUs => STOP_WORDS_EN,
        UiLanguage::PtBr => STOP_WORDS_PT,
    };
    list.binary_search(&word).is_ok()
}

/// A light stemming of a folded word: plurals to the singular in both
/// languages, and the commonest verb and gender endings, so that *produto*
/// and *produtos*, *canal* and *canais*, *key* and *keys* match.
pub(super) fn stem(language: UiLanguage, word: &str) -> String {
    if word.chars().any(|c| c.is_ascii_digit()) || word.chars().count() <= 3 {
        return word.to_owned();
    }
    match language {
        UiLanguage::EnUs => stem_en(word),
        UiLanguage::PtBr => stem_pt(word),
    }
}

/// `word` without `suffix`, when what is left has at least `keep` chars.
fn cut<'a>(word: &'a str, suffix: &str, keep: usize) -> Option<&'a str> {
    word.strip_suffix(suffix)
        .filter(|rest| rest.chars().count() >= keep)
}

fn stem_en(word: &str) -> String {
    let mut word = if let Some(rest) = cut(word, "ies", 2) {
        format!("{rest}i")
    } else if let Some(rest) = cut(word, "sses", 2) {
        format!("{rest}ss")
    } else if let Some(rest) = ["ches", "shes", "xes", "zzes"]
        .iter()
        .find_map(|suffix| cut(word, suffix, 1).map(|rest| (rest, suffix)))
        .map(|(rest, suffix)| format!("{rest}{}", &suffix[..suffix.len() - 2]))
    {
        rest
    } else if word.ends_with("ss") || word.ends_with("us") || word.ends_with("is") {
        word.to_owned()
    } else if let Some(rest) = cut(word, "s", 3) {
        rest.to_owned()
    } else {
        word.to_owned()
    };
    for suffix in ["ing", "ed"] {
        if let Some(rest) = cut(&word, suffix, 3) {
            word = rest.to_owned();
            break;
        }
    }
    if let Some(rest) = cut(&word, "e", 3) {
        word = rest.to_owned();
    }
    // *category* and *categories*, *movie* and *movies* meet at *categori*
    // and *movi*.
    if let Some(rest) = cut(&word, "y", 3) {
        word = format!("{rest}i");
    }
    word
}

fn stem_pt(word: &str) -> String {
    let mut word = if let Some(rest) = ["oes", "aes", "aos"]
        .iter()
        .find_map(|suffix| cut(word, suffix, 2))
    {
        format!("{rest}ao")
    } else if let Some((rest, vowel)) = ["ais", "eis", "ois", "uis"]
        .iter()
        .find_map(|suffix| cut(word, suffix, 2).map(|rest| (rest, &suffix[..1])))
    {
        format!("{rest}{vowel}l")
    } else if let Some(rest) = cut(word, "ns", 2) {
        format!("{rest}m")
    } else if let Some(rest) = ["res", "zes"]
        .iter()
        .find_map(|suffix| cut(word, suffix, 2).map(|rest| (rest, &suffix[..1])))
        .map(|(rest, consonant)| format!("{rest}{consonant}"))
    {
        rest
    } else if let Some(rest) = cut(word, "s", 3) {
        rest.to_owned()
    } else {
        word.to_owned()
    };
    for suffix in [
        "ando", "endo", "indo", "ado", "ada", "ido", "ida", "ar", "er", "ir",
    ] {
        if let Some(rest) = cut(&word, suffix, 3) {
            word = rest.to_owned();
            break;
        }
    }
    for vowel in ["a", "e", "o"] {
        if let Some(rest) = cut(&word, vowel, 3) {
            word = rest.to_owned();
            break;
        }
    }
    word
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(language: UiLanguage, a: &str, b: &str) {
        let (a, b) = (
            fold(a).iter().collect::<String>(),
            fold(b).iter().collect::<String>(),
        );
        assert_eq!(stem(language, &a), stem(language, &b), "{a} and {b}");
    }

    #[test]
    fn plurals_match_their_singular_in_portuguese() {
        for (one, many) in [
            ("produto", "produtos"),
            ("canal", "canais"),
            ("imagem", "imagens"),
            ("narração", "narrações"),
            ("cor", "cores"),
            ("vez", "vezes"),
            ("papel", "papéis"),
            ("chave", "chaves"),
            ("vídeo", "vídeos"),
            ("orçamento", "orçamentos"),
        ] {
            same(UiLanguage::PtBr, one, many);
        }
    }

    #[test]
    fn plurals_match_their_singular_in_english() {
        for (one, many) in [
            ("key", "keys"),
            ("category", "categories"),
            ("movie", "movies"),
            ("box", "boxes"),
            ("batch", "batches"),
            ("video", "videos"),
            ("image", "images"),
            ("budget", "budgets"),
            ("access", "access"),
            ("status", "status"),
        ] {
            same(UiLanguage::EnUs, one, many);
        }
    }

    #[test]
    fn common_verb_forms_meet() {
        same(UiLanguage::EnUs, "upload", "uploading");
        same(UiLanguage::EnUs, "create", "created");
        same(UiLanguage::EnUs, "schedule", "scheduling");
        same(UiLanguage::PtBr, "criar", "criado");
        same(UiLanguage::PtBr, "gerar", "gerando");
    }

    #[test]
    fn stop_word_lists_are_sorted_for_the_search() {
        for list in [STOP_WORDS_EN, STOP_WORDS_PT] {
            let mut sorted = list.to_vec();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted, list);
        }
        assert!(is_stop_word(UiLanguage::EnUs, "why"));
        assert!(is_stop_word(UiLanguage::PtBr, "nao"));
        assert!(
            !is_stop_word(UiLanguage::EnUs, "no"),
            "No project is a name"
        );
        for list in [SYNONYMS_EN, SYNONYMS_PT] {
            let said: Vec<&str> = list.iter().map(|(said, _)| *said).collect();
            let mut sorted = said.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted, said, "sorted, each once");
        }
    }

    #[test]
    fn a_synonym_is_a_word_the_guide_hardly_uses() {
        for language in [UiLanguage::EnUs, UiLanguage::PtBr] {
            let guide = super::super::Guide::load(language);
            let mut counts: HashMap<String, usize> = HashMap::new();
            for unit in &guide.index.units {
                for (_, word) in tokens(&unit.text) {
                    *counts.entry(word).or_default() += 1;
                }
            }
            let list = match language {
                UiLanguage::EnUs => SYNONYMS_EN,
                UiLanguage::PtBr => SYNONYMS_PT,
            };
            for (said, meant) in list {
                let used = counts.get(*said).copied().unwrap_or_default();
                assert!(
                    used <= 1,
                    "{language}: the guide says {said:?} {used} times"
                );
                for (_, word) in tokens(meant) {
                    assert!(
                        guide.index.holds(&word),
                        "{language}: {said:?} stands for {word:?}, which the guide lacks"
                    );
                }
            }
        }
    }

    #[test]
    fn the_list_never_empties_while_a_question_is_typed() {
        let guide = super::super::Guide::load(UiLanguage::EnUs);
        // Once a letter of a word worth ranking is typed, the list holds
        // something at every keystroke.
        for typed in [
            "how do I r",
            "how do I re",
            "how do I ren",
            "how do I rend",
            "how do I render",
        ] {
            assert!(!guide.ranked(typed, None).is_empty(), "{typed:?}");
        }
        let hits = guide.ranked("how do I re", None);
        assert!(
            hits.iter().take(5).any(|hit| hit.page == "render"),
            "{hits:?}"
        );
    }

    #[test]
    fn a_global_library_tab_lifts_the_page_of_its_items() {
        let guide = super::super::Guide::load(UiLanguage::EnUs);
        let question = "why can't I create a product?";
        let from_tab = guide.ranked(
            question,
            Some(GuidePlace::Library(crate::LibraryTab::Products)),
        );
        assert_eq!(from_tab[0].page, "products", "{from_tab:?}");
    }

    #[test]
    fn a_question_sent_takes_its_last_word_whole() {
        let guide = super::super::Guide::load(UiLanguage::EnUs);
        assert!(guide.excerpts("produ", None).is_empty());
        assert!(!guide.ranked("produ", None).is_empty());
    }

    #[test]
    fn words_keep_where_they_start_in_the_text() {
        let words = tokens("Ação: criar o produto");
        assert_eq!(words[0], (0, "acao".to_owned()));
        assert_eq!(words[2], (12, "o".to_owned()));
    }
}
