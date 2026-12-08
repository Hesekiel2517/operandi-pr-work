//! TypeOp hyphenation: where a word may break at the end of a line, from
//! the hyphenation pattern files LibreOffice and Hunspell use (`hyph_*.dic`).
//!
//! The TypeOp kit hyphenates with Pyphen and LibreOffice's dictionaries
//! (`layout.py` `_hyphenator` / `_try_hyphen`). Here Frank Liang's pattern
//! method (F. M. Liang, "Word Hy-phen-a-tion by Com-put-er", Stanford
//! 1983) is written anew; no Pyphen or libhyphen code is used. The files
//! keep their own licences (docs/licenses/hyphenation, docs/DEPENDENCIES.md).
//!
//! A file can have two levels (German): the first finds the parts of a
//! compound word, the second hyphenates each part; both are used, with
//! the file's own minimum lengths at the word's ends and the parts' ends.
//! Patterns that change letters when hyphenating (`/` entries, old German
//! `ck` to `k-k`) are left out.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// The pattern files that ship with Operandi, by language code.
const SHIPPED: [(&str, &[u8]); 5] = [
    ("de_DE", include_bytes!("hyphenation/hyph_de_DE.dic")),
    ("en_US", include_bytes!("hyphenation/hyph_en_US.dic")),
    ("es", include_bytes!("hyphenation/hyph_es.dic")),
    ("fr", include_bytes!("hyphenation/hyph_fr.dic")),
    ("it_IT", include_bytes!("hyphenation/hyph_it_IT.dic")),
];

/// The language codes that ship, for lists and messages.
pub fn languages() -> Vec<&'static str> {
    SHIPPED.iter().map(|(l, _)| *l).collect()
}

/// One level of patterns: letters to the values between them.
#[derive(Default)]
struct Level {
    patterns: HashMap<Vec<char>, Vec<u8>>,
    longest: usize,
}

impl Level {
    fn add(&mut self, pattern: &str) {
        let mut letters = Vec::new();
        let mut values = vec![0u8];
        for c in pattern.chars() {
            if let Some(d) = c.to_digit(10) {
                *values.last_mut().expect("never empty") = d as u8;
            } else {
                letters.push(c);
                values.push(0);
            }
        }
        if letters.is_empty() {
            return;
        }
        self.longest = self.longest.max(letters.len());
        self.patterns.insert(letters, values);
    }

    /// The odd-valued places in `word` (lowercase letters), as counts of
    /// letters before the break.
    fn values(&self, word: &[char]) -> Vec<u8> {
        let mut padded = Vec::with_capacity(word.len() + 2);
        padded.push('.');
        padded.extend_from_slice(word);
        padded.push('.');
        let mut out = vec![0u8; padded.len() + 1];
        for start in 0..padded.len() {
            for end in start + 1..=(start + self.longest).min(padded.len()) {
                if let Some(v) = self.patterns.get(&padded[start..end]) {
                    for (k, &x) in v.iter().enumerate() {
                        let slot = &mut out[start + k];
                        *slot = (*slot).max(x);
                    }
                }
            }
        }
        // out[i] is the value before padded[i]; padded[i] is word[i - 1],
        // so the break after `n` letters of the word is out[n + 1].
        (0..=word.len()).map(|n| out[n + 1]).collect()
    }
}

/// A loaded pattern file.
pub struct Hyphenator {
    levels: Vec<Level>,
    left: usize,
    right: usize,
    compound_left: usize,
    compound_right: usize,
}

impl Hyphenator {
    /// Reads a `hyph_*.dic` file: its first line names the character set
    /// (UTF-8 or ISO8859-1), then settings, patterns and `NEXTLEVEL`.
    pub fn parse(bytes: &[u8]) -> Self {
        let first_end = bytes
            .iter()
            .position(|&b| b == b'\n')
            .unwrap_or(bytes.len());
        let charset = String::from_utf8_lossy(&bytes[..first_end])
            .trim()
            .to_uppercase();
        let text: String = if charset.starts_with("UTF") {
            String::from_utf8_lossy(&bytes[first_end..]).into_owned()
        } else {
            // ISO8859-1: every byte is the character with that number.
            bytes[first_end..].iter().map(|&b| char::from(b)).collect()
        };
        let mut h = Self {
            levels: vec![Level::default()],
            left: 2,
            right: 2,
            compound_left: 0,
            compound_right: 0,
        };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with('%') {
                continue;
            }
            let mut words = line.split_whitespace();
            let key = words.next().unwrap_or_default();
            let number = || words.clone().next().and_then(|n| n.parse::<usize>().ok());
            match key {
                "LEFTHYPHENMIN" => h.left = number().unwrap_or(h.left),
                "RIGHTHYPHENMIN" => h.right = number().unwrap_or(h.right),
                "COMPOUNDLEFTHYPHENMIN" => h.compound_left = number().unwrap_or(0),
                "COMPOUNDRIGHTHYPHENMIN" => h.compound_right = number().unwrap_or(0),
                "NEXTLEVEL" => h.levels.push(Level::default()),
                "NOHYPHEN" => {}
                _ if line.contains('/') => {} // letter-changing breaks
                _ if line.chars().next().is_some_and(|c| c.is_ascii_uppercase()) => {}
                _ => h
                    .levels
                    .last_mut()
                    .expect("never empty")
                    .add(&line.to_lowercase()),
            }
        }
        h.left = h.left.max(1);
        h.right = h.right.max(1);
        h
    }

    /// Where `word` may break, as counts of letters before each break,
    /// ascending. Words shorter than the minimums give none.
    pub fn positions(&self, word: &str) -> Vec<usize> {
        let lower: Vec<char> = word.chars().flat_map(char::to_lowercase).collect();
        // Lowercasing may change the length (rare letters): then stay safe.
        if lower.len() != word.chars().count() || lower.len() < self.left + self.right {
            return Vec::new();
        }
        let n = lower.len();
        let allowed = |k: usize| k >= self.left && n - k >= self.right;
        let mut breaks = vec![false; n + 1];
        if self.levels.len() >= 2 {
            // Compound parts first, then each part on its own.
            let parts = self.levels[0].values(&lower);
            let mut cuts = vec![0];
            for k in 1..n {
                if parts[k] % 2 == 1 && allowed(k) {
                    breaks[k] = true;
                    cuts.push(k);
                }
            }
            cuts.push(n);
            let (cl, cr) = (self.compound_left.max(1), self.compound_right.max(1));
            for w in cuts.windows(2) {
                let (a, b) = (w[0], w[1]);
                let values = self.levels[self.levels.len() - 1].values(&lower[a..b]);
                for k in 1..b - a {
                    let inner = (a == 0 || k >= cl) && (b == n || b - a - k >= cr);
                    if values[k] % 2 == 1 && inner && allowed(a + k) {
                        breaks[a + k] = true;
                    }
                }
            }
        } else {
            let values = self.levels[0].values(&lower);
            for k in 1..n {
                breaks[k] = values[k] % 2 == 1 && allowed(k);
            }
        }
        (1..n).filter(|&k| breaks[k]).collect()
    }
}

