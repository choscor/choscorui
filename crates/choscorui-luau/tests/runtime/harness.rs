use choscorui_luau::mlua::{FromLuaMulti, Function};
use choscorui_luau::{Failure, Runtime, RuntimeBuilder, TaskHandle};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(20);

pub struct App {
    pub runtime: Runtime,
    pub reported: Rc<RefCell<Vec<Failure>>>,
    woken: Receiver<()>,
}

impl App {
    pub fn new() -> Self {
        Self::build(Runtime::builder())
    }

    pub fn build(builder: RuntimeBuilder) -> Self {
        let (wake, woken) = channel();
        let reported: Rc<RefCell<Vec<Failure>>> = Rc::default();
        let errors = reported.clone();
        let runtime = builder
            .on_wake(move || {
                let _ = wake.send(());
            })
            .on_error(move |failure| errors.borrow_mut().push(failure.clone()))
            .build()
            .expect("the runtime starts");
        Self {
            runtime,
            reported,
            woken,
        }
    }

    pub fn function(&self, source: &str) -> Function {
        self.runtime
            .lua()
            .load(source)
            .set_name("@test.luau")
            .into_function()
            .expect("the test script compiles")
    }

    pub fn start(&self, source: &str) -> TaskHandle {
        let work = self.function(source);
        self.runtime.spawn(&work, ()).expect("the task starts")
    }

    pub fn wait(&self) {
        self.woken
            .recv_timeout(PATIENCE)
            .expect("the runtime asks for a poll");
        self.runtime.poll();
    }

    pub fn finish<R: FromLuaMulti>(&self, task: &TaskHandle) -> Result<R, Failure> {
        loop {
            if let Some(outcome) = task.outcome() {
                let values = outcome?;
                return Ok(R::from_lua_multi(values, self.runtime.lua()).expect("the result type"));
            }
            self.wait();
        }
    }

    pub fn run<R: FromLuaMulti>(&self, source: &str) -> Result<R, Failure> {
        self.finish(&self.start(source))
    }
}

pub struct Folder(PathBuf);

impl Folder {
    pub fn with(files: &[(&str, &str)]) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!(
            "choscorui-luau-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let folder = Self(std::env::temp_dir().join(name));
        for (path, text) in files {
            let path = folder.0.join(path);
            std::fs::create_dir_all(path.parent().expect("a parent folder"))
                .expect("the folder is created");
            std::fs::write(path, text).expect("the file is written");
        }
        folder
    }

    pub fn path(&self) -> &PathBuf {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
