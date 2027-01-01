use crate::harness::run;
use choscorui::controls::EditCommand;
use choscorui::core::{Color, DisplayCommand, Paint, Point, Rect};

const RED: Color = Color::rgb8(0xff, 0, 0);
const BLUE: Color = Color::rgb8(0, 0, 0xff);

fn fills(commands: &[DisplayCommand]) -> Vec<(Rect, Paint)> {
    commands
        .iter()
        .filter_map(|command| match command {
            DisplayCommand::FillPath { path, paint, .. } => Some((path.bounds(), paint.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn shapes_and_gradients_follow_a_state_and_draw_in_their_frame() {
    let mut app = run(r##"
return App(function()
	local hot = ui.state(false)
	local function colors()
		return { colors = { if hot.value then "#ff0000" else "#0000ff", "#0000ff" }, stops = { 0.25, 1 }, from = "left", to = "right" }
	end
	return VStack({
		ui.Shape("circle", { fill = "#ff0000", stroke = "#0000ff", width = 4, dash = { 2, 2 } }):frame({ width = 60, height = 40 }),
		ui.Shape("rectangle", { gradient = colors }):frame({ width = 100, height = 20 }),
		Text("card"):gradient(colors):clip("capsule"),
		ui.Svg({ text = "<svg viewBox='0 0 8 8'><path d='M0 0h8v8z' fill='currentColor'/></svg>" }, "Logo", { tint = "#ff0000" }),
		Button("Heat", function() hot.value = true end),
	})
end)"##);
    let starts = |app: &mut crate::harness::Running| -> Vec<(f64, Color)> {
        fills(&app.paint())
            .into_iter()
            .filter_map(|(area, paint)| match paint {
                Paint::LinearGradient { start, end, stops } => {
                    assert_eq!((start.x, end.x), (area.min_x(), area.max_x()));
                    Some((stops[0].offset, stops[0].color))
                }
                _ => None,
            })
            .collect()
    };
    assert_eq!(starts(&mut app), [(0.25, BLUE); 2]);
    let red: Vec<f64> = fills(&app.paint())
        .iter()
        .filter(|(_, paint)| *paint == RED.into())
        .map(|(area, _)| area.size.width)
        .collect();
    assert_eq!(red, [40.0, 8.0]);
    app.press("Heat");
    assert_eq!(starts(&mut app), [(0.25, RED); 2]);
    app.node("Logo");
    app.assert_clean();
}

#[test]
fn a_grid_spans_columns_and_the_first_choice_that_fits_is_used() {
    let mut app = run(r#"
return App(function()
	return VStack({
		ui.Grid({
			columns = { 100, 50, 50 },
			spacing = 0,
			Button("wide", print):frame({ height = 30 }):span(2),
			Button("side", print):frame({ height = 30 }),
			Button("next", print):frame({ height = 30 }),
		}),
		ui.FirstThatFits({
			axis = "horizontal",
			Button("long", print):frame({ width = 500, height = 30 }),
			Button("short", print):frame({ width = 80, height = 30 }),
		}):frame({ width = 200 }),
	})
end)"#);
    let (wide, side) = (app.center("wide"), app.center("side"));
    assert!(side.x - wide.x > 50.0);
    assert_eq!(side.y, wide.y);
    assert!(app.center("next").y > wide.y);
    app.node("short");
    assert_eq!(app.host().find("long"), None);
    app.assert_clean();
}

#[test]
fn a_size_reader_and_on_size_say_how_much_room_there_is() {
    let mut app = run(r#"
return App(function()
	local seen = ui.state("none")
	return VStack({
		Text(function() return seen.value end):frame({ height = 20 }),
		ui.SizeReader(function(size)
			return Text(function() return if size.value.width > 250 then "wide" else "narrow" end)
		end):frame({ width = 300, height = 100 }),
		ui.Divider():frame({ width = 40, height = 10 }):onSize(function(size)
			seen.value = `{size.width} {size.height}`
		end),
	})
end)"#);
    app.ui.update();
    assert_eq!(app.texts(), ["40 10", "wide"]);
    app.assert_clean();
}

#[test]
fn views_answer_edits_and_say_when_they_come_and_go() {
    let mut app = run(r#"
return App(function()
	local open, log = ui.state(true), ui.state("")
	local function add(text) log.value = log:peek() .. text end
	return VStack({
		Text(function() return log.value end),
		ui.Checkbox("open", open),
		ui.Show(open, function()
			return Button("target", print)
				:onAppear(function() add("in ") end)
				:onDisappear(function() add("out ") end)
				:onCopy(function() add("copy ") return nil end)
				:zIndex(1)
		end),
		Button("dead", function() add("dead ") end):allowsInput(false),
	})
end)"#);
    app.ui.update();
    let node = app.node("target");
    app.host().focus(Some(node));
    app.host().edit(EditCommand::Copy);
    app.ui.update();
    let at = app.center("dead");
    app.drag_by(Point::new(at.x, at.y), 0.0, 0.0);
    app.press("open");
    app.ui.update();
    assert_eq!(app.texts()[0], "in copy out ");
    app.assert_clean();
}

#[test]
fn a_wrong_drawing_option_names_the_correction() {
    for (view, expected) in [
        ("ui.Shape('cirle')", "did you mean \"circle\"?"),
        (
            "Text('a'):gradient({ colors = { '#fff' } })",
            "at least two colors",
        ),
        (
            "ui.Shape('circle', { gradient = { colors = { '#fff', '#000' }, stops = { 1 } } })",
            "one stop for each color",
        ),
        ("Text('a'):clip('round')", "rounded"),
        ("ui.Grid({ columns = 0 })", "whole number of 1 or more"),
        ("ui.Svg('gone.svg', 'Gone')", "no file is at gone.svg"),
        ("ui.Link('Run', 'file:///bin/sh')", "not an http"),
    ] {
        let app = run(&format!("return App(function() return {view} end)"));
        let errors = app.errors();
        assert!(
            errors.iter().any(|error| error.contains(expected)),
            "{view}: {errors:?}"
        );
    }
}
