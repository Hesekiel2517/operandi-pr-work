//! TypeOp layout: a document to placed glyphs. Shapes each run with
//! rustybuzz (kerning, and ligatures when on), wraps at the frame width,
//! aligns (left, centre, right, justified), stacks lines and paragraphs,
//! and flows lines into further frames.
//!
//! Ported from the TypeOp kit (`layout.py`, `shaping.py`). The rules kept:
//! - Kerning acts within a run only; a ligature is one character (one
//!   character index) for maps and selections.
//! - Leading comes before a line, from that line's largest size.
//! - Without a frame, right and centre align against the paragraph's
//!   widest line, so the text starts at the origin.
//! - A paragraph with a transform stands outside the flow: its first
//!   baseline is at y 0, x 0 is its left edge, centre or right end as it
//!   is aligned, and it doesn't move the flow on.
//! - With hyphenation on, a word that doesn't fit breaks at the last
//!   hyphenation point whose head and a hyphen still fit (also on an
//!   empty line, so a long word doesn't overflow the frame); the rest
//!   carries on in the next line as the same word (`_try_hyphen`).
use crate::Result;
use crate::typeop_document::{Align, Document, Run};
use crate::typeop_fonts::{FontFace, face};
use std::sync::Arc;

/// One glyph in its place, in the label's plane (metres).
#[derive(Clone, Debug)]
pub struct Placed {
    pub glyph: u16,
    pub face: Arc<FontFace>,
    /// Origin on the baseline.
    pub x: f64,
    pub y: f64,
    /// Font units to metres.
    pub scale: f64,
    /// The text it stands for (several letters for a ligature).
    pub text: String,
    pub material: String,
    pub char_index: u32,
    pub word_index: u32,
    pub line_index: u32,
    /// Its paragraph, by position in the document.
    pub para: u32,
    /// Its run's size (capital height), metres.
    pub size: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub chars: u32,
    pub words: u32,
    pub lines: u32,
}

#[derive(Clone)]
struct Cluster {
    text: String,
    run: usize,
    face: Arc<FontFace>,
    glyph: u16,
    scale: f64,
    advance: f64,
    dx: f64,
    dy: f64,
    /// Another glyph of the same character (a mark, a split letter).
    same_char: bool,
}

/// The run's text shaped as glyphs, advances in metres.
fn shape(text: &str, run: &Run, run_id: usize, ligatures: bool) -> Result<Vec<Cluster>> {
    let font = face(&run.font)?;
    let shaper = font.shaper();
    let mut buf = rustybuzz::UnicodeBuffer::new();
    buf.push_str(text);
    buf.set_direction(rustybuzz::Direction::LeftToRight);
    let tag = |t: &[u8; 4]| rustybuzz::ttf_parser::Tag::from_bytes(t);
    let features = [
        rustybuzz::Feature::new(tag(b"kern"), 1, ..),
        rustybuzz::Feature::new(tag(b"liga"), u32::from(ligatures), ..),
        rustybuzz::Feature::new(tag(b"clig"), u32::from(ligatures), ..),
    ];
    let out = rustybuzz::shape(&shaper, &features, buf);
    let scale = run.size / font.cap_height;
    let infos = out.glyph_infos();
    let positions = out.glyph_positions();
    let mut clusters = Vec::with_capacity(infos.len());
    for (i, (info, pos)) in infos.iter().zip(positions).enumerate() {
        let start = info.cluster as usize;
        let same_char = i > 0 && infos[i - 1].cluster == info.cluster;
        let end = infos[i + 1..]
            .iter()
            .map(|n| n.cluster as usize)
            .find(|&c| c > start)
            .unwrap_or(text.len());
        clusters.push(Cluster {
            text: if same_char {
                String::new()
            } else {
                text[start..end].to_owned()
            },
            run: run_id,
            face: font.clone(),
            glyph: info.glyph_id as u16,
            scale,
            advance: f64::from(pos.x_advance) * scale + run.tracking * run.size,
            dx: f64::from(pos.x_offset) * scale,
            dy: f64::from(pos.y_offset) * scale,
            same_char,
        });
    }
    Ok(clusters)
}

