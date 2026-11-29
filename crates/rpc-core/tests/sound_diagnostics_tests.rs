mod common;

use std::sync::OnceLock;
use tempfile::TempDir;

use rpc_core::{CancellationToken, ConversionEngine, ConversionResult, ConvertOptions};

struct SoundFixture {
    _dir: TempDir,
    result: ConversionResult,
    entries: Vec<String>,
}

fn fixture() -> &'static SoundFixture {
    static FX: OnceLock<SoundFixture> = OnceLock::new();
    FX.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        let src_zip = common::write_temp_zip(
            dir.path(),
            "sound-src.zip",
            &[
                ("pack.mcmeta", br#"{"pack":{"description":"sound","pack_format":15}}"#),
                ("assets/minecraft/sounds/dig/stone1.ogg", &[1]),
                ("assets/minecraft/sounds/114514/click.ogg", &[2]),
                ("assets/minecraft/sounds/custom/music.wav", &[3]),
                ("assets/minecraft/sounds/lang/en_us.json", br#"{"subtitle.x":"y"}"#),
                (
                    "assets/minecraft/sounds.json",
                    br#"{"sounds":{"custom.ok":{"sounds":[{"name":"custom/ok"}]},"custom.missing":{"sounds":[{"name":"custom/missing"}]}}}"#,
                ),
                ("assets/minecraft/sounds/custom/ok.ogg", &[4]),
            ],
        );
        let out_path = dir.path().join("sound-diag.zip");
        let opts = ConvertOptions {
            input_path: src_zip.to_string_lossy().into_owned(),
            output_path: Some(out_path.to_string_lossy().into_owned()),
            target: "1.21.10".to_string(),
            prefix: Some("snd".to_string()),
            ..Default::default()
        };
        let result = ConversionEngine::convert(&opts, None, &CancellationToken::new()).unwrap();
        let entries = common::entries(&out_path);
        SoundFixture {
            _dir: dir,
            result,
            entries,
        }
    })
}

#[test]
fn vanilla_path_replacement_does_not_warn() {
    let fx = fixture();
    assert!(!fx.result.report.warnings.iter().any(|w| w.contains("dig/stone1.ogg")));
}

#[test]
fn unreferenced_custom_sound_reported_and_warned() {
    let fx = fixture();
    assert!(
        fx.result
            .report
            .warnings
            .iter()
            .any(|w| w.contains("114514/click.ogg") && w.contains("永远不会被播放"))
    );
    assert!(
        fx.result
            .report
            .dropped_features
            .iter()
            .any(|d| d.feature == "unreferenced custom sounds")
    );
}

#[test]
fn non_ogg_audio_warns() {
    let fx = fixture();
    assert!(
        fx.result
            .report
            .warnings
            .iter()
            .any(|w| w.contains("music.wav") && w.contains("仅支持 .ogg"))
    );
}

#[test]
fn sounds_lang_dead_resource_warns_and_keeps() {
    let fx = fixture();
    assert!(
        fx.result
            .report
            .warnings
            .iter()
            .any(|w| w.contains("sounds/lang/en_us.json"))
    );
    assert!(
        fx.entries
            .iter()
            .any(|p| p == "assets/minecraft/sounds/lang/en_us.json")
    );
}

#[test]
fn sounds_json_missing_warns_existing_does_not() {
    let fx = fixture();
    assert!(
        fx.result
            .report
            .warnings
            .iter()
            .any(|w| w.contains("custom/missing.ogg") && w.contains("包内不存在"))
    );
    assert!(
        !fx.result
            .report
            .warnings
            .iter()
            .any(|w| w.contains("custom/ok.ogg") && w.contains("不存在"))
    );
    assert!(
        !fx.result
            .report
            .warnings
            .iter()
            .any(|w| w.contains("custom/ok.ogg") && w.contains("永远不会被播放"))
    );
}

#[test]
fn sound_diagnostics_do_not_fail_verification() {
    let fx = fixture();
    assert!(fx.result.verification.passed);
}
