use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufReader, Cursor, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use zip::ZipArchive;

use crate::error::{RpcError, RpcResult};

#[derive(Debug, Clone)]
pub struct PackEntry {
    pub path: String,
    pub length: u64,
}

pub trait PackSource: Send + Sync {
    fn root_prefix(&self) -> &str;
    fn is_rar(&self) -> bool {
        false
    }
    fn entries(&self) -> Vec<PackEntry>;
    fn exists(&self, relative_path: &str) -> bool;
    fn read_entry(&self, relative_path: &str) -> RpcResult<Vec<u8>>;
    fn read_bytes(&self, relative_path: &str) -> RpcResult<Vec<u8>> {
        self.read_entry(relative_path)
    }
    fn read_text(&self, relative_path: &str) -> RpcResult<String> {
        let bytes = self.read_entry(relative_path)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

pub struct EmptyPackSource;

impl PackSource for EmptyPackSource {
    fn root_prefix(&self) -> &str {
        ""
    }
    fn entries(&self) -> Vec<PackEntry> {
        Vec::new()
    }
    fn exists(&self, _relative_path: &str) -> bool {
        false
    }
    fn read_entry(&self, relative_path: &str) -> RpcResult<Vec<u8>> {
        Err(RpcError::FileNotFound(relative_path.to_string()))
    }
}

pub struct PackSourceFactory;

impl PackSourceFactory {
    const RAR4_MAGIC: [u8; 7] = [0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x00];
    const RAR5_MAGIC: [u8; 8] = [0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x01, 0x00];

    pub fn is_rar_signature(file_path: impl AsRef<Path>) -> bool {
        let Ok(mut f) = File::open(file_path.as_ref()) else {
            return false;
        };
        let mut header = [0u8; 8];
        let Ok(n) = f.read(&mut header) else {
            return false;
        };
        n >= 7 && (header[..7] == Self::RAR4_MAGIC || (n >= 8 && header[..8] == Self::RAR5_MAGIC))
    }

    pub fn open(path: impl AsRef<Path>) -> RpcResult<Box<dyn PackSource>> {
        let p = path.as_ref();
        if p.is_dir() {
            return Ok(Box::new(DirectoryPackSource::open(p)?));
        }
        if !p.exists() {
            return Err(RpcError::FileNotFound(format!(
                "输入路径不存在：{}",
                p.display()
            )));
        }
        let has_rar_ext = p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("rar"));
        if Self::is_rar_signature(p) || has_rar_ext {
            if let Ok(rar) = RarPackSource::open(p) {
                return Ok(Box::new(rar));
            }
            if Self::is_rar_signature(p) {
                return Err(RpcError::InvalidPack(format!(
                    "无法打开 RAR 压缩包：{}",
                    p.display()
                )));
            }
        }
        Ok(Box::new(ZipPackSource::open_file(p)?))
    }

    /// 过滤 macOS AppleDouble 元数据（._*）及 `__MACOSX/` 垃圾目录。
    pub(crate) fn is_ignored_metadata_path(normalized_path: &str) -> bool {
        if normalized_path.is_empty() {
            return true;
        }
        let parts: Vec<&str> = normalized_path.split('/').collect();
        for (idx, seg) in parts.iter().enumerate() {
            if seg.eq_ignore_ascii_case("__MACOSX") {
                return true;
            }
            if idx + 1 == parts.len() && seg.starts_with("._") {
                return true;
            }
        }
        false
    }
}

trait ReadSeek: Read + Seek + Send {}
impl<T: Read + Seek + Send> ReadSeek for T {}

pub struct ZipPackSource {
    archive: Mutex<ZipArchive<Box<dyn ReadSeek>>>,
    by_path: HashMap<String, (usize, u64)>,
    ordered_paths: Vec<String>,
    root_prefix: String,
}

impl ZipPackSource {
    pub fn open_file(path: impl AsRef<Path>) -> RpcResult<Self> {
        let f = File::open(path.as_ref())?;
        let reader: Box<dyn ReadSeek> = Box::new(BufReader::new(f));
        Self::from_reader(reader)
    }

    pub fn from_bytes(bytes: Vec<u8>) -> RpcResult<Self> {
        let reader: Box<dyn ReadSeek> = Box::new(Cursor::new(bytes));
        Self::from_reader(reader)
    }

