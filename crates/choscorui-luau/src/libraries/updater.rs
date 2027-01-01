use super::{Bytes, Natives, blocking, invalid};
use crate::fault::{Fault, Kind};
use crate::modules::Module;
use crate::permissions::{Access, Feature, Links};
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::Path;

const CHUNK: usize = 64 * 1024;

pub(super) fn module() -> Module {
    Module::new(
        "updater",
        include_str!("../../luau/updater.luau"),
        |runtime| {
            let permissions = runtime.permissions();
            Ok(Natives::new(runtime, "updater")?
                .function(
                    "verify",
                    |_, (key, signature, text): (String, String, Bytes)| {
                        PublicKey::from_base64(&key)
                            .map_err(|_| invalid("the public key is not a minisign key"))?
                            .verify(
                                &text.0,
                                &Signature::decode(&signature).map_err(|_| forged())?,
                                false,
                            )
                            .map_err(|_| forged())
                    },
                )?
                .function("isNewer", |_, (offered, current): (String, String)| {
                    Ok(version(&offered)? > version(&current)?)
                })?
                .waitable("install", move |_, (path, hash): (String, String)| {
                    permissions.feature(Feature::Updates)?;
                    let file = permissions.path(&path, Access::Read, Links::Follow)?;
                    Ok(blocking(move || {
                        check(&file, &hash)?;
                        install(&file)
                    }))
                })?
                .finish())
        },
    )
}

fn forged() -> Fault {
    Fault::new(
        Kind::Permission,
        "the update is not signed with the key of the app",
    )
}

fn version(text: &str) -> Result<Version, Fault> {
    Version::parse(text).map_err(|error| invalid(format!("{text:?} is not a version: {error}")))
}

fn check(file: &Path, hash: &str) -> Result<(), Fault> {
    let mut digest = Sha256::new();
    let mut reader = BufReader::with_capacity(CHUNK, File::open(file).map_err(failed)?);
    loop {
        let chunk = reader.fill_buf().map_err(failed)?;
        if chunk.is_empty() {
            break;
        }
        digest.update(chunk);
        let read = chunk.len();
        reader.consume(read);
    }
    if super::encoding::hex(&digest.finalize()).eq_ignore_ascii_case(hash) {
        Ok(())
    } else {
        Err(Fault::new(
            Kind::Permission,
            "the downloaded update does not match its signed hash",
        ))
    }
}

fn failed(error: io::Error) -> Fault {
    Fault::io(&error, "the update")
}

#[cfg(target_os = "linux")]
fn install(file: &Path) -> Result<(), Fault> {
    use std::os::unix::fs::PermissionsExt;
    let image = super::app_image().ok_or_else(|| {
        Fault::new(
            Kind::Unsupported,
            "only an app that runs as an AppImage can update itself",
        )
    })?;
    let (draft, mut target) = super::fs::Draft::create(image).map_err(failed)?;
    File::open(file)
        .and_then(|mut source| io::copy(&mut source, &mut target))
        .and_then(|_| target.set_permissions(std::fs::Permissions::from_mode(0o755)))
        .and_then(|()| target.sync_all())
        .map_err(failed)?;
    drop(target);
    draft.keep()
}

#[cfg(target_os = "macos")]
fn install(file: &Path) -> Result<(), Fault> {
    let program = std::env::current_exe().map_err(failed)?;
    let bundle = program
        .ancestors()
        .find(|path| path.extension().is_some_and(|extension| extension == "app"))
        .ok_or_else(|| {
            Fault::new(
                Kind::Unsupported,
                "only an app in an app bundle can update itself",
            )
        })?;
    replace_bundle(file, bundle).map_err(failed)
}

#[cfg(target_os = "macos")]
fn replace_bundle(archive: &Path, bundle: &Path) -> io::Result<()> {
    use std::fs;
    let folder = bundle
        .parent()
        .ok_or(io::ErrorKind::InvalidInput)?
        .join(super::random_name()?);
    let fresh = folder.join("new");
    let replaced = (|| {
        fs::create_dir_all(&fresh)?;
        let unpacked = std::process::Command::new("/usr/bin/ditto")
            .args(["-x", "-k"])
            .args([archive, &fresh])
            .status()?;
        let offered = fs::read_dir(&fresh)?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| path.extension().is_some_and(|extension| extension == "app"))
            .filter(|_| unpacked.success())
            .ok_or_else(|| io::Error::other("the archive contains no app bundle"))?;
        let old = folder.join("old.app");
        fs::rename(bundle, &old)?;
        fs::rename(&offered, bundle).inspect_err(|_| {
            let _ = fs::rename(&old, bundle);
        })
    })();
    let _ = fs::remove_dir_all(&folder);
    replaced
}

#[cfg(windows)]
fn install(file: &Path) -> Result<(), Fault> {
    let is_package = file
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("msi"));
    let mut command = if is_package {
        let mut command = std::process::Command::new("msiexec");
        command.arg("/i").arg(file).arg("/passive");
        command
    } else {
        std::process::Command::new(file)
    };
    command.spawn().map(|_| ()).map_err(failed)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn install(_: &Path) -> Result<(), Fault> {
    Err(Fault::new(
        Kind::Unsupported,
        "an app cannot update itself on this system",
    ))
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::replace_bundle;
    use std::fs;
    use std::process::Command;

    #[test]
    fn a_bundle_is_replaced_whole_or_left_alone() {
        let root = std::env::temp_dir().join(format!("choscorui-update-{}", std::process::id()));
        let (bundle, offered) = (root.join("App.app"), root.join("next/App.app"));
        for (folder, text) in [(&bundle, "1"), (&offered, "2")] {
            fs::create_dir_all(folder).unwrap();
            fs::write(folder.join("version"), text).unwrap();
        }
        fs::write(bundle.join("removed"), "").unwrap();
        fs::write(root.join("broken.zip"), "not a zip").unwrap();
        let packed = Command::new("/usr/bin/ditto")
            .args(["-c", "-k", "--keepParent"])
            .args([&offered, &root.join("next.zip")])
            .status()
            .unwrap();
        assert!(packed.success());
        assert!(replace_bundle(&root.join("broken.zip"), &bundle).is_err());
        assert_eq!(fs::read(bundle.join("version")).unwrap(), b"1");
        replace_bundle(&root.join("next.zip"), &bundle).unwrap();
        assert_eq!(fs::read(bundle.join("version")).unwrap(), b"2");
        assert!(!bundle.join("removed").exists());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 4);
        fs::remove_dir_all(&root).unwrap();
    }
}
