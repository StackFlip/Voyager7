//! A native read the console moved under is retried on a later tick, never fatal.
//!
//! The call lock stops only producers the hook reaches. Programs it does not
//! reach, such as Git Bash and its MSYS children or a WOW64 child, write to the
//! console while the agent holds the lock, so `read` can see the buffer move on
//! every attempt while such a program streams output. The agent then keeps its
//! previous frame and reads again later, as `reconcile` always has.

/// `ERROR_RETRY`: the console moved while it was read.
pub(super) const MOVED: u32 = 1237;

/// `Ok(None)` when the console moved under the read; other errors stay errors.
pub(super) fn settled<T>(result: Result<T, u32>) -> Result<Option<T>, u32> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(MOVED) => Ok(None),
        Err(error) => Err(error),
    }
}

/// How the agent answers a host pause barrier after its capture attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Paused {
    /// The host may reflow: VT owns the console.
    pub(super) vt: bool,
    /// The capture did not happen: the next acquisition repaints in full.
    pub(super) reseed: bool,
}

/// `capture` is None for a VT-owned console, which is not read.
pub(super) fn paused(capture: Option<Result<bool, u32>>) -> Result<Paused, u32> {
    let Some(capture) = capture else {
        return Ok(Paused {
            vt: true,
            reseed: false,
        });
    };
    Ok(Paused {
        vt: false,
        reseed: settled(capture)?.is_none(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_console_moving_under_the_read_is_retried_later() {
        assert_eq!(settled::<bool>(Err(MOVED)), Ok(None));
        assert_eq!(settled(Ok(true)), Ok(Some(true)));
        assert_eq!(settled::<bool>(Err(87)), Err(87));
        assert_eq!(settled::<bool>(Err(109)), Err(109));
    }

    #[test]
    fn a_resize_barrier_is_answered_while_an_unhooked_program_streams() {
        // Git Bash `yes` scrolled the console during every read of the capture.
        assert_eq!(
            paused(Some(Err(MOVED))),
            Ok(Paused {
                vt: false,
                reseed: true
            })
        );
        assert_eq!(
            paused(Some(Ok(true))),
            Ok(Paused {
                vt: false,
                reseed: false
            })
        );
        assert_eq!(
            paused(None),
            Ok(Paused {
                vt: true,
                reseed: false
            })
        );
        // A broken console or pipe still ends the session.
        assert_eq!(paused(Some(Err(6))), Err(6));
    }
}
