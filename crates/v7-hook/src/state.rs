//! Bounded session state keyed by validated buffer identity, never raw handle bits.
/// Identity assigned by the agent after validating an actual screen buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Input,
    Output(u64),
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    process: u32,
    handle: u64,
    target: Target,
    valid: bool,
}
const EMPTY: Entry = Entry {
    process: 0,
    handle: 0,
    target: Target::Other,
    valid: false,
};

#[derive(Clone, Copy, Debug)]
struct BufferMode {
    identity: u64,
    vt: bool,
    valid: bool,
}
const EMPTY_BUFFER: BufferMode = BufferMode {
    identity: 0,
    vt: false,
    valid: false,
};

/// Table overflow is an explicit fallback; live mode state is never evicted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Full,
    UnknownHandle,
}

/// The adapter serializes registration, writes, duplication, close and mode changes.
#[derive(Debug)]
pub struct State<const N: usize> {
    entries: [Entry; N],
    buffers: [BufferMode; N],
}
impl<const N: usize> Default for State<N> {
    fn default() -> Self {
        Self::new()
    }
}
impl<const N: usize> State<N> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: [EMPTY; N],
            buffers: [EMPTY_BUFFER; N],
        }
    }

    /// Register a newly validated handle. Replacement invalidates a reused numeric value.
    /// Output identities are shared by aliases and inherited handles in different processes.
    /// # Errors
    /// Returns `Full` when no entry can be safely replaced.
    pub fn register(&mut self, process: u32, handle: u64, target: Target) -> Result<(), Error> {
        let mode = self
            .buffers
            .iter()
            .find(|buffer| buffer.valid && target == Target::Output(buffer.identity))
            .is_some_and(|buffer| buffer.vt);
        let index = self
            .entries
            .iter()
            .position(|entry| entry.valid && entry.process == process && entry.handle == handle)
            .or_else(|| self.entries.iter().position(|entry| !entry.valid))
            .ok_or(Error::Full)?;
        self.invalidate(process, handle);
        if let Target::Output(identity) = target
            && !self
                .buffers
                .iter()
                .any(|buffer| buffer.valid && buffer.identity == identity)
        {
            let buffer = self
                .buffers
                .iter_mut()
                .find(|buffer| !buffer.valid)
                .ok_or(Error::Full)?;
            *buffer = BufferMode {
                identity,
                vt: mode,
                valid: true,
            };
        }
        let entry = self.entries.get_mut(index).ok_or(Error::Full)?;
        *entry = Entry {
            process,
            handle,
            target,
            valid: true,
        };
        Ok(())
    }

    /// Invalidate before calling `CloseHandle`, including a failed close or duplicate-close.
    pub fn invalidate(&mut self, process: u32, handle: u64) {
        for entry in &mut self.entries {
            if entry.process == process && entry.handle == handle {
                entry.valid = false;
            }
        }
        for buffer in &mut self.buffers {
            if !buffer.valid {
                continue;
            }
            if !self
                .entries
                .iter()
                .any(|entry| entry.valid && entry.target == Target::Output(buffer.identity))
            {
                buffer.valid = false;
            }
        }
    }

    /// Invalidate both ends of a standard-handle change before validating the new handle.
    pub fn standard_changed(&mut self, process: u32, previous: u64, replacement: u64) {
        self.invalidate(process, previous);
        self.invalidate(process, replacement);
    }

    /// Derive the native mode to pass to conhost. Input bit 4 remains echo input.
    /// This does not commit state: the native `SetConsoleMode` call must succeed first.
    /// # Errors
    /// Returns `UnknownHandle` unless the adapter has validated this handle.
    pub fn native_mode(&self, process: u32, handle: u64, requested: u32) -> Result<u32, Error> {
        let entry = self.find(process, handle)?;
        Ok(if matches!(entry.target, Target::Output(_)) {
            requested & !4
        } else {
            requested
        })
    }

    /// Commit only after successful native mode setting; aliases observe the same VT mode.
    /// # Errors
    /// Returns `UnknownHandle` for invalidated or unvalidated handles.
    pub fn commit_mode(&mut self, process: u32, handle: u64, requested: u32) -> Result<(), Error> {
        let target = self.find(process, handle)?.target;
        if let Target::Output(identity) = target {
            let buffer = self
                .buffers
                .iter_mut()
                .find(|buffer| buffer.valid && buffer.identity == identity)
                .ok_or(Error::UnknownHandle)?;
            buffer.vt = requested & 4 != 0;
        }
        Ok(())
    }

    /// Restore virtual output mode onto a successful native mode query.
    /// # Errors
    /// Returns `UnknownHandle` for stale handles; the adapter must probe again.
    pub fn reported_mode(&self, process: u32, handle: u64, native: u32) -> Result<u32, Error> {
        let entry = self.find(process, handle)?;
        let vt = match entry.target {
            Target::Output(identity) => self
                .buffers
                .iter()
                .any(|buffer| buffer.valid && buffer.identity == identity && buffer.vt),
            _ => false,
        };
        Ok(if vt { native | 4 } else { native })
    }

    /// Return a previously validated identity without probing the operating system again.
    /// # Errors
    /// Returns `UnknownHandle` for stale or unregistered values.
    pub fn target(&self, process: u32, handle: u64) -> Result<Target, Error> {
        self.find(process, handle).map(|entry| entry.target)
    }

    fn find(&self, process: u32, handle: u64) -> Result<&Entry, Error> {
        self.entries
            .iter()
            .find(|entry| entry.valid && entry.process == process && entry.handle == handle)
            .ok_or(Error::UnknownHandle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn echo_input_is_never_masked() {
        let mut state = State::<4>::new();
        state.register(1, 3, Target::Input).unwrap();
        assert_eq!(state.native_mode(1, 3, 7), Ok(7));
        state.commit_mode(1, 3, 7).unwrap();
        assert_eq!(state.reported_mode(1, 3, 7), Ok(7));
    }
    #[test]
    fn aliases_inherited_handles_and_other_buffers() {
        let mut state = State::<4>::new();
        state.register(1, 7, Target::Output(1)).unwrap();
        state.register(1, 11, Target::Output(2)).unwrap();
        state.commit_mode(1, 7, 7).unwrap();
        state.register(2, 7, Target::Output(1)).unwrap();
        assert_eq!(state.reported_mode(2, 7, 3), Ok(7));
        assert_eq!(state.reported_mode(1, 11, 3), Ok(3));
        assert_eq!(state.native_mode(2, 7, 7), Ok(3));
        state.commit_mode(2, 7, 3).unwrap();
        assert_eq!(state.reported_mode(1, 7, 3), Ok(3));
    }
    #[test]
    fn reuse_and_standard_changes_invalidate_validation() {
        let mut state = State::<2>::new();
        state.register(1, 7, Target::Output(1)).unwrap();
        state.commit_mode(1, 7, 7).unwrap();
        state.invalidate(1, 7);
        state.register(1, 7, Target::Other).unwrap();
        assert_eq!(state.reported_mode(1, 7, 0), Ok(0));
        state.standard_changed(1, 7, 11);
        assert_eq!(state.native_mode(1, 7, 7), Err(Error::UnknownHandle));
    }
    #[test]
    fn revalidation_preserves_buffer_mode() {
        let mut state = State::<1>::new();
        state.register(1, 7, Target::Output(1)).unwrap();
        state.commit_mode(1, 7, 7).unwrap();
        state.register(1, 7, Target::Output(1)).unwrap();
        assert_eq!(state.reported_mode(1, 7, 3), Ok(7));
        state.invalidate(1, 7);
        state.register(1, 7, Target::Output(2)).unwrap();
        assert_eq!(state.reported_mode(1, 7, 3), Ok(3));
    }
    #[test]
    fn exhaustion_does_not_evict_vt_state() {
        let mut state = State::<1>::new();
        state.register(1, 7, Target::Output(1)).unwrap();
        state.commit_mode(1, 7, 7).unwrap();
        assert_eq!(state.register(1, 11, Target::Output(2)), Err(Error::Full));
        assert_eq!(state.reported_mode(1, 7, 3), Ok(7));
    }
}
