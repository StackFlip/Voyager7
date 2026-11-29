//! Ghostty's desktop notifications and bell on Windows 7 and later.
//!
//! A notification is a balloon from a notification-area icon
//! (`Shell_NotifyIconW` with `NIF_INFO`): Windows 7 shows the balloon itself,
//! Windows 10 and 11 turn each one into a toast and keep it in the Action
//! Center. Each window tracks them per surface as Ghostty's GTK surface does
//! (`v7_core::desktop_notifications`: up to 64 per surface, the same text
//! replaces its earlier one, a full surface drops its first). All of a
//! surface's go when it gets the focus, when one of them is clicked (which
//! shows the surface), and when it closes or leaves the window; one sent to
//! a focused surface goes after three seconds. Withdrawing one removes its
//! toast from the Action Center (`toast_history`).
//!
//! One icon per window, there while any notification is tracked. Windows 7
//! shows one balloon per icon: a new notification replaces the balloon, and
//! when the notification the balloon shows is withdrawn the balloon goes
//! while the icon stays for the others (its tooltip and a click on it are
//! the newest one's). Nothing runs while no notification is shown.
//!
//! The bell's `attention` flashes the taskbar button until the window is
//! activated (`FlashWindowEx`), and `system` plays the default beep.
// Win32 struct sizes, and the low word of the icon callback's event.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
use core::cell::{Cell, RefCell};
use v7_core::desktop_notifications::{Notification, Notifications};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_LARGE_ICON, NIIF_USER, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NIM_SETVERSION, NIN_BALLOONUSERCLICK, NIN_SELECT, NOTIFYICON_VERSION_4,
    NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, GetSystemMetrics, HICON, IMAGE_ICON, KillTimer, LoadImageW, SM_CXICON,
    SM_CXSMICON, SetTimer,
};

/// The icon's callback message.
pub(crate) const WM_TRAY: u32 = 0x8063;
/// Withdraws notifications sent while their surface had the focus.
pub(crate) const EXPIRE_TIMER: usize = 0x5752;
/// Enter or Space on the focused icon (`shellapi.h`, `NOTIFYICON_VERSION_4`).
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const ICON_ID: u32 = 1;

/// One window's notification icon and the notifications it carries.
#[derive(Debug, Default)]
pub(crate) struct Tray {
    notes: RefCell<Notifications>,
    /// The icon was added.
    shown: Cell<bool>,
    /// The icon's small and large images, destroyed with it.
    icons: Cell<[usize; 2]>,
    /// The notification the balloon shows (its sequence), until withdrawn.
    balloon: Cell<Option<u64>>,
    /// A notification the user clicked: show this surface.
    clicked: Cell<Option<u64>>,
}

fn copy(target: &mut [u16], text: &str) {
    let room = target.len().saturating_sub(1);
    let mut length = 0;
    for (slot, unit) in target.iter_mut().zip(text.encode_utf16().take(room)) {
        *slot = unit;
        length += 1;
    }
    // Never end on half a surrogate pair.
    if length > 0
        && target
            .get(length - 1)
            .is_some_and(|u| (0xD800..0xDC00).contains(u))
    {
        length -= 1;
    }
    if let Some(end) = target.get_mut(length) {
        *end = 0;
    }
}

fn icon(size: i32) -> HICON {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    // SAFETY: Integer resource 1 of this process's own executable.
    unsafe {
        LoadImageW(
            GetModuleHandleW(core::ptr::null()),
            core::ptr::without_provenance::<u16>(1),
            IMAGE_ICON,
            size,
            size,
            0,
        )
    }
}

