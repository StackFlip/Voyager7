use v7_core::command_finish::{
    Actions, Bell, BellLimit, CommandFinish, Finished, Mark, Timer, When, duration,
};

#[test]
fn defaults_are_ghosttys() {
    let c = CommandFinish::default();
    assert_eq!(c.when, When::Never);
    assert_eq!(
        c.action,
        Actions {
            bell: true,
            notify: false
        }
    );
    assert_eq!(c.after_ms, 5_000);
    assert_eq!(
        c.bell,
        Bell {
            system: false,
            audio: false,
            attention: true,
            title: true,
            border: false
        }
    );
    let entries = c.entries();
    let get = |k: &str| {
        entries
            .iter()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.as_str())
    };
    assert_eq!(get("notify-on-command-finish"), Some("never"));
    assert_eq!(
        get("notify-on-command-finish-action"),
        Some("bell,no-notify")
    );
    assert_eq!(get("notify-on-command-finish-after"), Some("5s"));
    assert_eq!(
        get("bell-features"),
        Some("no-system,no-audio,attention,title,no-border")
    );
}

#[test]
fn values_parse_with_ghosttys_syntax() {
    let mut c = CommandFinish::default();
    assert!(c.set("notify-on-command-finish", "unfocused"));
    assert_eq!(c.when, When::Unfocused);
    assert!(c.set("notify-on-command-finish", "always"));
    assert!(!c.set("notify-on-command-finish", "sometimes"));
    assert_eq!(c.when, When::Always);
    assert!(c.set("notify-on-command-finish", ""));
    assert_eq!(c.when, When::Never);

    // Packed structs start from their defaults: `notify` keeps the bell.
    assert!(c.set("notify-on-command-finish-action", "notify"));
    assert_eq!(
        c.action,
        Actions {
            bell: true,
            notify: true
        }
    );
    assert!(c.set("notify-on-command-finish-action", "no-bell, notify"));
    assert_eq!(
        c.action,
        Actions {
            bell: false,
            notify: true
        }
    );
    assert!(c.set("notify-on-command-finish-action", "false"));
    assert_eq!(c.action, Actions::default());
    assert!(!c.set("notify-on-command-finish-action", "toast"));
    assert_eq!(c.action, Actions::default());
    assert!(c.set("notify-on-command-finish-action", ""));
    assert!(c.action.bell && !c.action.notify);

    assert!(c.set("notify-on-command-finish-after", "1h30m"));
    assert_eq!(c.after_ms, 5_400_000);
    assert!(c.set("notify-on-command-finish-after", "250ms"));
    assert_eq!(c.after_ms, 250);
    assert!(c.set("notify-on-command-finish-after", "0"));
    assert_eq!(c.after_ms, 0);
    assert!(!c.set("notify-on-command-finish-after", "5"));
    assert!(c.set("notify-on-command-finish-after", ""));
    assert_eq!(c.after_ms, 5_000);

    assert!(c.set("bell-features", "system,no-title"));
    assert!(c.bell.system && c.bell.attention && !c.bell.title);
    assert!(c.set("bell-features", "true"));
    assert!(c.bell.audio && c.bell.border);
    assert!(!c.set("bell-features", "flash"));
    assert!(!c.set("bell-sound", "x"));
}

#[test]
fn gtk_decides_by_focus_duration_and_the_one_shot_toggle() {
    let mut c = CommandFinish::default();
    let long = Finished {
        exit_code: Some(0),
        duration_ms: 6_000,
    };
    let none = Actions::default();
    // never: only the one-shot toggle notifies. Unlike Ghostty, it always
    // sends a desktop notification (plus the configured bell), whatever
    // `notify-on-command-finish-action` and `-after` say.
    let told = Actions {
        bell: true,
        notify: true,
    };
    assert_eq!(c.actions(long, false, false), none);
    assert_eq!(c.actions(long, true, true), told);
    let instant = Finished {
        exit_code: Some(0),
        duration_ms: 0,
    };
    assert_eq!(c.actions(instant, true, true), told);
    c.set("notify-on-command-finish-action", "no-bell");
    assert_eq!(
        c.actions(instant, false, true),
        Actions {
            bell: false,
            notify: true
        }
    );
    c.set("notify-on-command-finish-action", "");
    c.set("notify-on-command-finish", "unfocused");
    assert_eq!(c.actions(long, true, false), none);
    assert_eq!(c.actions(long, false, false), c.action);
    c.set("notify-on-command-finish", "always");
    assert_eq!(c.actions(long, true, false), c.action);
    // Without the toggle the command must run longer than the threshold.
    let exactly = Finished {
        duration_ms: 5_000,
        ..long
    };
    assert_eq!(c.actions(exactly, false, false), none);
    assert_eq!(
        c.actions(
            Finished {
                duration_ms: 5_001,
                ..long
            },
            false,
            false
        ),
        c.action
    );
}

