//! The credits screen: every table row of `CREDITS.md`, as plain lines.

const CREDITS: &str = include_str!("../../../CREDITS.md");

/// What fits on the screen at once: letters across and lines down.
const ACROSS: usize = 104;
const DOWN: usize = 36;

/// The credits panel's text, a page at a time.
pub fn pages() -> Vec<String> {
    let lines: Vec<String> = lines().iter().flat_map(|l| wrapped(l)).collect();
    let of = lines.len().div_ceil(DOWN);
    (lines.chunks(DOWN).enumerate())
        .map(|(k, page)| {
            let next = if k + 1 < of {
                "turns the page"
            } else {
                "closes"
            };
            let head = format!("CREDITS {} of {of}   C {next}", k + 1);
            format!("{head}\n\n{}", page.join("\n"))
        })
        .collect()
}

/// `line` broken between words to fit [`ACROSS`], the rest set in.
fn wrapped(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for word in line.split(' ') {
        let row = out.last_mut().expect("never empty");
        if row.is_empty() {
            row.push_str(word);
        } else if row.len() + 1 + word.len() <= ACROSS {
            row.push(' ');
            row.push_str(word);
        } else {
            out.push(format!("  {word}"));
        }
    }
    out
}

/// "Asset, by Author (licence)" for each credited asset, grouped under the
/// file's headings.
fn lines() -> Vec<String> {
    let mut out = Vec::new();
    // Which column of the table in hand holds the licence, if any does.
    let mut licence_at = None;
    for line in CREDITS.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            if !out.is_empty() {
                out.push(String::new());
            }
            out.push(ascii(heading).to_uppercase());
            continue;
        }
        let Some(row) = line.strip_prefix('|') else {
            continue;
        };
        let cells: Vec<&str> = row.split('|').map(str::trim).collect();
        if cells.len() < 3 || cells[0].starts_with("---") {
            continue;
        }
        if matches!(cells[0], "Asset" | "Model") {
            licence_at = cells.iter().position(|&c| c == "Licence");
            continue;
        }
        let licence = licence_at.map(|at: usize| strip_link(cells[at]));
        let mut text = format!("{}, by {}", strip_link(cells[0]), strip_link(cells[1]));
        if let Some(l) = licence {
            text += &format!(" ({l})");
        }
        out.push(ascii(&text));
    }
    out
}

/// "[text](url)" becomes "text".
fn strip_link(s: &str) -> String {
    match (s.find('['), s.find("](")) {
        (Some(a), Some(b)) if a < b => s[a + 1..b].to_string(),
        _ => s.to_string(),
    }
}

/// The overlay font is ASCII only.
fn ascii(s: &str) -> String {
    s.replace('\u{a9}', "(c)")
        .chars()
        .map(|c| match c {
            '\u{2013}' | '\u{2014}' => '-',
            '\u{2018}' | '\u{2019}' => '\'',
            c if c.is_ascii() => c,
            _ => '?',
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_page_fits_the_screen() {
        let pages = super::pages();
        assert!(pages.len() > 1);
        for page in &pages {
            // One letter is left for the panel behind the text.
            let letters = page.chars().filter(|c| !c.is_whitespace()).count();
            assert!(letters < gc_render::MAX_OVERLAY_CHARS, "{letters}");
            assert!(page.lines().all(|l| l.len() <= super::ACROSS), "{page}");
        }
        // All of every line is on them, whatever page and row it breaks at.
        let whole = |s: &str| s.split_whitespace().collect::<String>();
        let shown: String = (pages.iter())
            .map(|p| whole(p.split_once("\n\n").expect("a head").1))
            .collect();
        assert_eq!(shown, whole(&super::lines().join("\n")));
    }

    #[test]
    fn credits_name_every_cc_by_author() {
        let lines = super::lines();
        for author in [
            "null-painter-error",
            "PantherOne",
            "spookymodem",
            "Quaternius",
            "CDmir",
            "BodyParts3D, (c) The Database Center for Life Science (CC-BY 4.0)",
            "Delapouite",
            "InspectorJ",
            "Michel Baradari",
            "will_leamon",
        ] {
            assert!(
                lines.iter().any(|l| l.contains(author)),
                "{author} missing from {lines:#?}"
            );
        }
        assert!(lines.iter().all(|l| l.is_ascii()));
        assert!(lines.iter().any(|l| l.contains("(CC-BY 4.0)")));
    }
}
