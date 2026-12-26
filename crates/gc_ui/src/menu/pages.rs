//! The first screen, the recorded matches, and the pages to learn from.

use crate::draw::{LINE_H, Rect, fit, text_width, wrap};
use crate::lobby::{Faction, Network};
use crate::menu::{
    Menu, MenuAction, ReplayEntry, ReplayShelf, Screen, Stack, SurrenderItem, UpdateNote, centered,
    saves,
};
use crate::skin::{Fade, PLAIN, Part};
use crate::ui::{ButtonStyle, Ui, theme};

/// The height of the main menu's update line.
const UPDATE_STRIP_H: i32 = 44;

/// The main menu's update line, on a strip under its panel (`main`):
/// what the updater says, with Update, Restart now or Try again beside it.
/// The action of a clicked button. With an `unfinished` match, it says what
/// updating may cost.
fn update_strip(
    ui: &mut Ui,
    main: Rect,
    note: &UpdateNote,
    unfinished: bool,
) -> Option<MenuAction> {
    let warned;
    let (text, ink, button) = match note {
        UpdateNote::Available(text) if unfinished => {
            warned = format!("{text}. Finish your match before you update.");
            (
                warned.as_str(),
                theme::INK,
                Some(("Update", MenuAction::Update)),
            )
        }
        UpdateNote::Available(text) => (
            text.as_str(),
            theme::INK,
            Some(("Update", MenuAction::Update)),
        ),
        UpdateNote::Broken(text) => (
            text.as_str(),
            theme::BAD_INK,
            Some(("Fetch them", MenuAction::Update)),
        ),
        UpdateNote::Busy(text) => (text.as_str(), theme::INK_MUTED, None),
        UpdateNote::Ready(text) => (
            text.as_str(),
            theme::GOOD_INK,
            Some(("Restart now", MenuAction::RestartForUpdate)),
        ),
        UpdateNote::Failed(text) => (
            text.as_str(),
            theme::BAD_INK,
            Some(("Try again", MenuAction::Update)),
        ),
    };
    let w = ui.screen.0;
    let strip_w = (main.w + 240).min(w - 24);
    let strip = Rect::new(
        main.x.min(w - strip_w - 12),
        main.y + main.h + 12,
        strip_w,
        UPDATE_STRIP_H,
    );
    ui.panel(strip);
    let button_w = button.as_ref().map(|(label, _)| text_width(label, 1) + 32);
    let room = strip.w - 24 - button_w.map_or(0, |b| b + 12);
    let line = fit(text, 1, room.max(64));
    ui.label(strip.x + 12, strip.y + 15, 1, ink, &line);
    let ((label, action), button_w) = button.zip(button_w)?;
    let r = Rect::new(strip.x + strip.w - 8 - button_w, strip.y + 7, button_w, 30);
    ui.button(r, label, ButtonStyle::Normal, true)
        .then_some(action)
}

/// The left edge of the main menu's column.
const LEFT: i32 = 64;

