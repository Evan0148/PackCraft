use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use tauri::{AppHandle, Emitter, State};

use rpc_core::io::{PackSourceFactory, PackWorkspace};
use rpc_core::migrators::{client_audio, crosshair, custom_item, overlay_builder, pack_split, sky};
use rpc_core::{
    CancellationToken, ClientAudioDeployResult, ConversionEngine, ConversionProgress,
    ConversionResult, ConvertOptions, CrosshairGeneratorSpec, OverlayPackOptions, RpcError,
    SplitAnalysis, SplitOptions, SplitResult, TargetProfiles, VerificationReport,
};

use crate::dto::*;
use crate::state::AppState;

fn data_url(png: Vec<u8>) -> String {
    format!("data:image/png;base64,{}", BASE64.encode(png))
}

fn image_data_url(image: &rpc_core::imaging::RgbaImage) -> String {
    data_url(image.to_png_bytes(false))
}

fn job_error(err: RpcError) -> JobError {
    match err {
        RpcError::Cancelled => JobError {
            kind: JobErrorKind::Cancelled,
            message: "任务已取消，未留下半成品输出。".to_string(),
        },
        RpcError::InvalidPack(_) | RpcError::FileNotFound(_) | RpcError::UnsupportedTarget(_) => {
            JobError {
                kind: JobErrorKind::Invalid,
                message: err.to_string(),
            }
        }
        other => JobError {
            kind: JobErrorKind::Failed,
            message: other.to_string(),
        },
    }
}

fn failed(err: impl std::fmt::Display) -> JobError {
    JobError {
        kind: JobErrorKind::Failed,
        message: err.to_string(),
    }
}

fn canvas_response(image: rpc_core::imaging::RgbaImage) -> CanvasResponse {
    let preview = image_data_url(&image);
    CanvasResponse {
        pixels: image.pixels,
        preview,
    }
}

fn settings_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("ResourcePack-Conversion").join("settings.json")
}

// ---------------------------------------------------------------------------
// Catalog & version data
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn list_targets() -> Vec<TargetInfo> {
    TargetProfiles::all()
        .iter()
        .map(|p| TargetInfo {
            version: p.aliases.last().cloned().unwrap_or_else(|| p.id.clone()),
            pack_format: p.pack_format,
            versions: p.aliases.clone(),
            use_item_definitions: p.use_item_definitions,
            new_shader_system: p.new_shader_system,
        })
        .collect()
}

#[tauri::command]
pub fn list_crosshair_presets() -> Vec<PresetInfo> {
    crosshair::builtin_presets()
        .iter()
        .filter_map(|preset| {
            crosshair::load_builtin_image(preset).ok().map(|image| PresetInfo {
                id: preset.id.clone(),
                name: preset.name.clone(),
                preview: image_data_url(&image),
            })
        })
        .collect()
}

#[tauri::command]
pub fn search_items(target: String, query: String, limit: usize) -> Result<Vec<custom_item::CatalogItem>, JobError> {
    let profile = TargetProfiles::get(&target).map_err(job_error)?;
    Ok(custom_item::search_items(profile, &query, limit.clamp(1, 200)))
}

#[tauri::command]
pub fn get_preview_item_texture(
    target: String,
    item_id: String,
    model: Option<String>,
) -> Result<Option<PreviewItemTextureDto>, JobError> {
    let profile = TargetProfiles::get(&target).map_err(job_error)?;
    Ok(
        custom_item::resolve_preview_texture(profile, &item_id, model.as_deref().unwrap_or(""))
            .map(|resolved| PreviewItemTextureDto {
                texture: data_url(resolved.texture_png),
                side_texture: resolved.side_png.map(data_url),
                is_block: resolved.is_block,
                is_handheld: resolved.is_handheld,
            }),
    )
}

