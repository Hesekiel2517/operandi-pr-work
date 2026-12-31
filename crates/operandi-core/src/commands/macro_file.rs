//! Macro files (UIC-233, UIC-235, MAC-01, MAC-02, MAC-20): a plain list of
//! command lines in the reference's `.lxm` text format.
//!
//! The first line is `#LXMacro#`. After it comes one command per line;
//! blank lines and lines that start with `#` are skipped. `%1`, `%2` ... in
//! a line stand for the run's arguments and `%%` is a plain `%`. This file
//! only reads, writes and fills in text; the app runs the lines.
use crate::Result;

/// The first line of every macro file.
pub const HEADER: &str = "#LXMacro#";
/// The extension macro files have by habit (MAC-20).
pub const EXTENSION: &str = "lxm";
/// Operandi's own comment line that keeps a stored macro's description
/// (MAC-21). Other programs read it as any other comment.
const DESCRIPTION: &str = "# Description: ";

/// One command of a macro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MacroLine {
    /// Its line in the file, counted from 1, for messages (MAC-03).
    pub number: usize,
    /// The command as written, arguments not filled in yet.
    pub text: String,
}

/// A macro as read from its file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MacroFile {
    pub description: String,
    pub lines: Vec<MacroLine>,
}

/// Reads a macro file's text. Refused without the `#LXMacro#` line, so a
/// script or any other text file never runs as commands by mistake.
pub fn parse(text: &str) -> Result<MacroFile> {
    // Windows editors may put a byte order mark before the first line.
    let text = text.trim_start_matches('\u{feff}');
    let mut lines = text.lines().enumerate();
    if !lines
        .next()
        .is_some_and(|(_, first)| first.trim_end().eq_ignore_ascii_case(HEADER))
    {
        return Err(format!("Not a macro: its first line must be {HEADER}"));
    }
    let mut out = MacroFile::default();
    for (i, line) in lines {
        if let Some(description) = line.strip_prefix(DESCRIPTION) {
            out.description = description.trim().to_owned();
        }
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        out.lines.push(MacroLine {
            number: i + 1,
            text: line.trim().to_owned(),
        });
    }
    Ok(out)
}

/// A macro file's text for `lines` that were run as they stand: a `%` in
/// them is written `%%`, so a replay reads it back as a plain `%`.
pub fn write_recorded<'a>(description: &str, lines: impl IntoIterator<Item = &'a str>) -> String {
    let escaped: Vec<String> = lines.into_iter().map(|l| l.replace('%', "%%")).collect();
    write(description, escaped.iter().map(String::as_str))
}

/// A macro file's text for `lines` as a macro holds them (`%1` stays an
/// argument).
pub fn write<'a>(description: &str, lines: impl IntoIterator<Item = &'a str>) -> String {
    let mut out = format!("{HEADER}\n");
    let description = one_line(description);
    if !description.is_empty() {
        out.push_str(DESCRIPTION);
        out.push_str(&description);
        out.push('\n');
    }
    for line in lines {
        out.push_str(&one_line(line));
        out.push('\n');
    }
    out
}

