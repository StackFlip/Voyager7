//! The title a console shows while a shell launched from cmd is at its prompt.
//!
//! cmd titles its console "<shell> - <command>" for as long as a command runs. When
//! that command is itself an interactive shell, the console stays titled with the
//! launch command for the whole nested session, so the tab would never name the
//! directory the user is working in. The foreground shell's own launch command is
//! therefore dropped from the title; anything a shell appends after it (a command
//! the nested shell runs) and any title a program sets itself are kept.
use alloc::vec::Vec;

const SEPARATOR: [u16; 3] = [32, 45, 32];
const CMD: &[u8] = b"cmd.exe";

/// Title state of the console's foreground reader.
#[derive(Debug, Default)]
pub struct ShellTitle {
    claims: u64,
    /// The console title when the current foreground shell took the console.
    base: Option<Vec<u16>>,
}
impl ShellTitle {
    /// Returns the title to show for the console's `current` title. `claims` counts
    /// foreground-reader changes and `shell` says whether the latest reader is a shell.
    pub fn display<'a>(
        &mut self,
        current: &'a [u16],
        claims: u64,
        shell: bool,
        output: &'a mut Vec<u16>,
    ) -> &'a [u16] {
        if claims != self.claims {
            self.claims = claims;
            self.base = shell.then(|| current.to_vec());
        }
        let Some(base) = &mut self.base else {
            return current;
        };
        // A command already running when the claim was seen ends: the shorter title is the base.
        if base.len() > current.len()
            && base.starts_with(current)
            && base
                .get(current.len()..)
                .is_some_and(|rest| rest.starts_with(&SEPARATOR))
        {
            base.truncate(current.len());
        }
        let Some(shell_length) = launcher(base) else {
            return current;
        };
        let Some(rest) = current.strip_prefix(base.as_slice()) else {
            return current;
        };
        if !rest.is_empty() && !rest.starts_with(&SEPARATOR) {
            return current;
        }
        output.clear();
        output.extend_from_slice(base.get(..shell_length).unwrap_or_default());
        output.extend_from_slice(rest);
        output
    }
}
/// Length of the "<...cmd.exe>" part of a "<...cmd.exe> - <command>" title.
fn launcher(title: &[u16]) -> Option<usize> {
    let split = title.windows(3).position(|window| window == SEPARATOR)?;
    let shell = title.get(..split)?;
    let end = shell.iter().rposition(|&unit| unit != 32)? + 1;
    let name = shell.get(end.checked_sub(CMD.len())?..end)?;
    let boundary = end == CMD.len()
        || shell
            .get(end - CMD.len() - 1)
            .is_some_and(|&unit| matches!(unit, 32 | 47 | 92));
    (boundary
        && name
            .iter()
            .zip(CMD)
            .all(|(&unit, byte)| u8::try_from(unit).is_ok_and(|u| u.eq_ignore_ascii_case(byte))))
    .then_some(split)
}
#[cfg(test)]
mod tests {
    use super::ShellTitle;
    use alloc::{string::String, vec::Vec};
    fn show(state: &mut ShellTitle, title: &str, claims: u64, shell: bool) -> String {
        let current: Vec<u16> = title.encode_utf16().collect();
        let mut output = Vec::new();
        String::from_utf16(state.display(&current, claims, shell, &mut output)).unwrap()
    }
    const CMD: &str = "C:\\Windows\\system32\\cmd.exe";
    #[test]
    fn a_nested_shell_drops_only_its_own_launch_command() {
        let mut state = ShellTitle::default();
        assert_eq!(show(&mut state, CMD, 1, true), CMD);
        // The root shell runs a program: cmd's running-command title is kept.
        let ping = alloc::format!("{CMD} - ping  -n 5 ::1");
        assert_eq!(show(&mut state, &ping, 1, true), ping);
        assert_eq!(show(&mut state, CMD, 1, true), CMD);
        // A nested cmd takes the console: its launch command leaves the title.
        let nested = alloc::format!("{CMD} - cmd  /d");
        assert_eq!(show(&mut state, &nested, 1, true), nested);
        assert_eq!(show(&mut state, &nested, 2, true), CMD);
        // What the nested shell runs is still shown as a running command.
        let inner = alloc::format!("{nested} - ping ::1");
        assert_eq!(
            show(&mut state, &inner, 2, true),
            alloc::format!("{CMD} - ping ::1")
        );
        assert_eq!(show(&mut state, &nested, 2, true), CMD);
        // A shell nested twice, then both exits.
        let twice = alloc::format!("{nested} - powershell  -NoLogo");
        assert_eq!(show(&mut state, &twice, 3, true), CMD);
        assert_eq!(show(&mut state, &nested, 4, true), CMD);
        assert_eq!(show(&mut state, CMD, 5, true), CMD);
    }
    #[test]
    fn programs_and_explicit_titles_are_left_alone() {
        let mut state = ShellTitle::default();
        // A program that reads the console but is not a shell keeps the command title.
        let python = alloc::format!("{CMD} - python");
        assert_eq!(show(&mut state, &python, 1, false), python);
        // A title the user chose is not a launch command, whatever it contains.
        assert_eq!(show(&mut state, "notes - draft", 2, true), "notes - draft");
        assert_eq!(show(&mut state, "xcmd.exe - a", 3, true), "xcmd.exe - a");
        // A nested shell that retitles the console shows that title.
        let nested = alloc::format!("{CMD} - cmd");
        assert_eq!(show(&mut state, &nested, 4, true), CMD);
        assert_eq!(show(&mut state, "build", 4, true), "build");
        assert_eq!(
            show(&mut state, &alloc::format!("{nested}x"), 4, true),
            alloc::format!("{nested}x")
        );
    }
    #[test]
    fn a_claim_seen_while_a_command_runs_recovers_the_shorter_base() {
        let mut state = ShellTitle::default();
        let nested = alloc::format!("{CMD} - cmd /k dir");
        let running = alloc::format!("{nested} - dir");
        assert_eq!(show(&mut state, &running, 1, true), alloc::format!("{CMD}"));
        assert_eq!(show(&mut state, &nested, 1, true), CMD);
        assert_eq!(
            show(&mut state, &running, 1, true),
            alloc::format!("{CMD} - dir")
        );
    }
}
