use anyhow::{anyhow, Context, Result};
use memmap2::Mmap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::ops::Range;

const FOOTER_MAGIC: &[u8; 8] = b"STTMODL1";
const FOOTER_SIZE: u64 = 16;

pub struct PackagedModel {
    mmap: Mmap,
    range: Range<usize>,
}

impl PackagedModel {
    pub fn bytes(&self) -> &[u8] {
        &self.mmap[self.range.clone()]
    }
}

pub fn load_from_current_executable() -> Result<PackagedModel> {
    let exe_path = std::env::current_exe().context("resolve current executable path")?;
    let mut file = File::open(&exe_path)
        .with_context(|| format!("open executable {}", exe_path.display()))?;

    let file_len = file
        .metadata()
        .with_context(|| format!("stat executable {}", exe_path.display()))?
        .len();

    if file_len < FOOTER_SIZE {
        return Err(anyhow!("executable has no packaged model footer"));
    }

    file.seek(SeekFrom::End(-(FOOTER_SIZE as i64)))?;
    let mut footer = [0u8; FOOTER_SIZE as usize];
    file.read_exact(&mut footer)?;

    if &footer[0..8] != FOOTER_MAGIC {
        return Err(anyhow!("packaged model footer magic not found"));
    }

    let model_len = u64::from_le_bytes(footer[8..16].try_into().expect("u64"));
    if model_len == 0 || model_len > file_len.saturating_sub(FOOTER_SIZE) {
        return Err(anyhow!("invalid packaged model length in footer"));
    }

    let model_start = file_len - FOOTER_SIZE - model_len;
    let model_end = file_len - FOOTER_SIZE;

    let mmap = unsafe { Mmap::map(&file) }.context("mmap executable")?;
    Ok(PackagedModel {
        mmap,
        range: model_start as usize..model_end as usize,
    })
}
