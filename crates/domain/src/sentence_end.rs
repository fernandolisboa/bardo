//! Where a sentence ends: the one rule of everything that cuts a text into
//! sentences (scenes, checks, captions, takes, highlights, a style's text).
//! `split_for_speech` has its own: the parts of a narration half read are
//! kept by their number, so where it cuts cannot change under them.
//!
//! A word with a full stop after it may be an abbreviation (`Dr.`), an
//! initial (`J.`) or the end of a sentence, and some are two of them at once
//! (`at 5 p.m. The…`), so the words beside it tell. English and Portuguese
//! are read by one list, since a text may hold words of both. In doubt a
//! word ends its sentence, which is what a full stop mostly does.

/// Closing quotes, brackets and marks that may follow the end of a sentence.
const CLOSING: [char; 8] = ['"', '\'', '”', '’', '»', ')', ']', '*'];

/// What comes before a name and never ends a sentence, in any case.
const TITLES: [&str; 17] = [
    "dr", "dra", "drs", "dras", "mr", "mrs", "messrs", "mme", "mlle", "prof", "profa", "profs",
    "sra", "sras", "srs", "srta", "exmo",
];

/// Titles that are words or units too, so only with a capital (`Gen.`).
const TITLES_WITH_CAPITAL: [&str; 20] = [
    "Ms", "Rev", "Capt", "Sgt", "Gov", "Gen", "Sen", "Lt", "Col", "Hon", "Eng", "Pres", "Rep",
    "Adm", "Maj", "Pe", "Sto", "Sta", "Dep", "Cel",
];

/// Always in the middle of something.
const INSIDE: [&str; 9] = [
    "vs", "e.g", "i.e", "cf", "viz", "approx", "aprox", "ca", "p.ex",
];

/// Before a name, or at the end of one (`St. Louis`, `Main St.`): a word
/// that opens sentences tells them apart.
const BESIDE_A_NAME: [&str; 5] = ["st", "ste", "sr", "av", "ph.d"];

/// The same, only with a capital: `6 ft.` is a length.
const BESIDE_A_NAME_WITH_CAPITAL: [&str; 2] = ["Mt", "Ft"];

/// Before a number (`No. 5`, `séc. XX`), and words of their own or ends of a
/// sentence before anything else.
const BEFORE_A_NUMBER: [&str; 14] = [
    "nº", "n", "num", "núm", "fig", "figs", "vol", "vols", "p", "pp", "pag", "pág", "págs", "c",
];

/// The same, for words that say something else in lower case (`said no.`):
/// with a capital, or before `5º`.
const BEFORE_A_NUMBER_WITH_CAPITAL: [&str; 13] = [
    "No", "Nos", "Cap", "Caps", "Art", "Arts", "Sec", "Est", "Ed", "Mar", "Sep", "Set", "Out",
];

/// Names of countries and bodies said by their letters: a noun in the text
/// of their own as often as the start of a longer name.
const BY_LETTERS: [&str; 10] = [
    "u.s", "u.s.a", "u.k", "u.n", "e.u", "e.u.a", "d.c", "f.b.i", "c.i.a", "a.i",
];

/// What makes a longer name with those (`the U.S. Mint`).
const AFTER_LETTERS: [&str; 41] = [
    "mint",
    "army",
    "navy",
    "air",
    "marine",
    "marines",
    "coast",
    "congress",
    "senate",
    "house",
    "treasury",
    "supreme",
    "government",
    "president",
    "department",
    "dollar",
    "dollars",
    "constitution",
    "capitol",
    "secretary",
    "attorney",
    "federal",
    "census",
    "patent",
    "postal",
    "geological",
    "military",
    "economy",
    "steel",
    "open",
    "state",
    "bank",
    "district",
    "court",
    "ambassador",
    "security",
    "embassy",
    "route",
    "first",
    "marshal",
    "marshals",
];

/// Ends of a phrase that a sentence may go on after, in lower case.
const AFTER_A_PHRASE: [&str; 26] = [
    "etc", "inc", "ltd", "ltda", "corp", "co", "cia", "bros", "jr", "dept", "depto", "ave", "blvd",
    "rd", "obs", "ex", "al", "esq", "tel", "a.m", "p.m", "a.c", "b.c", "a.d", "b.c.e", "c.e",
];

/// Months and centuries: as the ends of a phrase, and before a number.
const DATES: [&str; 14] = [
    "jan", "feb", "fev", "apr", "abr", "jun", "jul", "aug", "sept", "oct", "nov", "dec", "dez",
    "séc",
];

