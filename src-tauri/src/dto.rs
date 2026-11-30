use serde::{Deserialize, Serialize};

use rpc_core::{ConversionStage, PackAnalysis};

/// One supported target version, shaped for the version picker.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetInfo {
    pub version: String,
    pub pack_format: i32,
    pub versions: Vec<String>,
    pub use_item_definitions: bool,
    pub new_shader_system: bool,
}

/// Progress notification emitted as `job-progress`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobProgress {
    pub job_id: String,
    pub stage: ConversionStage,
    pub message: String,
    pub percent: Option<f64>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum JobErrorKind {
    Cancelled,
    Invalid,
    Failed,
}

/// Structured job failure so the UI can distinguish cancellation from real errors.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobError {
    pub kind: JobErrorKind,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyzeResponse {
    pub analysis: PackAnalysis,
    pub pack_icon: Option<String>,
    pub sky_preview: Option<String>,
    pub sky_caption: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasResponse {
    pub pixels: Vec<u8>,
    pub preview: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetInfo {
    pub id: String,
    pub name: String,
    pub preview: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewItemTextureDto {
    pub texture: String,
    pub side_texture: Option<String>,
    pub is_block: bool,
    pub is_handheld: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub settings_path: String,
}

/// Persisted user preferences (same schema as the C# build, camelCase).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    #[serde(alias = "DefaultOutputDirectory")]
    pub default_output_directory: String,
    #[serde(alias = "Target")]
    pub target: String,
    #[serde(alias = "KeepOptifineCit")]
    pub keep_optifine_cit: bool,
    #[serde(alias = "LogLevel")]
    pub log_level: String,
    #[serde(alias = "Theme")]
    pub theme: String,
    #[serde(alias = "LastPrefix")]
    pub last_prefix: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            default_output_directory: String::new(),
            target: rpc_core::target_profile::DEFAULT_TARGET_ID.to_string(),
            keep_optifine_cit: false,
            log_level: "Info".to_string(),
            theme: "Dark".to_string(),
            last_prefix: String::new(),
        }
    }
}
