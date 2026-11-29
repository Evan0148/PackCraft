use std::collections::{HashMap, HashSet};
use serde_json::Value;

use crate::error::{RpcError, RpcResult};
use crate::imaging::RgbaImage;
use super::{OutputEntry, PackSource};

/// 基于 PackSource 的轻量级可读写内存工作区（零磁盘临时文件）。
pub struct PackWorkspace<'a> {
    source: Option<&'a dyn PackSource>,
    written: HashMap<String, Vec<u8>>,
    copied_from_input: HashMap<String, String>,
    deleted: HashSet<String>,
    source_paths: HashSet<String>,
    lower_index: HashMap<String, String>,
    pub record_backups: bool,
}

impl<'a> PackWorkspace<'a> {
    pub fn new(
        source: Option<&'a dyn PackSource>,
        initial_replacements: Option<&HashMap<String, Vec<u8>>>,
        initial_additions: Option<&[OutputEntry]>,
        initial_deletions: Option<&HashSet<String>>,
        initial_copies: Option<&HashMap<String, String>>,
        record_backups: bool,
    ) -> Self {
        let mut ws = Self {
            source,
            written: HashMap::new(),
            copied_from_input: HashMap::new(),
            deleted: HashSet::new(),
            source_paths: HashSet::new(),
            lower_index: HashMap::new(),
            record_backups,
        };

        if let Some(src) = source {
            for e in src.entries() {
                ws.lower_index.insert(e.path.to_ascii_lowercase(), e.path.clone());
                ws.source_paths.insert(e.path);
            }
        }
        if let Some(dels) = initial_deletions {
            for d in dels {
                ws.deleted.insert(Self::norm(d));
            }
        }
        if let Some(repls) = initial_replacements {
            for (k, v) in repls {
                ws.write_bytes(k, v.clone(), false);
            }
        }
        if let Some(copies) = initial_copies {
            for (dst, src) in copies {
                ws.copy_from_source(src, dst);
            }
        }
        if let Some(adds) = initial_additions {
            for add in adds {
                match add {
                    OutputEntry::Bytes { path, data } => {
                        ws.write_bytes(path, data.clone(), false);
                    }
                    OutputEntry::CopyFromInput { path, source_path } => {
                        ws.copy_from_source(source_path, path);
                    }
                }
            }
        }
        ws
    }

    pub fn norm(path: &str) -> String {
        path.replace('\\', "/").trim_start_matches('/').to_string()
    }

    pub fn exists(&self, path: &str) -> bool {
        let p = Self::norm(path);
        self.written.contains_key(&p)
            || self.copied_from_input.contains_key(&p)
            || (!self.deleted.contains(&p) && self.source_paths.contains(&p))
    }

    pub fn try_resolve_case_insensitive(&self, path: &str) -> Option<String> {
        let p = Self::norm(path);
        if self.exists(&p) {
            return Some(p);
        }
        if let Some(cand) = self.lower_index.get(&p.to_ascii_lowercase())
            && self.exists(cand)
        {
            return Some(cand.clone());
        }
        None
    }

    pub fn list_files(&self, prefix: Option<&str>, extension: Option<&str>) -> Vec<String> {
        let norm_prefix = prefix.map(Self::norm);
        let ext_lower = extension.map(|e| e.to_ascii_lowercase());
        let matches = |p: &str| {
            let ok_prefix = norm_prefix
                .as_deref()
                .is_none_or(|pref| p.starts_with(pref));
            let ok_ext = ext_lower
                .as_deref()
                .is_none_or(|ext| p.to_ascii_lowercase().ends_with(ext));
            ok_prefix && ok_ext
        };

        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for k in self.written.keys() {
            if matches(k) && seen.insert(k.clone()) {
                out.push(k.clone());
            }
        }
        for k in self.copied_from_input.keys() {
            if matches(k) && seen.insert(k.clone()) {
                out.push(k.clone());
            }
        }
        for k in &self.source_paths {
            if !self.deleted.contains(k) && matches(k) && seen.insert(k.clone()) {
                out.push(k.clone());
            }
        }
        out
    }

    pub fn read_bytes(&self, path: &str) -> RpcResult<Vec<u8>> {
        let p = Self::norm(path);
        if let Some(data) = self.written.get(&p) {
            return Ok(data.clone());
        }
        if let Some(src_path) = self.copied_from_input.get(&p)
            && let Some(src) = self.source
        {
            return src.read_entry(src_path);
        }
        if self.deleted.contains(&p) || !self.source_paths.contains(&p) {
            return Err(RpcError::FileNotFound(format!("工作区中不存在文件：{p}")));
        }
        let Some(src) = self.source else {
            return Err(RpcError::FileNotFound(format!("工作区中不存在文件：{p}")));
        };
        src.read_entry(&p)
    }

