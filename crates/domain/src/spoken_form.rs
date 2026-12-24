//! How a written text is said (#795): the words of a script and those a
//! transcriber wrote down, brought to one form, so that "US$ 5" and "five
//! dollars" are the same words. A transcriber writes numbers, amounts,
//! abbreviations and contractions in its own way, and none of that is a
//! difference in what was said.
//!
//! The numbers and abbreviations of English and Portuguese are known here.
//! In the other content languages a number written in digits on one side
//! and in words on the other cannot be told apart, and is taken as the
//! same ([`same_aloud`]).

use std::ops::Range;

use crate::ContentLanguage;
use crate::narration::key;

/// One word as it is said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Said {
    /// What two sides are compared by.
    pub(crate) key: String,
    /// The written words it stands for: a number may take several, and a
    /// written word may be several said ones.
    pub(crate) words: Range<usize>,
    /// A number, other than a lone "one", which is an article too.
    pub(crate) number: bool,
}

/// A number: its whole part, without separators, and its decimals.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Number {
    whole: String,
    decimals: String,
}

impl Number {
    fn of(value: u128) -> Self {
        Self {
            whole: value.to_string(),
            decimals: String::new(),
        }
    }

    /// Times ten to the `zeros`.
    fn scaled(mut self, zeros: usize) -> Self {
        let moved = self.decimals.len().min(zeros);
        let rest = self.decimals.split_off(moved);
        self.whole.push_str(&self.decimals);
        self.whole.push_str(&"0".repeat(zeros - moved));
        let whole = self.whole.trim_start_matches('0');
        self.whole = if whole.is_empty() { "0" } else { whole }.to_owned();
        self.decimals = rest;
        self
    }

    fn key(&self) -> String {
        match self.decimals.trim_end_matches('0') {
            "" => self.whole.clone(),
            decimals => format!("{}p{decimals}", self.whole),
        }
    }
}

/// A piece of a written word.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Number(Number),
    Word(String),
    /// A currency's sign, said after its amount.
    Currency(&'static str),
    /// "1950s": the mark after the number.
    Decade,
}

/// `words`, as written, in the form they are said in.
pub(crate) fn said_aloud(words: &[&str], language: ContentLanguage) -> Vec<Said> {
    let mut pieces: Vec<(Piece, usize)> = Vec::new();
    for (index, word) in words.iter().enumerate() {
        pieces.extend(
            pieces_of(word, language)
                .into_iter()
                .map(|piece| (piece, index)),
        );
    }
    collapse(&pieces, language)
}

fn currency_before(letters: &str) -> &'static str {
    if letters == "r" { "real" } else { "dollar" }
}

/// The pieces of one written word.
fn pieces_of(word: &str, language: ContentLanguage) -> Vec<Piece> {
    if let Some(number) = roman(word) {
        return vec![Piece::Number(Number::of(number))];
    }
    let mut text: Vec<char> = word
        .replace(['’', '‘', 'ʼ'], "'")
        .chars()
        .flat_map(char::to_lowercase)
        .collect();
    // "U.S.", "a.m.": the letters are one word.
    let spelled = text.len() >= 4
        && text
            .chunks(2)
            .filter(|pair| pair.len() == 2)
            .all(|pair| pair[0].is_alphabetic() && pair[1] == '.');
    if spelled {
        text.retain(|c| *c != '.');
    }
    let mut pieces = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let c = text[at];
        if c.is_ascii_digit() {
            let start = at;
            while at < text.len()
                && (text[at].is_ascii_digit()
                    || (matches!(text[at], '.' | ',')
                        && text.get(at + 1).is_some_and(char::is_ascii_digit)))
            {
                at += 1;
            }
            let digits: String = text[start..at].iter().collect();
            // "10:00" is said "ten", and "10:30" "ten thirty".
            if start > 0 && text[start - 1] == ':' && digits == "00" {
                continue;
            }
            let suffix_at = at + usize::from(text.get(at) == Some(&'\''));
            let suffix: String = text[suffix_at..]
                .iter()
                .take_while(|c| c.is_alphabetic())
                .collect();
            let number = literal(&digits);
            match suffix.as_str() {
                "st" | "nd" | "rd" | "th" | "º" | "ª" | "°" => {
                    pieces.extend(ordinal(&number, suffix == "ª", language));
                    at = suffix_at + suffix.chars().count();
                }
                "s" => {
                    pieces.extend([Piece::Number(number), Piece::Decade]);
                    at = suffix_at + 1;
                }
                _ => {
                    pieces.push(Piece::Number(number));
                    if let Some(unit) = glued_unit(&suffix, &pieces, language) {
                        pieces.push(Piece::Word(unit.to_owned()));
                        at = suffix_at + suffix.chars().count();
                    }
                }
            }
        } else if matches!(c, 'º' | 'ª') {
            // "nº": the letters before it are the word.
            at += 1;
        } else if c.is_alphabetic() {
            let start = at;
            while at < text.len()
                && !matches!(text[at], 'º' | 'ª')
                && (text[at].is_alphabetic()
                    || ('\u{0300}'..='\u{036f}').contains(&text[at])
                    || (text[at] == '\'' && text.get(at + 1).is_some_and(|c| c.is_alphabetic())))
            {
                at += 1;
            }
            let letters: String = text[start..at].iter().collect();
            if text.get(at) == Some(&'$') {
                pieces.push(Piece::Currency(currency_before(&letters)));
                at += 1;
            } else if letters == "n" && matches!(text.get(at), Some('º' | 'ª' | '°')) {
                pieces.push(Piece::Word("numero".to_owned()));
            } else {
                pieces.extend(plain(&letters, language).into_iter().map(Piece::Word));
            }
        } else {
            at += 1;
            let portuguese = language == ContentLanguage::Portuguese;
            match c {
                '$' => pieces.push(Piece::Currency("dollar")),
                '€' => pieces.push(Piece::Currency("euro")),
                '£' => pieces.push(Piece::Currency("pound")),
                '%' => pieces.push(Piece::Word("percent".to_owned())),
                '°' => pieces.push(Piece::Word("degree".to_owned())),
                '&' => pieces.push(Piece::Word(if portuguese { "e" } else { "and" }.to_owned())),
                '+' => pieces.push(Piece::Word(
                    if portuguese { "mais" } else { "plus" }.to_owned(),
                )),
                _ => {}
            }
        }
    }
    pieces
}

