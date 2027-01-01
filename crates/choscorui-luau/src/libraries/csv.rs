use super::{Natives, invalid};
use crate::fault::Fault;
use crate::modules::Module;
use csv::{ReaderBuilder, WriterBuilder};

pub(super) fn module() -> Module {
    Module::new("csv", include_str!("../../luau/csv.luau"), |runtime| {
        Ok(Natives::new(runtime, "csv")?
            .function(
                "decode",
                |_, (text, separator): (String, Option<String>)| {
                    ReaderBuilder::new()
                        .has_headers(false)
                        .flexible(true)
                        .delimiter(byte(separator)?)
                        .from_reader(text.as_bytes())
                        .into_deserialize()
                        .collect::<Result<Vec<Vec<String>>, _>>()
                        .map_err(invalid)
                },
            )?
            .function(
                "encode",
                |_, (rows, separator): (Vec<Vec<String>>, Option<String>)| {
                    let mut writer = WriterBuilder::new()
                        .flexible(true)
                        .delimiter(byte(separator)?)
                        .from_writer(Vec::new());
                    for row in rows {
                        writer.write_record(row).map_err(invalid)?;
                    }
                    let bytes = writer.into_inner().map_err(invalid)?;
                    String::from_utf8(bytes).map_err(invalid)
                },
            )?
            .finish())
    })
}

fn byte(separator: Option<String>) -> Result<u8, Fault> {
    match separator.as_deref().map(str::as_bytes) {
        None => Ok(b','),
        Some([byte]) => Ok(*byte),
        Some(_) => Err(invalid("the separator must be one ASCII character")),
    }
}