    pub fn read_text(&self, path: &str) -> RpcResult<String> {
        let bytes = self.read_bytes(path)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    pub fn try_parse_json(&self, path: &str) -> Option<Value> {
        if !self.exists(path) {
            return None;
        }
        let raw = self.read_bytes(path).ok()?;
        parse_json_lenient(&raw)
    }

    pub fn write_bytes(&mut self, path: &str, data: Vec<u8>, backup: bool) {
        let p = Self::norm(path);
        if backup && self.record_backups && self.exists(&p) && !p.starts_with("rpc/") {
            if let Ok(prev) = self.read_bytes(&p)
                && prev.as_slice() != data.as_slice()
            {
                let backup_path = format!("rpc/original-assets/{p}");
                if !self.exists(&backup_path) {
                    self.write_bytes(&backup_path, prev, false);
                }
            }
        }
        self.deleted.remove(&p);
        self.copied_from_input.remove(&p);
        self.lower_index.insert(p.to_ascii_lowercase(), p.clone());
        self.written.insert(p, data);
    }

    pub fn write_text(&mut self, path: &str, text: impl AsRef<str>, backup: bool) {
        self.write_bytes(path, text.as_ref().as_bytes().to_vec(), backup);
    }

    pub fn write_json(&mut self, path: &str, value: &Value, indented: bool, backup: bool) {
        let json = if indented {
            serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".to_string())
        } else {
            serde_json::to_string(value).unwrap_or_else(|_| "{}".to_string())
        };
        self.write_text(path, format!("{json}\n"), backup);
    }

    pub fn copy_from_source(&mut self, source_path: &str, destination_path: &str) {
        let src = Self::norm(source_path);
        let dst = Self::norm(destination_path);
        self.deleted.remove(&dst);
        self.written.remove(&dst);
        self.lower_index.insert(dst.to_ascii_lowercase(), dst.clone());
        self.copied_from_input.insert(dst, src);
    }

    pub fn copy(&mut self, from_path: &str, to_path: &str, backup: bool) {
        let from = Self::norm(from_path);
        let to = Self::norm(to_path);
        if from == to {
            return;
        }
        if let Some(bytes) = self.written.get(&from).cloned() {
            self.write_bytes(&to, bytes, backup);
        } else if let Some(orig_src) = self.copied_from_input.get(&from).cloned() {
            self.copy_from_source(&orig_src, &to);
        } else if self.source_paths.contains(&from) {
            self.copy_from_source(&from, &to);
        }
    }

    pub fn delete(&mut self, path: &str, backup: bool) {
        let p = Self::norm(path);
        if backup && self.record_backups && self.exists(&p) && !p.starts_with("rpc/") {
            if let Ok(prev) = self.read_bytes(&p) {
                let backup_path = format!("rpc/original-assets/{p}");
                if !self.exists(&backup_path) {
                    self.write_bytes(&backup_path, prev, false);
                }
            }
        }
        self.written.remove(&p);
        self.copied_from_input.remove(&p);
        self.deleted.insert(p);
    }

    pub fn try_open_image(&self, path: &str) -> Option<RgbaImage> {
        if !self.exists(path) {
            return None;
        }
        let bytes = self.read_bytes(path).ok()?;
        RgbaImage::try_decode(&bytes).map(|(img, _, _)| img)
    }

    pub fn write_png(&mut self, path: &str, image: &RgbaImage, backup: bool) {
        self.write_bytes(path, image.to_png_bytes(false), backup);
    }

    pub fn export_to(
        &self,
        replacements: &mut HashMap<String, Vec<u8>>,
        additions: &mut Vec<OutputEntry>,
        deletions: &mut HashSet<String>,
        copy_aliases: &mut HashMap<String, String>,
    ) {
        replacements.clear();
        additions.clear();
        deletions.clear();
        copy_aliases.clear();

        for del in &self.deleted {
            if self.source_paths.contains(del) {
                deletions.insert(del.clone());
            }
        }
        for (path, data) in &self.written {
            if self.source_paths.contains(path) && !self.deleted.contains(path) {
                replacements.insert(path.clone(), data.clone());
            } else {
                additions.push(OutputEntry::Bytes {
                    path: path.clone(),
                    data: data.clone(),
                });
            }
        }
        for (dst, src) in &self.copied_from_input {
            copy_aliases.insert(dst.clone(), src.clone());
            additions.push(OutputEntry::CopyFromInput {
                path: dst.clone(),
                source_path: src.clone(),
            });
        }
    }
}

pub fn parse_json_lenient(raw: &[u8]) -> Option<Value> {
    let trimmed = if raw.starts_with(&[0xEF, 0xBB, 0xBF]) {
        &raw[3..]
    } else {
        raw
    };
    if let Ok(v) = serde_json::from_slice::<Value>(trimmed) {
        return Some(v);
    }
    let text = std::str::from_utf8(trimmed).ok()?;
    let cleaned = strip_json_comments_and_trailing_commas(text);
    serde_json::from_str(&cleaned).ok()
}

fn strip_json_comments_and_trailing_commas(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut no_comments = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    let mut in_str = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            no_comments.push(b);
            if b == b'\\' && i + 1 < bytes.len() {
                no_comments.push(bytes[i + 1]);
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            i += 1;
        } else if b == b'"' {
            in_str = true;
            no_comments.push(b);
            i += 1;
        } else if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
        } else {
            no_comments.push(b);
            i += 1;
        }
    }

    // Strip trailing commas before ] or }
    let mut out = Vec::with_capacity(no_comments.len());
    let mut j = 0usize;
    in_str = false;
    while j < no_comments.len() {
        let b = no_comments[j];
        if in_str {
            out.push(b);
            if b == b'\\' && j + 1 < no_comments.len() {
                out.push(no_comments[j + 1]);
                j += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            j += 1;
        } else if b == b'"' {
            in_str = true;
            out.push(b);
            j += 1;
        } else if b == b',' {
            let mut k = j + 1;
            while k < no_comments.len() && no_comments[k].is_ascii_whitespace() {
                k += 1;
            }
            if k < no_comments.len() && (no_comments[k] == b'}' || no_comments[k] == b']') {
                j += 1;
                continue;
            }
            out.push(b);
            j += 1;
        } else {
            out.push(b);
            j += 1;
        }
    }

    String::from_utf8(out).unwrap_or_default()
}
