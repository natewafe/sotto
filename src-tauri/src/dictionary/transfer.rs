//! Import and export of the dictionary as a plain text or CSV file, and the
//! optional "AI tools" starter pack.
//!
//! Text file, one entry per line (blank lines and lines starting with `#` are
//! ignored):
//!
//! ```text
//! Claude <- clawed, claud
//! Claude Code <- cloud code
//! Anthropic
//! ```
//!
//! CSV file: first column the right spelling, second column the "sounds like"
//! forms separated by `;` or `|`. A first row starting with "word" is a header.
//! The format is chosen from the file name (`.csv`); anything else is text.

use super::{tidy_entry, upsert, DictionaryEntry};

/// Entries a file may add at once, and the size of the file Sotto will read.
pub const MAX_IMPORT_ENTRIES: usize = 5000;
pub const MAX_IMPORT_BYTES: usize = 1_000_000;

/// What an import found.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Imported {
    pub entries: Vec<DictionaryEntry>,
    /// Lines that were not usable, for the message shown to the user.
    pub skipped: usize,
}

pub fn parse(file_name: &str, content: &str) -> Result<Imported, String> {
    if content.len() > MAX_IMPORT_BYTES {
        return Err("That file is too large for a dictionary.".to_string());
    }
    let content = content.trim_start_matches('\u{feff}');
    let csv = file_name.to_lowercase().ends_with(".csv");
    let mut imported = if csv {
        parse_csv(content)
    } else {
        parse_text(content)
    };
    imported.entries.truncate(MAX_IMPORT_ENTRIES);
    Ok(imported)
}

fn split_forms(list: &str, separators: &[char]) -> Vec<String> {
    list.split(|c| separators.contains(&c))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

fn parse_text(content: &str) -> Imported {
    let mut out = Imported::default();
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (word, forms) = match line.split_once("<-") {
            Some((word, forms)) => (word.trim(), split_forms(forms, &[',', ';', '|'])),
            None => (line, Vec::new()),
        };
        push(&mut out, word, forms);
    }
    out
}

fn push(out: &mut Imported, word: &str, forms: Vec<String>) {
    let entry = DictionaryEntry {
        word: word.to_string(),
        sounds_like: forms,
        enabled: true,
    };
    match tidy_entry(&entry) {
        Some(entry) => {
            upsert(&mut out.entries, &entry);
        }
        None => out.skipped += 1,
    }
}

/// One CSV record per line; quotes may hold commas and doubled quotes.
fn csv_fields(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => fields.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    fields.push(field);
    fields
}

fn parse_csv(content: &str) -> Imported {
    let mut out = Imported::default();
    for (n, line) in content.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let fields = csv_fields(line);
        let word = fields[0].trim();
        if n == 0 && word.eq_ignore_ascii_case("word") {
            continue;
        }
        let forms = fields
            .get(1)
            .map(|f| split_forms(f, &[';', '|']))
            .unwrap_or_default();
        push(&mut out, word, forms);
    }
    out
}

pub fn export_text(entries: &[DictionaryEntry]) -> String {
    let mut out = String::from("# Sotto dictionary: right spelling <- sounds like, sounds like\n");
    for e in entries {
        if e.sounds_like.is_empty() {
            out.push_str(&e.word);
        } else {
            out.push_str(&format!("{} <- {}", e.word, e.sounds_like.join(", ")));
        }
        out.push('\n');
    }
    out
}

