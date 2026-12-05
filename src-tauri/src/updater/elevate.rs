use std::{
    fs,
    mem::size_of,
    path::{Path, PathBuf},
};

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::{
    ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOCLOSEPROCESS, SEE_MASK_NOASYNC,
    SHELLEXECUTEINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

use super::payload;

const APPLY_FLAG: &str = "--packcraft-apply-update";

#[derive(Debug, thiserror::Error)]
pub enum ElevationError {
    #[error("已取消管理员授权，更新未安装。")]
    Cancelled,
    #[error("无法启动管理员更新进程：{0}")]
    Launch(String),
    #[error("管理员更新进程失败（退出码 {code}）：{detail}")]
    HelperFailed { code: u32, detail: String },
    #[error(transparent)]
    Payload(#[from] payload::PayloadError),
}

struct HelperArgs {
    zip_path: PathBuf,
    target: PathBuf,
    hash: String,
    error_path: PathBuf,
}

pub fn install_elevated(bytes: &[u8], executable: &Path) -> Result<(), ElevationError> {
    let zip_path = payload::write_temp_zip(bytes)?;
    let error_path = zip_path.with_extension("zip.error");
    let _ = fs::remove_file(&error_path);
    let hash = payload::sha256_hex(bytes);
    let result = launch_elevated(&zip_path, executable, &hash, &error_path);
    let _ = fs::remove_file(&zip_path);
    let _ = fs::remove_file(&error_path);
    result
}

pub fn run_if_requested() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some(APPLY_FLAG) {
        return None;
    }
    let current = std::env::current_exe().unwrap_or_default();
    match parse_helper_args(&args, &current).and_then(apply_update) {
        Ok(()) => Some(0),
        Err(message) => {
            if let Ok(parsed) = parse_helper_args(&args, &current) {
                let _ = fs::write(&parsed.error_path, message);
            }
            Some(1)
        }
    }
}

fn parse_helper_args(args: &[String], current_exe: &Path) -> Result<HelperArgs, String> {
    if args.len() != 5 || args[0] != APPLY_FLAG {
        return Err("管理员更新参数不完整。".to_string());
    }
    let zip_path = PathBuf::from(&args[1]);
    let target = PathBuf::from(&args[2]);
    let hash = args[3].to_ascii_lowercase();
    let error_path = PathBuf::from(&args[4]);

    if hash.len() != 64 || !hash.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Err("管理员更新参数中的校验值无效。".to_string());
    }
    let zip_name = zip_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    if !zip_name.starts_with("packcraft-update-") || !zip_name.ends_with(".zip") {
        return Err("管理员更新包路径无效。".to_string());
    }
    if !zip_path.is_file() {
        return Err("管理员更新包不存在。".to_string());
    }
    if !target.is_file() {
        return Err("目标程序不存在。".to_string());
    }
    if !same_path(&target, current_exe) {
        return Err("管理员更新只能替换当前 PackCraft 程序。".to_string());
    }
    Ok(HelperArgs {
        zip_path,
        target,
        hash,
        error_path,
    })
}

fn apply_update(args: HelperArgs) -> Result<(), String> {
    let bytes = fs::read(&args.zip_path).map_err(|error| format!("读取更新包失败：{error}"))?;
    if payload::sha256_hex(&bytes) != args.hash {
        return Err("更新包校验失败，文件可能已被修改。".to_string());
    }
    payload::replace_portable(&bytes, &args.target).map_err(|error| error.to_string())
}

