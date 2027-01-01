//! The Mac's own window buttons, which taut hides in a window that draws its own title.

use objc2::{MainThreadMarker, MainThreadOnly as _};
use objc2_app_kit::{NSToolbar, NSWindow, NSWindowButton, NSWindowToolbarStyle};

/// `handle` is what taut gives as the handle of its open window.
pub fn show_buttons(handle: isize) {
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    // SAFETY: taut documents the handle as its `NSWindow`, which lives as long as the program runs.
    let Some(window) = (unsafe { (handle as *const NSWindow).as_ref() }) else {
        return;
    };
    for button in [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ] {
        if let Some(button) = window.standardWindowButton(button) {
            button.setHidden(false);
        }
    }
    // An empty toolbar makes the title as high as our header, with the buttons in its middle.
    window.setToolbar(Some(&NSToolbar::init(NSToolbar::alloc(main))));
    window.setToolbarStyle(NSWindowToolbarStyle::Unified);
}
