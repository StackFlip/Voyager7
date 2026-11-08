//! Window-owned sessions; only the active capture reaches the shared renderer.
use super::{
    Presentation, RenderHold, Screen, Session, String, Vec, bound_action, capture_diagnostic,
    diagnostic_path, diagnostic_write, geometry_size, install_clipboard, platform, resized_grid,
    vec,
};
const MAX_TABS: usize = 64;
struct Tab {
    terminal: v7_vt::Terminal,
    input: crate::backend::SurfaceInput,
    mouse: crate::mouse::Input,
    hold: RenderHold,
    title: String,
    grid: (u16, u16),
}
impl Tab {
    fn new(
        window: &platform::Window,
        scene: &Presentation,
        session: Session<'_>,
    ) -> Result<Self, ()> {
        let mut terminal =
            v7_vt::Terminal::new(scene.screen.cols, scene.screen.rows).map_err(|_| ())?;
        terminal
            .set_colors(&scene.settings.colors)
            .map_err(|_| ())?;
        if !v7_backend_conpty::ConPty::available() {
            terminal.write(b"ConPTY unavailable. Windows 7 Backends are not implemented yet.\r\n");
        }
        let (input, mouse) = scene.surface_input(window, &mut terminal, session)?;
        Ok(Self {
            terminal,
            input,
            mouse,
            hold: RenderHold::default(),
            title: String::new(),
            grid: (scene.screen.cols, scene.screen.rows),
        })
    }
    fn title(&mut self, shell: Option<&str>) {
        let report = self.terminal.inspector_screen();
        self.title = if report.title.is_empty() {
            let shell = shell.unwrap_or("Voyager7").trim();
            let command = if let Some(quoted) = shell.strip_prefix('"') {
                quoted.split('"').next().unwrap_or("Voyager7")
            } else {
                shell.split_whitespace().next().unwrap_or("Voyager7")
            };
            command
                .rsplit(['\\', '/'])
                .next()
                .unwrap_or("Voyager7")
                .into()
        } else {
            report.title
        };
    }
}
struct Tabs {
    items: Vec<Tab>,
    active: usize,
    capture: bool,
}
impl Tabs {
    fn action(
        &mut self,
        action: v7_core::bindings::Action,
        window: &platform::Window,
        scene: &Presentation,
        session: Session<'_>,
    ) -> Result<bool, ()> {
        use v7_core::bindings::Action;
        let count = self.items.len();
        match action {
            Action::NewTab => {
                if count < MAX_TABS {
                    let tab = Tab::new(window, scene, session)?;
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
            Action::NextTab => self.active = (self.active + 1) % count,
            Action::PreviousTab => self.active = (self.active + count - 1) % count,
            Action::LastTab => self.active = count - 1,
            Action::GotoTab(n) => {
                if usize::from(n) <= count {
                    self.active = usize::from(n) - 1;
                }
            }
            Action::MoveTab(n) => {
                let target = usize::try_from(
                    (i64::try_from(self.active).map_err(|_| ())? + i64::from(n))
                        .rem_euclid(i64::try_from(count).map_err(|_| ())?),
                )
                .map_err(|_| ())?;
                let tab = self.items.remove(self.active);
                self.items.insert(target, tab);
                self.active = target;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
    fn close(&mut self, index: usize) {
        if index >= self.items.len() {
            return;
        }
        self.capture = true;
        self.items.remove(index);
        if index < self.active {
            self.active -= 1;
        }
        self.active = self.active.min(self.items.len().saturating_sub(1));
    }
    fn layout(
        &mut self,
        window: &mut platform::Window,
        scene: &mut Presentation,
    ) -> Result<bool, ()> {
        let model: Vec<_> = self
            .items
            .iter()
            .enumerate()
            .map(|(i, t)| (t.title.clone(), i == self.active))
            .collect();
        let top = window.tabs(&model, scene.settings.tab_bar);
        let mut changed = top != scene.top;
        scene.top = top;
        let geometry = geometry_size(
            &scene.screen,
            &mut scene.engine,
            &scene.attrs,
            scene.settings.font.size * 4.0 / 3.0,
        )?;
        scene.geometry = geometry;
        let size = window.client_size().map_err(|_| ())?;
        if size.0 == 0 || size.1 == 0 || window.sizing() {
            return Ok(changed);
        }
        let grid = resized_grid(size.0, size.1, geometry)?;
        for (index, tab) in self.items.iter_mut().enumerate() {
            if tab.grid == grid {
                continue;
            }
            changed |= index == self.active;
            tab.grid = grid;
            tab.terminal.resize(grid.0, grid.1).map_err(|_| ())?;
            tab.input.resize(grid.0, grid.1, &mut tab.terminal)?;
        }
        Ok(changed)
    }
    fn reload(
        &mut self,
        window: &platform::Window,
        scene: &Presentation,
        session: Session<'_>,
    ) -> Result<(), ()> {
        for tab in &mut self.items {
            tab.terminal
                .set_colors(&scene.settings.colors)
                .map_err(|_| ())?;
            tab.input.settings = scene.settings.interaction.clone();
            tab.mouse.settings = scene.settings.interaction.clone();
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
            )?;
        }
        Ok(())
    }
}
#[allow(clippy::too_many_lines)] // Bounded message batch followed by one presentation.
pub(super) fn run(
    mut window: platform::Window,
    terminal: &mut v7_vt::Terminal,
    mut scene: Presentation,
    session: Session<'_>,
) -> Result<(), ()> {
    let (input, mouse) = scene.surface_input(&window, terminal, session)?;
    let terminal = core::mem::replace(terminal, v7_vt::Terminal::new(1, 1).map_err(|_| ())?);
    let mut tabs = Tabs {
        items: vec![Tab {
            terminal,
            input,
            mouse,
            hold: RenderHold::default(),
            title: String::new(),
            grid: (scene.screen.cols, scene.screen.rows),
        }],
        active: 0,
        capture: false,
    };
    let mut consumed = v7_core::bindings::Presses::default();
    let arguments = platform::arguments();
    let diagnostic = diagnostic_path(&arguments);
    let (mut dispatches, mut builds, mut changed) = (0_u64, 1_u64, false);
    loop {
        let mut events = platform::Events::default();
        for index in 0..256 {
            if index > 0 && !window.pending() {
                break;
            }
            let Some(event) = window.dispatch().map_err(|_| ())? else {
                return Ok(());
            };
            events.merge(event);
            dispatches += 1;
            changed |= dispatch(&mut tabs, &mut window, &mut scene, session, &mut consumed)?;
            if tabs.items.is_empty() {
                return Ok(());
            }
        }
        events.merge(window.events());
        if diagnostic.is_some() && events.surface() {
            let tab = tabs.items.get_mut(tabs.active).ok_or(())?;
            diagnostic_write(&mut tab.terminal, &arguments)?;
            capture_diagnostic(&mut tab.input, &arguments);
            changed = true;
        }
        for tab in &mut tabs.items {
            tab.title(session.shell);
        }
        let layout = tabs.layout(&mut window, &mut scene)?;
        let tab = tabs.items.get_mut(tabs.active).ok_or(())?;
        window.title(&tab.title);
        if tabs.capture {
            if let Some(inspector) = &mut tab.input.inspector {
                inspector.last.clear();
                inspector.refresh = 0;
            }
            window.render_hold_timer(tab.terminal.mode(2026));
            scene.capture(&mut tab.terminal, &tab.mouse, session)?;
            tabs.capture = false;
        }
        if window.inspector_open() {
            scene.refresh_inspector(&window, &tab.terminal, &mut tab.input);
        }
        let size = window.client_size().map_err(|_| ())?;
        if !tab.hold.active(&mut tab.terminal, &window, &mut changed)?
            && size.0 > 0
            && size.1 > 0
            && !window.sizing()
        {
            builds += scene.present_changes(
                size,
                &mut tab.terminal,
                &mut tab.input,
                &mut tab.mouse,
                session,
                changed || layout,
                (events.exposed(), window.focused()),
            )?;
            changed = false;
        }
        if events.diagnostic()
            && let Some(path) = &diagnostic
        {
            scene.snapshot(path, dispatches, builds)?;
            scene.snapshot_grid(path, &tab.terminal, &arguments)?;
        }
    }
}
fn dispatch(
    tabs: &mut Tabs,
    window: &mut platform::Window,
    scene: &mut Presentation,
    session: Session<'_>,
    consumed: &mut v7_core::bindings::Presses,
) -> Result<bool, ()> {
    let (skip, action) = bound_action(window, &scene.settings.bindings, consumed);
    let mut changed = false;
    if let Some(action) = action {
        changed = tabs.action(action, window, scene, session)?;
        if tabs.items.is_empty() {
            return Ok(true);
        }
        let tab = tabs.items.get_mut(tabs.active).ok_or(())?;
        if changed {
            if let Some(inspector) = &mut tab.input.inspector {
                inspector.last.clear();
                inspector.refresh = 0;
            }
            window.render_hold_timer(tab.terminal.mode(2026));
            scene.capture(&mut tab.terminal, &tab.mouse, session)?;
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
    changed |= updated || action.is_some();
    let mut ended = Vec::new();
    if exited {
        ended.push(tabs.active);
    }
    for (index, tab) in tabs.items.iter_mut().enumerate() {
        if index == tabs.active {
            continue;
        }
        if tab.input.background(window, &mut tab.terminal)? {
            ended.push(index);
        }
    }
    ended.sort_unstable();
    for index in ended.into_iter().rev() {
        tabs.close(index);
        changed = true;
    }
    Ok(changed)
}
impl Presentation {
    fn capture(
        &mut self,
        terminal: &mut v7_vt::Terminal,
        mouse: &crate::mouse::Input,
        session: Session<'_>,
    ) -> Result<(), ()> {
        self.state = v7_vt::render::RenderState::new().map_err(|_| ())?;
        self.state.update(terminal).map_err(|_| ())?;
        self.screen = Screen::capture(&mut self.state)?;
        self.geometry = geometry_size(
            &self.screen,
            &mut self.engine,
            &self.attrs,
            self.settings.font.size * 4.0 / 3.0,
        )?;
        self.rebuild(
            (self.frame.width, self.frame.height),
            session.sprites,
            mouse.selection,
        )
        .map_err(|_| ())
    }
}
