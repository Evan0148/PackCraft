use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use crate::contracts::ClientAudioDeployResult;

#[derive(Debug, Clone, serde::Serialize)]
pub struct ClientCandidate {
    pub path: String,
    pub version: String,
}

#[derive(Debug, Clone)]
pub enum NbtTag {
    String(String),
    Compound(HashMap<String, NbtTag>),
    Raw { kind: u8, payload: Vec<u8> },
}

impl NbtTag {
    pub fn kind(&self) -> u8 {
        match self {
            NbtTag::String(_) => 8,
            NbtTag::Compound(_) => 10,
            NbtTag::Raw { kind, .. } => *kind,
        }
    }
}

const MAPPING_FILES: [&str; 2] = ["mappings-1.20.5to1.20.3.nbt", "mappings-1.21to1.20.5.nbt"];

pub fn read_nbt_compound(bytes: &[u8]) -> Result<HashMap<String, NbtTag>, String> {
    if bytes.len() > 16 * 1024 * 1024 {
        return Err("NBT 映射文件过大。".to_string());
    }

    struct Reader<'a> {
        bytes: &'a [u8],
        offset: usize,
    }

    impl<'a> Reader<'a> {
        fn read_byte(&mut self) -> Result<u8, String> {
            if self.offset >= self.bytes.len() {
                return Err("NBT 数据被截断。".to_string());
            }
            let b = self.bytes[self.offset];
            self.offset += 1;
            Ok(b)
        }

        fn read_slice(&mut self, count: usize) -> Result<&'a [u8], String> {
            if self.offset.saturating_add(count) > self.bytes.len() {
                return Err("NBT 数据被截断。".to_string());
            }
            let s = &self.bytes[self.offset..self.offset + count];
            self.offset += count;
            Ok(s)
        }

        fn read_utf8(&mut self) -> Result<String, String> {
            let len_bytes = self.read_slice(2)?;
            let len = u16::from_be_bytes([len_bytes[0], len_bytes[1]]) as usize;
            let raw = self.read_slice(len)?;
            Ok(String::from_utf8_lossy(raw).into_owned())
        }

        fn read_count(&mut self) -> Result<usize, String> {
            let b = self.read_slice(4)?;
            let c = i32::from_be_bytes([b[0], b[1], b[2], b[3]]);
            if c < 0 || c > 16_777_216 {
                return Err("NBT 列表数量无效。".to_string());
            }
            Ok(c as usize)
        }

        fn read_tag(&mut self, kind: u8, depth: usize) -> Result<NbtTag, String> {
            if depth >= 64 {
                return Err("NBT 嵌套过深。".to_string());
            }
            let start = self.offset;
            match kind {
                8 => return Ok(NbtTag::String(self.read_utf8()?)),
                10 => {
                    let mut dict = HashMap::new();
                    loop {
                        let child_kind = self.read_byte()?;
                        if child_kind == 0 {
                            break;
                        }
                        let child_name = self.read_utf8()?;
                        let child = self.read_tag(child_kind, depth + 1)?;
                        dict.insert(child_name, child);
                    }
                    return Ok(NbtTag::Compound(dict));
                }
                1 => {
                    self.read_slice(1)?;
                }
                2 => {
                    self.read_slice(2)?;
                }
                3 | 5 => {
                    self.read_slice(4)?;
                }
                4 | 6 => {
                    self.read_slice(8)?;
                }
                7 => {
                    let c = self.read_count()?;
                    self.read_slice(c)?;
                }
                11 => {
                    let c = self.read_count()?;
                    self.read_slice(c * 4)?;
                }
                12 => {
                    let c = self.read_count()?;
                    self.read_slice(c * 8)?;
                }
                9 => {
                    let elem_kind = self.read_byte()?;
                    let count = self.read_count()?;
                    for _ in 0..count {
                        let _ = self.read_tag(elem_kind, depth + 1)?;
                    }
                }
                _ => return Err(format!("不支持的 NBT 标签类型 {kind}。")),
            }
            Ok(NbtTag::Raw {
                kind,
                payload: self.bytes[start..self.offset].to_vec(),
            })
        }
    }

    let mut r = Reader { bytes, offset: 0 };
    if r.read_byte()? != 10 {
        return Err("映射文件不是未压缩的根级 NBT Compound。".to_string());
    }
    let _ = r.read_utf8()?;
    match r.read_tag(10, 0)? {
        NbtTag::Compound(map) => Ok(map),
        _ => Ok(HashMap::new()),
    }
}

