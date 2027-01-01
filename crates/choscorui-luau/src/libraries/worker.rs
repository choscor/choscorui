use super::json::{Marks, Shape};
use super::{Natives, invalid, luau};
use crate::failure::Failure;
use crate::fault::{Fault, Kind};
use crate::mailbox::Mail;
use crate::modules::Module;
use crate::runtime::{Origin, Runtime, RuntimeError};
use crate::watchdog::Halt;
use mlua::{FromLua, IntoLua, Lua, UserData, UserDataRef, Value};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver as Woken, SyncSender, sync_channel};
use std::sync::{Arc, Mutex as Lock, MutexGuard, PoisonError};
use std::thread;
use tokio::sync::mpsc::{Receiver, Sender, channel};
use tokio::sync::{Mutex, watch};

const QUEUE: usize = 64;
const MAX_DEPTH: usize = 128;
const START: &str = "local file, input = ...\nreturn require(`./{file}`)(input)";

type Outcome = Result<Message, Fault>;

pub(super) fn module() -> Module {
    Module::new(
        "worker",
        include_str!("../../luau/worker.luau"),
        |runtime| {
            let parent = runtime.lua().remove_app_data::<Channel>();
            let weak = runtime.downgrade();
            let crew = Crew::default();
            Ok(Natives::new(runtime, "worker")?
                .value("parent", parent)?
                .function(
                    "start",
                    move |_, (file, input, observed): (String, Message, bool)| {
                        let runtime = weak
                            .upgrade()
                            .map(Runtime::from)
                            .ok_or_else(Fault::cancelled)?;
                        let (channel, worker) = start(&runtime, file, input, observed)?;
                        crew.add(worker.control.clone());
                        Ok((channel, worker))
                    },
                )?
                .waitable(
                    "send",
                    |_, (channel, message): (UserDataRef<Channel>, Message)| {
                        if matches!(message, Message::Nil) {
                            return Err(invalid("nil cannot be sent"));
                        }
                        let sender = channel
                            .sender
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .clone();
                        Ok(async move {
                            let over = || invalid("the other side no longer receives messages");
                            sender
                                .ok_or_else(over)?
                                .send(message)
                                .await
                                .map_err(|_| over())
                        })
                    },
                )?
                .waitable("receive", |_, channel: UserDataRef<Channel>| {
                    let receiver = channel.receiver.clone();
                    Ok(async move { Ok(receiver.lock().await.recv().await) })
                })?
                .function("close", |_, channel: UserDataRef<Channel>| {
                    channel
                        .sender
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .take();
                    Ok(())
                })?
                .waitable("await", |_, worker: UserDataRef<Worker>| {
                    worker.observed.store(true, Ordering::Release);
                    let mut outcome = worker.outcome.clone();
                    Ok(async move {
                        outcome
                            .wait_for(Option::is_some)
                            .await
                            .ok()
                            .and_then(|outcome| outcome.clone())
                            .unwrap_or_else(|| {
                                Err(Fault::new(Kind::System, "the worker ended too early"))
                            })
                    })
                })?
                .function("stop", |_, worker: UserDataRef<Worker>| {
                    worker.control.stop();
                    Ok(())
                })?
                .finish())
        },
    )
}

struct Channel {
    sender: Lock<Option<Sender<Message>>>,
    receiver: Arc<Mutex<Receiver<Message>>>,
}

impl UserData for Channel {}

impl Channel {
    fn pair() -> (Self, Self) {
        let (there, here) = (channel(QUEUE), channel(QUEUE));
        let end = |sender, receiver| Self {
            sender: Lock::new(Some(sender)),
            receiver: Arc::new(Mutex::new(receiver)),
        };
        (end(there.0, here.1), end(here.0, there.1))
    }
}

struct Worker {
    control: Arc<Control>,
    outcome: watch::Receiver<Option<Outcome>>,
    observed: Arc<AtomicBool>,
}

impl UserData for Worker {}

#[derive(Default)]
struct Stop {
    requested: bool,
    halt: Option<Halt>,
}

struct Control {
    stop: Lock<Stop>,
    wake: SyncSender<()>,
}

impl Control {
    fn stop(&self) {
        let mut stop = self.stopping();
        stop.requested = true;
        if let Some(halt) = &stop.halt {
            halt.halt();
        }
        drop(stop);
        let _ = self.wake.try_send(());
    }

    fn halt_with(&self, halt: Halt) {
        let mut stop = self.stopping();
        if stop.requested {
            halt.halt();
        }
        stop.halt = Some(halt);
    }

    fn is_stopped(&self) -> bool {
        self.stopping().requested
    }

    fn stopping(&self) -> MutexGuard<'_, Stop> {
        self.stop.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Default)]
struct Crew(RefCell<Vec<Arc<Control>>>);

impl Crew {
    fn add(&self, control: Arc<Control>) {
        let mut crew = self.0.borrow_mut();
        crew.retain(|control| Arc::strong_count(control) > 1);
        crew.push(control);
    }
}

impl Drop for Crew {
    fn drop(&mut self) {
        for control in self.0.take() {
            control.stop();
        }
    }
}

struct Job {
    file: String,
    input: Message,
    channel: Channel,
    control: Arc<Control>,
    woken: Woken<()>,
    origin: Origin,
}

