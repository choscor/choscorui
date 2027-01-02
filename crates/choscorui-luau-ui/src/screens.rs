use crate::live::Place;
use crate::node::{Node, build};
use crate::parse::{self, Parsed, field, kind_of};
use crate::problem::Problem;
use crate::rows::RowKey;
use crate::script::Phase;
use choscorui::compose::view::{AnyView, NavigationStack, Screen, Text, View};
use choscorui_luau::mlua::{Table, Value};

fn screen(place: &Place, value: &Value) -> Parsed<Screen> {
    let table = match value {
        Value::Table(table) if kind_of(value) == "table" => table,
        value => {
            return Err(format!(
                "expected a screen, such as {{ title = \"Note\", content = ... }}, got a {}",
                kind_of(value)
            ));
        }
    };
    parse::only(table, &["title", "content", "actions", "bar"])?;
    let part = |table: &Table, name| {
        field(table, name, parse::function).map(|body| {
            let script = place.script.clone();
            body.map(|body| build(&script, Phase::Build, &body, ()))
        })
    };
    let title = match table.raw_get::<Value>("title") {
        Ok(Value::Nil) | Err(_) => return Err("the screen needs a title".to_owned()),
        Ok(title) => place.part("title").live(&title, String::new(), parse::text),
    };
    let content = part(table, "content")?.ok_or("the screen needs content")?;
    let mut screen = Screen::new(title.map(Into::into), content);
    if let Some(actions) = part(table, "actions")? {
        screen = screen.actions(actions);
    }
    if let Some(bar) = field(table, "bar", parse::boolean)? {
        screen = screen.bar(bar);
    }
    Ok(screen)
}

fn broken(place: &Place, problem: Problem) -> Screen {
    let text = problem.to_string();
    place.script.report(problem);
    Screen::new(String::new(), Text::new(text))
}

pub(crate) fn stack(node: &Node) -> Option<AnyView> {
    let path = node.place.part("path");
    let path = path.binding(&node.get("path"), Vec::new(), RowKey::many, |path| path)?;
    let make = node.function("screen")?;
    let root = screen(&node.place.part("root"), &node.get("root"))
        .unwrap_or_else(|message| broken(&node.place, node.place.part("root").problem(message)));
    let place = node.place.part("screen");
    Some(
        NavigationStack::new(path, root, move |route: &RowKey| {
            let made = place.script.call(Phase::Build, &make, route.clone());
            match made {
                Ok(made) => screen(&place, &made)
                    .unwrap_or_else(|message| broken(&place, place.problem(message))),
                Err(problem) => broken(&place, problem),
            }
        })
        .into_any(),
    )
}
