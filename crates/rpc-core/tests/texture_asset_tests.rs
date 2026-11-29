mod common;

use tempfile::tempdir;

use rpc_core::imaging::RgbaImage;
use rpc_core::imaging::{jpeg_decoder, png_codec};
use rpc_core::{CancellationToken, ConversionEngine, ConvertOptions};

fn make_minimal_baseline_jpeg(width: usize, height: usize) -> Vec<u8> {
    let mut huff_dc_bits = [0u8; 16];
    huff_dc_bits[0] = 1;
    let huff_dc_vals = [0u8];

    let mut huff_ac_bits = [0u8; 16];
    huff_ac_bits[0] = 1;
    let huff_ac_vals = [0x00u8];

    let mut ms = Vec::new();
    ms.extend_from_slice(&[0xFF, 0xD8]); // SOI

    // DQT (id=0, all 16)
    ms.extend_from_slice(&[0xFF, 0xDB, 0x00, 67, 0x00]);
    ms.extend_from_slice(&[16u8; 64]);

    // SOF0 (8-bit, 1 comp H=1, V=1, qt=0)
    ms.extend_from_slice(&[
        0xFF,
        0xC0,
        0x00,
        11,
        8,
        (height >> 8) as u8,
        (height & 0xFF) as u8,
        (width >> 8) as u8,
        (width & 0xFF) as u8,
        1,
        1,
        0x11,
        0,
    ]);

    // DHT DC id=0
    ms.extend_from_slice(&[0xFF, 0xC4, 0x00, 20, 0x00]);
    ms.extend_from_slice(&huff_dc_bits);
    ms.extend_from_slice(&huff_dc_vals);

    // DHT AC id=0
    ms.extend_from_slice(&[0xFF, 0xC4, 0x00, 20, 0x10]);
    ms.extend_from_slice(&huff_ac_bits);
    ms.extend_from_slice(&huff_ac_vals);

    // SOS
    ms.extend_from_slice(&[0xFF, 0xDA, 0x00, 8, 1, 1, 0x00, 0x00, 63, 0x00]);
    ms.push(0x00);
    ms.extend_from_slice(&[0xFF, 0xD9]);
    ms
}

#[test]
fn png_codec_round_trip_deterministic_and_lossless() {
    let mut img = RgbaImage::new(17, 13).unwrap();
    for y in 0..img.height {
        for x in 0..img.width {
            img.set_pixel(
                x,
                y,
                (x * 13) as u8,
                (y * 19) as u8,
                ((x + y) * 7) as u8,
                if (x + y) % 2 == 0 { 255 } else { 128 },
            );
        }
    }

    let encoded1 = img.to_png_bytes(false);
    let encoded2 = img.to_png_bytes(false);
    assert_eq!(encoded1, encoded2);
    assert!(RgbaImage::has_png_signature(&encoded1));
    let decoded = png_codec::try_decode(&encoded1).unwrap();
    assert_eq!(img.width, decoded.width);
    assert_eq!(img.height, decoded.height);
    assert_eq!(img.pixels, decoded.pixels);
}

