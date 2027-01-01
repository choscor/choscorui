use super::{Natives, blocking, program_path};
use crate::fault::{Fault, Kind};
use crate::modules::Module;
use crate::permissions::Feature;
use crate::runtime::Runtime;
use auto_launch::{AutoLaunch, AutoLaunchBuilder, Error};

pub(super) fn module() -> Module {
    Module::new(
        "startup",
        include_str!("../../luau/startup.luau"),
        |runtime| {
            let (enable, disable, check) = (item(runtime), item(runtime), item(runtime));
            Ok(Natives::new(runtime, "startup")?
                .waitable("enable", move |_, arguments: Option<Vec<String>>| {
                    let item = enable(arguments.unwrap_or_default())?;
                    Ok(blocking(move || item.enable().map_err(problem)))
                })?
                .waitable("disable", move |_, ()| {
                    let item = disable(Vec::new())?;
                    Ok(blocking(move || {
                        if item.is_enabled().map_err(problem)? {
                            item.disable().map_err(problem)?;
                        }
                        Ok(())
                    }))
                })?
                .waitable("isEnabled", move |_, ()| {
                    let item = check(Vec::new())?;
                    Ok(blocking(move || item.is_enabled().map_err(problem)))
                })?
                .finish())
        },
    )
}

fn item(runtime: &Runtime) -> impl Fn(Vec<String>) -> Result<AutoLaunch, Fault> + use<> {
    let (permissions, identifier) = (runtime.permissions(), runtime.identifier());
    move |arguments| {
        permissions.feature(Feature::Startup)?;
        let program = program_path().map_err(|error| Fault::io(&error, "the app"))?;
        AutoLaunchBuilder::new()
            .set_app_name(identifier.as_deref().map_err(Clone::clone)?)
            .set_app_path(&program.to_string_lossy())
            .set_args(&arguments)
            .build()
            .map_err(problem)
    }
}

fn problem(error: Error) -> Fault {
    match error {
        Error::Io(error) => Fault::io(&error, "the login item"),
        Error::UnsupportedOS => Fault::new(Kind::Unsupported, error.to_string()),
        other => Fault::new(Kind::System, other.to_string()),
    }
}
