#[cfg(target_os = "macos")]
#[path = "../../choscorui-macos/tests/window_smoke/native.rs"]
mod native;

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    if std::env::var_os("CHOSCORUI_RUN_MACOS_SMOKE").is_none() {
        return;
    }
    let settings = std::env::temp_dir().join(format!(
        "choscorui-journey-smoke-{}/settings.txt",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&settings);
    smoke::enter(&settings);
    smoke::reopen(&settings);
    let _ = std::fs::remove_dir_all(settings.parent().unwrap());
    println!("journey smoke: ok");
}

#[cfg(target_os = "macos")]
mod smoke {
    use super::native::{self, Id, NativePoint, NativeRange};
    use choscorui::compose::view::*;
    use choscorui::core::{Point, Size, WindowOptions};
    use choscorui::{App, AppContext, WindowId};
    use std::ffi::CStr;
    use std::path::Path;

    const SIZE: Size = Size::new(320.0, 240.0);

    struct Notes;

    impl View for Notes {
        fn body(&self, cx: &mut Cx) -> impl View {
            let title = cx.stored("note.title", String::new());
            let pinned = cx.stored("note.pinned", false);
            VStack::new((
                TextField::new("Title", title.binding()),
                Checkbox::new("Pinned", pinned.binding()),
            ))
        }
    }

    fn open(settings: &Path) -> (AppContext, WindowId) {
        let mut app = App::new()
            .settings_path(settings)
            .on_error(|_, error| panic!("{error}"))
            .window(
                WindowOptions::new("journey", SIZE.width, SIZE.height),
                || Notes,
            )
            .start()
            .expect("the app must start on the main thread");
        assert!(app.pump());
        let window = app.windows()[0];
        (app, window)
    }

    fn center(app: &mut AppContext, window: WindowId, name: &str) -> Point {
        let (snapshot, _) = app.host(window).unwrap().semantics();
        let found = snapshot.into_iter().find(|entry| entry.node.name == name);
        found.expect("the view shows").bounds.center()
    }

    fn click(app: &mut AppContext, at: Point) {
        let number: isize = native::send(native::first_window(), c"windowNumber", ());
        for (kind, method) in [(1_usize, c"mouseDown:"), (2, c"mouseUp:")] {
            let location = NativePoint {
                x: at.x,
                y: SIZE.height - at.y,
            };
            let event: Id = native::send(
                native::class(c"NSEvent"),
                c"mouseEventWithType:location:modifierFlags:timestamp:windowNumber:context:eventNumber:clickCount:pressure:",
                (
                    kind,
                    location,
                    0_usize,
                    0.0_f64,
                    number,
                    std::ptr::null_mut::<std::ffi::c_void>(),
                    1_isize,
                    1_isize,
                    1.0_f32,
                ),
            );
            native::send::<_, ()>(native::content_view(), method, (event,));
            assert!(app.pump());
        }
    }

    fn elements() -> Vec<Id> {
        let count: usize = native::send(
            native::send(native::content_view(), c"accessibilityChildren", ()),
            c"count",
            (),
        );
        let mut found: Vec<Id> = (0..count).map(native::accessibility_child).collect();
        let mut next = 0;
        while next < found.len() {
            let children: Id = native::send(found[next], c"accessibilityChildren", ());
            if !children.is_null() {
                let count: usize = native::send(children, c"count", ());
                found.extend(
                    (0..count)
                        .map(|index| native::send::<_, Id>(children, c"objectAtIndex:", (index,))),
                );
            }
            next += 1;
        }
        found
    }

    fn string(element: Id, property: &CStr) -> String {
        let value: Id = native::send(element, property, ());
        if value.is_null() {
            String::new()
        } else {
            native::rust_string(native::send(value, c"description", ()))
        }
    }

    fn spoken_value(name: &str) -> String {
        let element = elements()
            .into_iter()
            .find(|element| string(*element, c"accessibilityLabel") == name)
            .unwrap_or_else(|| panic!("AppKit sees no element named {name}"));
        string(element, c"accessibilityValue")
    }

    pub fn enter(settings: &Path) {
        let (mut app, window) = open(settings);
        let field = center(&mut app, window, "Title");
        click(&mut app, field);
        let typed = (
            native::ns_string("Xin chào"),
            NativeRange {
                location: usize::MAX,
                length: 0,
            },
        );
        native::send::<_, ()>(
            native::content_view(),
            c"insertText:replacementRange:",
            typed,
        );
        assert!(app.pump());
        assert_eq!(spoken_value("Title"), "Xin chào");

        let checkbox = center(&mut app, window, "Pinned");
        click(&mut app, checkbox);

        app.close(window);
        assert!(!app.pump());
    }

    pub fn reopen(settings: &Path) {
        let (mut app, window) = open(settings);
        let host = app.host(window).unwrap();
        let (snapshot, _) = host.semantics();
        let value = |name: &str| {
            let found = snapshot.iter().find(|entry| entry.node.name == name);
            found.expect("the view shows").node.clone()
        };
        assert_eq!(value("Title").value.as_deref(), Some("Xin chào"));
        assert_eq!(value("Pinned").state.checked, Some(true));
        app.close(window);
        assert!(!app.pump());
    }
}
