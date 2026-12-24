//! Fixed keyboard mapping over the TH095 input word: WASD + JKLI plus the
//! original visible X/Z/Shift/Ctrl layout and classic arrows.
//!
//! TH095's original layout uses Z = photo, X = aim, Shift = aim+shift,
//! Ctrl = skip. The port keeps those and adds WASD/J/K/L convenience keys
//! like the other Touhou ports.

use crate::core::input::*;
use winit::keyboard::KeyCode;

pub fn table() -> &'static [(KeyCode, u16)] {
    &[
        (KeyCode::KeyW, UP),
        (KeyCode::ArrowUp, UP),
        (KeyCode::Numpad8, UP),
        (KeyCode::KeyS, DOWN | KEY_S),
        (KeyCode::ArrowDown, DOWN),
        (KeyCode::Numpad2, DOWN),
        (KeyCode::KeyA, LEFT),
        (KeyCode::ArrowLeft, LEFT),
        (KeyCode::Numpad4, LEFT),
        (KeyCode::KeyD, RIGHT | KEY_D),
        (KeyCode::ArrowRight, RIGHT),
        (KeyCode::Numpad6, RIGHT),
        (KeyCode::KeyJ, PHOTO),
        (KeyCode::KeyZ, PHOTO),
        (KeyCode::KeyK, AIM),
        (KeyCode::KeyX, AIM),
        (KeyCode::KeyL, AIM | SHIFT_MODIFIER),
        (KeyCode::ShiftLeft, AIM | SHIFT_MODIFIER),
        (KeyCode::ShiftRight, AIM | SHIFT_MODIFIER),
        (KeyCode::Escape, MENU),
        (KeyCode::KeyI, SKIP),
        (KeyCode::ControlLeft, SKIP),
        (KeyCode::ControlRight, SKIP),
        (KeyCode::Enter, ENTER),
        (KeyCode::NumpadEnter, ENTER),
        (KeyCode::KeyQ, KEY_Q),
        (KeyCode::KeyR, KEY_R),
        (KeyCode::Home, KEY_HOME),
        (KeyCode::KeyP, KEY_HOME),
        (KeyCode::Numpad7, UP_LEFT),
        (KeyCode::Numpad9, UP_RIGHT),
        (KeyCode::Numpad1, DOWN_LEFT),
        (KeyCode::Numpad3, DOWN_RIGHT),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_include_wasd_jkli_and_classic() {
        let t = table();
        let bits = |k| t.iter().find(|e| e.0 == k).map_or(0, |e| e.1);
        assert_eq!(bits(KeyCode::KeyW), UP);
        assert_eq!(bits(KeyCode::KeyS), DOWN | KEY_S);
        assert_eq!(bits(KeyCode::KeyA), LEFT);
        assert_eq!(bits(KeyCode::KeyD), RIGHT | KEY_D);
        assert_eq!(bits(KeyCode::KeyJ), PHOTO);
        assert_eq!(bits(KeyCode::KeyZ), PHOTO);
        assert_eq!(bits(KeyCode::KeyK), AIM);
        assert_eq!(bits(KeyCode::KeyX), AIM);
        assert_eq!(bits(KeyCode::ShiftLeft), AIM | SHIFT_MODIFIER);
        assert_eq!(bits(KeyCode::ControlLeft), SKIP);
    }
}