impl<N: Network> Menu<N> {
    pub(super) fn main_screen(&mut self, ui: &mut Ui, escape: bool) -> MenuAction {
        let (w, h) = ui.screen;
        let surrender = self.in_match && self.surrender != SurrenderItem::Hidden;
        let count = 9
            + i32::from(self.in_match)
            + i32::from(surrender)
            + i32::from(self.saves.next().is_some())
            + i32::from(self.saves.more());
        // The update line goes under the panel, between matches. The panel
        // makes room for it only in a window too short to fit it below, so
        // the buttons don't move when the line appears in most windows.
        let show_update = self.update.is_some() && !self.in_match;
        // Short windows lose the line under the name, then room.
        let tall = h >= 560;
        let mark_w = if tall { 440.min(w - 48) } else { 300 };
        let mark = Rect::new(
            LEFT - 26,
            if tall { 34 } else { 8 },
            mark_w,
            mark_w * 130 / 640,
        );
        let head = mark.bottom() + if tall { 52 } else { 6 };
        let below = 36 + i32::from(show_update) * (UPDATE_STRIP_H + 12);
        let step = ((h - below - head) / count).clamp(26, 50);
        let panel = Rect::new(LEFT, head, 380.min(w - 2 * LEFT), count * step);
        let (button_h, gap) = (step - step / 8, step / 8);
        // The scene stays clear at the right; the column stands in shade.
        let shade = Rect::new(0, 0, (w * 3 / 5).max(620), h);
        ui.draw.fade(shade, Fade::Right, [5, 5, 7, 235]);
        ui.draw
            .fade(Rect::new(0, h - 140, w, 140), Fade::Up, [5, 5, 7, 200]);
        ui.draw.inner(Rect::new(0, 0, w, h), 220, [0, 0, 0, 120]);
        ui.draw.sprite(mark, Part::Wordmark, PLAIN);
        if tall {
            ui.label(
                LEFT + 2,
                mark.bottom() + 6,
                1,
                if self.no_matches.is_some() {
                    theme::BAD_INK
                } else {
                    theme::INK_MUTED
                },
                (self.no_matches.or(self.playing_on.as_deref()))
                    .unwrap_or("Command regiments across the body of a fallen Titan"),
            );
            let line = Rect::new(LEFT, mark.bottom() + 32, 360, 1);
            ui.draw.fade(line, Fade::Right, theme::BRONZE);
        }
        let mut stack = Stack {
            x: panel.x,
            y: panel.y,
            w: panel.w,
            gap,
        };
        let mut action = MenuAction::None;
        let playable = self.no_matches.is_none();
        if self.in_match && ui.menu_item(stack.next(button_h), "Resume", ButtonStyle::Primary, true)
        {
            action = MenuAction::Resume;
        }
        // The match that was left comes first: the way back in.
        if let Some(saved) = self.saves.next() {
            let style = if self.in_match {
                ButtonStyle::Normal
            } else {
                ButtonStyle::Primary
            };
            let r = stack.next(button_h);
            let label = fit(&format!("Continue ({})", saved.label), 2, r.w - 16);
            // One played with friends asks first whether they are coming.
            let (path, alone) = (saved.path.clone(), saved.friends.is_empty());
            if ui.menu_item(r, &label, style, playable) {
                if alone {
                    let online = false;
                    action = MenuAction::Continue { path, online };
                } else {
                    self.saves.page = 0;
                    self.go(ui, Screen::Saves);
                }
            }
        }
        if self.saves.more() {
            let r = stack.next(button_h);
            if ui.menu_item(r, "Saved matches", ButtonStyle::Normal, playable) {
                self.saves.page = 0;
                self.go(ui, Screen::Saves);
            }
        }
        let primary = if self.in_match || self.saves.next().is_some() {
            ButtonStyle::Normal
        } else {
            ButtonStyle::Primary
        };
        if ui.menu_item(stack.next(button_h), "Skirmish", primary, playable) {
            self.go(ui, Screen::Skirmish);
        }
        if ui.menu_item(
            stack.next(button_h),
            "Play with friends",
            ButtonStyle::Normal,
            playable,
        ) {
            self.go(ui, Screen::Play);
        }
        let sandbox = if self.in_match {
            "New sandbox"
        } else {
            "Sandbox"
        };
        if ui.menu_item(stack.next(button_h), sandbox, ButtonStyle::Normal, playable) {
            action = MenuAction::StartSandbox;
        }
        if surrender {
            action = self.surrender_item(ui, stack.next(button_h), action);
        }
        if ui.menu_item(
            stack.next(button_h),
            "Replays",
            ButtonStyle::Normal,
            playable,
        ) {
            self.go(ui, Screen::Replays);
            action = MenuAction::ListReplays;
        }
        if ui.menu_item(stack.next(button_h), "Learn", ButtonStyle::Normal, playable) {
            self.go(ui, Screen::Learn);
        }
        if ui.menu_item(stack.next(button_h), "Guide", ButtonStyle::Normal, true) {
            action = MenuAction::OpenGuide;
        }
        if ui.menu_item(
            stack.next(button_h),
            "Unit viewer",
            ButtonStyle::Normal,
            playable,
        ) {
            action = MenuAction::OpenViewer;
        }
        if ui.menu_item(stack.next(button_h), "Settings", ButtonStyle::Normal, true) {
            self.go(ui, Screen::Settings);
        }
        let quit = if cfg!(target_os = "macos") {
            "Quit"
        } else {
            "Exit"
        };
        if ui.menu_item(stack.next(button_h), quit, ButtonStyle::Normal, true) {
            action = MenuAction::Quit;
        }
        // (A match that can't be gone on with is no reason to wait.)
        let goes_on = self.saves.next().is_some() && self.no_matches.is_none();
        if show_update
            && let Some(note) = &self.update
            && let Some(asked) = update_strip(ui, panel, note, goes_on)
        {
            action = asked;
        }
        let version = format!("Grubcraft {}", self.version);
        let hint = "Esc closes menus";
        // The update line reaches down over them in a short window.
        let clear = !show_update || panel.bottom() + 12 + UPDATE_STRIP_H <= h - 24;
        if clear {
            ui.label(12, h - 24, 1, theme::MUTED, &version);
            ui.label_right(w - 12, h - 24, 1, theme::MUTED, hint);
        }
        // Why a button did nothing (the unit viewer without its models),
        // on the bottom line between the version and the hint.
        let said = self.message.as_ref().map(|(text, _)| &**text);
        if let Some(text) = said.or(self.no_matches.filter(|_| !tall && clear)) {
            let side = 12 + text_width(&version, 1).max(text_width(hint, 1)) + 16;
            let room = (w - 2 * side).max(64);
            let line = Rect::new(0, h - 24, w, 16);
            ui.label_centered(line, 1, theme::BAD_INK, &fit(text, 1, room));
        }
        if escape && self.in_match {
            if self.surrender_sure {
                // Esc first takes the question back.
                self.surrender_sure = false;
            } else {
                action = MenuAction::Resume;
            }
        }
        action
    }

