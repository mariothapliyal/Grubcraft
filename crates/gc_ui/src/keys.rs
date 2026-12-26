//! The keys a player can change: the actions, their default keys, the
//! player's own table and the text a key is shown as.
//!
//! A binding is a physical key (winit's `KeyCode` name), so it sits in the
//! same place on every keyboard. The letter shown is the one the keyboard
//! reported for that key, once it has been pressed. Bindings are this
//! machine's: they are saved in the settings file and never sent.
//! Docs: docs/quick-reference.md.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Every key an action can be put on: its `KeyCode` name and its label.
/// Esc, Enter, Tab and the modifiers are not here: they can't be bound.
const KEYS: &[(&str, &str)] = &[
    ("KeyA", "A"),
    ("KeyB", "B"),
    ("KeyC", "C"),
    ("KeyD", "D"),
    ("KeyE", "E"),
    ("KeyF", "F"),
    ("KeyG", "G"),
    ("KeyH", "H"),
    ("KeyI", "I"),
    ("KeyJ", "J"),
    ("KeyK", "K"),
    ("KeyL", "L"),
    ("KeyM", "M"),
    ("KeyN", "N"),
    ("KeyO", "O"),
    ("KeyP", "P"),
    ("KeyQ", "Q"),
    ("KeyR", "R"),
    ("KeyS", "S"),
    ("KeyT", "T"),
    ("KeyU", "U"),
    ("KeyV", "V"),
    ("KeyW", "W"),
    ("KeyX", "X"),
    ("KeyY", "Y"),
    ("KeyZ", "Z"),
    ("Digit0", "0"),
    ("Digit1", "1"),
    ("Digit2", "2"),
    ("Digit3", "3"),
    ("Digit4", "4"),
    ("Digit5", "5"),
    ("Digit6", "6"),
    ("Digit7", "7"),
    ("Digit8", "8"),
    ("Digit9", "9"),
    ("F1", "F1"),
    ("F2", "F2"),
    ("F3", "F3"),
    ("F4", "F4"),
    ("F5", "F5"),
    ("F6", "F6"),
    ("F7", "F7"),
    ("F8", "F8"),
    ("F9", "F9"),
    ("F10", "F10"),
    ("F11", "F11"),
    ("F12", "F12"),
    ("ArrowUp", "Up"),
    ("ArrowDown", "Down"),
    ("ArrowLeft", "Left"),
    ("ArrowRight", "Right"),
    ("Space", "Space"),
    ("Comma", ","),
    ("Period", "."),
    ("Minus", "-"),
    ("Equal", "="),
    ("BracketLeft", "["),
    ("BracketRight", "]"),
    ("Semicolon", ";"),
    ("Quote", "'"),
    ("Slash", "/"),
    ("Backslash", "\\"),
    ("Backquote", "`"),
    ("IntlBackslash", "<"),
    ("Home", "Home"),
    ("End", "End"),
    ("PageUp", "PgUp"),
    ("PageDown", "PgDn"),
    ("Insert", "Ins"),
    ("Delete", "Del"),
    ("Backspace", "Bksp"),
    ("Numpad0", "Num 0"),
    ("Numpad1", "Num 1"),
    ("Numpad2", "Num 2"),
    ("Numpad3", "Num 3"),
    ("Numpad4", "Num 4"),
    ("Numpad5", "Num 5"),
    ("Numpad6", "Num 6"),
    ("Numpad7", "Num 7"),
    ("Numpad8", "Num 8"),
    ("Numpad9", "Num 9"),
];

/// The modifiers an action's key is pressed with. They go with the action;
/// only the key is the player's to change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum With {
    /// No modifier.
    Plain,
    /// With or without, all the same.
    Any,
    /// Not with Shift, which makes it another action's.
    NotShift,
    /// With or without, and each means something: a group's Ctrl saves it.
    Each,
    Ctrl,
    Shift,
}

