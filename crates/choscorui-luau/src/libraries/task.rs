use super::{Natives, invalid};
use crate::fault::Fault;
use crate::modules::Module;
use crate::scheduler::Task;
use mlua::{Function, UserData, UserDataRef};
use std::rc::Rc;
use std::time::Duration;

struct Handle(Rc<Task>);

impl UserData for Handle {}

pub(super) fn module() -> Module {
    Module::new("task", include_str!("../../luau/task.luau"), |runtime| {
        let spawner = runtime.downgrade();
        let canceller = runtime.downgrade();
        let inner = runtime.downgrade();
        let wait_for = runtime.waiting_function(
            "task.await".to_owned(),
            move |lua, handle: UserDataRef<Handle>| {
                let inner = inner.upgrade().ok_or_else(Fault::cancelled)?;
                inner.await_task(&handle.0, lua.current_thread())
            },
        )?;
        Ok(Natives::new(runtime, "task")?
            .function("spawn", move |_, work: Function| {
                let inner = spawner.upgrade().ok_or_else(Fault::cancelled)?;
                inner.spawn_task(&work, ()).map(Handle)
            })?
            .function("cancel", move |_, handle: UserDataRef<Handle>| {
                if let Some(inner) = canceller.upgrade() {
                    inner.cancel_task(&handle.0);
                }
                Ok(())
            })?
            .function("status", |_, handle: UserDataRef<Handle>| {
                Ok(handle.0.status())
            })?
            .value("await", wait_for)?
            .waitable("sleep", |_, seconds: f64| {
                let duration = Duration::try_from_secs_f64(seconds)
                    .map_err(|_| invalid(format!("{seconds} is not a valid number of seconds")))?;
                Ok(async move {
                    tokio::time::sleep(duration).await;
                    Ok(())
                })
            })?
            .finish())
    })
}
