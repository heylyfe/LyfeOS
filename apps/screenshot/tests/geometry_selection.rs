mod common;

use screenshot::{
    logical_to_physical, monitor_at, physical_to_logical, virtual_bounds, Monitor, Point, Rect,
    SelectionError, SelectionMachine, SelectionMode, SelectionState,
};

#[test]
fn virtual_desktop_unions_negative_and_positive_coordinates() {
    let monitors = common::monitors();
    assert_eq!(
        virtual_bounds(&monitors).unwrap(),
        Rect::new(-200, -100, 300, 200)
    );
    assert_eq!(monitor_at(&monitors, Point::new(-200, -100)), Some(0));
    assert_eq!(monitor_at(&monitors, Point::new(-1, 99)), Some(0));
    assert_eq!(monitor_at(&monitors, Point::new(0, 99)), Some(1));
    assert_eq!(monitor_at(&monitors, Point::new(300, 99)), None);
}

#[test]
fn mixed_dpi_conversion_round_trips_relative_to_each_monitor() {
    let monitor = Monitor::new(0, Rect::new(-1920, -200, 0, 880), 144, false);
    let physical = Rect::new(-1920, -200, -1500, 100);
    let logical = physical_to_logical(physical, &monitor).unwrap();
    assert_eq!(logical, Rect::new(0, 0, 280, 200));
    assert_eq!(logical_to_physical(logical, &monitor).unwrap(), physical);

    let high_dpi = Monitor::new(1, Rect::new(0, 0, 1280, 1024), 192, true);
    let logical = Rect::new(10, 20, 110, 220);
    assert_eq!(
        logical_to_physical(logical, &high_dpi).unwrap(),
        Rect::new(20, 40, 220, 440)
    );
}

#[test]
fn invalid_dpi_and_coordinate_overflow_are_errors() {
    let zero = Monitor::new(0, Rect::new(0, 0, 100, 100), 0, true);
    assert!(physical_to_logical(Rect::new(0, 0, 10, 10), &zero).is_err());
    let monitor = Monitor::new(0, Rect::new(i32::MIN, 0, 0, 100), 96, true);
    assert!(physical_to_logical(Rect::new(0, 0, 10, 10), &monitor).is_err());
}

#[test]
fn selection_starts_drags_adjusts_and_commits_normalized_region() {
    let desktop = common::desktop();
    let mut machine = SelectionMachine::default();
    machine
        .start(
            Point::new(100, 100),
            SelectionMode::Region,
            desktop.bounds,
            desktop.monitors.clone(),
            desktop.active_window,
        )
        .unwrap();
    machine.drag(Point::new(-50, -50)).unwrap();
    assert_eq!(machine.commit().unwrap(), Rect::new(-50, -50, 100, 100));

    machine
        .start(
            Point::new(0, 0),
            SelectionMode::Region,
            desktop.bounds,
            desktop.monitors.clone(),
            desktop.active_window,
        )
        .unwrap();
    machine
        .adjust(Point::new(200, 150), Point::new(-100, -75))
        .unwrap();
    assert_eq!(machine.commit().unwrap(), Rect::new(-100, -75, 200, 150));
}

#[test]
fn escape_cancels_and_rejects_later_drag() {
    let desktop = common::desktop();
    let mut machine = SelectionMachine::default();
    machine
        .start(
            Point::new(0, 0),
            SelectionMode::Region,
            desktop.bounds,
            desktop.monitors,
            desktop.active_window,
        )
        .unwrap();
    machine.cancel();
    assert_eq!(machine.state(), &SelectionState::Cancelled);
    assert_eq!(
        machine.drag(Point::new(10, 10)),
        Err(SelectionError::InvalidState)
    );
}

#[test]
fn zero_size_commit_stays_selecting_so_it_can_be_adjusted() {
    let desktop = common::desktop();
    let mut machine = SelectionMachine::default();
    machine
        .start(
            Point::new(10, 10),
            SelectionMode::Region,
            desktop.bounds,
            desktop.monitors,
            desktop.active_window,
        )
        .unwrap();
    assert_eq!(machine.commit(), Err(SelectionError::EmptySelection));
    assert!(matches!(machine.state(), SelectionState::Selecting(_)));
    machine.drag(Point::new(20, 30)).unwrap();
    assert_eq!(machine.commit().unwrap(), Rect::new(10, 10, 20, 30));
}

#[test]
fn mode_keys_cover_monitor_active_window_and_desktop() {
    let desktop = common::desktop();
    let mut machine = SelectionMachine::default();
    machine
        .start(
            Point::new(10, 10),
            SelectionMode::Region,
            desktop.bounds,
            desktop.monitors.clone(),
            desktop.active_window,
        )
        .unwrap();
    machine.choose(SelectionMode::Monitor(0)).unwrap();
    assert_eq!(machine.commit().unwrap(), Rect::new(-200, -100, 0, 100));

    machine
        .start(
            Point::new(10, 10),
            SelectionMode::ActiveWindow,
            desktop.bounds,
            desktop.monitors.clone(),
            desktop.active_window,
        )
        .unwrap();
    assert_eq!(machine.commit().unwrap(), Rect::new(-150, -50, 50, 80));

    machine
        .start(
            Point::new(10, 10),
            SelectionMode::Desktop,
            desktop.bounds,
            desktop.monitors,
            desktop.active_window,
        )
        .unwrap();
    assert_eq!(machine.commit().unwrap(), common::desktop().bounds);
}

#[test]
fn unplugged_monitor_and_missing_active_window_are_clear_errors() {
    let desktop = common::desktop();
    let mut machine = SelectionMachine::default();
    machine
        .start(
            Point::new(10, 10),
            SelectionMode::Monitor(1),
            desktop.bounds,
            desktop.monitors.clone(),
            None,
        )
        .unwrap();
    assert_eq!(
        machine.choose(SelectionMode::Monitor(9)),
        Err(SelectionError::MonitorUnplugged)
    );
    assert_eq!(
        machine.choose(SelectionMode::ActiveWindow),
        Err(SelectionError::NoActiveWindow)
    );
    assert_eq!(machine.commit().unwrap(), desktop.monitors[1].bounds);
}
