//! The Rich Text editor's formatting buttons as plain text edits on
//! TypeOp's Markdown subset (typeop_document.rs): Bold, Italic, a
//! material and a heading level for the selection or the line under the
//! cursor. Positions are in characters (not bytes), as text fields count
//! them. Each edit gives back the new text and the selection to show.
//!
//! The TypeOp kit's editor was a formatted (WYSIWYG) view over TypeOp
//! JSON; Operandi's editor edits the Markdown source with these buttons
//! instead (provisional, 2026-11-29).
use std::ops::Range;

/// What a formatting button wraps the selection in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wrap {
    Bold,
    Italic,
    /// `{mat:Name}..{/mat}`.
    Material(String),
}
impl Wrap {
    fn marks(&self) -> (String, String) {
        match self {
            Self::Bold => ("**".into(), "**".into()),
            Self::Italic => ("*".into(), "*".into()),
            Self::Material(name) => (format!("{{mat:{}}}", name.trim()), "{/mat}".into()),
        }
    }
}

fn byte_at(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map_or(text.len(), |(b, _)| b)
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

/// Is the document TypeOp JSON rather than Markdown? (The op reads it as
/// JSON when it starts with `{`.)
pub fn is_json(text: &str) -> bool {
    text.trim_start().starts_with('{')
}

/// Wraps `selection` in `wrap`'s marks, or takes them off when the
/// selection already sits between them (inside or just outside it).
/// With nothing selected the marks go in at the cursor, which ends up
/// between them.
pub fn toggle_wrap(text: &str, selection: Range<usize>, wrap: &Wrap) -> (String, Range<usize>) {
    let (open, close) = wrap.marks();
    let (start, end) = (
        selection.start.min(selection.end),
        selection.start.max(selection.end),
    );
    let (bs, be) = (byte_at(text, start), byte_at(text, end));
    let inner = &text[bs..be];
    let no = chars(&open);
    // The marks just outside the selection: take them off. A material's
    // opening mark is matched by its prefix, so another name counts too.
    let before = &text[..bs];
    let after = &text[be..];
    let open_before = match wrap {
        Wrap::Material(_) => before
            .rfind("{mat:")
            .filter(|&i| before[i..].ends_with('}') && !before[i..].contains('\n')),
        _ => before.ends_with(&open).then(|| bs - open.len()),
    };
    // `*` inside `**` isn't an Italic mark: only take a lone one off.
    let lone = |s: &str, at_end: bool| match wrap {
        Wrap::Italic => {
            if at_end {
                !s.ends_with("**") || s.ends_with("***")
            } else {
                !s.starts_with("**") || s.starts_with("***")
            }
        }
        _ => true,
    };
    if let Some(ob) = open_before
        && after.starts_with(&close)
        && lone(before, true)
        && lone(after, false)
    {
        let removed = chars(&text[ob..bs]);
        let out = format!("{}{}{}", &text[..ob], inner, &after[close.len()..]);
        return (out, start - removed..end - removed);
    }
    // The marks just inside the selection: take them off too.
    if inner.len() >= open.len() + close.len()
        && inner.ends_with(&close)
        && match wrap {
            Wrap::Material(_) => inner.starts_with("{mat:") && inner.contains('}'),
            _ => inner.starts_with(&open),
        }
    {
        let ob = match wrap {
            Wrap::Material(_) => inner.find('}').map_or(0, |i| i + 1),
            _ => open.len(),
        };
        let core = &inner[ob..inner.len() - close.len()];
        let out = format!("{}{}{}", before, core, after);
        return (out, start..start + chars(core));
    }
    let out = format!("{before}{open}{inner}{close}{after}");
    (out, start + no..end + no)
}

/// The heading level (1 to 3) of the line holding character `cursor`, 0
/// for body text.
pub fn heading_level(text: &str, cursor: usize) -> usize {
    let b = byte_at(text, cursor);
    let line_start = text[..b].rfind('\n').map_or(0, |i| i + 1);
    let line = &text[line_start..];
    let hashes = line.chars().take_while(|&c| c == '#').count();
    if (1..=3).contains(&hashes) && line[hashes..].starts_with(' ') {
        hashes
    } else {
        0
    }
}

/// Makes the line holding character `cursor` a heading of `level` (1 to
/// 3), or body text for 0. The cursor keeps its place in the line's text.
pub fn set_heading(text: &str, cursor: usize, level: usize) -> (String, usize) {
    let b = byte_at(text, cursor);
    let line_start = text[..b].rfind('\n').map_or(0, |i| i + 1);
    let old = heading_level(text, cursor);
    let old_len = if old > 0 { old + 1 } else { 0 };
    let level = level.min(3);
    let prefix = if level > 0 {
        format!("{} ", "#".repeat(level))
    } else {
        String::new()
    };
    let out = format!(
        "{}{}{}",
        &text[..line_start],
        prefix,
        &text[line_start + old_len..]
    );
    let line_char = chars(&text[..line_start]);
    let in_line = cursor.saturating_sub(line_char + old_len);
    (out, line_char + chars(&prefix) + in_line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bold_wraps_the_selection_and_a_second_press_takes_it_off() {
        let (t, sel) = toggle_wrap("make me bold", 5..7, &Wrap::Bold);
        assert_eq!(t, "make **me** bold");
        assert_eq!(sel, 7..9);
        let (t, sel) = toggle_wrap(&t, sel, &Wrap::Bold);
        assert_eq!(t, "make me bold");
        assert_eq!(sel, 5..7);
        // Selected with its marks: off too.
        let (t, sel) = toggle_wrap("a **b** c", 2..7, &Wrap::Bold);
        assert_eq!((t.as_str(), sel), ("a b c", 2..3));
    }

    #[test]
    fn italic_leaves_bold_marks_alone_and_counts_characters() {
        let (t, sel) = toggle_wrap("ä **ö** ü", 4..5, &Wrap::Italic);
        assert_eq!(t, "ä ***ö*** ü");
        assert_eq!(sel, 5..6);
        let (t, _) = toggle_wrap(&t, sel, &Wrap::Italic);
        assert_eq!(t, "ä **ö** ü");
        // An empty selection puts the marks at the cursor, cursor inside.
        let (t, sel) = toggle_wrap("ab", 1..1, &Wrap::Italic);
        assert_eq!((t.as_str(), sel), ("a**b", 2..2));
    }

    #[test]
    fn a_material_wraps_and_replacing_one_takes_the_old_off() {
        let m = Wrap::Material("Red".into());
        let (t, sel) = toggle_wrap("one two", 4..7, &m);
        assert_eq!(t, "one {mat:Red}two{/mat}");
        assert_eq!(sel, 13..16);
        let (t, sel) = toggle_wrap(&t, sel, &Wrap::Material("Blue".into()));
        assert_eq!((t.as_str(), sel), ("one two", 4..7));
    }

    #[test]
    fn headings_set_change_and_clear_the_cursor_line() {
        let text = "Title\nbody";
        assert_eq!(heading_level(text, 2), 0);
        let (t, c) = set_heading(text, 2, 1);
        assert_eq!((t.as_str(), c), ("# Title\nbody", 4));
        assert_eq!(heading_level(&t, c), 1);
        let (t, c) = set_heading(&t, c, 3);
        assert_eq!((t.as_str(), c), ("### Title\nbody", 6));
        let (t, c) = set_heading(&t, c, 0);
        assert_eq!((t.as_str(), c), ("Title\nbody", 2));
        let (t, _) = set_heading("a\nline two", 4, 2);
        assert_eq!(t, "a\n## line two");
        assert!(is_json(" {\"version\":1}") && !is_json("# x"));
    }
}
