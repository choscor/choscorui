use super::{Natives, blocking};
use crate::fault::{Fault, Kind};
use crate::modules::Module;
use crate::permissions::{Access, Links};
use mlua::{UserData, UserDataRef};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::Notify;

const QUIET: Duration = Duration::from_millis(100);
const MAX_PATHS: usize = 4096;

#[derive(Default)]
struct Changes {
    paths: BTreeSet<String>,
    closed: bool,
}

struct Watched {
    root: String,
    resolved: PathBuf,
    changes: Mutex<Changes>,
    changed: Notify,
}

struct Handle {
    watched: Arc<Watched>,
    watcher: Arc<Mutex<Option<RecommendedWatcher>>>,
}

impl UserData for Handle {}

pub(super) fn module() -> Module {
    Module::new("watch", include_str!("../../luau/watch.luau"), |runtime| {
        Ok(Natives::new(runtime, "watch")?
            .files("open", |allowed, (path, recursive): (String, bool)| {
                let resolved = allowed.path(&path, Access::Read, Links::Follow)?;
                let watched = Arc::new(Watched {
                    root: path,
                    resolved,
                    changes: Mutex::default(),
                    changed: Notify::new(),
                });
                let sink = watched.clone();
                let mut watcher = notify::recommended_watcher(move |event| sink.record(event))
                    .map_err(|error| problem(error, &watched.root))?;
                let mode = if recursive {
                    RecursiveMode::Recursive
                } else {
                    RecursiveMode::NonRecursive
                };
                watcher
                    .watch(&watched.resolved, mode)
                    .map_err(|error| problem(error, &watched.root))?;
                Ok(Handle {
                    watched,
                    watcher: Arc::new(Mutex::new(Some(watcher))),
                })
            })?
            .waitable("next", |_, handle: UserDataRef<Handle>| {
                let watched = handle.watched.clone();
                Ok(async move { Ok(watched.next().await) })
            })?
            .waitable("close", |_, handle: UserDataRef<Handle>| {
                let (watched, watcher) = (handle.watched.clone(), handle.watcher.clone());
                Ok(blocking(move || {
                    locked(&watched.changes).closed = true;
                    watched.changed.notify_waiters();
                    drop(locked(&watcher).take());
                    Ok(())
                }))
            })?
            .finish())
    })
}

impl Watched {
    fn record(&self, event: notify::Result<Event>) {
        let paths = match event {
            Ok(event) if event.need_rescan() => vec![self.root.clone()],
            Ok(event) if matches!(event.kind, EventKind::Access(_)) => return,
            Ok(event) => event.paths.iter().map(|path| self.given(path)).collect(),
            Err(_) => vec![self.root.clone()],
        };
        let mut changes = locked(&self.changes);
        changes.paths.extend(paths);
        if changes.paths.len() > MAX_PATHS {
            changes.paths = BTreeSet::from([self.root.clone()]);
        }
        drop(changes);
        self.changed.notify_waiters();
    }

    fn given(&self, path: &Path) -> String {
        match path.strip_prefix(&self.resolved) {
            Ok(rest) if rest.as_os_str().is_empty() => self.root.clone(),
            Ok(rest) => Path::new(&self.root)
                .join(rest)
                .to_string_lossy()
                .into_owned(),
            Err(_) => path.to_string_lossy().into_owned(),
        }
    }

    async fn next(&self) -> Option<Vec<String>> {
        loop {
            let changed = self.changed.notified();
            let (waiting, closed) = {
                let changes = locked(&self.changes);
                (changes.paths.is_empty(), changes.closed)
            };
            if closed {
                return None;
            }
            if waiting {
                changed.await;
                continue;
            }
            tokio::time::sleep(QUIET).await;
            let paths = std::mem::take(&mut locked(&self.changes).paths);
            if !paths.is_empty() {
                return Some(paths.into_iter().collect());
            }
        }
    }
}

fn locked<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

fn problem(error: notify::Error, path: &str) -> Fault {
    match error.kind {
        notify::ErrorKind::Io(error) => Fault::io(&error, path),
        notify::ErrorKind::PathNotFound => {
            Fault::new(Kind::NotFound, format!("{path} does not exist"))
        }
        _ => Fault::new(Kind::System, format!("{path}: {error}")),
    }
}
