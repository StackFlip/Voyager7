//! Surface creation options shared by startup and local IPC.
use crate::platform;
use alloc::{format, string::String, vec::Vec};
#[derive(Default)]
pub struct Options {
    pub command: Option<String>,
    pub cwd: Option<String>,
    pub title: Option<String>,
    /// A console handed over by Windows' default-terminal handoff or the
    /// hook's agent (`v7_core::default_terminal::Console`'s text).
    pub handoff: Option<String>,
    /// `--v7-profile=NAME`: the profile the Surface starts with (ADR 0013).
    pub profile: Option<String>,
    /// Ghostty's `--shell-integration=<mode>` for this Surface only.
    pub integration: Option<String>,
    /// `+new-tab --surface-id`: the window holding this Surface gets the
    /// tab. None (or 0) is the focused window.
    pub surface: Option<u64>,
}
impl Options {
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let mut result = Self::default();
        let mut iter = args.iter();
        while let Some(arg) = iter.next() {
            if arg == "-e" {
                let words: Vec<_> = iter.map(|word| quote(word)).collect();
                if words.is_empty() {
                    return Err("-e requires a command".into());
                }
                result.command = Some(words.join(" "));
                break;
            }
            if let Some(value) = arg.strip_prefix("--command=") {
                result.command = Some(value.into());
            } else if let Some(value) = arg.strip_prefix("--working-directory=") {
                result.cwd = Some(value.into());
            } else if let Some(value) = arg.strip_prefix("--title=") {
                result.title = Some(value.into());
            } else if let Some(value) = arg.strip_prefix(v7_core::default_terminal::HANDOFF_PREFIX)
            {
                v7_core::default_terminal::Handoff::parse(value)
                    .ok_or_else(|| format!("invalid console handoff: {value}"))?;
                result.handoff = Some(value.into());
            } else if let Some(value) = arg.strip_prefix(v7_core::default_terminal::AGENT_PREFIX) {
                v7_core::default_terminal::Agent::parse(value)
                    .ok_or_else(|| format!("invalid console agent: {value}"))?;
                result.handoff = Some(format!("agent,{value}"));
            } else if let Some(value) = arg.strip_prefix("--v7-profile=") {
                result.profile = (!value.is_empty()).then(|| value.into());
            } else if let Some(value) = arg.strip_prefix("--shell-integration=") {
                let value = value.trim();
                if !v7_core::shell_integration::Integration::default()
                    .set("shell-integration", value)
                {
                    return Err(format!("invalid --shell-integration value: {value}"));
                }
                result.integration = Some(value.into());
            } else if let Some(value) = arg.strip_prefix("--surface-id=") {
                let id = v7_core::launch::parse_surface_id(value.trim())
                    .ok_or_else(|| format!("invalid --surface-id value: {value}"))?;
                result.surface = (id != 0).then_some(id);
            } else if arg.starts_with('+') || arg.starts_with("--class=") {
            } else {
                return Err(format!("not supported yet in Voyager7: {arg}"));
            }
        }
        if let Some(cwd) = &mut result.cwd {
            *cwd = platform::ipc::absolute_directory(cwd)
                .map_err(|e| format!("working-directory: {e}"))?;
        }
        Ok(result)
    }
}
pub fn quote(value: &str) -> String {
    if !value.is_empty() && !value.chars().any(|c| c.is_whitespace() || c == '"') {
        return value.into();
    }
    let mut result = String::from("\"");
    let mut slashes = 0;
    for c in value.chars() {
        if c == '\\' {
            slashes += 1;
            continue;
        }
        result.extend(core::iter::repeat_n(
            '\\',
            if c == '"' { slashes * 2 + 1 } else { slashes },
        ));
        slashes = 0;
        result.push(c);
    }
    result.extend(core::iter::repeat_n('\\', slashes * 2));
    result.push('"');
    result
}
pub fn action(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a == "+toggle-quick-terminal") {
        return toggle_quick(args);
    }
    let mut options = Options::parse(args)?;
    let tab = args.iter().any(|a| a == "+new-tab");
    if !tab
        && args
            .iter()
            .take_while(|a| *a != "-e")
            .any(|a| a.starts_with("--surface-id="))
    {
        return Err("--surface-id: only +new-tab takes a surface, as in Ghostty".into());
    }
    // Ghostty's GHOSTTY_SURFACE_ID: run inside a surface, its window.
    if tab && options.surface.is_none() {
        let variable = platform::fonts::environment(v7_core::launch::SURFACE_ID_VARIABLE);
        options.surface = v7_core::launch::parse_surface_id(variable.trim()).filter(|id| *id != 0);
    }
    if options.cwd.is_none() {
        options.cwd =
            Some(platform::ipc::absolute_directory(".").map_err(|e| format!("cwd: {e}"))?);
    }
    let settings = crate::settings::Settings::load(&platform::arguments())?;
    let class = args
        .iter()
        .take_while(|a| a.as_str() != "-e")
        .filter_map(|a| a.strip_prefix("--class="))
        .last()
        .filter(|class| !class.is_empty())
        .unwrap_or(&settings.class);
    let mut request = Vec::new();
    request.push(
        args.iter()
            .find(|a| a.starts_with('+'))
            .ok_or("missing action")?
            .clone(),
    );
    request.push(format!(
        "--working-directory={}",
        options.cwd.as_deref().unwrap_or(".")
    ));
    if let Some(command) = options.command {
        request.push(format!("--command={command}"));
    }
    if let Some(title) = options.title {
        request.push(format!("--title={title}"));
    }
    if let Some(profile) = options.profile {
        request.push(format!("--v7-profile={profile}"));
    }
    if let Some(mode) = options.integration {
        request.push(format!("--shell-integration={mode}"));
    }
    if let Some(surface) = options.surface {
        request.push(format!(
            "--surface-id={}",
            v7_core::launch::surface_id_text(surface)
        ));
    }
    if platform::ipc::send(class, &request).map_err(|e| format!("IPC: {e}"))? {
        return Ok(());
    }
    let mut command =
        quote(&platform::ipc::executable_path().map_err(|e| format!("executable: {e}"))?);
    command.push(' ');
    command.push_str(&quote(&format!("--class={class}")));
    for arg in request.iter().skip(1) {
        command.push(' ');
        command.push_str(&quote(arg));
    }
    platform::cli::editor_detached(&command, "").map_err(|e| format!("launch: {e}"))
}

