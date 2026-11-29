use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

use crate::error::{CancellationToken, RpcError, RpcResult};
use super::PackSource;

#[derive(Debug, Clone)]
pub enum OutputEntry {
    CopyFromInput { path: String, source_path: String },
    Bytes { path: String, data: Vec<u8> },
}

impl OutputEntry {
    pub fn path(&self) -> &str {
        match self {
            OutputEntry::CopyFromInput { path, .. } => path,
            OutputEntry::Bytes { path, .. } => path,
        }
    }
}

pub struct PackWriter;

impl PackWriter {
    pub fn write(
        source: &dyn PackSource,
        plan: Vec<OutputEntry>,
        output_path: impl AsRef<Path>,
        ct: &CancellationToken,
    ) -> RpcResult<()> {
        let mut seen = HashSet::new();
        let mut ordered = Vec::with_capacity(plan.len());
        for entry in plan {
            if seen.insert(entry.path().to_string()) {
                ordered.push(entry);
            }
        }
        ordered.sort_by(|a, b| a.path().cmp(b.path()));

        let out_path = output_path.as_ref();
        if let Some(parent) = out_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }

        let tmp_path = out_path.with_extension(
            out_path
                .extension()
                .map(|e| format!("{}.tmp", e.to_string_lossy()))
                .unwrap_or_else(|| "tmp".to_string()),
        );

        Self::write_stage(source, ordered, &tmp_path, ct)?;
        if let Err(e) = Self::commit_stage(&tmp_path, out_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(e);
        }
        Ok(())
    }

    pub fn write_stage(
        source: &dyn PackSource,
        plan: Vec<OutputEntry>,
        stage_path: impl AsRef<Path>,
        ct: &CancellationToken,
    ) -> RpcResult<()> {
        let mut seen = HashSet::new();
        let mut ordered = Vec::with_capacity(plan.len());
        for entry in plan {
            if seen.insert(entry.path().to_string()) {
                ordered.push(entry);
            }
        }
        ordered.sort_by(|a, b| a.path().cmp(b.path()));

        let stage = stage_path.as_ref();
        if let Some(parent) = stage.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }

        let fixed_dt = DateTime::from_date_and_time(1980, 1, 1, 0, 0, 0).unwrap_or_default();
        let file_opts = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(6))
            .last_modified_time(fixed_dt);

        let write_res: RpcResult<()> = (|| {
            let file = File::create(stage)?;
            let mut zip = ZipWriter::new(BufWriter::new(file));
            for entry in ordered {
                ct.check()?;
                zip.start_file(entry.path(), file_opts)?;
                match entry {
                    OutputEntry::CopyFromInput { source_path, .. } => {
                        let bytes = source.read_entry(&source_path)?;
                        zip.write_all(&bytes)?;
                    }
                    OutputEntry::Bytes { data, .. } => {
                        zip.write_all(&data)?;
                    }
                }
            }
            zip.finish()?;
            Ok(())
        })();

        if let Err(e) = write_res {
            let _ = fs::remove_file(stage);
            return Err(e);
        }
        if let Err(e) = ct.check() {
            let _ = fs::remove_file(stage);
            return Err(e);
        }
        Ok(())
    }

    pub fn commit_stage(stage_path: impl AsRef<Path>, output_path: impl AsRef<Path>) -> RpcResult<()> {
        let stage = stage_path.as_ref();
        let out_path = output_path.as_ref();
        if let Some(parent) = out_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        if out_path.exists() {
            fs::remove_file(out_path)?;
        }
        fs::rename(stage, out_path)?;
        Ok(())
    }

    pub fn read_entry(zip_path: impl AsRef<Path>, entry_path: &str) -> RpcResult<Vec<u8>> {
        let file = File::open(zip_path.as_ref())?;
        let mut archive = ZipArchive::new(file)?;
        let norm = entry_path.replace('\\', "/");
        let mut entry = archive
            .by_name(&norm)
            .map_err(|_| RpcError::FileNotFound(format!("zip 中不存在条目 {entry_path}")))?;
        let mut buf = Vec::with_capacity(entry.size() as usize);
        std::io::Read::read_to_end(&mut entry, &mut buf)?;
        Ok(buf)
    }

    pub fn has_entry(zip_path: impl AsRef<Path>, entry_path: &str) -> bool {
        let Ok(file) = File::open(zip_path.as_ref()) else {
            return false;
        };
        let Ok(mut archive) = ZipArchive::new(file) else {
            return false;
        };
        let norm = entry_path.replace('\\', "/");
        let exists = archive.by_name(&norm).is_ok();
        exists
    }

    pub fn list_entries(zip_path: impl AsRef<Path>) -> RpcResult<Vec<String>> {
        let file = File::open(zip_path.as_ref())?;
        let mut archive = ZipArchive::new(file)?;
        let mut list = Vec::with_capacity(archive.len());
        for i in 0..archive.len() {
            let e = archive.by_index_raw(i)?;
            if e.size() > 0 || !e.name().ends_with('/') {
                let norm = e.name().replace('\\', "/");
                if !norm.is_empty() {
                    list.push(norm);
                }
            }
        }
        Ok(list)
    }

    pub fn read_entry_text(zip_path: impl AsRef<Path>, entry_path: &str) -> RpcResult<String> {
        let bytes = Self::read_entry(zip_path, entry_path)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

