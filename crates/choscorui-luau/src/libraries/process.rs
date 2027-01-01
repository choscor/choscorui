use super::{Bytes, Natives, invalid, luau};
use crate::fault::{Fault, Kind};
use crate::modules::Module;
use crate::permissions::{Access, Links, Permissions};
use mlua::{BString, IntoLua, Lua, Table, UserData, UserDataRef, Value};
use std::collections::BTreeMap;
use std::process::{ExitStatus, Stdio};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command};
use tokio::sync::{Mutex, Notify};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

struct Plan {
    program: String,
    arguments: Vec<String>,
    folder: Option<String>,
    variables: BTreeMap<String, String>,
    input: Option<Vec<u8>>,
}

impl Plan {
    fn new(allowed: &Permissions, program: String, options: Option<Table>) -> Result<Self, Fault> {
        allowed.program(&program)?;
        let mut plan = Self {
            program,
            arguments: Vec::new(),
            folder: None,
            variables: BTreeMap::new(),
            input: None,
        };
        if let Some(options) = options {
            let read = || -> mlua::Result<_> {
                Ok((
                    options.get::<Option<Vec<String>>>("arguments")?,
                    options.get::<Option<String>>("folder")?,
                    options.get::<Option<BTreeMap<String, String>>>("variables")?,
                    options.get::<Option<Bytes>>("input")?,
                ))
            };
            let (arguments, folder, variables, input) = read().map_err(luau)?;
            plan.arguments = arguments.unwrap_or_default();
            plan.folder = folder;
            plan.variables = variables.unwrap_or_default();
            plan.input = input.map(|input| input.0);
        }
        Ok(plan)
    }

    fn start(&self, allowed: &Permissions) -> Result<Child, Fault> {
        let mut command = Command::new(&self.program);
        command
            .args(&self.arguments)
            .envs(&self.variables)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Some(folder) = &self.folder {
            command.current_dir(allowed.path(folder, Access::Read, Links::Follow)?);
        }
        #[cfg(windows)]
        command.creation_flags(CREATE_NO_WINDOW);
        command
            .spawn()
            .map_err(|error| Fault::io(&error, &self.program))
    }
}

struct Exit(ExitStatus);

impl IntoLua for Exit {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let exit = lua.create_table()?;
        exit.raw_set("ok", self.0.success())?;
        exit.raw_set("code", self.0.code())?;
        Ok(Value::Table(exit))
    }
}

struct Output {
    exit: Exit,
    output: Vec<u8>,
    errors: Vec<u8>,
}

impl IntoLua for Output {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let value = self.exit.into_lua(lua)?;
        if let Value::Table(table) = &value {
            table.raw_set("output", BString::from(self.output))?;
            table.raw_set("errors", BString::from(self.errors))?;
        }
        Ok(value)
    }
}

struct Streams {
    child: Mutex<Child>,
    stop: Notify,
    input: Mutex<Option<ChildStdin>>,
    output: Mutex<BufReader<ChildStdout>>,
    errors: Mutex<BufReader<ChildStderr>>,
}

struct Handle(Arc<Streams>);

impl UserData for Handle {}

