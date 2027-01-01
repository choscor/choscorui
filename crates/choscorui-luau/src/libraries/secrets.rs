use super::{Natives, blocking};
use crate::fault::{Fault, Kind};
use crate::modules::Module;
use keyring::{Entry, Error};
use std::sync::Arc;

pub(super) fn module() -> Module {
    Module::new(
        "secrets",
        include_str!("../../luau/secrets.luau"),
        |runtime| {
            let app = runtime.identifier();
            let (getter, setter, remover) = (app.clone(), app.clone(), app);
            Ok(Natives::new(runtime, "secrets")?
                .waitable("get", move |_, name: String| {
                    let app = getter.clone()?;
                    Ok(blocking(move || found(entry(&app, &name)?.get_password())))
                })?
                .waitable("set", move |_, (name, value): (String, String)| {
                    let app = setter.clone()?;
                    Ok(blocking(move || {
                        entry(&app, &name)?.set_password(&value).map_err(problem)
                    }))
                })?
                .waitable("remove", move |_, name: String| {
                    let app = remover.clone()?;
                    Ok(blocking(move || {
                        found(entry(&app, &name)?.delete_credential()).map(|_| ())
                    }))
                })?
                .finish())
        },
    )
}

fn entry(app: &Arc<str>, name: &str) -> Result<Entry, Fault> {
    Entry::new(app, name).map_err(problem)
}

fn found<T>(result: keyring::Result<T>) -> Result<Option<T>, Fault> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(Error::NoEntry) => Ok(None),
        Err(error) => Err(problem(error)),
    }
}

fn problem(error: Error) -> Fault {
    let kind = match error {
        Error::NoStorageAccess(_) => Kind::Permission,
        Error::NoDefaultStore => Kind::Unsupported,
        Error::TooLong(..) | Error::Invalid(..) | Error::BadEncoding(_) => Kind::Invalid,
        _ => Kind::System,
    };
    Fault::new(kind, error.to_string())
}