/// "VIII" in capitals. Only `I`, `V` and `X`: "CD" and "MIX" are words.
fn roman(word: &str) -> Option<u128> {
    let word = word.trim_matches(|c: char| !c.is_alphanumeric());
    if word.len() < 2 || !word.chars().all(|c| matches!(c, 'I' | 'V' | 'X')) {
        return None;
    }
    (2..40).find(|n| written_in_roman(*n) == word)
}

fn written_in_roman(mut number: u128) -> String {
    let mut roman = String::new();
    for (value, letters) in [(10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")] {
        while number >= value {
            roman.push_str(letters);
            number -= value;
        }
    }
    roman
}

/// A number written in digits. A separator before exactly three digits
/// parts thousands; both languages' texts, and a transcriber's, mix them.
fn literal(digits: &str) -> Number {
    let mut groups = digits.split(['.', ',']);
    let first = groups.next().unwrap_or_default();
    let rest: Vec<&str> = groups.collect();
    let thousands = !first.is_empty() && first.len() <= 3 && first != "0";
    let mut whole = first.to_owned();
    let mut decimals = String::new();
    for (index, group) in rest.iter().enumerate() {
        let last = index + 1 == rest.len();
        if thousands && group.len() == 3 {
            whole.push_str(group);
        } else if last {
            decimals = (*group).to_owned();
        } else {
            whole.push_str(group);
        }
    }
    Number { whole, decimals }
}

const ORDINALS_EN: [&str; 20] = [
    "first",
    "second",
    "third",
    "fourth",
    "fifth",
    "sixth",
    "seventh",
    "eighth",
    "ninth",
    "tenth",
    "eleventh",
    "twelfth",
    "thirteenth",
    "fourteenth",
    "fifteenth",
    "sixteenth",
    "seventeenth",
    "eighteenth",
    "nineteenth",
    "twentieth",
];
/// Without the ending of its gender.
const ORDINALS_PT: [&str; 10] = [
    "primeir", "segund", "terceir", "quart", "quint", "sext", "setim", "oitav", "non", "decim",
];
const ORDINAL_TENS_PT: [&str; 4] = ["decim", "vigesim", "trigesim", "quadragesim"];

/// "3rd", "21st" and "3º" as the words they are said with. "Twenty-first"
/// is a number and a word, and so is it here.
fn ordinal(number: &Number, feminine: bool, language: ContentLanguage) -> Vec<Piece> {
    let whole = || vec![Piece::Number(number.clone())];
    let Ok(value) = number.whole.parse::<usize>() else {
        return whole();
    };
    let word = |word: String| Piece::Word(word);
    match language {
        ContentLanguage::English => match value {
            1..=20 => vec![word(ORDINALS_EN[value - 1].to_owned())],
            21..=99 if value % 10 != 0 => vec![
                Piece::Number(Number::of((value - value % 10) as u128)),
                word(ORDINALS_EN[value % 10 - 1].to_owned()),
            ],
            _ => whole(),
        },
        ContentLanguage::Portuguese => {
            let end = if feminine { "a" } else { "o" };
            match value {
                1..=10 => vec![word(format!("{}{end}", ORDINALS_PT[value - 1]))],
                11..=49 => {
                    let tens = word(format!("{}{end}", ORDINAL_TENS_PT[value / 10 - 1]));
                    let unit = value % 10;
                    std::iter::once(tens)
                        .chain((unit > 0).then(|| word(format!("{}{end}", ORDINALS_PT[unit - 1]))))
                        .collect()
                }
                _ => whole(),
            }
        }
        _ => whole(),
    }
}

/// The unit written against a number ("5km", "10h"), as said. "5M" and
/// "5k" are amounts when a currency's sign came before.
fn glued_unit(suffix: &str, pieces: &[Piece], language: ContentLanguage) -> Option<&'static str> {
    let amount = pieces
        .iter()
        .rev()
        .nth(1)
        .is_some_and(|piece| matches!(piece, Piece::Currency(_)));
    let portuguese = language == ContentLanguage::Portuguese;
    Some(match suffix {
        "k" => {
            if portuguese {
                "mil"
            } else {
                "thousand"
            }
        }
        "m" | "mi" | "mn" if amount => {
            if portuguese {
                "milhoes"
            } else {
                "million"
            }
        }
        "b" | "bi" | "bn" if amount => {
            if portuguese {
                "bilhoes"
            } else {
                "billion"
            }
        }
        "x" => {
            if portuguese {
                "vezes"
            } else {
                "times"
            }
        }
        _ => unit(suffix)?,
    })
}

