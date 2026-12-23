use crate::error::{Blocked, Result};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
};

pub type Files = BTreeMap<String, Vec<u8>>;

pub fn token(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value.as_bytes()[0].is_ascii_alphanumeric()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn device(name: &str) -> bool {
    let base = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || matches!(
        base.as_bytes(),
        [b'C', b'O', b'M', b'1'..=b'9'] | [b'L', b'P', b'T', b'1'..=b'9']
    )
}

pub fn safe_name(name: &str) -> bool {
    token(name) && !device(name) && !name.ends_with('.')
}

pub fn local(path: &Path) -> bool {
    let raw = path.as_os_str().to_string_lossy();
    if raw.starts_with("//")
        || raw.starts_with(r"\\")
        || raw.starts_with(r"\/")
        || raw.starts_with(r"/\")
    {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use std::path::Component;
        for part in path.components() {
            if let Component::Normal(part) = part {
                let part = part.to_string_lossy();
                if part.contains(':') || device(&part) {
                    return false;
                }
            }
        }
        let Ok(absolute) = std::path::absolute(path) else {
            return false;
        };
        for part in absolute.ancestors() {
            match part.symlink_metadata() {
                Ok(meta) if meta.file_attributes() & 0x400 != 0 => return false,
                Err(e) if e.kind() != io::ErrorKind::NotFound => return false,
                _ => {}
            }
        }
    }
    !path.is_symlink()
}

pub fn read(path: &Path, what: &str, limit: usize) -> Result<Vec<u8>> {
    let load = || -> io::Result<Vec<u8>> {
        if !local(path) || !path.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut bytes = Vec::new();
        File::open(path)?
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    let bytes = load().map_err(|_| {
        Blocked::input(
            "read",
            format!("Could not read the {what}."),
            "Use a readable local file, not a symlink or directory.",
        )
    })?;
    if bytes.len() > limit {
        return Err(Blocked::input(
            "size",
            format!("The {what} exceeds the size limit."),
            "Use smaller files.",
        ));
    }
    Ok(bytes)
}

pub fn create(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    file.flush()
}

pub fn workdir() -> Result<tempfile::TempDir> {
    let temp = std::env::temp_dir();
    if !temp.is_absolute() || !local(&temp) {
        return Err(Blocked::stop(
            "temp",
            "Temporary storage is not a local folder.",
            "Use an absolute local temporary path without network shares or symlinks.",
        ));
    }
    let mut builder = tempfile::Builder::new();
    builder.prefix("fake-repro-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    Ok(builder.tempdir_in(temp)?)
}

pub fn cleanup(work: tempfile::TempDir) -> Result<()> {
    #[cfg(windows)]
    let path = work.path().to_owned();
    if work.close().is_ok() {
        return Ok(());
    }
    // Windows may briefly retain a child's current directory after termination.
    #[cfg(windows)]
    for ms in [5, 10, 20, 40, 80, 160, 320] {
        std::thread::sleep(std::time::Duration::from_millis(ms));
        match fs::remove_dir(&path) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e)
                if e.kind() == io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(32) => {}
            Err(_) => break,
        }
    }
    Err(Blocked::stop(
        "cleanup",
        "Temporary files may remain.",
        "Inspect your temporary folder for directories beginning with fake-repro-.",
    ))
}

pub fn unchanged(path: &Path, expected: &[u8]) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() == expected.len() as u64)
        && fs::read(path).is_ok_and(|bytes| bytes == expected)
}

fn destination_error() -> Blocked {
    Blocked::export(
        "destination",
        "Could not create a new output folder.",
        "Choose an unused name under an existing writable folder.",
    )
}

pub fn check_destination(path: &Path) -> Result<()> {
    if !local(path)
        || path.parent().is_some_and(Path::is_symlink)
        || !matches!(path.try_exists(), Ok(false))
    {
        return Err(destination_error());
    }
    Ok(())
}

pub fn write_new(path: &Path, files: &Files) -> Result<()> {
    write_with(path, files, |f, bytes| {
        f.write_all(bytes)?;
        f.sync_all()
    })
}

fn write_with(
    path: &Path,
    files: &Files,
    mut save: impl FnMut(&mut File, &[u8]) -> io::Result<()>,
) -> Result<()> {
    let folder = fs::DirBuilder::new();
    #[cfg(unix)]
    let folder = {
        use std::os::unix::fs::DirBuilderExt;
        let mut folder = folder;
        folder.mode(0o700);
        folder
    };
    check_destination(path)?;
    // The preflight cannot reserve the name. Creation must still be exclusive.
    if !files.keys().all(|s| safe_name(s)) || folder.create(path).is_err() {
        return Err(destination_error());
    }
    let mut created = Vec::new();
    let mut write = || -> io::Result<()> {
        for (name, bytes) in files {
            let target = path.join(name);
            let mut f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)?;
            created.push(target);
            save(&mut f, bytes)?;
        }
        if !local(path)
            || path.read_dir()?.count() != files.len()
            || files
                .iter()
                .any(|(name, bytes)| !unchanged(&path.join(name), bytes))
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    };
    if write().is_err() {
        if local(path) {
            for target in created {
                let _ = fs::remove_file(target);
            }
            if fs::remove_dir(path).is_ok() {
                return Err(Blocked::export(
                    "write",
                    "Could not write the files.",
                    "Check disk space and permissions.",
                ));
            }
        }
        return Err(Blocked::export(
            "cleanup",
            "The output folder may be incomplete.",
            "Inspect the destination before using it.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_writes_and_corrupt_readback_roll_back() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("out");
        let files = Files::from([("a".into(), vec![1]), ("b".into(), vec![2, 3])]);
        for corrupt in [false, true] {
            let error = write_with(&dest, &files, |f, bytes| {
                if bytes == [1] {
                    return f.write_all(bytes);
                }
                assert_eq!(fs::read(dest.join("a")).unwrap(), [1]);
                f.write_all(&[2])?;
                if corrupt {
                    Ok(())
                } else {
                    Err(io::ErrorKind::StorageFull.into())
                }
            })
            .unwrap_err();
            assert_eq!(error.code, "write");
            assert!(!dest.exists());
        }
    }

    #[test]
    fn cleanup_never_removes_an_unrelated_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("out");
        let files = Files::from([("test".into(), vec![1])]);
        let error = write_with(&dest, &files, |_, _| {
            fs::write(dest.join("unrelated"), b"keep")?;
            Err(io::ErrorKind::StorageFull.into())
        })
        .unwrap_err();
        assert_eq!(error.code, "cleanup");
        assert!(!dest.join("test").exists());
        assert_eq!(fs::read(dest.join("unrelated")).unwrap(), b"keep");
    }
}