fn width(c: &[Cluster]) -> f64 {
    c.iter().map(|c| c.advance).sum()
}

/// A word on a line: its glyphs and the space before it.
struct Item {
    clusters: Vec<Cluster>,
    space: Option<Cluster>,
    /// The rest of a hyphenated word: no new word starts here.
    cont: bool,
}

/// Words of a paragraph: runs split at spaces, each run piece shaped on
/// its own (kerning stays inside a run). A gap of several spaces is one
/// gap, sized by its first space.
fn words(runs: &[Run], ligatures: bool) -> Result<Vec<Item>> {
    let mut items: Vec<Item> = Vec::new();
    let mut current: Vec<Cluster> = Vec::new();
    let mut pending_space: Option<Cluster> = None;
    let mut gap = false;
    for (ri, run) in runs.iter().enumerate() {
        let mut piece = String::new();
        let flush = |piece: &mut String, current: &mut Vec<Cluster>| -> Result<()> {
            if !piece.is_empty() {
                current.extend(shape(piece, run, ri, ligatures)?);
                piece.clear();
            }
            Ok(())
        };
        for ch in run.text.chars() {
            if ch == ' ' || ch == '\t' || ch == '\n' {
                flush(&mut piece, &mut current)?;
                if !current.is_empty() {
                    items.push(Item {
                        clusters: std::mem::take(&mut current),
                        space: pending_space.take(),
                        cont: false,
                    });
                }
                if !gap {
                    pending_space = shape(" ", run, ri, false)?.into_iter().next();
                    gap = true;
                }
            } else {
                gap = false;
                piece.push(ch);
            }
        }
        flush(&mut piece, &mut current)?;
    }
    if !current.is_empty() {
        items.push(Item {
            clusters: current,
            space: pending_space.take(),
            cont: false,
        });
    }
    // The first word of a paragraph has no space before it.
    if let Some(first) = items.first_mut() {
        first.space = None;
    }
    Ok(items)
}

/// Greedy wrap at `frame` (0 = none). A word wider than the frame on an
/// empty line overflows, unless `hyphens` can break it.
fn wrap(items: Vec<Item>, frame: f64, hyphens: Option<&Hyphens>) -> Vec<Vec<Item>> {
    let mut lines: Vec<Vec<Item>> = Vec::new();
    let mut line: Vec<Item> = Vec::new();
    let mut w = 0.;
    let mut queue: std::collections::VecDeque<Item> = items.into();
    while let Some(item) = queue.pop_front() {
        let sp = if line.is_empty() {
            0.
        } else {
            item.space.as_ref().map_or(0., |s| s.advance)
        };
        let iw = width(&item.clusters);
        if frame <= 0. || w + sp + iw <= frame {
            w += sp + iw;
            line.push(item);
            continue;
        }
        if let Some(h) = hyphens
            && let Some((head, tail)) = h.split(&item.clusters, frame - w - sp)
        {
            line.push(Item {
                clusters: head,
                space: item.space,
                cont: item.cont,
            });
            lines.push(std::mem::take(&mut line));
            w = 0.;
            queue.push_front(Item {
                clusters: tail,
                space: None,
                cont: true,
            });
            continue;
        }
        if line.is_empty() {
            // Unbreakable on an empty line: it overflows.
            w = iw;
            line.push(item);
            continue;
        }
        lines.push(std::mem::take(&mut line));
        w = 0.;
        queue.push_front(item);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Hyphenation for one paragraph: the patterns and how to make a hyphen
/// in a cluster's run.
struct Hyphens<'a> {
    hyphenator: &'a crate::typeop_hyphen::Hyphenator,
    dash: &'a dyn Fn(usize) -> Option<Cluster>,
}

impl Hyphens<'_> {
    /// `word` split at its last hyphenation point whose head plus a hyphen
    /// fits in `room`: (head with the hyphen, tail). Breaks fall between
    /// clusters only, so a ligature never splits.
    fn split(&self, word: &[Cluster], room: f64) -> Option<(Vec<Cluster>, Vec<Cluster>)> {
        if word.len() < 4 {
            return None;
        }
        let text: String = word.iter().map(|c| c.text.as_str()).collect();
        // The cluster that starts after each letter count.
        let mut cluster_at = std::collections::HashMap::new();
        let mut letters = 0;
        for (i, c) in word.iter().enumerate() {
            cluster_at.insert(letters, i);
            letters += c.text.chars().count();
        }
        for k in self.hyphenator.positions(&text).into_iter().rev() {
            let Some(&i) = cluster_at.get(&k) else {
                continue;
            };
            if i < 2 || word.len() - i < 2 {
                continue;
            }
            let head = &word[..i];
            // After a hyphen that is in the word, no second one.
            let ends_with_dash = head.last().is_some_and(|c| c.text == "-");
            let dash = if ends_with_dash {
                None
            } else {
                Some((self.dash)(head[head.len() - 1].run)?)
            };
            let head_w = width(head) + dash.as_ref().map_or(0., |d| d.advance);
            if head_w <= room {
                let mut out = head.to_vec();
                out.extend(dash);
                return Some((out, word[i..].to_vec()));
            }
        }
        None
    }
}