/// A unit's one name, from its abbreviation.
fn unit(abbreviation: &str) -> Option<&'static str> {
    Some(match abbreviation {
        "h" => "hour",
        "min" => "minute",
        "seg" | "s" => "second",
        "km" => "kilometer",
        "m" => "meter",
        "cm" => "centimeter",
        "mm" => "millimeter",
        "kg" => "kilo",
        "g" => "gram",
        "mg" => "milligram",
        "l" => "liter",
        "ml" => "milliliter",
        "ft" => "foot",
        "lb" | "lbs" => "pound",
        _ => return None,
    })
}

/// A written word, letters only, as the words it is said with.
fn plain(letters: &str, language: ContentLanguage) -> Vec<String> {
    let one = |word: &str| vec![word.to_owned()];
    match language {
        ContentLanguage::English => {
            if let Some(words) = contraction(letters) {
                return words;
            }
            let word = key(letters);
            match word.as_str() {
                "cannot" => vec!["can".to_owned(), "not".to_owned()],
                "gonna" => vec!["going".to_owned(), "to".to_owned()],
                "wanna" => vec!["want".to_owned(), "to".to_owned()],
                "oclock" => Vec::new(),
                _ => one(same_word(&word, language).unwrap_or(&word)),
            }
        }
        ContentLanguage::Portuguese => {
            let word = key(letters);
            match word.as_str() {
                "pro" => vec!["para".to_owned(), "o".to_owned()],
                _ => one(same_word(&word, language).unwrap_or(&word)),
            }
        }
        _ => one(&key(letters)),
    }
}

/// An English contraction in full.
fn contraction(letters: &str) -> Option<Vec<String>> {
    let words = |words: [&str; 2]| Some(words.map(key).to_vec());
    match letters {
        "can't" => return words(["can", "not"]),
        "won't" => return words(["will", "not"]),
        "shan't" => return words(["shall", "not"]),
        "let's" => return words(["let", "us"]),
        _ => {}
    }
    if let Some(verb) = letters.strip_suffix("n't") {
        return words([verb, "not"]);
    }
    let (subject, verb) = letters.split_once('\'')?;
    match verb {
        "re" => words([subject, "are"]),
        "ll" => words([subject, "will"]),
        "ve" => words([subject, "have"]),
        "m" => words([subject, "am"]),
        // On other words it is a possessive, which is heard as written.
        "s" if matches!(
            subject,
            "it" | "he"
                | "she"
                | "that"
                | "this"
                | "there"
                | "here"
                | "what"
                | "who"
                | "where"
                | "how"
        ) =>
        {
            words([subject, "is"])
        }
        _ => None,
    }
}

