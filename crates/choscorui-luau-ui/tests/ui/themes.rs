use crate::harness::{Folder, PRELUDE, open, run};
use choscorui::controls::ShortcutModifiers;
use choscorui::core::{Color, DisplayCommand, Point, PointerEvent, SemanticAction};

const DANGER: Color = Color::rgb8(0xdd, 0x33, 0x33);
const HOVER: Color = Color::rgb8(0x11, 0x22, 0x33);

fn theme(options: &str) -> String {
    format!("local theme = ui.Theme({options})\n")
}

fn paints(app: &mut crate::harness::Running, color: Color) -> bool {
    let wanted = format!("{color:?}");
    app.paint()
        .iter()
        .any(|command| format!("{command:?}").contains(&wanted))
}

const STYLED: &str = r##"{
	colors = { danger = { light = "#DD3333", dark = "#AA0000" } },
	styles = {
		Button = { background = "#010203", minHeight = 60 },
		["Button.danger"] = {
			background = "danger",
			hover = { background = "#112233" },
			disabled = { opacity = 0.5 },
		},
		["Text.loud"] = { foreground = "danger", font = "largeTitle" },
		["VStack.card"] = { background = "#445566", padding = 30 },
	},
}"##;

#[test]
fn a_named_style_wins_over_the_control_style_and_hover_wins_over_both() {
    let mut app = run(&format!(
        "{}return App(function() return Button(\"Delete\", print):style(\"danger\") end, {{ theme = theme }})",
        theme(STYLED)
    ));
    assert!(paints(&mut app, DANGER));
    assert!(!paints(&mut app, Color::rgb8(1, 2, 3)));
    let button = app.node("Delete");
    let bounds = app.host().tree().bounds(button).expect("placed");
    assert!(bounds.size.height >= 60.0, "{bounds:?}");
    let middle = Point::new(bounds.min_x() + 5.0, bounds.min_y() + 5.0);
    app.host().pointer(
        PointerEvent::Move { position: middle },
        ShortcutModifiers::default(),
    );
    app.host().advance(10.0);
    app.ui.update();
    let _ = app.paint();
    app.host().advance(20.0);
    assert!(paints(&mut app, HOVER));
    app.assert_clean();
}

#[test]
fn a_modifier_on_the_control_wins_over_its_named_style() {
    let mut app = run(&format!(
        "{}return App(function() return Button(\"Delete\", print):style(\"danger\"):background(\"#0A0B0C\") end, {{ theme = theme }})",
        theme(STYLED)
    ));
    assert!(paints(&mut app, Color::rgb8(0x0a, 0x0b, 0x0c)));
    assert!(!paints(&mut app, DANGER));
    let button = app.node("Delete");
    let bounds = app.host().tree().bounds(button).expect("placed");
    assert!(bounds.size.height >= 60.0, "the named style still applies");
    app.assert_clean();
}

#[test]
fn a_text_color_reaches_a_button_before_and_after_a_modifier_that_wraps_it() {
    for modifiers in [
        ":foreground(\"danger\"):padding(4)",
        ":padding(4):foreground(\"danger\")",
        ":frame({ width = 200 }):foreground(\"danger\")",
    ] {
        let mut app = run(&format!(
            "{}return App(function() return Button(\"Delete\", print){modifiers} end, {{ theme = theme }})",
            theme(STYLED)
        ));
        assert!(paints(&mut app, DANGER), "{modifiers}");
        app.assert_clean();
    }
}

#[test]
fn text_and_stacks_take_named_styles() {
    let mut app = run(&format!(
        "{}return App(function() return VStack({{ Text(\"Hi\"):style(\"loud\") }}):style(\"card\") end, {{ theme = theme }})",
        theme(STYLED)
    ));
    assert!(paints(&mut app, DANGER));
    assert!(paints(&mut app, Color::rgb8(0x44, 0x55, 0x66)));
    app.assert_clean();
}