    /// The Surrender button: the first click asks "Sure? Click again",
    /// the second gives up. Greyed (with the reason beside it) while the
    /// armies deploy or the battle is decided. Any other click, or Esc,
    /// takes the question back.
    fn surrender_item(&mut self, ui: &mut Ui, r: Rect, action: MenuAction) -> MenuAction {
        let usable = self.surrender == SurrenderItem::Ready;
        let label = if self.surrender_sure {
            "Sure? Click again"
        } else {
            "Surrender"
        };
        // Never the primary button: Enter must not give up the match.
        let clicked = ui.menu_item(r, label, ButtonStyle::Normal, usable);
        if let SurrenderItem::Off(why) = self.surrender {
            let (mx, my) = ui.input.mouse;
            if r.contains(mx, my) {
                ui.label_centered(
                    Rect::new(0, ui.screen.1 - 48, ui.screen.0, 16),
                    1,
                    theme::MUTED,
                    why,
                );
            }
        } else if self.surrender_sure {
            ui.label_centered(
                Rect::new(0, ui.screen.1 - 48, ui.screen.0, 16),
                1,
                theme::MUTED,
                "Your team gives up and the battle is lost. Esc to cancel.",
            );
        }
        if clicked && usable {
            if self.surrender_sure {
                self.surrender_sure = false;
                return MenuAction::Surrender;
            }
            self.surrender_sure = true;
        } else if ui.input.pressed && !r.contains(ui.input.mouse.0, ui.input.mouse.1) {
            self.surrender_sure = false;
        }
        action
    }