// ---------------------------------------------------------------------------
// Analyze / convert / verify / overlay
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn analyze(input_path: String) -> Result<AnalyzeResponse, JobError> {
    tauri::async_runtime::spawn_blocking(move || {
        let token = CancellationToken::new();
        let analysis = ConversionEngine::analyze(&input_path, &token).map_err(job_error)?;
        let source = PackSourceFactory::open(&input_path).map_err(job_error)?;

        let pack_icon = if source.exists("pack.png") {
            source
                .read_entry("pack.png")
                .ok()
                .and_then(|bytes| rpc_core::imaging::RgbaImage::try_decode(&bytes))
                .map(|(image, _, _)| image_data_url(&image))
        } else {
            None
        };

        let mut sky_preview = None;
        let mut sky_caption = None;
        if analysis.custom_sky_layer_count > 0 {
            let workspace = PackWorkspace::new(Some(source.as_ref()), None, None, None, None, false);
            if let Some(preview) = sky::build_preview(&workspace) {
                sky_preview = Some(image_data_url(&preview.image));
                sky_caption = Some(format!("天空盒全景预览 · {}", preview.selected_layer_name));
            }
        }

        Ok(AnalyzeResponse {
            analysis,
            pack_icon,
            sky_preview,
            sky_caption,
        })
    })
    .await
    .map_err(failed)?
}