pub(super) fn module() -> Module {
    Module::new(
        "process",
        include_str!("../../luau/process.luau"),
        |runtime| {
            let (run, start) = (runtime.permissions(), runtime.permissions());
            Ok(Natives::new(runtime, "process")?
                .waitable(
                    "run",
                    move |_, (program, options): (String, Option<Table>)| {
                        let allowed = run.clone();
                        let plan = Plan::new(&allowed, program, options)?;
                        Ok(async move { collect(plan, &allowed).await })
                    },
                )?
                .waitable(
                    "start",
                    move |_, (program, options): (String, Option<Table>)| {
                        let allowed = start.clone();
                        let mut plan = Plan::new(&allowed, program, options)?;
                        Ok(async move {
                            let (child, input, output, errors) = open(&plan, &allowed)?;
                            let streams = Streams {
                                child: Mutex::new(child),
                                stop: Notify::new(),
                                input: Mutex::new(Some(input)),
                                output: Mutex::new(BufReader::new(output)),
                                errors: Mutex::new(BufReader::new(errors)),
                            };
                            if let Some(input) = plan.input.take() {
                                write(&streams, &input).await?;
                            }
                            Ok(Handle(Arc::new(streams)))
                        })
                    },
                )?
                .waitable(
                    "write",
                    |_, (handle, data): (UserDataRef<Handle>, Bytes)| {
                        let streams = handle.0.clone();
                        Ok(async move { write(&streams, &data.0).await })
                    },
                )?
                .waitable("closeInput", |_, handle: UserDataRef<Handle>| {
                    let streams = handle.0.clone();
                    Ok(async move {
                        streams.input.lock().await.take();
                        Ok(())
                    })
                })?
                .waitable("readLine", |_, handle: UserDataRef<Handle>| {
                    let streams = handle.0.clone();
                    Ok(async move { line(&mut *streams.output.lock().await).await })
                })?
                .waitable("readErrorLine", |_, handle: UserDataRef<Handle>| {
                    let streams = handle.0.clone();
                    Ok(async move { line(&mut *streams.errors.lock().await).await })
                })?
                .waitable("wait", |_, handle: UserDataRef<Handle>| {
                    let streams = handle.0.clone();
                    Ok(async move {
                        let mut child = streams.child.lock().await;
                        tokio::select! {
                            exit = child.wait() => return exit.map(Exit).map_err(failed),
                            () = streams.stop.notified() => {}
                        }
                        child.kill().await.map_err(failed)?;
                        child.wait().await.map(Exit).map_err(failed)
                    })
                })?
                .function("stop", |_, handle: UserDataRef<Handle>| {
                    match handle.0.child.try_lock() {
                        Ok(mut child) => {
                            let _ = child.start_kill();
                        }
                        Err(_) => handle.0.stop.notify_one(),
                    }
                    Ok(())
                })?
                .finish())
        },
    )
}

type Opened = (Child, ChildStdin, ChildStdout, ChildStderr);

fn open(plan: &Plan, allowed: &Permissions) -> Result<Opened, Fault> {
    let mut child = plan.start(allowed)?;
    match (child.stdin.take(), child.stdout.take(), child.stderr.take()) {
        (Some(input), Some(output), Some(errors)) => Ok((child, input, output, errors)),
        _ => Err(invalid("the program has no input or output")),
    }
}

fn failed(error: std::io::Error) -> Fault {
    Fault::io(&error, "the program")
}

async fn collect(mut plan: Plan, allowed: &Permissions) -> Result<Output, Fault> {
    let (mut child, mut input, mut output, mut errors) = open(&plan, allowed)?;
    let data = plan.input.take().unwrap_or_default();
    let feed = async move {
        let _ = input.write_all(&data).await;
        drop(input);
        Ok(())
    };
    let (mut printed, mut problems) = (Vec::new(), Vec::new());
    let (_, _, _, exit) = tokio::try_join!(
        feed,
        output.read_to_end(&mut printed),
        errors.read_to_end(&mut problems),
        child.wait(),
    )
    .map_err(failed)?;
    Ok(Output {
        exit: Exit(exit),
        output: printed,
        errors: problems,
    })
}

async fn write(streams: &Streams, data: &[u8]) -> Result<(), Fault> {
    let mut input = streams.input.lock().await;
    let input = input
        .as_mut()
        .ok_or_else(|| Fault::new(Kind::Invalid, "the input is closed"))?;
    input.write_all(data).await.map_err(failed)?;
    input.flush().await.map_err(failed)
}

async fn line(
    from: &mut (impl AsyncBufReadExt + AsyncRead + Unpin),
) -> Result<Option<BString>, Fault> {
    let mut line = Vec::new();
    if from.read_until(b'\n', &mut line).await.map_err(failed)? == 0 {
        return Ok(None);
    }
    if line.ends_with(b"\n") {
        line.pop();
        if line.ends_with(b"\r") {
            line.pop();
        }
    }
    Ok(Some(BString::from(line)))
}
