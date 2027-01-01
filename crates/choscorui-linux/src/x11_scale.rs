use choscorui_core::{Rect, Size};

const BASE_DPI: f64 = 96.0;
const STEP: f64 = 0.25;
const MAX_DPI: f64 = 480.0;
const MILLIMETERS_PER_INCH: f64 = 25.4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Monitor {
    pub(crate) name: u32,
    pub(crate) rect: Rect,
    pub(crate) millimeters: (u32, u32),
    pub(crate) primary: bool,
}

pub(crate) fn physical_scale(monitor: &Monitor) -> Option<f64> {
    let (width, height) = monitor.millimeters;
    if width == 0 || height == 0 {
        return None;
    }
    let dpi = monitor.rect.size.width * MILLIMETERS_PER_INCH / f64::from(width);
    if !dpi.is_finite() || dpi <= 0.0 || dpi > MAX_DPI {
        return None;
    }
    Some(((dpi / BASE_DPI / STEP).round() * STEP).max(1.0))
}

pub(crate) fn monitor_scale(xft: Option<f64>, monitor: &Monitor) -> f64 {
    physical_scale(monitor).or(xft).unwrap_or(1.0)
}

pub(crate) fn monitor_of(window: Rect, monitors: &[Monitor]) -> Option<&Monitor> {
    let area = |monitor: &Monitor| {
        monitor
            .rect
            .intersection(window)
            .map_or(0.0, |part| part.size.width * part.size.height)
    };
    let mut best: Option<(&Monitor, f64)> = None;
    for monitor in monitors {
        let overlap = area(monitor);
        if overlap > 0.0 && best.is_none_or(|(_, largest)| overlap > largest) {
            best = Some((monitor, overlap));
        }
    }
    best.map(|(monitor, _)| monitor)
        .or_else(|| monitors.iter().find(|monitor| monitor.primary))
        .or_else(|| monitors.first())
}

pub(crate) fn initial_scale(xft: Option<f64>, monitors: &[Monitor]) -> f64 {
    monitor_of(Rect::from_xywh(0.0, 0.0, 0.0, 0.0), monitors)
        .map_or_else(|| xft.unwrap_or(1.0), |monitor| monitor_scale(xft, monitor))
}