/// A line as one cluster list (spaces between words) and its word starts.
fn line_clusters(line: &[Item]) -> (Vec<Cluster>, Vec<usize>, usize) {
    let mut out = Vec::new();
    let mut starts = Vec::new();
    let mut gaps = 0;
    for (k, item) in line.iter().enumerate() {
        if k > 0
            && let Some(s) = &item.space
        {
            out.push(s.clone());
            gaps += 1;
        }
        if !item.cont {
            starts.push(out.len());
        }
        out.extend(item.clusters.iter().cloned());
    }
    (out, starts, gaps)
}

/// The document's glyphs in place.
pub fn layout(doc: &Document) -> Result<(Vec<Placed>, Stats)> {
    let mut placed = Vec::new();
    let mut y = 0.;
    let mut first_line = true;
    let (mut char_index, mut word_index, mut line_index) = (0u32, 0u32, 0u32);
    for (pi, para) in doc.paragraphs.iter().enumerate() {
        let max_size = para.runs.iter().map(|r| r.size).fold(f64::NAN, f64::max);
        let max_size = if max_size.is_nan() {
            doc.default_size
        } else {
            max_size
        };
        let items = words(&para.runs, doc.ligatures)?;
        let transformed = para.transform.is_some();
        if items.is_empty() {
            if transformed {
                continue; // an empty label: nothing, no advance
            }
            if !first_line {
                y -= para.line_spacing * max_size;
            }
            first_line = false;
            continue;
        }
        let saved = (y, first_line);
        if transformed {
            y = 0.;
            first_line = true;
        }
        let dash = |run: usize| {
            shape("-", &para.runs[run], run, false)
                .ok()
                .and_then(|c| c.into_iter().next())
        };
        let hyphenator = match (&doc.hyphenate, doc.frame_width > 0.) {
            (Some(lang), true) => Some(crate::typeop_hyphen::hyphenator(lang)?),
            _ => None,
        };
        let hyphens = hyphenator.as_deref().map(|hyphenator| Hyphens {
            hyphenator,
            dash: &dash,
        });
        let lines = wrap(items, doc.frame_width, hyphens.as_ref());
        let built: Vec<_> = lines.iter().map(|l| line_clusters(l)).collect();
        let para_width = if !transformed && doc.frame_width <= 0. {
            built.iter().map(|(c, _, _)| width(c)).fold(0., f64::max)
        } else {
            0.
        };
        let count = built.len();
        for (li, (clusters, starts, gaps)) in built.into_iter().enumerate() {
            let line_width = width(&clusters);
            let line_size = clusters
                .iter()
                .map(|c| para.runs[c.run].size)
                .fold(0., f64::max);
            if !first_line {
                y -= para.line_spacing * line_size;
            }
            first_line = false;
            let frame = doc.frame_width;
            let justify = para.align == Align::Justify && frame > 0. && gaps > 0 && li + 1 < count;
            let gap_bonus = if justify {
                (frame - line_width) / gaps as f64
            } else {
                0.
            };
            let mut x = match (transformed, para.align) {
                (true, Align::Center) => -line_width / 2.,
                (true, Align::Right) => -line_width,
                (false, Align::Center) if frame <= 0. => (para_width - line_width) / 2.,
                (false, Align::Center) => (frame - line_width) / 2.,
                (false, Align::Right) if frame <= 0. => para_width - line_width,
                (false, Align::Right) => frame - line_width,
                _ => 0.,
            };
            let mut next_start = starts.iter().peekable();
            for (k, c) in clusters.iter().enumerate() {
                if next_start.peek() == Some(&&k) {
                    next_start.next();
                    word_index += 1;
                }
                let is_space = c.text == " ";
                if !is_space {
                    if !c.same_char || placed.is_empty() {
                        char_index += 1;
                    }
                    let run = &para.runs[c.run];
                    placed.push(Placed {
                        glyph: c.glyph,
                        face: c.face.clone(),
                        x: x + c.dx,
                        y: y + c.dy + run.baseline_shift * run.size,
                        scale: c.scale,
                        text: c.text.clone(),
                        material: run.material.clone(),
                        char_index: char_index - 1,
                        word_index: word_index - 1,
                        line_index,
                        para: pi as u32,
                        size: run.size,
                    });
                }
                x += c.advance;
                if is_space {
                    x += gap_bonus;
                }
            }
            line_index += 1;
        }
        y -= para.space_after * max_size;
        if transformed {
            (y, first_line) = saved;
        }
    }
    flow_frames(doc, &mut placed);
    Ok((
        placed,
        Stats {
            chars: char_index,
            words: word_index,
            lines: line_index,
        },
    ))
}