#[tauri::command]
pub async fn convert(
    options: ConvertOptions,
    job_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ConversionResult, JobError> {
    let token = state.register(&job_id).map_err(failed)?;
    let jid = job_id.clone();
    let app_handle = app.clone();

    let joined = tauri::async_runtime::spawn_blocking(move || {
        let mut progress = |p: ConversionProgress| {
            let _ = app_handle.emit(
                "job-progress",
                JobProgress {
                    job_id: jid.clone(),
                    stage: p.stage,
                    message: p.message,
                    percent: p.percent,
                },
            );
        };
        ConversionEngine::convert(&options, Some(&mut progress), &token)
    })
    .await;

    state.finish(&job_id);

    match joined {
        Ok(Ok(result)) => Ok(result),
        Ok(Err(err)) => Err(job_error(err)),
        Err(err) => Err(failed(err)),
    }
}

#[tauri::command]
pub async fn split_analyze(input_path: String, target: String) -> Result<SplitAnalysis, JobError> {
    tauri::async_runtime::spawn_blocking(move || {
        pack_split::analyze(&input_path, &target).map_err(job_error)
    })
    .await
    .map_err(failed)?
}

#[tauri::command]
pub async fn split_block_previews(
    input_path: String,
    paths: Vec<String>,
) -> Result<std::collections::HashMap<String, String>, JobError> {
    tauri::async_runtime::spawn_blocking(move || {
        let raw = pack_split::build_block_previews(&input_path, &paths).map_err(job_error)?;
        Ok(raw
            .into_iter()
            .map(|(path, png)| (path, data_url(png)))
            .collect())
    })
    .await
    .map_err(failed)?
}

#[tauri::command]
pub async fn split_run(
    options: SplitOptions,
    job_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SplitResult, JobError> {
    let token = state.register(&job_id).map_err(failed)?;
    let jid = job_id.clone();
    let app_handle = app.clone();

    let joined = tauri::async_runtime::spawn_blocking(move || {
        let mut progress = |p: ConversionProgress| {
            let _ = app_handle.emit(
                "job-progress",
                JobProgress {
                    job_id: jid.clone(),
                    stage: p.stage,
                    message: p.message,
                    percent: p.percent,
                },
            );
        };
        pack_split::run(&options, Some(&mut progress), &token)
    })
    .await;

    state.finish(&job_id);

    match joined {
        Ok(Ok(result)) => Ok(result),
        Ok(Err(err)) => Err(job_error(err)),
        Err(err) => Err(failed(err)),
    }
}

#[tauri::command]
pub async fn build_overlay(
    options: OverlayPackOptions,
    job_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ConversionResult, JobError> {
    let token = state.register(&job_id).map_err(failed)?;
    let jid = job_id.clone();
    let app_handle = app.clone();

    let joined = tauri::async_runtime::spawn_blocking(move || {
        let mut progress = |p: ConversionProgress| {
            let _ = app_handle.emit(
                "job-progress",
                JobProgress {
                    job_id: jid.clone(),
                    stage: p.stage,
                    message: p.message,
                    percent: p.percent,
                },
            );
        };
        overlay_builder::build(&options, Some(&mut progress), &token)
    })
    .await;

    state.finish(&job_id);

    match joined {
        Ok(Ok(result)) => Ok(result),
        Ok(Err(err)) => Err(job_error(err)),
        Err(err) => Err(failed(err)),
    }
}

#[tauri::command]
pub async fn verify(
    input_path: String,
    target: String,
    keep_optifine_cit: bool,
) -> Result<VerificationReport, JobError> {
    tauri::async_runtime::spawn_blocking(move || {
        let token = CancellationToken::new();
        ConversionEngine::verify(&input_path, &target, keep_optifine_cit, &token).map_err(job_error)
    })
    .await
    .map_err(failed)?
}

#[tauri::command]
pub fn cancel_job(job_id: String, state: State<'_, AppState>) -> bool {
    state.cancel(&job_id)
}

#[tauri::command]
pub fn cancel_all_jobs(state: State<'_, AppState>) -> usize {
    state.cancel_all()
}

#[tauri::command]
pub fn active_jobs(state: State<'_, AppState>) -> usize {
    state.active_count()
}

// ---------------------------------------------------------------------------
// Crosshair studio helpers
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn crosshair_load_builtin(preset_id: String) -> Result<CanvasResponse, JobError> {
    let preset = crosshair::builtin_presets()
        .iter()
        .find(|p| p.id == preset_id)
        .ok_or_else(|| JobError {
            kind: JobErrorKind::Invalid,
            message: format!("未找到准星预设 {preset_id}"),
        })?;
    let image = crosshair::load_builtin_image(preset).map_err(job_error)?;
    Ok(canvas_response(image.resize_nearest(15, 15)))
}

#[tauri::command]
pub fn crosshair_generate(spec: CrosshairGeneratorSpec) -> CanvasResponse {
    canvas_response(crosshair::generate(&spec))
}

#[tauri::command]
pub fn crosshair_from_canvas(pixels: Vec<u8>, size: usize) -> Result<CanvasResponse, JobError> {
    let image = crosshair::from_canvas_pixels(&pixels, size).map_err(job_error)?;
    Ok(canvas_response(image))
}

#[tauri::command]
pub fn crosshair_import(path: String) -> Result<CanvasResponse, JobError> {
    let image = crosshair::import_from_file_or_pack(&path).map_err(job_error)?;
    Ok(canvas_response(image.resize_nearest(15, 15)))
}

#[tauri::command]
pub fn prepare_icon(path: String) -> Result<String, JobError> {
    let bytes = fs::read(&path).map_err(|err| JobError {
        kind: JobErrorKind::Invalid,
        message: format!("读取图片失败: {err}"),
    })?;
    let png = overlay_builder::prepare_icon_png(&bytes).map_err(job_error)?;
    Ok(data_url(png))
}

// ---------------------------------------------------------------------------
// Client deploy
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn discover_clients(hint: Option<String>) -> Vec<ClientCandidateDto> {
    let hint_ref = hint.as_deref();
    client_audio::discover_client_candidates(&[hint_ref])
        .into_iter()
        .map(|candidate| ClientCandidateDto {
            path: candidate.path,
            version: candidate.version,
        })
        .collect()
}

#[tauri::command]
pub fn deploy_client(
    client_dir: Option<String>,
    pack: Option<String>,
    target: Option<String>,
) -> ClientAudioDeployResult {
    client_audio::deploy_to_client(
        client_dir.as_deref(),
        None,
        pack.as_deref(),
        target.as_deref(),
    )
}

// ---------------------------------------------------------------------------
// Settings & filesystem
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn load_settings() -> Settings {
    let path = settings_path();
    fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str::<Settings>(&text).ok())
        .unwrap_or_default()
}

#[tauri::command]
pub fn save_settings(settings: Settings) -> Result<(), JobError> {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(failed)?;
    }
    let text = serde_json::to_string_pretty(&settings).map_err(failed)?;
    fs::write(&path, text).map_err(failed)
}

#[tauri::command]
pub fn path_sizes(paths: Vec<String>) -> Vec<u64> {
    paths
        .iter()
        .map(|path| fs::metadata(path).map(|meta| meta.len()).unwrap_or(0))
        .collect()
}

#[tauri::command]
pub fn get_app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        settings_path: settings_path().to_string_lossy().into_owned(),
    }
}