/// The modifiers held as a key goes down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl With {
    fn accepts(self, m: Mods) -> bool {
        match self {
            With::Plain => !(m.ctrl || m.shift || m.alt),
            With::Any | With::Each => true,
            With::NotShift => !m.shift,
            With::Ctrl => m.ctrl && !m.shift && !m.alt,
            With::Shift => m.shift && !m.ctrl && !m.alt,
        }
    }

    /// Which wins when one press suits two actions.
    fn rank(self) -> u8 {
        match self {
            With::Ctrl | With::Shift => 0,
            With::Plain => 1,
            With::Any | With::NotShift | With::Each => 2,
        }
    }

    /// Whether two actions on one key would get in each other's way.
    fn clashes(self, other: With) -> bool {
        let chord = |w| matches!(w, With::Ctrl | With::Shift);
        if self == With::Each || other == With::Each {
            return true;
        }
        self == other || !(chord(self) || chord(other))
    }
}

/// The heading an action is listed under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Grid,
    Battle,
    Powers,
    Camera,
    Armies,
}

impl Group {
    pub const ALL: [Group; 5] = [
        Group::Grid,
        Group::Battle,
        Group::Powers,
        Group::Camera,
        Group::Armies,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Group::Grid => "Grid",
            Group::Battle => "Battle",
            Group::Powers => "Powers",
            Group::Camera => "Camera",
            Group::Armies => "Groups",
        }
    }
}

macro_rules! actions {
    ($($id:ident, $group:ident, $with:ident, $key:literal, $name:literal;)*) => {
        /// Something a key does that the player can put on another key.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Action { $($id,)* }

        impl Action {
            pub const ALL: &[Action] = &[$(Action::$id,)*];

            /// Its name in the settings file and in `{...}` in a text.
            pub fn id(self) -> &'static str {
                match self { $(Action::$id => stringify!($id),)* }
            }

            /// Its name on the Controls page.
            pub fn name(self) -> &'static str {
                match self { $(Action::$id => $name,)* }
            }

            pub fn group(self) -> Group {
                match self { $(Action::$id => Group::$group,)* }
            }

            pub fn with(self) -> With {
                match self { $(Action::$id => With::$with,)* }
            }

            /// The `KeyCode` name it is on until the player moves it.
            pub fn default_key(self) -> &'static str {
                match self { $(Action::$id => $key,)* }
            }
        }
    };
}

// The grid's slots come first, in the grid's order.
actions! {
    Slot1, Grid, Plain, "KeyQ", "Move";
    Slot2, Grid, Plain, "KeyT", "Attack";
    Slot3, Grid, Plain, "KeyE", "Burn";
    Slot4, Grid, Plain, "KeyR", "Formation";
    Slot5, Grid, Plain, "KeyG", "Advance, ability 1";
    Slot6, Grid, Plain, "KeyH", "Hold, ability 2";
    Slot7, Grid, Plain, "KeyY", "Run";
    Slot8, Grid, Plain, "KeyF", "Formation (second)";
    Slot9, Grid, Plain, "KeyZ", "Brace";
    Slot10, Grid, Plain, "KeyX", "Torches";
    Slot11, Grid, Plain, "KeyC", "Stakes";
    Slot12, Grid, Plain, "KeyV", "Fall back";
    WholeArmy, Battle, Ctrl, "KeyA", "Whole army";
    ArmyShape, Battle, NotShift, "KeyO", "Army shape, spillway";
    SaveShape, Battle, Shift, "KeyO", "Save army shape";
    Alert, Battle, Plain, "Space", "Jump to alert";
    IdleWorker, Battle, Any, "F1", "Idle worker, Scroll";
    Scroll, Battle, Any, "Slash", "Marshal's Scroll";
    Guide, Battle, Any, "KeyU", "Guide, raise wall";
    Report, Battle, Plain, "KeyJ", "Match report";
    BuildMenu, Battle, Any, "KeyB", "Build menu";
    Pause, Battle, Any, "KeyP", "Pause";
    Mute, Battle, NotShift, "KeyM", "Mute";
    Music, Battle, Any, "KeyN", "Music";
    Coach, Battle, Each, "F7", "Skip coach step";
    Director, Battle, Any, "F8", "Director camera";
    Power1, Powers, Plain, "F2", "Power 1";
    Power2, Powers, Plain, "F3", "Power 2";
    Power3, Powers, Plain, "F4", "Power 3";
    Power4, Powers, Plain, "F5", "Power 4";
    PanUp, Camera, Any, "ArrowUp", "Pan up";
    PanDown, Camera, Any, "ArrowDown", "Pan down";
    PanLeft, Camera, Any, "ArrowLeft", "Pan left";
    PanRight, Camera, Any, "ArrowRight", "Pan right";
    TurnLeft, Camera, Any, "Comma", "Turn view left";
    TurnRight, Camera, Any, "Period", "Turn view right";
    ResetView, Camera, Any, "Home", "Reset view";
    BigMap, Camera, Shift, "KeyM", "Large map";
    Ride, Camera, Plain, "Semicolon", "Ride a regiment";
    Group1, Armies, Each, "Digit1", "Group 1";
    Group2, Armies, Each, "Digit2", "Group 2";
    Group3, Armies, Each, "Digit3", "Group 3";
    Group4, Armies, Each, "Digit4", "Group 4";
    Group5, Armies, Each, "Digit5", "Group 5";
    Group6, Armies, Each, "Digit6", "Group 6";
    Group7, Armies, Each, "Digit7", "Group 7";
    Group8, Armies, Each, "Digit8", "Group 8";
    Group9, Armies, Each, "Digit9", "Group 9";
    Group0, Armies, Each, "Digit0", "Group 0";
}

