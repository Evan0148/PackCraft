use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::ipc::Channel;
use tauri_plugin_updater::Update;

const MAX_PACKAGE: u64 = 192 * 1024 * 1024;
const PROGRESS_STEP: u64 = 256 * 1024;
const PORTABLE_EXE: &str = "PackCraft.exe";

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Progress {
    Downloading { received: u64, total: Option<u64> },
    Installing,
}

#[derive(Debug, thiserror::Error)]
pub enum PayloadError {
    #[error("更新包地址必须是 GitHub 或 Gitee 的 HTTPS 地址。")]
    DownloadUrl,
    #[error("下载更新失败：{0}")]
    Download(#[from] reqwest::Error),
    #[error("更新包超过大小限制。")]
    TooLarge,
    #[error("便携更新包无效：{0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("便携更新包必须只包含一个 PackCraft.exe。")]
    PortableLayout,
    #[error("更新文件操作失败：{0}")]
    Io(#[from] io::Error),
    #[error("替换失败（{replace}），且无法还原（{restore}）。原程序保存在：{backup}")]
    Restore {
        replace: io::Error,
        restore: io::Error,
        backup: std::path::PathBuf,
    },
}

pub async fn download(
    update: &Update,
    progress: &Channel<Progress>,
) -> Result<Vec<u8>, PayloadError> {
    let mut response = reqwest::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(300))
        .build()?
        .get(update.download_url.clone())
        .header(reqwest::header::USER_AGENT, "PackCraft-Updater")
        .send()
        .await?
        .error_for_status()?;
    let total = response.content_length();
    if total.is_some_and(|length| length > MAX_PACKAGE) {
        return Err(PayloadError::TooLarge);
    }
    report(progress, Progress::Downloading { received: 0, total });
    let mut bytes = Vec::new();
    let mut received = 0_u64;
    let mut reported = 0_u64;
    while let Some(chunk) = response.chunk().await? {
        let length = u64::try_from(chunk.len()).map_err(|_| PayloadError::TooLarge)?;
        received = received.saturating_add(length);
        if received > MAX_PACKAGE {
            return Err(PayloadError::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
        if received.saturating_sub(reported) >= PROGRESS_STEP {
            report(progress, Progress::Downloading { received, total });
            reported = received;
        }
    }
    Ok(bytes)
}

pub fn report(channel: &Channel<Progress>, event: Progress) {
    drop(channel.send(event));
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn write_temp_zip(bytes: &[u8]) -> Result<PathBuf, PayloadError> {
    let mut file = tempfile::Builder::new()
        .prefix("packcraft-update-")
        .suffix(".zip")
        .tempfile()?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    let (_, path) = file.keep().map_err(|error| error.error)?;
    Ok(path)
}

pub fn is_permission_denied(error: &PayloadError) -> bool {
    match error {
        PayloadError::Io(error) => error.kind() == io::ErrorKind::PermissionDenied,
        PayloadError::Restore { replace, restore, .. } => {
            replace.kind() == io::ErrorKind::PermissionDenied
                || restore.kind() == io::ErrorKind::PermissionDenied
        }
        _ => false,
    }
}

pub fn replace_portable(bytes: &[u8], executable: &Path) -> Result<(), PayloadError> {
    let parent = executable
        .parent()
        .ok_or_else(|| io::Error::other("无法定位程序目录"))?;
    let work = tempfile::Builder::new()
        .prefix(".packcraft-update-")
        .tempdir_in(parent)?;
    let staged = work.path().join(PORTABLE_EXE);
    {
        let mut file = fs::File::create_new(&staged)?;
        unpack_portable(bytes, &mut file)?;
        file.sync_all()?;
    }

    // Windows can rename a running executable, but cannot unlink or overwrite it.
    let backup = work.path().join("PackCraft.previous.exe");
    fs::rename(executable, &backup)?;
    if let Err(replace) = fs::rename(&staged, executable) {
        if let Err(restore) = fs::rename(&backup, executable) {
            let _recovery_dir = work.keep();
            return Err(PayloadError::Restore {
                replace,
                restore,
                backup,
            });
        }
        return Err(replace.into());
    }
    let _recovery_dir = work.keep();
    Ok(())
}

fn unpack_portable(bytes: &[u8], file: &mut impl io::Write) -> Result<(), PayloadError> {
    let mut archive = zip::ZipArchive::new(io::Cursor::new(bytes))?;
    if archive.len() != 1 {
        return Err(PayloadError::PortableLayout);
    }
    let entry = archive.by_index(0)?;
    if !entry.is_file() || entry.is_symlink() || entry.name() != PORTABLE_EXE {
        return Err(PayloadError::PortableLayout);
    }
    if entry.size() > MAX_PACKAGE {
        return Err(PayloadError::TooLarge);
    }
    if io::copy(&mut io::Read::take(entry, MAX_PACKAGE + 1), file)? > MAX_PACKAGE {
        return Err(PayloadError::TooLarge);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};

    use super::*;

    fn package(name: &str) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"new binary").unwrap();
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn wrong_entry_leaves_current_portable_executable_intact() {
        let dir = tempfile::tempdir().unwrap();
        let executable = dir.path().join("Renamed.exe");
        fs::write(&executable, b"old binary").unwrap();

        let result = replace_portable(&package("../PackCraft.exe"), &executable);

        assert!(matches!(result, Err(PayloadError::PortableLayout)));
        assert_eq!(fs::read(&executable).unwrap(), b"old binary");
    }

    #[test]
    fn portable_update_replaces_renamed_executable_and_preserves_recovery_copy() {
        let dir = tempfile::tempdir().unwrap();
        let executable = dir.path().join("Renamed.exe");
        fs::write(&executable, b"old binary").unwrap();

        replace_portable(&package("PackCraft.exe"), &executable).unwrap();

        assert_eq!(fs::read(&executable).unwrap(), b"new binary");
        let backup = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.is_dir())
            .unwrap()
            .join("PackCraft.previous.exe");
        assert_eq!(fs::read(backup).unwrap(), b"old binary");
    }

    #[test]
    fn portable_update_can_replace_a_running_windows_executable() {
        let dir = tempfile::tempdir().unwrap();
        let executable = dir.path().join("Running.exe");
        let cmd = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
            .join("System32/cmd.exe");
        fs::copy(cmd, &executable).unwrap();
        let mut running = Command::new(&executable)
            .args(["/d", "/q"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut input = running.stdin.take().unwrap();
        let mut output = BufReader::new(running.stdout.take().unwrap());
        writeln!(input, "echo PACKCRAFT_READY").unwrap();
        let mut line = Vec::new();
        loop {
            line.clear();
            assert_ne!(output.read_until(b'\n', &mut line).unwrap(), 0);
            if line.ends_with(b"PACKCRAFT_READY\r\n") {
                break;
            }
        }

        let result = replace_portable(&package("PackCraft.exe"), &executable);

        writeln!(input, "exit 0").unwrap();
        assert!(running.wait().unwrap().success());
        result.unwrap();
        assert_eq!(fs::read(&executable).unwrap(), b"new binary");
    }

    #[test]
    fn hashes_and_stages_update_packages() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        let path = write_temp_zip(b"payload").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"payload");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn detects_permission_denied_errors() {
        let denied = PayloadError::Io(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "access denied",
        ));
        assert!(is_permission_denied(&denied));

        let missing = PayloadError::Io(io::Error::new(io::ErrorKind::NotFound, "missing"));
        assert!(!is_permission_denied(&missing));
    }
}