fn csv_quote(field: &str) -> String {
    if field.contains([',', '"', '\n']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

pub fn export_csv(entries: &[DictionaryEntry]) -> String {
    let mut out = String::from("word,sounds_like\n");
    for e in entries {
        out.push_str(&format!(
            "{},{}\n",
            csv_quote(&e.word),
            csv_quote(&e.sounds_like.join(";"))
        ));
    }
    out
}

/// The "AI tools" starter pack. Only phrases and unusual spellings are listed
/// as "sounds like", never a bare common word such as "cloud".
pub fn starter_pack() -> Vec<DictionaryEntry> {
    const PACK: &[(&str, &[&str])] = &[
        ("Claude", &["clawed", "claud"]),
        ("Claude Code", &["cloud code", "clawed code", "claud code"]),
        ("Anthropic", &["and tropic", "anthropik", "anthropick"]),
        ("ChatGPT", &["chat gpt", "chat g p t", "chat gp t"]),
        ("OpenAI", &["open ai", "open a i"]),
        ("GitHub", &["get hub", "git hub"]),
        ("GitLab", &["get lab", "git lab"]),
        ("Cloudroom", &["cloud room"]),
        ("Tauri", &["towery", "tau ree"]),
        ("Copilot", &["co pilot"]),
        ("Hugging Face", &["hugging face"]),
        (
            "VS Code",
            &["vs code", "v s code", "vscode", "visual studio code"],
        ),
        ("TypeScript", &["type script"]),
        ("JavaScript", &["java script"]),
        ("Node.js", &["node js", "node dot js"]),
        ("Next.js", &["next js", "next dot js"]),
        ("PostgreSQL", &["postgres sql", "post gres", "postgres q l"]),
        ("Supabase", &["super base", "supa base"]),
        ("Vercel", &["versel", "ver cell"]),
        ("Kubernetes", &["cooper netties", "kubernetties"]),
        ("npm", &["n p m"]),
        ("API", &["a p i"]),
        ("LLM", &["l l m"]),
        ("Ollama", &["o llama", "oh llama"]),
        ("Sotto", &["soto"]),
    ];
    PACK.iter()
        .map(|(word, forms)| DictionaryEntry::new(word, forms))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_text_format() {
        let got = parse(
            "words.txt",
            "# my words\nClaude <- clawed, claud\n\nClaude Code <- cloud code\nAnthropic\n",
        )
        .unwrap();
        assert_eq!(got.entries.len(), 3);
        assert_eq!(
            got.entries[0],
            DictionaryEntry::new("Claude", &["clawed", "claud"])
        );
        assert_eq!(got.entries[2], DictionaryEntry::new("Anthropic", &[]));
    }

    #[test]
    fn reads_csv_with_quotes_and_a_header() {
        let got = parse(
            "words.csv",
            "word,sounds_like\nClaude,clawed;claud\n\"Hello, World\",\"hello world\"\n",
        )
        .unwrap();
        assert_eq!(got.entries.len(), 2);
        assert_eq!(got.entries[1].word, "Hello, World");
        assert_eq!(got.entries[0].sounds_like, vec!["clawed", "claud"]);
    }

    #[test]
    fn export_then_import_round_trips() {
        let list = vec![
            DictionaryEntry::new("Claude", &["clawed", "claud"]),
            DictionaryEntry::new("Anthropic", &[]),
        ];
        for (name, text) in [("a.txt", export_text(&list)), ("a.csv", export_csv(&list))] {
            assert_eq!(parse(name, &text).unwrap().entries, list, "{name}");
        }
    }

    #[test]
    fn csv_quotes_survive_a_round_trip() {
        let list = vec![DictionaryEntry::new("Say \"hi\", ok", &["say hi ok"])];
        assert_eq!(parse("a.csv", &export_csv(&list)).unwrap().entries, list);
    }

    /// The exact bytes of the two export files, so a file a user opens in
    /// Notepad or a spreadsheet looks the way the Dictionary page promises.
    #[test]
    fn the_export_files_are_exactly_what_people_expect() {
        let list = vec![
            DictionaryEntry::new("Claude", &["clawed", "claud"]),
            DictionaryEntry::new("Anthropic", &[]),
            DictionaryEntry::new("Say \"hi\", ok", &["say hi ok"]),
            DictionaryEntry::new("Siobhán", &["shivon"]),
        ];
        assert_eq!(
            export_text(&list),
            "# Sotto dictionary: right spelling <- sounds like, sounds like\n\
             Claude <- clawed, claud\n\
             Anthropic\n\
             Say \"hi\", ok <- say hi ok\n\
             Siobhán <- shivon\n"
        );
        assert_eq!(
            export_csv(&list),
            "word,sounds_like\n\
             Claude,clawed;claud\n\
             Anthropic,\n\
             \"Say \"\"hi\"\", ok\",say hi ok\n\
             Siobhán,shivon\n"
        );
    }

    #[test]
    fn an_empty_dictionary_exports_only_the_header() {
        assert_eq!(
            export_text(&[]),
            "# Sotto dictionary: right spelling <- sounds like, sounds like\n"
        );
        assert_eq!(export_csv(&[]), "word,sounds_like\n");
        assert!(parse("a.txt", &export_text(&[]))
            .unwrap()
            .entries
            .is_empty());
        assert!(parse("a.csv", &export_csv(&[])).unwrap().entries.is_empty());
    }

    /// A file written by a spreadsheet: Windows line endings and a byte order mark.
    #[test]
    fn csv_from_a_spreadsheet_with_windows_line_endings_imports() {
        let got = parse(
            "words.csv",
            "\u{feff}word,sounds_like\r\nClaude,clawed;claud\r\nAnthropic,\r\n",
        )
        .unwrap();
        assert_eq!(got.entries.len(), 2);
        assert_eq!(got.entries[0].sounds_like, vec!["clawed", "claud"]);
        assert!(got.entries[1].sounds_like.is_empty());
    }

    #[test]
    fn a_byte_order_mark_and_duplicates_are_handled() {
        let got = parse("a.txt", "\u{feff}Claude <- clawed\nclaude <- claud\n").unwrap();
        assert_eq!(got.entries.len(), 1);
        assert_eq!(got.entries[0].sounds_like, vec!["clawed", "claud"]);
    }

    #[test]
    fn a_huge_file_is_refused() {
        assert!(parse("a.txt", &"x".repeat(MAX_IMPORT_BYTES + 1)).is_err());
    }

    #[test]
    fn the_starter_pack_has_no_bare_common_word_forms() {
        for entry in starter_pack() {
            assert!(super::super::risky_forms(&entry).is_empty(), "{entry:?}");
        }
        assert!(starter_pack().len() >= 20);
    }
}