impl Action {
    /// Whether it can be put on the key of this `KeyCode` name. Shift with
    /// F2 to F5 goes to the saved views.
    pub fn may_go_on(self, key: &str) -> bool {
        let view = matches!(key, "F2" | "F3" | "F4" | "F5");
        known(key).is_some() && !(view && self.with() == With::Shift)
    }

    /// The command grid's slot `i`, from 0.
    pub fn slot(i: usize) -> Action {
        Action::ALL[i.min(11)]
    }

    /// Power button `i`, from 0.
    pub fn power(i: usize) -> Action {
        [
            Action::Power1,
            Action::Power2,
            Action::Power3,
            Action::Power4,
        ][i.min(3)]
    }
}

/// W, A, S and D pan the map as well as the four pan actions' own keys, for
/// as long as the player has put no action on them: each letter and the
/// pan action it stands in for.
pub const PAN_LETTERS: [(&str, Action); 4] = [
    ("KeyW", Action::PanUp),
    ("KeyA", Action::PanLeft),
    ("KeyS", Action::PanDown),
    ("KeyD", Action::PanRight),
];

/// Keys that do something no table changes, for the Controls page.
pub const FIXED: &[(&str, &str)] = &[
    ("W A S D", "Pan the map, like the arrows"),
    ("Esc", "Cancel, or the menu"),
    ("Enter", "Chat; finish a wall"),
    ("Tab", "Next type or side"),
    ("R", "Turn a building you place"),
    ("B, O, [ ]", "While drawing a wall or bridge"),
    ("F6", "Hero view, and back to the map"),
    ("V (hero view)", "First or third person"),
    ("WASD, Q, E, 1, 2, H", "In hero view: walk, orders, keys"),
    ("Shift+F2-F5", "Saved views (Ctrl: save)"),
    ("F9-F12", "Light, weather, overlay"),
    ("I, K, ', L, \\, C", "Sandbox tools"),
];

/// What a key does for the game when no action is on it, for the keys a
/// player might put an action on without knowing.
pub fn fixed_use(key: &str) -> Option<&'static str> {
    Some(match key {
        "KeyW" | "KeyA" | "KeyS" | "KeyD" => "panning the map",
        "F6" => "Hero view",
        "F9" | "F10" => "the light",
        "F11" | "Backquote" => "the numbers overlay",
        "F12" => "the weather",
        "Minus" | "Equal" => "the game's speed",
        "KeyI" | "KeyK" | "Quote" | "KeyL" | "Backslash" | "Delete" | "Backspace"
        | "BracketLeft" | "BracketRight" => "a sandbox tool",
        _ => return None,
    })
}

