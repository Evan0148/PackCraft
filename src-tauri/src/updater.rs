mod elevate;
mod payload;

use std::time::Duration;

use semver::Version;
use serde::Serialize;
use tauri::{AppHandle, State, Url, ipc::Channel, utils::config::BundleType};
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::Mutex;

use crate::state::{ActivityConflict, AppState};

#[derive(Default)]
pub struct UpdateSession(Mutex<Option<Offer>>);

pub fn run_update_helper_if_requested() -> Option<i32> {
    elevate::run_if_requested()
}

struct Offer {
    updates: Vec<Update>,
    kind: InstallKind,
}

#[derive(Clone, Copy)]
enum InstallKind {
    Nsis,
    Portable,
}

impl InstallKind {
    fn detect(bundle: Option<BundleType>) -> Option<Self> {
        match bundle {
            Some(BundleType::Nsis) => Some(Self::Nsis),
            None => Some(Self::Portable),
            Some(_) => None,
        }
    }

    fn target(self) -> String {
        let kind = match self {
            Self::Nsis => "nsis",
            Self::Portable => "portable",
        };
        format!("windows-{}-{kind}", std::env::consts::ARCH)
    }
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CheckResult {
    Disabled,
    Current,
    Available { version: String },
}

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("已有更新操作正在进行，请稍后再试。")]
    Busy,
    #[error("更新提案已失效，请重新检查更新。")]
    StaleOffer,
    #[error("未找到可用的发行版更新清单。")]
    NoFeed,
    #[error("无法读取或验证更新：{0}")]
    Updater(#[from] tauri_plugin_updater::Error),
    #[error(transparent)]
    Activity(#[from] ActivityConflict),
    #[error(transparent)]
    Payload(#[from] payload::PayloadError),
    #[error(transparent)]
    Elevation(#[from] elevate::ElevationError),
    #[error("��������δ��ɣ�{0}")]
    Worker(#[from] tauri::Error),
}

impl Serialize for UpdateError {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

#[tauri::command]
pub async fn check_update(
    app: AppHandle,
    session: State<'_, UpdateSession>,
) -> Result<CheckResult, UpdateError> {
    let mut pending = session.0.try_lock().map_err(|_| UpdateError::Busy)?;
    *pending = None;
    let config = app
        .config()
        .plugins
        .0
        .get("updater")
        .cloned()
        .map(serde_json::from_value::<tauri_plugin_updater::Config>)
        .transpose()
        .map_err(tauri_plugin_updater::Error::from)?;
    let (Some(config), Some(kind)) = (
        config,
        InstallKind::detect(tauri::utils::platform::bundle_type()),
    ) else {
        return Ok(CheckResult::Disabled);
    };
    if config.pubkey.trim().is_empty() || !cfg!(target_arch = "x86_64") {
        return Ok(CheckResult::Disabled);
    }

    let mut candidates = Vec::new();
    let mut current = false;
    let mut failure = UpdateError::NoFeed;
    for endpoint in config.endpoints {
        let updater = app
            .updater_builder()
            .target(kind.target())
            .version_comparator(|current, release| {
                release.version.pre.is_empty() && release.version > current
            })
            .endpoints(vec![endpoint])?
            .timeout(Duration::from_secs(12))
            .configure_client(|client| client.https_only(true))
            .build()?;
        match updater.check().await {
            Ok(Some(update)) if trusted_download(&update.download_url) => candidates.push(update),
            Ok(Some(_)) => failure = payload::PayloadError::DownloadUrl.into(),
            Ok(None) => current = true,
            Err(err) => failure = err.into(),
        }
    }
    let Some(best) = newest_version(candidates.iter().map(|update| update.version.as_str())) else {
        return if current {
            Ok(CheckResult::Current)
        } else {
            Err(failure)
        };
    };
    let version = best.to_string();
    let updates = candidates
        .into_iter()
        .filter(|update| update.version == version)
        .collect();
    *pending = Some(Offer { updates, kind });
    Ok(CheckResult::Available { version })
}

fn newest_version<'a>(versions: impl Iterator<Item = &'a str>) -> Option<Version> {
    versions
        .filter_map(|version| Version::parse(version).ok())
        .max()
}

fn trusted_download(url: &Url) -> bool {
    url.scheme() == "https"
        && matches!(url.host_str(), Some("github.com" | "gitee.com"))
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    session: State<'_, UpdateSession>,
    jobs: State<'_, AppState>,
    version: String,
    progress: Channel<payload::Progress>,
) -> Result<(), UpdateError> {
    let pending = session.0.try_lock().map_err(|_| UpdateError::Busy)?;
    let offer = pending
        .as_ref()
        .filter(|offer| offer.updates.iter().any(|update| update.version == version))
        .ok_or(UpdateError::StaleOffer)?;
    let mut permit = Some(jobs.begin_install()?);
    let kind = offer.kind;
    let mut last_error = None;
    for update in &offer.updates {
        match payload::download(update, &progress).await {
            Ok(bytes) => {
                payload::report(&progress, payload::Progress::Installing);
                let update = update.clone();
                tauri::async_runtime::spawn_blocking(move || -> Result<(), UpdateError> {
                    match kind {
                        InstallKind::Nsis => update.install(bytes)?,
                        InstallKind::Portable => {
                            update.verify(&bytes)?;
                            let executable =
                                std::env::current_exe().map_err(payload::PayloadError::from)?;
                            match payload::replace_portable(&bytes, &executable) {
                                Ok(()) => {}
                                Err(error) if payload::is_permission_denied(&error) => {
                                    elevate::install_elevated(&bytes, &executable)?;
                                }
                                Err(error) => return Err(error.into()),
                            }
                        }
                    }
                    Ok(())
                })
                .await??;
                // Do not admit a new write job while the restart is in the event queue.
                if let Some(permit) = permit.take() {
                    std::mem::forget(permit);
                }
                app.request_restart();
                return Ok(());
            }
            Err(err) => last_error = Some(err.into()),
        }
    }
    Err(last_error.unwrap_or(UpdateError::NoFeed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_version_selects_the_highest_mirror() {
        let selected = newest_version(["0.2.2", "0.3.0", "0.2.9"].into_iter())
            .map(|version| version.to_string());

        assert_eq!(selected.as_deref(), Some("0.3.0"));
    }

    #[test]
    fn newest_version_ignores_unparseable_values() {
        let selected = newest_version(["not-a-version", "0.2.2"].into_iter())
            .map(|version| version.to_string());

        assert_eq!(selected.as_deref(), Some("0.2.2"));
    }
}
