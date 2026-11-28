//! Ghostty's desktop notifications and bell on Windows 7 and later.
//!
//! A notification is a balloon from a notification-area icon
//! (`Shell_NotifyIconW` with `NIF_INFO`): Windows 7 shows the balloon itself,
//! Windows 10 and 11 turn it into a toast and keep it in the Action Center.
//! The icon exists only while a notification is outstanding, as Ghostty
//! tracks them per surface: it goes when that surface gets the focus, when
//! the notification is clicked (which shows the surface), after three
//! seconds when the surface had the focus (Ghostty's `focused_timeout_ms`),
//! and with its window. One icon per window; a new notification replaces
//! the balloon. Windows 10 keeps each toast in the Action Center after the
//! icon goes, so a withdrawn notification's toast is removed there too
//! (`toast_history`). Nothing runs while no notification is shown.
//!
//! The bell's `attention` flashes the taskbar button until the window is
//! activated (`FlashWindowEx`), and `system` plays the default beep.
// Win32 struct sizes, and the low word of the icon callback's event.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
use core::cell::Cell;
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
/// Withdraws a notification sent while its surface had the focus.
pub(crate) const EXPIRE_TIMER: usize = 0x5752;
/// Enter or Space on the focused icon (`shellapi.h`, `NOTIFYICON_VERSION_4`).
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
/// Ghostty (as macOS): a notification sent to a focused surface expires
/// after three seconds.
const FOCUSED_TIMEOUT_MS: u32 = 3_000;
const ICON_ID: u32 = 1;
/// Toasts remembered for withdrawal; the oldest goes first (Ghostty keeps 64
/// per surface; Voyager7 shows one balloon per window at a time).
const SHOWN_MAX: usize = 16;

/// One window's notification icon.
#[derive(Debug, Default)]
pub(crate) struct Tray {
    /// The surface whose notification the icon carries; None: no icon.
    surface: Cell<Option<u64>>,
    /// The icon's small and large images, destroyed with it.
    icons: Cell<[usize; 2]>,
    /// A notification the user clicked: show this surface.
    clicked: Cell<Option<u64>>,
    /// Notifications shown and not withdrawn yet: surface, title, body.
    shown:
        core::cell::RefCell<alloc::vec::Vec<(u64, alloc::string::String, alloc::string::String)>>,
    /// The focused surface whose notification `EXPIRE_TIMER` withdraws.
    expiring: Cell<Option<u64>>,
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
        if self.surface.get().is_none() {
            // SAFETY: Plain metric queries.
            let (small, large) =
                unsafe { (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CXICON)) };
            self.icons.set([icon(small) as usize, icon(large) as usize]);
            if !self.add(window) {
                crate::debug("Voyager7: the notification icon could not be added\n");
                self.remove(window);
                return;
            }
        }
        self.surface.set(Some(surface));
        let evicted = {
            let mut shown = self.shown.borrow_mut();
            shown.push((surface, title.into(), body.into()));
            (shown.len() > SHOWN_MAX).then(|| shown.remove(0))
        };
        if let Some((_, title, body)) = evicted {
            crate::toast_history::remove(&title, &body);
        }
        let mut data = self.data(window, NIF_INFO | NIF_TIP);
        copy(&mut data.szTip, title);
        copy(&mut data.szInfoTitle, title);
        copy(&mut data.szInfo, body);
        data.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON;
        // SAFETY: A complete struct for the icon added above; the timer
        // belongs to this thread's live window.
        unsafe {
            if Shell_NotifyIconW(NIM_MODIFY, &raw const data) == 0 {
                crate::debug("Voyager7: the notification could not be shown\n");
            }
            if focused {
                self.expiring.set(Some(surface));
                SetTimer(window, EXPIRE_TIMER, FOCUSED_TIMEOUT_MS, None);
            } else {
                self.expiring.set(None);
                KillTimer(window, EXPIRE_TIMER);
            }
        }
    }
    /// Withdraw the notifications of the surfaces `keep` rejects: their
    /// toasts, and the icon when it carries one of them.
    pub(crate) fn withdraw_if(&self, window: HWND, keep: impl Fn(u64) -> bool) {
        let gone: alloc::vec::Vec<_> = self
            .shown
            .borrow_mut()
            .extract_if(.., |(surface, _, _)| !keep(*surface))
            .collect();
        for (_, title, body) in &gone {
            crate::toast_history::remove(title, body);
        }
        if self.surface.get().is_some_and(|s| !keep(s)) {
            self.remove(window);
        }
    }
    /// Withdraw `surface`'s notifications; None withdraws all of them.
    pub(crate) fn withdraw(&self, window: HWND, surface: Option<u64>) {
        self.withdraw_if(window, |s| surface.is_some_and(|w| w != s));
    }
    /// Whether any notification may still be shown.
    pub(crate) fn any(&self) -> bool {
        self.surface.get().is_some() || !self.shown.borrow().is_empty()
    }
    /// The focused surface's notification expired.
    pub(crate) fn expire(&self, window: HWND) {
        // SAFETY: This window's own one-shot timer.
        unsafe { KillTimer(window, EXPIRE_TIMER) };
        if let Some(surface) = self.expiring.take() {
            self.withdraw(window, Some(surface));
        }
    }
    /// Delete the icon.
    fn remove(&self, window: HWND) {
        if self.surface.take().is_some() {
            let data = self.data(window, 0);
            // SAFETY: Deleting this window's own icon; a missing one fails harmlessly.
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &raw const data);
            }
        }
        self.expiring.set(None);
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
    /// The icon's callback: a click on the balloon or the icon shows its
    /// surface and withdraws the notification.
    pub(crate) fn message(&self, window: HWND, long: isize) {
        let event = (long as usize & 0xFFFF) as u32;
        if matches!(event, NIN_BALLOONUSERCLICK | NIN_SELECT | NIN_KEYSELECT)
            && let Some(surface) = self.surface.get()
        {
            self.clicked.set(Some(surface));
            self.withdraw(window, Some(surface));
        }
    }
    /// Explorer restarted: the notification area lost the icon.
    pub(crate) fn taskbar_created(&self, window: HWND) {
        if self.surface.get().is_some() && !self.add(window) {
            self.remove(window);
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