    fn from_reader(reader: Box<dyn ReadSeek>) -> RpcResult<Self> {
        let mut archive = ZipArchive::new(reader)?;
        let mut by_path = HashMap::new();
        let mut ordered_paths = Vec::new();
        for i in 0..archive.len() {
            let entry = archive.by_index_raw(i)?;
            let name = entry.name();
            if name.ends_with('/') && entry.size() == 0 {
                continue;
            }
            let normalized = name.replace('\\', "/").trim_start_matches('/').to_string();
            if PackSourceFactory::is_ignored_metadata_path(&normalized) {
                continue;
            }
            if !by_path.contains_key(&normalized) {
                ordered_paths.push(normalized.clone());
            }
            by_path.insert(normalized, (i, entry.size()));
        }
        let root_prefix = PackRootDetector::detect(&ordered_paths)?;
        Ok(Self {
            archive: Mutex::new(archive),
            by_path,
            ordered_paths,
            root_prefix,
        })
    }

    fn full(&self, relative: &str) -> String {
        if self.root_prefix.is_empty() {
            relative.to_string()
        } else {
            format!("{}{}", self.root_prefix, relative)
        }
    }
}

impl PackSource for ZipPackSource {
    fn root_prefix(&self) -> &str {
        &self.root_prefix
    }

    fn entries(&self) -> Vec<PackEntry> {
        let mut out = Vec::with_capacity(self.ordered_paths.len());
        for full in &self.ordered_paths {
            let len = self.by_path[full].1;
            if self.root_prefix.is_empty() {
                out.push(PackEntry {
                    path: full.clone(),
                    length: len,
                });
            } else if let Some(rel) = full.strip_prefix(&self.root_prefix) {
                out.push(PackEntry {
                    path: rel.to_string(),
                    length: len,
                });
            }
        }
        out
    }

    fn exists(&self, relative_path: &str) -> bool {
        self.by_path.contains_key(&self.full(relative_path))
    }

    fn read_entry(&self, relative_path: &str) -> RpcResult<Vec<u8>> {
        let full = self.full(relative_path);
        let &(idx, size) = self
            .by_path
            .get(&full)
            .ok_or_else(|| RpcError::FileNotFound(relative_path.to_string()))?;
        let mut archive = self
            .archive
            .lock()
            .map_err(|_| RpcError::InvalidOperation("zip 锁中毒".to_string()))?;
        let mut file = archive.by_index(idx)?;
        let mut buf = Vec::with_capacity(size as usize);
        file.read_to_end(&mut buf)?;
        Ok(buf)
    }
}

pub struct RarPackSource {
    entries: HashMap<String, Vec<u8>>,
    ordered_paths: Vec<String>,
    root_prefix: String,
}

impl RarPackSource {
    pub fn open(path: impl AsRef<Path>) -> RpcResult<Self> {
        let archive = unrar::Archive::new(path.as_ref())
            .open_for_processing()
            .map_err(|e| RpcError::InvalidPack(format!("无法打开 RAR 压缩包: {e}")))?;

        let mut entries = HashMap::new();
        let mut ordered_paths = Vec::new();
        let mut cursor = archive;
        loop {
            match cursor.read_header() {
                Ok(Some(header)) => {
                    let is_dir = header.entry().is_directory();
                    let raw_name = header.entry().filename.to_string_lossy().to_string();
                    let normalized = raw_name
                        .replace('\\', "/")
                        .trim_start_matches('/')
                        .to_string();
                    if is_dir || PackSourceFactory::is_ignored_metadata_path(&normalized) {
                        cursor = header
                            .skip()
                            .map_err(|e| RpcError::InvalidPack(format!("RAR 读取失败: {e}")))?;
                    } else {
                        let (data, next) = header
                            .read()
                            .map_err(|e| RpcError::InvalidPack(format!("RAR 解压失败: {e}")))?;
                        if !entries.contains_key(&normalized) {
                            ordered_paths.push(normalized.clone());
                        }
                        entries.insert(normalized, data);
                        cursor = next;
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    return Err(RpcError::InvalidPack(format!("RAR 解析失败: {e}")));
                }
            }
        }

        let root_prefix = PackRootDetector::detect(&ordered_paths)?;
        Ok(Self {
            entries,
            ordered_paths,
            root_prefix,
        })
    }

    fn full(&self, relative: &str) -> String {
        if self.root_prefix.is_empty() {
            relative.to_string()
        } else {
            format!("{}{}", self.root_prefix, relative)
        }
    }
}

impl PackSource for RarPackSource {
    fn root_prefix(&self) -> &str {
        &self.root_prefix
    }

    fn is_rar(&self) -> bool {
        true
    }

    fn entries(&self) -> Vec<PackEntry> {
        let mut out = Vec::with_capacity(self.ordered_paths.len());
        for full in &self.ordered_paths {
            let len = self.entries[full].len() as u64;
            if self.root_prefix.is_empty() {
                out.push(PackEntry {
                    path: full.clone(),
                    length: len,
                });
            } else if let Some(rel) = full.strip_prefix(&self.root_prefix) {
                out.push(PackEntry {
                    path: rel.to_string(),
                    length: len,
                });
            }
        }
        out
    }