/// The one form of a word written in more than one way: an abbreviation,
/// a unit, a spelling, a homophone.
fn same_word(word: &str, language: ContentLanguage) -> Option<&'static str> {
    let shared = match word {
        "dollar" | "dollars" | "dolar" | "dolares" => "dollar",
        "reais" => "real",
        "euros" => "euro",
        "pounds" | "libra" | "libras" => "pound",
        "cents" | "centavo" | "centavos" => "cent",
        "km" | "kilometers" | "kilometres" | "kilometre" | "quilometro" | "quilometros" => {
            "kilometer"
        }
        "metre" | "meters" | "metres" | "metro" | "metros" => "meter",
        "cm" | "centimeters" | "centimetre" | "centimetres" | "centimetro" | "centimetros" => {
            "centimeter"
        }
        "mm" | "millimeters" | "millimetre" | "millimetres" | "milimetro" | "milimetros" => {
            "millimeter"
        }
        "kg" | "kilos" | "kilogram" | "kilograms" | "quilo" | "quilos" | "quilograma"
        | "quilogramas" => "kilo",
        "grams" | "grama" | "gramas" => "gram",
        "mg" | "milligrams" | "miligrama" | "miligramas" => "milligram",
        "litre" | "liters" | "litres" | "litro" | "litros" => "liter",
        "ml" | "milliliters" | "millilitre" | "millilitres" | "mililitro" | "mililitros" => {
            "milliliter"
        }
        "degrees" | "grau" | "graus" => "degree",
        "hours" | "hora" | "horas" => "hour",
        "min" | "minutes" | "minuto" | "minutos" => "minute",
        "feet" | "ft" => "foot",
        "etc" => "etcetera",
        "vs" => "versus",
        "ok" => "okay",
        "approx" => "approximately",
        _ => "",
    };
    if !shared.is_empty() {
        return Some(shared);
    }
    let own = match language {
        ContentLanguage::English => match word {
            "dr" => "doctor",
            "mr" => "mister",
            "mrs" => "missus",
            "prof" => "professor",
            "st" | "street" => "saint",
            "jr" => "junior",
            "sr" => "senior",
            "gen" => "general",
            "gov" => "governor",
            "capt" => "captain",
            "sgt" => "sergeant",
            "ave" => "avenue",
            "mt" => "mount",
            "dept" => "department",
            "grey" => "gray",
            "whilst" => "while",
            "their" | "theyre" => "there",
            "too" => "to",
            "jan" => "january",
            "feb" => "february",
            "aug" => "august",
            "sept" | "sep" => "september",
            "oct" => "october",
            "nov" => "november",
            "dec" => "december",
            _ => return None,
        },
        ContentLanguage::Portuguese => match word {
            "dr" => "doutor",
            "dra" => "doutora",
            "sr" => "senhor",
            "sra" => "senhora",
            "srta" => "senhorita",
            "prof" => "professor",
            "profa" => "professora",
            "av" => "avenida",
            "sec" => "seculo",
            "pag" => "pagina",
            "vc" => "voce",
            "pra" => "para",
            "ta" => "esta",
            "to" => "estou",
            "jan" => "janeiro",
            "fev" => "fevereiro",
            "abr" => "abril",
            "ago" => "agosto",
            "set" => "setembro",
            "out" => "outubro",
            "nov" => "novembro",
            _ => return None,
        },
        _ => return None,
    };
    Some(own)
}

/// A word that is part of a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NumberWord {
    /// Under a thousand, and of which size: units, ten to nineteen, tens,
    /// hundreds.
    Value(u128),
    /// "hundred", which multiplies what is before it.
    Hundred,
    /// The zeros of a thousand, a million, a billion.
    Scale(usize),
}