pub fn write_nbt_compound(values: &HashMap<String, NbtTag>) -> Vec<u8> {
    fn write_u16(out: &mut Vec<u8>, v: usize) {
        out.extend_from_slice(&(v as u16).to_be_bytes());
    }
    fn write_text(out: &mut Vec<u8>, s: &str) {
        let raw = s.as_bytes();
        write_u16(out, raw.len());
        out.extend_from_slice(raw);
    }
    fn write_entry(out: &mut Vec<u8>, name: &str, tag: &NbtTag) {
        out.push(tag.kind());
        write_text(out, name);
        match tag {
            NbtTag::String(s) => write_text(out, s),
            NbtTag::Compound(map) => {
                let sorted: BTreeMap<&String, &NbtTag> = map.iter().collect();
                for (k, v) in sorted {
                    write_entry(out, k, v);
                }
                out.push(0);
            }
            NbtTag::Raw { payload, .. } => out.extend_from_slice(payload),
        }
    }

    let mut out = Vec::new();
    out.push(10);
    write_text(&mut out, "");
    let sorted: BTreeMap<&String, &NbtTag> = values.iter().collect();
    for (k, v) in sorted {
        write_entry(&mut out, k, v);
    }
    out.push(0);
    out
}

pub fn apply_official_chinese_names(
    target_compound: &mut HashMap<String, NbtTag>,
    jar_defaults: &HashMap<String, NbtTag>,
) -> usize {
    let mut updated = 0usize;
    for group in ["itemnames", "enchantmentnames"] {
        let Some(NbtTag::Compound(def_group)) = jar_defaults.get(group) else {
            continue;
        };
        let dst_entry = target_compound
            .entry(group.to_string())
            .or_insert_with(|| NbtTag::Compound(HashMap::new()));
        if !matches!(dst_entry, NbtTag::Compound(_)) {
            *dst_entry = NbtTag::Compound(HashMap::new());
        }
        let NbtTag::Compound(dst_group) = dst_entry else {
            continue;
        };

        for (id, tag) in def_group {
            let NbtTag::String(raw_val) = tag else {
                continue;
            };
            let clean = raw_val.strip_prefix("1.21 ").unwrap_or(raw_val);
            let zh = match (group, clean) {
                ("itemnames", "Mace") => Some("重锤"),
                ("itemnames", "Wind Charge") => Some("风弹"),
                ("enchantmentnames", "Wind Burst") => Some("风爆"),
                ("enchantmentnames", "Density") => Some("致密"),
                ("enchantmentnames", "Breach") => Some("破甲"),
                _ => None,
            };
            if let Some(zh_name) = zh {
                dst_group.insert(id.clone(), NbtTag::String(zh_name.to_string()));
                updated += 1;
            }
        }
    }
    updated
}

pub fn discover_client_candidates(hints: &[Option<&str>]) -> Vec<ClientCandidate> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    for hint in hints.iter().flatten() {
        if !hint.trim().is_empty() {
            let hp = PathBuf::from(hint);
            candidates.push(hp.clone());
            let mut p = hp.parent().map(Path::to_path_buf);
            for _ in 0..4 {
                let Some(cur) = p else {
                    break;
                };
                candidates.push(cur.clone());
                p = cur.parent().map(Path::to_path_buf);
            }
        }
    }

    #[cfg(windows)]
    {
        use winreg::RegKey;
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
        for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            let root = RegKey::predef(hive);
            for sub in [
                r"Software\Netease\MCLauncher",
                r"Software\WOW6432Node\Netease\MCLauncher",
            ] {
                if let Ok(k) = root.open_subkey(sub) {
                    for val_name in ["DownloadPath", "InstallLocation", "MinecraftPath", "GamePath"] {
                        if let Ok(reg_path) = k.get_value::<String, _>(val_name) {
                            let rp = PathBuf::from(&reg_path);
                            if rp.is_absolute() {
                                candidates.push(rp);
                            }
                        }
                    }
                }
            }
        }
    }

    #[cfg(windows)]
    {
        for letter in b'C'..=b'Z' {
            let drive = format!("{}:\\", letter as char);
            if !Path::new(&drive).is_dir() {
                continue;
            }
            for relative in [
                "netease_minecraft_neoforge",
                r"MCLDownload\Game\.minecraft",
                r"MCLDownload\.minecraft",
            ] {
                candidates.push(PathBuf::from(&drive).join(relative));
            }
        }
    }

    let mut roots_by_lower: BTreeMap<String, ClientCandidate> = BTreeMap::new();
    for cand in candidates {
        for suffix in [
            "",
            ".minecraft",
            r"Game\.minecraft",
            r"MCLDownload\Game\.minecraft",
            "Game",
        ] {
            let root = if suffix.is_empty() {
                cand.clone()
            } else {
                cand.join(suffix)
            };
            if root.join("heypixel").is_dir()
                && root.join("mods").is_dir()
                && let Some(version) = client_version_label(&root)
            {
                let full = fs::canonicalize(&root)
                    .map(|p| {
                        let s = p.to_string_lossy().into_owned();
                        s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
                    })
                    .unwrap_or_else(|_| root.to_string_lossy().into_owned());
                roots_by_lower
                    .entry(full.to_ascii_lowercase())
                    .or_insert(ClientCandidate {
                        path: full,
                        version,
                    });
            }
        }
    }

    roots_by_lower.into_values().collect()
}