#[test]
fn notification_text_is_ghosttys() {
    let ok = Finished {
        exit_code: Some(0),
        duration_ms: 65_230,
    };
    assert_eq!(ok.title(), "Command Succeeded");
    assert_eq!(
        ok.body(),
        "Command took 1m 5s 230ms and exited with code 0."
    );
    let failed = Finished {
        exit_code: Some(2),
        duration_ms: 7_000,
    };
    assert_eq!(failed.title(), "Command Failed");
    assert_eq!(failed.body(), "Command took 7s and exited with code 2.");
    let unknown = Finished {
        exit_code: None,
        duration_ms: 3_600_001,
    };
    assert_eq!(unknown.title(), "Command Finished");
    assert_eq!(unknown.body(), "Command took 1h 1ms.");
}

#[test]
fn durations_format_like_ghostty() {
    assert_eq!(duration(0), "");
    assert_eq!(duration(5_000), "5s");
    assert_eq!(duration(90_061_001), "1d 1h 1m 1s 1ms");
    assert_eq!(duration(8 * 86_400_000), "1w 1d");
    assert_eq!(duration(366 * 86_400_000), "1y 1d");
}

#[test]
fn the_timer_measures_from_c_to_d() {
    let mut t = Timer::default();
    assert_eq!(t.mark(Mark::Prompt, 0), None);
    assert_eq!(t.mark(Mark::Input, 10), None);
    assert_eq!(t.mark(Mark::Output, 100), None);
    // Output may restart the clock (a second C).
    assert_eq!(t.mark(Mark::Output, 200), None);
    assert_eq!(
        t.mark(Mark::End(Some(3)), 7_200),
        Some(Finished {
            exit_code: Some(3),
            duration_ms: 7_000
        })
    );
    // A D without a C (every prompt in some shells) reports nothing.
    assert_eq!(t.mark(Mark::End(Some(0)), 9_000), None);
    // Codes that are not a byte become 1, as in Ghostty.
    for (code, kept) in [(256, 1), (-1, 1), (255, 255)] {
        t.mark(Mark::Output, 0);
        assert_eq!(
            t.mark(Mark::End(Some(code)), 1).map(|f| f.exit_code),
            Some(Some(kept))
        );
    }
    t.mark(Mark::Output, 0);
    assert_eq!(t.mark(Mark::End(None), 1).map(|f| f.exit_code), Some(None));
}

#[test]
fn the_bell_rings_at_most_every_100_ms() {
    let mut limit = BellLimit::default();
    assert!(limit.ring(1_000));
    assert!(!limit.ring(1_099));
    assert!(limit.ring(1_100));
    assert!(!limit.ring(1_150));
}

#[test]
fn bell_audio_keys_are_ghosttys() {
    let mut c = CommandFinish::default();
    assert_eq!(c.audio_path, None);
    assert!((c.audio_volume - 0.5).abs() < f64::EPSILON);
    assert!(c.set("bell-audio-path", r"C:\sounds\bell.wav"));
    assert_eq!(c.audio_path.as_deref(), Some(r"C:\sounds\bell.wav"));
    assert!(c.set("bell-audio-volume", "0.25"));
    assert!((c.audio_volume - 0.25).abs() < f64::EPSILON);
    // Ghostty keeps any number and clamps it to 0..1 when it plays.
    assert!(c.set("bell-audio-volume", "3"));
    assert_eq!(c.volume_per_mille(), 1000);
    assert!(c.set("bell-audio-volume", "-1"));
    assert_eq!(c.volume_per_mille(), 0);
    assert!(!c.set("bell-audio-volume", "loud"));
    assert!(c.set("bell-audio-volume", ""));
    assert_eq!(c.volume_per_mille(), 500);
    assert!(c.set("bell-audio-path", ""));
    assert_eq!(c.audio_path, None);
    let entries = c.entries();
    assert!(entries.contains(&("bell-audio-path".into(), String::new())));
    assert!(entries.contains(&("bell-audio-volume".into(), "0.5".into())));
    assert!(v7_core::command_finish::KEYS.contains(&"bell-audio-path"));
    assert!(v7_core::command_finish::KEYS.contains(&"bell-audio-volume"));
}
