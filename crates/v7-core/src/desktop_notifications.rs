//! One window's desktop notifications, tracked per surface as Ghostty's GTK
//! `desktop_notifications.zig` tracks them.
//!
//! - Each surface keeps up to [`LIMIT`] notifications. When full, its first
//!   entry is evicted (withdrawn) for the new one.
//! - A notification is known by its title and body (Ghostty hashes the two
//!   as one text). Sending the same text again on the same surface replaces
//!   that entry: the old one is withdrawn and the new one goes to the end.
//!   Removal swaps the last entry into the gap, as Zig's `swapRemove` does,
//!   so "first" is Ghostty's order, not always the oldest.
//! - One sent while its surface had the focus expires after
//!   [`FOCUSED_TIMEOUT_MS`], each on its own timer; replacing it resets it.
//! - A surface's notifications all go when it gets the focus or closes
//!   (the caller asks with [`Notifications::clear`]). Dismissals on the
//!   desktop side are not reported, so those entries stay until then.
//!
//! The window level adds what one Windows notification-area icon needs: the
//! newest notification across surfaces, the nearest deadline, and how many
//! entries share a text (their toasts can only be found by text).
extern crate alloc;
use alloc::{string::String, vec::Vec};

/// Ghostty's `default_limit`, per surface.
pub const LIMIT: usize = 64;
/// Ghostty's `focused_timeout_ms` (as macOS).
pub const FOCUSED_TIMEOUT_MS: u64 = 3_000;

/// A notification shown and not withdrawn yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub surface: u64,
    pub title: String,
    pub body: String,
    /// When it expires: it was sent while its surface had the focus.
    pub expires: Option<u64>,
    /// Order sent in this window; larger is newer.
    pub sequence: u64,
}

impl Notification {
    /// Ghostty's identity: the title and body as one text.
    fn is(&self, title: &str, body: &str) -> bool {
        self.title.len() + self.body.len() == title.len() + body.len()
            && self
                .title
                .bytes()
                .chain(self.body.bytes())
                .eq(title.bytes().chain(body.bytes()))
    }
}

/// What [`Notifications::send`] withdrew to make room, and the new entry's
/// sequence.
#[derive(Debug)]
pub struct Sent {
    /// The same text's earlier entry on this surface.
    pub replaced: Option<Notification>,
    /// The surface's first entry, when it was full.
    pub evicted: Option<Notification>,
    pub sequence: u64,
}

#[derive(Debug)]
struct Surface {
    id: u64,
    items: Vec<Notification>,
}

#[derive(Debug)]
pub struct Notifications {
    surfaces: Vec<Surface>,
    limit: usize,
    sequence: u64,
}

impl Default for Notifications {
    fn default() -> Self {
        Self::with_limit(LIMIT)
    }
}

impl Notifications {
    /// # Panics
    /// When `limit` is zero (Ghostty asserts it).
    #[must_use]
    pub fn with_limit(limit: usize) -> Self {
        assert!(limit > 0);
        Self {
            surfaces: Vec::new(),
            limit,
            sequence: 0,
        }
    }

    /// Track a notification sent at `now`; `focused`: its surface has the
    /// focus, so it expires after [`FOCUSED_TIMEOUT_MS`].
    pub fn send(&mut self, surface: u64, title: &str, body: &str, focused: bool, now: u64) -> Sent {
        self.sequence += 1;
        let entry = Notification {
            surface,
            title: title.into(),
            body: body.into(),
            expires: focused.then(|| now.saturating_add(FOCUSED_TIMEOUT_MS)),
            sequence: self.sequence,
        };
        let index = if let Some(i) = self.surfaces.iter().position(|s| s.id == surface) {
            i
        } else {
            self.surfaces.push(Surface {
                id: surface,
                items: Vec::new(),
            });
            self.surfaces.len() - 1
        };
        let limit = self.limit;
        let mut sent = Sent {
            replaced: None,
            evicted: None,
            sequence: self.sequence,
        };
        if let Some(items) = self.surfaces.get_mut(index).map(|s| &mut s.items) {
            if let Some(i) = items.iter().position(|e| e.is(title, body)) {
                sent.replaced = Some(items.swap_remove(i));
            } else if items.len() >= limit {
                sent.evicted = Some(items.remove(0));
            }
            items.push(entry);
        }
        sent
    }

    /// Withdraw every notification of `surface` (it got the focus or closed).
    pub fn clear(&mut self, surface: u64) -> Vec<Notification> {
        self.retain(|s| s != surface)
    }

    /// Withdraw the notifications of the surfaces `keep` rejects.
    pub fn retain(&mut self, keep: impl Fn(u64) -> bool) -> Vec<Notification> {
        let mut gone = Vec::new();
        self.surfaces.retain_mut(|s| {
            let stays = keep(s.id);
            if !stays {
                gone.append(&mut s.items);
            }
            stays
        });
        gone
    }

    /// Withdraw the focused notifications whose time is up at `now`.
    pub fn expire(&mut self, now: u64) -> Vec<Notification> {
        let mut gone = Vec::new();
        for surface in &mut self.surfaces {
            while let Some(i) = surface
                .items
                .iter()
                .position(|e| e.expires.is_some_and(|t| t <= now))
            {
                gone.push(surface.items.swap_remove(i));
            }
        }
        self.surfaces.retain(|s| !s.items.is_empty());
        gone
    }

    /// The nearest expiry.
    #[must_use]
    pub fn deadline(&self) -> Option<u64> {
        self.iter().filter_map(|e| e.expires).min()
    }

    /// The most recently sent notification still shown.
    #[must_use]
    pub fn newest(&self) -> Option<&Notification> {
        self.iter().max_by_key(|e| e.sequence)
    }

    /// The notification sent as `sequence`, while still shown.
    #[must_use]
    pub fn get(&self, sequence: u64) -> Option<&Notification> {
        self.iter().find(|e| e.sequence == sequence)
    }

    /// How many shown notifications have this text, across surfaces.
    #[must_use]
    pub fn same_text(&self, title: &str, body: &str) -> usize {
        self.iter().filter(|e| e.is(title, body)).count()
    }

    /// One surface's notifications, in Ghostty's order.
    #[must_use]
    pub fn surface(&self, id: u64) -> &[Notification] {
        self.surfaces
            .iter()
            .find(|s| s.id == id)
            .map_or(&[], |s| &s.items)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.surfaces.iter().all(|s| s.items.is_empty())
    }

    pub fn iter(&self) -> impl Iterator<Item = &Notification> {
        self.surfaces.iter().flat_map(|s| s.items.iter())
    }
}
