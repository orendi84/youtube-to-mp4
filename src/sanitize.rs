//! Port of `yt_dlp.utils.sanitize_filename(title, restricted=True)`, so that
//! files get the same names as they did under the Python implementation.

use unicode_normalization::UnicodeNormalization;
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

/// A character of the result; `substitute` marks ones standing in for a removed
/// character, which get de-duplicated and trimmed from both ends.
#[derive(Clone, Copy, PartialEq)]
struct Piece {
    ch: char,
    substitute: bool,
}

impl Piece {
    fn literal(ch: char) -> Self {
        Self {
            ch,
            substitute: false,
        }
    }

    fn substitute(ch: char) -> Self {
        Self {
            ch,
            substitute: true,
        }
    }

    fn is_trimmable(&self) -> bool {
        self.substitute || matches!(self.ch, ' ' | '_' | '-')
    }
}

fn accent_replacement(c: char) -> Option<&'static str> {
    Some(match c {
        'Â' | 'Ã' | 'Ä' | 'À' | 'Á' | 'Å' => "A",
        'Æ' => "AE",
        'Ç' => "C",
        'È' | 'É' | 'Ê' | 'Ë' => "E",
        'Ì' | 'Í' | 'Î' | 'Ï' => "I",
        'Ð' => "D",
        'Ñ' => "N",
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ő' | 'Ø' => "O",
        'Œ' => "OE",
        'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ű' => "U",
        'Ý' => "Y",
        'Þ' => "TH",
        'ß' => "ss",
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => "a",
        'æ' => "ae",
        'ç' => "c",
        'è' | 'é' | 'ê' | 'ë' => "e",
        'ì' | 'í' | 'î' | 'ï' => "i",
        'ð' => "o",
        'ñ' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ő' | 'ø' => "o",
        'œ' => "oe",
        'ù' | 'ú' | 'û' | 'ü' | 'ű' => "u",
        'ý' | 'ÿ' => "y",
        'þ' => "th",
        _ => return None,
    })
}

/// `12:34:56` becomes `12_34_56`.
fn join_timestamps(chars: &mut [char]) {
    for i in 1..chars.len().saturating_sub(1) {
        let after_digit = chars[i - 1].is_ascii_digit();
        if chars[i] == ':' && after_digit && chars[i + 1].is_ascii_digit() {
            chars[i] = '_';
        }
    }
}

fn replace(c: char, out: &mut Vec<Piece>) {
    if let Some(plain) = accent_replacement(c) {
        out.extend(plain.chars().map(Piece::literal));
        return;
    }
    match c {
        '?' | '"' => {}
        c if c < ' ' || c == '\u{7f}' => {}
        ':' => out.extend([Piece::substitute('_'), Piece::substitute('-')]),
        '\\' | '/' | '|' | '*' | '<' | '>' => out.push(Piece::substitute('_')),
        c if "!&'()[]{}$;`^,#".contains(c) || c.is_whitespace() || !c.is_ascii() => {
            let dropped = matches!(
                c.general_category_group(),
                GeneralCategoryGroup::Other | GeneralCategoryGroup::Mark
            );
            if !dropped {
                out.push(Piece::substitute('_'));
            }
        }
        c => out.push(Piece::literal(c)),
    }
}

pub fn sanitize_filename(title: &str) -> String {
    if title.is_empty() {
        return "download".to_owned();
    }
    let mut chars: Vec<char> = title.nfkc().collect();
    join_timestamps(&mut chars);

    let mut pieces = Vec::with_capacity(chars.len());
    for c in chars {
        replace(c, &mut pieces);
    }
    pieces.dedup_by(|a, b| a.substitute && *a == *b);

    if pieces.first().is_some_and(|p| p.substitute) {
        let keep_from = pieces.iter().position(|p| !p.is_trimmable());
        pieces.drain(..keep_from.unwrap_or(pieces.len()));
    }
    if pieces.last().is_some_and(|p| p.substitute) {
        let keep = pieces.iter().rposition(|p| !p.is_trimmable());
        pieces.truncate(keep.map_or(0, |i| i + 1));
    }

    // yt-dlp's further `_`/`.` tidying only runs for `is_id=False`, which the
    // Python implementation never passed, so it is deliberately absent.
    if pieces.is_empty() {
        "_".to_owned()
    } else {
        pieces.iter().map(|p| p.ch).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Expected values were produced by yt-dlp 2026.12.12 itself.
    #[test]
    fn matches_yt_dlp_restricted_mode() {
        for (input, expected) in VECTORS {
            assert_eq!(sanitize_filename(input), *expected, "input {input:?}");
        }
    }

    const VECTORS: &[(&str, &str)] = &[
        ("Test Video", "Test_Video"),
        (
            "Test Video : With | Special Chars",
            "Test_Video_-_With_Special_Chars",
        ),
        ("a/b\u{5c}c", "a_b_c"),
        ("what?*<>\u{22}", "what"),
        ("", "download"),
        (" ", "_"),
        (".", "."),
        ("..", ".."),
        ("...hidden", "...hidden"),
        ("___", "___"),
        ("-", "-"),
        ("-abc", "-abc"),
        ("- abc", "-_abc"),
        (": - x", "x"),
        ("x - :", "x"),
        ("12:34 Live 1:02:03", "12_34_Live_1_02_03"),
        ("a::b", "a_-_-b"),
        (
            "\u{c1}rv\u{ed}zt\u{171}r\u{151} t\u{fc}k\u{f6}rf\u{fa}r\u{f3}g\u{e9}p",
            "Arvizturo_tukorfurogep",
        ),
        (
            "Stra\u{df}e \u{c6}\u{d8}\u{c5} \u{fe} \u{f0} \u{dd} \u{ff}",
            "Strasse_AEOA_th_o_Y_y",
        ),
        (
            "\u{65e5}\u{672c}\u{8a9e}\u{306e}\u{30bf}\u{30a4}\u{30c8}\u{30eb}",
            "_",
        ),
        ("Mix \u{65e5}\u{672c} 2024", "Mix_2024"),
        (
            "\u{ff26}\u{ff55}\u{ff4c}\u{ff4c}\u{ff57}\u{ff49}\u{ff44}\u{ff54}\u{ff48}\u{ff01}",
            "Fullwidth",
        ),
        ("\u{e9}", "e"),
        ("e\u{301}x", "ex"),
        ("x\u{338}", "x"),
        ("emoji \u{1f3b5} mix", "emoji_mix"),
        ("tab\u{9}here\u{a}new", "tabherenew"),
        ("nbsp\u{a0}x", "nbsp_x"),
        ("zero\u{200b}width", "zerowidth"),
        (
            "Rock & Roll (Live) [HD] #1, $5; 100%",
            "Rock_Roll_Live_HD_1_5_100%",
        ),
        ("a__b", "a__b"),
        ("_x_", "_x_"),
        ("-_-", "-_-"),
        ("?-?", "-"),
        ("don't stop!", "don_t_stop"),
        ("\u{bd} \u{b2} \u{2122}", "1_2_2_TM"),
        ("a.b.mp3", "a.b.mp3"),
        ("....a....", "....a...."),
        ("{`^}", "_"),
        ("~+=@", "~+=@"),
        ("\u{0}\u{7f}", "_"),
        ("a - b", "a_-_b"),
        ("\u{3a9}\u{2248}\u{e7}\u{221a}", "c"),
    ];
}
