#![forbid(unsafe_code)]

#[cfg(kani)]
mod dates;
#[cfg(kani)]
mod geometry;
#[cfg(kani)]
mod ordering;

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;

pub fn traces(name: &str) -> impl Iterator<Item = String> {
    let directory = std::env::var_os("CHOSCORUI_TRACES")
        .expect("CHOSCORUI_TRACES is not set; run scripts/verify.sh, which writes the traces");
    let path = PathBuf::from(directory).join(name);
    let file = File::open(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    BufReader::new(file)
        .lines()
        .map(|line| line.expect("a trace is UTF-8 text"))
}