/// Words before a letter that is a name by itself (`Plan B.`).
const LABELS: [&str; 42] = [
    "vitamin",
    "vitamina",
    "plan",
    "plano",
    "hepatitis",
    "hepatite",
    "group",
    "grupo",
    "class",
    "classe",
    "type",
    "tipo",
    "grade",
    "section",
    "seção",
    "part",
    "parte",
    "option",
    "opção",
    "letter",
    "letra",
    "point",
    "ponto",
    "phase",
    "fase",
    "team",
    "generation",
    "geração",
    "side",
    "lado",
    "model",
    "século",
    "century",
    "hora",
    "dia",
    "exhibit",
    "appendix",
    "anexo",
    "block",
    "bloco",
    "zone",
    "zona",
];

/// Words that open sentences and are hardly ever the name after a title or
/// an initial.
const OPENERS: [&str; 215] = [
    "the",
    "this",
    "that",
    "these",
    "those",
    "then",
    "there",
    "they",
    "he",
    "she",
    "it",
    "we",
    "you",
    "his",
    "her",
    "its",
    "their",
    "our",
    "my",
    "but",
    "and",
    "or",
    "so",
    "yet",
    "in",
    "on",
    "at",
    "when",
    "while",
    "after",
    "before",
    "by",
    "for",
    "from",
    "if",
    "as",
    "a",
    "an",
    "i",
    "what",
    "who",
    "why",
    "how",
    "where",
    "nobody",
    "nothing",
    "not",
    "now",
    "today",
    "later",
    "one",
    "some",
    "many",
    "most",
    "even",
    "still",
    "with",
    "without",
    "to",
    "every",
    "all",
    "both",
    "each",
    "once",
    "because",
    "although",
    "however",
    "instead",
    "was",
    "is",
    "did",
    "no",
    "o",
    "os",
    "ele",
    "ela",
    "eles",
    "elas",
    "um",
    "uma",
    "mas",
    "e",
    "então",
    "isso",
    "isto",
    "esse",
    "essa",
    "este",
    "esta",
    "na",
    "nas",
    "em",
    "quando",
    "depois",
    "antes",
    "hoje",
    "agora",
    "ninguém",
    "nada",
    "não",
    "se",
    "por",
    "para",
    "com",
    "foi",
    "era",
    "já",
    "ainda",
    "só",
    "cada",
    "porque",
    "até",
    "everyone",
    "everybody",
    "everything",
    "people",
    "during",
    "since",
    "until",
    "someone",
    "somebody",
    "something",
    "anyone",
    "only",
    "another",
    "other",
    "others",
    "just",
    "maybe",
    "perhaps",
    "meanwhile",
    "soon",
    "suddenly",
    "years",
    "had",
    "were",
    "are",
    "will",
    "would",
    "could",
    "can",
    "do",
    "does",
    "have",
    "has",
    "let",
    "think",
    "imagine",
    "look",
    "here",
    "again",
    "next",
    "first",
    "also",
    "which",
    "more",
    "less",
    "nor",
    "than",
    "thousands",
    "millions",
    "hundreds",
    "lá",
    "ali",
    "aqui",
    "todos",
    "todas",
    "todo",
    "toda",
    "alguém",
    "alguns",
    "algumas",
    "muitos",
    "muitas",
    "pessoas",
    "durante",
    "desde",
    "enquanto",
    "nunca",
    "sempre",
    "talvez",
    "logo",
    "outro",
    "outra",
    "outros",
    "outras",
    "tudo",
    "quem",
    "qual",
    "onde",
    "como",
    "mesmo",
    "milhares",
    "milhões",
    "sem",
    "sob",
    "sobre",
    "entre",
    "seu",
    "sua",
    "seus",
    "suas",
    "ao",
    "aos",
    "às",
    "pelo",
    "pela",
    "nos",
    "num",
    "numa",
    "está",
    "estava",
    "eram",
    "foram",
    "havia",
];

/// What the word after a full stop looks like.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    /// A number, in digits or as `XX`.
    Number,
    /// A word in lower case, or a lone mark.
    Small,
    /// A word with a capital that opens sentences.
    Opener,
    /// Another with a capital: a name, as far as one can tell.
    Name,
}

/// Whether `word` has the mark a sentence ends on, past closing quotes and
/// brackets, whatever it is.
pub(crate) fn has_end_mark(word: &str) -> bool {
    word.trim_end_matches(CLOSING)
        .ends_with(['.', '!', '?', '…'])
}

/// Whether a sentence ends after `word`, said between `before` and `next`.
/// With nothing after it, its mark is enough.
pub(crate) fn ends_sentence(before: Option<&str>, word: &str, next: Option<&str>) -> bool {
    has_end_mark(word) && !next.is_some_and(|next| goes_on(before, word, next))
}