    /// The saved replays, newest first, a page at a time, each with Watch.
    pub(super) fn replays_screen(&mut self, ui: &mut Ui, escape: bool) -> MenuAction {
        let k = (ui.screen.1 as f32 / 720.0).clamp(0.72, 1.0);
        let sp = |n: i32| (n as f32 * k).round() as i32;
        let panel = centered(ui.screen, 760, sp(560));
        ui.panel(panel);
        ui.header(
            panel,
            "Replays",
            "Every battle is saved here. Pick one to see it again.",
        );
        let row_h = sp(56);
        let top = panel.y + sp(64);
        let bottom = panel.bottom() - 64;
        let per_page = (((bottom - top) / (row_h + sp(8))).max(1)) as usize;
        let (entries, loading, page): (&[ReplayEntry], bool, usize) = match &self.replays {
            ReplayShelf::Loading => (&[], true, 0),
            ReplayShelf::Loaded { entries, page } => (entries, false, *page),
        };
        let pages = entries.len().div_ceil(per_page).max(1);
        let mut page = page.min(pages - 1);
        let mut action = MenuAction::None;
        if entries.is_empty() {
            let text = if loading {
                "Looking for replays..."
            } else {
                "No replays yet. Play a battle and it will be here to watch."
            };
            // An empty shelf: the message sits in the middle of the cloth.
            let middle = Rect::new(panel.x + 24, top, panel.w - 48, (bottom - top) / 2);
            ui.label_centered(middle, 1, theme::INK_MUTED, text);
        }
        let first = page * per_page;
        let mut y = top;
        for entry in entries.iter().skip(first).take(per_page) {
            let row = Rect::new(panel.x + 24, y, panel.w - 48, row_h);
            ui.draw.rect(row, theme::CLOTH);
            let room = (row.w - 160).max(64);
            ui.label(
                row.x + 12,
                row.y + 10,
                1,
                theme::INK,
                &fit(&entry.title, 1, room),
            );
            let (color, detail) = match &entry.unplayable {
                Some(why) => (theme::BAD_INK, why.as_str()),
                None => (theme::INK_MUTED, entry.detail.as_str()),
            };
            ui.label(
                row.x + 12,
                row.y + row_h - 26,
                1,
                color,
                &fit(detail, 1, room),
            );
            let watch = Rect::new(row.right() - 128, row.y + 8, 116, row_h - 16);
            if ui.button(
                watch,
                "Watch",
                ButtonStyle::Normal,
                entry.unplayable.is_none(),
            ) {
                action = MenuAction::WatchReplay(entry.path.clone());
            }
            y += row_h + sp(8);
        }
        let btn_y = panel.bottom() - 52;
        if let Some((text, _)) = &self.message {
            let room = (panel.w - 48).max(64);
            ui.label(
                panel.x + 24,
                btn_y - 26,
                1,
                theme::BAD_INK,
                &fit(text, 1, room),
            );
        }
        page = saves::pager(ui, panel, btn_y, page, pages);
        if let ReplayShelf::Loaded { page: stored, .. } = &mut self.replays {
            *stored = page;
        }
        let back = ui.button(
            Rect::new(panel.x + 24, btn_y, 140, 44),
            "Back",
            ButtonStyle::Normal,
            true,
        );
        if back || escape {
            self.go(ui, Screen::Main);
        }
        action
    }

    /// Learn: the First Harvest tutorial, and a primer for each faction.
    pub(super) fn learn_screen(&mut self, ui: &mut Ui, escape: bool) -> MenuAction {
        let panel = centered(ui.screen, 760, 520);
        ui.panel(panel);
        ui.header(
            panel,
            "Learn",
            "Start here, then read how your faction plays.",
        );
        let mut action = MenuAction::None;
        let x = panel.x + 24;
        let w = panel.w - 48;
        let mut y = panel.y + 64;
        ui.label(x, y, 2, theme::MADDER_INK, "First Harvest");
        y += 2 * LINE_H + 4;
        let intro = "A guided first match: gather Grub, build, train a regiment, march it, \
                     make a group, use a hero, hold the Titan's Heart and hit the enemy, with \
                     a ring on each thing to click. A Recruit computer plays against you. You \
                     play the Ember Clans.";
        for line in wrap(intro, 1, w) {
            ui.label(x, y, 1, theme::INK, &line);
            y += LINE_H;
        }
        y += 10;
        let start = Rect::new(x, y, 320, 48);
        if ui.button(start, "Start the tutorial", ButtonStyle::Primary, true) {
            let setup = self.practice_start(Faction::EmberClans, Faction::EmberClans, 0);
            action = MenuAction::StartTutorial(setup);
        }
        y += 48 + 30;
        ui.section(x, y, w, "Faction primers");
        y += LINE_H + 8;
        let note = "Six short lessons each on how to play a faction well, and a practice match.";
        ui.label(x, y, 1, theme::INK_MUTED, note);
        y += LINE_H + 12;
        let gap = 12;
        let bw = (w - 3 * gap) / 4;
        // Their crests, in a window tall enough for them.
        let side = panel.bottom() - 60 - LINE_H - 8 - 44 - 6 - y;
        let side = if side >= 40 { side.min(84) } else { 0 };
        for (i, f) in Faction::ALL.iter().enumerate() {
            let at = x + i as i32 * (bw + gap);
            if side > 0 {
                let crest = Rect::new(at + (bw - side) / 2, y, side, side);
                ui.draw.sprite(crest, Part::crest(*f), PLAIN);
            }
            let r = Rect::new(at, y + side + 6, bw, 44);
            if ui.button(r, f.short_name(), ButtonStyle::Normal, true) {
                self.primer_faction = *f;
                self.go(ui, Screen::Primer);
            }
            let hard = crate::lobby::faction_difficulty(*f).to_string();
            ui.label_centered(
                Rect::new(r.x, r.bottom() + 4, r.w, LINE_H),
                1,
                theme::INK_MUTED,
                &fit(&hard, 1, bw),
            );
        }
        let back = Rect::new(panel.x + 24, panel.bottom() - 52, 140, 44);
        if ui.button(back, "Back", ButtonStyle::Normal, true) || escape {
            self.go(ui, Screen::Main);
        }
        action
    }

