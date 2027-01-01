use super::{Natives, encoding, invalid};
use crate::fault::{Fault, Kind};
use crate::modules::Module;
use fs4::{FileExt, TryLockError};
use mlua::{UserData, UserDataRef};
use serde_json::{Value as Json, json};
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;

const ATTEMPTS: usize = 40;
const PAUSE: Duration = Duration::from_millis(50);
const PATIENCE: Duration = Duration::from_secs(2);
const MAX_MESSAGE: u64 = 1 << 20;
const TOKEN: usize = 32;

struct Claim {
    listener: TcpListener,
    token: String,
    _lock: File,
}

struct Handle(Arc<Claim>);

impl UserData for Handle {}

pub(super) fn module() -> Module {
    Module::new(
        "instance",
        include_str!("../../luau/instance.luau"),
        |runtime| {
            let folder = runtime.app_folders().map(|folders| folders.data);
            let held: Arc<Mutex<Option<Arc<Claim>>>> = Arc::default();
            Ok(Natives::new(runtime, "instance")?
                .waitable("claim", move |_, arguments: Option<Vec<String>>| {
                    let folder = folder
                        .clone()
                        .ok_or_else(|| invalid("the app has no identifier"))?;
                    let arguments = arguments.unwrap_or_else(|| std::env::args().skip(1).collect());
                    let held = held.clone();
                    Ok(async move {
                        let mut held = held.lock().await;
                        if let Some(claim) = &*held {
                            return Ok(Some(Handle(claim.clone())));
                        }
                        let Some(lock) = lock(&folder).map_err(problem)? else {
                            tell(&folder, &arguments).await?;
                            return Ok(None);
                        };
                        let claim = Arc::new(Claim::new(&folder, lock).await.map_err(problem)?);
                        *held = Some(claim.clone());
                        Ok(Some(Handle(claim)))
                    })
                })?
                .waitable("next", |_, handle: UserDataRef<Handle>| {
                    let claim = handle.0.clone();
                    Ok(async move {
                        loop {
                            let (stream, _) = claim.listener.accept().await.map_err(problem)?;
                            let read = tokio::time::timeout(PATIENCE, claim.read(stream));
                            if let Ok(Some(arguments)) = read.await {
                                return Ok(arguments);
                            }
                        }
                    })
                })?
                .finish())
        },
    )
}

fn problem(error: io::Error) -> Fault {
    Fault::io(&error, "the instance of the app")
}

fn address(folder: &Path) -> PathBuf {
    folder.join("instance.json")
}

fn lock(folder: &Path) -> io::Result<Option<File>> {
    std::fs::create_dir_all(folder)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(folder.join("instance.lock"))?;
    match FileExt::try_lock(&file) {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

impl Claim {
    async fn new(folder: &Path, lock: File) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let mut secret = [0; TOKEN];
        getrandom::fill(&mut secret).map_err(io::Error::other)?;
        let token = encoding::hex(&secret);
        let text = json!({ "port": listener.local_addr()?.port(), "token": token });
        let file = address(folder);
        match std::fs::remove_file(&file) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => private(&file)?.write_all(text.to_string().as_bytes())?,
        }
        Ok(Self {
            listener,
            token,
            _lock: lock,
        })
    }

    async fn read(&self, stream: TcpStream) -> Option<Vec<String>> {
        let mut text = Vec::new();
        stream.take(MAX_MESSAGE).read_to_end(&mut text).await.ok()?;
        let message: Json = serde_json::from_slice(&text).ok()?;
        if message["token"].as_str() != Some(&self.token) {
            return None;
        }
        serde_json::from_value(message["arguments"].clone()).ok()
    }
}

#[cfg(unix)]
fn private(file: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(file)
}

#[cfg(not(unix))]
fn private(file: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(file)
}

async fn tell(folder: &Path, arguments: &[String]) -> Result<(), Fault> {
    for _ in 0..ATTEMPTS {
        if send(folder, arguments).await.is_some() {
            return Ok(());
        }
        tokio::time::sleep(PAUSE).await;
    }
    Err(Fault::new(
        Kind::Timeout,
        "the app already runs, but it does not answer",
    ))
}

async fn send(folder: &Path, arguments: &[String]) -> Option<()> {
    let text = std::fs::read(address(folder)).ok()?;
    let other: Json = serde_json::from_slice(&text).ok()?;
    let port = u16::try_from(other["port"].as_u64()?).ok()?;
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await.ok()?;
    let message = json!({ "token": other["token"], "arguments": arguments });
    stream
        .write_all(message.to_string().as_bytes())
        .await
        .ok()?;
    stream.shutdown().await.ok()
}
