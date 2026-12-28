use std::io::{Cursor, Read};
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

#[cfg(not(target_arch = "wasm32"))]
use std::fs;

use unity_asset_binary::{BinaryReader, BundleHeader, Endian};

use crate::diagnostics::error::{AppError, AppResult};

const UNITYFS_SIGNATURE: &str = "UnityFS";
const COMPRESSION_MASK: u32 = 0x3f;
const BLOCKS_AND_DIR_COMBINED: u32 = 0x40;
const BLOCKS_INFO_AT_END: u32 = 0x80;
const BLOCK_INFO_NEEDS_PADDING_AT_START: u32 = 0x200;

#[cfg(not(target_arch = "wasm32"))]
fn invalid_data(message: impl Into<String>) -> AppError {
    AppError::invalid_data(message)
}

#[cfg(target_arch = "wasm32")]
fn invalid_data(message: impl Into<String>) -> AppError {
    AppError::invalid_data_key1("app_error_invalid_data", message.into())
}

#[derive(Clone, Debug)]
pub struct UnityFsEntry {
    pub name: String,
    pub flags: u32,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct UnityFsBundle {
    header: BundleHeader,
    entries: Vec<UnityFsEntry>,
}

#[derive(Clone, Debug)]
struct UnityFsBlockInfo {
    compressed_size: u32,
    uncompressed_size: u32,
    flags: u16,
}

#[derive(Clone, Debug)]
struct UnityFsDirectoryEntry {
    offset: u64,
    size: u64,
    flags: u32,
    name: String,
}

impl UnityFsBundle {
    #[cfg(not(target_arch = "wasm32"))]
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn from_path(path: impl AsRef<Path>) -> AppResult<Self> {
        let path = path.as_ref();
        let bytes = fs::read(path)?;
        Self::from_bytes(&bytes)
    }