fn start(
    runtime: &Runtime,
    file: String,
    input: Message,
    observed: bool,
) -> Result<(Channel, Worker), Fault> {
    let (wake, woken) = sync_channel(1);
    let control = Arc::new(Control {
        stop: Lock::default(),
        wake,
    });
    let (ours, theirs) = Channel::pair();
    let (finished, outcome) = watch::channel(None);
    let observed = Arc::new(AtomicBool::new(observed));
    let seen = observed.clone();
    let job = Job {
        file,
        input,
        channel: theirs,
        control: control.clone(),
        woken,
        origin: runtime.origin(),
    };
    thread::Builder::new()
        .name("choscorui-luau-worker".to_owned())
        .spawn(move || {
            let mailbox = job.origin.mailbox.clone();
            let result = run(job);
            if let Err(failure) = &result
                && failure.kind != Kind::Cancelled
            {
                let failure = failure.clone();
                mailbox.post(Mail::Failed(Box::new(move || {
                    (!seen.load(Ordering::Acquire)).then_some(failure)
                })));
            }
            finished.send_replace(Some(result.map_err(|failure| located(&failure))));
        })
        .map_err(|error| Fault::new(Kind::System, error.to_string()))?;
    let worker = Worker {
        control,
        outcome,
        observed,
    };
    Ok((ours, worker))
}

fn run(job: Job) -> Result<Message, Failure> {
    let wake = job.control.wake.clone();
    let runtime = job
        .origin
        .builder()
        .on_wake(move || {
            let _ = wake.try_send(());
        })
        .build()
        .map_err(|error| match error {
            RuntimeError::Load(failure) => failure,
            other => Failure::without_source(Fault::new(Kind::System, other.to_string())),
        })?;
    job.control.halt_with(runtime.halt_handle());
    let lua = runtime.lua();
    lua.set_app_data(job.channel);
    let broken = |error: mlua::Error| Failure::from_error(&error);
    let main = lua
        .load(START)
        .set_name("@worker.luau")
        .into_function()
        .map_err(broken)?;
    let task = runtime
        .spawn(&main, (job.file, job.input))
        .map_err(Failure::without_source)?;
    task.observe();
    loop {
        runtime.poll();
        if job.control.is_stopped() {
            return Err(Failure::without_source(Fault::cancelled()));
        }
        if let Some(outcome) = task.outcome() {
            let value = outcome?.pop_front().unwrap_or(Value::Nil);
            return Message::from_lua(value, lua).map_err(broken);
        }
        if job.woken.recv().is_err() {
            return Err(Failure::without_source(Fault::cancelled()));
        }
    }
}

fn located(failure: &Failure) -> Fault {
    let place = match (&failure.file, failure.line) {
        (Some(file), Some(line)) => format!("{file}:{line}: "),
        _ => String::new(),
    };
    Fault::new(failure.kind, format!("{place}{}", failure.message))
}

#[derive(Clone)]
enum Message {
    Nil,
    Null,
    Boolean(bool),
    Integer(i64),
    Number(f64),
    Text(Vec<u8>),
    Bytes(Vec<u8>),
    Table(Vec<(Self, Self)>, Option<Shape>),
}

impl Message {
    fn read(value: &Value, marks: &Marks, depth: usize) -> Result<Self, Fault> {
        if depth > MAX_DEPTH {
            return Err(invalid(
                "the message contains itself or is nested too deeply",
            ));
        }
        Ok(match value {
            value if value.is_null() => Self::Null,
            Value::Nil => Self::Nil,
            Value::Boolean(value) => Self::Boolean(*value),
            Value::Integer(value) => Self::Integer(*value),
            Value::Number(value) => Self::Number(*value),
            Value::String(text) => Self::Text(text.as_bytes().to_vec()),
            Value::Buffer(bytes) => Self::Bytes(bytes.to_vec()),
            Value::Table(table) => {
                let shape = marks.shape(table)?;
                let fields = table
                    .pairs::<Value, Value>()
                    .map(|pair| {
                        let (key, field) = pair.map_err(luau)?;
                        Ok((
                            Self::read(&key, marks, depth + 1)?,
                            Self::read(&field, marks, depth + 1)?,
                        ))
                    })
                    .collect::<Result<_, Fault>>()?;
                Self::Table(fields, shape)
            }
            other => {
                return Err(invalid(format!(
                    "a {} cannot be sent to another worker",
                    other.type_name()
                )));
            }
        })
    }

    fn write(self, lua: &Lua, marks: &Marks) -> mlua::Result<Value> {
        Ok(match self {
            Self::Nil => Value::Nil,
            Self::Null => Value::NULL,
            Self::Boolean(value) => Value::Boolean(value),
            Self::Integer(value) => Value::Integer(value),
            Self::Number(value) => Value::Number(value),
            Self::Text(text) => Value::String(lua.create_string(text)?),
            Self::Bytes(bytes) => Value::Buffer(lua.create_buffer(bytes)?),
            Self::Table(fields, shape) => {
                let table = lua.create_table()?;
                for (key, field) in fields {
                    table.raw_set(key.write(lua, marks)?, field.write(lua, marks)?)?;
                }
                if let Some(shape) = shape {
                    marks.apply(&table, shape)?;
                }
                Value::Table(table)
            }
        })
    }
}

impl FromLua for Message {
    fn from_lua(value: Value, lua: &Lua) -> mlua::Result<Self> {
        Self::read(&value, &Marks::shared(lua)?, 0).map_err(mlua::Error::external)
    }
}

impl IntoLua for Message {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        self.write(lua, &Marks::shared(lua)?)
    }
}
