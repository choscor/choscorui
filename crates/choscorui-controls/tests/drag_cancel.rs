mod catalog;
mod hosted;

use choscorui_controls::Styles;
use choscorui_core::{
    DesignTokens, LayoutDirection, Point, PointerButton, PointerEvent, ThemeResolver,
};
use hosted::Harness;

const STARTS: [(f64, f64); 5] = [
    (0.25, 0.5),
    (0.5, 0.5),
    (0.02, 0.5),
    (0.5, 0.05),
    (0.98, 0.95),
];

fn press(h: &mut Harness, position: Point) -> bool {
    let button = PointerButton::Primary;
    h.host
        .dispatch_pointer(&mut h.tree, PointerEvent::Down { position, button });
    h.tree.pointer_capture().is_some()
}

#[test]
fn no_control_keeps_dragging_after_the_window_loses_focus() {
    let mut captured = 0;
    for (name, build) in catalog::every_control() {
        for start in STARTS {
            let mut h = Harness::mount_with(
                &build,
                ThemeResolver::new(DesignTokens::light()),
                Styles::new(),
                LayoutDirection::Ltr,
            );
            h.paint();
            let bounds = h.bounds();
            let at = |(x, y): (f64, f64)| {
                Point::new(
                    bounds.origin.x + bounds.size.width * x,
                    bounds.origin.y + bounds.size.height * y,
                )
            };
            if !press(&mut h, at(start)) {
                continue;
            }
            captured += 1;
            h.host.cancel_pointer(&mut h.tree);
            assert_eq!(h.tree.pointer_capture(), None, "{name}");
            h.paint();
            h.messages();
            let before = h.semantics();
            for point in [(0.6, 0.6), (0.9, 0.9), (0.1, 0.1)] {
                h.hover(at(point));
            }
            h.paint();
            let after = h.semantics();
            assert_eq!(h.messages(), [], "{name} pressed at {start:?}");
            assert_eq!(before.value, after.value, "{name} pressed at {start:?}");
            assert_eq!(before.text, after.text, "{name} pressed at {start:?}");
        }
    }
    assert!(captured > 100, "only {captured} presses took the pointer");
}
