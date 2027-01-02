//! Who measured what, and the search.

use std::ops::Range;
use std::sync::OnceLock;

use crate::Kind;

/// Comes first among those who measured the same headphones.
const FIRST: &str = "oratory1990";

/// A measurement: the same headphones have one for each reviewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Entry {
    pub name: &'static str,
    /// Who measured them.
    pub reviewer: &'static str,
    pub kind: Kind,
    /// What they were measured with, or "unknown".
    pub rig: &'static str,
    folder: &'static str,
}

impl Entry {
    /// Where the file is in AutoEq, not encoded.
    pub fn path(&self) -> String {
        format!("measurements/{}/{}.csv", self.folder, self.name)
    }
}

/// The letters with an accent that are in the list, and how they are also written.
const ACCENTS: [(char, char); 5] = [('á', 'a'), ('é', 'e'), ('ö', 'o'), ('ø', 'o'), ('ü', 'u')];

/// A letter as it is searched: small, and without its accent.
fn plain(letter: char) -> impl Iterator<Item = char> {
    letter.to_lowercase().map(|small| {
        let accent = ACCENTS.iter().find(|accent| accent.0 == small);
        accent.map_or(small, |accent| accent.1)
    })
}

/// A name as it is searched: small letters without accents, and digits.
struct Key {
    text: String,
    /// Where its words begin. Letters and digits next to each other are two words.
    starts: Vec<usize>,
    entries: Range<usize>,
}

#[derive(Default)]
struct List {
    commit: &'static str,
    entries: Vec<Entry>,
    keys: Vec<Key>,
}

fn list() -> &'static List {
    static TEXT: OnceLock<String> = OnceLock::new();
    static LIST: OnceLock<List> = OnceLock::new();
    LIST.get_or_init(|| {
        let file = include_bytes!(concat!(env!("OUT_DIR"), "/headphones.txt"));
        let text = || String::from_utf8(crate::unpacked(file)).unwrap_or_default();
        List::read(TEXT.get_or_init(text))
    })
}

impl List {
    /// The format is explained in `scripts/headphone-list.py`.
    fn read(text: &'static str) -> Self {
        let mut lines = text.lines();
        let mut list = Self {
            commit: lines.next().unwrap_or_default(),
            ..Self::default()
        };
        let mut folders = Vec::new();
        for line in lines.by_ref().take_while(|line| !line.is_empty()) {
            let Some((letter, folder)) = line.split_once('\t') else {
                continue;
            };
            let mut parts = folder.splitn(4, '/');
            let reviewer = parts.next().unwrap_or_default();
            let kind = match parts.nth(1) {
                Some("in-ear") => Kind::InEar,
                Some("over-ear") => Kind::OverEar,
                _ => continue,
            };
            let empty = Entry {
                name: "",
                reviewer,
                kind,
                rig: parts.next().unwrap_or("unknown"),
                folder,
            };
            folders.push((letter, empty));
        }
        for (name, letters) in lines.filter_map(|line| line.split_once('\t')) {
            let from = list.entries.len();
            let inside = folders.iter().filter(|folder| letters.contains(folder.0));
            let entries = inside.map(|folder| Entry { name, ..folder.1 });
            list.entries.extend(entries);
            list.keys.push(Key::new(name, from..list.entries.len()));
        }
        list
    }
}

/// How well a name answers, the best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Match {
    /// Nothing else is in the name.
    All,
    Words,
    /// The beginning of words, as while typing.
    Beginning,
    /// The same, with the words of the search apart or in another order.
    WordsApart,
    BeginningsApart,
    Inside,
}

impl Key {
    fn new(name: &str, entries: Range<usize>) -> Self {
        let (mut text, mut starts) = (String::new(), Vec::new());
        let mut before = None;
        for letter in name.chars() {
            let class = letter.is_alphanumeric().then(|| letter.is_numeric());
            if class.is_some() {
                if class != before {
                    starts.push(text.len());
                }
                text.extend(plain(letter));
            }
            before = class;
        }
        starts.push(text.len());
        Self {
            text,
            starts,
            entries,
        }
    }

