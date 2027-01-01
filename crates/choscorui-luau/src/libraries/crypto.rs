use super::encoding::hex;
use super::{Bytes, Natives, invalid};
use crate::fault::{Fault, Kind};
use crate::modules::Module;
use hmac::{Hmac, KeyInit, Mac};
use mlua::BString;
use sha2::{Digest, Sha256, Sha384, Sha512};

const MAX_RANDOM: usize = 1 << 20;

pub(super) fn module() -> Module {
    Module::new(
        "crypto",
        include_str!("../../luau/crypto.luau"),
        |runtime| {
            Ok(Natives::new(runtime, "crypto")?
                .function("hash", |_, (algorithm, data): (String, Bytes)| {
                    hash(&algorithm, &data.0).map(|digest| hex(&digest))
                })?
                .function("hashBytes", |_, (algorithm, data): (String, Bytes)| {
                    hash(&algorithm, &data.0).map(BString::from)
                })?
                .function(
                    "hmac",
                    |_, (algorithm, key, data): (String, Bytes, Bytes)| {
                        sign(&algorithm, &key.0, &data.0).map(|tag| hex(&tag))
                    },
                )?
                .function(
                    "hmacBytes",
                    |_, (algorithm, key, data): (String, Bytes, Bytes)| {
                        sign(&algorithm, &key.0, &data.0).map(BString::from)
                    },
                )?
                .function("equal", |_, (left, right): (Bytes, Bytes)| {
                    let difference = left
                        .0
                        .iter()
                        .zip(&right.0)
                        .fold(0, |difference, (left, right)| difference | (left ^ right));
                    Ok(left.0.len() == right.0.len() && std::hint::black_box(difference) == 0)
                })?
                .function("randomBytes", |_, count: usize| {
                    if count > MAX_RANDOM {
                        return Err(invalid(format!("{count} is more than {MAX_RANDOM} bytes")));
                    }
                    let mut bytes = vec![0; count];
                    fill(&mut bytes)?;
                    Ok(BString::from(bytes))
                })?
                .function("uuid", |_, ()| uuid())?
                .finish())
        },
    )
}

fn unknown(algorithm: &str) -> Fault {
    invalid(format!("no algorithm is named {algorithm:?}"))
}

fn hash(algorithm: &str, data: &[u8]) -> Result<Vec<u8>, Fault> {
    Ok(match algorithm {
        "sha256" => Sha256::digest(data).to_vec(),
        "sha384" => Sha384::digest(data).to_vec(),
        "sha512" => Sha512::digest(data).to_vec(),
        other => return Err(unknown(other)),
    })
}

fn tag<M: Mac + KeyInit>(key: &[u8], data: &[u8]) -> Result<Vec<u8>, Fault> {
    let mut mac = <M as KeyInit>::new_from_slice(key).map_err(invalid)?;
    mac.update(data);
    Ok(mac.finalize().into_bytes().to_vec())
}

fn sign(algorithm: &str, key: &[u8], data: &[u8]) -> Result<Vec<u8>, Fault> {
    match algorithm {
        "sha256" => tag::<Hmac<Sha256>>(key, data),
        "sha384" => tag::<Hmac<Sha384>>(key, data),
        "sha512" => tag::<Hmac<Sha512>>(key, data),
        other => Err(unknown(other)),
    }
}

fn fill(bytes: &mut [u8]) -> Result<(), Fault> {
    getrandom::fill(bytes).map_err(|problem| Fault::new(Kind::System, problem.to_string()))
}

fn uuid() -> Result<String, Fault> {
    let mut bytes = [0; 16];
    fill(&mut bytes)?;
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let text = hex(&bytes);
    Ok([
        &text[..8],
        &text[8..12],
        &text[12..16],
        &text[16..20],
        &text[20..],
    ]
    .join("-"))
}