pub fn discover_clients(hints: &[Option<&str>]) -> Vec<String> {
    discover_client_candidates(hints)
        .into_iter()
        .map(|candidate| candidate.path)
        .collect()
}

pub fn deploy_to_client(
    explicit_client_dir: Option<&str>,
    source_pack_path: Option<&str>,
    converted_pack_path: Option<&str>,
    target: Option<&str>,
) -> ClientAudioDeployResult {
    let mut updated_files = Vec::new();
    let mut warnings = Vec::new();

    let clients = discover_clients(&[explicit_client_dir, source_pack_path, converted_pack_path]);
    let client = if let Some(exp) = explicit_client_dir.filter(|s| !s.trim().is_empty())
        && Path::new(exp).join("heypixel").is_dir()
    {
        fs::canonicalize(exp)
            .map(|p| {
                let s = p.to_string_lossy().into_owned();
                s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
            })
            .unwrap_or_else(|_| PathBuf::from(exp).to_string_lossy().into_owned())
    } else {
        clients.into_iter().next().unwrap_or_default()
    };

    if client.is_empty() {
        return ClientAudioDeployResult {
            deployed: false,
            summary: "未探测到网易 1.20.1/1.21 客户端，已跳过客户端写入。".to_string(),
            updated_files,
            warnings: vec!["未找到包含 heypixel/、mods/ 与 1.20.1/1.21 版本的客户端目录。".to_string()],
        };
    }

    let client_path = Path::new(&client);
    let version = client_version(client_path).unwrap_or_else(|| "未知版本".to_string());
    let deploy_version = target
        .filter(|value| !value.trim().is_empty())
        .map(str::to_string)
        .unwrap_or(version);
    let is_modern = deploy_version.starts_with("1.21");
    let mut translated = 0usize;
    if !is_modern {
        let data_dir = client_path.join("heypixel").join("ViaForge").join("ViaLoader");
        if data_dir.is_dir() && data_dir.join("viabackwards.yml").is_file() {
            if let Some(via_jar) = find_viaforge_jar(&client_path.join("mods")) {
                if let Ok(file) = File::open(&via_jar)
                    && let Ok(mut archive) = ZipArchive::new(file)
                {
                    for name in MAPPING_FILES {
                        let entry_name = format!("assets/viabackwards/data/{name}");
                        let Ok(mut entry) = archive.by_name(&entry_name) else {
                            continue;
                        };
                        let mut raw = Vec::new();
                        if entry.read_to_end(&mut raw).is_err() {
                            continue;
                        }
                        let Ok(jar_nbt) = read_nbt_compound(&raw) else {
                            continue;
                        };
                        let dst_path = data_dir.join(name);
                        let mut cur_nbt = if dst_path.is_file() {
                            fs::read(&dst_path)
                                .ok()
                                .and_then(|b| read_nbt_compound(&b).ok())
                                .unwrap_or_default()
                        } else {
                            HashMap::new()
                        };
                        let count = apply_official_chinese_names(&mut cur_nbt, &jar_nbt);
                        if count > 0 {
                            translated += count;
                            let out_bytes = write_nbt_compound(&cur_nbt);
                            let unchanged = fs::read(&dst_path)
                                .ok()
                                .is_some_and(|existing| existing == out_bytes);
                            if !unchanged {
                                backup_file(client_path, &dst_path, "mapping-config");
                                if write_atomic(&dst_path, &out_bytes).is_ok() {
                                    updated_files.push(dst_path.to_string_lossy().into_owned());
                                }
                            }
                        }
                    }
                }
            } else {
                warnings.push("未找到 ViaForge 模组 JAR，未更新高版本物品/附魔中文名称映射。".to_string());
            }
        } else {
            warnings.push("客户端尚未生成 heypixel/ViaForge/ViaLoader/viabackwards.yml，跳过映射配置。".to_string());
        }
    }

    if let Some(conv) = converted_pack_path.filter(|s| !s.trim().is_empty())
        && Path::new(conv).is_file()
    {
        let packs_dir = client_path.join("heypixel").join("packs");
        let _ = fs::create_dir_all(&packs_dir);
        let mut file_name = Path::new(conv)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("pack.zip")
            .to_string();
        if !file_name.to_ascii_lowercase().ends_with(".zip") {
            file_name.push_str(".zip");
        }
        let dest_zip = packs_dir.join(&file_name);

        let same_as_source = source_pack_path.is_some_and(|src| {
            let s_abs = fs::canonicalize(src).ok();
            let d_abs = fs::canonicalize(&dest_zip).ok();
            s_abs.is_some() && s_abs == d_abs
        });
        if !same_as_source && let Ok(conv_bytes) = fs::read(conv) {
            let unchanged = fs::read(&dest_zip)
                .ok()
                .is_some_and(|cur| sha256_hex(&cur) == sha256_hex(&conv_bytes));
            if !unchanged {
                backup_file(client_path, &dest_zip, "resource-packs");
                if write_atomic(&dest_zip, &conv_bytes).is_ok() {
                    updated_files.push(dest_zip.to_string_lossy().into_owned());
                }
            }
            update_options_txt(client_path, &file_name, source_pack_path, &mut updated_files);
        }
    }

    ClientAudioDeployResult {
        deployed: true,
        summary: if is_modern {
            format!(
                "{deploy_version} 客户端部署完成：同步 {} 个文件。",
                updated_files.len()
            )
        } else {
            format!(
                "{deploy_version} 客户端部署完成（译名更新 {translated} 项，同步 {} 个文件，原模组 JAR 零改动）。",
                updated_files.len()
            )
        },
        updated_files,
        warnings,
    }
}