/// Lines whose baseline falls below the frame height go to the next
/// frame: moved by the frame advance and up to the top again.
fn flow_frames(doc: &Document, placed: &mut [Placed]) {
    let h = doc.frame_height;
    if h <= 0. {
        return;
    }
    let (ax, ay) = doc.frame_advance;
    let mut line_y = std::collections::HashMap::new();
    for p in placed.iter() {
        if doc.paragraphs[p.para as usize].transform.is_none() {
            line_y.entry(p.line_index).or_insert(p.y);
        }
    }
    for p in placed.iter_mut() {
        if doc.paragraphs[p.para as usize].transform.is_some() {
            continue;
        }
        let y = line_y[&p.line_index];
        let frame = if y < 0. { (-y / h).floor() } else { 0. };
        if frame > 0. {
            p.x += frame * ax;
            p.y += frame * h + frame * ay;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typeop_document::{StyleMap, load_json, parse_markdown};
    use crate::typeop_fonts::*;

    fn fonts() -> StyleMap {
        StyleMap {
            regular: DEFAULT_REGULAR.into(),
            bold: DEFAULT_BOLD.into(),
            italic: DEFAULT_ITALIC.into(),
            bold_italic: DEFAULT_BOLD_ITALIC.into(),
        }
    }
    fn md(text: &str) -> Document {
        parse_markdown(text, &fonts(), 1., 1.6, "Default")
    }

    #[test]
    fn indices_count_letters_words_and_lines() {
        let (p, stats) = layout(&md("Ab cd\n\nef")).unwrap();
        assert_eq!(
            stats,
            Stats {
                chars: 6,
                words: 3,
                lines: 2
            }
        );
        let idx: Vec<_> = p
            .iter()
            .map(|g| (g.char_index, g.word_index, g.line_index))
            .collect();
        assert_eq!(
            idx,
            [
                (0, 0, 0),
                (1, 0, 0),
                (2, 1, 0),
                (3, 1, 0),
                (4, 2, 1),
                (5, 2, 1)
            ]
        );
        assert_eq!(p[0].x, 0.);
        assert!(p[2].x > p[1].x);
        // Second paragraph: one leading below the first.
        assert!((p[4].y - -(0.6 + 1.6)).abs() < 1e-9, "{}", p[4].y);
    }

    #[test]
    fn kerning_and_ligatures_come_from_the_font() {
        let (av, _) = layout(&md("AV")).unwrap();
        let (a, _) = layout(&md("A")).unwrap();
        let adv_a = av[1].x - av[0].x;
        let plain = a[0]
            .face
            .shaper()
            .glyph_hor_advance(rustybuzz::ttf_parser::GlyphId(a[0].glyph))
            .unwrap();
        assert!(adv_a < f64::from(plain) * a[0].scale, "AV is kerned");
        let mut doc = md("fi");
        doc.ligatures = true;
        let (lig, s) = layout(&doc).unwrap();
        doc.ligatures = false;
        let (plain, _) = layout(&doc).unwrap();
        assert_eq!(plain.len(), 2);
        if lig.len() == 1 {
            assert_eq!(s.chars, 1);
            assert_eq!(lig[0].text, "fi");
        }
    }

    #[test]
    fn wrapping_alignment_and_justify() {
        let mut doc = md("aaa bbb ccc ddd");
        doc.frame_width = 7.;
        let (p, s) = layout(&doc).unwrap();
        assert!(s.lines >= 2);
        let right_edge = |p: &[Placed], line| {
            p.iter()
                .filter(|g| g.line_index == line)
                .map(|g| g.x)
                .fold(f64::MIN, f64::max)
        };
        let left = right_edge(&p, 0);
        for a in [Align::Right, Align::Justify] {
            let mut d = doc.clone();
            d.paragraphs[0].align = a;
            let (q, _) = layout(&d).unwrap();
            assert!(right_edge(&q, 0) > left, "{a:?} moves the line's end right");
        }
        // Without a frame, right alignment ends at the widest line, starting at 0.
        let mut d = md("a\n\nbbbb");
        for para in &mut d.paragraphs {
            para.align = Align::Right;
        }
        let (q, _) = layout(&d).unwrap();
        assert!(q.iter().all(|g| g.x >= -1e-9));
    }

    #[test]
    fn transformed_blocks_stand_outside_the_flow() {
        let doc = load_json(
            r#"{"version":1,"blocks":[
              {"type":"paragraph","runs":[{"text":"A"}]},
              {"type":"paragraph","align":"center","transform":[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],"runs":[{"text":"LABEL"}]},
              {"type":"paragraph","runs":[{"text":"B"}]}]}"#,
            1.,
            DEFAULT_REGULAR,
        )
        .unwrap();
        let (p, _) = layout(&doc).unwrap();
        let label: Vec<_> = p.iter().filter(|g| g.para == 1).collect();
        assert_eq!(label[0].y, 0.);
        assert!(label[0].x < 0., "centred about x 0");
        let b = p.iter().find(|g| g.para == 2).unwrap();
        let (plain, _) = layout(&md("A\n\nB")).unwrap();
        assert!(
            (b.y - plain[1].y).abs() < 1e-9,
            "B sits as if the label weren't there"
        );
    }

    #[test]
    fn frames_flow_lines_to_the_next_frame() {
        let mut doc = md("a\n\nb\n\nc");
        doc.frame_height = 3.;
        doc.frame_advance = (10., 0.);
        let (p, _) = layout(&doc).unwrap();
        assert!(p[2].x >= 10., "the third line moved to frame two");
    }
}
