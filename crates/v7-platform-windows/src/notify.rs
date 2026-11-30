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
//! One icon per window, there while any notification is tracked; its
//! tooltip and a click on it are the newest one's. An icon shows one balloon
//! at a time. Windows 10 files a balloon's toast in the Action Center only
//! when it leaves the screen by itself or is clicked: one cut short by the
//! next balloon is lost. So there the next notification waits for the
//! balloon on screen to go (`NIN_BALLOONTIMEOUT`, about six seconds), and
//! one withdrawn while waiting is never shown. Windows 7 has no Action
//! Center: a new notification replaces the balloon at once. When the
//! notification a balloon shows is withdrawn, the balloon goes and the icon
//! stays for the others. Nothing runs while no notification is shown.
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
    NIM_MODIFY, NIM_SETVERSION, NIN_BALLOONHIDE, NIN_BALLOONSHOW, NIN_BALLOONTIMEOUT,
    NIN_BALLOONUSERCLICK, NIN_SELECT, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, GetSystemMetrics, HICON, IMAGE_ICON, KillTimer, LoadImageW, SM_CXICON,
    SM_CXSMICON, SetTimer,
};

/// The icon's callback message.
pub(crate) const WM_TRAY: u32 = 0x8063;
/// Withdraws notifications sent while their surface had the focus.
pub(crate) const EXPIRE_TIMER: usize = 0x5752;
/// Shows the next waiting notification if Windows never said the balloon
/// on screen went.
pub(crate) const QUEUE_TIMER: usize = 0x5753;
/// Longer than a Windows 10 balloon toast stays (about six seconds).
const QUEUE_FALLBACK_MS: u32 = 15_000;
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
    /// The last notification given a balloon; later ones wait their turn.
    last_shown: Cell<u64>,
    /// Windows said a balloon is on the screen (`NIN_BALLOONSHOW`) and not
    /// yet that it went (Windows 10 and later only).
    on_screen: Cell<bool>,
    /// A balloon was asked for and Windows hasn't said it is showing yet.
    asked: Cell<bool>,
    /// A notification the user clicked: show this surface.
    clicked: Cell<Option<u64>>,
    /// The bell sound MCI has open for this window (`bell-audio-path`).
    sound: RefCell<alloc::string::String>,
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
        if self.busy() {
            // Its turn comes when the balloon on screen goes; meanwhile the
            // tooltip names it.
            let mut data = self.data(window, NIF_TIP);
            copy(&mut data.szTip, title);
            // SAFETY: A complete struct for the icon added above.
            unsafe { Shell_NotifyIconW(NIM_MODIFY, &raw const data) };
        } else {
            self.display(window, sent.sequence);
        }
        self.arm(window);
    }
    /// Give notification `sequence` the balloon.
    fn display(&self, window: HWND, sequence: u64) {
        let notes = self.notes.borrow();
        let Some(entry) = notes.get(sequence) else {
            return;
        };
        let mut data = self.data(window, NIF_INFO | NIF_TIP);
        copy(&mut data.szTip, &entry.title);
        copy(&mut data.szInfoTitle, &entry.title);
        copy(&mut data.szInfo, &entry.body);
        data.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON;
        // SAFETY: A complete struct for this window's icon; the timer is
        // this window's own.
        unsafe {
            if Shell_NotifyIconW(NIM_MODIFY, &raw const data) == 0 {
                crate::debug("Voyager7: the notification could not be shown\n");
            }
            if crate::toast_history::available() {
                self.asked.set(true);
                SetTimer(window, QUEUE_TIMER, QUEUE_FALLBACK_MS, None);
            }
        }
        self.balloon.set(Some(sequence));
        self.last_shown.set(sequence);
    }
    /// A balloon is on the screen or on its way: the next one waits
    /// (Windows 10 and later).
    fn busy(&self) -> bool {
        (self.on_screen.get() || self.asked.get()) && crate::toast_history::available()
    }
    /// Windows never said the balloon went: show the next one anyway.
    pub(crate) fn queue_timeout(&self, window: HWND) {
        self.on_screen.set(false);
        self.asked.set(false);
        self.next(window);
    }
    /// The oldest waiting notification gets the balloon, when it's free.
    fn next(&self, window: HWND) {
        if self.busy() {
            return;
        }
        // SAFETY: This window's own timer.
        unsafe { KillTimer(window, QUEUE_TIMER) };
        let last = self.last_shown.get();
        let next = self
            .notes
            .borrow()
            .iter()
            .map(|e| e.sequence)
            .filter(|&s| s > last)
            .min();
        if let Some(sequence) = next {
            self.display(window, sequence);
        }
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
        self.on_screen.set(false);
        self.asked.set(false);
        // SAFETY: The timers are this window's; the images are ours.
        unsafe {
            KillTimer(window, EXPIRE_TIMER);
            KillTimer(window, QUEUE_TIMER);
            for image in self.icons.replace([0; 2]) {
                if image != 0 {
                    DestroyIcon(image as HICON);
                }
            }
        }
    }
    /// The icon's callback: a click on a notification or on the icon shows
    /// its surface and withdraws that surface's notifications. A balloon
    /// leaving the screen lets the next one show.
    pub(crate) fn message(&self, window: HWND, long: isize) {
        let event = (long as usize & 0xFFFF) as u32;
        match event {
            NIN_BALLOONSHOW => {
                self.on_screen.set(true);
                self.asked.set(false);
            }
            NIN_BALLOONTIMEOUT | NIN_BALLOONHIDE | NIN_BALLOONUSERCLICK => {
                self.on_screen.set(false);
            }
            _ => {}
        }
        let surface = match event {
            NIN_BALLOONUSERCLICK => self.clicked_balloon(),
            NIN_SELECT | NIN_KEYSELECT => self.notes.borrow().newest().map(|e| e.surface),
            _ => None,
        };
        if let Some(surface) = surface {
            self.clicked.set(Some(surface));
            self.withdraw(window, Some(surface));
        }
        if self.shown.get() {
            self.next(window);
        }
    }
    /// The surface of the notification the user clicked. Windows doesn't say
    /// which: a clicked Windows 10 toast has left the Action Center, so it is
    /// the newest one shown without a toast; else the balloon's, else the
    /// newest.
    fn clicked_balloon(&self) -> Option<u64> {
        let notes = self.notes.borrow();
        let last = self.last_shown.get();
        let mut entries: alloc::vec::Vec<&Notification> =
            notes.iter().filter(|e| e.sequence <= last).collect();
        v7_core::sort::by_key(&mut entries, |e| core::cmp::Reverse(e.sequence));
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

impl Tray {
    /// The bell's `audio`: play `path` (a leading `?` marks it optional) at
    /// `volume` thousandths of the system volume, as GTK plays
    /// `bell-audio-path` (`media.playBell`). MCI's `DirectShow` device plays
    /// WAV, MP3 and WMA; the file stays open until it changes or the window
    /// goes. winmm is loaded on the first bell.
    pub(crate) fn play(&self, window: HWND, path: &str, volume: u32) {
        let (path, optional) = path.strip_prefix('?').map_or((path, false), |p| (p, true));
        let alias = alloc::format!("v7bell{:x}", window as usize);
        if self.sound.borrow().as_str() != path {
            self.close_sound(window);
            if mci(&alloc::format!(
                "open \"{path}\" type mpegvideo alias {alias}"
            )) != 0
            {
                if !optional {
                    crate::debug("Voyager7: bell-audio-path could not be opened\n");
                }
                return;
            }
            self.sound.replace(path.into());
        }
        mci(&alloc::format!("setaudio {alias} volume to {volume}"));
        mci(&alloc::format!("play {alias} from 0"));
    }
    /// Close the bell sound, if one is open.
    pub(crate) fn close_sound(&self, window: HWND) {
        if !self.sound.take().is_empty() {
            mci(&alloc::format!("close v7bell{:x}", window as usize));
        }
    }
}

/// `mciSendStringW` from winmm, loaded once; nonzero is an error.
fn mci(command: &str) -> u32 {
    use core::sync::atomic::{AtomicUsize, Ordering};
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    type Send = unsafe extern "system" fn(*const u16, *mut u16, u32, HWND) -> u32;
    // 0: not tried; 1: missing; else the function.
    static SEND: AtomicUsize = AtomicUsize::new(0);
    if SEND.load(Ordering::Relaxed) == 0 {
        // SAFETY: A system DLL loaded for the process lifetime and its
        // export with the documented signature.
        let found = unsafe {
            let module = LoadLibraryW(windows_sys::w!("winmm.dll"));
            if module.is_null() {
                None
            } else {
                GetProcAddress(module, c"mciSendStringW".as_ptr().cast())
            }
        };
        SEND.store(found.map_or(1, |f| f as usize), Ordering::Relaxed);
    }
    let send = SEND.load(Ordering::Relaxed);
    if send == 1 {
        return u32::MAX;
    }
    // SAFETY: Stored above from mciSendStringW's address.
    let send: Send = unsafe { core::mem::transmute::<usize, Send>(send) };
    let wide: alloc::vec::Vec<u16> = command.encode_utf16().chain(Some(0)).collect();
    // SAFETY: A terminated command; no return buffer or callback window.
    unsafe {
        send(
            wide.as_ptr(),
            core::ptr::null_mut(),
            0,
            core::ptr::null_mut(),
        )
    }
}

/// The bell's `system`: Windows' default beep (the "Default Beep" sound).
pub(crate) fn beep() {
    // SAFETY: No preconditions; MB_OK is the default sound.
    unsafe {
        windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(0);
    }
}