    pub fn from_bytes(bytes: &[u8]) -> AppResult<Self> {
        let mut reader = BinaryReader::new(bytes, Endian::Big);
        let header_error = |e| invalid_data(format!("Invalid UnityFS header: {e}"));
        let mut header = BundleHeader::parse(&mut reader).map_err(header_error)?;
        if header.signature != UNITYFS_SIGNATURE {
            return Err(invalid_data(format!(
                "Unsupported unity bundle signature: {}",
                header.signature
            )));
        }

        let total_file_size = usize::try_from(reader.u64().map_err(header_error)?)
            .map_err(|_| invalid_data("UnityFS file size out of range"))?;
        let compressed_blocks_info_size = reader.u32().map_err(header_error)? as usize;
        let uncompressed_blocks_info_size = reader.u32().map_err(header_error)? as usize;
        header.flags = reader.u32().map_err(header_error)?;

        if total_file_size > bytes.len() {
            return Err(invalid_data(format!(
                "UnityFS file truncated: header says {total_file_size} bytes, file has {}",
                bytes.len()
            )));
        }

        if header.aligned_header() {
            reader.align(16).map_err(header_error)?;
        }
        let (blocks_info, data_end) = if header.flags & BLOCKS_INFO_AT_END != 0 {
            let offset = total_file_size
                .checked_sub(compressed_blocks_info_size)
                .ok_or_else(|| invalid_data("Invalid UnityFS blocks info size"))?;
            (&bytes[offset..total_file_size], offset)
        } else {
            let info = reader
                .read_slice(compressed_blocks_info_size)
                .map_err(header_error)?;
            (info, total_file_size)
        };

        // The first data block can be aligned independently of the file header.
        // Use the same revision-aware layout as the SDK's AssetBundle reader.
        if header.padded() {
            reader.align(16).map_err(header_error)?;
        }
        let data = bytes
            .get(reader.position()..data_end)
            .ok_or_else(|| invalid_data("Invalid UnityFS block data range"))?;
        let blocks_info_bytes = decompress_bytes(
            header.flags & COMPRESSION_MASK,
            blocks_info,
            uncompressed_blocks_info_size,
        )?;

        let (block_infos, dir_entries) = parse_blocks_info(&blocks_info_bytes)?;
        let decompressed_data = decompress_data_blocks(data, &block_infos)?;
        let entries = materialize_entries(&decompressed_data, &dir_entries)?;

        Ok(Self { header, entries })
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub fn entry_names(&self) -> Vec<String> {
        self.entries
            .iter()
            .map(|entry| entry.name.clone())
            .collect()
    }

    pub fn read_entry(&self, name: &str) -> AppResult<Vec<u8>> {
        self.entries
            .iter()
            .find(|entry| entry.name == name)
            .map(|entry| entry.data.clone())
            .ok_or_else(|| invalid_data(format!("Bundle entry not found: {name}")))
    }

    pub fn replace_entry(&mut self, name: &str, data: Vec<u8>) -> AppResult<()> {
        let Some(entry) = self.entries.iter_mut().find(|entry| entry.name == name) else {
            return Err(invalid_data(format!("Bundle entry not found: {name}")));
        };
        entry.data = data;
        Ok(())
    }

    pub fn to_bytes(&self) -> AppResult<Vec<u8>> {
        let data_region = build_data_region(&self.entries);
        let data_hash = md5::compute(&data_region);
        let directory_entries = build_directory_entries(&self.entries);

        let mut blocks_info = Vec::new();
        blocks_info.extend_from_slice(&data_hash.0);
        write_u32_be(&mut blocks_info, 1);
        write_u32_be(&mut blocks_info, data_region.len() as u32);
        write_u32_be(&mut blocks_info, data_region.len() as u32);
        write_u16_be(&mut blocks_info, 0);
        write_u32_be(&mut blocks_info, directory_entries.len() as u32);
        for entry in &directory_entries {
            write_u64_be(&mut blocks_info, entry.offset);
            write_u64_be(&mut blocks_info, entry.size);
            write_u32_be(&mut blocks_info, entry.flags);
            write_cstring(&mut blocks_info, &entry.name);
        }

        let header_size = cstring_size(&self.header.signature)
            + 4
            + cstring_size(&self.header.unity_version)
            + cstring_size(&self.header.unity_revision)
            + 8
            + 4
            + 4
            + 4;
        let aligned_header_size = if self.header.aligned_header() {
            align_up(header_size, 16)?
        } else {
            header_size
        };
        let mut flags = BLOCKS_AND_DIR_COMBINED;
        let mut data_start = aligned_header_size + blocks_info.len();
        if self.header.padded() {
            flags |= BLOCK_INFO_NEEDS_PADDING_AT_START;
            data_start = align_up(data_start, 16)?;
        }
        let total_file_size = data_start + data_region.len();

        let mut out = Vec::with_capacity(total_file_size);
        write_cstring(&mut out, &self.header.signature);
        write_u32_be(&mut out, self.header.version);
        write_cstring(&mut out, &self.header.unity_version);
        write_cstring(&mut out, &self.header.unity_revision);
        write_u64_be(&mut out, total_file_size as u64);
        write_u32_be(&mut out, blocks_info.len() as u32);
        write_u32_be(&mut out, blocks_info.len() as u32);
        write_u32_be(&mut out, flags);
        out.resize(aligned_header_size, 0);
        out.extend_from_slice(&blocks_info);
        out.resize(data_start, 0);
        out.extend_from_slice(&data_region);

        Ok(out)
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn write_to_path(&self, path: impl AsRef<Path>) -> AppResult<()> {
        fs::write(path, self.to_bytes()?)?;
        Ok(())
    }
}

fn materialize_entries(
    data_region: &[u8],
    dir_entries: &[UnityFsDirectoryEntry],
) -> AppResult<Vec<UnityFsEntry>> {
    let materialize = |entry: &UnityFsDirectoryEntry| -> AppResult<UnityFsEntry> {
        let start = entry.offset as usize;
        let end = start
            .checked_add(entry.size as usize)
            .ok_or_else(|| invalid_data(format!("Bundle entry size overflow: {}", entry.name)))?;
        if end > data_region.len() {
            return Err(invalid_data(format!(
                "Bundle entry out of range: {}",
                entry.name
            )));
        }
        Ok(UnityFsEntry {
            name: entry.name.clone(),
            flags: entry.flags,
            data: data_region[start..end].to_vec(),
        })
    };

    crate::parallel::try_map_ref(dir_entries, materialize)
}

fn build_data_region(entries: &[UnityFsEntry]) -> Vec<u8> {
    let total_size: usize = entries.iter().map(|entry| entry.data.len()).sum();
    let mut data = Vec::with_capacity(total_size);
    for entry in entries {
        data.extend_from_slice(&entry.data);
    }
    data
}

fn build_directory_entries(entries: &[UnityFsEntry]) -> Vec<UnityFsDirectoryEntry> {
    let mut offset = 0u64;
    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let size = entry.data.len() as u64;
        out.push(UnityFsDirectoryEntry {
            offset,
            size,
            flags: entry.flags,
            name: entry.name.clone(),
        });
        offset += size;
    }
    out
}

fn parse_blocks_info(
    bytes: &[u8],
) -> AppResult<(Vec<UnityFsBlockInfo>, Vec<UnityFsDirectoryEntry>)> {
    let mut reader = Cursor::new(bytes);
    let mut hash = [0u8; 16];
    reader.read_exact(&mut hash)?;

    let block_count = read_u32_be(&mut reader)? as usize;
    let mut blocks = Vec::with_capacity(block_count);
    for _ in 0..block_count {
        blocks.push(UnityFsBlockInfo {
            uncompressed_size: read_u32_be(&mut reader)?,
            compressed_size: read_u32_be(&mut reader)?,
            flags: read_u16_be(&mut reader)?,
        });
    }

    let dir_count = read_u32_be(&mut reader)? as usize;
    let mut dirs = Vec::with_capacity(dir_count);
    for _ in 0..dir_count {
        dirs.push(UnityFsDirectoryEntry {
            offset: read_u64_be(&mut reader)?,
            size: read_u64_be(&mut reader)?,
            flags: read_u32_be(&mut reader)?,
            name: read_cstring(&mut reader)?,
        });
    }

    Ok((blocks, dirs))
}

fn decompress_data_blocks(bytes: &[u8], blocks: &[UnityFsBlockInfo]) -> AppResult<Vec<u8>> {
    let total_size: usize = blocks
        .iter()
        .map(|block| block.uncompressed_size as usize)
        .sum();
    let mut cursor = 0usize;
    let mut jobs = Vec::with_capacity(blocks.len());
    for block in blocks {
        let block_end = cursor
            .checked_add(block.compressed_size as usize)
            .ok_or_else(|| invalid_data("UnityFS block range overflow"))?;
        if block_end > bytes.len() {
            return Err(invalid_data("UnityFS block extends beyond file"));
        }
        jobs.push((
            u32::from(block.flags) & COMPRESSION_MASK,
            &bytes[cursor..block_end],
            block.uncompressed_size as usize,
        ));
        cursor = block_end;
    }

    let decompress = |&(kind, input, expected_size): &(u32, &[u8], usize)| {
        decompress_bytes(kind, input, expected_size)
    };
    let decompressed: AppResult<Vec<Vec<u8>>> = crate::parallel::try_map_ref(&jobs, decompress);

    let mut out = Vec::with_capacity(total_size);
    for block in decompressed? {
        out.extend_from_slice(&block);
    }

    Ok(out)
}

fn decompress_bytes(kind: u32, input: &[u8], expected_size: usize) -> AppResult<Vec<u8>> {
    let output = match kind {
        0 => input.to_vec(),
        1 => decompress_lzma_bytes(input, expected_size)?,
        2 | 3 => lz4_flex::block::decompress(input, expected_size).map_err(|error| {
            invalid_data(format!("Failed to decompress UnityFS LZ4 data: {error}"))
        })?,
        other => {
            return Err(invalid_data(format!(
                "Unsupported UnityFS compression type: {other}"
            )));
        }
    };

    if output.len() != expected_size {
        return Err(invalid_data(format!(
            "UnityFS decompressed size mismatch: expected {expected_size}, got {}",
            output.len()
        )));
    }

    Ok(output)
}

fn decompress_lzma_bytes(input: &[u8], expected_size: usize) -> AppResult<Vec<u8>> {
    let mut standard_out = Vec::with_capacity(expected_size);
    if lzma_rs::lzma_decompress(&mut Cursor::new(input), &mut standard_out).is_ok()
        && standard_out.len() == expected_size
    {
        return Ok(standard_out);
    }

    if input.len() < 5 {
        return Err(invalid_data(
            "UnityFS LZMA block is too short for raw decode",
        ));
    }

    let props = input[0];
    let mut pb = u32::from(props);
    if pb >= 225 {
        return Err(invalid_data(format!(
            "UnityFS raw LZMA properties byte is invalid: {props}"
        )));
    }

    let lc = pb % 9;
    pb /= 9;
    let lp = pb % 5;
    pb /= 5;
    let dict_size = u32::from_le_bytes([input[1], input[2], input[3], input[4]]).max(0x1000);
    let params = lzma_rs::decompress::raw::LzmaParams::new(
        lzma_rs::decompress::raw::LzmaProperties { lc, lp, pb },
        dict_size,
        Some(expected_size as u64),
    );
    let mut decoder = lzma_rs::decompress::raw::LzmaDecoder::new(params, Some(usize::MAX))
        .map_err(|error| {
            invalid_data(format!(
                "Failed to initialize raw UnityFS LZMA decoder: {error}"
            ))
        })?;
    let mut out = Vec::with_capacity(expected_size);
    decoder
        .decompress(&mut Cursor::new(&input[5..]), &mut out)
        .map_err(|error| {
            invalid_data(format!(
                "Failed to decompress raw UnityFS LZMA data: {error}"
            ))
        })?;
    Ok(out)
}

fn read_cstring(reader: &mut Cursor<&[u8]>) -> AppResult<String> {
    let mut bytes = Vec::new();
    loop {
        let mut buf = [0u8; 1];
        reader.read_exact(&mut buf)?;
        if buf[0] == 0 {
            break;
        }
        bytes.push(buf[0]);
    }
    String::from_utf8(bytes)
        .map_err(|error| invalid_data(format!("Invalid UTF-8 in UnityFS string: {error}")))
}

fn read_u16_be(reader: &mut Cursor<&[u8]>) -> AppResult<u16> {
    let mut buf = [0u8; 2];
    reader.read_exact(&mut buf)?;
    Ok(u16::from_be_bytes(buf))
}

fn read_u32_be(reader: &mut Cursor<&[u8]>) -> AppResult<u32> {
    let mut buf = [0u8; 4];
    reader.read_exact(&mut buf)?;
    Ok(u32::from_be_bytes(buf))
}

fn read_u64_be(reader: &mut Cursor<&[u8]>) -> AppResult<u64> {
    let mut buf = [0u8; 8];
    reader.read_exact(&mut buf)?;
    Ok(u64::from_be_bytes(buf))
}

fn write_cstring(out: &mut Vec<u8>, value: &str) {
    out.extend_from_slice(value.as_bytes());
    out.push(0);
}

fn write_u16_be(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn write_u32_be(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn write_u64_be(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn cstring_size(value: &str) -> usize {
    value.len() + 1
}

fn align_up(value: usize, alignment: usize) -> AppResult<usize> {
    if alignment == 0 {
        return Err(invalid_data("Alignment must be non-zero"));
    }
    let remainder = value % alignment;
    if remainder == 0 {
        return Ok(value);
    }
    value
        .checked_add(alignment - remainder)
        .ok_or_else(|| invalid_data("Aligned size overflow"))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::collections::BTreeSet;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::UnityFsBundle;
    use unity_asset_binary::AssetBundle;

    fn sample_bundle_path() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/v2.3.6/bundles/Episode_1_Levels.unity3d")
    }

    #[test]
    fn parses_episode_1_bundle_top_level_entries() {
        let bundle = UnityFsBundle::from_path(sample_bundle_path()).expect("parse sample bundle");
        let actual: BTreeSet<String> = bundle.entry_names().into_iter().collect();

        assert_eq!(actual.len(), 3);
        assert!(actual.iter().any(|name| name.starts_with("CAB-")
            && !name.ends_with(".resource")
            && !name.ends_with(".resS")));
        assert!(actual.iter().any(|name| name.ends_with(".resource")));
        assert!(actual.iter().any(|name| name.ends_with(".resS")));
    }

    #[test]
    fn unity_asset_reads_episode_1_container_entries() {
        let bundle = AssetBundle::from_bytes(std::fs::read(sample_bundle_path()).unwrap())
            .expect("load sample bundle with unity-asset");
        let actual: BTreeSet<String> = (0..bundle.nodes().len())
            .filter(|&i| bundle.node_is_serialized_file(i))
            .filter_map(|i| bundle.serialized_file(i).unwrap().container().unwrap())
            .flat_map(|container| container.entries)
            .map(|entry| {
                PathBuf::from(entry.path)
                    .file_name()
                    .expect("container file name")
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert!(
            actual.len() >= 40,
            "expected many container entries, got {}",
            actual.len()
        );
        assert!(actual.contains("level_05_data.bytes"));
        assert!(actual.contains("level_49_data.bytes"));
        assert!(actual.contains("comic_episode_intro_01.tga"));
    }

    #[test]
    fn can_replace_entry_and_reparse_written_bundle() {
        let mut bundle =
            UnityFsBundle::from_path(sample_bundle_path()).expect("parse sample bundle");
        let entry_name = bundle
            .entry_names()
            .into_iter()
            .find(|name| {
                name.starts_with("CAB-") && !name.ends_with(".resource") && !name.ends_with(".resS")
            })
            .expect("top-level CAB entry");
        let mut replacement = bundle.read_entry(&entry_name).expect("read existing entry");
        replacement.extend_from_slice(b"bundle-test");
        bundle
            .replace_entry(&entry_name, replacement.clone())
            .expect("replace entry");

        let temp_path = std::env::temp_dir().join(format!(
            "badpiggies-unityfs-{}.unity3d",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));

        bundle.write_to_path(&temp_path).expect("write bundle");
        let reparsed = UnityFsBundle::from_path(&temp_path).expect("reparse written bundle");
        let reparsed_entry = reparsed
            .read_entry(&entry_name)
            .expect("read replaced entry");
        assert_eq!(reparsed_entry, replacement);

        let _ = std::fs::remove_file(temp_path);
    }
}
