mod payload;

use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, State, Url, ipc::Channel, utils::config::BundleType};
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::Mutex;

use crate::state::{ActivityConflict, AppState};

#[derive(Default)]
pub struct UpdateSession(Mutex<Option<Offer>>);

struct Offer {
    update: Update,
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
    #[error("更新任务未完成：{0}")]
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
            Ok(Some(update)) if trusted_download(&update.download_url) => {
                let version = update.version.clone();
                *pending = Some(Offer { update, kind });
                return Ok(CheckResult::Available { version });
            }
            Ok(Some(_)) => failure = payload::PayloadError::DownloadUrl.into(),
            Ok(None) => return Ok(CheckResult::Current),
            Err(err) => failure = err.into(),
        }
    }
    Err(failure)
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
        .filter(|offer| offer.update.version == version)
        .ok_or(UpdateError::StaleOffer)?;
    let permit = jobs.begin_install()?;
    let bytes = payload::download(&offer.update, &progress).await?;
    let update = offer.update.clone();
    let kind = offer.kind;
    tauri::async_runtime::spawn_blocking(move || -> Result<(), UpdateError> {
        payload::report(&progress, payload::Progress::Installing);
        match kind {
            InstallKind::Nsis => update.install(bytes)?,
            InstallKind::Portable => {
                update.verify(&bytes)?;
                let executable = std::env::current_exe().map_err(payload::PayloadError::from)?;
                payload::replace_portable(&bytes, &executable)?;
            }
        }
        Ok(())
    })
    .await??;
    // Do not admit a new write job while the restart is in the event queue.
    std::mem::forget(permit);
    app.request_restart();
    Ok(())
}
