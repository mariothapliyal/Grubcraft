//! The interface's icons: white shapes from game-icons.net, baked into one
//! sheet (`assets/ui-icons.png`, by `assets-src/ui/bake_ui.py`) and struck in
//! metal by the UI pass, in whatever colour is asked for.
//! Docs: docs/08-ui-ux.md#visual-style.

use crate::draw::{Color, DrawList, Rect};

/// The sheet's cells in order, each `Name<TAB>picture`.
pub const LIST: &str = include_str!("../../../assets-src/ui/icons.txt");
/// The smallest an icon can be drawn, in UI pixels.
pub const ICON_MIN: i32 = 9;

/// Every glyph the HUD draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Deserialize)]
pub enum Icon {
    /// Draws nothing.
    #[default]
    None,
    Move,
    Attack,
    Hold,
    Formation,
    Skill,
    Ultimate,
    /// An empty ring: a slot with nothing in it yet.
    Ring,
    Brace,
    Charge,
    Run,
    FallBack,
    /// A lit torch: the battle grid's Torches toggle.
    Torch,
    /// A tongue of flame: the battle grid's Burn order.
    Fire,
    Help,
    Sword,
    Spear,
    Bow,
    Grub,
    Marrow,
    Supply,
    Pause,
    Play,
    Hammer,
    Heart,
    Flag,
    Alarm,
    /// An open book: the Guide.
    Book,
    /// A lower-case i: tips for the selected building.
    Info,
    /// Crossed blades: a regiment in melee.
    Fight,
    /// Double chevrons: a forced march.
    Hurry,
    /// A cloud over two drops: the weather and the rivers.
    Cloud,
    /// An open-ended spanner: a worker repairing.
    Wrench,
    /// A felling axe: a worker clearing ground.
    Axe,
    /// An hourglass: a wait.
    Clock,
    /// Settings.
    Gear,
    /// Not to be had yet.
    Lock,
    Crown,
    Skull,
    /// A horn raised: the great assault.
    Horn,
    Castle,
    Wall,
    Tower,
    /// A pick in a tunnel: a mine under a wall.
    Mine,
    /// A stone coming down: bombardment.
    Boulder,
    /// A banner: a fresh host on the way.
    Host,
    /// Falling arrows: the arrow storm.
    Volley,
    /// Masons at work.
    Trowel,
    /// Townsfolk under arms.
    Pitchfork,
    /// A shield planted.
    StandFast,
    /// A tower shut: a ring of walls lost.
    RingLost,
    /// Sand running out: extra time.
    ExtraTime,
    Eye,
    Map,
    Compass,
    Coins,
    Handshake,
    Trophy,
    Star,
    Exit,
    Friends,
    Film,
    Helmet,
    Speaker,
    Mouse,
    Monitor,
    Check,
    Cross,
    Larva,
    Crystal,
    /// The Clans' Honor.
    Honor,
    /// The Concord's Tithe.
    Tithe,
    Boot,
    Target,
    Armour,
    /// The four factions' emblems.
    Ember,
    Brood,
    Choir,
    Concord,
}

impl Icon {
    /// Every icon that draws something, in the sheet's order.
    pub const ALL: [Icon; 78] = [
        Icon::Move,
        Icon::Attack,
        Icon::Hold,
        Icon::Formation,
        Icon::Skill,
        Icon::Ultimate,
        Icon::Ring,
        Icon::Brace,
        Icon::Charge,
        Icon::Run,
        Icon::FallBack,
        Icon::Torch,
        Icon::Fire,
        Icon::Help,
        Icon::Sword,
        Icon::Spear,
        Icon::Bow,
        Icon::Grub,
        Icon::Marrow,
        Icon::Supply,
        Icon::Pause,
        Icon::Play,
        Icon::Hammer,
        Icon::Heart,
        Icon::Flag,
        Icon::Alarm,
        Icon::Book,
        Icon::Info,
        Icon::Fight,
        Icon::Hurry,
        Icon::Cloud,
        Icon::Wrench,
        Icon::Axe,
        Icon::Clock,
        Icon::Gear,
        Icon::Lock,
        Icon::Crown,
        Icon::Skull,
        Icon::Horn,
        Icon::Castle,
        Icon::Wall,
        Icon::Tower,
        Icon::Mine,
        Icon::Boulder,
        Icon::Host,
        Icon::Volley,
        Icon::Trowel,
        Icon::Pitchfork,
        Icon::StandFast,
        Icon::RingLost,
        Icon::ExtraTime,
        Icon::Eye,
        Icon::Map,
        Icon::Compass,
        Icon::Coins,
        Icon::Handshake,
        Icon::Trophy,
        Icon::Star,
        Icon::Exit,
        Icon::Friends,
        Icon::Film,
        Icon::Helmet,
        Icon::Speaker,
        Icon::Mouse,
        Icon::Monitor,
        Icon::Check,
        Icon::Cross,
        Icon::Larva,
        Icon::Crystal,
        Icon::Honor,
        Icon::Tithe,
        Icon::Boot,
        Icon::Target,
        Icon::Armour,
        Icon::Ember,
        Icon::Brood,
        Icon::Choir,
        Icon::Concord,
    ];

    /// The sheet's cell that shows it; `None` for [`Icon::None`].
    pub fn cell(self) -> Option<u32> {
        (self as u32).checked_sub(1)
    }
}

/// Draw `icon` in `color`, centred in `r` and as large as it holds: one
/// quad, or none if `r` is under [`ICON_MIN`] pixels a side.
pub fn icon(draw: &mut DrawList, r: Rect, icon: Icon, color: Color) {
    let side = r.w.min(r.h);
    let Some(cell) = icon.cell().filter(|_| side >= ICON_MIN) else {
        return;
    };
    let (x, y) = (r.x + (r.w - side) / 2, r.y + (r.h - side) / 2);
    draw.icon_cell(Rect::new(x, y, side, side), cell, color);
}

/// How many quads [`icon`] draws `icon` with.
pub fn icon_quads(icon: Icon) -> usize {
    usize::from(icon.cell().is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sheet_and_the_icons_are_in_one_order() {
        let listed: Vec<&str> = (LIST.lines())
            .filter_map(|line| line.split('\t').next())
            .collect();
        let known: Vec<String> = Icon::ALL.iter().map(|i| format!("{i:?}")).collect();
        assert_eq!(listed, known);
        for (n, i) in Icon::ALL.iter().enumerate() {
            assert_eq!(i.cell(), Some(n as u32), "{i:?}");
        }
    }

    #[test]
    fn an_icon_is_one_square_quad_inside_its_rect() {
        let r = Rect::new(10, 20, 30, 40);
        let mut d = DrawList::default();
        icon(&mut d, r, Icon::Hold, [9; 4]);
        assert_eq!(d.quads.len(), icon_quads(Icon::Hold));
        assert_eq!((d.quads[0].pos, d.quads[0].size), ([10, 25], [30, 30]));
        // Too small, or no icon: nothing.
        let mut d = DrawList::default();
        icon(&mut d, Rect::new(0, 0, 8, 8), Icon::Hold, [9; 4]);
        icon(&mut d, r, Icon::None, [9; 4]);
        assert!(d.quads.is_empty());
        assert_eq!(icon_quads(Icon::None), 0);
    }
}
