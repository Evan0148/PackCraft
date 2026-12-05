mod common;

use rpc_core::CancellationToken;
use rpc_core::migrators::pack_split;
use rpc_core::{SplitGroup, SplitOptions};

#[test]
fn split_separates_and_combines_groups() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("sample.zip");
    let png = b"\x89PNG\r\n\x1a\n0000000000000000";
    let bytes = common::create_zip_bytes(&[
        (
            "pack.mcmeta",
            br#"{"pack":{"pack_format":75,"description":"Test Pack"}}"#,
        ),
        (
            "assets/minecraft/textures/gui/sprites/hud/crosshair.png",
            png,
        ),
        ("assets/minecraft/optifine/sky/world0/sky1.png", png),
        (
            "assets/minecraft/font/default.json",
            br#"{"providers":[]}"#,
        ),
        (
            "assets/minecraft/items/foo.json",
            br#"{"model":{"type":"minecraft:model","model":"minecraft:item/foo"}}"#,
        ),
        (
            "assets/minecraft/models/item/foo.json",
            br#"{"parent":"minecraft:item/generated","textures":{"layer0":"minecraft:item/foo"}}"#,
        ),
        ("assets/minecraft/textures/item/foo.png", png),
        (
            "assets/minecraft/sounds.json",
            br#"{"custom.ding":{"sounds":["custom/ding"]}}"#,
        ),
        ("assets/minecraft/sounds/custom/ding.ogg", b"OggS-minecraft"),
        (
            "assets/custom/sounds.json",
            br#"{"custom.foo":{"sounds":["foo"]}}"#,
        ),
        ("assets/custom/sounds/foo.ogg", b"OggS-custom"),
    ]);
    std::fs::write(&input, bytes).unwrap();
    let input_path = input.to_string_lossy().to_string();

    let analysis = pack_split::analyze(&input_path, "1.21.11").unwrap();
    let files = |group: SplitGroup| {
        analysis
            .groups
            .iter()
            .find(|info| info.group == group)
            .map(|info| info.files)
            .unwrap_or(0)
    };
    assert!(files(SplitGroup::Crosshair) >= 1);
    assert!(files(SplitGroup::Sky) >= 1);
    assert!(files(SplitGroup::Font) >= 1);
    assert!(files(SplitGroup::Cit) >= 3);
    assert!(files(SplitGroup::Sound) >= 4);

    let output_dir = dir.path().join("out");
    let options = SplitOptions {
        input_path: input_path.clone(),
        output_dir: output_dir.to_string_lossy().to_string(),
        target: "1.21.11".to_string(),
        groups: Vec::new(),
        separate: true,
        description: None,
        icon_path: None,
    };
    let result = pack_split::run(&options, None, &CancellationToken::new()).unwrap();
    assert!(result.outputs.len() >= 4);
    for output in &result.outputs {
        assert!(std::path::Path::new(&output.path).is_file());
    }

    let crosshair = result
        .outputs
        .iter()
        .find(|output| output.group == Some(SplitGroup::Crosshair))
        .unwrap();
    let crosshair_source =
        rpc_core::io::PackSourceFactory::open(&crosshair.path).unwrap();
    assert!(crosshair_source.exists("assets/minecraft/textures/gui/sprites/hud/crosshair.png"));
    assert!(!crosshair_source.exists("assets/minecraft/textures/gui/icons.png"));

    let cit = result
        .outputs
        .iter()
        .find(|output| output.group == Some(SplitGroup::Cit))
        .unwrap();
    let cit_source = rpc_core::io::PackSourceFactory::open(&cit.path).unwrap();
    assert!(cit_source.exists("assets/minecraft/items/foo.json"));
    assert!(cit_source.exists("assets/minecraft/models/item/foo.json"));
    assert!(cit_source.exists("assets/minecraft/textures/item/foo.png"));

    let font = result
        .outputs
        .iter()
        .find(|output| output.group == Some(SplitGroup::Font))
        .unwrap();
    let font_source = rpc_core::io::PackSourceFactory::open(&font.path).unwrap();
    let font_json = font_source
        .read_text("assets/minecraft/font/default.json")
        .unwrap();
    assert!(font_json.contains("minecraft:include/space"));

    let sound = result
        .outputs
        .iter()
        .find(|output| output.group == Some(SplitGroup::Sound))
        .unwrap();
    let sound_source = rpc_core::io::PackSourceFactory::open(&sound.path).unwrap();
    assert!(sound_source.exists("assets/minecraft/sounds.json"));
    assert!(sound_source.exists("assets/minecraft/sounds/custom/ding.ogg"));
    assert!(sound_source.exists("assets/custom/sounds.json"));
    assert!(sound_source.exists("assets/custom/sounds/foo.ogg"));

    let combined_options = SplitOptions {
        separate: false,
        ..options
    };
    let combined = pack_split::run(&combined_options, None, &CancellationToken::new()).unwrap();
    assert_eq!(combined.outputs.len(), 1);
    let combined_source = rpc_core::io::PackSourceFactory::open(&combined.outputs[0].path).unwrap();
    assert!(combined_source.exists("assets/minecraft/textures/gui/sprites/hud/crosshair.png"));
    assert!(combined_source.exists("assets/minecraft/optifine/sky/world0/sky1.png"));
    assert!(combined_source.exists("assets/minecraft/items/foo.json"));
    assert!(combined_source.exists("assets/minecraft/font/default.json"));
    assert!(combined_source.exists("assets/minecraft/sounds/custom/ding.ogg"));
}


