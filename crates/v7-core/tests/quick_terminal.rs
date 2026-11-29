use v7_core::quick_terminal::{
    DURATION_DEFAULT_MS, Interactivity, KEYS, Position, QuickTerminal, Rect, Screen, Size, Slide,
    ease_in,
};

fn area(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
    Rect {
        left,
        top,
        right,
        bottom,
    }
}

#[test]
fn defaults_are_ghosttys() {
    let q = QuickTerminal::default();
    assert_eq!(q.position, Position::Top);
    assert_eq!(q.screen, Screen::Main);
    assert_eq!(q.duration_ms, DURATION_DEFAULT_MS);
    assert_eq!(q.duration_ms, 200);
    // Ghostty's default outside macOS.
    assert!(!q.autohide);
    assert_eq!(q.interactivity, Interactivity::OnDemand);
    assert_eq!(q.size, (None, None));
}

#[test]
fn every_key_takes_its_values_and_empty_resets() {
    let mut q = QuickTerminal::default();
    for (key, good, bad) in [
        ("quick-terminal-position", "bottom", "middle"),
        ("quick-terminal-screen", "mouse", "second"),
        ("quick-terminal-animation-duration", "0.5", "fast"),
        ("quick-terminal-autohide", "true", "yes"),
        ("quick-terminal-keyboard-interactivity", "none", "always"),
        ("quick-terminal-space-behavior", "remain", "stay"),
        ("gtk-quick-terminal-layer", "overlay", "middle"),
        ("quick-terminal-size", "50%,500px", "50"),
    ] {
        assert!(KEYS.contains(&key), "{key}");
        assert!(q.set(key, good), "{key}={good}");
        assert!(!q.set(key, bad), "{key}={bad}");
        assert!(q.set(key, ""), "{key}=");
    }
    assert!(q.set("gtk-quick-terminal-namespace", "anything"));
    assert_eq!(q, QuickTerminal::default());
    assert!(!q.set("window-width", "10"));
}

#[test]
fn values_apply() {
    let mut q = QuickTerminal::default();
    assert!(q.set("quick-terminal-position", "right"));
    assert!(q.set("quick-terminal-screen", "macos-menu-bar"));
    assert!(q.set("quick-terminal-autohide", "true"));
    assert!(q.set("quick-terminal-keyboard-interactivity", "exclusive"));
    assert_eq!(q.position, Position::Right);
    assert_eq!(q.screen, Screen::MenuBar);
    assert!(q.autohide);
    assert_eq!(q.interactivity, Interactivity::Exclusive);
}

#[test]
fn sizes_parse_as_ghostty() {
    assert_eq!(Size::parse("20%"), Some(Size::Percent(20.0)));
    assert_eq!(Size::parse("300px"), Some(Size::Pixels(300)));
    assert_eq!(Size::Pixels(300).pixels(0, 144), 450);
    assert_eq!(Size::Percent(50.0).pixels(1000, 144), 500);
    for bad in ["300", "", "-5%", "x%", "1.5px", "px", "nan%"] {
        assert_eq!(Size::parse(bad), None, "{bad}");
    }
    let mut q = QuickTerminal::default();
    assert!(q.set("quick-terminal-size", " 50% , 500px "));
    assert_eq!(q.size, (Some(Size::Percent(50.0)), Some(Size::Pixels(500))));
    assert!(q.set("quick-terminal-size", "200px"));
    assert_eq!(q.size, (Some(Size::Pixels(200)), None));
    assert!(!q.set("quick-terminal-size", "1px,2px,3px"));
    assert!(!q.set("quick-terminal-size", ",2px"));
}

#[test]
fn durations_are_seconds_capped() {
    let mut q = QuickTerminal::default();
    assert!(q.set("quick-terminal-animation-duration", "0"));
    assert_eq!(q.duration_ms, 0);
    assert!(q.set("quick-terminal-animation-duration", "0.35"));
    assert_eq!(q.duration_ms, 350);
    assert!(q.set("quick-terminal-animation-duration", "60"));
    assert_eq!(q.duration_ms, 5000);
    assert!(q.set("quick-terminal-animation-duration", "-1"));
    assert_eq!(q.duration_ms, 0);
    assert!(!q.set("quick-terminal-animation-duration", "NaN"));
}

#[test]
fn dimensions_follow_calculate() {
    let mut q = QuickTerminal::default();
    // Top: full width, 400 px tall.
    assert_eq!(q.dimensions(1920, 1040, 96), (1920, 400));
    assert!(q.set("quick-terminal-size", "50%,1000px"));
    assert_eq!(q.dimensions(1920, 1040, 96), (1000, 520));
    assert!(q.set("quick-terminal-position", "left"));
    // Left: primary is the width; the secondary (1000 px) is the height,
    // kept on the screen.
    assert_eq!(q.dimensions(1920, 800, 96), (960, 800));
    assert!(q.set("quick-terminal-size", ""));
    assert_eq!(q.dimensions(1920, 1040, 96), (400, 1040));
    assert!(q.set("quick-terminal-position", "center"));
    assert_eq!(q.dimensions(1920, 1040, 96), (800, 400));
    // A portrait monitor swaps the axes.
    assert_eq!(q.dimensions(1040, 1920, 96), (400, 800));
    assert!(q.set("quick-terminal-size", "150%"));
    assert_eq!(q.dimensions(1000, 500, 96), (1000, 400));
    assert!(q.set("quick-terminal-size", "0%"));
    assert_eq!(q.dimensions(1000, 500, 96), (1, 400));
}

