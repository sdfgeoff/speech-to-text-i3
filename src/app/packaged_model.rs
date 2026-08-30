use anyhow::{Context, Result, anyhow, bail};
use memmap2::Mmap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::{Component, Path, PathBuf};

const LEGACY_FOOTER_MAGIC: &[u8; 8] = b"STTMODL1";
const PAYLOAD_FOOTER_MAGIC: &[u8; 8] = b"STTPAYL2";
const LEGACY_FOOTER_SIZE: u64 = 16;
const PAYLOAD_FOOTER_SIZE: u64 = 24;
const DIR_ARCHIVE_MAGIC: &[u8; 8] = b"STTDIR1\0";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayloadKind {
    RawModel,
    DirectoryArchive,
}

pub struct PackagedPayload {
    mmap: Mmap,
    range: Range<usize>,
    kind: PayloadKind,
}

impl PackagedPayload {
    pub fn bytes(&self) -> &[u8] {
        &self.mmap[self.range.clone()]
    }

    pub fn kind(&self) -> PayloadKind {
        self.kind
    }

    pub fn extract_directory(&self, state_dir: &Path) -> Result<PathBuf> {
        if self.kind != PayloadKind::DirectoryArchive {
            bail!("packaged payload is not a directory archive");
        }

        let hash = fnv1a64(self.bytes());
        let out_dir = state_dir
            .join("models")
            .join(format!("payload-{hash:016x}"));
        let marker = out_dir.join(".speech-to-text-extracted");
        if marker.exists() {
            return Ok(out_dir);
        }

        fs::create_dir_all(&out_dir)
            .with_context(|| format!("create model extract dir {}", out_dir.display()))?;
        extract_custom_dir_archive(self.bytes(), &out_dir)?;
        fs::write(&marker, format!("{hash:016x}\n"))
            .with_context(|| format!("write extraction marker {}", marker.display()))?;
        Ok(out_dir)
    }
}

pub fn load_from_current_executable() -> Result<PackagedPayload> {
    let exe_path = std::env::current_exe().context("resolve current executable path")?;
    let mut file =
        File::open(&exe_path).with_context(|| format!("open executable {}", exe_path.display()))?;

    let file_len = file
        .metadata()
        .with_context(|| format!("stat executable {}", exe_path.display()))?
        .len();

    let (payload_len, kind, footer_size) = read_payload_footer(&mut file, file_len)?;
    if payload_len == 0 || payload_len > file_len.saturating_sub(footer_size) {
        return Err(anyhow!("invalid packaged payload length in footer"));
    }

    let payload_start = file_len - footer_size - payload_len;
    let payload_end = file_len - footer_size;

    let mmap = unsafe { Mmap::map(&file) }.context("mmap executable")?;
    Ok(PackagedPayload {
        mmap,
        range: payload_start as usize..payload_end as usize,
        kind,
    })
}

fn read_payload_footer(file: &mut File, file_len: u64) -> Result<(u64, PayloadKind, u64)> {
    if file_len >= PAYLOAD_FOOTER_SIZE {
        file.seek(SeekFrom::End(-(PAYLOAD_FOOTER_SIZE as i64)))?;
        let mut footer = [0u8; PAYLOAD_FOOTER_SIZE as usize];
        file.read_exact(&mut footer)?;
        if &footer[0..8] == PAYLOAD_FOOTER_MAGIC {
            let kind = match footer[8] {
                1 => PayloadKind::RawModel,
                2 => PayloadKind::DirectoryArchive,
                other => bail!("unknown packaged payload kind {other}"),
            };
            let payload_len = u64::from_le_bytes(footer[16..24].try_into().expect("u64"));
            return Ok((payload_len, kind, PAYLOAD_FOOTER_SIZE));
        }
    }

    if file_len >= LEGACY_FOOTER_SIZE {
        file.seek(SeekFrom::End(-(LEGACY_FOOTER_SIZE as i64)))?;
        let mut footer = [0u8; LEGACY_FOOTER_SIZE as usize];
        file.read_exact(&mut footer)?;
        if &footer[0..8] == LEGACY_FOOTER_MAGIC {
            let payload_len = u64::from_le_bytes(footer[8..16].try_into().expect("u64"));
            return Ok((payload_len, PayloadKind::RawModel, LEGACY_FOOTER_SIZE));
        }
    }

    Err(anyhow!("packaged payload footer magic not found"))
}