/// `+toggle-quick-terminal [--class=CLASS]` (ADR 0018): toggle the running
/// instance's quick terminal, else start one whose first window it is.
fn toggle_quick(args: &[String]) -> Result<(), String> {
    if let Some(arg) = args
        .iter()
        .enumerate()
        .find(|(i, a)| {
            *a != "+toggle-quick-terminal"
                && !a.starts_with("--class=")
                && *a != "--config"
                && (*i == 0 || args.get(i - 1).is_none_or(|p| p != "--config"))
        })
        .map(|(_, a)| a)
    {
        return Err(if arg.starts_with('+') {
            String::from("multiple actions are not allowed")
        } else {
            format!("{arg}: not supported yet in Voyager7")
        });
    }
    let settings = crate::settings::Settings::load(&platform::arguments())?;
    let class = args
        .iter()
        .rev()
        .find_map(|a| a.strip_prefix("--class="))
        .filter(|class| !class.is_empty())
        .unwrap_or(&settings.class);
    let request = [String::from("+toggle-quick-terminal")];
    if platform::ipc::send_activating(class, &request).map_err(|e| format!("IPC: {e}"))? {
        return Ok(());
    }
    let mut command =
        quote(&platform::ipc::executable_path().map_err(|e| format!("executable: {e}"))?);
    command.push(' ');
    command.push_str(&quote(&format!("--class={class}")));
    // The configuration this action read is the new instance's too.
    if let Some(path) = args
        .iter()
        .position(|a| a == "--config")
        .and_then(|i| args.get(i + 1))
    {
        command.push_str(" --config ");
        command.push_str(&quote(path));
    }
    command.push_str(" --v7-quick-terminal");
    platform::cli::editor_detached(&command, "").map_err(|e| format!("launch: {e}"))
}
