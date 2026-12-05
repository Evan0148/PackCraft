use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};
use std::sync::OnceLock;
use zip::ZipArchive;

use crate::error::{RpcError, RpcResult};

const PACK_CATALOGS_ZIP: &[u8] = include_bytes!("../resources/pack-catalogs.zip");
const PACK_BUNDLES_ZIP: &[u8] = include_bytes!("../resources/pack-bundles.zip");
const SHADERS_1_20_1_ZIP: &[u8] = include_bytes!("../resources/shaders-1.20.1.zip");
const SHADERS_1_21_10_ZIP: &[u8] = include_bytes!("../resources/shaders-1.21.10.zip");
const SHADERS_1_21_11_ZIP: &[u8] = include_bytes!("../resources/shaders-1.21.11.zip");
const SHADERS_26_1_ZIP: &[u8] = include_bytes!("../resources/shaders-26.1.zip");
const SHADERS_26_2_ZIP: &[u8] = include_bytes!("../resources/shaders-26.2.zip");
const SHADERS_26_3_ZIP: &[u8] = include_bytes!("../resources/shaders-26.3.zip");
const VANILLA_SOUNDS_1_20_1: &str = include_str!("../resources/vanilla-sounds-1.20.1.txt");
const VANILLA_SOUNDS_26_3: &str = include_str!("../resources/vanilla-sounds-26.3.txt");
const ITEM_DEFAULT_MODELS: &str = include_str!("../resources/item-default-models.json");
const SHADER_NAMES_1_21_10: &str = include_str!("../resources/shaders-1.21.10-names.txt");
const SHADER_NAMES_1_21_11: &str = include_str!("../resources/shaders-1.21.11-names.txt");

/// 目标版本的原版 core shader 文件名集合（format 69 = 1.21.9/1.21.10，format 75 = 1.21.11）。
pub fn shader_names_for_format(pack_format: i32) -> Option<&'static str> {
    match pack_format {
        69 => Some(SHADER_NAMES_1_21_10),
        75 => Some(SHADER_NAMES_1_21_11),
        _ => None,
    }
}

/// 1.21.11 原版每个物品 items 定义的默认模型（如 birch_fence → minecraft:block/birch_fence_inventory）。
pub fn vanilla_item_model(item: &str) -> Option<&'static str> {
    static MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    let map = MAP.get_or_init(|| serde_json::from_str(ITEM_DEFAULT_MODELS).unwrap_or_default());
    map.get(item).map(String::as_str)
}

fn normalize(path: &str) -> String {
    path.replace('\\', "/").trim_start_matches('/').to_string()
}

fn load_zip_ci(bytes: &[u8]) -> HashMap<String, (String, Vec<u8>)> {
    let mut map = HashMap::new();
    let Ok(mut archive) = ZipArchive::new(Cursor::new(bytes)) else {
        return map;
    };
    for i in 0..archive.len() {
        let Ok(mut entry) = archive.by_index(i) else {
            continue;
        };
        if entry.is_dir() || entry.name().ends_with('/') {
            continue;
        }
        let norm = normalize(entry.name());
        if norm.is_empty() {
            continue;
        }
        let mut buf = Vec::with_capacity(entry.size() as usize);
        if entry.read_to_end(&mut buf).is_ok() {
            map.insert(norm.to_ascii_lowercase(), (norm, buf));
        }
    }
    map
}

fn load_zip_exact(bytes: &[u8]) -> HashMap<String, Vec<u8>> {
    let mut map = HashMap::new();
    let Ok(mut archive) = ZipArchive::new(Cursor::new(bytes)) else {
        return map;
    };
    for i in 0..archive.len() {
        let Ok(mut entry) = archive.by_index(i) else {
            continue;
        };
        if entry.is_dir() || entry.name().ends_with('/') {
            continue;
        }
        let norm = normalize(entry.name());
        if norm.is_empty() {
            continue;
        }
        let mut buf = Vec::with_capacity(entry.size() as usize);
        if entry.read_to_end(&mut buf).is_ok() {
            map.insert(norm, buf);
        }
    }
    map
}

struct CustomItemResourceIndex {
    ranges: HashMap<String, (usize, usize)>,
    blob: Vec<u8>,
}

pub struct PackAssetCatalog;