/// The player's table as the settings file keeps it: only what differs.
/// Names it doesn't know are dropped as it is read.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bindings {
    /// Action id to `KeyCode` name.
    keys: BTreeMap<String, String>,
    /// `KeyCode` name to the character this keyboard prints on it.
    letters: BTreeMap<String, String>,
}

/// The bindable key of this `KeyCode` name, if there is one.
pub fn known(name: &str) -> Option<&'static str> {
    KEYS.iter().find(|k| k.0 == name).map(|k| k.0)
}

impl Bindings {
    /// The `KeyCode` name `action` is on.
    pub fn key(&self, action: Action) -> &str {
        self.keys
            .get(action.id())
            .map_or(action.default_key(), String::as_str)
    }

    fn put(&mut self, action: Action, key: &str) {
        if key == action.default_key() {
            self.keys.remove(action.id());
        } else {
            self.keys.insert(action.id().into(), key.into());
        }
    }

    /// The pan `key` stands in for: W, A, S or D with no action of its own.
    pub fn pan_for(&self, key: &str) -> Option<Action> {
        let pan = PAN_LETTERS.iter().find(|p| p.0 == key)?.1;
        self.resolve(key, Mods::default()).is_none().then_some(pan)
    }

    /// The action a press of `key` with `mods` held does.
    pub fn resolve(&self, key: &str, mods: Mods) -> Option<Action> {
        Action::ALL
            .iter()
            .copied()
            .filter(|&a| a.with().accepts(mods) && self.key(a) == key)
            // A key the player chose beats another action's default.
            .min_by_key(|a| (a.with().rank(), !self.keys.contains_key(a.id())))
    }