/// Whether the full stop of `word` belongs to the word alone.
fn goes_on(before: Option<&str>, word: &str, next: &str) -> bool {
    let bare = word.trim_end_matches(CLOSING);
    let closed = bare.len() < word.len();
    let Some(name) = bare.strip_suffix('.') else {
        return false;
    };
    let name = name.trim_start_matches(|c: char| !c.is_alphanumeric());
    if name.is_empty() || name.ends_with('.') {
        return false;
    }
    let next_is = next_is(next);
    // `… (and so on, etc.) The…`
    if closed && next_is != Next::Small {
        return false;
    }
    let capital_before =
        before.is_some_and(|before| letters(before).starts_with(char::is_uppercase));
    let before = before.map(|before| letters(before).to_lowercase());
    let small = name.to_lowercase();
    let is = |list: &[&str]| list.contains(&small.as_str());
    if is(&TITLES) || TITLES_WITH_CAPITAL.contains(&name) || is(&INSIDE) {
        return true;
    }
    // `p. ex.`, and `v.` between two names.
    if (small == "ex" && before.as_deref() == Some("p"))
        || (small == "p" && letters(next).eq_ignore_ascii_case("ex"))
    {
        return true;
    }
    if name == "v" {
        return capital_before && next_is == Next::Name;
    }
    let titled = (before.as_deref()).is_some_and(|before| TITLES.contains(&before));
    if name.chars().count() == 1 && name.chars().all(char::is_uppercase) {
        return match next_is {
            // `So did I.`
            _ if name == "I" => is_initial(next),
            // `Henry V.`, `Malcolm X.`
            Next::Name if matches!(name, "V" | "X") && capital_before && !titled => {
                is_initial(next)
            }
            Next::Small | Next::Name => {
                !before.is_some_and(|before| LABELS.contains(&before.as_str()))
            }
            Next::Number | Next::Opener => false,
        };
    }
    if is(&BEFORE_A_NUMBER) {
        return next_is == Next::Number;
    }
    if BEFORE_A_NUMBER_WITH_CAPITAL
        .iter()
        .any(|word| word.to_lowercase() == small)
    {
        let capital = name.starts_with(char::is_uppercase);
        // `o art. 121 do Código`.
        let named = (before.as_deref())
            .is_some_and(|before| ["o", "do", "no", "ao", "pelo"].contains(&before));
        return next_is == Next::Number
            && (capital || named || letters(next).contains(['º', 'ª', '°']));
    }
    if is(&BY_LETTERS) && next_is == Next::Name {
        return AFTER_LETTERS.contains(&letters(next).to_lowercase().as_str());
    }
    if is(&DATES) {
        return matches!(next_is, Next::Number | Next::Small);
    }
    // `a.C.` and `d.C.` are years; `D.C.` is a place.
    if is(&AFTER_A_PHRASE) || name == "d.C" {
        return next_is == Next::Small;
    }
    let letter_by_letter =
        name.contains('.') && name.split('.').all(|part| part.chars().count() == 1);
    if is(&BESIDE_A_NAME) || BESIDE_A_NAME_WITH_CAPITAL.contains(&name) || letter_by_letter {
        return matches!(next_is, Next::Small | Next::Name);
    }
    false
}

/// `word` without the marks around it.
fn letters(word: &str) -> &str {
    word.trim_matches(|c: char| !c.is_alphanumeric())
}

/// A capital with a full stop: `R.`.
fn is_initial(word: &str) -> bool {
    let word = word.trim_start_matches(|c: char| !c.is_alphanumeric());
    let mut chars = word.chars();
    chars.next().is_some_and(char::is_uppercase) && chars.next() == Some('.')
}

