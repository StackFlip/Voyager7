use v7_core::rich_copy::{Colors, Look, cf_html, html, rtf};

fn palette() -> [[u8; 3]; 256] {
    let mut palette = [[0; 3]; 256];
    palette[1] = [0xcc, 0x66, 0x66];
    palette[4] = [0x81, 0xa2, 0xbe];
    palette
}
fn colors(palette: &[[u8; 3]; 256]) -> Colors<'_> {
    Colors {
        foreground: [0xff, 0xff, 0xff],
        background: [0x28, 0x2c, 0x34],
        palette,
    }
}
fn look(defaults: bool) -> Look<'static> {
    Look {
        families: &[],
        size: 12.0,
        defaults,
    }
}

#[test]
fn mixed_html_colours_styled_runs_and_leaves_defaults_to_the_document() {
    let palette = palette();
    // Ghostty's `vt` selection format: a reset before each style.
    let vt = "plain \x1b[0m\x1b[1m\x1b[38;5;1mred\x1b[0m\r\n\x1b[0m\x1b[3m\x1b[4m\x1b[48;2;1;2;3mx<y\x1b[0m";
    let out = html(vt, &colors(&palette), &look(false));
    assert_eq!(
        out,
        "<div style=\"font-family:'Cascadia Mono','Consolas',monospace;font-size:12pt;white-space:pre;\">\
         plain <span style=\"color:#cc6666;font-weight:bold;\">red</span><br>\
         <span style=\"background-color:#010203;font-style:italic;text-decoration:underline;\">x&lt;y</span></div>"
    );
}

#[test]
fn html_copy_keeps_default_colours_and_the_configured_font() {
    let palette = palette();
    let families = [String::from("Fira Code")];
    let look = Look {
        families: &families,
        size: 10.5,
        defaults: true,
    };
    let out = html("a", &colors(&palette), &look);
    assert!(out.starts_with(
        "<div style=\"font-family:'Fira Code','Cascadia Mono','Consolas',monospace;font-size:11pt;\
         white-space:pre;color:#ffffff;background-color:#282c34;\">a</div>"
    ));
}

#[test]
fn spaces_that_word_processors_collapse_are_non_breaking() {
    let palette = palette();
    let out = html("  a  b\nc d", &colors(&palette), &look(false));
    assert!(out.contains(">&nbsp;&nbsp;a &nbsp;b<br>c d</div>"), "{out}");
}

#[test]
fn non_ascii_becomes_character_references_and_links_anchor() {
    let palette = palette();
    let vt = "\x1b]8;;https://x.test/?a=1&b\x1b\\مر😀\x1b]8;;\x1b\\ é";
    let out = html(vt, &colors(&palette), &look(false));
    assert!(
        out.contains("<a href=\"https://x.test/?a=1&amp;b\">&#1605;&#1585;&#128512;</a> &#233;"),
        "{out}"
    );
    assert!(out.is_ascii());
}

#[test]
fn inverse_and_faint_resolve_against_the_terminal_colours() {
    let palette = palette();
    let out = html(
        "\x1b[0m\x1b[7mi\x1b[0m\x1b[2mf",
        &colors(&palette),
        &look(false),
    );
    assert!(
        out.contains("<span style=\"color:#282c34;background-color:#ffffff;\">i</span>"),
        "{out}"
    );
    assert!(
        out.contains("<span style=\"color:#939599;\">f</span>"),
        "{out}"
    );
}

#[test]
fn cf_html_offsets_point_at_the_document_and_fragment() {
    let fragment = "<div>x</div>";
    let out = cf_html(fragment);
    let field = |name: &str| -> usize {
        let start = out.find(name).unwrap() + name.len();
        out[start..start + 10].parse().unwrap()
    };
    assert!(out.starts_with("Version:0.9\r\nStartHTML:"));
    assert_eq!(&out[field("StartHTML:")..field("StartHTML:") + 6], "<html>");
    assert_eq!(
        &out[field("StartFragment:")..field("EndFragment:")],
        fragment
    );
    assert_eq!(field("EndHTML:"), out.len());
    assert!(out[..field("StartFragment:")].ends_with("<!--StartFragment-->"));
}

#[test]
fn rtf_has_a_colour_table_runs_and_unicode_escapes() {
    let palette = palette();
    let vt = "\x1b[0m\x1b[1m\x1b[38;5;4mok\x1b[0m {x}\r\n\x1b[0m\x1b[9mé😀";
    let out = rtf(vt, &colors(&palette), &look(false));
    assert_eq!(
        out,
        "{\\rtf1\\ansi\\deff0\\uc1{\\fonttbl{\\f0\\fmodern\\fprq1 Cascadia Mono{\\*\\falt Consolas};}}\
         {\\colortbl ;\\red129\\green162\\blue190;}\\f0\\fs24 \
         {\\cf1\\b ok}{ \\{x\\}}\\line\r\n{\\strike \\u233?\\u-10179?\\u-8704?}}"
    );
}

#[test]
fn rtf_copy_with_defaults_sets_the_document_colours() {
    let palette = palette();
    let out = rtf("a", &colors(&palette), &look(true));
    assert!(out.contains(
        "{\\colortbl ;\\red255\\green255\\blue255;\\red40\\green44\\blue52;}\\f0\\fs24 \\cf1\\chcbpat2\\cb2\\highlight2 {a}}"
    ), "{out}");
}

#[test]
fn cursor_forward_over_empty_cells_becomes_spaces() {
    // Ghostty's vt format skips cells without text with CSI n C (the
    // Windows 7 console leaves spaces empty).
    let palette = palette();
    let vt = "\x1b[0m\x1b[38;5;1mERROR\x1b[1C\x1b[0mplain\x1b[3Cx\x1b[Cy";
    let out = html(vt, &colors(&palette), &look(false));
    assert!(
        out.contains("<span style=\"color:#cc6666;\">ERROR</span><span style=\"color:#cc6666;\"> </span>plain &nbsp;&nbsp;x y</div>"),
        "{out}"
    );
    let long = "a\x1b[100Cb";
    let out = rtf(long, &colors(&palette), &look(false));
    assert!(
        out.contains(&format!(
            "{{a}}{{{}}}{{b}}",
            " ".repeat(64) + "}{" + &" ".repeat(36)
        )),
        "{out}"
    );
}