#[tauri::command]
pub async fn pick_file(filters: Vec<String>) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new();
        if !filters.is_empty() {
            let refs: Vec<&str> = filters.iter().map(String::as_str).collect();
            dialog = dialog.add_filter("支持的资源包", &refs);
        }
        dialog.pick_file().map(|p| p.to_string_lossy().into_owned())
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
pub async fn pick_files(filters: Vec<String>) -> Vec<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new();
        if !filters.is_empty() {
            let refs: Vec<&str> = filters.iter().map(String::as_str).collect();
            dialog = dialog.add_filter("支持的资源包", &refs);
        }
        dialog
            .pick_files()
            .unwrap_or_default()
            .into_iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect()
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
pub async fn pick_directory(title: Option<String>) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new();
        if let Some(title) = title {
            dialog = dialog.set_title(title);
        }
        dialog.pick_folder().map(|p| p.to_string_lossy().into_owned())
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
pub async fn pick_save_path(default_name: String, extension: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new().set_file_name(&default_name);
        if !extension.is_empty() {
            let refs: Vec<&str> = vec![extension.as_str()];
            dialog = dialog.add_filter("输出文件", &refs);
        }
        dialog.save_file().map(|p| p.to_string_lossy().into_owned())
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
pub async fn save_text_file(content: String, default_name: String) -> Result<Option<String>, JobError> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new().set_file_name(&default_name);
        let refs: Vec<&str> = vec!["json"];
        dialog = dialog.add_filter("JSON", &refs);
        let Some(path) = dialog.save_file() else {
            return Ok(None);
        };
        fs::write(&path, content).map_err(failed)?;
        Ok(Some(path.to_string_lossy().into_owned()))
    })
    .await
    .map_err(failed)?
}

#[tauri::command]
pub async fn save_binary_file(path: String, data_base64: String) -> Result<(), JobError> {
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = BASE64.decode(data_base64).map_err(failed)?;
        if let Some(parent) = Path::new(&path).parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(failed)?;
        }
        fs::write(&path, bytes).map_err(failed)?;
        Ok(())
    })
    .await
    .map_err(failed)?
}

#[tauri::command]
pub fn reveal_path(path: String) {
    let target = Path::new(&path);
    #[cfg(target_os = "windows")]
    {
        if target.is_file() {
            let arg = format!("/select,{}", target.display());
            let _ = Command::new("explorer").arg(arg).spawn();
        } else if target.exists() {
            let _ = Command::new("explorer").arg(&path).spawn();
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg("-R").arg(&path).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let dir = if target.is_dir() {
            target.to_path_buf()
        } else {
            target.parent().map(Path::to_path_buf).unwrap_or_default()
        };
        let _ = Command::new("xdg-open").arg(dir).spawn();
    }
}

#[tauri::command]
pub fn open_path(path: String) {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("cmd").args(["/C", "start", "", &path]).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(&path).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(&path).spawn();
    }
}