fn number_word(word: &str, language: ContentLanguage) -> Option<NumberWord> {
    use NumberWord::{Hundred, Scale, Value};
    match language {
        ContentLanguage::English => {
            const SMALL: [&str; 20] = [
                "zero",
                "one",
                "two",
                "three",
                "four",
                "five",
                "six",
                "seven",
                "eight",
                "nine",
                "ten",
                "eleven",
                "twelve",
                "thirteen",
                "fourteen",
                "fifteen",
                "sixteen",
                "seventeen",
                "eighteen",
                "nineteen",
            ];
            const TENS: [&str; 8] = [
                "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
            ];
            if let Some(value) = SMALL.iter().position(|small| *small == word) {
                return Some(Value(value as u128));
            }
            if let Some(tens) = TENS.iter().position(|tens| *tens == word) {
                return Some(Value((tens as u128 + 2) * 10));
            }
            Some(match word {
                "hundred" => Hundred,
                "thousand" => Scale(3),
                "million" => Scale(6),
                "billion" => Scale(9),
                "trillion" => Scale(12),
                _ => return None,
            })
        }
        ContentLanguage::Portuguese => Some(match word {
            "zero" => Value(0),
            "um" | "uma" => Value(1),
            "dois" | "duas" => Value(2),
            "tres" => Value(3),
            "quatro" => Value(4),
            "cinco" => Value(5),
            "seis" => Value(6),
            "sete" => Value(7),
            "oito" => Value(8),
            "nove" => Value(9),
            "dez" => Value(10),
            "onze" => Value(11),
            "doze" => Value(12),
            "treze" => Value(13),
            "catorze" | "quatorze" => Value(14),
            "quinze" => Value(15),
            "dezesseis" => Value(16),
            "dezessete" => Value(17),
            "dezoito" => Value(18),
            "dezenove" => Value(19),
            "vinte" => Value(20),
            "trinta" => Value(30),
            "quarenta" => Value(40),
            "cinquenta" => Value(50),
            "sessenta" => Value(60),
            "setenta" => Value(70),
            "oitenta" => Value(80),
            "noventa" => Value(90),
            "cem" | "cento" => Value(100),
            "duzentos" | "duzentas" => Value(200),
            "trezentos" | "trezentas" => Value(300),
            "quatrocentos" | "quatrocentas" => Value(400),
            "quinhentos" | "quinhentas" => Value(500),
            "seiscentos" | "seiscentas" => Value(600),
            "setecentos" | "setecentas" => Value(700),
            "oitocentos" | "oitocentas" => Value(800),
            "novecentos" | "novecentas" => Value(900),
            "mil" => Scale(3),
            "milhao" | "milhoes" => Scale(6),
            "bilhao" | "bilhoes" => Scale(9),
            "trilhao" | "trilhoes" => Scale(12),
            _ => return None,
        }),
        _ => None,
    }
}

const DECADES_EN: [&str; 8] = [
    "twenties",
    "thirties",
    "forties",
    "fifties",
    "sixties",
    "seventies",
    "eighties",
    "nineties",
];

/// Reads the numbers of a stretch of pieces.
struct Numbers<'a> {
    pieces: &'a [(Piece, usize)],
    language: ContentLanguage,
}