    /// The key the game's handler is to read for a press of `key`: the
    /// default key of the action bound here, a pan's for a free W, A, S or D
    /// without Ctrl, nothing where an action has moved away, or else `key`
    /// itself.
    pub fn translate<'a>(&self, key: &'a str, mods: Mods) -> Option<&'a str> {
        if let Some(a) = self.resolve(key, mods) {
            return Some(a.default_key());
        }
        // With Ctrl (or Cmd) it is a chord, not a pan.
        if !mods.ctrl
            && let Some(pan) = self.pan_for(key)
        {
            return Some(pan.default_key());
        }
        let moved = Action::ALL
            .iter()
            .any(|&a| a.default_key() == key && a.with().accepts(mods) && self.key(a) != key);
        (!moved).then_some(key)
    }

    /// The other actions that `key` would collide with if `action` took it.
    pub fn clashes(&self, action: Action, key: &str) -> Vec<Action> {
        let on_it = |&b: &Action| b != action && b.with().clashes(action.with());
        (Action::ALL.iter().copied())
            .filter(on_it)
            .filter(|&b| self.key(b) == key)
            .collect()
    }

    /// Put `action` on `key`. Whatever clashed takes the key `action` had.
    pub fn bind(&mut self, action: Action, key: &str) {
        let old = self.key(action).to_string();
        if !action.may_go_on(key) || old == key {
            return;
        }
        for other in self.clashes(action, key) {
            self.put(other, &old);
        }
        self.put(action, key);
    }

    /// Back to the default keys. The letters learnt stay.
    pub fn reset(&mut self) {
        self.keys.clear();
    }

    pub fn is_default(&self) -> bool {
        self.keys.is_empty()
    }

    /// Note that this keyboard prints `ch` on `key`. True if that is news.
    pub fn learn(&mut self, key: &str, ch: &str) -> bool {
        let mut chars = ch.chars();
        let (Some(c), None) = (chars.next(), chars.next()) else {
            return false;
        };
        // Letters and punctuation keys only; the font shows ASCII.
        let printed = key.starts_with("Key")
            || matches!(
                key,
                "Comma" | "Period" | "Semicolon" | "Quote" | "Slash" | "Minus" | "Equal"
            );
        if !printed || !c.is_ascii_graphic() || known(key).is_none() {
            return false;
        }
        let shown = c.to_ascii_uppercase().to_string();
        if self.key_label(key) == shown {
            return false;
        }
        self.letters.insert(key.into(), shown);
        true
    }

    /// The text for a key.
    pub fn key_label(&self, key: &str) -> String {
        self.letters.get(key).cloned().unwrap_or_else(|| {
            KEYS.iter()
                .find(|k| k.0 == key)
                .map_or_else(|| key.to_string(), |k| k.1.to_string())
        })
    }

    /// The text for an action's key, with its modifier.
    pub fn label(&self, action: Action) -> String {
        let key = self.key_label(self.key(action));
        match action.with() {
            With::Ctrl => format!("Ctrl+{key}"),
            With::Shift => format!("Shift+{key}"),
            _ => key,
        }
    }

    /// [`Bindings::label`] without the modifier, for a grid cell: at most
    /// three characters.
    fn cell_label(&self, action: Action) -> String {
        let key = self.key_label(self.key(action));
        match key.as_str() {
            "Down" => "Dn".into(),
            "Left" => "Lt".into(),
            "Right" => "Rt".into(),
            "Space" => "Sp".into(),
            "Home" => "Hm".into(),
            "PgUp" => "PU".into(),
            "PgDn" => "PD".into(),
            "Bksp" => "Bk".into(),
            k => match k.strip_prefix("Num ") {
                Some(digit) => format!("N{digit}"),
                None => key,
            },
        }
    }

    /// Drop, with a log line each, the entries naming an action or a key
    /// this build doesn't know. Then, where a key the player chose is now
    /// another action's default, move that action to the key the player's
    /// one left, as binding it would have.
    pub fn sanitize(&mut self) {
        self.keys.retain(|id, key| {
            let ok = (Action::ALL.iter()).any(|a| a.id() == id && a.may_go_on(key));
            if !ok {
                gc_platform::logln!("settings: ignored the binding {id}: {key}");
            }
            ok
        });
        self.letters
            .retain(|key, ch| known(key).is_some() && ch.chars().count() == 1);
        for &chosen in Action::ALL {
            if !self.keys.contains_key(chosen.id()) {
                continue;
            }
            let key = self.key(chosen).to_string();
            for other in self.clashes(chosen, &key) {
                if self.keys.contains_key(other.id()) {
                    continue;
                }
                // The key `chosen` left; where another chosen action holds
                // that one, the key it left in turn, and so on.
                let mut free = chosen.default_key();
                for _ in Action::ALL {
                    let holders = self.clashes(other, free);
                    if holders.is_empty() {
                        if other.may_go_on(free) {
                            self.put(other, free);
                        }
                        break;
                    }
                    let Some(&next) = holders.iter().find(|h| self.keys.contains_key(h.id()))
                    else {
                        break;
                    };
                    free = next.default_key();
                }
            }
        }
    }
}

thread_local! {
    /// The table the interface's words are written from. It belongs to the
    /// thread that draws.
    static SHOWN: RefCell<Bindings> = RefCell::new(Bindings::default());
}

/// Write key names from `b` from now on.
pub fn show(b: &Bindings) {
    SHOWN.with(|s| {
        if *s.borrow() != *b {
            s.borrow_mut().clone_from(b);
        }
    });
}

/// The text for an action's key, in the player's own table.
pub fn label(action: Action) -> String {
    SHOWN.with(|s| s.borrow().label(action))
}

/// The text for an action's key in a small cell.
pub fn cell_label(action: Action) -> String {
    SHOWN.with(|s| s.borrow().cell_label(action))
}

/// Whether a character may go into a player's own words (a name, a chat
/// line). A brace may not: [`fill`] would read a key's name into it.
pub fn sayable(ch: char) -> bool {
    crate::draw::typable(ch) && !matches!(ch, '{' | '}')
}