pub(crate) fn window_scale(
    xft: Option<f64>,
    monitors: &[Monitor],
    window: Rect,
    current: f64,
) -> f64 {
    let scale_at = |rect: Rect| {
        monitor_of(rect, monitors).map_or(xft.unwrap_or(1.0), |monitor| monitor_scale(xft, monitor))
    };
    let target = scale_at(window);
    if target == current || current <= 0.0 || !current.is_finite() {
        return target;
    }
    let factor = target / current;
    let resized = Rect::new(
        window.origin,
        Size::new(window.size.width * factor, window.size.height * factor),
    );
    if scale_at(resized) == target {
        target
    } else {
        current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(x: f64, width: f64, millimeters: (u32, u32)) -> Monitor {
        Monitor {
            name: 0,
            rect: Rect::from_xywh(x, 0.0, width, 1000.0),
            millimeters,
            primary: false,
        }
    }

    #[test]
    fn physical_dpi_rounds_to_quarter_steps() {
        assert_eq!(physical_scale(&monitor(0.0, 1280.0, (339, 212))), Some(1.0));
        assert_eq!(
            physical_scale(&monitor(0.0, 3840.0, (597, 336))),
            Some(1.75)
        );
        assert_eq!(physical_scale(&monitor(0.0, 2560.0, (339, 212))), Some(2.0));
        assert_eq!(physical_scale(&monitor(0.0, 1080.0, (254, 1))), Some(1.25));
    }

    #[test]
    fn low_dpi_gives_one() {
        assert_eq!(physical_scale(&monitor(0.0, 1024.0, (400, 300))), Some(1.0));
    }

    #[test]
    fn unknown_or_wrong_sizes_give_no_physical_scale() {
        assert_eq!(physical_scale(&monitor(0.0, 1920.0, (0, 0))), None);
        assert_eq!(physical_scale(&monitor(0.0, 1920.0, (527, 0))), None);
        assert_eq!(physical_scale(&monitor(0.0, 1920.0, (16, 9))), None);
        assert_eq!(monitor_scale(None, &monitor(0.0, 1920.0, (16, 9))), 1.0);
    }

    #[test]
    fn the_physical_size_wins_over_xft_dpi() {
        let high = monitor(0.0, 2560.0, (339, 212));
        assert_eq!(monitor_scale(Some(1.5), &high), 2.0);
        assert_eq!(monitor_scale(None, &high), 2.0);
        let monitors = [high, monitor(2560.0, 1280.0, (339, 212))];
        let window = Rect::from_xywh(3000.0, 0.0, 400.0, 300.0);
        assert_eq!(window_scale(Some(1.5), &monitors, window, 2.0), 1.0);
        assert_eq!(window_scale(None, &monitors, window, 2.0), 1.0);
    }

    #[test]
    fn xft_dpi_applies_without_a_usable_physical_size() {
        assert_eq!(monitor_scale(Some(1.5), &monitor(0.0, 1920.0, (0, 0))), 1.5);
        let projector = monitor(0.0, 1920.0, (16, 9));
        assert_eq!(monitor_scale(Some(1.25), &projector), 1.25);
        let monitors = [projector, monitor(1920.0, 2560.0, (339, 212))];
        let window = Rect::from_xywh(100.0, 0.0, 400.0, 300.0);
        assert_eq!(window_scale(Some(1.25), &monitors, window, 1.0), 1.25);
    }

    #[test]
    fn the_largest_overlap_selects_the_monitor() {
        let monitors = [
            monitor(0.0, 1000.0, (0, 0)),
            monitor(1000.0, 1000.0, (0, 0)),
        ];
        let mostly_right = Rect::from_xywh(900.0, 0.0, 400.0, 100.0);
        assert_eq!(monitor_of(mostly_right, &monitors), Some(&monitors[1]));
        let mostly_left = Rect::from_xywh(700.0, 0.0, 400.0, 100.0);
        assert_eq!(monitor_of(mostly_left, &monitors), Some(&monitors[0]));
        let middle = Rect::from_xywh(800.0, 0.0, 400.0, 100.0);
        assert_eq!(monitor_of(middle, &monitors), Some(&monitors[0]));
    }

    #[test]
    fn a_window_off_every_monitor_uses_the_primary_one() {
        let mut monitors = [
            monitor(0.0, 1000.0, (0, 0)),
            monitor(1000.0, 1000.0, (0, 0)),
        ];
        let away = Rect::from_xywh(5000.0, 0.0, 10.0, 10.0);
        assert_eq!(monitor_of(away, &monitors), Some(&monitors[0]));
        monitors[1].primary = true;
        assert_eq!(monitor_of(away, &monitors), Some(&monitors[1]));
        assert_eq!(monitor_of(away, &[]), None);
    }

    #[test]
    fn a_new_window_takes_the_primary_scale() {
        let mut high = monitor(1280.0, 2560.0, (339, 212));
        high.primary = true;
        let monitors = [monitor(0.0, 1280.0, (339, 212)), high];
        assert_eq!(initial_scale(None, &monitors), 2.0);
        assert_eq!(initial_scale(Some(1.25), &monitors), 2.0);
        assert_eq!(initial_scale(None, &[]), 1.0);
        assert_eq!(initial_scale(Some(1.5), &[]), 1.5);
    }

    #[test]
    fn a_move_to_another_monitor_changes_the_scale() {
        let monitors = [
            monitor(0.0, 1280.0, (339, 212)),
            monitor(1280.0, 2560.0, (339, 212)),
        ];
        let window = Rect::from_xywh(100.0, 0.0, 400.0, 300.0);
        assert_eq!(window_scale(None, &monitors, window, 1.0), 1.0);
        let moved = Rect::from_xywh(2000.0, 0.0, 400.0, 300.0);
        assert_eq!(window_scale(None, &monitors, moved, 1.0), 2.0);
        let back = Rect::from_xywh(100.0, 0.0, 800.0, 600.0);
        assert_eq!(window_scale(None, &monitors, back, 2.0), 1.0);
    }

    #[test]
    fn a_window_on_the_edge_keeps_its_scale() {
        let monitors = [
            monitor(0.0, 1000.0, (127, 100)),
            monitor(1000.0, 1000.0, (254, 100)),
        ];
        let window = Rect::from_xywh(900.0, 0.0, 300.0, 100.0);
        assert_eq!(window_scale(None, &monitors, window, 2.0), 2.0);
        let half = Rect::from_xywh(900.0, 0.0, 150.0, 50.0);
        assert_eq!(window_scale(None, &monitors, half, 1.0), 1.0);
    }
}