impl PackAssetCatalog {
    fn catalogs() -> &'static HashMap<String, (String, Vec<u8>)> {
        static CACHE: OnceLock<HashMap<String, (String, Vec<u8>)>> = OnceLock::new();
        CACHE.get_or_init(|| load_zip_ci(PACK_CATALOGS_ZIP))
    }

    fn bundles() -> &'static HashMap<String, (String, Vec<u8>)> {
        static CACHE: OnceLock<HashMap<String, (String, Vec<u8>)>> = OnceLock::new();
        CACHE.get_or_init(|| load_zip_ci(PACK_BUNDLES_ZIP))
    }

    fn custom_item_index() -> Option<&'static CustomItemResourceIndex> {
        static CACHE: OnceLock<Option<CustomItemResourceIndex>> = OnceLock::new();
        CACHE
            .get_or_init(|| {
                let zip_bytes = Self::try_read_bundle_bytes("custom-item-resources.zip")?;
                let mut archive = ZipArchive::new(Cursor::new(zip_bytes)).ok()?;
                let mut idx_bytes = Vec::new();
                archive.by_name("index.json").ok()?.read_to_end(&mut idx_bytes).ok()?;
                let mut blob = Vec::new();
                if let Ok(mut f) = archive.by_name("objects.bin") {
                    f.read_to_end(&mut blob).ok()?;
                } else {
                    archive.by_name("objects").ok()?.read_to_end(&mut blob).ok()?;
                }
                let val: serde_json::Value = serde_json::from_slice(&idx_bytes).ok()?;
                let root = val
                    .get("entries")
                    .or_else(|| val.get("index"))
                    .unwrap_or(&val)
                    .as_object()?;
                let mut ranges = HashMap::new();
                for (k, v) in root {
                    if let Some(arr) = v.as_array()
                        && arr.len() >= 2
                        && let (Some(off), Some(len)) = (arr[0].as_u64(), arr[1].as_u64())
                    {
                        let off = off as usize;
                        let len = len as usize;
                        if off + len <= blob.len() {
                            ranges.insert(k.clone(), (off, len));
                        }
                    }
                }
                Some(CustomItemResourceIndex { ranges, blob })
            })
            .as_ref()
    }

    pub fn try_read_catalog_bytes(relative_path: &str) -> Option<&'static [u8]> {
        let key = normalize(relative_path).to_ascii_lowercase();
        Self::catalogs().get(&key).map(|(_, b)| b.as_slice())
    }

    pub fn read_catalog_text(relative_path: &str) -> RpcResult<&'static str> {
        let bytes = Self::try_read_catalog_bytes(relative_path)
            .ok_or_else(|| RpcError::FileNotFound(format!("嵌入目录资产缺失：{relative_path}")))?;
        std::str::from_utf8(bytes)
            .map_err(|e| RpcError::InvalidOperation(format!("目录资产 UTF-8 解码失败: {e}")))
    }

    pub fn read_catalog_json(relative_path: &str) -> RpcResult<serde_json::Value> {
        let text = Self::read_catalog_text(relative_path)?;
        Ok(serde_json::from_str(text)?)
    }

    pub fn try_read_bundle_bytes(relative_path: &str) -> Option<&'static [u8]> {
        let key = normalize(relative_path).to_ascii_lowercase();
        Self::bundles().get(&key).map(|(_, b)| b.as_slice())
    }

    pub fn read_bundle_bytes(relative_path: &str) -> RpcResult<&'static [u8]> {
        Self::try_read_bundle_bytes(relative_path)
            .ok_or_else(|| RpcError::FileNotFound(format!("嵌入扩展包资产缺失：{relative_path}")))
    }

    pub fn list_bundle_paths(prefix: &str) -> Vec<&'static str> {
        let norm = normalize(prefix).to_ascii_lowercase();
        Self::bundles()
            .iter()
            .filter(|(k, _)| k.starts_with(&norm))
            .map(|(_, (orig, _))| orig.as_str())
            .collect()
    }

    pub fn read_nested_zip(bundle_zip_path: &str) -> RpcResult<HashMap<String, Vec<u8>>> {
        let bytes = Self::read_bundle_bytes(bundle_zip_path)?;
        Ok(load_zip_exact(bytes))
    }

    pub fn try_read_custom_item_resource(asset_path: &str, era: &str) -> Option<&'static [u8]> {
        let idx = Self::custom_item_index()?;
        let norm = normalize(asset_path);
        let key = format!("{era}/{norm}");
        let &(off, len) = idx.ranges.get(&key)?;
        Some(&idx.blob[off..off + len])
    }

    pub fn vanilla_shaders_old() -> &'static HashMap<String, Vec<u8>> {
        static CACHE: OnceLock<HashMap<String, Vec<u8>>> = OnceLock::new();
        CACHE.get_or_init(|| load_zip_exact(SHADERS_1_20_1_ZIP))
    }

    pub fn vanilla_shaders_new() -> &'static HashMap<String, Vec<u8>> {
        static CACHE: OnceLock<HashMap<String, Vec<u8>>> = OnceLock::new();
        CACHE.get_or_init(|| load_zip_exact(SHADERS_1_21_10_ZIP))
    }

    pub fn vanilla_shaders_for_baseline(baseline: &str) -> &'static HashMap<String, Vec<u8>> {
        static S12111: OnceLock<HashMap<String, Vec<u8>>> = OnceLock::new();
        static S261: OnceLock<HashMap<String, Vec<u8>>> = OnceLock::new();
        static S262: OnceLock<HashMap<String, Vec<u8>>> = OnceLock::new();
        static S263: OnceLock<HashMap<String, Vec<u8>>> = OnceLock::new();
        match baseline {
            "1.20.1" => Self::vanilla_shaders_old(),
            "1.21.11" => S12111.get_or_init(|| load_zip_exact(SHADERS_1_21_11_ZIP)),
            "26.1" => S261.get_or_init(|| load_zip_exact(SHADERS_26_1_ZIP)),
            "26.2" => S262.get_or_init(|| load_zip_exact(SHADERS_26_2_ZIP)),
            "26.3" => S263.get_or_init(|| load_zip_exact(SHADERS_26_3_ZIP)),
            _ => Self::vanilla_shaders_new(),
        }
    }

    pub fn vanilla_sound_paths() -> &'static HashSet<String> {
        static CACHE: OnceLock<HashSet<String>> = OnceLock::new();
        CACHE.get_or_init(|| {
            let mut set = HashSet::new();
            for txt in [VANILLA_SOUNDS_1_20_1, VANILLA_SOUNDS_26_3] {
                for line in txt.lines() {
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        set.insert(trimmed.replace('\\', "/").to_ascii_lowercase());
                    }
                }
            }
            set
        })
    }
}
