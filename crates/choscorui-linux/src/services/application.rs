use super::introspect;
use crate::dbus::{
    Connection, Error, Export, Message, MethodHandler, NameFlags, NameReply, Reply, Value, names,
};
use choscorui_core::{DesktopEvent, open_events};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::OsString;
use std::rc::Rc;

pub const INTERFACE: &str = "org.freedesktop.Application";

pub fn object_path(app_id: &str) -> Option<String> {
    let path = format!("/{}", app_id.replace('.', "/").replace('-', "_"));
    names::is_object_path(&path).then_some(path)
}

const INTROSPECTION: &str = r#"<interface name="org.freedesktop.Application">
<method name="Activate"><arg type="a{sv}" direction="in"/></method>
<method name="Open"><arg type="as" direction="in"/><arg type="a{sv}" direction="in"/></method>
<method name="ActivateAction"><arg type="s" direction="in"/><arg type="av" direction="in"/><arg type="a{sv}" direction="in"/></method>
</interface>"#;

fn handle(
    message: &Message,
    events: &RefCell<VecDeque<DesktopEvent>>,
    visible: &Cell<bool>,
) -> Reply {
    if let Some(reply) = introspect::answer(message, INTROSPECTION) {
        return reply;
    }
    if message.interface().as_deref() != Some(INTERFACE) {
        return Reply::unknown_method(message);
    }
    let Ok(args) = message.args() else {
        return Reply::invalid_args("unreadable arguments");
    };
    match message.member().as_deref() {
        Some("Activate") => {
            events.borrow_mut().push_back(DesktopEvent::Reopen {
                has_visible_windows: visible.get(),
            });
            Reply::Return(Vec::new())
        }
        Some("Open") => {
            let Some(uris) = args.first().and_then(Value::as_strings) else {
                return Reply::invalid_args("Open takes a list of URIs");
            };
            events
                .borrow_mut()
                .extend(open_events(uris.into_iter().map(OsString::from), None));
            Reply::Return(Vec::new())
        }
        Some("ActivateAction") => Reply::Return(Vec::new()),
        _ => Reply::unknown_method(message),
    }
}

pub struct ApplicationService {
    _export: Export,
    primary: bool,
}

impl ApplicationService {
    pub fn export(
        connection: &Connection,
        app_id: &str,
        events: Rc<RefCell<VecDeque<DesktopEvent>>>,
        visible: Rc<Cell<bool>>,
    ) -> Result<Self, Error> {
        let path = object_path(app_id)
            .ok_or_else(|| Error::InvalidArgument(format!("{app_id:?} has no object path")))?;
        let flags = NameFlags {
            do_not_queue: true,
            ..NameFlags::default()
        };
        let primary = matches!(
            connection.request_name(app_id, flags)?,
            NameReply::PrimaryOwner | NameReply::AlreadyOwner
        );
        let handler: MethodHandler = Rc::new(move |_connection: &Connection, message: &Message| {
            handle(message, &events, &visible)
        });
        Ok(Self {
            _export: connection.export(&path, handler)?,
            primary,
        })
    }

    pub fn is_primary(&self) -> bool {
        self.primary
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_object_path_follows_the_app_id() {
        assert_eq!(
            object_path("org.example.My-App").as_deref(),
            Some("/org/example/My_App")
        );
        assert_eq!(object_path("bad..id"), None);
    }
}