fn update_options_txt(
    client: &Path,
    dest_file_name: &str,
    source_pack_path: Option<&str>,
    updated_files: &mut Vec<String>,
) {
    let opt_path = client.join("heypixel").join("options.txt");
    let Ok(original) = fs::read_to_string(&opt_path) else {
        return;
    };
    let active_id = format!("file/{dest_file_name}");
    let source_id = source_pack_path
        .filter(|s| !s.is_empty())
        .and_then(|p| Path::new(p).file_name().and_then(|s| s.to_str()))
        .map(|n| format!("file/{n}"))
        .unwrap_or_default();

    let mut lines: Vec<String> = original
        .split('\n')
        .map(|l| l.trim_end_matches('\r').to_string())
        .collect();
    let mut changed = false;

    for line in &mut lines {
        if let Some(raw_arr) = line.strip_prefix("resourcePacks:") {
            if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(raw_arr) {
                let items: Vec<String> = arr
                    .iter()
                    .map(|n| n.as_str().unwrap_or("").to_string())
                    .collect();
                if !source_id.is_empty()
                    && !items.contains(&active_id)
                    && items.contains(&source_id)
                {
                    let mut seen = std::collections::HashSet::new();
                    let mut replaced = Vec::new();
                    for id in items {
                        let next = if id == source_id {
                            active_id.clone()
                        } else {
                            id
                        };
                        if seen.insert(next.clone()) {
                            replaced.push(next);
                        }
                    }
                    *line = format!(
                        "resourcePacks:{}",
                        serde_json::to_string(&replaced).unwrap_or_else(|_| "[]".to_string())
                    );
                    changed = true;
                }
            }
        } else if let Some(raw_arr) = line.strip_prefix("incompatibleResourcePacks:")
            && let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(raw_arr)
        {
            let filtered: Vec<String> = arr
                .iter()
                .filter_map(|n| n.as_str().map(str::to_string))
                .filter(|id| id != &active_id && id != &source_id)
                .collect();
            if filtered.len() != arr.len() {
                *line = format!(
                    "incompatibleResourcePacks:{}",
                    serde_json::to_string(&filtered).unwrap_or_else(|_| "[]".to_string())
                );
                changed = true;
            }
        }
    }

    if changed {
        backup_file(client, &opt_path, "resource-packs");
        let nl = if original.contains("\r\n") { "\r\n" } else { "\n" };
        let mut out = lines.join(nl);
        if original.ends_with('\n') {
            out.push_str(nl);
        }
        if write_atomic(&opt_path, out.as_bytes()).is_ok() {
            updated_files.push(opt_path.to_string_lossy().into_owned());
        }
    }
}

