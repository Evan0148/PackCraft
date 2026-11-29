#![allow(dead_code)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use rpc_core::io::PackWriter;
use rpc_core::{CancellationToken, ConversionEngine, ConversionResult, ConvertOptions, VerificationReport};

pub fn test_data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("TestData")
}

pub fn golden_dir() -> PathBuf {
    test_data_dir().join("golden")
}

pub fn source_zip(name: &str) -> PathBuf {
    test_data_dir().join(name)
}

pub fn create_zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let cursor = std::io::Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(cursor);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (path, data) in entries {
        zip.start_file(*path, opts).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

pub fn write_temp_zip(dir: &Path, name: &str, entries: &[(&str, &[u8])]) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let path = dir.join(name);
    let bytes = create_zip_bytes(entries);
    fs::write(&path, bytes).unwrap();
    path
}

pub fn convert_to_dir(
    source_zip_path: &Path,
    out_dir: &Path,
    out_name: &str,
    target: Option<&str>,
    prefix: Option<&str>,
    keep_cit: bool,
) -> ConversionResult {
    fs::create_dir_all(out_dir).unwrap();
    let out_path = out_dir.join(out_name);
    let opts = ConvertOptions {
        input_path: source_zip_path.to_string_lossy().into_owned(),
        output_path: Some(out_path.to_string_lossy().into_owned()),
        target: target
            .unwrap_or(rpc_core::target_profile::DEFAULT_TARGET_ID)
            .to_string(),
        prefix: prefix.map(str::to_string),
        keep_optifine_cit: keep_cit,
        ..Default::default()
    };
    ConversionEngine::convert(&opts, None, &CancellationToken::new()).unwrap()
}

pub fn read_entry(zip_path: &Path, entry_path: &str) -> Vec<u8> {
    PackWriter::read_entry(zip_path, entry_path).unwrap()
}

pub fn entries(zip_path: &Path) -> Vec<String> {
    PackWriter::list_entries(zip_path).unwrap()
}

pub fn parse_json(bytes: &[u8]) -> Value {
    let slice = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    serde_json::from_slice(slice).unwrap()
}

pub fn normalize_json(node: &Value) -> Value {
    match node {
        Value::Object(obj) => {
            let mut keys: Vec<&String> = obj.keys().collect();
            keys.sort();
            let mut sorted = Map::new();
            for k in keys {
                sorted.insert(k.clone(), normalize_json(&obj[k]));
            }
            Value::Object(sorted)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(normalize_json).collect()),
        Value::Number(n) => {
            let d = n.as_f64().unwrap_or(0.0);
            Value::Number(serde_json::Number::from_f64(d).unwrap_or_else(|| n.clone()))
        }
        _ => node.clone(),
    }
}

pub fn assert_semantic_equal(expected: &Value, actual: &Value, context: &str) {
    let e = normalize_json(expected);
    let a = normalize_json(actual);
    let e_json = serde_json::to_string(&e).unwrap();
    let a_json = serde_json::to_string(&a).unwrap();
    assert_eq!(
        e_json, a_json,
        "{context} 语义不一致：\n期望: {e_json}\n实际: {a_json}"
    );
}

pub fn item_def(zip_path: &Path, item: &str) -> Value {
    let bytes = read_entry(zip_path, &format!("assets/minecraft/items/{item}.json"));
    parse_json(&bytes)["model"].clone()
}

pub fn dump_verification(report: &VerificationReport) -> String {
    report
        .checks
        .iter()
        .flat_map(|c| c.details.iter().cloned())
        .collect::<Vec<_>>()
        .join("\n")
}
