use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};
use std::path::Path;

use serde::{Deserialize, Serialize};
use unity_asset_binary::typetree::{TreeBlob, common_strings::CommonStrings};
use unity_asset_binary::{AssetBundle, BinaryReader, Endian, SerializedFile, UnityAssetError};
use unity_asset_core::class_ids::ids::TEXT_ASSET;

use crate::diagnostics::error::{AppError, AppResult};
use crate::domain::parser::parse_level;
use crate::io::unityfs::UnityFsBundle;

#[cfg(not(target_arch = "wasm32"))]
use std::fs;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unity3dTextAssetEntry {
    pub asset_path: String,
    pub display_name: String,
    pub asset_index: usize,
    pub path_id: i64,
    pub bundle_asset_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractedUnityTextAsset {
    pub display_name: String,
    #[serde(with = "serde_bytes")]
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
struct RawTextAssetData<'a> {
    name: String,
    script: &'a [u8],
    trailing_bytes: &'a [u8],
}

#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(not(test), allow(dead_code))]
pub fn list_text_assets(bundle_path: impl AsRef<Path>) -> AppResult<Vec<Unity3dTextAssetEntry>> {
    let bundle_path = bundle_path.as_ref();
    let bundle_bytes = fs::read(bundle_path)?;
    list_text_assets_from_bytes(&bundle_path.display().to_string(), bundle_bytes)
}

pub fn list_text_assets_from_bytes(
    bundle_name: &str,
    bundle_bytes: Vec<u8>,
) -> AppResult<Vec<Unity3dTextAssetEntry>> {
    let bundle = AssetBundle::from_bytes(bundle_bytes)
        .map_err(|err| invalid_data(format!("Failed to parse {bundle_name}: {err}")))?;
    // Keep directory indices, including gaps for streamed resource nodes.
    let indices = (0..bundle.nodes().len())
        .filter(|&i| bundle.node_is_serialized_file(i))
        .collect();
    let files = crate::parallel::try_map(indices, |index| {
        bundle
            .serialized_file(index)
            .map(|file| (index, file))
            .map_err(|err| {
                invalid_data(format!("Failed to read {bundle_name} file {index}: {err}"))
            })
    })?;
    let mut seen = BTreeSet::new();
    let mut entries = Vec::new();
    for (index, file) in &files {
        let Some(container) = file.container().map_err(|err| {
            invalid_data(format!("Failed to read {bundle_name} container: {err}"))
        })?
        else {
            continue;
        };
        for item in container.entries {
            let path_id = item.asset.path_id.0;
            let Some((asset_index, target_file)) =
                resolve_bundle_asset(&bundle, &files, *index, file, item.asset.file_id, path_id)
            else {
                continue;
            };
            if !target_file
                .object(path_id)
                .is_some_and(|o| o.info().class_id.0 == TEXT_ASSET)
                || !seen.insert((item.path.clone(), asset_index, path_id))
            {
                continue;
            }
            entries.push(Unity3dTextAssetEntry {
                display_name: display_name_from_asset_path(&item.path),
                asset_path: item.path,
                asset_index,
                path_id,
                bundle_asset_name: bundle.nodes()[asset_index].name.clone(),
            });
        }
    }
    entries.sort_by_cached_key(|entry| entry.display_name.to_ascii_lowercase());
    Ok(entries)
}

#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(not(test), allow(dead_code))]
pub fn read_text_asset(
    bundle_path: impl AsRef<Path>,
    entry: &Unity3dTextAssetEntry,
) -> AppResult<Vec<u8>> {
    let bundle_path = bundle_path.as_ref();
    let bundle_bytes = fs::read(bundle_path)?;
    read_text_asset_from_bytes(&bundle_path.display().to_string(), &bundle_bytes, entry)
}

pub fn read_text_asset_from_bytes(
    bundle_name: &str,
    bundle_bytes: &[u8],
    entry: &Unity3dTextAssetEntry,
) -> AppResult<Vec<u8>> {
    read_text_assets_from_bytes(
        bundle_name,
        bundle_bytes.to_vec(),
        std::slice::from_ref(entry),
    )?
    .pop()
    .map(|asset| asset.bytes)
    .ok_or_else(|| invalid_data("Missing TextAsset"))
}

pub fn read_text_assets_from_bytes(
    bundle_name: &str,
    bundle_bytes: Vec<u8>,
    entries: &[Unity3dTextAssetEntry],
) -> AppResult<Vec<ExtractedUnityTextAsset>> {
    let bundle = AssetBundle::from_bytes(bundle_bytes)
        .map_err(|err| invalid_data(format!("Failed to parse {bundle_name}: {err}")))?;
    // Several selected levels can share one serialized file. Parse each node once
    // without changing the order of the requested documents.
    let mut files = BTreeMap::new();
    entries
        .iter()
        .map(|entry| {
            let file = match files.entry(entry.asset_index) {
                Entry::Occupied(file) => file.into_mut(),
                Entry::Vacant(slot) => {
                    slot.insert(bundle.serialized_file(entry.asset_index).map_err(|err| {
                        invalid_data(format!(
                            "Failed to read {} in {bundle_name}: {err}",
                            entry.bundle_asset_name
                        ))
                    })?)
                }
            };
            Ok(ExtractedUnityTextAsset {
                display_name: entry.display_name.clone(),
                bytes: text_asset(file, entry.path_id)?.script.to_vec(),
            })
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(not(test), allow(dead_code))]
pub fn replace_text_asset(
    bundle_path: impl AsRef<Path>,
    entry: &Unity3dTextAssetEntry,
    replacement_bytes: &[u8],
) -> AppResult<()> {
    let bundle_path = bundle_path.as_ref();
    let bundle_bytes = fs::read(bundle_path)?;
    let updated_bundle_bytes =
        replace_text_asset_in_bundle_bytes(&bundle_bytes, entry, replacement_bytes)?;
    fs::write(bundle_path, updated_bundle_bytes)?;
    Ok(())
}

pub fn replace_text_asset_in_bundle_bytes(
    bundle_bytes: &[u8],
    entry: &Unity3dTextAssetEntry,
    replacement_bytes: &[u8],
) -> AppResult<Vec<u8>> {
    let mut bundle = UnityFsBundle::from_bytes(bundle_bytes)?;
    let serialized_file_bytes = bundle.read_entry(&entry.bundle_asset_name)?;
    let updated_serialized_file = replace_text_asset_in_serialized_file(
        &serialized_file_bytes,
        entry.path_id,
        replacement_bytes,
    )?;
    bundle.replace_entry(&entry.bundle_asset_name, updated_serialized_file)?;
    bundle.to_bytes()
}

fn resolve_bundle_asset<'a>(
    bundle: &AssetBundle,
    files: &'a [(usize, SerializedFile)],
    source_index: usize,
    source: &'a SerializedFile,
    file_id: i32,
    path_id: i64,
) -> Option<(usize, &'a SerializedFile)> {
    if file_id == 0 && source.object(path_id).is_some() {
        return Some((source_index, source));
    }
    let mut matches = files.iter().filter(|(_, f)| f.object(path_id).is_some());
    if file_id > 0
        && let Some(external) = source.externals().get((file_id - 1) as usize)
    {
        let name = display_name_from_asset_path(&external.path);
        for (i, file) in matches.clone() {
            let node = &bundle.nodes()[*i].name;
            if node.eq_ignore_ascii_case(&external.path)
                || display_name_from_asset_path(node).eq_ignore_ascii_case(&name)
            {
                return Some((*i, file));
            }
        }
    }
    let (index, file) = matches.next()?;
    matches.next().is_none().then_some((*index, file))
}

fn display_name_from_asset_path(asset_path: &str) -> String {
    Path::new(asset_path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| asset_path.to_string())
}

pub fn list_level_text_assets_from_serialized_file_bytes(
    asset_name: &str,
    asset_bytes: Vec<u8>,
) -> AppResult<Vec<Unity3dTextAssetEntry>> {
    let file = SerializedFile::from_bytes(asset_bytes).map_err(|err| {
        invalid_data(format!(
            "Failed to parse Unity assets file {asset_name}: {err}"
        ))
    })?;
    let candidates = file
        .objects()
        .iter()
        .filter(|object| object.class_id.0 == TEXT_ASSET)
        .collect::<Vec<_>>();
    let entries = crate::parallel::try_map(candidates, |object_info| -> AppResult<_> {
        let raw = text_asset(&file, object_info.path_id.0)?;
        if !is_level_text_asset_name(&raw.name) || parse_level(raw.script.to_vec()).is_err() {
            return Ok(None);
        }
        Ok(Some(Unity3dTextAssetEntry {
            asset_path: format!("{asset_name}/{}", raw.name),
            display_name: raw.name,
            asset_index: 0,
            path_id: object_info.path_id.0,
            bundle_asset_name: asset_name.to_string(),
        }))
    })?;

    let mut entries = entries.into_iter().flatten().collect::<Vec<_>>();
    entries.sort_by_cached_key(|entry| entry.display_name.to_ascii_lowercase());
    Ok(entries)
}

pub fn read_level_text_assets_from_serialized_file_bytes(
    asset_name: &str,
    asset_bytes: Vec<u8>,
    entries: &[Unity3dTextAssetEntry],
) -> AppResult<Vec<ExtractedUnityTextAsset>> {
    let file = SerializedFile::from_bytes(asset_bytes).map_err(|err| {
        invalid_data(format!(
            "Failed to parse Unity assets file {asset_name}: {err}"
        ))
    })?;
    entries
        .iter()
        .map(|entry| {
            let raw = text_asset(&file, entry.path_id)?;
            if !is_level_text_asset_name(&raw.name) {
                return Err(invalid_data(format!(
                    "TextAsset {} is not a Bad Piggies level",
                    raw.name
                )));
            }
            Ok(ExtractedUnityTextAsset {
                display_name: raw.name,
                bytes: raw.script.to_vec(),
            })
        })
        .collect()
}

pub fn replace_text_asset_in_serialized_file_bytes(
    asset_bytes: &[u8],
    entry: &Unity3dTextAssetEntry,
    replacement_bytes: &[u8],
) -> AppResult<Vec<u8>> {
    replace_text_asset_in_serialized_file(asset_bytes, entry.path_id, replacement_bytes)
}

fn is_level_text_asset_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with("_data") || lower.ends_with("_data.bytes")
}

fn replace_text_asset_in_serialized_file(
    serialized_file_bytes: &[u8],
    path_id: i64,
    replacement_bytes: &[u8],
) -> AppResult<Vec<u8>> {
    let file = SerializedFile::from_bytes(serialized_file_bytes.to_vec())
        .map_err(|err| invalid_data(format!("Failed to parse serialized asset file: {err}")))?;
    let raw = text_asset(&file, path_id)?;
    let header = file.header();
    let target = file
        .object(path_id)
        .ok_or_else(|| invalid_data("Missing TextAsset"))?;
    let range = target.info().bytes.clone();
    let script_len = i32::try_from(replacement_bytes.len())
        .map_err(|_| invalid_data("TextAsset script is too large"))?;
    let mut output = serialized_file_bytes[..range.start].to_vec();
    let name_size = (4 + raw.name.len()).next_multiple_of(4);
    output.extend_from_slice(&target.raw_data()[..name_size]);
    output.extend_from_slice(&match header.endian {
        Endian::Big => script_len.to_be_bytes(),
        Endian::Little => script_len.to_le_bytes(),
    });
    output.extend_from_slice(replacement_bytes);
    output.resize(
        range.start + (output.len() - range.start).next_multiple_of(4),
        0,
    );
    output.extend_from_slice(raw.trailing_bytes);
    let new_size = output.len() - range.start;
    output.extend_from_slice(&serialized_file_bytes[range.end..]);

    // The generic Unity writer sorts and aligns every object. Only patch the
    // changed record and subsequent offsets so gaps, tails and order survive.
    let table = object_table(&file, serialized_file_bytes)
        .map_err(|err| invalid_data(format!("Invalid Unity object table: {err}")))?;
    let metadata_start = if header.version < 9 {
        output.len() - header.metadata.len()
    } else {
        header.metadata.start
    };
    for (object, field) in file.objects().iter().zip(table) {
        let field = metadata_start + field;
        if object.path_id.0 == path_id {
            let width = if header.version >= 22 { 8 } else { 4 };
            write_u32(&mut output, header.endian, field + width, new_size)?;
        } else if object.bytes.start >= range.end {
            let relative = object.bytes.start - range.len() + new_size - header.data_offset;
            if header.version >= 22 {
                write_u64(&mut output, header.endian, field, relative);
            } else {
                write_u32(&mut output, header.endian, field, relative)?;
            }
        } else if object.bytes.end > range.start {
            return Err(invalid_data("Overlapping Unity object ranges"));
        }
    }
    let size = output.len();
    if header.version >= 22 {
        write_u64(&mut output, Endian::Big, 24, size);
    } else {
        write_u32(&mut output, Endian::Big, 4, size)?;
    }
    Ok(output)
}

// ObjectInfo exposes data ranges but not the location of each metadata record.
// Walk the schema with the SDK's tree reader, checking every record before use.
fn object_table(file: &SerializedFile, bytes: &[u8]) -> unity_asset_binary::Result<Vec<usize>> {
    let header = file.header();
    let v = header.version;
    let mut reader = BinaryReader::new(&bytes[header.metadata.clone()], header.endian);
    if v >= 7 {
        reader.cstring()?;
    }
    if v >= 8 {
        reader.i32()?;
    }
    if v >= 13 {
        reader.u8()?;
    }
    let common = CommonStrings::default();
    if reader.u32()? as usize != file.types().len() {
        return Err(UnityAssetError::format("mismatched Unity type count"));
    }
    for ty in file.types() {
        reader.i32()?;
        if v >= 16 {
            reader.u8()?;
        }
        if v >= 17 {
            reader.i16()?;
        }
        if ty.script_id.is_some() {
            reader.read_slice(16)?;
        }
        if v >= 13 {
            reader.read_slice(16)?;
        }
        if file.enable_type_tree() {
            TreeBlob::parse(&mut reader, v, &common)?;
            if v >= 21 {
                reader.u32()?;
                reader.read_slice(4 * ty.type_dependencies.len())?;
            }
        }
    }
    if (7..14).contains(&v) {
        reader.i32()?;
    }
    if reader.u32()? as usize != file.objects().len() {
        return Err(UnityAssetError::format("mismatched Unity object count"));
    }
    let mut fields = Vec::with_capacity(file.objects().len());
    for obj in file.objects() {
        if v >= 14 {
            reader.align(4)?;
        }
        let id = if file.big_id_enabled() || v >= 14 {
            reader.i64()?
        } else {
            i64::from(reader.i32()?)
        };
        fields.push(reader.position());
        let start = if v >= 22 {
            reader.u64()?
        } else {
            u64::from(reader.u32()?)
        };
        let size = reader.u32()? as usize;
        if id != obj.path_id.0
            || start != (obj.bytes.start - header.data_offset) as u64
            || size != obj.bytes.len()
            || reader.i32()? != obj.raw_type_id
        {
            return Err(UnityAssetError::format("mismatched Unity object record"));
        }
        if v < 16 {
            reader.u16()?;
        }
        if v < 17 {
            reader.i16()?;
        }
        if matches!(v, 15 | 16) {
            reader.u8()?;
        }
    }
    Ok(fields)
}

fn write_u32(bytes: &mut [u8], endian: Endian, offset: usize, value: usize) -> AppResult<()> {
    let value = u32::try_from(value).map_err(|_| invalid_data("Unity field exceeds 32 bits"))?;
    bytes[offset..offset + 4].copy_from_slice(&match endian {
        Endian::Big => value.to_be_bytes(),
        Endian::Little => value.to_le_bytes(),
    });
    Ok(())
}

fn write_u64(bytes: &mut [u8], endian: Endian, offset: usize, value: usize) {
    bytes[offset..offset + 8].copy_from_slice(&match endian {
        Endian::Big => (value as u64).to_be_bytes(),
        Endian::Little => (value as u64).to_le_bytes(),
    });
}

fn text_asset(file: &SerializedFile, path_id: i64) -> AppResult<RawTextAssetData<'_>> {
    let object = file
        .object(path_id)
        .ok_or_else(|| invalid_data(format!("Missing TextAsset {path_id}")))?;
    if object.info().class_id.0 != TEXT_ASSET {
        return Err(invalid_data(format!("Object {path_id} is not a TextAsset")));
    }
    let mut reader = BinaryReader::new(object.raw_data(), file.header().endian);
    let parse = |reader: &mut BinaryReader<'_>| -> unity_asset_binary::Result<_> {
        let name_len = reader.u32()? as usize;
        let name = reader.string(name_len)?;
        reader.align(4)?;
        let len = reader.u32()? as usize;
        let start = reader.position();
        reader.read_slice(len)?;
        reader.align(4)?;
        Ok((name, start..start + len, reader.position()))
    };
    let (name, script, tail) = parse(&mut reader)
        .map_err(|err| invalid_data(format!("Invalid TextAsset {path_id}: {err}")))?;
    Ok(RawTextAssetData {
        name,
        script: &object.raw_data()[script],
        trailing_bytes: &object.raw_data()[tail..],
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn invalid_data(message: impl Into<String>) -> AppError {
    AppError::invalid_data(message.into())
}

#[cfg(target_arch = "wasm32")]
fn invalid_data(message: impl Into<String>) -> AppError {
    AppError::invalid_data_key1("app_error_invalid_data", message.into())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::{
        Unity3dTextAssetEntry, is_level_text_asset_name,
        list_level_text_assets_from_serialized_file_bytes, list_text_assets,
        list_text_assets_from_bytes, read_level_text_assets_from_serialized_file_bytes,
        read_text_asset, read_text_asset_from_bytes, read_text_assets_from_bytes,
        replace_text_asset, replace_text_asset_in_bundle_bytes,
        replace_text_asset_in_serialized_file_bytes,
    };

    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    use unity_asset_binary::{
        AssetBundle, BundleEdits, BundleWriter, PackerOptions, SerializedFile, UnityPyPacker,
    };

    use crate::domain::parser::{parse_level, serialize_level};
    use crate::domain::types::LevelObject;
    use crate::io::unityfs::UnityFsBundle;

    fn sample_bundle_path() -> PathBuf {
        v2_3_6_fixture_path("bundles/Episode_1_Levels.unity3d")
    }

    fn race_bundle_path() -> PathBuf {
        v2_3_6_fixture_path("bundles/Episode_Race_Levels.unity3d")
    }

    fn extracted_level_path() -> PathBuf {
        v2_3_6_fixture_path("levels/Level_05_data.bytes")
    }

    fn fixture_path(version: &str, relative_path: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(version)
            .join(relative_path)
    }

    fn v1_5_1_fixture_path(relative_path: &str) -> PathBuf {
        fixture_path("v1.5.1", relative_path)
    }

    fn v2_3_6_fixture_path(relative_path: &str) -> PathBuf {
        fixture_path("v2.3.6", relative_path)
    }

    fn v1_5_1_resources_assets_path() -> PathBuf {
        v1_5_1_fixture_path("assets/resources.assets")
    }

    fn level_05_entry(entries: &[Unity3dTextAssetEntry]) -> Unity3dTextAssetEntry {
        entries
            .iter()
            .find(|entry| {
                entry
                    .display_name
                    .eq_ignore_ascii_case("Level_05_data.bytes")
            })
            .cloned()
            .expect("Level_05_data.bytes entry")
    }

    #[test]
    fn recognizes_bad_piggies_level_text_asset_names() {
        assert!(is_level_text_asset_name("scenario_58_data"));
        assert!(is_level_text_asset_name("Level_05_data.bytes"));
        assert!(!is_level_text_asset_name("Level_05_contraption"));
        assert!(!is_level_text_asset_name("localization_data.json"));
    }

    #[test]
    fn parses_real_v1_5_1_serialized_file_fixtures() {
        for (name, expected_objects) in [("sharedassets8.assets", 1), ("sharedassets17.assets", 20)]
        {
            let path = v1_5_1_fixture_path(&format!("assets/{name}"));
            let bytes = fs::read(&path).expect("read v1.5.1 SerializedFile fixture");
            let file = SerializedFile::from_bytes(bytes.clone())
                .expect("parse v1.5.1 SerializedFile fixture");
            assert_eq!(file.unity_version(), "4.2.1f4");
            assert_eq!(file.objects().len(), expected_objects);

            let levels = list_level_text_assets_from_serialized_file_bytes(name, bytes)
                .expect("scan v1.5.1 SerializedFile fixture");
            assert!(
                levels.is_empty(),
                "{name} should not contain level TextAssets"
            );
        }
    }

    #[test]
    fn extracts_levels_from_v1_5_1_resources_assets() {
        let path = v1_5_1_resources_assets_path();
        let bytes = fs::read(&path).expect("read v1.5.1 resources.assets");
        let entries =
            list_level_text_assets_from_serialized_file_bytes("resources.assets", bytes.clone())
                .expect("list levels from legacy resources.assets");
        assert!(
            entries.len() >= 200,
            "expected many v1.5.1 levels, got {}",
            entries.len()
        );
        assert!(
            entries
                .iter()
                .all(|entry| is_level_text_asset_name(&entry.display_name))
        );

        let scenario_58 = entries
            .iter()
            .find(|entry| entry.display_name.eq_ignore_ascii_case("scenario_58_data"))
            .cloned()
            .expect("scenario_58_data entry");
        let extracted = read_level_text_assets_from_serialized_file_bytes(
            "resources.assets",
            bytes.clone(),
            std::slice::from_ref(&scenario_58),
        )
        .expect("extract scenario_58_data");
        assert_eq!(extracted.len(), 1);
        assert_eq!(extracted[0].display_name, "scenario_58_data");
        assert_eq!(
            extracted[0].bytes,
            fs::read(v1_5_1_fixture_path("levels/scenario_58_data.bytes"))
                .expect("read extracted v1.5.1 scenario fixture")
        );
        crate::domain::parser::parse_level(extracted[0].bytes.clone())
            .expect("parse extracted scenario_58_data");

        let replacement_entry = entries
            .iter()
            .find(|entry| entry.display_name.eq_ignore_ascii_case("Level_01_data"))
            .cloned()
            .expect("Level_01_data entry");
        let replacement = read_level_text_assets_from_serialized_file_bytes(
            "resources.assets",
            bytes.clone(),
            &[replacement_entry],
        )
        .expect("extract replacement level")
        .remove(0)
        .bytes;
        let updated =
            replace_text_asset_in_serialized_file_bytes(&bytes, &scenario_58, &replacement)
                .expect("replace scenario_58_data in resources.assets");
        let replaced = read_level_text_assets_from_serialized_file_bytes(
            "resources.assets",
            updated,
            &[scenario_58],
        )
        .expect("read replaced scenario_58_data");
        assert_eq!(replaced[0].bytes, replacement);
    }

    fn temp_bundle_copy_path() -> PathBuf {
        let mut path = std::env::temp_dir();
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        path.push(format!("badpiggies-unity3d-test-{timestamp}.unity3d"));
        path
    }

    fn remove_file_if_exists(path: &Path) {
        if path.exists() {
            let _ = fs::remove_file(path);
        }
    }

    fn serialized_file_non_object_segments(serialized_file_bytes: &[u8]) -> Vec<Vec<u8>> {
        let file = SerializedFile::from_bytes(serialized_file_bytes.to_vec())
            .expect("parse serialized file for non-object segment scan");
        let mut objects_by_byte_start: Vec<_> = file.objects().iter().collect();
        objects_by_byte_start.sort_by_key(|object| object.bytes.start);
        let mut segments = Vec::new();
        let mut cursor = file.header().data_offset;
        for object in objects_by_byte_start {
            let object_start = object.bytes.start;
            let object_end = object.bytes.end;
            if object_start > cursor {
                segments.push(serialized_file_bytes[cursor..object_start].to_vec());
            }
            cursor = object_end;
        }
        if cursor < serialized_file_bytes.len() {
            segments.push(serialized_file_bytes[cursor..].to_vec());
        }
        segments
    }

    struct TempBundleCleanup(PathBuf);

    impl Drop for TempBundleCleanup {
        fn drop(&mut self) {
            remove_file_if_exists(&self.0);
        }
    }

    #[test]
    fn lists_episode_1_level_text_assets() {
        let entries = list_text_assets(sample_bundle_path()).expect("list text assets");

        assert!(
            entries.len() >= 40,
            "expected many text assets, got {}",
            entries.len()
        );
        assert!(
            entries
                .iter()
                .any(|entry| entry.display_name == "level_05_data.bytes")
        );
        assert!(
            entries
                .iter()
                .any(|entry| entry.display_name == "level_49_data.bytes")
        );
    }

    #[test]
    fn extracts_an_episode_in_selection_order() {
        let path = sample_bundle_path();
        let mut entries = list_text_assets(&path).unwrap();
        entries.reverse();
        let extracted = read_text_assets_from_bytes("episode", fs::read(&path).unwrap(), &entries)
            .expect("extract episode");
        assert_eq!(extracted.len(), 45);
        for (asset, entry) in extracted.iter().zip(&entries) {
            assert_eq!(asset.display_name, entry.display_name);
            assert!(!asset.bytes.is_empty());
            if asset.display_name == "level_05_data.bytes" {
                assert_eq!(asset.bytes, fs::read(extracted_level_path()).unwrap());
            }
        }
    }

    #[test]
    fn lists_and_reads_race_level_text_assets() {
        let entries = list_text_assets(race_bundle_path()).expect("list race level text assets");
        assert_eq!(entries.len(), 8);

        for number in 1..=8 {
            let expected_name = format!("level_race_{number:02}_data.bytes");
            let entry = entries
                .iter()
                .find(|entry| entry.display_name.eq_ignore_ascii_case(&expected_name))
                .unwrap_or_else(|| panic!("missing {expected_name}"));
            let bytes = read_text_asset(race_bundle_path(), entry)
                .unwrap_or_else(|error| panic!("failed to read {expected_name}: {error}"));
            crate::domain::parser::parse_level(bytes)
                .unwrap_or_else(|error| panic!("failed to parse {expected_name}: {error}"));
        }
    }

    #[test]
    fn reads_level_05_text_asset_bytes() {
        let entries = list_text_assets(sample_bundle_path()).expect("list text assets");
        let entry = level_05_entry(&entries);
        let actual = read_text_asset(sample_bundle_path(), &entry).expect("read text asset");
        let expected = fs::read(extracted_level_path()).expect("read extracted level fixture");

        assert_eq!(actual, expected);
    }

    #[test]
    fn replaces_level_05_text_asset_bytes_in_bundle() {
        let temp_path = temp_bundle_copy_path();
        fs::copy(sample_bundle_path(), &temp_path).expect("copy sample bundle");
        let _cleanup = TempBundleCleanup(temp_path.clone());

        let entries = list_text_assets(&temp_path).expect("list text assets from temp bundle");
        let entry = level_05_entry(&entries);
        let replacement = b"copilot-unity3d-test-payload".to_vec();

        replace_text_asset(&temp_path, &entry, &replacement).expect("replace text asset");

        let rewritten_entries = list_text_assets(&temp_path).expect("re-list text assets");
        let rewritten_entry = level_05_entry(&rewritten_entries);
        let actual =
            read_text_asset(&temp_path, &rewritten_entry).expect("read replaced text asset");
        assert_eq!(actual, replacement);
    }

    #[test]
    fn replaces_level_1_1_in_padded_unityfs_bundles() {
        let mut source = AssetBundle::from_bytes(fs::read(sample_bundle_path()).unwrap()).unwrap();
        // Repack the existing game data with Unity 2021's aligned block layout.
        source.header.version = 8;
        source.header.unity_revision = "2021.3.45f2".into();
        // Raw blocks, LZ4 blocks, a trailing directory, and an unpadded control.
        for (data_flag, block_info_flag) in [(0x240, 0), (0x243, 3), (0x2c3, 3), (0x40, 0)] {
            let options = PackerOptions {
                packer: UnityPyPacker::CustomFlags {
                    data_flag,
                    block_info_flag,
                },
            };
            let input = BundleWriter::save(&source, &BundleEdits::new(), options).unwrap();
            let entries = list_text_assets_from_bytes("episode", input.clone()).unwrap();
            let entry = entries
                .iter()
                .find(|entry| entry.display_name == "level_21_data.bytes")
                .expect("level 1-1");
            let original = read_text_asset_from_bytes("episode", &input, entry).unwrap();
            let mut level = parse_level(original).unwrap();
            let goal = level.objects.iter_mut().find(|o| o.name() == "GoalArea_01");
            let Some(LevelObject::Prefab(goal)) = goal else {
                panic!("missing goal in level 1-1");
            };
            goal.position.x += 1.0;
            let edited = serialize_level(&level);
            let output = replace_text_asset_in_bundle_bytes(&input, entry, &edited)
                .unwrap_or_else(|e| panic!("UnityFS flags {data_flag:#x}: {e}"));
            let saved = read_text_asset_from_bytes("episode", &output, entry).unwrap();
            assert!(saved == edited, "level changed with flags {data_flag:#x}");

            let reopened = AssetBundle::from_bytes(output).unwrap();
            assert_eq!(reopened.header.padded(), data_flag & 0x200 != 0);
            assert_eq!(source.nodes().len(), reopened.nodes().len());
            for (i, node) in source.nodes().iter().enumerate() {
                if i != entry.asset_index {
                    assert!(
                        source.node_bytes(i).unwrap() == reopened.node_bytes(i).unwrap(),
                        "unexpected change in {}",
                        node.name
                    );
                }
            }
        }
    }

    #[test]
    fn replacing_text_asset_preserves_non_object_segments() {
        let bundle_bytes = fs::read(sample_bundle_path()).expect("read sample bundle");
        let entries = list_text_assets(sample_bundle_path()).expect("list text assets");
        let entry = level_05_entry(&entries);

        let original_bundle =
            UnityFsBundle::from_bytes(&bundle_bytes).expect("parse original bundle");
        let original_serialized_file = original_bundle
            .read_entry(&entry.bundle_asset_name)
            .expect("read original serialized file");
        let original_segments = serialized_file_non_object_segments(&original_serialized_file);

        let replacement = vec![0x5a; 137];
        let rewritten_bundle_bytes =
            replace_text_asset_in_bundle_bytes(&bundle_bytes, &entry, &replacement)
                .expect("replace text asset in bundle bytes");
        let rewritten_bundle =
            UnityFsBundle::from_bytes(&rewritten_bundle_bytes).expect("parse rewritten bundle");
        let rewritten_serialized_file = rewritten_bundle
            .read_entry(&entry.bundle_asset_name)
            .expect("read rewritten serialized file");
        let rewritten_segments = serialized_file_non_object_segments(&rewritten_serialized_file);

        assert_eq!(rewritten_segments, original_segments);

        let original = read_text_asset_from_bytes("original", &bundle_bytes, &entry)
            .expect("read original script");
        let restored = replace_text_asset_in_serialized_file_bytes(
            &rewritten_serialized_file,
            &entry,
            &original,
        )
        .expect("restore original script");
        assert_eq!(restored.len(), original_serialized_file.len());
        assert!(
            restored == original_serialized_file,
            "restored file must be byte-identical"
        );
    }

    #[test]
    #[ignore = "manual smoke test for an external unity3d bundle path"]
    fn smokes_external_bundle_from_env_path() {
        let bundle_path = std::env::var("BADPIGGIES_UNITY3D_SMOKE_PATH")
            .expect("BADPIGGIES_UNITY3D_SMOKE_PATH must point to a .unity3d file");
        let bundle_path = PathBuf::from(bundle_path);

        let entries =
            list_text_assets(&bundle_path).expect("list text assets from external bundle");
        assert!(
            !entries.is_empty(),
            "expected text assets in external bundle: {}",
            bundle_path.display()
        );

        let entry = level_05_entry(&entries);
        let actual =
            read_text_asset(&bundle_path, &entry).expect("read text asset from external bundle");
        assert!(
            !actual.is_empty(),
            "expected non-empty Level_05_data.bytes in {}",
            bundle_path.display()
        );
    }

    #[test]
    #[ignore = "manual smoke test for replacing a text asset in an external unity3d bundle path"]
    fn smokes_external_bundle_replace_from_env_path() {
        let bundle_path = std::env::var("BADPIGGIES_UNITY3D_SMOKE_PATH")
            .expect("BADPIGGIES_UNITY3D_SMOKE_PATH must point to a .unity3d file");
        let bundle_bytes = fs::read(&bundle_path).expect("read external bundle bytes");

        let entries = list_text_assets_from_bytes(&bundle_path, bundle_bytes.clone())
            .expect("list text assets from external bundle");
        let entry = level_05_entry(&entries);
        let replacement = b"copilot-external-unity3d-smoke".to_vec();

        let rewritten_bundle_bytes =
            replace_text_asset_in_bundle_bytes(&bundle_bytes, &entry, &replacement)
                .expect("replace text asset in external bundle bytes");
        let actual = read_text_asset_from_bytes(&bundle_path, &rewritten_bundle_bytes, &entry)
            .expect("read replaced text asset from rewritten external bundle bytes");

        assert_eq!(actual, replacement);
    }
}