fn next_is(next: &str) -> Next {
    let word = letters(next);
    let roman = word.chars().count() > 1 && word.chars().all(|c| "IVXLCDM".contains(c));
    match word.chars().next() {
        Some(first) if first.is_numeric() || roman => Next::Number,
        Some(first) if first.is_uppercase() => {
            // `It's`, but not `O'Neil`.
            let said = match word.split_once(['\'', '’']) {
                Some((said, _)) if said.chars().count() > 1 || said == "I" => said,
                _ => word,
            };
            let opens = OPENERS.contains(&said.to_lowercase().as_str());
            if opens && !is_initial(next) {
                Next::Opener
            } else {
                Next::Name
            }
        }
        _ => Next::Small,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` with a bar after each word that ends a sentence before
    /// another.
    fn cut(text: &str) -> String {
        let words: Vec<&str> = text.split_whitespace().collect();
        let mut out = String::new();
        for (index, word) in words.iter().enumerate() {
            let next = words.get(index + 1).copied();
            let before = index.checked_sub(1).map(|at| words[at]);
            out.push_str(word);
            if next.is_some() {
                out.push_str(if ends_sentence(before, word, next) {
                    " | "
                } else {
                    " "
                });
            }
        }
        out
    }

    /// Each text has a bar where it is to be cut, and nowhere else.
    fn cuts_as_marked(texts: &[&str]) {
        for text in texts {
            assert_eq!(cut(&text.replace(" | ", " ")), **text);
        }
    }

    #[test]
    fn a_title_stays_with_its_name() {
        cuts_as_marked(&[
            "It is worth US$ 5 today. | Dr. Amelia Voss kept one.",
            "Ask Mr. Hall, Mrs. Hall or Ms. Lee. | Prof. No knows.",
            "“Dr. Voss?” | St. Louis slept. | Gen. Grant did not.",
            "O Sr. Lima e a Sra. Lima saíram. | A Dra. Ana e o dr. Rui ficaram.",
            "A Profa. Inês chamou a Srta. Melo.",
            "DR. VOSS KEPT ONE. | NOBODY ASKED.",
        ]);
    }

    #[test]
    fn an_abbreviation_inside_a_sentence_does_not_end_it() {
        cuts_as_marked(&[
            "Warm tones, e.g. beige, vs. The Blue Period, i.e. cold ones.",
            "Roe v. Wade cost approx. US$ 5.",
            "Coins, stamps, etc. were sold by Smith & Co. for cash.",
            "No. 1 on every list is from Jan. 5, 1943, see Fig. 2 on p. 30.",
            "Cortes de aprox. 3 s, p. ex. no início, na pág. 12.",
            "No séc. XX, o art. 5º mudou na Av. Paulista.",
            "She left at 5 p.m. on a Monday.",
            "O prédio fica na Av. São João, perto da R. Três Rios.",
            "É o art. 121 do Código Penal, no cap. 3 do livro.",
            "The U.S. Mint struck it near Mt. Rainier.",
        ]);
    }

    #[test]
    fn a_sentence_may_end_on_an_abbreviation() {
        cuts_as_marked(&[
            "He sold coins, stamps, etc. | Then he left.",
            "It closed at 5 p.m. | Nobody came.",
            "He worked at Acme Inc. | Scientists laughed.",
            "They moved to the U.S. | The Mint had closed.",
            "She lived on Main St. | It was quiet.",
            "Meet John Hall Jr. | Collectors know him.",
            "He sold it all (coins, etc.) | Nobody cared.",
            "Moedas, selos, etc. | Depois ele saiu.",
            "Foi em 44 a.C. | César caiu.",
            "He said no. | Then he said yes. | The answer is No. | Nobody spoke.",
            "They said no. | 300 died. | She studied art. | 50 years later she won.",
            "It spread in the U.S. | Farmers left. | She loved the U.S. | Everyone did.",
            "He took off his cap. | Modern art. | Her ex. | Next gen. | All of it.",
        ]);
    }

    #[test]
    fn initials_stay_with_the_name() {
        cuts_as_marked(&[
            "J. R. R. Tolkien wrote it. | George W. Bush read it.",
            "It was by J. Robert Oppenheimer and J.K. Rowling.",
            "George W. was there, with C. S. Lewis and J. A. Smith.",
            "D. Pedro II e J. O'Neil falaram.",
            "I. M. Pei drew it. | Dr. V. Patel spoke.",
        ]);
    }

    #[test]
    fn a_letter_that_is_no_initial_ends_its_sentence() {
        cuts_as_marked(&[
            "He went. | So did I. | Robert stayed.",
            "It is full of vitamin C. | Scientists agree.",
            "There was no plan B. | The ship sailed.",
            "Havia um plano B. | Ninguém sabia.",
            "Malcolm X. | Mourners came. | Henry V. | England won.",
            "Foi no século V. | Roma caiu. | Use the letter v. | Then stop.",
        ]);
    }

    #[test]
    fn numbers_end_a_sentence_only_at_its_end() {
        cuts_as_marked(&[
            "It weighs 3.5 grams and costs $1,000.50 today.",
            "It costs US$ 5. | Nobody paid.",
            "It was 1943. | 12 men knew. | It weighed 2.7. | They left.",
            "Custa R$ 1.500,75 hoje. | Custava 3,5. | Subiu.",
        ]);
    }

    #[test]
    fn other_marks_end_a_sentence_as_ever() {
        cuts_as_marked(&[
            "Why? | Because! | And so… | it went... | On.",
            "“Stop.” | He did (at last.) | Done.",
            "hello there. | this is all in lower case.",
            "We use Node.js. | iPhones too.",
        ]);
    }

    #[test]
    fn the_last_word_of_a_text_needs_only_its_mark() {
        assert!(ends_sentence(None, "Dr.", None));
        assert!(!ends_sentence(None, "Dr", None));
        assert!(!ends_sentence(None, "end,", Some("The")));
    }
}