    /// One faction's primer: six lesson cards, and a practice match.
    pub(super) fn primer_screen(&mut self, ui: &mut Ui, escape: bool) -> MenuAction {
        let faction = self.primer_faction;
        let primer = crate::primers::primer(faction);
        let panel = centered(ui.screen, 920, 640);
        ui.panel(panel);
        ui.header(panel, faction.name(), primer.tagline);
        let x = panel.x + 24;
        let w = panel.w - 48;
        let gap = 12;
        let card_w = (w - gap) / 2;
        let top = panel.y + 56;
        let foot = panel.bottom() - 64;
        let card_h = ((foot - top - 24 - 2 * gap) / 3).clamp(60, 130);
        let room = card_w - 24;
        for (i, lesson) in primer.lessons.iter().enumerate() {
            let (col, row) = ((i % 2) as i32, (i / 2) as i32);
            let r = Rect::new(
                x + col * (card_w + gap),
                top + row * (card_h + gap),
                card_w,
                card_h,
            );
            ui.draw.boxed(r, theme::GROUND, 1);
            let badge = format!("{}  {}", i + 1, lesson.title);
            ui.label(
                r.x + 12,
                r.y + 8,
                1,
                theme::MADDER_INK,
                &fit(&badge, 1, room),
            );
            for (k, line) in wrap(lesson.text, 1, room).iter().enumerate() {
                let ly = r.y + 8 + LINE_H + 4 + k as i32 * LINE_H;
                if ly + LINE_H > r.bottom() - 2 {
                    break;
                }
                ui.label(r.x + 12, ly, 1, theme::INK, line);
            }
        }
        let goal_y = top + 3 * (card_h + gap);
        let goal = format!("Try this: {}", primer.goal);
        ui.label(x, goal_y, 1, theme::INK, &fit(&goal, 1, w));
        let mut action = MenuAction::None;
        let btn_y = panel.bottom() - 52;
        let back = Rect::new(x, btn_y, 140, 44);
        if ui.button(back, "Back", ButtonStyle::Normal, true) || escape {
            self.go(ui, Screen::Learn);
        }
        let all = Faction::ALL;
        let next = all[(faction.index() + 1) % all.len()];
        let prev = all[(faction.index() + all.len() - 1) % all.len()];
        for (i, (label, f)) in [("< Prev", prev), ("Next >", next)].iter().enumerate() {
            let r = Rect::new(x + 160 + i as i32 * 140, btn_y, 132, 44);
            if ui.button(r, label, ButtonStyle::Normal, true) {
                self.primer_faction = *f;
            }
        }
        let practice = Rect::new(panel.right() - 24 - 280, btn_y, 280, 44);
        if ui.button(practice, "Practice match", ButtonStyle::Primary, true) {
            // Against the next faction round, a Recruit.
            let setup = self.practice_start(faction, next, 0);
            action = MenuAction::StartMatch(setup);
        }
        action
    }
}
