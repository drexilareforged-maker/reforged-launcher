// (r109) A test alone: every sentence the program itself can tell a player has its Russian in ui/lang/ru.json. A sentence is a piece of
// text in the sources (src-tauri and online, their tests left out) that starts with a capital letter or a name put in, ends with a full
// stop and has words; the page shows such texts as they come, and i18n.js looks each up as it does here. Not looked at: what has a code
// ("RF-302|...": the page says those from errors.js, in both languages), and pieces without a full stop.
// A new sentence that fails here: give it its Russian ("patterns" when a name or a number is put in, {a}, {#n}), or, when only we can see
// it, a line in OURS.
use regex::Regex;
use std::{collections::BTreeMap, fs, path::Path};

/// Only we see these: a wrong manifest of our own, a call no page makes, a text the page has its own words for, one written into a map
const OURS: &[&str] = &[
    "Made with the Reforged Map Maker.",
    "No content manifest for \"{}\".",
    "No engine manifest for \"{}\".",
    "Not something this tab asks for.",
    "That engine keeps no replays.",
    "That isn't a chat call.",
    "That isn't a folder the launcher opens.",
    "That isn't one of the admins' tools.",
    "That isn't one of the engines' logs.",
    "That isn't one of the game's logs.",
    "That isn't one of the licences offered.",
    "The launcher has no such language.",
    "The map generator's manifest names a program outside the engines folder.",
    "The other client's settings file was not found where it keeps it.",
    "The session is not a plain game configuration.",
    "The setup isn't a plain game configuration.",
    "There is no such choice.",
    "This file is too big to be a settings backup.",
    "This file is too big to be a settings file.",
    "{} has no download in its manifest.",
    "{} keeps no {} the launcher knows of.",
    "{} needs the content \"{}\", which has no manifest in launcher/content.",
    "{}'s manifest has no SHA-256 for its download.",
    "{}'s manifest names no program.",
];

/// The sentences of one source file, as they stand in it
fn sentences(source: &str) -> Vec<String> {
    let text = source.replace("\r\n", "\n");
    let tests = Regex::new(r"\n#\[cfg\(test\)\]\nmod \w+ \{").unwrap();
    let text = tests.split(&text).next().unwrap();
    // (a quote as a character, a comment, and a raw text with quotes in it are none)
    let piece = Regex::new(r##"'\\?"'|r#"[\s\S]*?"#|//[^\n]*|"((?:[^"\\]|\\[\s\S])*)""##).unwrap();
    let (joined, whole) = (Regex::new(r"\\\n\s*").unwrap(), Regex::new(r"^[A-Z{].*[a-z]{3} [a-z].*\.$").unwrap());
    let coded = Regex::new(r"^(RF-\d+|\{\w*\})\|").unwrap();
    piece.captures_iter(text).filter_map(|c| c.get(1)).map(|m| joined.replace_all(m.as_str(), "").replace("\\\"", "\"").replace("\\\\", "\\"))
        .filter(|s| whole.is_match(s) && !coded.is_match(s)).collect()
}

/// ru.json as i18n.js reads it: a whole text, one with parts put in, or else each of its sentences
struct Russian {
    strings: Vec<String>,
    patterns: Vec<Regex>,
}
impl Russian {
    fn read(json: &str) -> Russian {
        let v: serde_json::Value = serde_json::from_str(json).unwrap();
        let part = Regex::new(r"\\\{(\\#)?\w+\\\}").unwrap();
        let pattern = |k: &String| Regex::new(&format!("^{}$", part.replace_all(&regex::escape(k), |c: &regex::Captures| if c.get(1).is_some() { r"\d[\d,.]*" } else { ".+?" }))).unwrap();
        Russian { strings: v["strings"].as_object().unwrap().keys().cloned().collect(), patterns: v["patterns"].as_object().unwrap().keys().map(pattern).collect() }
    }
    fn has(&self, s: &str) -> bool {
        self.strings.iter().any(|k| k == s) || self.patterns.iter().any(|p| p.is_match(s))
    }
    /// (with a number, or a name, for what the program puts in)
    fn knows(&self, s: &str) -> bool {
        let put = Regex::new(r"\{[^{}]*\}").unwrap();
        ["7", "Xy"].iter().any(|x| {
            let t = put.replace_all(s, *x);
            self.has(&t) || (t.contains(". ") && t.trim_end_matches('.').split(". ").all(|p| self.has(&format!("{}.", p))))
        })
    }
}

#[test]
fn every_sentence_of_the_program_has_its_russian() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ru = Russian::read(&fs::read_to_string(here.join("../ui/lang/ru.json")).unwrap());
    let mut found = BTreeMap::new();
    for dir in ["src", "../online/src"] {
        for f in fs::read_dir(here.join(dir)).unwrap().map(|f| f.unwrap().path()) {
            if f.extension().is_some_and(|e| e == "rs") && !f.ends_with("texts.rs") {
                for s in sentences(&fs::read_to_string(&f).unwrap()) {
                    found.entry(s).or_insert_with(|| f.file_name().unwrap().to_string_lossy().into_owned());
                }
            }
        }
    }
    assert!(found.len() > 200, "the sources are read: {} sentences", found.len());
    let missing: Vec<_> = found.iter().filter(|(s, _)| !OURS.contains(&s.as_str()) && !ru.knows(s)).map(|(s, f)| format!("{}: {}", f, s)).collect();
    assert!(missing.is_empty(), "{} without Russian (ui/lang/ru.json):\n{}", missing.len(), missing.join("\n"));
    let gone: Vec<_> = OURS.iter().filter(|s| !found.contains_key(**s)).collect();
    assert!(gone.is_empty(), "in OURS, but the program has no such text any more: {:?}", gone);
}

#[test]
fn a_sentence_without_russian_is_found() {
    let src = "fn a() {\n  // \"This is a comment here.\"\n  fail(\"You have no \\\"map\\\" here.\"); let q = '\"'; format!(\"{} is not here \\\n     now.\", x);\n  \"RF-302|The code tells it all.\"; \"not a sentence\"\n}\n#[cfg(test)]\nmod t { \"This is only a test.\" }";
    assert_eq!(sentences(src), ["You have no \"map\" here.", "{} is not here now."]);
    let ru = Russian::read(r#"{"strings": {"One is here.": "-", "Two are here.": "-"}, "patterns": {"{a} has {#n} mods here.": "-"}}"#);
    assert!(ru.knows("One is here. Two are here.") && ru.knows("{} has {} mods here."));
    assert!(!ru.knows("One is here. Three are here.") && !ru.knows("{} has no mods here."));
}
