use crate::node::Node;
use crate::parse::{self, Parsed, field};
use choscorui::ControlKind;
use choscorui::compose::view::{AnyView, Configured, View};
use choscorui::controls::{
    CommandId, CommandState, ControlMessage, Toolbar, ToolbarArea, ToolbarItem,
};
use choscorui::core::Icon;
use choscorui_luau::mlua::{Function, Value};

#[derive(Clone)]
enum Item {
    Separator,
    Space,
    Command(Command),
}

#[derive(Clone)]
struct Command {
    label: String,
    icon: Option<Icon>,
    action: Function,
    state: CommandState,
}

fn item(value: &Value) -> Parsed<Item> {
    let Value::Table(table) = value else {
        let names = [("separator", false), ("space", true)];
        return parse::name("item", value, &names)
            .map(|space| if space { Item::Space } else { Item::Separator });
    };
    parse::only(table, &["label", "icon", "action", "disabled", "checked"])?;
    let on = |name| field(table, name, parse::boolean).map(|on| on == Some(true));
    Ok(Item::Command(Command {
        label: field(table, "label", parse::text)?.ok_or("the item needs a label")?,
        icon: field(table, "icon", parse::icon)?,
        action: field(table, "action", parse::function)?.ok_or("the item needs an action")?,
        state: CommandState {
            enabled: !on("disabled")?,
            checked: on("checked")?,
        },
    }))
}

pub(crate) fn toolbar(node: &Node) -> AnyView {
    let items = node
        .place
        .part("items")
        .live(&node.get("items"), Vec::new(), |value| {
            parse::list(value, item)
        });
    let vertical = node.optional("vertical", parse::boolean) == Some(true);
    let (name, chosen, script) = (node.label(), items.clone(), node.place.script.clone());
    Configured::custom(ControlKind::Toolbar, move |env| {
        let items = items.get();
        let shown = items.iter().enumerate().map(|(index, item)| {
            let key = index.to_string();
            match item {
                Item::Separator => ToolbarItem::separator(key),
                Item::Space => ToolbarItem::flexible_space(key),
                Item::Command(command) => {
                    let id = CommandId(index as u64);
                    let item = ToolbarItem::command(key, command.label.clone(), id);
                    match command.icon {
                        Some(icon) => item.with_icon(icon),
                        None => item,
                    }
                }
            }
        });
        let mut bar = Toolbar::new(name.get().resolve(env), shown.collect());
        if vertical {
            bar.move_to(ToolbarArea::start(env.direction()));
        }
        let mut bar = bar.hosted();
        for (index, item) in items.iter().enumerate() {
            if let Item::Command(command) = item {
                let _ = bar.set_command(CommandId(index as u64), command.state);
            }
        }
        bar
    })
    .on_message(move |message| {
        if let ControlMessage::Command(CommandId(index)) = message {
            let items = choscorui::Runtime::untracked(|| chosen.get());
            if let Some(Item::Command(command)) = items.get(*index as usize) {
                script.act(&command.action, ());
            }
        }
    })
    .into_any()
}
