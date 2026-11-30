//! Windows shell startup planning. Never rewrites command or script invocations.
extern crate alloc;
use alloc::{format, string::String};
#[derive(Debug, Clone)]
pub struct Integration {
    pub shell: String,
    pub title: bool,
    /// Ghostty's `ssh-env` and `ssh-terminfo` features (default off): the
    /// shell's `ssh` runs `voyager7 +ssh`. Only PowerShell has functions.
    pub ssh_env: bool,
    pub ssh_terminfo: bool,
}
impl Default for Integration {
    fn default() -> Self {
        Self {
            shell: "detect".into(),
            title: true,
            ssh_env: false,
            ssh_terminfo: false,
        }
    }
}
impl Integration {
    pub fn set(&mut self, key: &str, value: &str) -> bool {
        match key {
            "shell-integration" => {
                if ![
                    "",
                    "detect",
                    "none",
                    "cmd",
                    "powershell",
                    "pwsh",
                    "bash",
                    "elvish",
                    "fish",
                    "nushell",
                    "zsh",
                ]
                .contains(&value)
                {
                    return false;
                }
                self.shell = if value.is_empty() { "detect" } else { value }.into();
            }
            "shell-integration-features" => {
                self.title = true;
                self.ssh_env = false;
                self.ssh_terminfo = false;
                for feature in value.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    let name = feature.strip_prefix("no-").unwrap_or(feature);
                    if ![
                        "true",
                        "false",
                        "title",
                        "cursor",
                        "sudo",
                        "ssh-env",
                        "ssh-terminfo",
                        "path",
                    ]
                    .contains(&name)
                    {
                        return false;
                    }
                    match name {
                        "title" => self.title = feature == name,
                        "ssh-env" => self.ssh_env = feature == name,
                        "ssh-terminfo" => self.ssh_terminfo = feature == name,
                        "true" | "false" => {
                            self.title = feature == "true";
                            self.ssh_env = feature == "true";
                            self.ssh_terminfo = feature == "true";
                        }
                        _ => {}
                    }
                }
            }
            _ => return false,
        }
        true
    }
    /// Returns a launch command and an optional cmd PROMPT override.
    #[must_use]
    pub fn plan(&self, command: &str, prompt: &str) -> (String, Option<String>) {
        self.plan_with(command, prompt, "")
    }
    /// [`Self::plan`] for the terminal at `program` (`voyager7.exe`), which
    /// the ssh features run as its console twin `voyager7.com`.
    #[must_use]
    pub fn plan_with(
        &self,
        command: &str,
        prompt: &str,
        program: &str,
    ) -> (String, Option<String>) {
        let unchanged = || (command.into(), None);
        if self.shell == "none" {
            return unchanged();
        }
        let trimmed = command.trim();
        let (exe, args) = if let Some(rest) = trimmed.strip_prefix('"') {
            let Some((exe, args)) = rest.split_once('"') else {
                return unchanged();
            };
            (exe, args)
        } else {
            trimmed
                .split_once(char::is_whitespace)
                .unwrap_or((trimmed, ""))
        };
        let name = exe
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(exe)
            .to_ascii_lowercase();
        let name = name.strip_suffix(".exe").unwrap_or(&name);
        if self.shell != "detect" && self.shell != name {
            return unchanged();
        }
        let allowed = args.split_whitespace().all(|a| match name {
            "cmd" => a.eq_ignore_ascii_case("/d") || a.eq_ignore_ascii_case("/q"),
            "powershell" | "pwsh" => {
                ["-nologo", "-noprofile", "-noexit"].contains(&a.to_ascii_lowercase().as_str())
            }
            _ => false,
        });
        if !allowed {
            return unchanged();
        }
        match name {
            // OSC 133 marks the end of the previous command (`D`; cmd cannot
            // report its exit code), the prompt (`A;redraw=0`: cmd never
            // redraws it after a resize) and the start of the command line
            // (`B`). cmd cannot send `C`; the terminal marks it when Enter
            // submits the line (`v7_vt::Terminal::submit_line`).
            "cmd" => (
                command.into(),
                Some(format!(
                    "$E]133;D$E\\$E]133;A;redraw=0$E\\$E]9;9;$P$E\\{}$E]133;B$E\\",
                    if prompt.is_empty() { "$P$G" } else { prompt }
                )),
            ),
            "powershell" | "pwsh" => {
                let hook = include_str!("shell_integration.ps1")
                    .replace("__TITLE__", if self.title { "$true" } else { "$false" })
                    .replace("# __SSH__", &self.ssh_function(program));
                // UTF-16 EncodedCommand avoids Windows command-line quoting of profile/user data.
                let encoded = base64_utf16(&hook);
                (format!("{command} -NoExit -EncodedCommand {encoded}"), None)
            }
            _ => unchanged(),
        }
    }
}
impl Integration {
    /// Ghostty's `ssh` wrapper for PowerShell, or nothing when both ssh
    /// features are off or the program is unknown.
    fn ssh_function(&self, program: &str) -> String {
        if !(self.ssh_env || self.ssh_terminfo) || program.is_empty() {
            return String::new();
        }
        let console = match program.len().checked_sub(4) {
            Some(stem)
                if program
                    .get(stem..)
                    .is_some_and(|e| e.eq_ignore_ascii_case(".exe")) =>
            {
                format!("{}.com", program.get(..stem).unwrap_or(program))
            }
            _ => program.into(),
        };
        let mut flags = String::new();
        if !self.ssh_env {
            flags.push_str(" --forward-env=false");
        }
        if !self.ssh_terminfo {
            flags.push_str(" --terminfo=false");
        }
        format!(
            "function global:ssh {{ & '{}' +ssh{flags} -- @args }}",
            console.replace('\'', "''")
        )
    }
}
#[allow(clippy::indexing_slicing)] // Fixed alphabet indices are six-bit; chunks are nonempty.
fn base64_utf16(text: &str) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: alloc::vec::Vec<_> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let a = chunk[0];
        let b = *chunk.get(1).unwrap_or(&0);
        let c = *chunk.get(2).unwrap_or(&0);
        for n in [a >> 2, (a & 3) << 4 | b >> 4] {
            out.push(char::from(ALPHABET[usize::from(n)]));
        }
        out.push(if chunk.len() > 1 {
            char::from(ALPHABET[usize::from((b & 15) << 2 | c >> 6)])
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            char::from(ALPHABET[usize::from(c & 63)])
        } else {
            '='
        });
    }
    out
}

