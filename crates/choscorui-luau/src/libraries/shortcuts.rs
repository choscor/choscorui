use super::{Natives, invalid};
use crate::fault::{Fault, Kind};
use crate::modules::Module;
use crate::permissions::Feature;
use global_hotkey::hotkey::HotKey;
use global_hotkey::{Error, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use mlua::{UserData, UserDataRef};
use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use tokio::sync::watch;

type Presses = watch::Sender<u64>;

static REGISTERED: LazyLock<Mutex<HashMap<u32, Arc<Presses>>>> = LazyLock::new(|| {
    GlobalHotKeyEvent::set_event_handler(Some(|event: GlobalHotKeyEvent| {
        if event.state == HotKeyState::Pressed
            && let Some(presses) = registered().get(&event.id)
        {
            presses.send_modify(|count| *count += 1);
        }
    }));
    Mutex::default()
});

fn registered() -> MutexGuard<'static, HashMap<u32, Arc<Presses>>> {
    REGISTERED.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Shortcut {
    key: HotKey,
    manager: Rc<OnceCell<GlobalHotKeyManager>>,
    presses: watch::Receiver<u64>,
    last: Arc<tokio::sync::Mutex<u64>>,
}

impl UserData for Shortcut {}

impl Shortcut {
    fn remove(&self) -> Result<(), Fault> {
        if registered().remove(&self.key.id()).is_some()
            && let Some(manager) = self.manager.get()
        {
            manager.unregister(self.key).map_err(problem)?;
        }
        Ok(())
    }
}

pub(super) fn module() -> Module {
    Module::new(
        "shortcuts",
        include_str!("../../luau/shortcuts.luau"),
        |runtime| {
            let permissions = runtime.permissions();
            let manager: Rc<OnceCell<GlobalHotKeyManager>> = Rc::default();
            Ok(Natives::new(runtime, "shortcuts")?
                .function("register", move |_, keys: String| {
                    permissions.feature(Feature::Shortcuts)?;
                    let key: HotKey = keys.parse().map_err(invalid)?;
                    supported()?;
                    let presses = Arc::new(Presses::new(0));
                    let receiver = presses.subscribe();
                    if registered().contains_key(&key.id()) {
                        return Err(taken(&keys));
                    }
                    let current = match manager.get() {
                        Some(current) => current,
                        None => {
                            let created = GlobalHotKeyManager::new().map_err(problem)?;
                            manager.get_or_init(|| created)
                        }
                    };
                    current.register(key).map_err(|error| match error {
                        Error::AlreadyRegistered(_) => taken(&keys),
                        other => problem(other),
                    })?;
                    registered().insert(key.id(), presses);
                    Ok(Shortcut {
                        key,
                        manager: manager.clone(),
                        presses: receiver,
                        last: Arc::default(),
                    })
                })?
                .waitable("next", |_, shortcut: UserDataRef<Shortcut>| {
                    let (mut presses, last) = (shortcut.presses.clone(), shortcut.last.clone());
                    Ok(async move {
                        let mut last = last.lock().await;
                        let pressed = presses.wait_for(|count| *count > *last).await.is_ok();
                        *last += u64::from(pressed);
                        Ok(pressed)
                    })
                })?
                .function("remove", |_, shortcut: UserDataRef<Shortcut>| {
                    shortcut.remove()
                })?
                .finish())
        },
    )
}

fn supported() -> Result<(), Fault> {
    let present = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    if cfg!(target_os = "linux") && (present("WAYLAND_DISPLAY") || !present("DISPLAY")) {
        return Err(Fault::new(
            Kind::Unsupported,
            "on Linux, global shortcuts need an X11 session",
        ));
    }
    Ok(())
}

fn taken(keys: &str) -> Fault {
    Fault::new(
        Kind::AlreadyExists,
        format!("{keys} is already a global shortcut"),
    )
}

fn problem(error: Error) -> Fault {
    Fault::new(Kind::System, error.to_string())
}