/// The hyphenator for `language`: a shipped code (`de_DE`, `en_US` ...; a
/// code that names only the language, `de` or `de_AT`, takes the shipped
/// one of that language), or the path of a `hyph_*.dic` file. Cached.
pub fn hyphenator(language: &str) -> Result<Arc<Hyphenator>, String> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<Hyphenator>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let key = language.trim().to_owned();
    if let Some(hit) = cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
        return Ok(hit);
    }
    let normal = key.replace('-', "_");
    let lang = normal.split('_').next().unwrap_or_default().to_lowercase();
    let shipped = SHIPPED
        .iter()
        .find(|(code, _)| code.eq_ignore_ascii_case(&normal))
        .or_else(|| {
            SHIPPED
                .iter()
                .find(|(code, _)| code.split('_').next().is_some_and(|l| l == lang))
        });
    let loaded = match shipped {
        Some((_, bytes)) => Hyphenator::parse(bytes),
        None if std::path::Path::new(&key).is_file() => {
            let bytes = std::fs::read(&key)
                .map_err(|e| format!("Can't read hyphenation file {key}: {e}"))?;
            Hyphenator::parse(&bytes)
        }
        None => {
            return Err(format!(
                "No hyphenation for \"{key}\" (shipped: {}; or give a hyph_*.dic file)",
                languages().join(", ")
            ));
        }
    };
    let loaded = Arc::new(loaded);
    if let Ok(mut c) = cache.lock() {
        c.insert(key, loaded.clone());
    }
    Ok(loaded)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(lang: &str, word: &str) -> String {
        let h = hyphenator(lang).unwrap();
        let chars: Vec<char> = word.chars().collect();
        let mut out = String::new();
        let mut last = 0;
        for k in h.positions(word) {
            out.extend(&chars[last..k]);
            out.push('-');
            last = k;
        }
        out.extend(&chars[last..]);
        out
    }

    #[test]
    fn english_words_break_where_dictionaries_break_them() {
        assert_eq!(split("en_US", "hyphenation"), "hy-phen-ation");
        assert_eq!(split("en", "typography"), "ty-pog-ra-phy");
        // Too short for the minimums (2 left, 3 right).
        assert_eq!(split("en_US", "into"), "into");
        // Case is kept, breaks are the same.
        assert_eq!(split("en_US", "Hyphenation"), "Hy-phen-ation");
    }

    #[test]
    fn german_compounds_break_between_their_parts() {
        assert_eq!(split("de_DE", "Silbentrennung"), "Sil-ben-tren-nung");
        assert_eq!(
            split("de", "Donaudampfschifffahrt"),
            "Do-nau-dampf-schiff-fahrt"
        );
        assert_eq!(
            split("de_DE", "Bundesverfassungsgericht"),
            "Bun-des-ver-fas-sungs-ge-richt"
        );
        // Umlauts read from the ISO 8859-1 file.
        let s = split("de_AT", "Schönheit");
        assert_eq!(s, "Schön-heit");
    }

    #[test]
    fn unknown_languages_say_what_ships() {
        let err = hyphenator("xx_YY").err().unwrap();
        assert!(err.contains("de_DE") && err.contains("en_US"), "{err}");
    }

    #[test]
    fn a_tiny_file_reads_its_settings_and_patterns() {
        let h = Hyphenator::parse(b"UTF-8\nLEFTHYPHENMIN 1\nRIGHTHYPHENMIN 1\na1b\n");
        assert_eq!(h.positions("ab"), vec![1]);
        assert_eq!(h.positions("cab"), vec![2]);
        assert!(h.positions("ba").is_empty());
    }
}
