//! Reading the system clipboard for the Edit → Paste menu item.
//!
//! egui can *write* to the clipboard (`Context::copy_text`) but has no API to
//! read it; paste normally arrives as an `Event::Paste` from the winit
//! integration. For the menu item we go through `arboard` directly, which is
//! already part of the dependency tree via `egui-winit`.

/// Returns the clipboard text, if any. Never panics: many sessions (Wayland
/// without data-control, headless CI) simply have no clipboard available.
pub fn read_text() -> Option<String> {
    let mut clipboard = arboard::Clipboard::new().ok()?;
    clipboard.get_text().ok()
}
