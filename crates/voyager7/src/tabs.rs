//! Window-owned sessions; only the active capture reaches the shared renderer.
use super::{
    Presentation, RenderHold, Screen, Session, String, Vec, bound_action, capture_diagnostic,
    diagnostic_path, diagnostic_write, geometry_size, install_clipboard, pixels, platform,
    resized_grid, vec,
};
use alloc::borrow::ToOwned;
use v7_core::font_size::FontSize;
use v7_core::manual_title::{Program, TabTitles, TitleTarget};
const MAX_TABS: usize = 64;
struct Tab {
    id: u64,
    terminal: v7_vt::Terminal,
    input: crate::backend::SurfaceInput,
    mouse: crate::mouse::Input,
    hold: RenderHold,
    /// What the tab shows: a manual title, else `program`.
    title: String,
    /// The program's title, resolved (or the static title).
    program: String,
    fixed_title: Option<String>,
    /// Ghostty's manual titles and `set_surface_title:`.
    titles: TabTitles,
    /// Ghostty scopes font size to the surface; a Voyager7 tab is one.
    font_size: FontSize,
    /// The window size and grid this tab was last laid out for.
    viewport: Option<((u32, u32), (u16, u16))>,
    progress: crate::progress::TabProgress,
    /// This tab's own taskbar progress (`TBPF_*`, value) for its thumbnail.
    taskbar: (u32, u8),
    /// Ghostty's per-surface search and its find bar state.
    search: crate::search::SurfaceSearch,
}
impl Tab {
    fn new(
        window: &platform::Window,
        scene: &mut Presentation,
        session: Session<'_>,
        font_size: FontSize,
    ) -> Result<Self, ()> {
        let (width, height) = window.client_size().map_err(|_| ())?;
        let (cols, rows) = if width == 0 || height == 0 {
            (scene.screen.cols, scene.screen.rows)
        } else {
            resized_grid(width, height, scene.geometry_for(font_size)?)?
        };
        let mut terminal = v7_vt::Terminal::new(cols, rows).map_err(|_| ())?;
        terminal
            .set_colors(&scene.settings.colors)
            .map_err(|_| ())?;
        if !v7_backend_conpty::ConPty::available() {
            terminal.write(b"ConPTY unavailable. Windows 7 Backends are not implemented yet.\r\n");
        }
        let (input, mouse) = scene.surface_input(window, &mut terminal, session)?;
        Ok(Self {
            id: next_id(),
            terminal,
            input,
            mouse,
            hold: RenderHold::default(),
            title: String::new(),
            program: String::new(),
            fixed_title: session.title.map(String::from),
            titles: TabTitles::default(),
            font_size,
            viewport: None,
            progress: crate::progress::TabProgress::default(),
            taskbar: (0, 0),
            search: crate::search::SurfaceSearch::default(),
        })
    }
    /// The program's title this frame (`v7_core::manual_title::Program`),
    /// then the manual titles over it.
    fn title(&mut self, configured: Option<&str>, integrated_title: bool) {
        let serial = self.terminal.title_serial();
        let report = self.terminal.inspector_screen();
        let fixed = self.fixed_title.as_deref().or(configured);
        match self.titles.program(fixed, &report.title, serial) {
            Program::Static(title) => title.clone_into(&mut self.program),
            Program::Keep => {}
            Program::Set(raw) => {
                let raw = String::from(raw);
                self.program = program_title(
                    &raw,
                    &report.directory,
                    integrated_title,
                    self.terminal.cmd_directory.directory.as_deref(),
                );
            }
        }
        let shown = self.titles.shown(&self.program);
        if shown != self.title {
            shown.clone_into(&mut self.title);
        }
    }
    /// Apply `set_surface_title:` or `set_tab_title:` from a keybind.
    fn set_title(&mut self, target: TitleTarget, title: &str) {
        match target {
            TitleTarget::Surface => {
                let serial = self.terminal.title_serial();
                self.titles.set_program(title, serial);
            }
            TitleTarget::Tab => self.titles.set_override(target, title),
            TitleTarget::Window => {}
        }
    }
    fn cwd(&self) -> Option<String> {
        self.terminal.cmd_directory.directory.clone().or_else(|| {
            v7_core::surface_title::working_directory(
                &self.terminal.inspector_screen().directory,
                &platform::fonts::environment("COMPUTERNAME"),
            )
        })
    }
}
/// A title the program set (or `set_surface_title:`), resolved: an empty one
/// falls back to the local directory or "Voyager7", and with cmd shell
/// integration a running command or the prompt's directory stands for cmd's
/// own titles.
fn program_title(
    raw: &str,
    directory: &str,
    integrated_title: bool,
    cmd_directory: Option<&str>,
) -> String {
    if integrated_title && let Some(command) = v7_core::surface_title::cmd_running_command(raw) {
        return command.into();
    }
    if integrated_title && let Some(directory) = cmd_directory {
        let automatic = raw
            .rsplit(['\\', '/'])
            .next()
            .is_some_and(|name| name.eq_ignore_ascii_case("cmd.exe"));
        if raw.is_empty() || automatic {
            return directory.into();
        }
    }
    v7_core::surface_title::resolve(
        raw,
        directory,
        &platform::fonts::environment("COMPUTERNAME"),
    )
}
struct Tabs {
    items: Vec<Tab>,
    active: usize,
    capture: bool,
    /// `prompt_window_title` / `set_window_title:`: overrides the active
    /// tab's title in the window's caption and taskbar button.
    window_title: Option<String>,
    /// What the open title prompt changes: its target and, for a surface or
    /// tab, the tab's id.
    prompt: Option<(TitleTarget, u64)>,
}
impl Tabs {
    /// Ghostty's title actions and `copy_title_to_clipboard`, on the active
    /// tab. False for any other action.
    fn title_action(
        &mut self,
        action: v7_core::bindings::Action,
        window: &mut platform::Window,
        settings: &crate::settings::Settings,
    ) -> bool {
        use v7_core::bindings::Action;
        let Some(tab) = self.items.get_mut(self.active) else {
            return false;
        };
        match action {
            Action::PromptTitle(target) => {
                if window.title_prompt_open() {
                    // The open prompt keeps its target; this brings it forward.
                    window.prompt_title(target.heading(), "");
                    return true;
                }
                let initial = match target {
                    TitleTarget::Window => {
                        v7_core::manual_title::window(self.window_title.as_deref(), &tab.title)
                    }
                    TitleTarget::Surface | TitleTarget::Tab => {
                        tab.titles.initial(target, &tab.program)
                    }
                };
                window.prompt_title(target.heading(), initial);
                self.prompt = Some((target, tab.id));
            }
            Action::SetTitle(target, _) => {
                let title = settings.bindings.title(action).unwrap_or_default();
                if target == TitleTarget::Window {
                    self.window_title = v7_core::manual_title::manual(title);
                } else {
                    tab.set_title(target, title);
                }
            }
            Action::CopyTitle => {
                let osc = tab.terminal.inspector_screen().title;
                let title = tab.titles.copy(&osc, tab.terminal.title_serial());
                if !title.is_empty() {
                    match platform::set_clipboard(window, title) {
                        Ok(()) => super::actions::copied_toast(window, settings),
                        Err(error) => {
                            platform::debug(&alloc::format!(
                                "Voyager7: copy title failed: {error}\n"
                            ));
                        }
                    }
                }
            }
            _ => return false,
        }
        true
    }
    /// Ghostty's search actions on the active surface. False for any other.
    fn search_action(
        &mut self,
        action: v7_core::bindings::Action,
        settings: &crate::settings::Settings,
    ) -> bool {
        use v7_core::bindings::Action;
        let Some(tab) = self.items.get_mut(self.active) else {
            return false;
        };
        let (search, terminal) = (&mut tab.search, &mut tab.terminal);
        match action {
            Action::StartSearch => search.start(terminal),
            Action::SearchSelection => {
                search.start_selection(terminal);
            }
            Action::EndSearch => {
                search.end();
            }
            Action::NavigateSearch(next) => {
                search.navigate(terminal, next);
            }
            Action::Search(_) => {
                let needle = settings.bindings.search_text(action).unwrap_or_default();
                search.set_needle(terminal, needle);
            }
            _ => return false,
        }
        true
    }
    /// The title prompt's answer: empty clears the manual title.
    fn title_answer(&mut self, answer: &str) {
        let Some((target, id)) = self.prompt.take() else {
            return;
        };
        if target == TitleTarget::Window {
            self.window_title = v7_core::manual_title::manual(answer);
        } else if let Some(tab) = self.items.iter_mut().find(|t| t.id == id) {
            tab.titles.set_override(target, answer);
        }
    }
    fn action(
        &mut self,
        action: v7_core::bindings::Action,
        window: &platform::Window,
        scene: &mut Presentation,
        session: Session<'_>,
        inherit: bool,
    ) -> Result<bool, ()> {
        use v7_core::bindings::Action;
        let count = self.items.len();
        match action {
            Action::NewTab => {
                if count < MAX_TABS {
                    let inherited = (scene.settings.tab_inherit && inherit)
                        .then(|| self.items.get(self.active).and_then(Tab::cwd))
                        .flatten();
                    let font_size = FontSize::inherit(
                        self.items.get(self.active).map(|t| t.font_size),
                        scene.settings.font_inherit,
                        scene.settings.font.size,
                    );
                    let tab = Tab::new(
                        window,
                        scene,
                        Session {
                            cwd: inherited.as_deref().or(session.cwd),
                            ..session
                        },
                        font_size,
                    )?;
                    self.active += 1;
                    self.items.insert(self.active, tab);
                }
            }
            Action::CloseTab | Action::CloseSurface => {
                self.close(self.active);
            }
            Action::CloseIndex(index) => {
                self.close(usize::from(index));
            }
            Action::CloseOtherTabs | Action::CloseTabsRight => {
                let closing = v7_core::surface_actions::tabs_to_close(action, self.active, count);
                if closing.is_empty() {
                    return Ok(false);
                }
                for index in closing {
                    self.close(index);
                }
            }
            Action::NextTab => self.active = (self.active + 1) % count,
            Action::PreviousTab => self.active = (self.active + count - 1) % count,
            Action::LastTab => self.active = count - 1,
            Action::GotoTab(n) => {
                // Past the last tab goes to the last one (Ghostty).
                self.active = v7_core::surface_actions::goto_target(n, count).ok_or(())?;
            }
            Action::MoveTab(n) => {
                let target =
                    v7_core::surface_actions::move_target(n, self.active, count).ok_or(())?;
                let tab = self.items.remove(self.active);
                self.items.insert(target, tab);
                self.active = target;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
    /// Apply every tab's progress: background tab marks, the taskbar button,
    /// the wakeup timer and the active tab's bar.
    fn progress(&mut self, window: &mut platform::Window, scene: &Presentation) {
        let now = platform::fonts::milliseconds();
        let visible = window.client_size().is_ok_and(|s| s.0 > 0 && s.1 > 0);
        let settings = scene.settings.notifications;
        let mut marks = Vec::with_capacity(self.items.len());
        let mut background = Vec::with_capacity(self.items.len());
        let (mut active, mut since, mut deadline) = (None, 0, None::<u64>);
        for (index, tab) in self.items.iter_mut().enumerate() {
            let shown = tab.progress.update(&mut tab.terminal, settings, now);
            tab.taskbar = if settings.taskbar_mirror() {
                v7_core::progress::taskbar(shown)
            } else {
                (0, 0)
            };
            if let Some(due) = tab.progress.deadline() {
                deadline = Some(deadline.map_or(due, |d| d.min(due)));
            }
            marks.push(shown.map(|s| platform::TabMark {
                color: crate::progress::color(s.tone),
                value: s.value,
            }));
            if index == self.active {
                (active, since) = (shown, tab.progress.since());
                background.push(None);
            } else {
                background.push(shown);
            }
        }
        window.tab_marks(&marks);
        let (flags, value) = if settings.taskbar_mirror() {
            v7_core::progress::taskbar(v7_core::progress::window(active, &background))
        } else {
            (0, 0)
        };
        window.taskbar_progress(flags, value);
        let bouncing = visible && active.is_some_and(|s| s.value.is_none());
        window.progress_timer(crate::progress::wakeup(bouncing, deadline, now));
        let width = window.client_size().map_or(0, |s| s.0);
        window.progress_bar(crate::progress::bar(
            active,
            (since, now),
            width,
            scene.screen.background,
            platform::system_dpi(),
        ));
    }
    /// One taskbar thumbnail per tab (`v7-taskbar-tabs`), in tab order.
    fn taskbar(&self, window: &platform::Window, scene: &Presentation) {
        let option = scene.settings.taskbar_tabs;
        if !window.taskbar_tabs_wanted(option) {
            return;
        }
        let list: Vec<_> = if option {
            self.items
                .iter()
                .map(|t| v7_core::taskbar_tabs::Tab {
                    id: t.id,
                    title: &t.title,
                    progress: t.taskbar,
                })
                .collect()
        } else {
            Vec::new()
        };
        window.taskbar_tabs(option, &list, self.items.get(self.active).map(|t| t.id));
    }
    /// A tab's terminal as its thumbnail shows it: packed top-down BGRA of
    /// `scene.terminal_size()`, and the tab's default background.
    fn bitmap(
        &mut self,
        index: usize,
        scene: &mut Presentation,
        offscreen: &mut super::thumbnails::Offscreen,
        session: Session<'_>,
    ) -> Option<(Vec<u8>, [u8; 3])> {
        if index == self.active {
            return scene.active_bitmap(offscreen);
        }
        let tab = self.items.get_mut(index)?;
        scene.tab_bitmap(
            offscreen,
            &mut tab.terminal,
            tab.font_size,
            tab.mouse.selection,
            session.sprites,
        )
    }
    /// `--diag-taskbar-thumbs DIR`: on the diagnostic message, write each
    /// tab's thumbnail drawing (`tab-N.bmp`) and a 200x120 thumbnail
    /// (`thumb-N.bmp`), N from 1 in tab order, without asking Windows.
    fn dump_thumbnails(
        &mut self,
        scene: &mut Presentation,
        offscreen: &mut super::thumbnails::Offscreen,
        session: Session<'_>,
    ) {
        let arguments = platform::arguments();
        let Some(directory) = arguments
            .iter()
            .position(|a| a == "--diag-taskbar-thumbs")
            .and_then(|i| arguments.get(i + 1))
        else {
            return;
        };
        let size = scene.terminal_size();
        for index in 0..self.items.len() {
            let Some((pixels, background)) = self.bitmap(index, scene, offscreen, session) else {
                continue;
            };
            let thumb = (200, 120);
            let thumbnail = super::thumbnails::thumbnail(&pixels, size, background, thumb);
            for (name, data, size) in [("tab", &pixels, size), ("thumb", &thumbnail, thumb)] {
                let path = alloc::format!("{directory}\\{name}-{}.bmp", index + 1);
                let _ = platform::write_file(&path, &super::thumbnails::bmp(data, size));
            }
        }
    }
    /// Answer the thumbnails and previews Windows asked for.
    fn iconic(
        &mut self,
        window: &platform::Window,
        scene: &mut Presentation,
        offscreen: &mut super::thumbnails::Offscreen,
        session: Session<'_>,
    ) {
        let size = scene.terminal_size();
        for (id, request) in window.iconic_requests() {
            let Some(index) = self.items.iter().position(|t| t.id == id) else {
                continue;
            };
            let Some((pixels, background)) = self.bitmap(index, scene, offscreen, session) else {
                platform::debug("Voyager7: a tab thumbnail could not be drawn\n");
                continue;
            };
            match request {
                platform::Iconic::Thumbnail(width, height) => {
                    let requested = (width, height);
                    let thumbnail =
                        super::thumbnails::thumbnail(&pixels, size, background, requested);
                    window.iconic_thumbnail(id, &thumbnail, requested);
                }
                platform::Iconic::Preview => window.iconic_preview(id, &pixels, size),
            }
        }
    }
    /// Apply a title prompt's answer, then each tab's title, and the
    /// window's: its override, else the active tab's.
    fn titles(&mut self, scene: &Presentation, window: &platform::Window) {
        if let Some(answer) = window.title_answer() {
            self.title_answer(&answer);
        }
        for tab in &mut self.items {
            tab.title(
                scene.settings.title.as_deref(),
                scene.settings.integration.title,
            );
        }
        if let Some(tab) = self.items.get(self.active) {
            window.title(v7_core::manual_title::window(
                self.window_title.as_deref(),
                &tab.title,
            ));
        }
    }
    fn close(&mut self, index: usize) {
        drop(self.take(index));
    }
    /// Remove a tab, keeping its terminal and program, and show the next.
    fn take(&mut self, index: usize) -> Option<Tab> {
        if index >= self.items.len() {
            return None;
        }
        self.capture = true;
        let tab = self.items.remove(index);
        if index < self.active {
            self.active -= 1;
        }
        self.active = self.active.min(self.items.len().saturating_sub(1));
        Some(tab)
    }
    /// Whether `action` can run now, for a `performable:` key binding.
    fn performable(
        &self,
        action: v7_core::bindings::Action,
        scene: &Presentation,
        window: &platform::Window,
    ) -> bool {
        use v7_core::bindings::Action;
        let tab = self.items.get(self.active);
        let state = v7_core::surface_actions::State {
            tabs: self.items.len(),
            active: self.active,
            selection: tab.is_some_and(|t| t.terminal.has_selection()),
            search: tab.is_some_and(|t| t.search.active()),
            find_bar: tab.is_some_and(|t| t.search.open),
            link: action == Action::CopyUrl
                && tab.is_some_and(|t| scene.pointer_link(window, &t.terminal).is_some()),
        };
        v7_core::surface_actions::performable(action, state)
    }
    fn layout(
        &mut self,
        window: &mut platform::Window,
        scene: &mut Presentation,
    ) -> Result<bool, ()> {
        // Progress first: the strip shows background tabs' marks.
        self.progress(window, scene);
        let model: Vec<_> = self
            .items
            .iter()
            .enumerate()
            .map(|(i, t)| (t.id, t.title.clone(), i == self.active))
            .collect();
        let top = window
            .tabs(
                &model,
                scene.settings.tab_bar,
                &scene.settings.colors,
                scene.settings.tab_animations,
            )
            .map_err(|_| ())?;
        let mut changed = top != scene.top;
        scene.top = top;
        let geometry = geometry_size(
            &scene.screen,
            &mut scene.engine,
            &scene.attrs,
            pixels(scene.font_size),
        )?;
        scene.geometry = geometry;
        let size = window.client_size().map_err(|_| ())?;
        if size.0 == 0 || size.1 == 0 || window.sizing() {
            return Ok(changed);
        }
        // Each tab fills the window with its own cell size.
        for (index, tab) in self.items.iter_mut().enumerate() {
            let grid = resized_grid(size.0, size.1, scene.geometry_for(tab.font_size)?)?;
            if tab.viewport == Some((size, grid)) {
                continue;
            }
            tab.viewport = Some((size, grid));
            let resized = tab.input.resize(grid.0, grid.1, &mut tab.terminal)?;
            changed |= resized && index == self.active;
        }
        Ok(changed)
    }
    fn finish_output(
        &mut self,
        window: &platform::Window,
        scene: &mut Presentation,
        active_exited: bool,
    ) -> Result<bool, ()> {
        let geometry = scene.geometry;
        let mut ended = Vec::new();
        let mut deccolm = false;
        if active_exited {
            ended.push(self.active);
        }
        for (index, tab) in self.items.iter_mut().enumerate() {
            if index == self.active {
                if active_exited {
                    continue;
                }
            } else {
                let (exited, output) = tab.input.background(window, &mut tab.terminal)?;
                if output {
                    window.taskbar_tab_dirty(tab.id);
                }
                if exited {
                    ended.push(index);
                    continue;
                }
            }
            if let Some(request) = tab.input.column_resize(&mut tab.terminal)?
                && let Some(columns) =
                    v7_core::column_resize::window_request(request.columns, index, self.active)
            {
                let cell_width = u32::try_from(geometry.cell_width_px().0).map_err(|_| ())?;
                if window
                    .resize_columns(columns, cell_width, super::PADDING * 2)
                    .is_err()
                {
                    platform::debug("Voyager7: could not resize the window for DECCOLM\n");
                }
                deccolm = true;
            }
        }
        // A DECCOLM viewport change preserves each tab's own grid.
        let size = window.client_size().map_err(|_| ())?;
        if deccolm && size.0 != 0 && size.1 != 0 && !window.sizing() {
            for tab in &mut self.items {
                let grid = resized_grid(size.0, size.1, scene.geometry_for(tab.font_size)?)?;
                tab.viewport = Some((size, grid));
            }
        }
        ended.sort_unstable();
        let closed = !ended.is_empty();
        for index in ended.into_iter().rev() {
            self.close(index);
        }
        Ok(closed)
    }
    fn reload(
        &mut self,
        window: &platform::Window,
        scene: &Presentation,
        session: Session<'_>,
    ) -> Result<(), ()> {
        window.taskbar_tabs_dirty();
        let configured = scene.settings.title.is_some();
        for tab in &mut self.items {
            // A static title replaces `set_surface_title:` again (Ghostty).
            tab.titles.reload(configured || tab.fixed_title.is_some());
            // An adjusted size survives; others follow the new font-size.
            tab.font_size.reload(scene.settings.font.size);
            tab.viewport = None;
            tab.terminal
                .set_colors(&scene.settings.colors)
                .map_err(|_| ())?;
            tab.input.settings = scene.settings.interaction.clone();
            tab.mouse.settings = scene.settings.interaction.clone();
            tab.mouse.notifications = scene.settings.notifications;
            if let Some(backend) = &mut tab.input.backend {
                backend.set_legacy_default_colors(scene.settings.legacy_default_colors);
            }
            install_clipboard(
                &mut tab.terminal,
                window,
                Session {
                    interaction: &scene.settings.interaction,
                    ..session
                },
                scene.settings.notifications,
            )?;
        }
        Ok(())
    }
}
struct LiveWindow {
    window: platform::Window,
    scene: Presentation,
    tabs: Tabs,
    consumed: v7_core::bindings::Presses,
    dispatches: u64,
    builds: u64,
    changed: bool,
    events: platform::Events,
    /// Draws tab thumbnails while Windows asks for them.
    offscreen: super::thumbnails::Offscreen,
}
impl LiveWindow {
    fn new(
        window: platform::Window,
        terminal: &mut v7_vt::Terminal,
        scene: Presentation,
        session: Session<'_>,
    ) -> Result<Self, ()> {
        let (input, mouse) = scene.surface_input(&window, terminal, session)?;
        let terminal = core::mem::replace(terminal, v7_vt::Terminal::new(1, 1).map_err(|_| ())?);
        let tabs = Tabs {
            items: vec![Tab {
                id: next_id(),
                terminal,
                input,
                mouse,
                hold: RenderHold::default(),
                title: String::new(),
                program: String::new(),
                fixed_title: session.title.map(String::from),
                titles: TabTitles::default(),
                font_size: scene.font_size,
                viewport: None,
                progress: crate::progress::TabProgress::default(),
                taskbar: (0, 0),
                search: crate::search::SurfaceSearch::default(),
            }],
            active: 0,
            capture: false,
            window_title: None,
            prompt: None,
        };
        Ok(Self {
            window,
            scene,
            tabs,
            consumed: v7_core::bindings::Presses::default(),
            dispatches: 0,
            builds: 1,
            changed: false,
            events: platform::Events::default(),
            offscreen: super::thumbnails::Offscreen::default(),
        })
    }
    fn present(&mut self, session: Session<'_>) -> Result<(), ()> {
        let built = self.builds;
        self.draw(session)?;
        let Self {
            window,
            scene,
            tabs,
            events,
            offscreen,
            ..
        } = self;
        if self.builds != built
            && let Some(tab) = tabs.items.get(tabs.active)
        {
            window.taskbar_tab_dirty(tab.id);
        }
        if events.client_resize() {
            window.taskbar_tabs_dirty();
        }
        tabs.taskbar(window, scene);
        if events.iconic_idle() {
            offscreen.free();
        }
        if events.iconic() {
            tabs.iconic(window, scene, offscreen, session);
        }
        if events.diagnostic() {
            tabs.dump_thumbnails(scene, offscreen, session);
        }
        *events = platform::Events::default();
        Ok(())
    }
    /// Lay out, retitle and draw the active tab.
    fn draw(&mut self, session: Session<'_>) -> Result<(), ()> {
        let Self {
            window,
            scene,
            tabs,
            dispatches,
            builds,
            changed,
            events,
            ..
        } = self;
        let arguments = platform::arguments();
        let diagnostic = diagnostic_path(&arguments);
        events.merge(window.events());
        if events.notice_hidden() {
            super::hide_software_notice();
        }
        if diagnostic.is_some() && events.surface() {
            let tab = tabs.items.get_mut(tabs.active).ok_or(())?;
            diagnostic_write(&mut tab.terminal, &arguments)?;
            capture_diagnostic(&mut tab.input, &arguments);
            *changed = true;
        }
        tabs.titles(scene, window);
        let layout = tabs.layout(window, scene)?;
        let tab = tabs.items.get_mut(tabs.active).ok_or(())?;
        if tabs.capture {
            if let Some(inspector) = &mut tab.input.inspector {
                inspector.last.clear();
                inspector.refresh = 0;
            }
            window.render_hold_timer(tab.terminal.mode(2026));
            scene.capture(tab, session)?;
            tabs.capture = false;
        }
        if window.inspector_open() {
            scene.refresh_inspector(window, &tab.terminal, &mut tab.input);
        }
        search_pass(tab, scene, window, *changed || layout);
        let size = window.client_size().map_err(|_| ())?;
        if !tab.hold.active(&mut tab.terminal, window, changed)?
            && size.0 > 0
            && size.1 > 0
            && !window.sizing()
        {
            *builds += scene.present_changes(
                size,
                &mut tab.terminal,
                &mut tab.mouse,
                session,
                *changed || layout,
                (events.exposed(), window.focused()),
            )?;
            super::gpu_notice(window, &scene.renderer);
            window.gpu_retry_timer(scene.renderer.recovering() || window.graphics_recovering());
            *changed = false;
        }
        window.caret(scene.caret_cell(), size);
        if events.diagnostic() && arguments.iter().any(|a| a == "--gpu-loss-on-diagnostic") {
            scene.renderer.inject_after.set(Some(0));
            scene.paint()?;
            super::gpu_notice(window, &scene.renderer);
        }
        if events.diagnostic()
            && let Some(path) = &diagnostic
        {
            scene.snapshot(path, *dispatches, *builds)?;
            scene.snapshot_grid(path, &tab.terminal, &arguments)?;
        }
        Ok(())
    }
}
/// Advance the shown tab's search after its terminal changed (`changed`),
/// show its highlights and its find bar, and ask for the next pass.
fn search_pass(
    tab: &mut Tab,
    scene: &mut Presentation,
    window: &mut platform::Window,
    changed: bool,
) {
    if changed {
        tab.search.touch();
    }
    let wake = tab.search.pass(&mut tab.terminal);
    if let Some(cells) = tab.search.take_cells() {
        scene.search_highlights(cells);
    }
    if let Some(delay) = wake {
        window.wake(delay);
    }
    window.search_bar(tab.search.view());
}
#[allow(clippy::too_many_lines)] // Application dispatch and bounded surface creation transaction.
pub(super) fn run(
    window: platform::Window,
    terminal: &mut v7_vt::Terminal,
    scene: Presentation,
    session: Session<'_>,
) -> Result<(), ()> {
    use v7_core::bindings::Action;
    let mut quit_last = scene.settings.quit_last;
    let mut ipc = platform::ipc::Server::open(&scene.settings.class).map_err(|_| ())?;
    let mut windows = vec![LiveWindow::new(window, terminal, scene, session)?];
    loop {
        for batch in 0..256 {
            if batch > 0 && windows.first().is_some_and(|w| !w.window.pending()) {
                break;
            }
            let Some(message) = platform::Message::next().map_err(|_| ())? else {
                return Ok(());
            };
            let request = ipc
                .poll(|args| {
                    crate::instances::Options::parse(args.get(1..).unwrap_or_default()).is_ok()
                })
                .and_then(|args| {
                    crate::instances::Options::parse(args.get(1..).unwrap_or_default())
                        .ok()
                        .map(|options| (args, options))
                });
            let mut new_window = false;
            let mut inherited_window = None;
            let mut inherited_font = None;
            let mut reload = false;
            let mut flush_tab_selection = false;
            let mut moved = None;
            if let Some(index) = windows.iter().position(|w| w.window.owns_message(&message)) {
                let w = windows.get_mut(index).ok_or(())?;
                if let Some(event) = w.window.dispatch_message(&message).map_err(|_| ())? {
                    w.events.merge(event);
                    w.dispatches += 1;
                    let (tabs, scene, window) = (&w.tabs, &w.scene, &w.window);
                    let binding @ (_, action) = bound_action(
                        window,
                        &scene.settings.bindings,
                        &mut w.consumed,
                        |action| tabs.performable(action, scene, window),
                    );
                    flush_tab_selection = w.window.tab_menu_pending() && action.is_some();
                    reload = action == Some(Action::Reload);
                    match action {
                        Some(Action::Quit) => return Ok(()),
                        Some(Action::CloseWindow) => {
                            windows.remove(index);
                        }
                        Some(Action::CloseAllWindows) => windows.clear(),
                        Some(Action::GotoWindow(next)) => {
                            if let Some(other) =
                                v7_core::surface_actions::window_target(next, index, windows.len())
                                    .and_then(|target| windows.get(target))
                            {
                                other.window.activate();
                            }
                        }
                        Some(Action::MoveTabToNewWindow) => {
                            // Ghostty: a lone tab already is a window of its own.
                            if w.tabs.items.len() > 1 {
                                let index = w.tabs.active;
                                let tab = w.tabs.take(index).ok_or(())?;
                                match adopt_window(tab, session, w.scene.settings.clone()) {
                                    Ok(window) => moved = Some(window),
                                    Err(tab) => {
                                        platform::debug("Voyager7: tab could not be moved\n");
                                        w.tabs.items.insert(index, *tab);
                                        w.tabs.active = index;
                                    }
                                }
                            }
                            w.changed |= dispatch(
                                &mut w.tabs,
                                &mut w.window,
                                &mut w.scene,
                                session,
                                binding,
                            )?;
                        }
                        Some(Action::NewWindow) => {
                            if w.scene.settings.window_inherit {
                                inherited_window =
                                    w.tabs.items.get(w.tabs.active).and_then(Tab::cwd);
                            }
                            inherited_font = w.tabs.items.get(w.tabs.active).map(|t| t.font_size);
                            w.changed |= dispatch(
                                &mut w.tabs,
                                &mut w.window,
                                &mut w.scene,
                                session,
                                binding,
                            )?;
                            new_window = true;
                        }
                        _ => {
                            w.changed |= dispatch(
                                &mut w.tabs,
                                &mut w.window,
                                &mut w.scene,
                                session,
                                binding,
                            )?;
                        }
                    }
                }
            } else {
                message.dispatch();
            }
            if reload {
                for w in &mut windows {
                    if w.window.owns_message(&message) {
                        continue;
                    }
                    let tab = w.tabs.items.get_mut(w.tabs.active).ok_or(())?;
                    w.scene.action(
                        Action::Reload,
                        &mut w.window,
                        &mut tab.terminal,
                        &mut tab.input,
                        &mut tab.mouse,
                        session,
                    );
                    w.tabs.reload(&w.window, &w.scene, session)?;
                    w.changed = true;
                }
            }
            if reload && let Some(settings) = windows.first().map(|w| w.scene.settings.clone()) {
                quit_last = settings.quit_last;
                for w in &mut windows {
                    w.scene.settings = settings.clone();
                }
            }
            if let Some(window) = moved {
                windows.push(window);
            }
            windows.retain(|w| !w.window.closed() && !w.tabs.items.is_empty());
            let options = request.as_ref().map(|(_, options)| options);
            let create_session = Session {
                shell: options.and_then(|o| o.command.as_deref()).or(session.shell),
                cwd: options.and_then(|o| o.cwd.as_deref()).or(session.cwd),
                title: options.and_then(|o| o.title.as_deref()),
                ..session
            };
            if request
                .as_ref()
                .is_some_and(|(args, _)| args.first().is_some_and(|a| a == "+new-tab"))
                && !windows.is_empty()
            {
                let index = windows
                    .iter()
                    .position(|w| w.window.focused())
                    .unwrap_or(windows.len() - 1);
                let w = windows.get_mut(index).ok_or(())?;
                if w.tabs
                    .action(
                        Action::NewTab,
                        &w.window,
                        &mut w.scene,
                        create_session,
                        options.is_none_or(|o| o.cwd.is_none()),
                    )
                    .is_ok()
                {
                    w.tabs.capture = true;
                    w.changed = true;
                } else {
                    platform::debug("Voyager7: new tab could not be created\n");
                }
            } else if request.is_some() {
                new_window = true;
                // From another process: the focused (else newest) window's size.
                inherited_font = windows
                    .iter()
                    .find(|w| w.window.focused())
                    .or(windows.last())
                    .and_then(|w| w.tabs.items.get(w.tabs.active))
                    .map(|t| t.font_size);
            }
            if new_window {
                let shared = windows.first().map(|w| w.scene.settings.clone());
                let font_size = shared.as_ref().map(|settings| {
                    FontSize::inherit(inherited_font, settings.font_inherit, settings.font.size)
                });
                match open_window(
                    Session {
                        cwd: inherited_window.as_deref().or(create_session.cwd),
                        ..create_session
                    },
                    shared,
                    font_size,
                ) {
                    Ok(window) => windows.push(window),
                    Err(()) => platform::debug("Voyager7: new window could not be created\n"),
                }
            }
            if windows.is_empty() && quit_last {
                return Ok(());
            }
            if flush_tab_selection {
                break;
            }
        }
        for w in &mut windows {
            w.present(session)?;
        }
    }
}

fn open_window(
    session: Session<'_>,
    shared: Option<alloc::rc::Rc<crate::settings::Settings>>,
    font_size: Option<FontSize>,
) -> Result<LiveWindow, ()> {
    let shared = if let Some(shared) = shared {
        shared
    } else {
        alloc::rc::Rc::new(crate::settings::Settings::load(&platform::arguments()).map_err(|_| ())?)
    };
    let mut terminal = v7_vt::Terminal::new(80, 24).map_err(|_| ())?;
    terminal.set_colors(&shared.colors).map_err(|_| ())?;
    if !v7_backend_conpty::ConPty::available() {
        terminal.write(b"ConPTY unavailable. Windows 7 Backends are not implemented yet.\r\n");
    }
    let (window, scene) = super::prepare(
        &mut terminal,
        "",
        None,
        platform::arguments().iter().any(|arg| arg == "--warp"),
        false,
        platform::fonts::ticks(),
        session,
        Some(shared),
        font_size,
    )?
    .ok_or(())?;
    LiveWindow::new(window, &mut terminal, scene, session)
}

/// `move_tab_to_new_window`: a new window, sized for the tab's grid at its
/// font size, that takes over the tab with its terminal and program. The
/// tab comes back when no window could be made.
fn adopt_window(
    mut tab: Tab,
    session: Session<'_>,
    shared: alloc::rc::Rc<crate::settings::Settings>,
) -> Result<LiveWindow, alloc::boxed::Box<Tab>> {
    let prepared = super::prepare(
        &mut tab.terminal,
        "",
        None,
        platform::arguments().iter().any(|arg| arg == "--warp"),
        false,
        platform::fonts::ticks(),
        session,
        Some(shared),
        Some(tab.font_size),
    );
    let Ok(Some((window, scene))) = prepared else {
        return Err(alloc::boxed::Box::new(tab));
    };
    // Output wakes, clipboard requests and their notices now belong to the
    // new window; the Inspector does not travel.
    if let Some(backend) = &mut tab.input.backend {
        backend.set_window(window.handle());
    }
    let installed = install_clipboard(
        &mut tab.terminal,
        &window,
        Session {
            interaction: &scene.settings.interaction,
            ..session
        },
        scene.settings.notifications,
    );
    if installed.is_err() {
        platform::debug("Voyager7: the moved tab's clipboard could not be set up\n");
    }
    tab.input.inspector = None;
    tab.viewport = None;
    Ok(LiveWindow {
        window,
        scene,
        tabs: Tabs {
            items: vec![tab],
            active: 0,
            capture: true,
            window_title: None,
            prompt: None,
        },
        consumed: v7_core::bindings::Presses::default(),
        dispatches: 0,
        builds: 1,
        changed: true,
        events: platform::Events::default(),
        offscreen: super::thumbnails::Offscreen::default(),
    })
}

fn dispatch(
    tabs: &mut Tabs,
    window: &mut platform::Window,
    scene: &mut Presentation,
    session: Session<'_>,
    binding: (bool, Option<v7_core::bindings::Action>),
) -> Result<bool, ()> {
    let (skip, action) = binding;
    let mut changed = false;
    if let Some(action) = action
        && (tabs.title_action(action, window, &scene.settings)
            || tabs.search_action(action, &scene.settings))
    {
        changed = true;
    } else if let Some(action) = action {
        changed = tabs.action(action, window, scene, session, true)?;
        if tabs.items.is_empty() {
            return Ok(true);
        }
        let tab = tabs.items.get_mut(tabs.active).ok_or(())?;
        if tab.font_size.apply(action) {
            // New cell size: rebuild geometry, frame and glyph atlas now; the
            // next layout reflows the grid and resizes the PTY to fill the window.
            tab.viewport = None;
            scene.capture(tab, session)?;
            changed = true;
        } else if changed {
            if let Some(inspector) = &mut tab.input.inspector {
                inspector.last.clear();
                inspector.refresh = 0;
            }
            window.render_hold_timer(tab.terminal.mode(2026));
            scene.capture(tab, session)?;
        } else {
            scene.action(
                action,
                window,
                &mut tab.terminal,
                &mut tab.input,
                &mut tab.mouse,
                session,
            );
        }
        if action == v7_core::bindings::Action::Reload {
            tabs.reload(window, scene, session)?;
        }
    }
    let tab = tabs.items.get_mut(tabs.active).ok_or(())?;
    if let Some(needle) = window.search_text() {
        tab.search.set_needle(&mut tab.terminal, &needle);
        changed = true;
    }
    tab.input.inspector_visibility(window.inspector_open());
    if let Some(inspector) = &mut tab.input.inspector {
        inspector.matched = action.map_or_else(String::new, v7_core::bindings::Action::label);
    }
    let (updated, exited) = scene.input(
        &mut tab.mouse,
        window,
        &mut tab.terminal,
        &mut tab.input,
        skip,
    )?;
    scene.paste_failed(window, &mut tab.mouse);
    changed |= updated || action.is_some();
    Ok(tabs.finish_output(window, scene, exited)? || changed)
}
impl Presentation {
    /// Show a tab: its screen, at its font size, with a fresh frame and atlas,
    /// and its search highlights.
    fn capture(&mut self, tab: &mut Tab, session: Session<'_>) -> Result<(), ()> {
        let (terminal, mouse) = (&mut tab.terminal, &tab.mouse);
        self.font_size = tab.font_size;
        self.state = v7_vt::render::RenderState::new().map_err(|_| ())?;
        self.state.update(terminal).map_err(|_| ())?;
        self.screen = Screen::capture(&mut self.state)?;
        self.geometry = geometry_size(
            &self.screen,
            &mut self.engine,
            &self.attrs,
            pixels(self.font_size),
        )?;
        // The rebuilt frame keeps these highlights if they fit its grid.
        self.frame.highlights.clear();
        self.frame.highlights.extend_from_slice(tab.search.cells());
        self.rebuild(
            (self.frame.width, self.frame.height),
            session.sprites,
            mouse.selection,
        )
        .map_err(|_| ())
    }
}

impl Presentation {
    /// Cell geometry at `font_size`: the shown one when it is the active
    /// size, else measured (a background tab zoomed differently).
    fn geometry_for(&mut self, font_size: FontSize) -> Result<v7_core::Geometry, ()> {
        if font_size.points.to_bits() == self.font_size.points.to_bits() {
            return Ok(self.geometry);
        }
        geometry_size(
            &self.screen,
            &mut self.engine,
            &self.attrs,
            pixels(font_size),
        )
    }
}

fn next_id() -> u64 {
    static NEXT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, core::sync::atomic::Ordering::Relaxed)
}