impl Numbers<'_> {
    fn word(&self, at: usize) -> Option<&str> {
        match self.pieces.get(at) {
            Some((Piece::Word(word), _)) => Some(word),
            _ => None,
        }
    }

    fn number_word(&self, at: usize) -> Option<NumberWord> {
        // "Por cento" is a share, not a hundred.
        if self.word(at) == Some("cento") && at > 0 && self.word(at - 1) == Some("por") {
            return None;
        }
        number_word(self.word(at)?, self.language)
    }

    fn conjunction(&self) -> &'static str {
        if self.language == ContentLanguage::Portuguese {
            "e"
        } else {
            "and"
        }
    }

    /// The one number that starts at `at`, and where it ends.
    fn cardinal(&self, at: usize) -> Option<(Number, usize)> {
        let mut next = at;
        // What is said before the last scale, and since.
        let mut total: u128 = 0;
        let mut smallest = usize::MAX;
        let mut since: Option<u128> = None;
        if self.language == ContentLanguage::English
            && matches!(self.word(at), Some("a" | "an"))
            && matches!(
                self.number_word(at + 1),
                Some(NumberWord::Hundred | NumberWord::Scale(_))
            )
        {
            since = Some(1);
            next += 1;
        }
        if let Some((Piece::Number(number), _)) = self.pieces.get(at) {
            next += 1;
            // "2.5 million", "5 thousand". What follows such an amount in
            // words ("5 mil e 300") goes on from it.
            let Some(NumberWord::Scale(zeros)) = self.number_word(next) else {
                return Some((number.clone(), next));
            };
            let number = number.clone().scaled(zeros);
            let (true, Ok(value)) = (number.decimals.is_empty(), number.whole.parse()) else {
                return Some((number, next + 1));
            };
            next += 1;
            let rest_at = next + usize::from(self.word(next) == Some(self.conjunction()));
            if let Some((Piece::Number(rest), _)) = self.pieces.get(rest_at)
                && rest.decimals.is_empty()
                && rest.whole.len() <= zeros
                && let Ok(rest) = rest.whole.parse::<u128>()
            {
                return Some((Number::of(value + rest), rest_at + 1));
            }
            (total, smallest) = (value, zeros);
        }
        loop {
            let started = next > at;
            let joined = started && self.word(next) == Some(self.conjunction());
            let from = next + usize::from(joined);
            let Some(word) = self.number_word(from) else {
                break;
            };
            match word {
                NumberWord::Value(value) => {
                    let fits = match since {
                        None => !started || (total > 0 && value > 0),
                        // "Forty three", "novecentos e quarenta".
                        Some(so_far) if value > 0 => {
                            (so_far > 0 && so_far % 100 == 0 && value < 100)
                                || (so_far % 100 >= 20 && so_far % 10 == 0 && value < 10)
                        }
                        Some(_) => false,
                    };
                    if !fits {
                        break;
                    }
                    since = Some(since.unwrap_or(0) + value);
                }
                NumberWord::Hundred => match since {
                    Some(so_far) if (1..100).contains(&so_far) => since = Some(so_far * 100),
                    None if !joined => since = Some(100),
                    _ => break,
                },
                NumberWord::Scale(zeros) => {
                    if joined || zeros >= smallest || since == Some(0) {
                        break;
                    }
                    total += since.take().unwrap_or(1) * 10u128.pow(zeros as u32);
                    smallest = zeros;
                }
            }
            next = from + 1;
        }
        if next == at || (total == 0 && since.is_none()) {
            return None;
        }
        let number = Number::of(total + since.unwrap_or(0));
        Some(self.with_decimals(number, next))
    }

    /// `number` with the decimals said after it: "two point five".
    fn with_decimals(&self, number: Number, at: usize) -> (Number, usize) {
        let point = match self.language {
            ContentLanguage::English => matches!(self.word(at), Some("point")),
            ContentLanguage::Portuguese => matches!(self.word(at), Some("virgula" | "ponto")),
            _ => false,
        };
        if !point {
            return (number, at);
        }
        let mut decimals = String::new();
        let mut next = at + 1;
        while let Some(NumberWord::Value(value)) = self.number_word(next) {
            next += 1;
            // "Twenty five" after the point is two digits, not three.
            let unit_at = next + usize::from(self.word(next) == Some(self.conjunction()));
            let unit = match self.number_word(unit_at) {
                Some(NumberWord::Value(unit @ 1..=9)) if value >= 20 && value % 10 == 0 => {
                    next = unit_at + 1;
                    unit
                }
                _ => 0,
            };
            decimals.push_str(&(value + unit).to_string());
        }
        if decimals.is_empty() {
            return (number, at);
        }
        let number = Number { decimals, ..number };
        match self.number_word(next) {
            Some(NumberWord::Scale(zeros)) => (number.scaled(zeros), next + 1),
            _ => (number, next),
        }
    }

    /// The numbers said one after the other from `at`, as one key: a year
    /// is "nineteen forty-three", and a time "ten thirty".
    fn run(&self, at: usize) -> Option<(String, usize)> {
        let (number, mut next) = self.cardinal(at)?;
        let mut run = number.key();
        loop {
            if let Some((Piece::Decade, _)) = self.pieces.get(next) {
                run.push('s');
                next += 1;
            } else if self.language == ContentLanguage::English
                && let Some(decade) = self
                    .word(next)
                    .and_then(|word| DECADES_EN.iter().position(|decade| *decade == word))
            {
                run.push_str(&format!("{}s", (decade + 2) * 10));
                next += 1;
            } else if self.language == ContentLanguage::English
                && self.word(next) == Some("oh")
                && let Some((number, end)) = self.cardinal(next + 1)
            {
                // "Nineteen oh five".
                run.push('0');
                run.push_str(&number.key());
                next = end;
            } else if self.language == ContentLanguage::Portuguese
                && self.word(next) == Some("e")
                && self.word(next + 1) == Some("meia")
            {
                // "Dez e meia".
                run.push_str("30");
                next += 2;
            } else if let Some((number, end)) = self.cardinal(next) {
                run.push_str(&number.key());
                next = end;
            } else {
                // "10h30", "dez horas e trinta": the hour is not said, or
                // is, and the time is the same.
                let after = next + 1 + usize::from(self.word(next + 1) == Some(self.conjunction()));
                match (self.word(next), self.cardinal(after)) {
                    (Some("hour"), Some((number, end)))
                        if number.whole.parse::<u8>().is_ok_and(|n| n < 60) =>
                    {
                        run.push_str(&number.key());
                        next = end;
                    }
                    _ => return Some((run, next)),
                }
            }
        }
    }
}

fn is_currency(word: &str) -> bool {
    matches!(word, "dollar" | "real" | "euro" | "pound")
}

