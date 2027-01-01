pub mod names;
mod rule;
mod value;

pub use crate::ffi::dbus::{
    CallId, Connection, Error, Export, Message, MessageKind, MethodHandler, NameFlags, NameReply,
    Readiness, Reply, Subscription, WatchFd,
};
pub use rule::MatchRule;
pub use value::{InvalidValue, Value};

use std::time::Duration;

pub const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

pub const BUS_NAME: &str = "org.freedesktop.DBus";
const BUS_PATH: &str = "/org/freedesktop/DBus";

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);

impl Connection {
    pub fn call_method(
        &self,
        destination: &str,
        path: &str,
        interface: &str,
        member: &str,
        args: &[Value],
    ) -> Result<Vec<Value>, Error> {
        let message =
            Message::method_call(Some(destination), path, Some(interface), member)?.with(args)?;
        self.call(message, DEFAULT_TIMEOUT)?.args()
    }

    pub fn emit(
        &self,
        path: &str,
        interface: &str,
        member: &str,
        args: &[Value],
    ) -> Result<(), Error> {
        let message = Message::signal(path, interface, member)?.with(args)?;
        self.send(message).map(drop)
    }

    pub fn get_property(
        &self,
        destination: &str,
        path: &str,
        interface: &str,
        name: &str,
    ) -> Result<Value, Error> {
        let reply = self.call_method(
            destination,
            path,
            PROPERTIES,
            "Get",
            &[Value::from(interface), Value::from(name)],
        )?;
        reply
            .into_iter()
            .next()
            .map(|value| value.unvariant().clone())
            .ok_or_else(|| Error::InvalidArgument("Get returned no value".to_owned()))
    }

    pub fn name_available(&self, name: &str) -> Result<bool, Error> {
        if self.name_has_owner(name)? {
            return Ok(true);
        }
        let reply = self.call_method(BUS_NAME, BUS_PATH, BUS_NAME, "ListActivatableNames", &[])?;
        Ok(reply
            .first()
            .and_then(Value::as_strings)
            .is_some_and(|names| names.iter().any(|known| known == name)))
    }
}
