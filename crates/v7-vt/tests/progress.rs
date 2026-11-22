use v7_core::progress::{Report, State};

fn drain(terminal: &mut v7_vt::Terminal) -> Vec<Report> {
    let mut reports = Vec::new();
    terminal.progress_reports(|report| reports.push(report));
    reports
}

#[test]
fn osc_9_4_reports_reach_the_host_in_order() -> Result<(), v7_vt::Error> {
    let mut terminal = v7_vt::Terminal::new(80, 24)?;
    assert!(drain(&mut terminal).is_empty());
    terminal.write(b"\x1b]9;4;1;40\x07\x1b]9;4;4\x1b\\\x1b]9;4;3\x07");
    assert_eq!(
        drain(&mut terminal),
        [
            Report {
                state: State::Set,
                value: Some(40)
            },
            Report {
                state: State::Pause,
                value: None
            },
            Report {
                state: State::Indeterminate,
                value: None
            },
        ]
    );
    assert!(drain(&mut terminal).is_empty());
    terminal.write(b"\x1b]9;4;2;250\x07\x1b]9;4;1\x07\x1b]9;4;0\x07");
    assert_eq!(
        drain(&mut terminal),
        [
            Report {
                state: State::Error,
                value: Some(100)
            },
            // ConEmu: a set without a value is 0 percent.
            Report {
                state: State::Set,
                value: Some(0)
            },
            Report {
                state: State::Remove,
                value: None
            },
        ]
    );
    Ok(())
}

#[test]
fn a_full_reset_removes_progress() -> Result<(), v7_vt::Error> {
    let mut terminal = v7_vt::Terminal::new(80, 24)?;
    terminal.write(b"\x1b]9;4;3\x07");
    let _ = drain(&mut terminal);
    terminal.write(b"\x1bc");
    assert_eq!(
        drain(&mut terminal),
        [Report {
            state: State::Remove,
            value: None
        }]
    );
    Ok(())
}

#[test]
fn a_flood_keeps_only_the_latest_reports() -> Result<(), v7_vt::Error> {
    let mut terminal = v7_vt::Terminal::new(80, 24)?;
    for value in 0..=100_u8 {
        terminal.write(format!("\x1b]9;4;1;{value}\x07").as_bytes());
    }
    let reports = drain(&mut terminal);
    assert_eq!(reports.len(), v7_vt::PROGRESS_QUEUE);
    assert_eq!(
        reports.last(),
        Some(&Report {
            state: State::Set,
            value: Some(100)
        })
    );
    Ok(())
}