    fn exists(&self, relative_path: &str) -> bool {
        self.entries.contains_key(&self.full(relative_path))
    }

    fn read_entry(&self, relative_path: &str) -> RpcResult<Vec<u8>> {
        let full = self.full(relative_path);
        self.entries
            .get(&full)
            .cloned()
            .ok_or_else(|| RpcError::FileNotFound(relative_path.to_string()))
    }
}

pub struct DirectoryPackSource {
    base_dir: PathBuf,
    root_prefix: String,
    ordered_paths: Vec<String>,
}

impl DirectoryPackSource {
    pub fn open(path: impl AsRef<Path>) -> RpcResult<Self> {
        let base_dir = fs::canonicalize(path.as_ref()).unwrap_or_else(|_| path.as_ref().to_path_buf());
        let mut all_paths = Vec::new();
        collect_dir_files(&base_dir, &base_dir, &mut all_paths)?;
        all_paths.sort();
        let root_prefix = PackRootDetector::detect(&all_paths)?;
        Ok(Self {
            base_dir,
            root_prefix,
            ordered_paths: all_paths,
        })
    }

    fn physical(&self, relative: &str) -> PathBuf {
        let logical = if self.root_prefix.is_empty() {
            relative.to_string()
        } else {
            format!("{}{}", self.root_prefix, relative)
        };
        let mut p = self.base_dir.clone();
        for seg in logical.split('/') {
            if !seg.is_empty() {
                p.push(seg);
            }
        }
        p
    }
}

fn collect_dir_files(root: &Path, cur: &Path, out: &mut Vec<String>) -> RpcResult<()> {
    for entry in fs::read_dir(cur)? {
        let entry = entry?;
        let p = entry.path();
        if p.is_dir() {
            collect_dir_files(root, &p, out)?;
        } else if p.is_file() {
            let rel = p
                .strip_prefix(root)
                .map_err(|e| RpcError::InvalidOperation(e.to_string()))?
                .to_string_lossy()
                .replace('\\', "/");
            if !PackSourceFactory::is_ignored_metadata_path(&rel) {
                out.push(rel);
            }
        }
    }
    Ok(())
}

impl PackSource for DirectoryPackSource {
    fn root_prefix(&self) -> &str {
        &self.root_prefix
    }

    fn entries(&self) -> Vec<PackEntry> {
        let mut out = Vec::with_capacity(self.ordered_paths.len());
        for full in &self.ordered_paths {
            let rel = if self.root_prefix.is_empty() {
                full.clone()
            } else if let Some(r) = full.strip_prefix(&self.root_prefix) {
                r.to_string()
            } else {
                continue;
            };
            let len = fs::metadata(self.physical(&rel)).map(|m| m.len()).unwrap_or(0);
            out.push(PackEntry { path: rel, length: len });
        }
        out
    }

    fn exists(&self, relative_path: &str) -> bool {
        self.physical(relative_path).is_file()
    }

    fn read_entry(&self, relative_path: &str) -> RpcResult<Vec<u8>> {
        let p = self.physical(relative_path);
        fs::read(&p).map_err(|_| RpcError::FileNotFound(relative_path.to_string()))
    }
}

pub struct PackRootDetector;

impl PackRootDetector {
    /// 探测包根目录前缀（"" 或以 '/' 结尾的目录前缀）。
    pub fn detect(all_paths: &[String]) -> RpcResult<String> {
        let mut best: Option<&str> = None;
        for p in all_paths {
            let lower = p.to_ascii_lowercase();
            let is_mcmeta = lower == "pack.mcmeta" || lower.ends_with("/pack.mcmeta");
            if !is_mcmeta {
                continue;
            }
            let dir = &p[..p.len() - "pack.mcmeta".len()];
            if best.is_none_or(|b| dir.len() < b.len()) {
                best = Some(dir);
            }
        }
        if let Some(b) = best {
            return Ok(b.to_string());
        }

        let mut candidates: Vec<&str> = all_paths
            .iter()
            .filter_map(|p| {
                p.find("assets/minecraft/")
                    .map(|idx| &p[..idx])
            })
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        candidates.sort_by_key(|d| d.len());
        if let Some(first) = candidates.first() {
            return Ok((*first).to_string());
        }

        Err(RpcError::InvalidPack(
            "找不到 pack.mcmeta，也没有 assets/minecraft 目录——这不是一个 Minecraft 资源包。"
                .to_string(),
        ))
    }
}