fn extract_custom_dir_archive(bytes: &[u8], out_dir: &Path) -> Result<()> {
    if bytes.len() < DIR_ARCHIVE_MAGIC.len() || &bytes[0..8] != DIR_ARCHIVE_MAGIC {
        bail!("directory archive magic not found");
    }

    let mut offset = DIR_ARCHIVE_MAGIC.len();
    while offset < bytes.len() {
        let path_len = read_u32(bytes, &mut offset)? as usize;
        let file_len = read_u64(bytes, &mut offset)? as usize;
        if path_len == 0 {
            bail!("archive contains empty path");
        }
        if offset + path_len + file_len > bytes.len() {
            bail!("archive entry extends past payload end");
        }

        let rel_path = std::str::from_utf8(&bytes[offset..offset + path_len])
            .context("archive path is not utf-8")?;
        offset += path_len;
        let safe_rel = sanitize_relative_path(rel_path)?;
        let file_path = out_dir.join(safe_rel);
        if let Some(parent) = file_path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("create directory {}", parent.display()))?;
        }
        fs::write(&file_path, &bytes[offset..offset + file_len])
            .with_context(|| format!("write extracted model file {}", file_path.display()))?;
        offset += file_len;
    }

    Ok(())
}

fn read_u32(bytes: &[u8], offset: &mut usize) -> Result<u32> {
    if *offset + 4 > bytes.len() {
        bail!("unexpected end of archive while reading u32");
    }
    let value = u32::from_le_bytes(bytes[*offset..*offset + 4].try_into().expect("u32"));
    *offset += 4;
    Ok(value)
}

fn read_u64(bytes: &[u8], offset: &mut usize) -> Result<u64> {
    if *offset + 8 > bytes.len() {
        bail!("unexpected end of archive while reading u64");
    }
    let value = u64::from_le_bytes(bytes[*offset..*offset + 8].try_into().expect("u64"));
    *offset += 8;
    Ok(value)
}

fn sanitize_relative_path(path: &str) -> Result<PathBuf> {
    let candidate = Path::new(path);
    if candidate.is_absolute() {
        bail!("archive path is absolute: {path}");
    }

    let mut out = PathBuf::new();
    for component in candidate.components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!("archive path escapes extract dir: {path}");
            }
        }
    }
    if out.as_os_str().is_empty() {
        bail!("archive path is empty after sanitization");
    }
    Ok(out)
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for b in bytes {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_custom_directory_archive() {
        let archive = archive_bytes(&[
            ("config.json", b"{}".as_slice()),
            ("sub/model.onnx", b"onnx"),
        ]);
        let temp = tempfile::tempdir().expect("tempdir");

        extract_custom_dir_archive(&archive, temp.path()).expect("extract archive");

        assert_eq!(
            fs::read_to_string(temp.path().join("config.json")).expect("config"),
            "{}"
        );
        assert_eq!(
            fs::read(temp.path().join("sub/model.onnx")).expect("model"),
            b"onnx"
        );
    }

    #[test]
    fn rejects_archive_path_traversal() {
        let archive = archive_bytes(&[("../escape", b"bad".as_slice())]);
        let temp = tempfile::tempdir().expect("tempdir");

        assert!(extract_custom_dir_archive(&archive, temp.path()).is_err());
    }

    fn archive_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = DIR_ARCHIVE_MAGIC.to_vec();
        for (path, data) in entries {
            out.extend_from_slice(&(path.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u64).to_le_bytes());
            out.extend_from_slice(path.as_bytes());
            out.extend_from_slice(data);
        }
        out
    }
}