#[test]
fn jpeg_baseline_decoder_decodes_and_engine_reencodes_to_png() {
    let fake_png_jpeg = make_minimal_baseline_jpeg(8, 8);
    assert!(RgbaImage::has_jpeg_signature(&fake_png_jpeg));
    let decoded = jpeg_decoder::try_decode(&fake_png_jpeg).unwrap();
    assert_eq!((decoded.width, decoded.height), (8, 8));
    assert_eq!(decoded.get_pixel(0, 0), (128, 128, 128, 255));

    let dir = tempdir().unwrap();
    let src_path = common::write_temp_zip(
        dir.path(),
        "jpg-src.zip",
        &[
            ("pack.mcmeta", br#"{"pack":{"description":"jpgfix","pack_format":15}}"#),
            ("pack.png", &fake_png_jpeg),
            ("assets/minecraft/optifine/sky/world0/cloud1.png", &fake_png_jpeg),
        ],
    );
    let out_path = dir.path().join("jpg-fixed-12111.zip");
    let res = ConversionEngine::convert(
        &ConvertOptions {
            input_path: src_path.to_string_lossy().into_owned(),
            output_path: Some(out_path.to_string_lossy().into_owned()),
            target: "1.21.11".to_string(),
            ..Default::default()
        },
        None,
        &CancellationToken::new(),
    )
    .unwrap();
    assert!(res.verification.passed, "{}", common::dump_verification(&res.verification));
    assert!(RgbaImage::has_png_signature(&common::read_entry(&out_path, "pack.png")));
    assert!(RgbaImage::has_png_signature(&common::read_entry(
        &out_path,
        "assets/minecraft/optifine/sky/world0/cloud1.png"
    )));
    assert!(res.report.warnings.iter().any(|w| w.contains("JPEG")));
}

#[test]
fn non_square_panorama_fails_verify_on_1215_plus_and_auto_squares_on_convert() {
    let mut non_square = RgbaImage::new(442, 425).unwrap();
    non_square.fill_rect(0, 0, 442, 425, (30, 60, 90, 255));
    let pan_bytes = non_square.to_png_bytes(false);

    let dir = tempdir().unwrap();
    let src_path = common::write_temp_zip(
        dir.path(),
        "pan-src.zip",
        &[
            ("pack.mcmeta", br#"{"pack":{"description":"pan","pack_format":15}}"#),
            ("assets/minecraft/textures/gui/title/background/panorama_0.png", &pan_bytes),
            ("assets/minecraft/textures/gui/title/background/panorama_1.png", &pan_bytes),
            ("assets/minecraft/textures/gui/title/background/panorama_2.png", &pan_bytes),
            ("assets/minecraft/textures/gui/title/background/panorama_3.png", &pan_bytes),
            ("assets/minecraft/textures/gui/title/background/panorama_4.png", &pan_bytes),
            ("assets/minecraft/textures/gui/title/background/panorama_5.png", &pan_bytes),
        ],
    );

    let ct = CancellationToken::new();
    let raw_verify = ConversionEngine::verify(&src_path, "1.21.11", false, &ct).unwrap();
    assert!(!raw_verify.passed);
    assert!(
        raw_verify
            .checks
            .iter()
            .flat_map(|c| &c.details)
            .any(|d| d.contains("CubeMapTexture"))
    );

    let out_path = dir.path().join("pan-12111.zip");
    let res = ConversionEngine::convert(
        &ConvertOptions {
            input_path: src_path.to_string_lossy().into_owned(),
            output_path: Some(out_path.to_string_lossy().into_owned()),
            target: "1.21.11".to_string(),
            ..Default::default()
        },
        None,
        &ct,
    )
    .unwrap();
    assert!(res.verification.passed);
    for i in 0..6 {
        let bytes = common::read_entry(
            &out_path,
            &format!("assets/minecraft/textures/gui/title/background/panorama_{i}.png"),
        );
        let (w, h, _, _) = RgbaImage::try_read_png_header(&bytes).unwrap();
        assert_eq!(w, 512);
        assert_eq!(h, 512);
    }
}

#[test]
fn celestials_gui_sprites_mob_effects_entities_and_ctm_upgrade_to_1_21_11() {
    let mut sun = RgbaImage::new(64, 64).unwrap();
    sun.fill_rect(16, 16, 32, 32, (255, 220, 80, 255));

    let mut moon = RgbaImage::new(256, 128).unwrap();
    moon.fill_rect(0, 0, 64, 64, (240, 240, 255, 255));
    moon.fill_rect(128, 64, 64, 64, (180, 180, 220, 255));

    let mut icons = RgbaImage::new(256, 256).unwrap();
    icons.set_pixel(2, 2, 255, 255, 255, 255);
    icons.set_pixel(52, 27, 200, 120, 50, 255);

    let mut widgets = RgbaImage::new(256, 256).unwrap();
    widgets.draw_outline_rect(0, 0, 182, 22, (255, 255, 255, 255));
    widgets.set_pixel(10, 115, 80, 160, 255, 255);

    let mut loom = RgbaImage::new(256, 256).unwrap();
    loom.fill_rect(176, 0, 16, 16, (139, 139, 139, 255));
    loom.set_pixel(180, 4, 255, 255, 255, 255);

    let mut inventory = RgbaImage::new(256, 256).unwrap();
    inventory.draw_outline_rect(0, 166, 120, 32, (200, 200, 200, 255));
    inventory.fill_rect(2, 200, 10, 10, (120, 220, 255, 255));

    let mut map_icons = RgbaImage::new(64, 64).unwrap();
    map_icons.fill_rect(2, 2, 8, 8, (255, 255, 255, 255));
    map_icons.fill_rect(2, 18, 8, 8, (255, 0, 0, 255));

    let mut paintings = RgbaImage::new(512, 512).unwrap();
    paintings.fill_rect(0, 192, 128, 64, (220, 160, 100, 255));

    let mut skin17 = RgbaImage::new(128, 64).unwrap();
    skin17.fill_rect(16, 32, 8, 8, (90, 90, 90, 255));
    skin17.fill_rect(0, 40, 8, 24, (50, 60, 200, 255));

    let mut bed_tile = RgbaImage::new(16, 16).unwrap();
    bed_tile.fill_rect(0, 7, 16, 6, (200, 30, 30, 255));
    bed_tile.fill_rect(0, 14, 3, 2, (160, 120, 60, 255));
    let mut bed_head_end = bed_tile.clone();
    bed_head_end.fill_rect(0, 7, 16, 4, (245, 245, 245, 255));
    bed_head_end.fill_rect(0, 11, 3, 5, (160, 120, 60, 255));

    let mut chest_double = RgbaImage::new(256, 128).unwrap();
    chest_double.fill_rect(28, 28, 120, 10, (180, 130, 60, 255));
    chest_double.fill_rect(28, 66, 120, 20, (180, 130, 60, 255));
    chest_double.fill_rect(0, 0, 8, 10, (220, 40, 40, 255));

    let mut pig = RgbaImage::new(128, 64).unwrap();
    pig.fill_rect(0, 0, 32, 32, (240, 170, 180, 255));

    let mut cow = RgbaImage::new(64, 32).unwrap();
    cow.fill_rect(0, 0, 16, 16, (90, 60, 40, 255));

    let mut smithing_old = RgbaImage::new(256, 256).unwrap();
    smithing_old.fill_rect(2, 2, 172, 162, (20, 20, 20, 200));
    smithing_old.draw_outline_rect(26, 46, 18, 18, (128, 128, 128, 255));

    let mut villager_old = RgbaImage::new(256, 256).unwrap();
    villager_old.fill_rect(2, 2, 172, 162, (20, 20, 20, 200));
    villager_old.draw_outline_rect(0, 0, 176, 166, (255, 255, 255, 255));
    villager_old.draw_outline_rect(35, 52, 18, 18, (128, 128, 128, 255));
    villager_old.draw_horizontal_line(7, 168, 139, (85, 85, 85, 255));

    let p16 = RgbaImage::new(16, 16).unwrap().to_png_bytes(false);
    let p64_32 = RgbaImage::new(64, 32).unwrap().to_png_bytes(false);

    let sun_b = sun.to_png_bytes(false);
    let moon_b = moon.to_png_bytes(false);
    let icons_b = icons.to_png_bytes(false);
    let widgets_b = widgets.to_png_bytes(false);
    let loom_b = loom.to_png_bytes(false);
    let inv_b = inventory.to_png_bytes(false);
    let smith_b = smithing_old.to_png_bytes(false);
    let vil_b = villager_old.to_png_bytes(false);
    let map_b = map_icons.to_png_bytes(false);
    let paint_b = paintings.to_png_bytes(false);
    let skin_b = skin17.to_png_bytes(false);
    let bed_b = bed_tile.to_png_bytes(false);
    let bed_he_b = bed_head_end.to_png_bytes(false);
    let chest_b = chest_double.to_png_bytes(false);
    let pig_b = pig.to_png_bytes(false);
    let cow_b = cow.to_png_bytes(false);

    let dir = tempdir().unwrap();
    let src_path = common::write_temp_zip(
        dir.path(),
        "texmix-src.zip",
        &[
            ("pack.mcmeta", br#"{"pack":{"description":"legacy-mix","pack_format":15}}"#),
            ("assets/minecraft/textures/environment/sun.png", &sun_b),
            ("assets/minecraft/textures/environment/moon_phases.png", &moon_b),
            ("assets/minecraft/textures/gui/icons.png", &icons_b),
            ("assets/minecraft/textures/gui/widgets.png", &widgets_b),
            ("assets/minecraft/textures/gui/options_background.png", &p16),
            ("assets/minecraft/textures/gui/container/loom.png", &loom_b),
            ("assets/minecraft/textures/gui/container/inventory.png", &inv_b),
            ("assets/minecraft/textures/gui/container/smithing.png", &smith_b),
            ("assets/minecraft/textures/gui/container/villager.png", &vil_b),
            ("assets/minecraft/textures/item/empty_armor_slot_helmet.png", &p16),
            ("assets/minecraft/textures/map/map_icons.png", &map_b),
            ("assets/minecraft/textures/painting/paintings_kristoffer_zetterstrand.png", &paint_b),
            ("assets/minecraft/textures/models/armor/diamond_layer_1.png", &p64_32),
            ("assets/minecraft/textures/models/armor/diamond_layer_2.png", &p64_32),
            ("assets/minecraft/textures/entity/steve.png", &skin_b),
            ("assets/minecraft/textures/block/bed_head_top.png", &bed_b),
            ("assets/minecraft/textures/block/bed_head_side.png", &bed_b),
            ("assets/minecraft/textures/block/bed_head_end.png", &bed_he_b),
            ("assets/minecraft/textures/block/bed_feet_top.png", &bed_b),
            ("assets/minecraft/textures/block/bed_feet_side.png", &bed_b),
            ("assets/minecraft/textures/block/bed_feet_end.png", &bed_b),
            ("assets/minecraft/textures/entity/chest/christmas_double.png", &chest_b),
            ("assets/minecraft/textures/entity/pig/pig.png", &pig_b),
            ("assets/minecraft/textures/entity/chicken.png", &p64_32),
            ("assets/minecraft/textures/entity/cow/cow.png", &cow_b),
            ("assets/minecraft/textures/block/tallgrass.png", &p16),
            ("assets/minecraft/textures/item/fish_raw.png", &p16),
            ("assets/minecraft/textures/item/spawn_egg.png", &p16),
            ("assets/minecraft/textures/block/fire_layer_0 - kopie.png", &p16),
            (
                "assets/minecraft/optifine/ctm/glass/Blue Glass/blue.properties",
                b"method=ctm\ntiles=0-46\nmetadata=11\n",
            ),
        ],
    );

    let out_path = dir.path().join("texmix-12111.zip");
    let res = ConversionEngine::convert(
        &ConvertOptions {
            input_path: src_path.to_string_lossy().into_owned(),
            output_path: Some(out_path.to_string_lossy().into_owned()),
            target: "1.21.11".to_string(),
            ..Default::default()
        },
        None,
        &CancellationToken::new(),
    )
    .unwrap();
    assert!(res.verification.passed, "{}", common::dump_verification(&res.verification));

    let entries = common::entries(&out_path);
    assert!(entries.contains(&"assets/minecraft/textures/environment/celestial/sun.png".to_string()));
    assert!(entries.contains(&"assets/minecraft/textures/environment/celestial/moon/full_moon.png".to_string()));
    assert!(entries.contains(&"assets/minecraft/textures/environment/celestial/moon/first_quarter.png".to_string()));
    assert!(entries.contains(&"assets/minecraft/textures/environment/sun.png".to_string()));

    assert!(entries.contains(&"assets/minecraft/textures/gui/sprites/hud/crosshair.png".to_string()));
    assert!(entries.contains(&"assets/minecraft/textures/gui/sprites/hud/hotbar.png".to_string()));
    assert!(entries.contains(&"assets/minecraft/textures/gui/sprites/widget/button.png.mcmeta".to_string()));
    assert!(entries.contains(&"assets/minecraft/textures/gui/sprites/icon/language.png".to_string()));
    assert!(entries.contains(&"assets/minecraft/textures/gui/sprites/mob_effect/speed.png".to_string()));
    assert!(entries.contains(&"assets/minecraft/textures/gui/menu_background.png".to_string()));
    assert!(entries.contains(&"assets/minecraft/textures/gui/sprites/container/slot/helmet.png".to_string()));
    assert!(!entries.contains(&"assets/minecraft/textures/gui/icons.png".to_string()));
    assert!(!entries.contains(&"assets/minecraft/textures/gui/widgets.png".to_string()));

    let loom_banner = png_codec::try_decode(&common::read_entry(
        &out_path,
        "assets/minecraft/textures/gui/sprites/container/slot/banner.png",
    ))
    .unwrap();
    assert_eq!(loom_banner.get_pixel(0, 0), (0, 0, 0, 0));
    assert_eq!(loom_banner.get_pixel(4, 4), (255, 255, 255, 255));

    let (vw, vh, _, _) = RgbaImage::try_read_png_header(&common::read_entry(
        &out_path,
        "assets/minecraft/textures/gui/container/villager.png",
    ))
    .unwrap();
    assert_eq!((vw, vh), (512, 256));

    let smith_out = png_codec::try_decode(&common::read_entry(
        &out_path,
        "assets/minecraft/textures/gui/container/smithing.png",
    ))
    .unwrap();
    assert_eq!(smith_out.get_pixel(7, 47), (128, 128, 128, 255));

    assert!(entries.contains(&"assets/minecraft/textures/entity/equipment/humanoid/diamond.png".to_string()));
    assert!(entries.contains(&"assets/minecraft/textures/entity/equipment/humanoid_leggings/diamond.png".to_string()));
    assert!(entries.contains(&"assets/minecraft/textures/map/decorations/target_x.png".to_string()));
    assert!(entries.contains(&"assets/minecraft/textures/painting/fighters.png".to_string()));
    assert!(entries.contains(&"assets/minecraft/textures/painting/back.png".to_string()));

    let steve_out = png_codec::try_decode(&common::read_entry(
        &out_path,
        "assets/minecraft/textures/entity/player/wide/steve.png",
    ))
    .unwrap();
    assert_eq!((steve_out.width, steve_out.height), (128, 128));
    assert_eq!(steve_out.get_pixel(48, 96), (90, 90, 90, 255));

    let bed_out = png_codec::try_decode(&common::read_entry(
        &out_path,
        "assets/minecraft/textures/entity/bed/red.png",
    ))
    .unwrap();
    assert_eq!(bed_out.get_pixel(50, 15), (160, 120, 60, 255));

    assert!(entries.contains(&"assets/minecraft/textures/entity/chest/christmas_left.png".to_string()));
    assert!(entries.contains(&"assets/minecraft/textures/entity/chest/christmas_right.png".to_string()));
    let xmas_r = png_codec::try_decode(&common::read_entry(
        &out_path,
        "assets/minecraft/textures/entity/chest/christmas_right.png",
    ))
    .unwrap();
    assert_eq!(xmas_r.get_pixel(4, 4), (220, 40, 40, 255));

    assert!(entries.contains(&"assets/minecraft/textures/entity/chicken/temperate_chicken.png".to_string()));
    let (pw, ph, _, _) = RgbaImage::try_read_png_header(&common::read_entry(
        &out_path,
        "assets/minecraft/textures/entity/pig/temperate_pig.png",
    ))
    .unwrap();
    assert_eq!((pw, ph), (128, 128));

    let cow_out = png_codec::try_decode(&common::read_entry(
        &out_path,
        "assets/minecraft/textures/entity/cow/temperate_cow.png",
    ))
    .unwrap();
    assert_eq!((cow_out.width, cow_out.height), (64, 64));
    assert!(!entries.contains(&"assets/minecraft/textures/entity/cow/cow.png".to_string()));
    assert!(entries.contains(&"assets/minecraft/textures/block/short_grass.png".to_string()));
    assert!(entries.contains(&"assets/minecraft/textures/item/cod.png".to_string()));
    assert!(!entries.contains(&"assets/minecraft/textures/item/spawn_egg.png".to_string()));
    assert!(!entries.contains(&"assets/minecraft/textures/block/fire_layer_0 - kopie.png".to_string()));

    let blue_ctm = String::from_utf8(common::read_entry(
        &out_path,
        "assets/minecraft/optifine/ctm/glass/Blue Glass/blue.properties",
    ))
    .unwrap();
    assert!(blue_ctm.contains("matchBlocks=minecraft:blue_stained_glass minecraft:blue_stained_glass_pane"));
    assert!(!blue_ctm.contains("metadata="));
}