impl Tray {
    fn data(&self, window: HWND, flags: u32) -> NOTIFYICONDATAW {
        let [small, large] = self.icons.get();
        NOTIFYICONDATAW {
            cbSize: core::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: ICON_ID,
            uFlags: flags,
            uCallbackMessage: WM_TRAY,
            hIcon: small as HICON,
            hBalloonIcon: large as HICON,
            // SAFETY: Every other field of the plain C struct may be zero.
            ..unsafe { core::mem::zeroed() }
        }
    }
    /// Add the icon (again), without a balloon.
    fn add(&self, window: HWND) -> bool {
        let mut data = self.data(window, NIF_MESSAGE | NIF_ICON | NIF_TIP);
        copy(&mut data.szTip, "Voyager7");
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        // SAFETY: A complete struct for this thread's live window.
        unsafe {
            Shell_NotifyIconW(NIM_ADD, &raw const data) != 0
                && Shell_NotifyIconW(NIM_SETVERSION, &raw const data) != 0
        }
    }
    /// Show `title` and `body` for `surface`. `focused`: it has the focus,
    /// so the notification goes again after three seconds.
    pub(crate) fn show(&self, window: HWND, surface: u64, title: &str, body: &str, focused: bool) {
        let sent = self.notes.borrow_mut().send(
            surface,
            title,
            body,
            focused,
            crate::fonts::milliseconds(),
        );
        // Their toasts go; a replaced one's text is the new one's, which has
        // no toast yet.
        if let Some(old) = &sent.replaced {
            self.forget(old, 1);
        }
        if let Some(old) = &sent.evicted {
            self.forget(old, 0);
        }
        if !self.shown.get() {
            // SAFETY: Plain metric queries.
            let (small, large) =
                unsafe { (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CXICON)) };
            self.icons.set([icon(small) as usize, icon(large) as usize]);
            if !self.add(window) {
                crate::debug("Voyager7: the notification icon could not be added\n");
                self.withdraw(window, None);
                return;
            }
            self.shown.set(true);
        }
        let mut data = self.data(window, NIF_INFO | NIF_TIP);
        copy(&mut data.szTip, title);
        copy(&mut data.szInfoTitle, title);
        copy(&mut data.szInfo, body);
        data.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON;
        // SAFETY: A complete struct for the icon added above.
        if unsafe { Shell_NotifyIconW(NIM_MODIFY, &raw const data) } == 0 {
            crate::debug("Voyager7: the notification could not be shown\n");
        }
        self.balloon.set(Some(sent.sequence));
        self.arm(window);
    }
    /// A withdrawn notification's toast leaves the Action Center, unless
    /// `pending` more of the shown ones have its text than have a toast.
    fn forget(&self, gone: &Notification, pending: usize) {
        let keep = self.notes.borrow().same_text(&gone.title, &gone.body);
        crate::toast_history::remove(&gone.title, &gone.body, keep.saturating_sub(pending));
    }
    /// Withdraw the notifications of the surfaces `keep` rejects.
    pub(crate) fn withdraw_if(&self, window: HWND, keep: impl Fn(u64) -> bool) {
        let gone = self.notes.borrow_mut().retain(keep);
        for old in &gone {
            self.forget(old, 0);
        }
        if !gone.is_empty() {
            self.refresh(window);
        }
    }
    /// Withdraw `surface`'s notifications; None withdraws all of them.
    pub(crate) fn withdraw(&self, window: HWND, surface: Option<u64>) {
        self.withdraw_if(window, |s| surface.is_some_and(|w| w != s));
        if surface.is_none() {
            self.remove(window);
        }
    }
    /// Whether any notification may still be shown.
    pub(crate) fn any(&self) -> bool {
        self.shown.get() || !self.notes.borrow().is_empty()
    }
    /// Focused surfaces' notifications whose three seconds are up.
    pub(crate) fn expire(&self, window: HWND) {
        let gone = self.notes.borrow_mut().expire(crate::fonts::milliseconds());
        for old in &gone {
            self.forget(old, 0);
        }
        self.refresh(window);
    }
    /// After a withdrawal: the icon goes with the last notification; the
    /// balloon goes with its own one, and the tooltip names the newest.
    fn refresh(&self, window: HWND) {
        let newest = self.notes.borrow().newest().map(|e| e.title.clone());
        let Some(title) = newest else {
            self.remove(window);
            return;
        };
        if self
            .balloon
            .get()
            .is_some_and(|b| self.notes.borrow().get(b).is_none())
        {
            self.balloon.set(None);
            // An empty text takes the balloon off the screen (Windows 7;
            // later toasts are removed from the Action Center instead).
            let mut data = self.data(window, NIF_INFO | NIF_TIP);
            copy(&mut data.szTip, &title);
            // SAFETY: A complete struct for this window's icon.
            unsafe { Shell_NotifyIconW(NIM_MODIFY, &raw const data) };
        }
        self.arm(window);
    }
    /// Run the expiry timer for the nearest deadline, if any.
    fn arm(&self, window: HWND) {
        let deadline = self.notes.borrow().deadline();
        // SAFETY: This window's own timer.
        unsafe {
            match deadline {
                Some(at) => {
                    let wait = at
                        .saturating_sub(crate::fonts::milliseconds())
                        .clamp(1, 0x7FFF_FFFF);
                    SetTimer(window, EXPIRE_TIMER, wait as u32, None);
                }
                None => {
                    KillTimer(window, EXPIRE_TIMER);
                }
            }
        }
    }
    /// Delete the icon.
    fn remove(&self, window: HWND) {
        if self.shown.take() {
            let data = self.data(window, 0);
            // SAFETY: Deleting this window's own icon; a missing one fails harmlessly.
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &raw const data);
            }
        }
        self.balloon.set(None);
        // SAFETY: The timer is this window's; the images are ours.
        unsafe {
            KillTimer(window, EXPIRE_TIMER);
            for image in self.icons.replace([0; 2]) {
                if image != 0 {
                    DestroyIcon(image as HICON);
                }
            }
        }
    }
    /// The icon's callback: a click on a notification or on the icon shows
    /// its surface and withdraws that surface's notifications.
    pub(crate) fn message(&self, window: HWND, long: isize) {
        let event = (long as usize & 0xFFFF) as u32;
        let surface = match event {
            NIN_BALLOONUSERCLICK => self.clicked_balloon(),
            NIN_SELECT | NIN_KEYSELECT => self.notes.borrow().newest().map(|e| e.surface),
            _ => None,
        };
        if let Some(surface) = surface {
            self.clicked.set(Some(surface));
            self.withdraw(window, Some(surface));
        }
    }
    /// The surface of the notification the user clicked. Windows doesn't say
    /// which: a clicked Windows 10 toast has left the Action Center, so it is
    /// the newest one without a toast; else the balloon's, else the newest.
    fn clicked_balloon(&self) -> Option<u64> {
        let notes = self.notes.borrow();
        let mut entries: alloc::vec::Vec<&Notification> = notes.iter().collect();
        entries.sort_by_key(|e| core::cmp::Reverse(e.sequence));
        let texts: alloc::vec::Vec<_> = entries
            .iter()
            .map(|e| (e.title.as_str(), e.body.as_str()))
            .collect();
        let gone = crate::toast_history::present(&texts).and_then(|present| {
            entries
                .iter()
                .zip(present)
                .find(|(_, has_toast)| !has_toast)
                .map(|(e, _)| e.surface)
        });
        gone.or_else(|| {
            self.balloon
                .get()
                .and_then(|b| notes.get(b))
                .map(|e| e.surface)
        })
        .or_else(|| entries.first().map(|e| e.surface))
    }
    /// Explorer restarted: the notification area lost the icon.
    pub(crate) fn taskbar_created(&self, window: HWND) {
        if self.shown.get() && !self.add(window) {
            self.withdraw(window, None);
        }
    }
    pub(crate) fn take_clicked(&self) -> Option<u64> {
        self.clicked.take()
    }
}

