//! The player's own keys (`gc_ui::keys`) laid over the key handler, which
//! reads each action by its default key.

use gc_ui::keys::{Action, Bindings, Mods, PAN_LETTERS};
use winit::event::KeyEvent;
use winit::keyboard::{Key, KeyCode, PhysicalKey};

use crate::Running;

/// The actions a held key keeps up, in the order of `Input::arrows` and
/// `Input::turn`.
const PANS: [Action; 4] = [
    Action::PanUp,
    Action::PanDown,
    Action::PanLeft,
    Action::PanRight,
];
const TURNS: [Action; 2] = [Action::TurnLeft, Action::TurnRight];

/// A key no handler reads: what a key becomes once its action has moved.
const NOTHING: KeyCode = KeyCode::F35;

/// Shift, Ctrl, Alt or Super: held with other keys, never a key by itself.
pub(crate) fn is_modifier(code: KeyCode) -> bool {
    matches!(
        code,
        KeyCode::ShiftLeft
            | KeyCode::ShiftRight
            | KeyCode::ControlLeft
            | KeyCode::ControlRight
            | KeyCode::AltLeft
            | KeyCode::AltRight
            | KeyCode::SuperLeft
            | KeyCode::SuperRight
    )
}

/// The key the handler is to read for a press of `code` with `mods` held.
fn bound(keys: &Bindings, code: KeyCode, mods: Mods) -> KeyCode {
    let name = format!("{code:?}");
    match keys.translate(&name, mods) {
        None => NOTHING,
        Some(to) if to == name => code,
        Some(to) => default_code(to).unwrap_or(code),
    }
}

/// The `KeyCode` of an action's default key.
fn default_code(name: &str) -> Option<KeyCode> {
    use KeyCode::*;
    [
        KeyQ, KeyT, KeyE, KeyR, KeyG, KeyH, KeyY, KeyF, KeyZ, KeyX, KeyC, KeyV, KeyO, Space, F1,
        KeyA, Slash, KeyU, KeyJ, KeyB, KeyP, KeyM, KeyN, F7, F8, F2, F3, F4, F5, ArrowUp,
        ArrowDown, ArrowLeft, ArrowRight, Comma, Period, Home, Semicolon, Digit1, Digit2, Digit3,
        Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, Digit0,
    ]
    .into_iter()
    .find(|c| format!("{c:?}") == name)
}

impl Running {
    /// [`bound`] with the player's table and the modifiers held now.
    pub(crate) fn bound_code(&self, code: KeyCode) -> KeyCode {
        let mods = Mods {
            ctrl: self.input.command,
            shift: self.input.shift,
            alt: self.input.alt,
        };
        bound(&self.menu.settings().keys, code, mods)
    }

    /// A key let go: whatever it moved the camera for stops. The modifiers
    /// may have changed since it went down, so it is looked up without them.
    pub(crate) fn let_go(&mut self, code: KeyCode) {
        let name = format!("{code:?}");
        let keys = &self.menu.settings().keys;
        let input = &mut self.input;
        for (action, held) in PANS.into_iter().zip(&mut input.arrows) {
            *held &= keys.key(action) != name && !PAN_LETTERS.contains(&(name.as_str(), action));
        }
        for (action, held) in TURNS.into_iter().zip(&mut input.turn) {
            *held &= keys.key(action) != name;
        }
    }

    /// Note what this keyboard prints on the key pressed, so that it is
    /// named by its own letter. A press with a modifier says nothing.
    pub(crate) fn learn_letter(&mut self, event: &KeyEvent) {
        if self.input.command || self.input.alt || self.input.shift || event.repeat {
            return;
        }
        if let (PhysicalKey::Code(code), Key::Character(ch)) =
            (event.physical_key, &event.logical_key)
            && event.state.is_pressed()
        {
            self.menu.learn_key(&format!("{code:?}"), ch);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_can_be_handed_to_the_handler() {
        for &a in Action::ALL {
            let code = default_code(a.default_key()).unwrap_or_else(|| panic!("{}", a.id()));
            assert_eq!(format!("{code:?}"), a.default_key());
        }
    }

    #[test]
    fn a_moved_grid_key_presses_its_slot_and_the_old_one_does_nothing() {
        let mut keys = Bindings::default();
        let plain = Mods::default();
        for code in [KeyCode::KeyQ, KeyCode::KeyK, KeyCode::Escape] {
            assert_eq!(bound(&keys, code, plain), code);
        }
        keys.bind(Action::Slot1, "KeyK");
        assert_eq!(bound(&keys, KeyCode::KeyK, plain), KeyCode::KeyQ);
        assert_eq!(bound(&keys, KeyCode::KeyQ, plain), NOTHING);
    }

    #[test]
    fn a_free_w_a_s_or_d_is_an_arrow_key_but_not_a_chord() {
        use KeyCode::*;
        let mut keys = Bindings::default();
        let plain = Mods::default();
        let ctrl = Mods {
            ctrl: true,
            ..plain
        };
        for (letter, arrow) in [
            (KeyW, ArrowUp),
            (KeyA, ArrowLeft),
            (KeyS, ArrowDown),
            (KeyD, ArrowRight),
        ] {
            assert_eq!(bound(&keys, letter, plain), arrow);
            assert_eq!(bound(&keys, arrow, plain), arrow);
        }
        // Ctrl+A stays the whole army, which the handler reads as KeyA.
        assert_eq!(bound(&keys, KeyA, ctrl), KeyA);
        assert_eq!(bound(&keys, KeyW, ctrl), KeyW);
        // A letter the player gave an action is that action's.
        keys.bind(Action::Slot1, "KeyW");
        assert_eq!(bound(&keys, KeyW, plain), KeyQ);
    }
}