/// The pieces with their numbers read, each currency after its amount.
fn collapse(pieces: &[(Piece, usize)], language: ContentLanguage) -> Vec<Said> {
    let numbers = Numbers { pieces, language };
    let mut said: Vec<Said> = Vec::new();
    let of = |key: String, range: Range<usize>, number: bool| Said {
        key,
        words: pieces[range.start].1..pieces[range.end - 1].1 + 1,
        number,
    };
    let mut at = 0;
    while at < pieces.len() {
        if let Some((run, end)) = numbers.run(at) {
            let digits = matches!(pieces[at].0, Piece::Number(_));
            let number = digits || run != "1";
            said.push(of(run, at..end, number));
            at = end;
            continue;
        }
        match &pieces[at].0 {
            Piece::Currency(currency) => {
                if let Some((run, end)) = numbers.run(at + 1) {
                    said.push(of(run, at..end, true));
                    said.push(of((*currency).to_owned(), at..end, false));
                    at = end;
                } else {
                    said.push(of((*currency).to_owned(), at..at + 1, false));
                    at += 1;
                }
            }
            Piece::Word(word) => {
                let next = numbers.word(at + 1);
                let after_number = said.last().is_some_and(|last| last.number);
                // "Milhões de dólares", "US dollars", "dólares americanos".
                let around_currency = (after_number
                    && matches!(word.as_str(), "de" | "us" | "american")
                    && next.is_some_and(is_currency))
                    || (matches!(word.as_str(), "americano" | "americanos")
                        && said.last().is_some_and(|last| last.key == "dollar"));
                if language == ContentLanguage::Portuguese && word == "por" && next == Some("cento")
                {
                    said.push(of("percent".to_owned(), at..at + 2, false));
                    at += 2;
                } else if around_currency {
                    at += 1;
                } else {
                    let word = after_number.then(|| unit(word)).flatten().unwrap_or(word);
                    if !word.is_empty() {
                        said.push(of(word.to_owned(), at..at + 1, false));
                    }
                    at += 1;
                }
            }
            Piece::Decade | Piece::Number(_) => at += 1,
        }
    }
    said
}

/// Whether two stretches that differ word by word still read the same
/// aloud: spelled apart or together, a number said another way, or a word
/// written as it sounds.
pub(crate) fn same_aloud(one: &[Said], other: &[Said], language: ContentLanguage) -> bool {
    let joined = |side: &[Said]| -> String { side.iter().map(|said| said.key.as_str()).collect() };
    let (a, b) = (joined(one), joined(other));
    if a == b {
        return true;
    }
    if one.is_empty() || other.is_empty() {
        return false;
    }
    let numbers = |side: &[Said]| side.iter().any(|said| said.number);
    if numbers(one) || numbers(other) {
        let known = matches!(
            language,
            ContentLanguage::English | ContentLanguage::Portuguese
        );
        if !known {
            return numbers(one) != numbers(other);
        }
        return amount(one) == amount(other);
    }
    sounds(&a, language) == sounds(&b, language)
}

/// A stretch with a number in it as its digits and its words, without
/// those that come and go with how a number is said.
fn amount(side: &[Said]) -> (String, String) {
    let (mut digits, mut words) = (String::new(), String::new());
    // "$5.05" and "five dollars and five cents": the cents are two digits.
    let money = side.iter().any(|said| is_currency(&said.key));
    let mut after_currency = false;
    for said in side {
        if is_currency(&said.key) {
            after_currency = true;
        }
        if said.key.starts_with(|c: char| c.is_ascii_digit()) {
            match said.key.split_once('p') {
                Some((whole, cents)) if money => {
                    digits.push_str(&format!("{whole}{cents:0<2}"));
                }
                _ if after_currency => digits.push_str(&format!("{:0>2}", said.key)),
                _ => digits.push_str(&said.key),
            }
        } else if !matches!(
            said.key.as_str(),
            "and" | "e" | "de" | "of" | "hour" | "minute" | "cent" | "point" | "virgula" | "ponto"
        ) {
            words.push_str(&said.key);
        }
    }
    (digits, words)
}

