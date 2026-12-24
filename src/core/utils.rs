//! `utils.cpp`: release-build debug print stubs.

/// `utils::DebugPrint` (0x412180): release build compiles this to an empty
/// function. Formatting is accepted for call-site compatibility and ignored.
pub fn debug_print(_format: &str) {}

/// `utils::GuiDebugPrint` counterpart; the release path is likewise a no-op.
pub fn gui_debug_print(_format: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_print_stubs_are_noops() {
        debug_print("formatted %s %d");
        gui_debug_print("gui %s");
    }
}
