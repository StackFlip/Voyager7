#![allow(clippy::unwrap_used)]
use v7_vt::Terminal;
fn replies(terminal: &mut Terminal, query: &[u8]) -> String {
    terminal.write(query);
    let mut output = [0; 4096];
    let count = terminal.replies(&mut output).unwrap();
    String::from_utf8(output.get(..count).unwrap().to_vec()).unwrap()
}
#[test]
fn configured_defaults_survive_osc_overrides_and_resets() {
    let mut terminal = Terminal::new(10, 2).unwrap();
    let mut colors = terminal.colors.clone();
    colors.set("background", "#123456");
    colors.set("foreground", "#abcdef");
    colors.set("palette", "7=#112233");
    colors.set("cursor-color", "#445566");
    terminal.set_colors(&colors).unwrap();
    let query = b"\x1b]10;?\x07\x1b]11;?\x07\x1b]4;7;?\x07\x1b]12;?\x07";
    let initial = replies(&mut terminal, query);
    assert!(initial.contains("abab/cdcd/efef"), "{initial:?}");
    assert!(initial.contains("1212/3434/5656"), "{initial:?}");
    assert!(initial.contains("1111/2222/3333"), "{initial:?}");
    assert!(initial.contains("4444/5555/6666"), "{initial:?}");
    terminal
        .write(b"\x1b]10;#ff0000\x07\x1b]11;#00ff00\x07\x1b]4;7;#0000ff\x07\x1b]12;#ffffff\x07");
    assert_ne!(replies(&mut terminal, query), initial);
    terminal.write(b"\x1b]110\x07\x1b]111\x07\x1b]104;7\x07\x1b]112\x07");
    assert_eq!(replies(&mut terminal, query), initial);
}
#[test]
fn default_render_colors_and_palette_are_distinct() {
    let mut terminal = Terminal::new(10, 2).unwrap();
    terminal.write(b"A\x1b[37;40mB");
    let mut state = v7_vt::render::RenderState::new().unwrap();
    state.update(&mut terminal).unwrap();
    assert_eq!(state.foreground, [255; 3]);
    assert_eq!(state.background, [40, 44, 52]);
    state.next_dirty_row().unwrap();
    let mut text = [0; 64];
    let (_, _, a) = state.cell(0, &mut text).unwrap();
    let (_, _, b) = state.cell(1, &mut text).unwrap();
    assert_eq!(a.background, [40, 44, 52]);
    assert_eq!(b.background, [29, 31, 33]);
}