/// About how a word sounds, for a name or a word a transcriber spells its
/// own way: "Stephen" and "Stefen", "Luiz" and "Luís".
fn sounds(word: &str, language: ContentLanguage) -> String {
    let word = word
        .replace("ph", "f")
        .replace("th", "t")
        .replace("ck", "k")
        .replace("qu", "k");
    let letters: Vec<char> = word.chars().collect();
    let mut sound: Vec<char> = Vec::with_capacity(letters.len());
    for (index, c) in letters.iter().enumerate() {
        let next = letters.get(index + 1);
        let heard = match c {
            'c' if matches!(next, Some('e' | 'i' | 'y')) => 's',
            // "Ch" stays apart from "c".
            'c' if next == Some(&'h') => 'x',
            'c' | 'q' => 'k',
            'z' => 's',
            'y' => 'i',
            'h' if index > 0 || language == ContentLanguage::Portuguese => continue,
            c => *c,
        };
        if sound.last() != Some(&heard) {
            sound.push(heard);
        }
    }
    if sound.len() > 3 && sound.last() == Some(&'e') {
        sound.pop();
    }
    sound.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str, language: ContentLanguage) -> Vec<Said> {
        said_aloud(&text.split_whitespace().collect::<Vec<_>>(), language)
    }

    fn keys(text: &str, language: ContentLanguage) -> Vec<String> {
        said(text, language)
            .into_iter()
            .map(|said| said.key)
            .collect()
    }

    #[test]
    fn numbers_read_the_same_in_digits_and_in_words() {
        const EN: ContentLanguage = ContentLanguage::English;
        const PT: ContentLanguage = ContentLanguage::Portuguese;
        for (language, written, spoken, expected) in [
            (EN, "1943", "nineteen forty-three", "1943"),
            (
                EN,
                "1943",
                "one thousand nine hundred and forty three",
                "1943",
            ),
            (EN, "1905", "nineteen oh five", "1905"),
            (EN, "1900", "nineteen hundred", "1900"),
            (EN, "2005", "two thousand five", "2005"),
            (EN, "2024", "twenty twenty-four", "2024"),
            (EN, "1,500", "fifteen hundred", "1500"),
            (EN, "1,500", "one thousand five hundred", "1500"),
            (EN, "100", "a hundred", "100"),
            (EN, "2.5", "two point five", "2p5"),
            (EN, "2.5 million", "two point five million", "2500000"),
            (EN, "0.25", "zero point twenty-five", "0p25"),
            (EN, "5,000,000", "5 million", "5000000"),
            (EN, "10:30", "ten thirty", "1030"),
            (EN, "10:00", "ten o'clock", "10"),
            (EN, "1950s", "nineteen fifties", "1950s"),
            (EN, "World War II", "world war two", "world war 2"),
            (EN, "21st", "twenty-first", "20 first"),
            (EN, "3rd", "third", "third"),
            (PT, "1943", "mil novecentos e quarenta e três", "1943"),
            (PT, "2024", "dois mil e vinte e quatro", "2024"),
            (PT, "1.500", "mil e quinhentos", "1500"),
            (PT, "2,5 milhões", "dois vírgula cinco milhões", "2500000"),
            (PT, "5 mil e 300", "cinco mil e trezentos", "5300"),
            (PT, "10h30", "dez e meia", "1030"),
            (PT, "10h30", "dez horas e trinta", "1030"),
            (PT, "10h", "dez horas", "10 hour"),
            (PT, "século XX", "século vinte", "seculo 20"),
            (PT, "3º", "terceiro", "terceiro"),
            (PT, "21ª", "vigésima primeira", "vigesima primeira"),
            (PT, "50%", "cinquenta por cento", "50 percent"),
        ] {
            assert_eq!(keys(written, language).join(" "), expected, "{written}");
            assert_eq!(keys(spoken, language).join(" "), expected, "{spoken}");
        }
    }

    #[test]
    fn stretches_that_read_the_same_are_told_from_those_that_do_not() {
        const EN: ContentLanguage = ContentLanguage::English;
        const PT: ContentLanguage = ContentLanguage::Portuguese;
        const FR: ContentLanguage = ContentLanguage::French;
        for (language, one, other, same) in [
            (EN, "everyday", "every day", true),
            (EN, "US$ 5.50", "five dollars and fifty cents", true),
            (PT, "R$ 5,50", "cinco reais e cinquenta", true),
            (EN, "Kathryn", "Catherine", false),
            (EN, "Stephen", "Stefen", true),
            (PT, "Luiz", "Luís", true),
            (EN, "1943", "1934", false),
            (EN, "$5.05", "five dollars and five cents", true),
            (EN, "3.5", "thirty-five", false),
            (EN, "$3.5", "thirty-five dollars", false),
            (EN, "five dollars", "five euros", false),
            (EN, "ship", "sheep", false),
            (FR, "1943", "mille neuf cent quarante-trois", true),
            (FR, "1943", "1934", false),
        ] {
            assert_eq!(
                same_aloud(&said(one, language), &said(other, language), language),
                same,
                "{one} / {other}"
            );
        }
    }
}