#[test]
fn place_rests_on_the_edge_and_starts_outside() {
    let mut q = QuickTerminal::default();
    let work = area(0, 0, 1920, 1040);
    let (rest, start) = q.place(work, 96);
    assert_eq!(rest, area(0, 0, 1920, 400));
    assert_eq!(start, area(0, -400, 1920, 0));
    assert!(q.set("quick-terminal-size", "50%,50%"));
    assert!(q.set("quick-terminal-position", "bottom"));
    let (rest, start) = q.place(area(100, 0, 1100, 1000), 96);
    assert_eq!(rest, area(350, 500, 850, 1000));
    assert_eq!(start, area(350, 1000, 850, 1500));
    assert!(q.set("quick-terminal-position", "left"));
    let (rest, start) = q.place(area(100, 0, 1100, 1000), 96);
    assert_eq!(rest, area(100, 250, 600, 750));
    assert_eq!(start, area(-400, 250, 100, 750));
    assert!(q.set("quick-terminal-position", "right"));
    let (rest, start) = q.place(area(100, 0, 1100, 1000), 96);
    assert_eq!(rest, area(600, 250, 1100, 750));
    assert_eq!(start, area(1100, 250, 1600, 750));
    assert!(q.set("quick-terminal-position", "center"));
    let (rest, start) = q.place(area(100, 0, 1100, 1000), 96);
    assert_eq!(rest, area(350, 250, 850, 750));
    assert_eq!(start, rest);
    // A second monitor left of the primary has negative coordinates.
    assert!(q.set("quick-terminal-position", "top"));
    assert!(q.set("quick-terminal-size", ""));
    let (rest, start) = q.place(area(-1280, 0, 0, 984), 96);
    assert_eq!(rest, area(-1280, 0, 0, 400));
    assert_eq!(start.top, -400);
}

#[test]
fn rectangles() {
    let a = area(0, 0, 10, 10);
    assert!(a.intersects(&area(5, 5, 15, 15)));
    assert!(!a.intersects(&area(10, 0, 20, 10)));
    assert!(!a.intersects(&area(0, -10, 10, 0)));
    assert_eq!(a.union(&area(0, -10, 10, 0)), area(0, -10, 10, 10));
}

#[test]
fn ease_in_is_macos_curve() {
    assert!(ease_in(0.0).abs() < 1e-4);
    assert!((ease_in(1.0) - 1.0).abs() < 1e-4);
    // cubic-bezier(0.42, 0, 1, 1) at x = 0.5 is about 0.315.
    assert!((ease_in(0.5) - 0.315).abs() < 0.01, "{}", ease_in(0.5));
    let mut last = 0.0;
    for i in 0..=100 {
        #[allow(clippy::cast_precision_loss)]
        let y = ease_in(i as f32 / 100.0);
        assert!(y >= last);
        last = y;
    }
    assert!((ease_in(-1.0)).abs() < 1e-4);
    assert!((ease_in(2.0) - 1.0).abs() < 1e-4);
}

#[test]
fn slides_arrive_on_time() {
    let slide = Slide {
        from: area(0, -400, 1920, 0),
        to: area(0, 0, 1920, 400),
        start_ms: 1000,
        duration_ms: 200,
    };
    assert_eq!(slide.at(1000), (slide.from, false));
    let (mid, done) = slide.at(1100);
    assert!(!done);
    assert!(mid.top > -400 && mid.top < 0, "{mid:?}");
    assert_eq!(mid.bottom - mid.top, 400);
    assert_eq!(mid.right - mid.left, 1920);
    assert_eq!(slide.at(1200), (slide.to, true));
    assert_eq!(slide.at(5000), (slide.to, true));
    // A clock that went backwards stays at the start.
    assert_eq!(slide.at(0).0, slide.from);
    let instant = Slide {
        duration_ms: 0,
        ..slide
    };
    assert_eq!(instant.at(1000), (slide.to, true));
}

#[test]
fn pixels_follow_the_monitor_dpi() {
    let mut q = QuickTerminal::default();
    // At 150%: Ghostty's 400 px default is 600 physical pixels; the full
    // width stays the screen's.
    assert_eq!(q.dimensions(2880, 1560, 144), (2880, 600));
    assert!(q.set("quick-terminal-size", "300px,50%"));
    assert_eq!(q.dimensions(2880, 1560, 144), (1440, 450));
    assert!(q.set("quick-terminal-position", "center"));
    assert!(q.set("quick-terminal-size", ""));
    assert_eq!(q.dimensions(2880, 1560, 144), (1200, 600));
    let (rest, start) = q.place(area(0, 0, 2880, 1560), 144);
    assert_eq!(rest, area(840, 480, 2040, 1080));
    assert_eq!(start, rest);
}