/// The registered `TaskbarCreated` message Explorer broadcasts on start.
pub(crate) fn taskbar_created_message() -> u32 {
    use core::sync::atomic::{AtomicU32, Ordering};
    static MESSAGE: AtomicU32 = AtomicU32::new(0);
    let known = MESSAGE.load(Ordering::Relaxed);
    if known != 0 {
        return known;
    }
    // SAFETY: A static NUL-terminated name.
    let registered = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW(windows_sys::w!(
            "TaskbarCreated"
        ))
    };
    MESSAGE.store(registered, Ordering::Relaxed);
    registered
}

/// The bell's `attention`: flash the taskbar button until the window is
/// activated. Nothing while it is the foreground window (GTK's
/// `isActive` check).
pub(crate) fn attention(window: HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FLASHW_TIMERNOFG, FLASHW_TRAY, FLASHWINFO, FlashWindowEx, GetForegroundWindow,
    };
    // SAFETY: Scalar query and a flash request for this thread's live window.
    unsafe {
        if GetForegroundWindow() == window {
            return;
        }
        let info = FLASHWINFO {
            cbSize: core::mem::size_of::<FLASHWINFO>() as u32,
            hwnd: window,
            dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG,
            uCount: 0,
            dwTimeout: 0,
        };
        FlashWindowEx(&raw const info);
    }
}

/// The bell's `system`: Windows' default beep (the "Default Beep" sound).
pub(crate) fn beep() {
    // SAFETY: No preconditions; MB_OK is the default sound.
    unsafe {
        windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(0);
    }
}
