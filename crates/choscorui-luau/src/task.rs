use crate::fault::{Fault, Kind};
use crate::modules::Module;
use crate::runtime::Runtime;
use crate::scheduler::Task;
use mlua::{Function, UserData, UserDataRef};
use std::rc::Rc;
use std::time::Duration;

struct Handle(Rc<Task>);

impl UserData for Handle {}

pub(crate) fn module() -> Module {
    Module::new("task", include_str!("../luau/task.luau"), |runtime| {
        let native = runtime.lua().create_table()?;
        let spawner = runtime.downgrade();
        native.raw_set(
            "spawn",
            runtime.function("task.spawn", move |_, work: Function| {
                let inner = spawner.upgrade().ok_or_else(Fault::cancelled)?;
                inner.spawn_task(&work, ()).map(Handle)
            })?,
        )?;
        let canceller = runtime.downgrade();
        native.raw_set(
            "cancel",
            runtime.function("task:cancel", move |_, handle: UserDataRef<Handle>| {
                if let Some(inner) = canceller.upgrade() {
                    inner.cancel_task(&handle.0);
                }
                Ok(())
            })?,
        )?;
        native.raw_set(
            "status",
            runtime.function("task:status", |_, handle: UserDataRef<Handle>| {
                Ok(handle.0.status())
            })?,
        )?;
        native.raw_set("await", runtime.await_function()?)?;
        native.raw_set(
            "sleep",
            runtime.waitable("task.sleep", |_, seconds: f64| {
                let duration = Duration::try_from_secs_f64(seconds).map_err(|_| {
                    Fault::new(
                        Kind::Invalid,
                        format!("task.sleep: {seconds} is not a valid number of seconds"),
                    )
                })?;
                Ok(async move {
                    tokio::time::sleep(duration).await;
                    Ok(())
                })
            })?,
        )?;
        Ok(native)
    })
}

impl Runtime {
    fn await_function(&self) -> mlua::Result<Function> {
        let inner = self.downgrade();
        self.waiting_function("task:await", move |lua, handle: UserDataRef<Handle>| {
            let inner = inner.upgrade().ok_or_else(Fault::cancelled)?;
            inner.await_task(&handle.0, lua.current_thread())
        })
    }
}