/// Bounded OSC observer, enabled only for cmd sessions we inject into.
#[derive(Debug, Default)]
pub struct CmdDirectory {
    pub enabled: bool,
    pub directory: Option<String>,
    state: u8,
    buffer: alloc::vec::Vec<u8>,
}
impl CmdDirectory {
    pub fn write(&mut self, bytes: &[u8]) {
        if !self.enabled {
            return;
        }
        for &b in bytes {
            match self.state {
                0 if b == 27 => self.state = 1,
                1 => {
                    self.state = if b == b']' { 2 } else { 0 };
                    self.buffer.clear();
                }
                2 if b == 7 => self.finish(),
                2 if b == 27 => self.state = 3,
                2 if self.buffer.len() < 8192 => self.buffer.push(b),
                3 if b == b'\\' => self.finish(),
                2 | 3 => self.state = 4,
                4 if b == 7 => self.state = 0,
                4 if b == 27 => self.state = 5,
                5 => self.state = if b == b'\\' { 0 } else { 4 },
                _ => {}
            }
        }
    }
    fn finish(&mut self) {
        if let Ok(text) = core::str::from_utf8(&self.buffer)
            && let Some(path) = text.strip_prefix("9;9;")
            && valid_windows_path(path)
        {
            self.directory = Some(path.into());
        }
        self.state = 0;
        self.buffer.clear();
    }
}
/// Accept only absolute local drive or UNC filesystem paths, never devices.
#[must_use]
#[allow(clippy::indexing_slicing)] // Length and ASCII prefix checks guard every slice.
pub fn valid_windows_path(path: &str) -> bool {
    if path.len() > 4096
        || path.chars().any(char::is_control)
        || path.contains(['"', '<', '>', '|', '*', '?'])
    {
        return false;
    }
    let bytes = path.as_bytes();
    if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\' {
        return !path[2..].contains(':');
    }
    if let Some(rest) = path.strip_prefix("\\\\") {
        let mut parts = rest.split('\\');
        return parts
            .next()
            .is_some_and(|p| !p.is_empty() && p != "." && p != "?")
            && parts.next().is_some_and(|p| !p.is_empty())
            && !rest.contains(':');
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup_is_conservative() {
        let config = Integration::default();
        for command in [
            "wsl.exe",
            "ssh.exe host",
            "cmd /c echo ok",
            "powershell -Command echo ok",
            "pwsh -File x.ps1",
            "pwsh -NonInteractive",
            "custom.exe",
        ] {
            assert_eq!(config.plan(command, "X"), (command.into(), None));
        }
        assert_eq!(
            config.plan("cmd.exe /d", "hello$G").1.as_deref(),
            Some("$E]133;D$E\\$E]133;A;redraw=0$E\\$E]9;9;$P$E\\hello$G$E]133;B$E\\")
        );
        // An empty PROMPT keeps cmd's default.
        assert!(
            config
                .plan("cmd", "")
                .1
                .is_some_and(|p| p.contains("$E\\$P$G$E]133;B"))
        );
        assert!(
            config
                .plan(
                    "\"C:\\Program Files\\PowerShell\\7\\pwsh.exe\" -NoProfile",
                    ""
                )
                .0
                .contains("-EncodedCommand")
        );
        let mut none = config;
        assert!(none.set("shell-integration", "none"));
        assert_eq!(none.plan("cmd.exe", ""), ("cmd.exe".into(), None));
        assert!(none.set("shell-integration-features", "no-title,cursor"));
        assert!(!none.title);
        assert!(!none.set("shell-integration-features", "cwd"));
    }
    #[test]
    fn the_ssh_features_wrap_ssh_in_powershell_only() {
        let program = r"C:\Program Files\Voy'ager7\voyager7.exe";
        let mut config = Integration::default();
        assert_eq!(config.ssh_function(program), "");
        assert!(config.set("shell-integration-features", "ssh-env"));
        assert!(config.ssh_env && !config.ssh_terminfo && config.title);
        assert_eq!(
            config.ssh_function(program),
            r"function global:ssh { & 'C:\Program Files\Voy''ager7\voyager7.com' +ssh --terminfo=false -- @args }"
        );
        assert!(config.set("shell-integration-features", "ssh-env,ssh-terminfo"));
        assert!(config.ssh_function(program).contains("+ssh -- @args"));
        assert_eq!(config.ssh_function(""), "", "no program, no wrapper");
        assert!(config.set("shell-integration-features", "ssh-terminfo,no-ssh-terminfo"));
        assert!(!config.ssh_terminfo);
        assert!(config.set("shell-integration-features", "true"));
        assert!(config.ssh_env && config.ssh_terminfo);
        assert!(config.set("shell-integration-features", "no-title"));
        assert!(!config.ssh_env, "each line starts from the defaults");
        let (with, _) = config.plan_with("powershell", "", program);
        let (without, _) = config.plan("powershell", "");
        assert_eq!(with, without, "features off: the hook is unchanged");
        assert!(config.set("shell-integration-features", "ssh-env"));
        let (with, _) = config.plan_with("powershell", "", program);
        assert_ne!(with, without);
        assert_eq!(config.plan_with("cmd.exe", "", program).0, "cmd.exe");
    }
    #[test]
    fn raw_reports_are_bounded_and_opt_in() {
        let mut observer = CmdDirectory::default();
        observer.write(b"\x1b]9;9;C:\\work\x07");
        assert_eq!(observer.directory, None);
        observer.enabled = true;
        for byte in b"\x1b]9;9;C:\\a b\x1b\\" {
            observer.write(&[*byte]);
        }
        assert_eq!(observer.directory.as_deref(), Some("C:\\a b"));
        for path in [
            "relative",
            "C:relative",
            "\\\\.\\pipe\\x",
            "\\\\?\\C:\\x",
            "C:\\bad\n",
            "C:\\x:y",
        ] {
            assert!(!valid_windows_path(path));
        }
        assert!(valid_windows_path("\\\\server\\share\\dir"));
        assert_eq!(
            crate::surface_title::working_directory("file://PC/C:/a%20b", "pc").as_deref(),
            Some("C:\\a b")
        );
        assert_eq!(
            crate::surface_title::working_directory("file://remote/C:/a", "pc"),
            None
        );
    }
}
