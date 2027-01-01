use super::portal::{self, RequestError};
use crate::dbus::{Connection, Error, Value};
use choscorui_core::PrintJob;
use std::fs;
use std::io::Write;
use std::os::fd::OwnedFd;

const INTERFACE: &str = "org.freedesktop.portal.Print";
const MILLIMETRES: f64 = 25.4 / 72.0;

fn unnamed_file(bytes: &[u8]) -> std::io::Result<OwnedFd> {
    let path = std::env::temp_dir().join(format!("{}.pdf", portal::token()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    let read = file
        .write_all(bytes)
        .and_then(|()| fs::File::open(&path))
        .map(OwnedFd::from);
    fs::remove_file(path)?;
    read
}

fn page_setup(job: &PrintJob) -> Value {
    Value::vardict([
        ("Width", Value::from(job.size.width * MILLIMETRES)),
        ("Height", Value::from(job.size.height * MILLIMETRES)),
        ("MarginTop", Value::from(0.0)),
        ("MarginBottom", Value::from(0.0)),
        ("MarginLeft", Value::from(0.0)),
        ("MarginRight", Value::from(0.0)),
    ])
}

pub(crate) fn print(
    connection: &Connection,
    job: &PrintJob,
    pdf: &[u8],
    window: &str,
    wait: &dyn Fn() -> Result<(), Error>,
) -> Result<bool, RequestError> {
    let empty = || Value::vardict(Vec::<(String, Value)>::new());
    let title = Value::from(job.title.as_str());
    let prepared = portal::request(
        connection,
        INTERFACE,
        "PreparePrint",
        vec![
            Value::from(window),
            title.clone(),
            empty(),
            page_setup(job),
            Value::vardict([("modal", Value::from(true))]),
        ],
        wait,
    )?;
    if prepared.code == 1 {
        return Ok(false);
    }
    let token = prepared
        .results
        .get("token")
        .and_then(Value::as_u32)
        .filter(|_| prepared.code == 0)
        .ok_or_else(|| RequestError::Failed("the print dialog gave no token".to_owned()))?;
    let file = unnamed_file(pdf).map_err(|error| RequestError::Failed(error.to_string()))?;
    let printed = portal::request(
        connection,
        INTERFACE,
        "Print",
        vec![
            Value::from(window),
            title,
            Value::from(file),
            Value::vardict([("token", Value::from(token))]),
        ],
        wait,
    )?;
    match printed.code {
        0 => Ok(true),
        1 => Ok(false),
        code => Err(RequestError::Failed(format!("printing ended with {code}"))),
    }
}
