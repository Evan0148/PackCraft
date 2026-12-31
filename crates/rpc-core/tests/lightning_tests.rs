use rpc_core::io::PackSourceFactory;
use rpc_core::migrators::overlay_builder;
use rpc_core::{CancellationToken, LightningCustomOptions, LightningScheme, OverlayPackOptions};

fn build_for(target: &str, opts: LightningCustomOptions) -> (tempfile::TempDir, rpc_core::ConversionResult) {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join(format!("lightning-{target}.zip"));
    let options = OverlayPackOptions {
        output_path: out.to_string_lossy().to_string(),
        target: target.to_string(),
        description: Some("星空闪电测试覆盖包".to_string()),
        lightning: Some(opts),
        ..Default::default()
    };
    let result = overlay_builder::build(&options, None, &CancellationToken::new()).unwrap();
    (dir, result)
}

#[test]
fn lightning_overlay_generates_valid_shaders_across_versions() {
    // pre-1.17: saves config and warns without writing unsupported core shaders
    let (_d_old, res_old) = build_for("1.16.5", LightningCustomOptions::default());
    assert!(res_old.verification.passed);
    let src_old = PackSourceFactory::open(&res_old.output_path).unwrap();
    assert!(src_old.exists("rpc/lightning.json"));
    assert!(!src_old.exists("assets/minecraft/shaders/core/rendertype_lightning.fsh"));
    assert!(res_old.report.warnings.iter().any(|w| w.contains("1.17")));

    // 1.20.1: legacy uniforms + program JSON
    let (_d20, res20) = build_for(
        "1.20.1",
        LightningCustomOptions {
            scheme: LightningScheme::Aurora,
            base_color_hex: "#4477FF".to_string(),
            star_color_hex: "#E6F8FF".to_string(),
            brighten_day_stars: true,
            ..Default::default()
        },
    );
    assert!(res20.verification.passed);
    let src20 = PackSourceFactory::open(&res20.output_path).unwrap();
    assert!(src20.exists("assets/minecraft/shaders/core/rendertype_lightning.json"));
    let fsh20 = src20
        .read_text("assets/minecraft/shaders/core/rendertype_lightning.fsh")
        .unwrap();
    assert!(fsh20.contains("#version 150"));
    assert!(fsh20.contains("#moj_import <fog.glsl>"));
    assert!(fsh20.contains("uniform float GameTime;"));
    assert!(fsh20.contains("const int RPC_SCHEME = 1;"));
    assert!(fsh20.contains("const int RPC_BRIGHTEN_DAY = 1;"));

    // 1.21.4: minecraft: prefix + program JSON
    let (_d214, res214) = build_for("1.21.4", LightningCustomOptions::default());
    assert!(res214.verification.passed);
    let src214 = PackSourceFactory::open(&res214.output_path).unwrap();
    assert!(src214.exists("assets/minecraft/shaders/core/rendertype_lightning.json"));
    let fsh214 = src214
        .read_text("assets/minecraft/shaders/core/rendertype_lightning.fsh")
        .unwrap();
    assert!(fsh214.contains("#moj_import <minecraft:fog.glsl>"));

    // 1.21.5: no program JSON, still legacy uniforms
    let (_d215, res215) = build_for("1.21.5", LightningCustomOptions::default());
    assert!(res215.verification.passed);
    let src215 = PackSourceFactory::open(&res215.output_path).unwrap();
    assert!(!src215.exists("assets/minecraft/shaders/core/rendertype_lightning.json"));
    let fsh215 = src215
        .read_text("assets/minecraft/shaders/core/rendertype_lightning.fsh")
        .unwrap();
    assert!(fsh215.contains("uniform float FogStart;"));

    // 1.21.8: UBO Fog/Globals/DynamicTransforms with #version 150
    let (_d218, res218) = build_for("1.21.8", LightningCustomOptions::default());
    assert!(res218.verification.passed);
    let src218 = PackSourceFactory::open(&res218.output_path).unwrap();
    let fsh218 = src218
        .read_text("assets/minecraft/shaders/core/rendertype_lightning.fsh")
        .unwrap();
    assert!(fsh218.contains("#version 150"));
    assert!(fsh218.contains("#moj_import <minecraft:globals.glsl>"));
    assert!(fsh218.contains("total_fog_value("));
    assert!(!fsh218.contains("uniform float GameTime;"));

    // 1.21.11: UBO + #version 330
    let (_d2111, res2111) = build_for("1.21.11", LightningCustomOptions::default());
    assert!(res2111.verification.passed);
    let src2111 = PackSourceFactory::open(&res2111.output_path).unwrap();
    let fsh2111 = src2111
        .read_text("assets/minecraft/shaders/core/rendertype_lightning.fsh")
        .unwrap();
    assert!(fsh2111.contains("#version 330"));
    assert!(fsh2111.contains("#moj_import <minecraft:dynamictransforms.glsl>"));
    assert!(fsh2111.contains("rpc_render_lightning"));

    // 26.3: separate shader objects + #include + OIT
    let (_d263, res263) = build_for(
        "26.3",
        LightningCustomOptions {
            scheme: LightningScheme::Void,
            translucent: false,
            parallax_enabled: false,
            layers: 4,
            ..Default::default()
        },
    );
    assert!(res263.verification.passed);
    let src263 = PackSourceFactory::open(&res263.output_path).unwrap();
    assert!(!src263.exists("assets/minecraft/shaders/core/rendertype_lightning.json"));
    let vsh263 = src263
        .read_text("assets/minecraft/shaders/core/rendertype_lightning.vsh")
        .unwrap();
    let fsh263 = src263
        .read_text("assets/minecraft/shaders/core/rendertype_lightning.fsh")
        .unwrap();
    assert!(vsh263.contains("#extension GL_ARB_separate_shader_objects : require"));
    assert!(vsh263.contains("layout(location = 4) out vec3 viewPos;"));
    assert!(fsh263.contains("#include <minecraft:oit.glsl>"));
    assert!(fsh263.contains("executeAlphaOnlyPhase"));
    assert!(fsh263.contains("const int RPC_TRANSLUCENT = 0;"));
    assert!(fsh263.contains("const int RPC_PARALLAX_ENABLED = 0;"));
    assert!(fsh263.contains("const int RPC_LAYERS = 4;"));
}