/// A macro file's `text` with its description changed; its other comments
/// stay.
pub fn with_description(text: &str, description: &str) -> String {
    let mut lines = text.lines();
    let mut out = format!("{}\n", lines.next().unwrap_or(HEADER));
    let description = one_line(description);
    if !description.is_empty() {
        out.push_str(&format!("{DESCRIPTION}{description}\n"));
    }
    for line in lines.filter(|line| !line.starts_with(DESCRIPTION)) {
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// A line break inside a value would cut its command in two.
fn one_line(text: &str) -> String {
    text.split(['\r', '\n'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `line` with `%1`, `%2` ... replaced by `args` and `%%` by `%` (MAC-02).
/// An argument that stands alone is always one value, also with spaces in
/// it; inside quotes, braces or a longer word it is plain text (MGP-74). A
/// `%` before anything else stays, as in `[50 %]`. Refused when the line
/// needs an argument the run didn't give.
pub fn fill_in(line: &str, args: &[String]) -> Result<String> {
    let mut out = String::with_capacity(line.len());
    for part in parts(line) {
        match part {
            Part::Text(text) => out.push_str(text),
            Part::Percent => out.push('%'),
            Part::Argument { digits, alone } => {
                let number: usize = digits
                    .parse()
                    .map_err(|_| format!("%{digits} isn't an argument number"))?;
                let value = number
                    .checked_sub(1)
                    .and_then(|i| args.get(i))
                    .ok_or_else(|| format!("argument %{number} wasn't given"))?;
                if alone {
                    out.push_str(&one_word(value));
                } else {
                    out.push_str(value);
                }
            }
        }
    }
    Ok(out)
}

/// How many arguments a macro with these lines takes: the highest `%`
/// number in them (MGP-70).
pub fn arguments(lines: &[MacroLine]) -> usize {
    let numbers = lines.iter().flat_map(|line| parts(&line.text));
    let numbers = numbers.filter_map(|part| match part {
        Part::Argument { digits, .. } => digits.parse().ok(),
        _ => None,
    });
    numbers.max().unwrap_or(0)
}

/// A piece of a macro's line.
enum Part<'a> {
    Text(&'a str),
    /// `%%`.
    Percent,
    /// `%12`; `alone` when it is a whole word, or all of a `name:` value.
    Argument {
        digits: &'a str,
        alone: bool,
    },
}

fn parts(line: &str) -> Vec<Part<'_>> {
    let mut out = Vec::new();
    let (mut from, mut at) = (0, 0);
    // Whether `at` is in quotes or braces, and where its word began.
    let (mut quote, mut depth, mut word) = (false, 0usize, 0);
    while let Some(c) = line[at..].chars().next() {
        let next = at + c.len_utf8();
        if c != '%' {
            match c {
                '"' if depth == 0 => quote = !quote,
                '{' if !quote => depth += 1,
                '}' if !quote => depth = depth.saturating_sub(1),
                c if c.is_whitespace() => word = next,
                _ => {}
            }
            at = next;
            continue;
        }
        let rest = &line[next..];
        let digits =
            &rest[..rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len()];
        let percent = rest.starts_with('%');
        at = next + if percent { 1 } else { digits.len() };
        if !percent && digits.is_empty() {
            continue;
        }
        out.push(Part::Text(&line[from..next - 1]));
        from = at;
        if percent {
            out.push(Part::Percent);
            continue;
        }
        let before = line[word..next - 1].strip_suffix(':');
        let names =
            |name: &str| !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_');
        let starts = word == next - 1 || before.is_some_and(names);
        let ends = line[at..].chars().next().is_none_or(char::is_whitespace);
        let alone = !quote && depth == 0 && starts && ends;
        out.push(Part::Argument { digits, alone });
    }
    out.push(Part::Text(&line[from..]));
    out
}

/// `text` as one word of a command line, in braces or quotes if it needs
/// them.
fn one_word(text: &str) -> String {
    let plain = |c: char| !c.is_whitespace() && !"\"{}".contains(c);
    if !text.is_empty() && text.chars().all(plain) {
        return text.to_owned();
    }
    [format!("{{{text}}}"), format!("\"{text}\"")]
        .into_iter()
        .find(|word| crate::command_line::tokens(word).is_ok_and(|words| words == [text]))
        .unwrap_or_else(|| text.to_owned())
}

/// Why `name` can't name a stored macro, which is also its file's name
/// (DEV-2). The rules are the strictest of the three systems', so a Macros
/// folder can be copied between them.
pub fn check_name(name: &str) -> Result<()> {
    const RESERVED: &[&str] = &["con", "prn", "aux", "nul"];
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Give the macro a name".into());
    }
    if trimmed != name || name.starts_with('.') || name.ends_with('.') {
        return Err("A macro's name can't start or end with a space or a dot".into());
    }
    let bad = |c: char| c.is_control() || r#"/\:*?"<>|{}@"#.contains(c);
    if let Some(c) = name.chars().find(|&c| bad(c)) {
        return Err(format!("A macro's name can't have {c:?} in it"));
    }
    if RESERVED.contains(&name.to_ascii_lowercase().as_str()) {
        return Err(format!("Windows keeps the name {name} for itself"));
    }
    Ok(())
}

/// Splits an `@` line (UIC-236) into the macro's name and its arguments:
/// `@{My Macro} 2 "two words"`. An argument is its text, without the quotes
/// or braces around it (MGP-74). `None` when `line` isn't one.
pub fn split_run_line(line: &str) -> Option<Result<(String, Vec<String>)>> {
    let rest = line.trim().strip_prefix('@')?;
    let mut words = match crate::command_line::tokens(rest) {
        Ok(words) => words.into_iter(),
        Err(e) => return Some(Err(e.to_owned())),
    };
    let Some(name) = words.next().filter(|name| !name.is_empty()) else {
        return Some(Err("Give a macro after @, as in @{My Macro}".into()));
    };
    Some(Ok((name, words.collect())))
}

/// The line that runs the macro `name` (a stored name or a file's path).
pub fn run_line(name: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "._-/".contains(c);
    if !name.is_empty() && name.chars().all(plain) {
        format!("@{name}")
    } else {
        format!("@{{{name}}}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(m: &MacroFile) -> Vec<(usize, &str)> {
        m.lines
            .iter()
            .map(|l| (l.number, l.text.as_str()))
            .collect()
    }

    #[test]
    fn a_file_is_its_commands_without_comments_and_blank_lines() {
        let text = "#LXMacro#\r\n# Description: Two lines\r\n\r\npoly.flip\r\n#poly.triple\r\n  select.all  \r\n";
        let m = parse(text).unwrap();
        assert_eq!(texts(&m), [(4, "poly.flip"), (6, "select.all")]);
        assert_eq!(m.description, "Two lines");
        assert!(parse("\u{feff}#LXMacro#\npoly.flip").is_ok());
        assert!(parse("poly.flip\n").is_err(), "no first line");
        assert!(parse("").is_err());
        assert!(parse("#LXMacro#\n").unwrap().lines.is_empty());
    }

    #[test]
    fn a_recorded_line_reads_back_as_it_ran() {
        let lines = ["item.name {100%1 done}", "tool.attr a b [50 %]"];
        let m = parse(&write_recorded("", lines)).unwrap();
        for (kept, ran) in m.lines.iter().zip(lines) {
            assert_eq!(fill_in(&kept.text, &["no".into()]).unwrap(), ran);
        }
        // A line break in a value can't start a command of its own.
        let m = parse(&write("a\nb", ["x\npoly.flip"])).unwrap();
        assert_eq!(texts(&m), [(3, "x poly.flip")]);
        assert_eq!(m.description, "a b");
    }

    #[test]
    fn arguments_fill_in_as_plain_text() {
        let args: Vec<String> = (1..=10).map(|n| format!("v{n}")).collect();
        assert_eq!(fill_in("a %1 b%2 %10", &args).unwrap(), "a v1 bv2 v10");
        assert_eq!(fill_in("100%% %%1 5% x", &args).unwrap(), "100% %1 5% x");
        // An argument's own text isn't looked at again.
        assert_eq!(fill_in("%1", &["%2".into()]).unwrap(), "%2");
        assert_eq!(
            fill_in("%2", &["a".into()]).unwrap_err(),
            "argument %2 wasn't given"
        );
        assert!(fill_in("%0", &args).is_err());
        assert!(fill_in("%99999999999999999999999", &args).is_err());
    }

    #[test]
    fn a_new_description_keeps_the_other_comments() {
        let text = "#LXMacro#\n# Mine\n# Description: Old\npoly.flip\n";
        let new = with_description(text, "New");
        assert_eq!(new, "#LXMacro#\n# Description: New\n# Mine\npoly.flip\n");
        assert_eq!(parse(&with_description(&new, "")).unwrap().description, "");
    }

    #[test]
    fn a_quoted_argument_stays_one_value() {
        // MGP-74: whether it stands alone or in quotes.
        let (_, args) = split_run_line("@rename \"New Name\"").unwrap().unwrap();
        assert_eq!(
            fill_in("item.name %1", &args).unwrap(),
            "item.name {New Name}"
        );
        let filled = |line| fill_in(line, &args).unwrap();
        assert_eq!(filled("item.name name:%1 a"), "item.name name:{New Name} a");
        assert_eq!(filled("item.name \"%1\""), "item.name \"New Name\"");
        assert_eq!(filled("item.name {Old %1}"), "item.name {Old New Name}");
        assert_eq!(filled("a x%1y"), "a xNew Namey");
        for odd in ["", "a{b", "say \"hi\"", "{a}"] {
            let line = fill_in("%1", &[odd.into()]).unwrap();
            assert_eq!(crate::command_line::tokens(&line).unwrap(), [odd], "{line}");
        }
    }

    #[test]
    fn a_macro_takes_as_many_arguments_as_its_highest_number() {
        let takes = |text: &str| {
            let text = format!("{HEADER}\n{text}\n");
            arguments(&parse(&text).unwrap().lines)
        };
        assert_eq!(takes("a b"), 0);
        assert_eq!(takes("a %%3 5%"), 0);
        assert_eq!(takes("a %2\nb c%3 %1"), 3);
    }

    #[test]
    fn run_lines_name_a_macro_and_its_arguments() {
        let split = |l: &str| split_run_line(l).unwrap().unwrap();
        assert_eq!(split("@flip"), ("flip".into(), vec![]));
        assert_eq!(
            split("@{My Macro} 2 {two words} \"New Name\""),
            (
                "My Macro".into(),
                vec!["2".into(), "two words".into(), "New Name".into()]
            )
        );
        assert_eq!(split("@\"My Macro\" a").0, "My Macro");
        for name in ["flip", "My Macro", "C:\\m\\a b.lxm", "/Users/a/x.lxm"] {
            assert_eq!(split(&run_line(name)).0, name);
        }
        assert!(split_run_line("poly.flip").is_none());
        assert!(split_run_line("@").unwrap().is_err());
    }

    #[test]
    fn names_that_cannot_be_files_are_refused() {
        for good in ["Flip", "My Macro 2", "Tür-1"] {
            assert!(check_name(good).is_ok(), "{good}");
        }
        for bad in [
            "", " ", "a/b", "a\\b", "a:b", ".a", "a.", " a", "a{", "NUL", "a\nb",
        ] {
            assert!(check_name(bad).is_err(), "{bad:?}");
        }
    }
}
