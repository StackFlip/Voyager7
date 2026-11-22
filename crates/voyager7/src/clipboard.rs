//! Application clipboard consent policy, separate from user copy/paste actions.
use crate::platform;
use alloc::vec::Vec;
#[derive(Debug)]
pub struct Clipboard {
    pub owner: *mut core::ffi::c_void,
    pub settings: v7_core::interaction::Interaction,
    pub notifications: v7_core::notifications::Notifications,
}
fn allowed(policy: &str, read: bool) -> bool {
    policy == "allow" || (policy == "ask" && platform::confirm_clipboard(read))
}
impl v7_vt::clipboard::Clipboard for Clipboard {
    fn write(&mut self, text: &[u8]) -> bool {
        if !allowed(&self.settings.clipboard_write, false) {
            return false;
        }
        let Ok(text) = core::str::from_utf8(text) else {
            return false;
        };
        if platform::set_clipboard_owner(self.owner, text).is_err() {
            return false;
        }
        // Ghostty toasts every standard-clipboard write, OSC 52 included.
        let toast = if text.is_empty() {
            v7_core::notifications::Toast::Cleared
        } else {
            v7_core::notifications::Toast::Copied
        };
        if let Some(message) = self.notifications.toast(toast) {
            platform::toast(self.owner, message);
        }
        true
    }
    fn read(&mut self) -> Option<Vec<u8>> {
        if !allowed(&self.settings.clipboard_read, true) {
            return None;
        }
        platform::clipboard_bytes().ok()
    }
}