fn find_viaforge_jar(mods_dir: &Path) -> Option<PathBuf> {
    if !mods_dir.is_dir() {
        return None;
    }
    let mut matches = Vec::new();
    let entries = fs::read_dir(mods_dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if !p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("jar"))
        {
            continue;
        }
        let Ok(file) = File::open(&p) else {
            continue;
        };
        let Ok(mut zip) = ZipArchive::new(file) else {
            continue;
        };
        let has_sound_rewriter = zip
            .by_name("com/viaversion/viabackwards/api/rewriters/SoundRewriter.class")
            .is_ok();
        if !has_sound_rewriter {
            continue;
        }
        if let Ok(mut toml_entry) = zip.by_name("META-INF/mods.toml") {
            let mut text = String::new();
            if toml_entry.read_to_string(&mut text).is_ok()
                && text.to_ascii_lowercase().contains("viaforge")
            {
                matches.push(p);
            }
        }
    }
    if matches.len() == 1 {
        matches.into_iter().next()
    } else {
        None
    }
}

fn client_versions(client_root: &Path) -> Vec<String> {
    let Ok(dirs) = fs::read_dir(client_root.join("versions")) else {
        return Vec::new();
    };
    let mut found: Vec<(Vec<u32>, String)> = Vec::new();
    for dir_entry in dirs.flatten() {
        let dp = dir_entry.path();
        if !dp.is_dir() {
            continue;
        }
        let Ok(files) = fs::read_dir(&dp) else {
            continue;
        };
        for fe in files.flatten() {
            let fp = fe.path();
            if fp.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Ok(bytes) = fs::read(&fp) else {
                continue;
            };
            let Ok(Value::Object(root)) = serde_json::from_slice::<Value>(&bytes) else {
                continue;
            };
            let Some(id) = root
                .get("id")
                .and_then(|v| v.as_str())
                .or_else(|| root.get("inheritsFrom").and_then(|v| v.as_str()))
            else {
                continue;
            };
            if id != "1.20.1" && !id.starts_with("1.21") {
                continue;
            }
            let rank: Vec<u32> = id.split('.').filter_map(|part| part.parse().ok()).collect();
            found.push((rank, id.to_string()));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.dedup_by(|a, b| a.1 == b.1);
    found.into_iter().map(|(_, id)| id).collect()
}

fn client_version(client_root: &Path) -> Option<String> {
    client_versions(client_root).last().cloned()
}

fn client_version_label(client_root: &Path) -> Option<String> {
    let versions = client_versions(client_root);
    let has_1201 = versions.iter().any(|version| version == "1.20.1");
    let has_121 = versions.iter().any(|version| version.starts_with("1.21"));
    if has_1201 && has_121 {
        Some("1.20.1 / 1.21".to_string())
    } else {
        versions.last().cloned()
    }
}

fn backup_file(client_root: &Path, file_path: &Path, bucket: &str) {
    if !file_path.is_file() {
        return;
    }
    let Ok(raw) = fs::read(file_path) else {
        return;
    };
    let name = file_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let backup_path = client_root
        .join("heypixel")
        .join("rpc-backups")
        .join(bucket)
        .join(format!("{}-{name}", sha256_hex(&raw)));
    if !backup_path.exists() {
        if let Some(parent) = backup_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&backup_path, raw);
    }
}

fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = path.with_file_name(format!(".rpc-{nanos}.tmp"));
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path)
}

fn sha256_hex(data: &[u8]) -> String {
    let hash = Sha256::digest(data);
    let mut s = String::with_capacity(64);
    for b in hash {
        use std::fmt::Write;
        let _ = write!(s, "{b:02x}");
    }
    s
}