fn launch_elevated(
    zip_path: &Path,
    executable: &Path,
    hash: &str,
    error_path: &Path,
) -> Result<(), ElevationError> {
    let parameters = format!(
        "{APPLY_FLAG} {} {} {} {}",
        quote_arg(&zip_path.to_string_lossy()),
        quote_arg(&executable.to_string_lossy()),
        hash,
        quote_arg(&error_path.to_string_lossy()),
    );
    let file = HSTRING::from(executable.to_string_lossy().into_owned());
    let params = HSTRING::from(parameters);
    let verb = HSTRING::from("runas");
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };

    unsafe { ShellExecuteExW(&mut info) }.map_err(|error| {
        if error.code().0 as u32 == ERROR_CANCELLED.0 {
            ElevationError::Cancelled
        } else {
            ElevationError::Launch(error.to_string())
        }
    })?;

    let process = info.hProcess;
    if process.is_invalid() {
        return Err(ElevationError::Launch(
            "未获得管理员更新进程句柄。".to_string(),
        ));
    }
    let wait = unsafe { WaitForSingleObject(process, INFINITE) };
    let mut exit_code = 1_u32;
    let exit_result = unsafe { GetExitCodeProcess(process, &mut exit_code) };
    let _ = unsafe { CloseHandle(process) };
    if wait != WAIT_OBJECT_0 || exit_result.is_err() {
        return Err(ElevationError::Launch(
            "等待管理员更新进程失败。".to_string(),
        ));
    }
    if exit_code != 0 {
        let detail = fs::read_to_string(error_path)
            .ok()
            .map(|text| text.trim().to_string())
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| "未提供错误详情。".to_string());
        return Err(ElevationError::HelperFailed {
            code: exit_code,
            detail,
        });
    }
    Ok(())
}

fn same_path(left: &Path, right: &Path) -> bool {
    match (fs::canonicalize(left), fs::canonicalize(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => left
            .to_string_lossy()
            .eq_ignore_ascii_case(&right.to_string_lossy()),
    }
}

fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }
    let mut quoted = String::from("\"");
    let mut backslashes = 0_usize;
    for ch in arg.chars() {
        match ch {
            '\\' => backslashes += 1,
            '"' => {
                quoted.push_str(&"\\".repeat(backslashes * 2 + 1));
                quoted.push('"');
                backslashes = 0;
            }
            _ => {
                quoted.push_str(&"\\".repeat(backslashes));
                backslashes = 0;
                quoted.push(ch);
            }
        }
    }
    quoted.push_str(&"\\".repeat(backslashes * 2));
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args_for(zip: &Path, target: &Path, error: &Path) -> Vec<String> {
        vec![
            APPLY_FLAG.to_string(),
            zip.to_string_lossy().into_owned(),
            target.to_string_lossy().into_owned(),
            "a".repeat(64),
            error.to_string_lossy().into_owned(),
        ]
    }

    #[test]
    fn quotes_windows_arguments() {
        assert_eq!(quote_arg("simple"), "simple");
        assert_eq!(quote_arg("with space"), "\"with space\"");
        assert_eq!(quote_arg("a\"b"), "\"a\\\"b\"");
        assert_eq!(
            quote_arg("C:\\Program Files\\PackCraft\\"),
            "\"C:\\Program Files\\PackCraft\\\\\""
        );
        assert_eq!(quote_arg(""), "\"\"");
    }

    #[test]
    fn parses_helper_args_only_for_the_running_executable() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("packcraft-update-test.zip");
        fs::write(&zip, b"zip").unwrap();
        let target = dir.path().join("PackCraft.exe");
        fs::write(&target, b"exe").unwrap();
        let error = dir.path().join("packcraft-update-test.zip.error");
        let args = args_for(&zip, &target, &error);

        let parsed = parse_helper_args(&args, &target).unwrap();
        assert_eq!(parsed.zip_path, zip);
        assert_eq!(parsed.target, target);

        assert!(parse_helper_args(&args, &dir.path().join("other.exe")).is_err());
    }

    #[test]
    fn rejects_invalid_helper_arguments() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("packcraft-update-test.zip");
        fs::write(&zip, b"zip").unwrap();
        let target = dir.path().join("PackCraft.exe");
        fs::write(&target, b"exe").unwrap();
        let error = dir.path().join("packcraft-update-test.zip.error");

        let mut args = args_for(&zip, &target, &error);
        args[3] = "not-a-hash".to_string();
        assert!(parse_helper_args(&args, &target).is_err());

        let mut args = args_for(&zip, &target, &error);
        args[1] = dir.path().join("other.zip").to_string_lossy().into_owned();
        assert!(parse_helper_args(&args, &target).is_err());
    }
}