    /// The best place of `word` in the name.
    fn place(&self, word: &str) -> Option<Match> {
        let border = |at: usize| self.starts.binary_search(&at).is_ok();
        let places = self.text.match_indices(word).map(|(at, _)| {
            match (border(at), border(at + word.len())) {
                (true, true) => Match::Words,
                (true, false) => Match::Beginning,
                _ => Match::Inside,
            }
        });
        places.min()
    }

    /// `whole` is all of `words` together.
    fn answers(&self, whole: &str, words: &[String]) -> Option<Match> {
        if self.text == whole {
            return Some(Match::All);
        }
        let together = self.place(whole);
        if together.is_some_and(|found| found < Match::Inside) || words.len() < 2 {
            return together;
        }
        let mut worst = Match::Words;
        for word in words {
            match self.place(word) {
                Some(found) => worst = worst.max(found),
                None => return together,
            }
        }
        Some(match worst {
            Match::Words => Match::WordsApart,
            Match::Beginning => Match::BeginningsApart,
            _ => Match::Inside,
        })
    }
}

/// Every measurement there is, by name.
pub fn entries() -> &'static [Entry] {
    &list().entries
}

/// The state of AutoEq the list was made from.
pub(crate) fn commit() -> &'static str {
    list().commit
}

/// The measurements whose name has every word of `text`, the best answers first.
/// Capitals, accents, spaces, punctuation and the order of the words don't matter.
pub fn search(text: &str) -> Vec<&'static Entry> {
    let words: Vec<String> = text
        .split(|letter: char| !letter.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| word.chars().flat_map(plain).collect())
        .collect();
    let whole = words.concat();
    if whole.is_empty() {
        return Vec::new();
    }
    let list = list();
    let mut found = Vec::new();
    for key in &list.keys {
        if let Some(how) = key.answers(&whole, &words) {
            // The less there is besides what was written, the better.
            let order = (how, key.text.len(), key.text.as_str());
            found.extend(list.entries[key.entries.clone()].iter().map(|entry| {
                let reviewer = (entry.reviewer != FIRST, entry.reviewer);
                (order, reviewer, entry)
            }));
        }
    }
    found.sort_by_key(|(order, reviewer, _)| (*order, *reviewer));
    found.into_iter().map(|(_, _, entry)| entry).collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn names(text: &str) -> Vec<&'static str> {
        let mut names: Vec<_> = search(text).iter().map(|entry| entry.name).collect();
        names.dedup();
        names
    }

    #[test]
    fn the_whole_list_is_there() {
        let all = entries();
        let names: HashSet<_> = all.iter().map(|entry| entry.name).collect();
        assert_eq!((all.len(), names.len()), (4621, 3233));
        let paths: HashSet<_> = all.iter().map(Entry::path).collect();
        assert_eq!(paths.len(), all.len());
        assert!(commit().len() == 40 && commit().chars().all(|c| c.is_ascii_hexdigit()));
        for entry in all {
            let reviewer = entry.reviewer.to_lowercase();
            assert!(!["rtings", "innerfidelity", "headphone.com legacy"].contains(&&*reviewer));
            assert!(!entry.path().contains("5128") && !entry.path().contains("/earbud"));
            let hypethesonics = reviewer == "hypethesonics";
            assert_eq!(entry.rig == "GRAS RA0045", hypethesonics);
            assert_eq!(entry.rig == "unknown", !hypethesonics);
            if hypethesonics || reviewer == "dhrme" {
                assert_eq!(entry.kind, Kind::InEar);
            }
        }
    }

    #[test]
    fn every_reviewer_is_credited() {
        let credits = include_str!("../../../LICENSE-THIRD-PARTY.md");
        for entry in entries() {
            assert!(credits.contains(entry.reviewer), "{}", entry.reviewer);
        }
        assert!(credits.contains(commit()));
    }

    #[test]
    fn capitals_spaces_and_punctuation_do_not_matter() {
        let wanted = search("Sennheiser HD 600");
        assert_eq!(wanted[0].name, "Sennheiser HD 600");
        for text in [
            "sennheiser hd600",
            "SENNHEISER-HD/600",
            " sennheiserhd600. ",
        ] {
            assert_eq!(search(text), wanted, "{text}");
        }
        assert_eq!(names("hd600")[0], "Sennheiser HD 600");
        assert_eq!(names("(hd) 600!")[0], "Sennheiser HD 600");
        assert!(names("rØde nth100").contains(&"RØDE NTH-100"));
    }

    #[test]
    fn plain_letters_find_accented_names() {
        for (text, name) in [
            ("rode nth", "RØDE NTH-100"),
            ("erlkonig", "Vision Ears Erlkönig"),
            ("lea", "Tripowin Leá"),
            ("ecoute", "écoute Audio TH1 (passive)"),
            ("aur audio", "AüR Audio Aure"),
        ] {
            assert!(names(text).contains(&name), "{text}");
        }
        let accented = entries().iter().filter(|entry| !entry.name.is_ascii());
        let mut count = 0;
        for entry in accented {
            let text: String = entry.name.chars().flat_map(plain).collect();
            // A new list may bring a letter that isn't in the table.
            assert!(text.is_ascii(), "{}", entry.name);
            let found = search(&text);
            assert_eq!(found[0].name, entry.name);
            assert!(found.contains(&entry));
            assert_eq!(search(entry.name), found);
            count += 1;
        }
        assert!(count > 0);
    }

    #[test]
    fn the_words_can_be_in_any_order() {
        for text in ["600 hd sennheiser", "600 sennheiser hd", "hd600 sennheiser"] {
            assert_eq!(names(text)[0], "Sennheiser HD 600", "{text}");
        }
        assert!(search("sennheiser od200").is_empty());
    }

    #[test]
    fn whole_words_come_before_parts_of_words() {
        let found = names("hd 60");
        let place = |name| found.iter().position(|found| *found == name);
        assert!(place("Sennheiser HD 600").is_some());
        let key = |name: &str| Key::new(name, 0..0);
        let how = |name, whole: &str, words: &[&str]| {
            let words: Vec<String> = words.iter().map(|word| word.to_string()).collect();
            key(name).answers(whole, &words)
        };
        assert_eq!(how("HD 60", "hd60", &["hd", "60"]), Some(Match::All));
        assert_eq!(how("A HD60", "hd60", &["hd", "60"]), Some(Match::Words));
        assert_eq!(how("HD 600", "hd60", &["hd", "60"]), Some(Match::Beginning));
        let apart = how("60 x HD", "hd60", &["hd", "60"]);
        assert_eq!(apart, Some(Match::WordsApart));
        let apart = how("600 HDs", "hd60", &["hd", "60"]);
        assert_eq!(apart, Some(Match::BeginningsApart));
        assert_eq!(how("UHD 600", "hd60", &["hd60"]), Some(Match::Inside));
        assert_eq!(how("HD 800", "hd60", &["hd", "60"]), None);
    }

    #[test]
    fn each_reviewer_is_a_result_and_oratory1990_is_the_first() {
        let found = search("sennheiser hd 600");
        let same: Vec<_> = found
            .iter()
            .take_while(|entry| entry.name == "Sennheiser HD 600")
            .map(|entry| entry.reviewer)
            .collect();
        assert_eq!(same[0], "oratory1990");
        assert!(same.len() > 2);
        assert!(same[1..].is_sorted(), "{same:?}");
        // Wherever there is one of theirs, nobody comes before with the same name.
        for text in ["sony", "pro", "s"] {
            for pair in search(text).windows(2) {
                let equal = pair[0].name == pair[1].name;
                assert!(!equal || pair[1].reviewer != "oratory1990", "{pair:?}");
            }
        }
    }

    #[test]
    fn nothing_written_finds_nothing() {
        for text in ["", "  ", "&()", "no such headphones"] {
            assert!(search(text).is_empty(), "{text:?}");
        }
    }

    #[test]
    fn a_damaged_list_is_only_shorter() {
        for text in [
            "",
            "commit",
            "commit\na\tx\nb\tme/data/in-ear\n\nOne\tab\nTwo",
        ] {
            let list = List::read(text);
            assert_eq!(list.entries.len(), usize::from(text.len() > 10), "{text}");
        }
    }
}