/// `text` with each `{ActionId}` replaced by that action's key, and `{Pan}`
/// by the panning keys'. Other braces stay as they are.
pub fn fill(text: &str) -> Cow<'_, str> {
    if !text.contains('{') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        rest = &rest[open..];
        let key = rest.find('}').and_then(|shut| {
            let id = &rest[1..shut];
            let shown = if id == "Pan" {
                pan_label()
            } else {
                label(Action::ALL.iter().copied().find(|a| a.id() == id)?)
            };
            Some((shown, shut + 1))
        });
        let (shown, used) = key.unwrap_or(("{".into(), 1));
        out.push_str(&shown);
        rest = &rest[used..];
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// The panning keys as one: the four letters while all are free, as this
/// keyboard prints them, then the pan actions' own keys ("Arrows" while they
/// are the arrow keys).
fn pan_label() -> String {
    let all = [
        Action::PanUp,
        Action::PanLeft,
        Action::PanDown,
        Action::PanRight,
    ];
    let shown = all.map(label);
    let own = if shown == ["Up", "Left", "Down", "Right"] {
        "Arrows".into()
    } else {
        shown.join(" ")
    };
    SHOWN.with(|s| {
        let b = s.borrow();
        if PAN_LETTERS.iter().all(|p| b.pan_for(p.0).is_some()) {
            let letters: String = PAN_LETTERS.iter().map(|p| b.key_label(p.0)).collect();
            format!("{letters} or {}", own.to_lowercase())
        } else {
            own
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_mods() -> impl Iterator<Item = Mods> {
        (0..8).map(|i| Mods {
            ctrl: i & 1 != 0,
            shift: i & 2 != 0,
            alt: i & 4 != 0,
        })
    }

    #[test]
    fn the_default_table_hands_every_press_on_unchanged_but_w_a_s_and_d() {
        let b = Bindings::default();
        let others = ["Escape", "Enter", "Tab", "NumpadAdd", "Pause"];
        for key in KEYS.iter().map(|k| k.0).chain(others) {
            for m in every_mods() {
                let pan = PAN_LETTERS.iter().find(|p| p.0 == key && !m.ctrl);
                let want = pan.map_or(key, |p| p.1.default_key());
                assert_eq!(b.translate(key, m), Some(want), "{key} {m:?}");
            }
        }
    }

    #[test]
    fn default_keys_are_bindable_and_do_not_clash() {
        let b = Bindings::default();
        for &a in Action::ALL {
            assert!(a.may_go_on(a.default_key()), "{a:?}");
            assert_eq!(b.clashes(a, a.default_key()), [], "{a:?}");
        }
    }

    #[test]
    fn a_moved_key_acts_on_its_new_place_and_not_its_old() {
        let mut b = Bindings::default();
        b.bind(Action::Slot1, "KeyK");
        let plain = Mods::default();
        assert_eq!(b.resolve("KeyK", plain), Some(Action::Slot1));
        assert_eq!(b.translate("KeyK", plain), Some("KeyQ"));
        assert_eq!(b.translate("KeyQ", plain), None);
        assert_eq!(b.label(Action::Slot1), "K");
        b.reset();
        assert!(b.is_default());
    }

    /// Whatever moves to a free key: its old key no longer does it under any
    /// modifier, its new key does it, and nothing else changes.
    #[test]
    fn a_move_takes_the_whole_of_an_action_and_nothing_more() {
        let free = "KeyK";
        for &a in Action::ALL {
            let mut b = Bindings::default();
            b.bind(a, free);
            for m in every_mods() {
                let was = Bindings::default().resolve(a.default_key(), m) == Some(a);
                let new = b.translate(free, m);
                assert_eq!(
                    new,
                    Some(if was { a.default_key() } else { free }),
                    "{a:?} {m:?}"
                );
                let old = b.translate(a.default_key(), m);
                if was {
                    assert_eq!(old, None, "{a:?} {m:?}");
                } else {
                    let before = Bindings::default();
                    let want = before.translate(a.default_key(), m);
                    assert_eq!(old, want, "{a:?} {m:?}");
                }
            }
        }
    }

    #[test]
    fn a_clash_swaps_the_two() {
        let mut b = Bindings::default();
        assert_eq!(b.clashes(Action::Slot1, "KeyT"), [Action::Slot2]);
        b.bind(Action::Slot1, "KeyT");
        assert_eq!(b.key(Action::Slot2), "KeyQ");
        // Ctrl+A and A live side by side.
        assert_eq!(b.clashes(Action::Slot5, "KeyA"), []);
        // A group's Ctrl saves it, so it wants both.
        b.bind(Action::Slot5, "KeyA");
        let both = [Action::Slot5, Action::WholeArmy];
        assert_eq!(b.clashes(Action::Group1, "KeyA"), both);
        // Shift+F2 is a saved view's.
        b.bind(Action::BigMap, "F2");
        assert_eq!(b.key(Action::BigMap), "KeyM");
        // Escape can't be taken.
        b.bind(Action::Slot1, "Escape");
        assert_eq!(b.key(Action::Slot1), "KeyT");
    }

    #[test]
    fn unknown_names_in_the_file_are_dropped() {
        let mut b: Bindings =
            ron::from_str(r#"(keys: {"Slot1": "KeyK", "Nope": "KeyH", "Slot2": "Escape"})"#)
                .unwrap();
        b.sanitize();
        assert_eq!(b.key(Action::Slot1), "KeyK");
        assert_eq!(b.key(Action::Slot2), "KeyT");
        assert_eq!(b.keys.len(), 1);
    }

    /// A settings file from before the grid left W, A, S and D.
    #[test]
    fn a_chosen_key_keeps_its_action_when_a_new_default_lands_on_it() {
        let read = |text: &str| {
            let mut b: Bindings = ron::from_str(text).unwrap();
            b.sanitize();
            b
        };
        let plain = Mods::default();
        // Nothing chosen: every new default arrives.
        assert_eq!(read("(keys: {})"), Bindings::default());
        // Move on T, now Attack's: Attack takes the Q that Move left.
        let b = read(r#"(keys: {"Slot1": "KeyT"})"#);
        assert_eq!(b.resolve("KeyT", plain), Some(Action::Slot1));
        assert_eq!(b.key(Action::Slot2), "KeyQ");
        // Move and Attack swapped by hand: both stay, and W is Move's.
        let b = read(r#"(keys: {"Slot1": "KeyW", "Slot2": "KeyQ"})"#);
        assert_eq!(b.translate("KeyW", plain), Some("KeyQ"));
        assert_eq!(b.translate("KeyQ", plain), Some("KeyT"));
        assert_eq!(b.translate("KeyS", plain), Some("ArrowDown"));
        // Swapped with the Scroll or Ride by hand: Hold and Run still land on
        // a key of their own, the one the other left in turn.
        let b = read(r#"(keys: {"Slot1": "KeyH", "Scroll": "KeyQ"})"#);
        assert_eq!(b.key(Action::Slot6), "Slash");
        let b = read(r#"(keys: {"Slot1": "KeyY", "Ride": "KeyQ"})"#);
        assert_eq!(b.key(Action::Slot7), "Semicolon");
    }

    #[test]
    fn a_label_shows_what_the_keyboard_prints() {
        let mut b = Bindings::default();
        assert!(b.learn("KeyQ", "a"));
        assert!(!b.learn("KeyQ", "a"));
        assert!(!b.learn("Digit1", "&"));
        assert_eq!(b.label(Action::Slot1), "A");
        show(&b);
        assert_eq!(fill("press {Slot1} or {Power1}"), "press A or F2");
        assert_eq!(fill("{Pan}, {no} {"), "WASD or arrows, {no} {");
        b.bind(Action::Slot2, "Numpad4");
        show(&b);
        assert_eq!(
            (label(Action::Slot2), cell_label(Action::Slot2)),
            ("Num 4".into(), "N4".into())
        );
        show(&Bindings::default());
    }
}
