//! The taskbar jump list (`platform::jump_list`): one task per visible
//! profile (ADR 0013), then "New window". Written after the first window
//! shows and again after a reload changed it, never in between.
use crate::platform;
use crate::settings::Settings;
use alloc::{format, string::String, vec::Vec};
use platform::jump_list::Task;

/// A list Explorer took longer than this to write is reported in the log.
const SLOW_MS: u64 = 50;

/// The tasks last written, so an unchanged reload writes nothing.
#[derive(Debug, Default)]
pub struct JumpList {
    written: Option<Vec<Task>>,
}
impl JumpList {
    /// Write the jump list for `settings` unless it already shows that. A
    /// failure (no Explorer, COM unavailable) is logged and not retried
    /// until the next change.
    pub fn refresh(&mut self, settings: &Settings) {
        let tasks = tasks(settings);
        if self.written.as_ref() == Some(&tasks) {
            return;
        }
        let Ok(executable) = platform::ipc::executable_path() else {
            return;
        };
        let start = platform::fonts::milliseconds();
        if let Err(status) = platform::jump_list::update(&executable, &tasks) {
            platform::trace(format_args!("jump list not written: {status:#x}"));
        }
        let took = platform::fonts::milliseconds().saturating_sub(start);
        if took > SLOW_MS {
            platform::trace(format_args!("jump list took {took} ms"));
        }
        self.written = Some(tasks);
    }
}

/// What a click runs: `voyager7.exe [--class=…] ARGUMENT`. Each joins the
/// running instance of that class as a new window, as a taskbar launch
/// does, or starts one.
fn tasks(settings: &Settings) -> Vec<Task> {
    let class =
        (settings.class != "Voyager7").then(|| quoted(&format!("--class={}", settings.class)));
    let arguments = |extra: Option<String>| -> String {
        let words: Vec<String> = class.iter().cloned().chain(extra).collect();
        words.join(" ")
    };
    let mut tasks = Vec::new();
    let profiles = settings.profiles();
    if profiles.enabled {
        for (_, profile) in profiles.visible().take(platform::jump_list::TASKS_MAX - 2) {
            tasks.push(Task::Link {
                title: profile.name.clone(),
                arguments: arguments(Some(quoted(&format!("--v7-profile={}", profile.key)))),
                icon: icon(profile),
                tooltip: profile.command.clone(),
            });
        }
    }
    if !tasks.is_empty() {
        tasks.push(Task::Separator);
    }
    tasks.push(Task::Link {
        title: "New window".into(),
        arguments: arguments(None),
        icon: None,
        tooltip: "Open a new Voyager7 window with the default profile".into(),
    });
    assert!(tasks.len() <= platform::jump_list::TASKS_MAX);
    tasks
}

/// The file and index a task's icon is read from. A link's icon location
/// is an icon resource: not a shortcut (a WSL distribution's Start menu
/// entry is its detected icon) and not a PNG, so those show the command's
/// program instead.
fn icon(profile: &v7_core::profiles::Profile) -> Option<(String, i32)> {
    let icon = profile
        .icon
        .as_ref()
        .filter(|icon| {
            let extension = icon.path.rsplit_once('.').map_or("", |(_, e)| e);
            !extension.eq_ignore_ascii_case("lnk") && !extension.eq_ignore_ascii_case("png")
        })
        .cloned()
        .or_else(|| v7_core::profiles::Icon::of_command(&profile.command))?;
    platform::profiles::icon_file(&icon)
}

/// One command-line argument as `CommandLineToArgvW` reads it back.
fn quoted(argument: &str) -> String {
    crate::instances::quote(argument)
}
