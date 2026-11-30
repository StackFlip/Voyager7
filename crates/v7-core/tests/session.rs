use v7_core::session::{
    OUTPUT_BYTES_MAX, SavedSurface, SavedTab, SavedWindow, Session, output_name, output_tail,
};
use v7_core::split_tree::{Layout, Shape};

fn sample() -> Session {
    let split = Shape::Split {
        layout: Layout::Horizontal,
        ratio: 0.25,
    };
    Session {
        windows: vec![
            SavedWindow {
                rect: [-1200, 40, -200, 700],
                maximized: false,
                active: 1,
                tabs: vec![
                    SavedTab {
                        shape: vec![Shape::Leaf],
                        focused: 0,
                        zoomed: None,
                        title: None,
                        surfaces: vec![SavedSurface {
                            centipoints: 1200,
                            profile: Some("PowerShell".into()),
                            cwd: Some(r"C:\Users\Sal\My Projects".into()),
                            title: None,
                            output: Some("0.vt".into()),
                        }],
                    },
                    SavedTab {
                        shape: vec![split, Shape::Leaf, Shape::Leaf],
                        focused: 1,
                        zoomed: Some(1),
                        title: Some("build\tlogs\\x\nnext".into()),
                        surfaces: vec![
                            SavedSurface {
                                centipoints: 1350,
                                ..SavedSurface::default()
                            },
                            SavedSurface {
                                centipoints: 1200,
                                cwd: Some(r"\\wsl$\Ubuntu\home".into()),
                                title: Some("tail".into()),
                                ..SavedSurface::default()
                            },
                        ],
                    },
                ],
            },
            SavedWindow {
                rect: [0, 0, 800, 600],
                maximized: true,
                active: 0,
                tabs: vec![SavedTab {
                    shape: vec![Shape::Leaf],
                    focused: 0,
                    zoomed: None,
                    title: None,
                    surfaces: vec![SavedSurface::default()],
                }],
            },
        ],
    }
}

#[test]
fn state_round_trips() {
    let session = sample();
    let text = session.serialize();
    assert!(text.starts_with("voyager7-session 1\n"));
    assert!(text.ends_with("end\n"));
    assert_eq!(Session::parse(&text), Some(session));
    assert_eq!(
        Session::parse(&Session::default().serialize()),
        Some(Session::default())
    );
}

#[test]
fn anything_broken_is_dropped_whole() {
    let text = sample().serialize();
    assert!(Session::parse("").is_none());
    assert!(Session::parse("voyager7-session 2\nend\n").is_none());
    // Truncated: no end line.
    assert!(Session::parse(text.trim_end_matches("end\n")).is_none());
    // Lines after the end.
    assert!(Session::parse(&format!("{text}window\t0\t0\t1\t1\t0\t0\n")).is_none());
    // A tab before any window, a leaf before any tab.
    assert!(Session::parse("voyager7-session 1\ntab\t0\t-\t\nend\n").is_none());
    assert!(
        Session::parse("voyager7-session 1\nwindow\t0\t0\t1\t1\t0\t0\nleaf\t1\t\t\t\t\nend\n")
            .is_none()
    );
    // A window without tabs, an active tab past the last.
    assert!(Session::parse("voyager7-session 1\nwindow\t0\t0\t1\t1\t0\t0\nend\n").is_none());
    let one =
        "voyager7-session 1\nwindow\t0\t0\t1\t1\t0\t1\ntab\t0\t-\t\nleaf\t1200\t\t\t\t\nend\n";
    assert!(Session::parse(one).is_none());
    assert!(Session::parse(&one.replace("\t0\t1\n", "\t0\t0\n")).is_some());
    // A split without its second side, a focused leaf past the last.
    assert!(
        Session::parse(
            &one.replace("\t0\t1\n", "\t0\t0\n")
                .replace("tab\t0", "tab\t3")
        )
        .is_none()
    );
    let half = one
        .replace("\t0\t1\n", "\t0\t0\n")
        .replace("leaf", "split\th\t0.5\nleaf");
    assert!(Session::parse(&half).is_none());
    // A bad escape, a bad number.
    assert!(
        Session::parse(
            &one.replace("\t0\t1\n", "\t0\t0\n")
                .replace("tab\t0\t-\t", "tab\t0\t-\t\\q")
        )
        .is_none()
    );
    assert!(Session::parse(&one.replace("1200", "12.5")).is_none());
}

#[test]
fn output_names_stay_in_the_folder() {
    assert!(output_name("0.vt"));
    assert!(output_name("123456.vt"));
    for bad in [
        "",
        ".vt",
        "a.vt",
        "1.txt",
        "..\\1.vt",
        "C:\\x\\1.vt",
        "1234567.vt",
        "1.vt.vt",
    ] {
        assert!(!output_name(bad), "{bad}");
    }
    // A state naming another file keeps the leaf, without output.
    let text = "voyager7-session 1\nwindow\t0\t0\t1\t1\t0\t0\ntab\t0\t-\t\nleaf\t1200\t\t\t\t..\\\\x.vt\nend\n";
    let session = Session::parse(text).unwrap();
    assert_eq!(session.windows[0].tabs[0].surfaces[0].output, None);
}

#[test]
fn output_keeps_whole_lines_within_the_budget() {
    let output = b"one\r\ntwo\r\nthree\r\n";
    assert_eq!(output_tail(output, 100), b"\x1b[0mone\r\ntwo\r\nthree\r\n");
    // Room for 12 bytes after the reset: "two" starts mid-cut, so it goes.
    assert_eq!(output_tail(output, 16), b"\x1b[0mthree\r\n");
    assert!(output_tail(output, 4).is_empty());
    let big = vec![b'x'; OUTPUT_BYTES_MAX * 2];
    let tail = output_tail(&big, OUTPUT_BYTES_MAX);
    assert!(tail.len() <= OUTPUT_BYTES_MAX);
}
