//! Xbox-layout gamepad mapping for TH095's nine-button bindings.

use crate::core::input::PadState;

pub const DPAD_UP: usize = 12;
pub const DPAD_DOWN: usize = 13;
pub const DPAD_LEFT: usize = 14;
pub const DPAD_RIGHT: usize = 15;

/// Virtual `th095.cfg` button index for canonical physical button `code` on a
/// semantic gamepad. TH095's defaults are `[aim=1, photo=0, menu=2, skip=1]`,
/// so A maps to Photo, B to Aim, X to Skip, and Start to Menu/Pause.
fn virtual_button(code: usize) -> Option<usize> {
    Some(match code {
        0 => 0, // A -> photo (button 0)
        1 => 1, // B -> aim (button 1)
        2 => 1, // X -> aim/skip fallback
        5 => 1, // RB -> aim/focus
        9 => 2, // Start -> menu/pause
        _ => return None,
    })
}

pub fn map(phys: u32, axis: [i32; 2], semantic: bool) -> PadState {
    let buttons = if semantic {
        (0..32).filter(|&code| phys >> code & 1 != 0).fold(0, |b, code| {
            virtual_button(code).map_or(b, |v| b | 1 << v)
        })
    } else {
        phys & 0xFFFF
    };
    PadState {
        buttons,
        x: axis[0],
        y: axis[1],
        x_threshold: 600,
        y_threshold: 600,
    }
}