#[test]
fn a_theme_can_follow_a_state() {
    let mut app = run(r##"
local light = ui.Theme({ colors = { mark = "#DD3333", background = "#FEFEFE" } })
local dark = ui.Theme({ scheme = "dark", colors = { mark = "#112233" } })
local isDark = ui.state(false)
return App(function()
	return VStack({
		ui.Toggle("Dark", isDark),
		Text("Hi"):foreground("mark"),
	})
end, { theme = function() return if isDark.value then dark else light end })"##);
    assert!(paints(&mut app, DANGER));
    app.press("Dark");
    assert!(paints(&mut app, HOVER));
    assert!(!paints(&mut app, DANGER));
    app.assert_clean();
}

#[test]
fn a_theme_mistake_names_the_property() {
    for (options, expected) in [
        (
            r#"{ styles = { Buton = {} } }"#,
            "unknown control \"Buton\"; did you mean \"Button\"?",
        ),
        (
            r#"{ styles = { Button = { backgroud = "x" } } }"#,
            "did you mean \"background\"?",
        ),
        (
            r#"{ styles = { Button = { hover = { background = "nope" } } } }"#,
            "hover: background: unknown color \"nope\"",
        ),
        (
            r#"{ styles = { Slider = { parts = { thum = {} } } } }"#,
            "did you mean \"thumb\"?",
        ),
        (
            r##"{ colors = { a = "#12" } }"##,
            "colors.a: \"#12\" is not a color",
        ),
        (r#"{ scheme = "drak" }"#, "did you mean \"dark\"?"),
    ] {
        let app = run(&format!(
            "{}return App(function() return Text(\"x\") end, {{ theme = theme }})",
            theme(options)
        ));
        let errors = app.errors();
        assert!(
            errors
                .iter()
                .any(|error| error.contains(expected) && error.starts_with("main.luau:")),
            "{options}\n  gave {errors:?}"
        );
    }
}

#[test]
fn saving_the_theme_file_restyles_the_app_and_keeps_its_state() {
    let main = format!(
        "{PRELUDE}
return App(function()
	local count = ui.state(0)
	return VStack({{
		Button(\"Add\", function() count.value += 1 end):style(\"danger\"),
		Text(function() return tostring(count.value) end),
	}})
end, {{ theme = require(\"./theme\") }})"
    );
    let theme = |color: &str| {
        format!(
            "return require(\"@choscorui/ui\").Theme({{ styles = {{ [\"Button.danger\"] = {{ background = \"{color}\" }} }} }})"
        )
    };
    let folder = Folder::with(&[("main.luau", &main), ("theme.luau", &theme("#DD3333"))]);
    let mut app = open(folder).expect("the app opens");
    app.press("Add");
    assert!(paints(&mut app, DANGER));
    app.folder.save("theme.luau", "return nonsense(", 10);
    app.ui.update();
    assert!(
        app.errors()[0].starts_with("theme.luau:1: "),
        "{:?}",
        app.errors()
    );
    assert!(paints(&mut app, DANGER));
    app.folder.save("theme.luau", &theme("#112233"), 20);
    app.ui.update();
    assert!(paints(&mut app, HOVER));
    assert!(!paints(&mut app, DANGER));
    assert_eq!(app.texts(), ["1"]);
}

const SAMPLES: [(&str, &str); 11] = [
    ("Button", "Button(\"x\", print)"),
    ("TextField", "ui.TextField(\"x\", ui.state(\"\"))"),
    ("TextEditor", "ui.TextEditor(\"x\", ui.state(\"\"))"),
    ("Checkbox", "ui.Checkbox(\"x\", ui.state(true))"),
    ("Toggle", "ui.Toggle(\"x\", ui.state(true))"),
    ("Slider", "ui.Slider(\"x\", ui.state(50))"),
    (
        "Picker",
        "ui.Picker(\"x\", ui.state(\"b\"), { \"a\", \"b\" })",
    ),
    ("Progress", "ui.Progress(\"x\", 0.5)"),
    ("Spinner", "ui.Spinner(\"x\")"),
    ("Divider", "ui.Divider()"),
    (
        "Dialog",
        "Text(\"y\"):dialog(\"x\", ui.state(true), function() return Text(\"z\") end)",
    ),
];

fn sample(view: &str, theme: &str) -> crate::harness::Running {
    run(&format!(
        "local theme = ui.Theme({theme})\nreturn App(function() return VStack({{ {view} }}) end, {{ theme = theme }})"
    ))
}

#[test]
fn a_button_and_a_text_field_have_no_look_of_their_own() {
    let mut app = sample(
        "Button(\"x\", print), ui.TextField(\"y\", ui.state(\"\"))",
        "{}",
    );
    let commands = app.paint();
    let drawn: Vec<String> = commands
        .iter()
        .map(|command| format!("{command:?}"))
        .filter(|command| {
            ["FillRounded", "Stroke", "Shadow", "DrawRing", "Border"]
                .iter()
                .any(|shape| command.contains(shape))
        })
        .collect();
    assert!(drawn.is_empty(), "{drawn:#?}");
}

#[test]
fn focus_stays_visible_and_a_theme_can_replace_it() {
    let focus = Color::rgb8(0x0a, 0x84, 0xff);
    let keyboard = |theme: &str| {
        let mut app = sample("Button(\"x\", print)", theme);
        app.key(choscorui::core::Key::Tab, ShortcutModifiers::default());
        app
    };
    let mut plain = keyboard("{}");
    assert!(paints(&mut plain, focus));
    assert!(paints(
        &mut keyboard("{ colors = { focus = \"#DD3333\" } }"),
        DANGER
    ));
    let mut own = keyboard(
        "{ styles = { Button = { focused = { outlineWidth = 0, background = \"#112233\" } } } }",
    );
    assert!(paints(&mut own, HOVER));
    assert!(!paints(&mut own, focus));
}

#[test]
fn text_is_readable_in_both_schemes() {
    for (scheme, text) in [("light", Color::BLACK), ("dark", Color::WHITE)] {
        let mut app = sample(
            "Text(\"a\"), ui.Checkbox(\"b\", ui.state(true))",
            &format!("{{ scheme = \"{scheme}\" }}"),
        );
        assert!(paints(&mut app, text), "{scheme}");
    }
}

#[test]
fn every_control_takes_a_style() {
    for (control, view) in SAMPLES {
        let property = if control == "Spinner" {
            "foreground"
        } else {
            "background"
        };
        let mut app = sample(
            view,
            &format!("{{ styles = {{ {control} = {{ {property} = \"#DD3333\" }} }} }}"),
        );
        assert!(paints(&mut app, DANGER), "{control}");
        app.assert_clean();
    }
}

#[test]
fn every_part_takes_a_style() {
    for (control, part, property) in [
        ("TextField", "placeholder", "foreground"),
        ("TextEditor", "placeholder", "foreground"),
        ("Checkbox", "label", "foreground"),
        ("Toggle", "thumb", "background"),
        ("Toggle", "label", "foreground"),
        ("Slider", "fill", "background"),
        ("Slider", "thumb", "background"),
        ("Picker", "value", "foreground"),
        ("Picker", "icon", "foreground"),
        ("Picker", "menu", "background"),
        ("Picker", "item", "foreground"),
        ("Picker", "check", "foreground"),
        ("Progress", "fill", "background"),
        ("Dialog", "backdrop", "background"),
    ] {
        let (_, view) = SAMPLES
            .into_iter()
            .find(|(name, _)| *name == control)
            .expect("a sample");
        let mut app = sample(
            view,
            &format!(
                "{{ styles = {{ {control} = {{ parts = {{ {part} = {{ {property} = \"#DD3333\" }} }} }} }} }}"
            ),
        );
        if control == "Picker" {
            let node = app.node("x");
            app.host().focus(Some(node));
            app.key(choscorui::core::Key::Space, ShortcutModifiers::default());
            app.host().advance(10.0);
        }
        assert!(paints(&mut app, DANGER), "{control} {part}");
        app.assert_clean();
    }
}

#[test]
fn extreme_sizes_do_not_stop_the_app() {
    for (control, view) in SAMPLES {
        for size in ["0", "100000"] {
            let mut app = sample(
                &format!("{view}:tooltip(\"tip\")"),
                &format!(
                    "{{ styles = {{ {control} = {{ radius = {size}, minWidth = {size}, minHeight = {size}, padding = {size}, borderWidth = {size}, gap = {size} }}, Tooltip = {{ radius = {size}, padding = {size} }} }} }}"
                ),
            );
            app.host().pointer(
                PointerEvent::Move {
                    position: Point::new(240.0, 320.0),
                },
                ShortcutModifiers::default(),
            );
            app.host().advance(10.0);
            app.ui.update();
            let _ = app.paint();
            assert!(size != "0" || app.errors().is_empty(), "{:?}", app.errors());
        }
    }
}

#[test]
fn a_picker_is_as_tall_as_its_styled_text() {
    let height = |theme: &str| {
        let mut app = sample("ui.Picker(\"x\", ui.state(\"a\"), { \"a\" })", theme);
        let node = app.node("x");
        let bounds = app.host().tree().bounds(node);
        bounds.expect("placed").size.height
    };
    let plain = height("{}");
    assert!(plain >= 14.0, "{plain}");
    let large = height("{ styles = { Picker = { font = \"largeTitle\" } } }");
    assert!(large > plain + 8.0, "{large}");
}

#[test]
fn a_tooltip_with_an_extreme_corner_still_shows() {
    let mut app = sample(
        "Button(\"x\", print):tooltip(\"tip\")",
        "{ styles = { Tooltip = { radius = 100000, foreground = \"#DD3333\" } } }",
    );
    let button = app.node("x");
    let center = app.host().tree().bounds(button).expect("placed").center();
    app.host().pointer(
        PointerEvent::Move { position: center },
        ShortcutModifiers::default(),
    );
    for time in [0.0, 5.0, 10.0] {
        app.host().advance(time);
        app.ui.update();
    }
    assert!(paints(&mut app, DANGER));
}

#[test]
fn the_edit_menu_of_a_text_field_stands_on_a_solid_panel_that_a_theme_can_change() {
    let menu = |theme: &str| {
        let mut app = sample("ui.TextField(\"City\", ui.state(\"Hue\"))", theme);
        let field = app.node("City");
        assert!(app.host().perform(field, SemanticAction::ShowMenu, None));
        app.host().advance(1.0);
        app.ui.update();
        app
    };
    let solid = |app: &mut crate::harness::Running, color: Color| {
        app.paint().iter().any(|command| {
            matches!(command, DisplayCommand::FillRect { rect, color: fill }
                if *fill == color && rect.size.width >= 100.0 && rect.size.height >= 60.0)
        })
    };
    assert!(solid(&mut menu("{}"), Color::WHITE));
    let mut own = menu(
        "{ styles = { Menu = { background = \"#112233\", parts = { item = { foreground = \"#DD3333\" } } } } }",
    );
    assert!(solid(&mut own, HOVER));
    assert!(paints(&mut own, DANGER));
}