#[test]
fn lightning_overlay_clamps_and_falls_back_on_invalid_hex() {
    let (_d, res) = build_for(
        "1.21.11",
        LightningCustomOptions {
            base_color_hex: "not-a-color".to_string(),
            star_color_hex: "###".to_string(),
            brightness: 99.0,
            star_sparsity: 1.0,
            layers: 99,
            ..Default::default()
        },
    );
    assert!(res.verification.passed);
    assert!(res.report.warnings.iter().any(|w| w.contains("底色格式无效")));
    assert!(res.report.warnings.iter().any(|w| w.contains("星点颜色格式无效")));
    let src = PackSourceFactory::open(&res.output_path).unwrap();
    let fsh = src
        .read_text("assets/minecraft/shaders/core/rendertype_lightning.fsh")
        .unwrap();
    assert!(fsh.contains("const float RPC_BRIGHTNESS = 2.5000;"));
    assert!(fsh.contains("const float RPC_STAR_SPARSITY = 40.00;"));
    assert!(fsh.contains("const int RPC_LAYERS = 4;"));
}

#[test]
fn lightning_overlay_supports_all_eight_schemes() {
    let cases = [
        (LightningScheme::Starfield, 0),
        (LightningScheme::Aurora, 1),
        (LightningScheme::Void, 2),
        (LightningScheme::PureBeam, 3),
        (LightningScheme::GalaxyVortex, 4),
        (LightningScheme::CrystalPrism, 5),
        (LightningScheme::PixelStorm, 6),
        (LightningScheme::PlasmaArc, 7),
    ];
    for (scheme, id) in cases {
        let (_d, res) = build_for(
            "1.21.11",
            LightningCustomOptions {
                scheme,
                ..Default::default()
            },
        );
        assert!(res.verification.passed);
        let src = PackSourceFactory::open(&res.output_path).unwrap();
        let fsh = src
            .read_text("assets/minecraft/shaders/core/rendertype_lightning.fsh")
            .unwrap();
        assert!(fsh.contains(&format!("const int RPC_SCHEME = {id};")));
    }
}
