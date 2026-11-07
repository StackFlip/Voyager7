//! Replay selection gestures against the same snapshot used by rendering.
use crate::{screen::Screen, selection::Selection};
use v7_vt::{Terminal, render::RenderState};
pub fn run() -> Result<(), ()> {
    let mut terminal = Terminal::new(40, 3).map_err(|_| ())?;
    terminal.write(b"before Corporation. after");
    let mut state = RenderState::new().map_err(|_| ())?;
    state.update(&mut terminal).map_err(|_| ())?;
    let screen = Screen::capture(&mut state)?;
    let mut selection = Selection::default();
    selection.start(11);
    selection.expand_with_boundaries(&screen, false, " ");
    for (cell, expected) in [
        (11, "Corporation."),
        (12, "Corporation."),
        (22, "Corporation. after"),
        (2, "before Corporation."),
    ] {
        selection.extend(cell, &screen, " ");
        terminal
            .select(selection.anchor.map(|a| (a, selection.end)), 40)
            .map_err(|_| ())?;
        if terminal.selected_text(true).map_err(|_| ())? != expected {
            return Err(());
        }
    }
    Ok(())
}
