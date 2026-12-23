//! The colours and colour names the sides are shown in on this machine
//! (Settings > Colour-blind team palette). A match and its recording keep
//! the lobby's own colours; only what is on screen is repainted.

use gc_match::battle::Party;
use gc_ui::lobby::{COLORS, team_color};

/// Paint `parties` in the colour-blind palette, or back in the lobby's own
/// colours. A side whose colour is not a lobby colour is left as it is.
pub(crate) fn repaint(parties: &mut [Party], colorblind: bool) {
    for party in parties {
        let Some(i) = (0..COLORS).find(|&i| {
            [false, true]
                .iter()
                .any(|&cb| team_color(i, cb).1 == party.color)
        }) else {
            continue;
        };
        let (word, color) = team_color(i, colorblind);
        party.color = color;
        // "Red (Mario)" in a lobby match, "red" in the sandbox.
        let old = team_color(i, !colorblind).0;
        let rest = party.name.strip_prefix(old);
        if let Some(rest) = rest.filter(|r| r.is_empty() || r.starts_with(' ')) {
            party.name = format!("{word}{rest}");
        } else if party.name == old.to_lowercase() {
            party.name = word.to_lowercase();
        }
    }
}

/// `parties` in the lobby's own colours, as a recording keeps them.
pub(crate) fn lobby_colors(parties: &[Party]) -> Vec<Party> {
    let mut own: Vec<Party> = parties
        .iter()
        .map(|p| Party {
            name: p.name.clone(),
            color: p.color,
            faction: p.faction,
        })
        .collect();
    repaint(&mut own, false);
    own
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repainting_changes_colour_and_name_and_comes_back() {
        let party = |name: &str, color| Party {
            name: name.into(),
            color,
            faction: None,
        };
        let mut p = vec![
            party("Red (Mario)", team_color(0, false).1),
            party("bone", team_color(3, false).1),
            party("Grubfolk", [1, 2, 3]),
            // A name that only begins like a colour's.
            party("Redford", team_color(0, false).1),
        ];
        repaint(&mut p, true);
        assert_eq!(
            (p[0].name.as_str(), p[0].color),
            ("Orange (Mario)", [230, 159, 0])
        );
        assert_eq!((p[1].name.as_str(), p[1].color), ("white", [245, 245, 240]));
        assert_eq!((p[2].name.as_str(), p[2].color), ("Grubfolk", [1, 2, 3]));
        assert_eq!(p[3].name, "Redford");
        // Twice over changes nothing more, and the record has the lobby's.
        repaint(&mut p, true);
        assert_eq!(p[0].name, "Orange (Mario)");
        let own = lobby_colors(&p);
        assert_eq!(
            (own[0].name.as_str(), own[0].color),
            ("Red (Mario)", [178, 38, 30])
        );
        assert_eq!(own[1].name, "bone");
    }
}
