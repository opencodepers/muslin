//! Binary FBX 7.4 codec: record container, compressed array records, and a mesh + rig + skin +
//! clip layer on top of `RigData`.
//!
//! Layout notes (published FBX binary format, version 7400):
//! - header `Kaydara FBX Binary  \x00\x1a\x00` followed by a uint32 version;
//! - each node record is `endOffset u32, numProperties u32, propertyListLen u32, nameLen u8,
//!   name[nameLen]`, then the properties (little-endian), then child records; nodes with
//!   children end with a 13-byte null record (25 bytes for version >= 7500, which this reader
//!   also accepts with 64-bit offsets);
//! - array properties are `arrayLength u32, encoding u32, compressedLength u32` with encoding 0
//!   (raw little-endian) or 1 (zlib stream of the raw little-endian bytes);
//! - the top-level node list ends with a 13-byte null record, followed by the footer.
//!
//! The writer emits version 7400 with 32-bit record offsets, compresses an array only when the
//! zlib stream is smaller than the raw bytes, writes no timestamps (output is deterministic), and
//! writes the published footer id/padding/magic. No Autodesk FBX SDK or third-party FBX tool was
//! run against these files in this repository; see `docs/measurements/v3.1.0-item4.md`.
//!
//! Rig, skin weights and clips are written as real FBX objects: `NodeAttribute::LimbNode` +
//! `Model::LimbNode` joint hierarchy, `Pose` bind pose, `Deformer::Skin` with one
//! `SubDeformer::Cluster` per joint (`Indexes`, `Weights`, `Transform`, `TransformLink`), and
//! clips as `AnimationStack` + `AnimationLayer` + `AnimationCurveNode` + `AnimationCurve`
//! (`KeyTime` in FBX ticks, `KeyValueFloat` Euler XYZ degrees for rotation and metres for
//! translation). Because FBX animation curves are Euler XYZ while Muslin clips are quaternions,
//! the exact quaternion keys and clip easings are also stored in small `Muslin*` child nodes and
//! `Muslin*` properties so Muslin's own round trip is exact; other tools read the Euler curves.
//! IK handles and the optional secondary rig are not written to FBX.

use crate::error::{MuslinError, Result};
use crate::meshio::{MeshDocument, MeshMaterial};
use crate::rig::{ClipEasing, RigClip, RigData, RigJoint, RigTrack};
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};

/// Binary FBX file magic (23 bytes including the trailing `\x1a\x00`).
pub const FBX_BINARY_MAGIC: &[u8] = b"Kaydara FBX Binary  \x00\x1a\x00";
/// Binary FBX version written by this codec.
pub const FBX_BINARY_VERSION: u32 = 7400;
/// FBX animation time ticks per second.
pub const FBX_TICKS_PER_SECOND: i64 = 46_186_158_000;
/// Oldest and newest binary versions the reader accepts (7100 uses 32-bit records, 7500+ 64-bit).
const MIN_READ_VERSION: u32 = 7100;
const MAX_READ_VERSION: u32 = 7700;
const HEADER_LEN: usize = 27;

const MAX_DEPTH: usize = 32;
const MAX_NODES: usize = 200_000;
const MAX_PROPS_PER_NODE: usize = 200_000;
const MAX_STRING_BYTES: usize = 16 * 1024 * 1024;
const MAX_RAW_BYTES: usize = 64 * 1024 * 1024;
const MAX_ARRAY_ELEMENTS: usize = 50_000_000;
const MAX_DECOMPRESSED_BYTES: usize = 256 * 1024 * 1024;
const MAX_NAME_BYTES: usize = 4096;

const FILE_ID: [u8; 16] = [
    0x28, 0xb3, 0x2a, 0xeb, 0xb6, 0x24, 0xcc, 0xc2, 0xbf, 0xc8, 0xb0, 0x2a, 0xa9, 0x2b, 0xfc, 0xf1,
];
const FOOTER_ID: [u8; 16] = [
    0xfa, 0xbc, 0xab, 0x09, 0xd0, 0xc8, 0xd4, 0x66, 0xb1, 0x76, 0xfb, 0x83, 0x1c, 0xf7, 0x26, 0x7e,
];
const FOOTER_MAGIC: [u8; 16] = [
    0xf8, 0x5a, 0x8c, 0x6a, 0xde, 0xf5, 0xd9, 0x7e, 0xec, 0xe9, 0x0c, 0xe3, 0x75, 0x8f, 0x29, 0x0b,
];

/// One binary FBX property value.
#[derive(Clone, Debug, PartialEq)]
pub enum FbxProp {
    /// `Y` int16.
    I16(i16),
    /// `C` bool (1 byte).
    Bool(bool),
    /// `I` int32.
    I32(i32),
    /// `F` float32.
    F32(f32),
    /// `D` float64.
    F64(f64),
    /// `L` int64.
    I64(i64),
    /// `S` string (raw bytes; FBX object names use `\x00\x01` as a separator).
    String(Vec<u8>),
    /// `R` raw bytes.
    Raw(Vec<u8>),
    /// `f` float32 array.
    ArrayF32(Vec<f32>),
    /// `d` float64 array.
    ArrayF64(Vec<f64>),
    /// `i` int32 array.
    ArrayI32(Vec<i32>),
    /// `l` int64 array.
    ArrayI64(Vec<i64>),
    /// `b` bool array (one byte per element).
    ArrayBool(Vec<u8>),
}

impl FbxProp {
    /// Integer view of an integer-like property, if it is one.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            FbxProp::I16(v) => Some(i64::from(*v)),
            FbxProp::I32(v) => Some(i64::from(*v)),
            FbxProp::I64(v) => Some(*v),
            _ => None,
        }
    }

    /// Float view of a number property, if it is one.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            FbxProp::F32(v) => Some(f64::from(*v)),
            FbxProp::F64(v) => Some(*v),
            _ => None,
        }
    }

    /// String view of a string property, if it is one.
    pub fn as_str_bytes(&self) -> Option<&[u8]> {
        match self {
            FbxProp::String(bytes) => Some(bytes.as_slice()),
            _ => None,
        }
    }
}

/// One binary FBX node record.
#[derive(Clone, Debug, PartialEq)]
pub struct FbxNode {
    /// Node name (`Geometry`, `Model`, `P`, `C`, ...).
    pub name: String,
    /// Property values in order.
    pub props: Vec<FbxProp>,
    /// Child nodes in order.
    pub children: Vec<FbxNode>,
}

impl FbxNode {
    /// Build a node.
    pub fn new(name: &str, props: Vec<FbxProp>, children: Vec<FbxNode>) -> Self {
        Self {
            name: name.to_owned(),
            props,
            children,
        }
    }

    /// First child with this exact name.
    pub fn child(&self, name: &str) -> Option<&FbxNode> {
        self.children.iter().find(|child| child.name == name)
    }

    /// All children with this exact name.
    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a FbxNode> {
        self.children.iter().filter(move |child| child.name == name)
    }

    /// Property at `index`.
    pub fn prop(&self, index: usize) -> Option<&FbxProp> {
        self.props.get(index)
    }
}

fn export_error(message: impl Into<String>) -> MuslinError {
    MuslinError::Export(message.into())
}

/// True when `bytes` start with the binary FBX magic.
pub fn is_fbx_binary(bytes: &[u8]) -> bool {
    bytes.starts_with(FBX_BINARY_MAGIC)
}

/// Serialize one property list entry into `out`.
fn write_prop(out: &mut Vec<u8>, prop: &FbxProp) -> Result<()> {
    match prop {
        FbxProp::I16(v) => {
            out.push(b'Y');
            out.extend_from_slice(&v.to_le_bytes());
        }
        FbxProp::Bool(v) => {
            out.push(b'C');
            out.push(u8::from(*v));
        }
        FbxProp::I32(v) => {
            out.push(b'I');
            out.extend_from_slice(&v.to_le_bytes());
        }
        FbxProp::F32(v) => {
            out.push(b'F');
            out.extend_from_slice(&v.to_le_bytes());
        }
        FbxProp::F64(v) => {
            out.push(b'D');
            out.extend_from_slice(&v.to_le_bytes());
        }
        FbxProp::I64(v) => {
            out.push(b'L');
            out.extend_from_slice(&v.to_le_bytes());
        }
        FbxProp::String(bytes) | FbxProp::Raw(bytes) => {
            if bytes.len() > MAX_STRING_BYTES {
                return Err(export_error(format!(
                    "FBX binary string property is {} bytes, over the {} byte limit",
                    bytes.len(),
                    MAX_STRING_BYTES
                )));
            }
            out.push(if matches!(prop, FbxProp::Raw(_)) {
                b'R'
            } else {
                b'S'
            });
            out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            out.extend_from_slice(bytes);
        }
        FbxProp::ArrayF32(values) => {
            let mut raw = Vec::with_capacity(values.len() * 4);
            for value in values {
                raw.extend_from_slice(&value.to_le_bytes());
            }
            write_array(out, b'f', values.len(), &raw)?;
        }
        FbxProp::ArrayF64(values) => {
            let mut raw = Vec::with_capacity(values.len() * 8);
            for value in values {
                raw.extend_from_slice(&value.to_le_bytes());
            }
            write_array(out, b'd', values.len(), &raw)?;
        }
        FbxProp::ArrayI32(values) => {
            let mut raw = Vec::with_capacity(values.len() * 4);
            for value in values {
                raw.extend_from_slice(&value.to_le_bytes());
            }
            write_array(out, b'i', values.len(), &raw)?;
        }
        FbxProp::ArrayI64(values) => {
            let mut raw = Vec::with_capacity(values.len() * 8);
            for value in values {
                raw.extend_from_slice(&value.to_le_bytes());
            }
            write_array(out, b'l', values.len(), &raw)?;
        }
        FbxProp::ArrayBool(values) => write_array(out, b'b', values.len(), values)?,
    }
    Ok(())
}

/// Write the array header and payload; use zlib (encoding 1) only when it is smaller.
fn write_array(out: &mut Vec<u8>, type_code: u8, count: usize, raw: &[u8]) -> Result<()> {
    if count > MAX_ARRAY_ELEMENTS {
        return Err(export_error(format!(
            "FBX binary array has {count} elements, over the {MAX_ARRAY_ELEMENTS} element limit"
        )));
    }
    out.push(type_code);
    out.extend_from_slice(&(count as u32).to_le_bytes());
    if !raw.is_empty() {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(raw).map_err(|err| {
            export_error(format!("FBX binary array zlib compression failed: {err}"))
        })?;
        let compressed = encoder
            .finish()
            .map_err(|err| export_error(format!("FBX binary array zlib finish failed: {err}")))?;
        if compressed.len() < raw.len() {
            out.extend_from_slice(&1u32.to_le_bytes());
            out.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
            out.extend_from_slice(&compressed);
            return Ok(());
        }
    }
    // Raw arrays (encoding 0) still declare the payload byte length in the
    // compressed-length field; third-party readers (Blender) read that many
    // bytes and do not infer the size from the element count.
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
    out.extend_from_slice(raw);
    Ok(())
}

fn write_props(out: &mut Vec<u8>, props: &[FbxProp]) -> Result<usize> {
    let start = out.len();
    for prop in props {
        write_prop(out, prop)?;
    }
    Ok(out.len() - start)
}

/// Serialize one node record; version 7400 (32-bit offsets, 13-byte null records).
fn write_node(out: &mut Vec<u8>, node: &FbxNode) -> Result<()> {
    if node.name.len() > MAX_NAME_BYTES {
        return Err(export_error(format!(
            "FBX binary node name '{}' is too long ({} bytes)",
            node.name.chars().take(32).collect::<String>(),
            node.name.len()
        )));
    }
    let start = out.len();
    // Reserve the fixed header: endOffset u32, numProperties u32, propertyListLen u32, nameLen u8.
    out.extend_from_slice(&[0u8; 13]);
    out.extend_from_slice(node.name.as_bytes());
    let prop_len = write_props(out, &node.props)?;
    if node.children.is_empty() {
        let end = out.len();
        out.extend_from_slice(&[0u8; 0]);
        let end_u32 = u32::try_from(end)
            .map_err(|_| export_error("FBX binary file exceeds the 4 GiB 32-bit record limit"))?;
        out[start..start + 4].copy_from_slice(&end_u32.to_le_bytes());
        out[start + 4..start + 8].copy_from_slice(&(node.props.len() as u32).to_le_bytes());
        out[start + 8..start + 12].copy_from_slice(&(prop_len as u32).to_le_bytes());
        out[start + 12] = node.name.len() as u8;
        return Ok(());
    }
    for child in &node.children {
        write_node(out, child)?;
    }
    // Null record closes the child list and is included in endOffset.
    out.extend_from_slice(&[0u8; 13]);
    let end = out.len();
    let end_u32 = u32::try_from(end)
        .map_err(|_| export_error("FBX binary file exceeds the 4 GiB 32-bit record limit"))?;
    out[start..start + 4].copy_from_slice(&end_u32.to_le_bytes());
    out[start + 4..start + 8].copy_from_slice(&(node.props.len() as u32).to_le_bytes());
    out[start + 8..start + 12].copy_from_slice(&(prop_len as u32).to_le_bytes());
    out[start + 12] = node.name.len() as u8;
    Ok(())
}

/// Serialize a root node list as a binary FBX 7.4 file.
pub fn write_fbx_binary_file(roots: &[FbxNode]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    out.extend_from_slice(FBX_BINARY_MAGIC);
    out.extend_from_slice(&FBX_BINARY_VERSION.to_le_bytes());
    for root in roots {
        write_node(&mut out, root)?;
    }
    // End of the top-level node list, then the footer.
    out.extend_from_slice(&[0u8; 13]);
    out.extend_from_slice(&FOOTER_ID);
    out.extend_from_slice(&[0u8; 4]);
    out.extend_from_slice(&[0u8; 120]);
    out.extend_from_slice(&FOOTER_MAGIC);
    u32::try_from(out.len())
        .map_err(|_| export_error("FBX binary file exceeds the 4 GiB 32-bit record limit"))?;
    Ok(out)
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
    version: u32,
    nodes: usize,
}

impl<'a> Cursor<'a> {
    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    fn take(&mut self, len: usize, what: &str) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| export_error("FBX binary offset overflow"))?;
        if end > self.bytes.len() {
            return Err(export_error(format!(
                "FBX binary file is truncated at byte {} while reading {what} ({len} bytes)",
                self.pos
            )));
        }
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self, what: &str) -> Result<u8> {
        Ok(self.take(1, what)?[0])
    }

    fn u32(&mut self, what: &str) -> Result<u32> {
        let bytes = self.take(4, what)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn u64(&mut self, what: &str) -> Result<u64> {
        let bytes = self.take(8, what)?;
        let mut arr = [0u8; 8];
        arr.copy_from_slice(bytes);
        Ok(u64::from_le_bytes(arr))
    }

    fn u16(&mut self, what: &str) -> Result<u16> {
        let bytes = self.take(2, what)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn i32(&mut self, what: &str) -> Result<i32> {
        let bytes = self.take(4, what)?;
        Ok(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn i64(&mut self, what: &str) -> Result<i64> {
        let bytes = self.take(8, what)?;
        let mut arr = [0u8; 8];
        arr.copy_from_slice(bytes);
        Ok(i64::from_le_bytes(arr))
    }

    fn f32(&mut self, what: &str) -> Result<f32> {
        let bytes = self.take(4, what)?;
        Ok(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn f64(&mut self, what: &str) -> Result<f64> {
        let bytes = self.take(8, what)?;
        let mut arr = [0u8; 8];
        arr.copy_from_slice(bytes);
        Ok(f64::from_le_bytes(arr))
    }

    fn read_array_raw(&mut self, _type_code: u8, elem_size: usize) -> Result<Vec<u8>> {
        let count = self.u32("array length")? as usize;
        if count > MAX_ARRAY_ELEMENTS {
            return Err(export_error(format!(
                "FBX binary array has {count} elements, over the {MAX_ARRAY_ELEMENTS} element limit"
            )));
        }
        let encoding = self.u32("array encoding")?;
        let compressed_len = self.u32("array compressed length")? as usize;
        let expected = count
            .checked_mul(elem_size)
            .ok_or_else(|| export_error("FBX binary array length overflows"))?;
        if expected > MAX_DECOMPRESSED_BYTES {
            return Err(export_error(format!(
                "FBX binary array needs {expected} bytes, over the {MAX_DECOMPRESSED_BYTES} byte limit"
            )));
        }
        match encoding {
            0 => {
                if compressed_len != 0 && compressed_len != expected {
                    return Err(export_error(format!(
                        "FBX binary raw array declares compressed length {compressed_len} for {expected} raw bytes"
                    )));
                }
                let raw = self.take(expected, "array payload")?;
                Ok(raw.to_vec())
            }
            1 => {
                if compressed_len > MAX_DECOMPRESSED_BYTES {
                    return Err(export_error(format!(
                        "FBX binary compressed array payload is {compressed_len} bytes, over the limit"
                    )));
                }
                let payload = self.take(compressed_len, "compressed array payload")?;
                let mut decoder = ZlibDecoder::new(payload);
                let mut raw = Vec::with_capacity(expected.min(1 << 20));
                let mut limited = (&mut decoder).take((expected + 1) as u64);
                limited.read_to_end(&mut raw).map_err(|err| {
                    export_error(format!("FBX binary array zlib stream is invalid: {err}"))
                })?;
                if raw.len() != expected {
                    return Err(export_error(format!(
                        "FBX binary array zlib stream decoded to {} bytes, expected {expected}",
                        raw.len()
                    )));
                }
                Ok(raw)
            }
            other => Err(export_error(format!(
                "FBX binary array uses unknown encoding {other} (expected 0 raw or 1 zlib)"
            ))),
        }
    }

    fn read_prop(&mut self) -> Result<FbxProp> {
        let type_code = self.u8("property type")?;
        match type_code {
            b'Y' => Ok(FbxProp::I16(self.u16("int16 property")? as i16)),
            b'C' => Ok(FbxProp::Bool(self.u8("bool property")? != 0)),
            b'I' => Ok(FbxProp::I32(self.i32("int32 property")?)),
            b'F' => Ok(FbxProp::F32(self.f32("float32 property")?)),
            b'D' => Ok(FbxProp::F64(self.f64("float64 property")?)),
            b'L' => Ok(FbxProp::I64(self.i64("int64 property")?)),
            b'S' | b'R' => {
                let len = self.u32("string length")? as usize;
                let limit = if type_code == b'S' {
                    MAX_STRING_BYTES
                } else {
                    MAX_RAW_BYTES
                };
                if len > limit {
                    return Err(export_error(format!(
                        "FBX binary string property is {len} bytes, over the {limit} byte limit"
                    )));
                }
                let bytes = self.take(len, "string property")?.to_vec();
                Ok(if type_code == b'S' {
                    FbxProp::String(bytes)
                } else {
                    FbxProp::Raw(bytes)
                })
            }
            b'f' => {
                let raw = self.read_array_raw(b'f', 4)?;
                Ok(FbxProp::ArrayF32(
                    raw.as_chunks::<4>()
                        .0
                        .iter()
                        .map(|c| f32::from_le_bytes(*c))
                        .collect(),
                ))
            }
            b'd' => {
                let raw = self.read_array_raw(b'd', 8)?;
                Ok(FbxProp::ArrayF64(
                    raw.as_chunks::<8>()
                        .0
                        .iter()
                        .map(|c| f64::from_le_bytes(*c))
                        .collect(),
                ))
            }
            b'i' => {
                let raw = self.read_array_raw(b'i', 4)?;
                Ok(FbxProp::ArrayI32(
                    raw.as_chunks::<4>()
                        .0
                        .iter()
                        .map(|c| i32::from_le_bytes(*c))
                        .collect(),
                ))
            }
            b'l' => {
                let raw = self.read_array_raw(b'l', 8)?;
                Ok(FbxProp::ArrayI64(
                    raw.as_chunks::<8>()
                        .0
                        .iter()
                        .map(|c| i64::from_le_bytes(*c))
                        .collect(),
                ))
            }
            b'b' => {
                let raw = self.read_array_raw(b'b', 1)?;
                Ok(FbxProp::ArrayBool(raw))
            }
            other => Err(export_error(format!(
                "FBX binary property type 0x{other:02x} at byte {} is not supported",
                self.pos - 1
            ))),
        }
    }

    fn null_record_len(&self) -> usize {
        if self.version >= 7500 {
            25
        } else {
            13
        }
    }

    /// Parse one node record. Returns `None` for a null record (end of a sibling list).
    fn read_node(&mut self, depth: usize) -> Result<Option<FbxNode>> {
        if depth > MAX_DEPTH {
            return Err(export_error(format!(
                "FBX binary node nesting is deeper than {MAX_DEPTH}"
            )));
        }
        let start = self.pos;
        let (end_offset, num_props, prop_list_len, name_len) = if self.version >= 7500 {
            (
                self.u64("record end offset")?,
                self.u64("record property count")?,
                self.u64("record property list length")?,
                self.u8("record name length")? as usize,
            )
        } else {
            (
                u64::from(self.u32("record end offset")?),
                u64::from(self.u32("record property count")?),
                u64::from(self.u32("record property list length")?),
                self.u8("record name length")? as usize,
            )
        };
        if end_offset == 0 && num_props == 0 && prop_list_len == 0 && name_len == 0 {
            // Null record: the 13 (or 25) bytes were just consumed.
            return Ok(None);
        }
        self.nodes += 1;
        if self.nodes > MAX_NODES {
            return Err(export_error(format!(
                "FBX binary file has more than {MAX_NODES} nodes"
            )));
        }
        if name_len == 0 || name_len > MAX_NAME_BYTES {
            return Err(export_error(format!(
                "FBX binary node at byte {start} has an invalid name length {name_len}"
            )));
        }
        if num_props as usize > MAX_PROPS_PER_NODE {
            return Err(export_error(format!(
                "FBX binary node at byte {start} has {num_props} properties, over the {MAX_PROPS_PER_NODE} limit"
            )));
        }
        if prop_list_len as usize > MAX_DECOMPRESSED_BYTES {
            return Err(export_error(format!(
                "FBX binary node at byte {start} has a {prop_list_len} byte property list, over the limit"
            )));
        }
        if end_offset < self.pos as u64 {
            return Err(export_error(format!(
                "FBX binary node at byte {start} has end offset {end_offset} before its header (bad offset)"
            )));
        }
        if end_offset > self.bytes.len() as u64 {
            return Err(export_error(format!(
                "FBX binary node at byte {start} has end offset {end_offset} past the end of the {} byte file (truncated or bad offset)",
                self.bytes.len()
            )));
        }
        let name_bytes = self.take(name_len, "node name")?;
        let name = String::from_utf8_lossy(name_bytes).into_owned();
        let props_start = self.pos;
        let mut props = Vec::with_capacity(num_props.min(64) as usize);
        for _ in 0..num_props {
            props.push(self.read_prop()?);
        }
        let consumed = self.pos - props_start;
        if consumed != prop_list_len as usize {
            return Err(export_error(format!(
                "FBX binary node '{name}' at byte {start} declares {prop_list_len} property bytes but its properties take {consumed} bytes (bad property list length)"
            )));
        }
        let end = end_offset as usize;
        let mut children = Vec::new();
        if self.pos < end {
            loop {
                if self.pos == end {
                    break;
                }
                if end - self.pos < self.null_record_len() && end - self.pos < 13 {
                    return Err(export_error(format!(
                        "FBX binary node '{name}' at byte {start} ends inside a null record (bad offset)"
                    )));
                }
                match self.read_node(depth + 1)? {
                    Some(child) => children.push(child),
                    None => break,
                }
            }
        }
        if self.pos != end {
            return Err(export_error(format!(
                "FBX binary node '{name}' at byte {start} ends at byte {} but its end offset is {end} (bad offset)",
                self.pos
            )));
        }
        Ok(Some(FbxNode {
            name,
            props,
            children,
        }))
    }
}

/// Parse a binary FBX file into its root node list. Accepts versions 7100 to 7700; version
/// 7500 and newer use 64-bit record offsets and 25-byte null records.
pub fn read_fbx_binary_file(bytes: &[u8]) -> Result<Vec<FbxNode>> {
    if !is_fbx_binary(bytes) {
        return Err(export_error(
            "FBX binary header is missing: the file does not start with 'Kaydara FBX Binary  \\x00\\x1a\\x00'",
        ));
    }
    if bytes.len() < HEADER_LEN {
        return Err(export_error(format!(
            "FBX binary file is truncated: {} bytes is shorter than the {HEADER_LEN} byte header",
            bytes.len()
        )));
    }
    let version = u32::from_le_bytes([bytes[23], bytes[24], bytes[25], bytes[26]]);
    if !(MIN_READ_VERSION..=MAX_READ_VERSION).contains(&version) {
        return Err(export_error(format!(
            "FBX binary version {version} is not supported (supported versions are {MIN_READ_VERSION} to {MAX_READ_VERSION}; 7400 is written)"
        )));
    }
    let mut cursor = Cursor {
        bytes,
        pos: HEADER_LEN,
        version,
        nodes: 0,
    };
    let mut roots = Vec::new();
    loop {
        // A top-level null record ends the node list; the footer follows and is not validated.
        let before = cursor.pos;
        if cursor.remaining() >= cursor.null_record_len() {
            let null_len = cursor.null_record_len();
            let slot = &bytes[before..before + null_len];
            if slot.iter().all(|&b| b == 0) {
                break;
            }
        }
        match cursor.read_node(0)? {
            Some(node) => roots.push(node),
            None => break,
        }
    }
    if roots.is_empty() {
        return Err(export_error(
            "FBX binary file has no top-level nodes".to_owned(),
        ));
    }
    Ok(roots)
}

// ---------------------------------------------------------------------------------------------
// High-level mesh + rig + skin + clip layer
// ---------------------------------------------------------------------------------------------

const GEOM_ID_BASE: i64 = 1_000_000;
const MODEL_ID_BASE: i64 = 2_000_000;
const MATERIAL_ID_BASE: i64 = 3_000_000;
const JOINT_ATTR_ID_BASE: i64 = 4_000_000;
const JOINT_MODEL_ID_BASE: i64 = 5_000_000;
const POSE_ID: i64 = 6_000_000;
const SKIN_ID_BASE: i64 = 6_100_000;
const CLUSTER_ID_BASE: i64 = 6_500_000;
const STACK_ID_BASE: i64 = 7_000_000;
const LAYER_ID_BASE: i64 = 7_100_000;
const CURVE_NODE_ID_BASE: i64 = 7_200_000;
const CURVE_ID_BASE: i64 = 7_300_000;
/// Maximum skin influences per vertex stored by `RigData`.
const MAX_INFLUENCES: usize = 4;

/// Result of reading a binary (or ASCII) FBX file through the Muslin importer.
#[derive(Clone, Debug)]
pub struct FbxImport {
    /// Mesh document (positions, normals, UVs, triangles, groups, materials).
    pub document: MeshDocument,
    /// Rig, skin weights and clips when the file carries a skeleton; `None` for mesh-only files.
    pub rig: Option<RigData>,
    /// Source format: `fbx_binary` or `fbx_ascii`.
    pub format: String,
    /// Non-fatal notes (for example a clip that had to be converted from Euler curves).
    pub warnings: Vec<String>,
}

fn s_prop(text: &str) -> FbxProp {
    FbxProp::String(text.as_bytes().to_vec())
}

fn obj_name(class: &str, name: &str) -> FbxProp {
    // Standard FBX object name: "Name\x00\x01Class".
    let mut bytes = name.as_bytes().to_vec();
    bytes.extend_from_slice(b"\x00\x01");
    bytes.extend_from_slice(class.as_bytes());
    FbxProp::String(bytes)
}

/// Name part before the `\x00\x01` separator of an FBX object name property.
fn display_name(bytes: &[u8]) -> String {
    match bytes.windows(2).position(|w| w == b"\x00\x01") {
        Some(pos) => String::from_utf8_lossy(&bytes[..pos]).into_owned(),
        None => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn p_node(name: &str, type_name: &str, values: Vec<FbxProp>) -> FbxNode {
    // The third string is the FBX property label. Standard readers (Blender)
    // check it: doubles use "Number", ints "Integer", colours "Color"; the
    // short aliases ("Number", "KTime") carry an empty label.
    let label = match type_name {
        "double" => "Number",
        "int" => "Integer",
        "KTime" => "Time",
        _ => "",
    };
    let mut props = vec![s_prop(name), s_prop(type_name), s_prop(label), s_prop("A")];
    props.extend(values);
    FbxNode::new("P", props, Vec::new())
}

fn p_vec3(name: &str, type_name: &str, values: [f64; 3]) -> FbxNode {
    p_node(
        name,
        type_name,
        vec![
            FbxProp::F64(values[0]),
            FbxProp::F64(values[1]),
            FbxProp::F64(values[2]),
        ],
    )
}

fn p_string(name: &str, type_name: &str, value: &str) -> FbxNode {
    p_node(name, type_name, vec![s_prop(value)])
}

/// Values of a `Properties70` `P` entry named `name`, skipping the four leading strings.
fn p_values<'a>(node: &'a FbxNode, name: &str) -> Option<Vec<&'a FbxProp>> {
    let props70 = node.child("Properties70")?;
    for p in props70.children_named("P") {
        let Some(first) = p.prop(0).and_then(FbxProp::as_str_bytes) else {
            continue;
        };
        if first == name.as_bytes() {
            return Some(p.props.iter().skip(4).collect());
        }
    }
    None
}

fn p_f64_triple(node: &FbxNode, name: &str) -> Option<[f64; 3]> {
    let values = p_values(node, name)?;
    if values.len() < 3 {
        return None;
    }
    Some([
        values[0].as_f64()?,
        values[1].as_f64()?,
        values[2].as_f64()?,
    ])
}

fn p_f64(node: &FbxNode, name: &str) -> Option<f64> {
    p_values(node, name)?.first().and_then(|p| p.as_f64())
}

fn p_text(node: &FbxNode, name: &str) -> Option<String> {
    p_values(node, name)?
        .first()?
        .as_str_bytes()
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
}

/// Translation matrix in the FBX 4x4 row-vector layout (translation in the last row).
fn translation_matrix(offset: [f64; 3]) -> [f64; 16] {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, offset[0], offset[1],
        offset[2], 1.0,
    ]
}

fn identity_matrix() -> [f64; 16] {
    translation_matrix([0.0, 0.0, 0.0])
}

fn seconds_to_ticks(seconds: f64) -> i64 {
    (seconds * FBX_TICKS_PER_SECOND as f64).round() as i64
}

fn ticks_to_seconds(ticks: i64) -> f64 {
    ticks as f64 / FBX_TICKS_PER_SECOND as f64
}

fn quat_mul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

fn quat_from_axis(axis: [f64; 3], angle: f64) -> [f64; 4] {
    let half = angle * 0.5;
    let s = half.sin();
    [axis[0] * s, axis[1] * s, axis[2] * s, half.cos()]
}

/// Convert a unit quaternion `[x, y, z, w]` to FBX Euler XYZ angles in degrees
/// (`R = Rz * Ry * Rx`, the FBX default rotation order XYZ).
fn quat_to_euler_xyz_deg(q: [f64; 4]) -> [f64; 3] {
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let r00 = 1.0 - 2.0 * (y * y + z * z);
    let r01 = 2.0 * (x * y - w * z);
    let r10 = 2.0 * (x * y + w * z);
    let r11 = 1.0 - 2.0 * (x * x + z * z);
    let r20 = 2.0 * (x * z - w * y);
    let r21 = 2.0 * (y * z + w * x);
    let r22 = 1.0 - 2.0 * (x * x + y * y);
    let sin_b = (-r20).clamp(-1.0, 1.0);
    let b = sin_b.asin();
    let (a, c) = if sin_b.abs() > 0.999_999 {
        (0.0, (-r01).atan2(r11))
    } else {
        (r21.atan2(r22), r10.atan2(r00))
    };
    [a.to_degrees(), b.to_degrees(), c.to_degrees()]
}

/// Convert FBX Euler XYZ angles in degrees back to a quaternion `[x, y, z, w]`.
fn euler_xyz_deg_to_quat(euler: [f64; 3]) -> [f64; 4] {
    let a = euler[0].to_radians();
    let b = euler[1].to_radians();
    let c = euler[2].to_radians();
    let qx = quat_from_axis([1.0, 0.0, 0.0], a);
    let qy = quat_from_axis([0.0, 1.0, 0.0], b);
    let qz = quat_from_axis([0.0, 0.0, 1.0], c);
    let q = quat_mul(quat_mul(qz, qy), qx);
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if len > 0.0 {
        [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

/// Per-piece geometry split used by both the writer and the reader.
struct GroupMesh {
    name: String,
    local_vertices: Vec<u32>,
    polygon_indices: Vec<i32>,
    normals: Vec<f64>,
    uvs: Vec<f64>,
    uv_indices: Vec<i32>,
}

fn group_meshes(document: &MeshDocument) -> Vec<GroupMesh> {
    let group_count = document.groups.len().max(
        document
            .triangle_groups
            .iter()
            .copied()
            .max()
            .map_or(0, |m| m + 1),
    );
    let mut result = Vec::new();
    for group in 0..group_count {
        let tri_indices: Vec<usize> = document
            .triangle_groups
            .iter()
            .enumerate()
            .filter_map(|(ti, &g)| (g == group).then_some(ti))
            .collect();
        if tri_indices.is_empty() {
            continue;
        }
        let mut used: BTreeSet<u32> = BTreeSet::new();
        for &ti in &tri_indices {
            for &v in &document.triangles[ti] {
                used.insert(v);
            }
        }
        let local_vertices: Vec<u32> = used.into_iter().collect();
        let mut local_map: BTreeMap<u32, i32> = BTreeMap::new();
        for (li, &gv) in local_vertices.iter().enumerate() {
            local_map.insert(gv, li as i32);
        }
        let mut polygon_indices = Vec::with_capacity(tri_indices.len() * 3);
        let mut normals = Vec::with_capacity(tri_indices.len() * 9);
        let mut uv_indices = Vec::with_capacity(tri_indices.len() * 3);
        for &ti in &tri_indices {
            let tri = document.triangles[ti];
            for (k, &gv) in tri.iter().enumerate() {
                let li = local_map[&gv];
                if k == 2 {
                    polygon_indices.push(-li - 1);
                } else {
                    polygon_indices.push(li);
                }
                let n = document
                    .normals
                    .get(gv as usize)
                    .copied()
                    .unwrap_or([0.0, 0.0, 1.0]);
                normals.extend_from_slice(&n);
                uv_indices.push(li);
            }
        }
        let mut uvs = Vec::with_capacity(local_vertices.len() * 2);
        for &gv in &local_vertices {
            let uv = document.uvs.get(gv as usize).copied().unwrap_or([0.0, 0.0]);
            uvs.extend_from_slice(&uv);
        }
        let name = document
            .groups
            .get(group)
            .cloned()
            .unwrap_or_else(|| format!("piece_{group}"));
        result.push(GroupMesh {
            name,
            local_vertices,
            polygon_indices,
            normals,
            uvs,
            uv_indices,
        });
    }
    result
}

fn geometry_node(geom_id: i64, group: &GroupMesh, document: &MeshDocument) -> FbxNode {
    let mut vertices = Vec::with_capacity(group.local_vertices.len() * 3);
    for &gv in &group.local_vertices {
        let p = document.positions_m[gv as usize];
        vertices.extend_from_slice(&p);
    }
    FbxNode::new(
        "Geometry",
        vec![
            FbxProp::I64(geom_id),
            obj_name("Geometry", &group.name),
            s_prop("Mesh"),
        ],
        vec![
            FbxNode::new("GeometryVersion", vec![FbxProp::I32(124)], Vec::new()),
            FbxNode::new("Vertices", vec![FbxProp::ArrayF64(vertices)], Vec::new()),
            FbxNode::new(
                "PolygonVertexIndex",
                vec![FbxProp::ArrayI32(group.polygon_indices.clone())],
                Vec::new(),
            ),
            FbxNode::new(
                "LayerElementNormal",
                vec![FbxProp::I32(0)],
                vec![
                    FbxNode::new("Version", vec![FbxProp::I32(101)], Vec::new()),
                    FbxNode::new("Name", vec![s_prop("Normals")], Vec::new()),
                    FbxNode::new(
                        "MappingInformationType",
                        vec![s_prop("ByPolygonVertex")],
                        Vec::new(),
                    ),
                    FbxNode::new(
                        "ReferenceInformationType",
                        vec![s_prop("Direct")],
                        Vec::new(),
                    ),
                    FbxNode::new(
                        "Normals",
                        vec![FbxProp::ArrayF64(group.normals.clone())],
                        Vec::new(),
                    ),
                ],
            ),
            FbxNode::new(
                "LayerElementUV",
                vec![FbxProp::I32(0)],
                vec![
                    FbxNode::new("Version", vec![FbxProp::I32(101)], Vec::new()),
                    FbxNode::new("Name", vec![s_prop("UVMap")], Vec::new()),
                    FbxNode::new(
                        "MappingInformationType",
                        vec![s_prop("ByPolygonVertex")],
                        Vec::new(),
                    ),
                    FbxNode::new(
                        "ReferenceInformationType",
                        vec![s_prop("IndexToDirect")],
                        Vec::new(),
                    ),
                    FbxNode::new("UV", vec![FbxProp::ArrayF64(group.uvs.clone())], Vec::new()),
                    FbxNode::new(
                        "UVIndex",
                        vec![FbxProp::ArrayI32(group.uv_indices.clone())],
                        Vec::new(),
                    ),
                ],
            ),
            FbxNode::new(
                "LayerElementMaterial",
                vec![FbxProp::I32(0)],
                vec![
                    FbxNode::new("Version", vec![FbxProp::I32(101)], Vec::new()),
                    FbxNode::new("Name", vec![s_prop("Materials")], Vec::new()),
                    FbxNode::new(
                        "MappingInformationType",
                        vec![s_prop("AllSame")],
                        Vec::new(),
                    ),
                    FbxNode::new(
                        "ReferenceInformationType",
                        vec![s_prop("IndexToDirect")],
                        Vec::new(),
                    ),
                    FbxNode::new("Materials", vec![FbxProp::ArrayI32(vec![0])], Vec::new()),
                ],
            ),
            FbxNode::new(
                "Layer",
                vec![FbxProp::I32(0)],
                vec![
                    FbxNode::new("Version", vec![FbxProp::I32(100)], Vec::new()),
                    FbxNode::new(
                        "LayerElement",
                        Vec::new(),
                        vec![
                            FbxNode::new("Type", vec![s_prop("LayerElementNormal")], Vec::new()),
                            FbxNode::new("TypedIndex", vec![FbxProp::I32(0)], Vec::new()),
                        ],
                    ),
                    FbxNode::new(
                        "LayerElement",
                        Vec::new(),
                        vec![
                            FbxNode::new("Type", vec![s_prop("LayerElementUV")], Vec::new()),
                            FbxNode::new("TypedIndex", vec![FbxProp::I32(0)], Vec::new()),
                        ],
                    ),
                    FbxNode::new(
                        "LayerElement",
                        Vec::new(),
                        vec![
                            FbxNode::new("Type", vec![s_prop("LayerElementMaterial")], Vec::new()),
                            FbxNode::new("TypedIndex", vec![FbxProp::I32(0)], Vec::new()),
                        ],
                    ),
                ],
            ),
        ],
    )
}

fn material_node(mat_id: i64, material: &MeshMaterial) -> FbxNode {
    let base = material.base_color;
    let sheen = material.sheen_color.unwrap_or([0.2, 0.2, 0.2]);
    let mut props = vec![
        p_node(
            "DiffuseColor",
            "Color",
            vec![
                FbxProp::F64(f64::from(base[0])),
                FbxProp::F64(f64::from(base[1])),
                FbxProp::F64(f64::from(base[2])),
            ],
        ),
        p_node("DiffuseFactor", "Number", vec![FbxProp::F64(1.0)]),
        p_node(
            "SpecularColor",
            "Color",
            vec![
                FbxProp::F64(f64::from(sheen[0])),
                FbxProp::F64(f64::from(sheen[1])),
                FbxProp::F64(f64::from(sheen[2])),
            ],
        ),
        p_node("SpecularFactor", "Number", vec![FbxProp::F64(0.0)]),
        p_node(
            "MuslinRoughness",
            "Number",
            vec![FbxProp::F64(f64::from(material.roughness))],
        ),
        p_node(
            "MuslinMetallic",
            "Number",
            vec![FbxProp::F64(f64::from(material.metallic))],
        ),
    ];
    if let Some(sheen_color) = material.sheen_color {
        props.push(p_node(
            "MuslinSheenColor",
            "Color",
            vec![
                FbxProp::F64(f64::from(sheen_color[0])),
                FbxProp::F64(f64::from(sheen_color[1])),
                FbxProp::F64(f64::from(sheen_color[2])),
            ],
        ));
    }
    if let Some(sheen_roughness) = material.sheen_roughness {
        props.push(p_node(
            "MuslinSheenRoughness",
            "Number",
            vec![FbxProp::F64(f64::from(sheen_roughness))],
        ));
    }
    FbxNode::new(
        "Material",
        vec![
            FbxProp::I64(mat_id),
            obj_name("Material", &material.name),
            s_prop(""),
        ],
        vec![
            FbxNode::new("Version", vec![FbxProp::I32(102)], Vec::new()),
            FbxNode::new("ShadingModel", vec![s_prop("lambert")], Vec::new()),
            FbxNode::new("MultiLayer", vec![FbxProp::I32(0)], Vec::new()),
            FbxNode::new("Properties70", Vec::new(), props),
        ],
    )
}

fn connection(kind: &str, child: i64, parent: i64) -> FbxNode {
    FbxNode::new(
        "C",
        vec![s_prop(kind), FbxProp::I64(child), FbxProp::I64(parent)],
        Vec::new(),
    )
}

fn property_connection(kind: &str, child: i64, parent: i64, property: &str) -> FbxNode {
    FbxNode::new(
        "C",
        vec![
            s_prop(kind),
            FbxProp::I64(child),
            FbxProp::I64(parent),
            s_prop(property),
        ],
        Vec::new(),
    )
}

/// Export a mesh document plus an optional rig (joints, skin weights, clips) as binary FBX 7.4.
///
/// `rig` skin arrays must match `document.positions_m.len()` and every global vertex must be used
/// by exactly one piece (group); otherwise a named error is returned. IK handles and the optional
/// secondary rig are not written to FBX.
pub fn export_fbx_binary_rig(
    document: &MeshDocument,
    rig: Option<&RigData>,
    muslin_version: &str,
) -> Result<Vec<u8>> {
    document.validate()?;
    let groups = group_meshes(document);
    if groups.is_empty() {
        return Err(export_error(
            "FBX binary export found no mesh groups with triangles".to_owned(),
        ));
    }
    let materials = if document.materials.is_empty() {
        vec![MeshMaterial::default_named("default")]
    } else {
        document.materials.clone()
    };
    let mut objects: Vec<FbxNode> = Vec::new();
    let mut connections: Vec<FbxNode> = Vec::new();
    for (gi, group) in groups.iter().enumerate() {
        let geom_id = GEOM_ID_BASE + gi as i64;
        let model_id = MODEL_ID_BASE + gi as i64;
        let material_index = document
            .triangle_groups
            .iter()
            .enumerate()
            .find_map(|(ti, &g)| {
                (g == gi).then(|| document.triangle_materials.get(ti).copied().unwrap_or(0))
            })
            .unwrap_or(0)
            .min(materials.len().saturating_sub(1));
        objects.push(geometry_node(geom_id, group, document));
        objects.push(FbxNode::new(
            "Model",
            vec![
                FbxProp::I64(model_id),
                obj_name("Model", &group.name),
                s_prop("Mesh"),
            ],
            vec![
                FbxNode::new("Version", vec![FbxProp::I32(232)], Vec::new()),
                FbxNode::new(
                    "Properties70",
                    Vec::new(),
                    vec![
                        p_vec3("Lcl Translation", "Lcl Translation", [0.0, 0.0, 0.0]),
                        p_vec3("Lcl Rotation", "Lcl Rotation", [0.0, 0.0, 0.0]),
                        p_vec3("Lcl Scaling", "Lcl Scaling", [1.0, 1.0, 1.0]),
                    ],
                ),
            ],
        ));
        connections.push(connection("OO", geom_id, model_id));
        connections.push(connection("OO", model_id, 0));
        connections.push(connection(
            "OO",
            MATERIAL_ID_BASE + material_index as i64,
            model_id,
        ));
    }
    for (mi, material) in materials.iter().enumerate() {
        objects.push(material_node(MATERIAL_ID_BASE + mi as i64, material));
    }

    if let Some(rig) = rig {
        let vertex_count = document.positions_m.len();
        if rig.vertex_joints.len() != vertex_count || rig.vertex_weights.len() != vertex_count {
            return Err(export_error(format!(
                "FBX binary rig skin has {} joint / {} weight rows for a {vertex_count} vertex mesh; cannot attach the skin",
                rig.vertex_joints.len(),
                rig.vertex_weights.len()
            )));
        }
        rig.validate(vertex_count)?;
        if rig.joints.is_empty() {
            return Err(export_error(
                "FBX binary rig has no joints to write".to_owned(),
            ));
        }
        // Global vertex -> (group index, local vertex index). Every vertex belongs to one piece.
        let mut vertex_home: Vec<Option<(usize, usize)>> = vec![None; vertex_count];
        for (gi, group) in groups.iter().enumerate() {
            for (li, &gv) in group.local_vertices.iter().enumerate() {
                let slot = vertex_home.get_mut(gv as usize).ok_or_else(|| {
                    export_error(format!(
                        "FBX binary mesh group '{}' references vertex {gv} outside the {vertex_count} vertex mesh",
                        group.name
                    ))
                })?;
                if slot.is_some() {
                    return Err(export_error(format!(
                        "FBX binary skin export needs vertices used by one piece only; vertex {gv} is used by more than one group"
                    )));
                }
                *slot = Some((gi, li));
            }
        }
        let joint_models: Vec<i64> = (0..rig.joints.len())
            .map(|i| JOINT_MODEL_ID_BASE + i as i64)
            .collect();
        for (index, joint) in rig.joints.iter().enumerate() {
            let attr_id = JOINT_ATTR_ID_BASE + index as i64;
            let model_id = joint_models[index];
            let attr_name = format!("LimbNode_{index}");
            objects.push(FbxNode::new(
                "NodeAttribute",
                vec![
                    FbxProp::I64(attr_id),
                    obj_name("NodeAttribute", &attr_name),
                    s_prop("LimbNode"),
                ],
                vec![
                    FbxNode::new("TypeFlags", vec![s_prop("Skeleton")], Vec::new()),
                    FbxNode::new("Version", vec![FbxProp::I32(0)], Vec::new()),
                ],
            ));
            objects.push(FbxNode::new(
                "Model",
                vec![
                    FbxProp::I64(model_id),
                    obj_name("Model", &joint.name),
                    s_prop("LimbNode"),
                ],
                vec![
                    FbxNode::new("Version", vec![FbxProp::I32(232)], Vec::new()),
                    FbxNode::new(
                        "Properties70",
                        Vec::new(),
                        vec![
                            p_vec3(
                                "Lcl Translation",
                                "Lcl Translation",
                                joint.local_translation_m,
                            ),
                            p_vec3("MuslinRestPosition", "Vector3D", joint.rest_position_m),
                        ],
                    ),
                ],
            ));
            connections.push(connection("OO", attr_id, model_id));
            let parent_id = joint
                .parent
                .and_then(|parent| joint_models.get(parent).copied())
                .unwrap_or(0);
            connections.push(connection("OO", model_id, parent_id));
        }
        // Bind pose.
        let mut pose_children = vec![
            FbxNode::new("Type", vec![s_prop("BindPose")], Vec::new()),
            FbxNode::new("Version", vec![FbxProp::I32(100)], Vec::new()),
            FbxNode::new(
                "NbPoseNodes",
                vec![FbxProp::I32(rig.joints.len() as i32)],
                Vec::new(),
            ),
        ];
        for (index, &model_id) in joint_models.iter().enumerate() {
            pose_children.push(FbxNode::new(
                "PoseNode",
                Vec::new(),
                vec![
                    FbxNode::new("Node", vec![FbxProp::I64(model_id)], Vec::new()),
                    FbxNode::new(
                        "Matrix",
                        vec![FbxProp::ArrayF64(
                            translation_matrix(rig.joints[index].rest_position_m).to_vec(),
                        )],
                        Vec::new(),
                    ),
                ],
            ));
        }
        objects.push(FbxNode::new(
            "Pose",
            vec![
                FbxProp::I64(POSE_ID),
                obj_name("Pose", "BindPose"),
                s_prop(""),
            ],
            pose_children,
        ));
        connections.push(connection("OO", POSE_ID, 0));
        // Skin + clusters: one skin per geometry group that has skinned vertices.
        let mut next_cluster = CLUSTER_ID_BASE;
        for (gi, _group) in groups.iter().enumerate() {
            let mut clusters: Vec<FbxNode> = Vec::new();
            let mut cluster_connections: Vec<FbxNode> = Vec::new();
            let mut any = false;
            for (joint_index, &joint_model) in joint_models.iter().enumerate() {
                let mut indexes: Vec<i32> = Vec::new();
                let mut weights: Vec<f64> = Vec::new();
                let mut slots: Vec<i32> = Vec::new();
                for (gv, home) in vertex_home.iter().enumerate() {
                    let Some((vg, local)) = *home else {
                        continue;
                    };
                    if vg != gi {
                        continue;
                    }
                    let joints_row = rig.vertex_joints[gv];
                    let weights_row = rig.vertex_weights[gv];
                    for slot in 0..MAX_INFLUENCES {
                        if joints_row[slot] as usize == joint_index && weights_row[slot] != 0.0 {
                            indexes.push(local as i32);
                            weights.push(f64::from(weights_row[slot]));
                            slots.push(slot as i32);
                        }
                    }
                }
                if indexes.is_empty() {
                    continue;
                }
                any = true;
                let cluster_id = next_cluster;
                next_cluster += 1;
                let rest = rig.joints[joint_index].rest_position_m;
                let cluster_name = format!("Cluster_{}", rig.joints[joint_index].name);
                clusters.push(FbxNode::new(
                    "Deformer",
                    vec![
                        FbxProp::I64(cluster_id),
                        obj_name("SubDeformer", &cluster_name),
                        s_prop("Cluster"),
                    ],
                    vec![
                        FbxNode::new("Version", vec![FbxProp::I32(100)], Vec::new()),
                        FbxNode::new("Indexes", vec![FbxProp::ArrayI32(indexes)], Vec::new()),
                        FbxNode::new("Weights", vec![FbxProp::ArrayF64(weights)], Vec::new()),
                        FbxNode::new(
                            "Transform",
                            vec![FbxProp::ArrayF64(identity_matrix().to_vec())],
                            Vec::new(),
                        ),
                        FbxNode::new(
                            "TransformLink",
                            vec![FbxProp::ArrayF64(translation_matrix(rest).to_vec())],
                            Vec::new(),
                        ),
                        FbxNode::new("MuslinSlots", vec![FbxProp::ArrayI32(slots)], Vec::new()),
                    ],
                ));
                cluster_connections.push(connection("OO", cluster_id, SKIN_ID_BASE + gi as i64));
                cluster_connections.push(connection("OO", joint_model, cluster_id));
            }
            if any {
                let skin_id = SKIN_ID_BASE + gi as i64;
                objects.push(FbxNode::new(
                    "Deformer",
                    vec![
                        FbxProp::I64(skin_id),
                        obj_name("Deformer", "Skin"),
                        s_prop("Skin"),
                    ],
                    vec![
                        FbxNode::new("Version", vec![FbxProp::I32(101)], Vec::new()),
                        FbxNode::new("Link_DeformAcuracy", vec![FbxProp::F64(50.0)], Vec::new()),
                    ],
                ));
                objects.extend(clusters);
                connections.push(connection("OO", skin_id, GEOM_ID_BASE + gi as i64));
                connections.extend(cluster_connections);
            }
        }
        // Clips.
        let mut next_curve_node = CURVE_NODE_ID_BASE;
        let mut next_curve = CURVE_ID_BASE;
        for (ci, clip) in rig.clips.iter().enumerate() {
            let stack_id = STACK_ID_BASE + ci as i64;
            let layer_id = LAYER_ID_BASE + ci as i64;
            let ticks: Vec<i64> = clip.times_s.iter().map(|t| seconds_to_ticks(*t)).collect();
            let stop_tick = ticks.last().copied().unwrap_or(0);
            let easings = clip
                .easings
                .iter()
                .map(|e| e.as_str())
                .collect::<Vec<_>>()
                .join(",");
            objects.push(FbxNode::new(
                "AnimationStack",
                vec![
                    FbxProp::I64(stack_id),
                    obj_name("AnimStack", &clip.name),
                    s_prop(""),
                ],
                vec![
                    FbxNode::new(
                        "Properties70",
                        Vec::new(),
                        vec![
                            p_node("LocalStart", "KTime", vec![FbxProp::I64(0)]),
                            p_node("LocalStop", "KTime", vec![FbxProp::I64(stop_tick)]),
                            p_node("ReferenceStart", "KTime", vec![FbxProp::I64(0)]),
                            p_node("ReferenceStop", "KTime", vec![FbxProp::I64(stop_tick)]),
                            p_string("MuslinEasing", "KString", &easings),
                        ],
                    ),
                    FbxNode::new(
                        "MuslinClip",
                        vec![
                            FbxProp::ArrayI64(ticks.clone()),
                            s_prop(&easings),
                            FbxProp::I32(rig.source_frame_count.min(i32::MAX as usize) as i32),
                        ],
                        Vec::new(),
                    ),
                ],
            ));
            objects.push(FbxNode::new(
                "AnimationLayer",
                vec![
                    FbxProp::I64(layer_id),
                    obj_name("AnimLayer", "BaseLayer"),
                    s_prop(""),
                ],
                Vec::new(),
            ));
            connections.push(connection("OO", layer_id, stack_id));
            for track in &clip.tracks {
                let joint_index = track.joint;
                let Some(&joint_model) = joint_models.get(joint_index) else {
                    return Err(export_error(format!(
                        "FBX binary clip '{}' references joint {joint_index}, but the rig has {} joints",
                        clip.name,
                        rig.joints.len()
                    )));
                };
                if track.rotations.len() != clip.times_s.len() {
                    return Err(export_error(format!(
                        "FBX binary clip '{}' track joint {joint_index} has {} rotation keys for {} clip times",
                        clip.name,
                        track.rotations.len(),
                        clip.times_s.len()
                    )));
                }
                let node_id = next_curve_node;
                next_curve_node += 1;
                let euler: Vec<[f64; 3]> = track
                    .rotations
                    .iter()
                    .map(|q| quat_to_euler_xyz_deg(*q))
                    .collect();
                let mut quats = Vec::with_capacity(track.rotations.len() * 4);
                for q in &track.rotations {
                    quats.extend_from_slice(q);
                }
                objects.push(FbxNode::new(
                    "AnimationCurveNode",
                    vec![
                        FbxProp::I64(node_id),
                        obj_name("AnimCurveNode", "Rotation"),
                        s_prop(""),
                    ],
                    vec![
                        FbxNode::new(
                            "Properties70",
                            Vec::new(),
                            vec![
                                p_node("d|X", "Number", vec![FbxProp::F64(0.0)]),
                                p_node("d|Y", "Number", vec![FbxProp::F64(0.0)]),
                                p_node("d|Z", "Number", vec![FbxProp::F64(0.0)]),
                            ],
                        ),
                        FbxNode::new(
                            "MuslinQuaternion",
                            vec![FbxProp::ArrayI64(ticks.clone()), FbxProp::ArrayF64(quats)],
                            Vec::new(),
                        ),
                    ],
                ));
                connections.push(connection("OO", node_id, layer_id));
                connections.push(property_connection(
                    "OP",
                    node_id,
                    joint_model,
                    "Lcl Rotation",
                ));
                for (axis_index, axis) in ["d|X", "d|Y", "d|Z"].iter().enumerate() {
                    let curve_id = next_curve;
                    next_curve += 1;
                    let values: Vec<f64> = euler.iter().map(|e| e[axis_index]).collect();
                    objects.push(FbxNode::new(
                        "AnimationCurve",
                        vec![
                            FbxProp::I64(curve_id),
                            obj_name("AnimCurve", axis),
                            s_prop(""),
                        ],
                        vec![
                            FbxNode::new("Default", vec![FbxProp::F64(0.0)], Vec::new()),
                            FbxNode::new("KeyVer", vec![FbxProp::I32(4008)], Vec::new()),
                            FbxNode::new(
                                "KeyTime",
                                vec![FbxProp::ArrayI64(ticks.clone())],
                                Vec::new(),
                            ),
                            FbxNode::new(
                                "KeyValueFloat",
                                vec![FbxProp::ArrayF64(values)],
                                Vec::new(),
                            ),
                        ],
                    ));
                    connections.push(property_connection("OP", curve_id, node_id, axis));
                }
                if !track.translations.is_empty() {
                    if track.translations.len() != clip.times_s.len() {
                        return Err(export_error(format!(
                            "FBX binary clip '{}' track joint {joint_index} has {} translation keys for {} clip times",
                            clip.name,
                            track.translations.len(),
                            clip.times_s.len()
                        )));
                    }
                    let tnode_id = next_curve_node;
                    next_curve_node += 1;
                    let mut flat = Vec::with_capacity(track.translations.len() * 3);
                    for t in &track.translations {
                        flat.extend_from_slice(t);
                    }
                    objects.push(FbxNode::new(
                        "AnimationCurveNode",
                        vec![
                            FbxProp::I64(tnode_id),
                            obj_name("AnimCurveNode", "Translation"),
                            s_prop(""),
                        ],
                        vec![
                            FbxNode::new(
                                "Properties70",
                                Vec::new(),
                                vec![
                                    p_node("d|X", "Number", vec![FbxProp::F64(0.0)]),
                                    p_node("d|Y", "Number", vec![FbxProp::F64(0.0)]),
                                    p_node("d|Z", "Number", vec![FbxProp::F64(0.0)]),
                                ],
                            ),
                            FbxNode::new(
                                "MuslinTranslation",
                                vec![FbxProp::ArrayI64(ticks.clone()), FbxProp::ArrayF64(flat)],
                                Vec::new(),
                            ),
                        ],
                    ));
                    connections.push(connection("OO", tnode_id, layer_id));
                    connections.push(property_connection(
                        "OP",
                        tnode_id,
                        joint_model,
                        "Lcl Translation",
                    ));
                    for (axis_index, axis) in ["d|X", "d|Y", "d|Z"].iter().enumerate() {
                        let curve_id = next_curve;
                        next_curve += 1;
                        let values: Vec<f64> =
                            track.translations.iter().map(|t| t[axis_index]).collect();
                        objects.push(FbxNode::new(
                            "AnimationCurve",
                            vec![
                                FbxProp::I64(curve_id),
                                obj_name("AnimCurve", axis),
                                s_prop(""),
                            ],
                            vec![
                                FbxNode::new("Default", vec![FbxProp::F64(0.0)], Vec::new()),
                                FbxNode::new("KeyVer", vec![FbxProp::I32(4008)], Vec::new()),
                                FbxNode::new(
                                    "KeyTime",
                                    vec![FbxProp::ArrayI64(ticks.clone())],
                                    Vec::new(),
                                ),
                                FbxNode::new(
                                    "KeyValueFloat",
                                    vec![FbxProp::ArrayF64(values)],
                                    Vec::new(),
                                ),
                            ],
                        ));
                        connections.push(property_connection("OP", curve_id, tnode_id, axis));
                    }
                }
            }
        }
    }

    let mut definitions_types: Vec<(&str, usize)> = vec![("GlobalSettings", 1)];
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for node in &objects {
        let key = match node.name.as_str() {
            "Geometry" => "Geometry",
            "Model" => "Model",
            "Material" => "Material",
            "NodeAttribute" => "NodeAttribute",
            "Deformer" => "Deformer",
            "Pose" => "Pose",
            "AnimationStack" => "AnimationStack",
            "AnimationLayer" => "AnimationLayer",
            "AnimationCurveNode" => "AnimationCurveNode",
            "AnimationCurve" => "AnimationCurve",
            _ => continue,
        };
        *counts.entry(key).or_insert(0) += 1;
    }
    for (name, count) in counts {
        definitions_types.push((name, count));
    }
    let definitions_children: Vec<FbxNode> = definitions_types
        .iter()
        .map(|(name, count)| {
            FbxNode::new(
                "ObjectType",
                vec![s_prop(name)],
                vec![FbxNode::new(
                    "Count",
                    vec![FbxProp::I32(*count as i32)],
                    Vec::new(),
                )],
            )
        })
        .collect();

    let mut roots = vec![
        FbxNode::new(
            "FBXHeaderExtension",
            Vec::new(),
            vec![
                FbxNode::new("FBXHeaderVersion", vec![FbxProp::I32(1003)], Vec::new()),
                FbxNode::new(
                    "FBXVersion",
                    vec![FbxProp::I32(FBX_BINARY_VERSION as i32)],
                    Vec::new(),
                ),
                FbxNode::new(
                    "Creator",
                    vec![s_prop(&format!(
                        "Muslin {muslin_version} binary FBX exporter"
                    ))],
                    Vec::new(),
                ),
            ],
        ),
        FbxNode::new("FileId", vec![FbxProp::Raw(FILE_ID.to_vec())], Vec::new()),
        FbxNode::new(
            "CreationTime",
            vec![s_prop("1970-01-01 10:00:00:000")],
            Vec::new(),
        ),
        FbxNode::new(
            "GlobalSettings",
            Vec::new(),
            vec![
                FbxNode::new("Version", vec![FbxProp::I32(1000)], Vec::new()),
                FbxNode::new(
                    "Properties70",
                    Vec::new(),
                    vec![
                        p_node("UpAxis", "int", vec![FbxProp::I32(1)]),
                        p_node("UpAxisSign", "int", vec![FbxProp::I32(1)]),
                        p_node("FrontAxis", "int", vec![FbxProp::I32(2)]),
                        p_node("FrontAxisSign", "int", vec![FbxProp::I32(1)]),
                        p_node("CoordAxis", "int", vec![FbxProp::I32(0)]),
                        p_node("CoordAxisSign", "int", vec![FbxProp::I32(1)]),
                        p_node("OriginalUpAxis", "int", vec![FbxProp::I32(1)]),
                        p_node("OriginalUpAxisSign", "int", vec![FbxProp::I32(1)]),
                        p_node("UnitScaleFactor", "double", vec![FbxProp::F64(100.0)]),
                        p_node(
                            "OriginalUnitScaleFactor",
                            "double",
                            vec![FbxProp::F64(100.0)],
                        ),
                    ],
                ),
            ],
        ),
        FbxNode::new(
            "Documents",
            Vec::new(),
            vec![
                FbxNode::new("Count", vec![FbxProp::I32(1)], Vec::new()),
                FbxNode::new(
                    "Document",
                    vec![FbxProp::I64(1), s_prop("Scene"), s_prop("Scene")],
                    vec![
                        FbxNode::new(
                            "Properties70",
                            Vec::new(),
                            vec![p_node("SourceObject", "object", vec![s_prop("Scene")])],
                        ),
                        FbxNode::new("RootNode", vec![FbxProp::I64(0)], Vec::new()),
                    ],
                ),
            ],
        ),
        FbxNode::new(
            "Definitions",
            Vec::new(),
            vec![
                FbxNode::new("Version", vec![FbxProp::I32(100)], Vec::new()),
                FbxNode::new(
                    "Count",
                    vec![FbxProp::I32((definitions_types.len() + 1) as i32)],
                    Vec::new(),
                ),
            ],
        ),
        FbxNode::new("Objects", Vec::new(), objects),
        FbxNode::new("Connections", Vec::new(), connections),
        FbxNode::new(
            "Takes",
            Vec::new(),
            vec![FbxNode::new("Current", vec![s_prop("")], Vec::new())],
        ),
    ];
    if let Some(definitions) = roots.iter_mut().find(|n| n.name == "Definitions") {
        definitions.children.extend(definitions_children);
    }
    if let Some(rig) = rig {
        roots.push(FbxNode::new(
            "MuslinMeta",
            vec![
                FbxProp::I32(rig.source_frame_count.min(i32::MAX as usize) as i32),
                FbxProp::I32(if rig.ik_handles.is_empty() { 0 } else { 1 }),
                FbxProp::I32(i32::from(rig.secondary_rig.is_some())),
            ],
            Vec::new(),
        ));
    }
    write_fbx_binary_file(&roots)
}
// ---------------------------------------------------------------------------------------------
// Binary FBX reader (mesh + rig + skin + clips)
// ---------------------------------------------------------------------------------------------

fn node_f64_array(node: &FbxNode, name: &str) -> Option<Vec<f64>> {
    match node.children_named(name).next()?.prop(0)? {
        FbxProp::ArrayF64(values) => Some(values.clone()),
        FbxProp::ArrayF32(values) => Some(values.iter().map(|v| f64::from(*v)).collect()),
        _ => None,
    }
}

fn node_i64_array(node: &FbxNode, name: &str) -> Option<Vec<i64>> {
    match node.children_named(name).next()?.prop(0)? {
        FbxProp::ArrayI64(values) => Some(values.clone()),
        FbxProp::ArrayI32(values) => Some(values.iter().map(|v| i64::from(*v)).collect()),
        _ => None,
    }
}

struct ReadingGeometry {
    positions: Vec<[f64; 3]>,
    normals: Vec<[f64; 3]>,
    normals_direct: bool,
    uvs: Vec<[f64; 2]>,
    uv_indices: Option<Vec<i64>>,
    uvs_direct: bool,
    polygons: Vec<Vec<usize>>,
    corners: usize,
}

fn parse_reading_geometry(node: &FbxNode, scale: f64, geom_id: i64) -> Result<ReadingGeometry> {
    let vertex_values = node_f64_array(node, "Vertices").ok_or_else(|| {
        export_error(format!(
            "FBX binary Geometry {geom_id} is missing a Vertices array"
        ))
    })?;
    if vertex_values.len() % 3 != 0 {
        return Err(export_error(format!(
            "FBX binary Geometry {geom_id} has a Vertices array of {} values, not a multiple of 3",
            vertex_values.len()
        )));
    }
    let positions: Vec<[f64; 3]> = vertex_values
        .as_chunks::<3>()
        .0
        .iter()
        .map(|c| [c[0] * scale, c[1] * scale, c[2] * scale])
        .collect();
    let index_values = node_i64_array(node, "PolygonVertexIndex").ok_or_else(|| {
        export_error(format!(
            "FBX binary Geometry {geom_id} is missing a PolygonVertexIndex array"
        ))
    })?;
    let mut polygons: Vec<Vec<usize>> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    for raw in index_values {
        if raw < 0 {
            let idx = (-raw - 1) as usize;
            if idx >= positions.len() {
                return Err(export_error(format!(
                    "FBX binary Geometry {geom_id} polygon index {idx} is out of range for {} vertices",
                    positions.len()
                )));
            }
            current.push(idx);
            polygons.push(std::mem::take(&mut current));
        } else {
            let idx = raw as usize;
            if idx >= positions.len() {
                return Err(export_error(format!(
                    "FBX binary Geometry {geom_id} polygon index {idx} is out of range for {} vertices",
                    positions.len()
                )));
            }
            current.push(idx);
        }
    }
    if !current.is_empty() {
        return Err(export_error(format!(
            "FBX binary Geometry {geom_id} has an unterminated polygon (last PolygonVertexIndex is not negative)"
        )));
    }
    let corners: usize = polygons.iter().map(|p| p.len()).sum();
    let mut normals: Vec<[f64; 3]> = Vec::new();
    let mut normals_direct = false;
    if let Some(layer) = node.children_named("LayerElementNormal").next() {
        if let Some(values) = node_f64_array(layer, "Normals") {
            if values.len() % 3 == 0 {
                normals = values
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|c| [c[0], c[1], c[2]])
                    .collect();
                normals_direct = normals.len() == corners;
            }
        }
    }
    let mut uvs: Vec<[f64; 2]> = Vec::new();
    let mut uv_indices: Option<Vec<i64>> = None;
    let mut uvs_direct = false;
    if let Some(layer) = node.children_named("LayerElementUV").next() {
        if let Some(values) = node_f64_array(layer, "UV") {
            if values.len() % 2 == 0 {
                uvs = values
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| [c[0], c[1]])
                    .collect();
                if let Some(indices) = node_i64_array(layer, "UVIndex") {
                    if indices.len() != corners {
                        return Err(export_error(format!(
                            "FBX binary Geometry {geom_id} UVIndex has {} entries for {corners} polygon corners",
                            indices.len()
                        )));
                    }
                    uv_indices = Some(indices);
                } else {
                    uvs_direct = uvs.len() == corners;
                }
            }
        }
    }
    Ok(ReadingGeometry {
        positions,
        normals,
        normals_direct,
        uvs,
        uv_indices,
        uvs_direct,
        polygons,
        corners,
    })
}

/// Connection edge from a binary FBX `Connections` node.
struct Edge {
    kind: String,
    child: i64,
    parent: i64,
    property: Option<String>,
}

fn integer_prop(prop: &FbxProp) -> Option<i64> {
    match prop {
        FbxProp::I64(v) => Some(*v),
        FbxProp::I32(v) => Some(i64::from(*v)),
        FbxProp::I16(v) => Some(i64::from(*v)),
        _ => None,
    }
}

fn read_edges(roots: &[FbxNode]) -> Vec<Edge> {
    let mut edges = Vec::new();
    for root in roots.iter().filter(|root| root.name == "Connections") {
        for c in root.children_named("C") {
            let Some(kind) = c.prop(0).and_then(FbxProp::as_str_bytes) else {
                continue;
            };
            let Some(child) = c.prop(1).and_then(integer_prop) else {
                continue;
            };
            let Some(parent) = c.prop(2).and_then(integer_prop) else {
                continue;
            };
            let property = c
                .prop(3)
                .and_then(FbxProp::as_str_bytes)
                .map(|b| String::from_utf8_lossy(b).into_owned());
            edges.push(Edge {
                kind: String::from_utf8_lossy(kind).into_owned(),
                child,
                parent,
                property,
            });
        }
    }
    edges
}

/// Linear sample of one animation curve at `tick`; clamps at the first and last key.
fn sample_curve(key_time: &[i64], key_values: &[f64], tick: i64) -> f64 {
    if key_time.len() != key_values.len() || key_time.is_empty() {
        return 0.0;
    }
    if let Some(pos) = key_time.iter().position(|&t| t == tick) {
        return key_values[pos];
    }
    let mut before: Option<usize> = None;
    let mut after: Option<usize> = None;
    for (i, &t) in key_time.iter().enumerate() {
        if t < tick {
            before = Some(i);
        } else if t > tick && after.is_none() {
            after = Some(i);
        }
    }
    match (before, after) {
        (Some(b), Some(a)) => {
            let span = (key_time[a] - key_time[b]) as f64;
            let u = (tick - key_time[b]) as f64 / span;
            key_values[b] + (key_values[a] - key_values[b]) * u
        }
        (Some(b), None) => key_values[b],
        (None, Some(a)) => key_values[a],
        (None, None) => 0.0,
    }
}

/// Read a binary FBX file into a mesh document and an optional rig (joints, skin, clips).
pub fn import_fbx_binary(bytes: &[u8]) -> Result<FbxImport> {
    let roots = read_fbx_binary_file(bytes)?;
    let mut warnings: Vec<String> = Vec::new();
    // Global settings: unit scale.
    let unit_scale = roots
        .iter()
        .find(|n| n.name == "GlobalSettings")
        .and_then(|n| p_f64(n, "UnitScaleFactor"))
        .unwrap_or(100.0);
    if !unit_scale.is_finite() || unit_scale <= 0.0 {
        return Err(export_error(format!(
            "FBX binary GlobalSettings UnitScaleFactor {unit_scale} is not a positive number"
        )));
    }
    let scale = unit_scale / 100.0;
    let objects = roots
        .iter()
        .find(|n| n.name == "Objects")
        .ok_or_else(|| export_error("FBX binary file has no Objects node".to_owned()))?;
    let edges = read_edges(&roots);

    let mut materials: Vec<MeshMaterial> = Vec::new();
    let mut material_ids: BTreeMap<i64, usize> = BTreeMap::new();
    let mut geometries: BTreeMap<i64, ReadingGeometry> = BTreeMap::new();
    let mut model_names: BTreeMap<i64, String> = BTreeMap::new();
    let mut model_types: BTreeMap<i64, String> = BTreeMap::new();
    let mut deformers: BTreeMap<i64, FbxNode> = BTreeMap::new();
    let mut deformer_classes: BTreeMap<i64, String> = BTreeMap::new();
    let mut curve_nodes: BTreeMap<i64, FbxNode> = BTreeMap::new();
    let mut curves: BTreeMap<i64, FbxNode> = BTreeMap::new();
    let mut stacks: BTreeMap<i64, FbxNode> = BTreeMap::new();
    let mut object_ids: BTreeSet<i64> = BTreeSet::new();
    for node in &objects.children {
        let Some(id) = node.prop(0).and_then(integer_prop) else {
            continue;
        };
        object_ids.insert(id);
        match node.name.as_str() {
            "Geometry" => {
                geometries.insert(id, parse_reading_geometry(node, scale, id)?);
            }
            "Model" => {
                let name = node
                    .prop(1)
                    .and_then(FbxProp::as_str_bytes)
                    .map(display_name)
                    .unwrap_or_default();
                let kind = node
                    .prop(2)
                    .and_then(FbxProp::as_str_bytes)
                    .map(|b| String::from_utf8_lossy(b).into_owned())
                    .unwrap_or_default();
                model_names.insert(id, name);
                model_types.insert(id, kind);
            }
            "Material" => {
                let name = node
                    .prop(1)
                    .and_then(FbxProp::as_str_bytes)
                    .map(display_name)
                    .unwrap_or_else(|| format!("material_{id}"));
                let mut material = MeshMaterial::default_named(&name);
                if let Some(color) = p_f64_triple(node, "DiffuseColor") {
                    material.base_color = [color[0] as f32, color[1] as f32, color[2] as f32];
                }
                if let Some(v) = p_f64(node, "MuslinRoughness") {
                    material.roughness = v as f32;
                }
                if let Some(v) = p_f64(node, "MuslinMetallic") {
                    material.metallic = v as f32;
                }
                if let Some(color) = p_f64_triple(node, "MuslinSheenColor") {
                    material.sheen_color =
                        Some([color[0] as f32, color[1] as f32, color[2] as f32]);
                }
                if let Some(v) = p_f64(node, "MuslinSheenRoughness") {
                    material.sheen_roughness = Some(v as f32);
                }
                let index = materials.len();
                materials.push(material);
                material_ids.insert(id, index);
            }
            "Deformer" => {
                let class = node
                    .prop(2)
                    .and_then(FbxProp::as_str_bytes)
                    .map(|b| String::from_utf8_lossy(b).into_owned())
                    .unwrap_or_default();
                deformer_classes.insert(id, class);
                deformers.insert(id, node.clone());
            }
            "AnimationCurveNode" => {
                curve_nodes.insert(id, node.clone());
            }
            "AnimationCurve" => {
                curves.insert(id, node.clone());
            }
            "AnimationStack" => {
                stacks.insert(id, node.clone());
            }
            _ => {}
        }
    }
    if geometries.is_empty() {
        return Err(export_error(
            "FBX binary file has no Geometry objects".to_owned(),
        ));
    }
    // Geometry connected to Model (OO), material connected to Model (OO).
    let mut model_geometry: BTreeMap<i64, i64> = BTreeMap::new();
    let mut model_material: BTreeMap<i64, i64> = BTreeMap::new();
    let mut geometry_skin: BTreeMap<i64, i64> = BTreeMap::new();
    let mut skin_clusters: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    let mut cluster_joint: BTreeMap<i64, i64> = BTreeMap::new();
    for edge in &edges {
        if edge.kind != "OO" {
            continue;
        }
        if geometries.contains_key(&edge.child) && model_types.contains_key(&edge.parent) {
            model_geometry.insert(edge.parent, edge.child);
        } else if material_ids.contains_key(&edge.child) && model_types.contains_key(&edge.parent) {
            model_material.insert(edge.parent, edge.child);
        } else if deformer_classes.get(&edge.child).map(String::as_str) == Some("Skin")
            && geometries.contains_key(&edge.parent)
        {
            geometry_skin.insert(edge.parent, edge.child);
        } else if deformer_classes.get(&edge.child).map(String::as_str) == Some("Cluster") {
            if deformer_classes.get(&edge.parent).map(String::as_str) == Some("Skin") {
                skin_clusters
                    .entry(edge.parent)
                    .or_default()
                    .push(edge.child);
            } else if model_types.get(&edge.parent).map(String::as_str) == Some("LimbNode") {
                cluster_joint.insert(edge.child, edge.parent);
            }
        } else if deformer_classes.get(&edge.parent).map(String::as_str) == Some("Cluster")
            && model_types.get(&edge.child).map(String::as_str) == Some("LimbNode")
        {
            // Standard FBX direction: joint Model -> Cluster.
            cluster_joint.insert(edge.parent, edge.child);
        }
    }
    // Assemble the mesh document in sorted model id order (same as the ASCII importer).
    let mut out_positions: Vec<[f64; 3]> = Vec::new();
    let mut out_normals: Vec<[f64; 3]> = Vec::new();
    let mut out_uvs: Vec<[f64; 2]> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    let mut triangle_groups: Vec<usize> = Vec::new();
    let mut triangle_materials: Vec<usize> = Vec::new();
    let mut groups: Vec<String> = Vec::new();
    let mut has_uvs = false;
    let mut has_normals = false;
    let mut geom_local_to_global: BTreeMap<i64, Vec<u32>> = BTreeMap::new();
    let mut geom_group: BTreeMap<i64, usize> = BTreeMap::new();
    let mut model_ids: Vec<i64> = model_geometry.keys().copied().collect();
    model_ids.sort_unstable();
    for model_id in model_ids {
        let Some(&geom_id) = model_geometry.get(&model_id) else {
            continue;
        };
        if model_types.get(&model_id).map(String::as_str) != Some("Mesh") {
            continue;
        }
        let Some(geom) = geometries.get(&geom_id) else {
            continue;
        };
        let group_index = groups.len();
        geom_group.insert(geom_id, group_index);
        let name = model_names
            .get(&model_id)
            .cloned()
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("piece_{group_index}"));
        groups.push(name);
        let mat_index = model_material
            .get(&model_id)
            .and_then(|mid| material_ids.get(mid).copied())
            .unwrap_or(0);
        let mut local_unified: BTreeMap<(usize, i64, [u64; 3]), u32> = BTreeMap::new();
        let mut local_to_global: Vec<u32> = vec![u32::MAX; geom.positions.len()];
        let mut poly_vertex_counter = 0usize;
        if !geom.normals.is_empty() {
            has_normals = true;
        }
        if !geom.uvs.is_empty() {
            has_uvs = true;
        }
        let mut mapped_polys: Vec<Vec<u32>> = Vec::new();
        for polygon in &geom.polygons {
            let mut mapped = Vec::with_capacity(polygon.len());
            for &vi in polygon {
                let normal = if geom.normals_direct {
                    geom.normals
                        .get(poly_vertex_counter)
                        .copied()
                        .unwrap_or([0.0, 0.0, 1.0])
                } else {
                    geom.normals.get(vi).copied().unwrap_or([0.0, 0.0, 1.0])
                };
                let (uv, uv_key) = if let Some(indices) = &geom.uv_indices {
                    let uv_index = indices
                        .get(poly_vertex_counter)
                        .copied()
                        .unwrap_or(0)
                        .max(0) as usize;
                    if uv_index >= geom.uvs.len() {
                        return Err(export_error(format!(
                            "FBX binary Geometry {geom_id} UVIndex {uv_index} is out of range for {} UVs",
                            geom.uvs.len()
                        )));
                    }
                    (
                        geom.uvs.get(uv_index).copied().unwrap_or([0.0, 0.0]),
                        uv_index as i64,
                    )
                } else if geom.uvs_direct {
                    (
                        geom.uvs
                            .get(poly_vertex_counter)
                            .copied()
                            .unwrap_or([0.0, 0.0]),
                        poly_vertex_counter as i64 + 1_000_000,
                    )
                } else {
                    (geom.uvs.get(vi).copied().unwrap_or([0.0, 0.0]), vi as i64)
                };
                if !geom.uvs.is_empty() {
                    has_uvs = true;
                }
                poly_vertex_counter += 1;
                let normal_key = if geom.normals_direct || !geom.normals.is_empty() {
                    [
                        normal[0].to_bits(),
                        normal[1].to_bits(),
                        normal[2].to_bits(),
                    ]
                } else {
                    [0, 0, 0]
                };
                let key = (vi, uv_key, normal_key);
                let idx = if let Some(&existing) = local_unified.get(&key) {
                    existing
                } else {
                    let new_index = out_positions.len() as u32;
                    out_positions.push(geom.positions[vi]);
                    out_normals.push(normal);
                    out_uvs.push(uv);
                    local_unified.insert(key, new_index);
                    if local_to_global[vi] == u32::MAX {
                        local_to_global[vi] = new_index;
                    }
                    new_index
                };
                mapped.push(idx);
            }
            if mapped.len() >= 3 {
                mapped_polys.push(mapped);
            }
        }
        for poly in mapped_polys {
            for k in 1..poly.len() - 1 {
                triangles.push([poly[0], poly[k], poly[k + 1]]);
                triangle_groups.push(group_index);
                triangle_materials.push(mat_index);
            }
        }
        geom_local_to_global.insert(geom_id, local_to_global);
        let _ = geom.corners;
    }
    if out_positions.is_empty() || triangles.is_empty() {
        return Err(export_error(
            "FBX binary import found no mesh triangles".to_owned(),
        ));
    }
    if materials.is_empty() {
        materials.push(MeshMaterial::default_named("default"));
    }
    let vertex_count = out_positions.len();
    if !has_normals {
        let positions: Vec<crate::math::Vec3> = out_positions
            .iter()
            .map(|p| crate::math::Vec3::new(p[0], p[1], p[2]))
            .collect();
        let mut normals = vec![crate::math::Vec3::zero(); positions.len()];
        for tri in &triangles {
            let a = tri[0] as usize;
            let b = tri[1] as usize;
            let c = tri[2] as usize;
            let n = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
            normals[a] += n;
            normals[b] += n;
            normals[c] += n;
        }
        out_normals = normals
            .iter()
            .map(|n| {
                let u = n.normalize_or_zero();
                let u = if u.length_sq() > 0.5 {
                    u
                } else {
                    crate::math::Vec3::up()
                };
                [u.x, u.y, u.z]
            })
            .collect();
    }
    let document = MeshDocument::new(
        "fbx_binary",
        out_positions,
        out_normals,
        out_uvs,
        triangles,
        triangle_groups,
        triangle_materials,
        groups,
        materials,
        has_uvs,
        has_normals,
    );
    document.validate()?;

    // Rig: LimbNode models form the skeleton; clusters hold the skin weights; stacks the clips.
    let mut joint_models: Vec<i64> = model_types
        .iter()
        .filter_map(|(&id, kind)| (kind == "LimbNode").then_some(id))
        .collect();
    joint_models.sort_unstable();
    let rig = if joint_models.is_empty() {
        None
    } else {
        let joint_index: BTreeMap<i64, usize> = joint_models
            .iter()
            .enumerate()
            .map(|(i, &id)| (id, i))
            .collect();
        let mut joints: Vec<RigJoint> = Vec::with_capacity(joint_models.len());
        let mut rest_positions: Vec<Option<[f64; 3]>> = Vec::with_capacity(joint_models.len());
        let mut parent_ids: Vec<Option<i64>> = Vec::with_capacity(joint_models.len());
        for &model_id in &joint_models {
            let name = model_names
                .get(&model_id)
                .cloned()
                .filter(|n| !n.trim().is_empty())
                .ok_or_else(|| {
                    export_error(format!(
                        "FBX binary LimbNode model {model_id} has an empty joint name"
                    ))
                })?;
            let node = objects
                .children
                .iter()
                .find(|n| n.name == "Model" && n.prop(0).and_then(integer_prop) == Some(model_id))
                .ok_or_else(|| export_error(format!("FBX binary model {model_id} is missing")))?;
            let local = p_f64_triple(node, "Lcl Translation").unwrap_or([0.0, 0.0, 0.0]);
            let rest = p_f64_triple(node, "MuslinRestPosition");
            let parent_id = edges
                .iter()
                .find(|e| {
                    e.kind == "OO"
                        && e.child == model_id
                        && e.parent != 0
                        && joint_index.contains_key(&e.parent)
                })
                .map(|e| e.parent);
            let parent = parent_id.map(|pid| joint_index[&pid]);
            let rest_position = match rest {
                Some(r) => r,
                None => match parent {
                    Some(p) => {
                        let base = rest_positions[p].unwrap_or([0.0, 0.0, 0.0]);
                        [base[0] + local[0], base[1] + local[1], base[2] + local[2]]
                    }
                    None => local,
                },
            };
            joints.push(RigJoint {
                name,
                parent,
                rest_position_m: rest_position,
                local_translation_m: local,
            });
            rest_positions.push(Some(rest_position));
            parent_ids.push(parent_id);
        }
        let _ = parent_ids;
        // Skin weights from clusters, mapped from geometry-local to document vertices.
        let mut vertex_joints: Vec<[u16; 4]> = vec![[0, 0, 0, 0]; vertex_count];
        let mut vertex_weights: Vec<[f32; 4]> = vec![[0.0; 4]; vertex_count];
        let mut used_slots: Vec<u8> = vec![0; vertex_count];
        let mut any_cluster = false;
        for (&geom_id, &skin_id) in &geometry_skin {
            let Some(local_to_global) = geom_local_to_global.get(&geom_id) else {
                continue;
            };
            let Some(cluster_ids) = skin_clusters.get(&skin_id) else {
                continue;
            };
            for &cluster_id in cluster_ids {
                let Some(node) = deformers.get(&cluster_id) else {
                    continue;
                };
                let Some(&joint_model) = cluster_joint.get(&cluster_id) else {
                    return Err(export_error(format!(
                        "FBX binary cluster {cluster_id} is not connected to a LimbNode joint"
                    )));
                };
                let Some(&joint) = joint_index.get(&joint_model) else {
                    return Err(export_error(format!(
                        "FBX binary cluster {cluster_id} references model {joint_model}, which is not a LimbNode"
                    )));
                };
                let indexes = node_i64_array(node, "Indexes").ok_or_else(|| {
                    export_error(format!(
                        "FBX binary cluster {cluster_id} is missing an Indexes array"
                    ))
                })?;
                let weights = node_f64_array(node, "Weights").ok_or_else(|| {
                    export_error(format!(
                        "FBX binary cluster {cluster_id} is missing a Weights array"
                    ))
                })?;
                if indexes.len() != weights.len() {
                    return Err(export_error(format!(
                        "FBX binary cluster {cluster_id} has {} indexes for {} weights",
                        indexes.len(),
                        weights.len()
                    )));
                }
                let slots = node_i64_array(node, "MuslinSlots");
                for (entry, (&local, &weight)) in indexes.iter().zip(weights.iter()).enumerate() {
                    if local < 0 || local as usize >= local_to_global.len() {
                        return Err(export_error(format!(
                            "FBX binary cluster {cluster_id} vertex index {local} is out of range for Geometry {geom_id}"
                        )));
                    }
                    let global = local_to_global[local as usize];
                    if global == u32::MAX || global as usize >= vertex_count {
                        return Err(export_error(format!(
                            "FBX binary cluster {cluster_id} indexes local vertex {local} of Geometry {geom_id}, which no triangle uses"
                        )));
                    }
                    let global = global as usize;
                    if !weight.is_finite() || weight < 0.0 {
                        return Err(export_error(format!(
                            "FBX binary cluster {cluster_id} has a non-finite or negative weight {weight} at vertex {global}"
                        )));
                    }
                    let preferred = slots
                        .as_ref()
                        .and_then(|s| s.get(entry).copied())
                        .filter(|&slot| slot >= 0 && (slot as usize) < MAX_INFLUENCES)
                        .map(|slot| slot as usize);
                    let free_slot =
                        (0..MAX_INFLUENCES).find(|slot| used_slots[global] & (1 << slot) == 0);
                    let slot = match preferred {
                        Some(slot) if used_slots[global] & (1 << slot) != 0 => {
                            if vertex_joints[global][slot] as usize == joint {
                                // Same vertex listed twice in one cluster: accumulate the weight.
                                vertex_weights[global][slot] += weight as f32;
                                continue;
                            }
                            // Slot taken by another joint: use the first free slot.
                            match free_slot {
                                Some(free) => free,
                                None => {
                                    return Err(export_error(format!(
                                        "FBX binary vertex {global} has more than {MAX_INFLUENCES} skin influences; cannot store it in RigData"
                                    )));
                                }
                            }
                        }
                        Some(slot) => slot,
                        None => match free_slot {
                            Some(free) => free,
                            None => {
                                return Err(export_error(format!(
                                    "FBX binary vertex {global} has more than {MAX_INFLUENCES} skin influences; cannot store it in RigData"
                                )));
                            }
                        },
                    };
                    used_slots[global] |= 1 << slot;
                    vertex_joints[global][slot] = joint as u16;
                    vertex_weights[global][slot] = weight as f32;
                    any_cluster = true;
                }
            }
        }
        if !any_cluster {
            return Err(export_error(
                "FBX binary rig has LimbNode joints but no skin clusters on the mesh; cannot build a RigData skin"
                    .to_owned(),
            ));
        }
        for (vertex, weights) in vertex_weights.iter().enumerate() {
            let sum: f32 = weights.iter().sum();
            if sum <= 0.0 {
                return Err(export_error(format!(
                    "FBX binary vertex {vertex} has no skin weights in this file"
                )));
            }
        }
        // Clips.
        let mut clips: Vec<RigClip> = Vec::new();
        let mut stack_ids: Vec<i64> = stacks.keys().copied().collect();
        stack_ids.sort_unstable();
        for stack_id in stack_ids {
            let stack = &stacks[&stack_id];
            let clip_name = stack
                .prop(1)
                .and_then(FbxProp::as_str_bytes)
                .map(display_name)
                .unwrap_or_else(|| format!("clip_{stack_id}"));
            let muslin_clip = stack.child("MuslinClip");
            let (times_s, easings) = if let Some(clip_node) = muslin_clip {
                let ticks = match clip_node.prop(0) {
                    Some(FbxProp::ArrayI64(v)) => v.clone(),
                    _ => Vec::new(),
                };
                let easing_text = clip_node
                    .prop(1)
                    .and_then(FbxProp::as_str_bytes)
                    .map(|b| String::from_utf8_lossy(b).into_owned())
                    .or_else(|| p_text(stack, "MuslinEasing"))
                    .unwrap_or_default();
                let mut easings = Vec::new();
                if !easing_text.trim().is_empty() {
                    for part in easing_text.split(',') {
                        match ClipEasing::from_name(part) {
                            Some(e) => easings.push(e),
                            None => {
                                return Err(export_error(format!(
                                    "FBX binary clip '{clip_name}' has unknown easing '{part}'"
                                )));
                            }
                        }
                    }
                }
                (
                    ticks
                        .iter()
                        .map(|t| ticks_to_seconds(*t))
                        .collect::<Vec<f64>>(),
                    easings,
                )
            } else {
                (Vec::new(), Vec::new())
            };
            // Layer -> curve nodes -> curves.
            let layer_ids: Vec<i64> = edges
                .iter()
                .filter(|e| {
                    e.kind == "OO" && e.parent == stack_id && {
                        objects.children.iter().any(|n| {
                            n.name == "AnimationLayer"
                                && n.prop(0).and_then(integer_prop) == Some(e.child)
                        })
                    }
                })
                .map(|e| e.child)
                .collect();
            let mut node_ids: Vec<i64> = edges
                .iter()
                .filter(|e| {
                    e.kind == "OO"
                        && layer_ids.contains(&e.parent)
                        && curve_nodes.contains_key(&e.child)
                })
                .map(|e| e.child)
                .collect();
            node_ids.sort_unstable();
            node_ids.dedup();
            type JointClipKeys = (Option<Vec<[f64; 4]>>, Option<Vec<[f64; 3]>>);
            let mut per_joint: BTreeMap<usize, JointClipKeys> = BTreeMap::new();
            let mut clip_times: Option<Vec<f64>> = None;
            for node_id in node_ids {
                let node = &curve_nodes[&node_id];
                let Some(model_id) = edges
                    .iter()
                    .find(|e| {
                        ((e.kind == "OO")
                            || (e.kind == "OP"
                                && e.property.as_deref().is_some_and(|p| p.starts_with("Lcl "))))
                            && e.child == node_id
                            && joint_index.contains_key(&e.parent)
                    })
                    .map(|e| e.parent)
                else {
                    continue;
                };
                let joint = joint_index[&model_id];
                let kind_name = node
                    .prop(1)
                    .and_then(FbxProp::as_str_bytes)
                    .map(display_name)
                    .unwrap_or_default();
                // Curves attached by OP property connections.
                let mut axes: BTreeMap<String, (Vec<i64>, Vec<f64>)> = BTreeMap::new();
                for edge in &edges {
                    if edge.kind == "OP" && edge.parent == node_id {
                        let Some(curve) = curves.get(&edge.child) else {
                            continue;
                        };
                        let key_time = node_i64_array(curve, "KeyTime").unwrap_or_default();
                        let key_values = node_f64_array(curve, "KeyValueFloat").unwrap_or_default();
                        if let Some(property) = &edge.property {
                            axes.insert(property.clone(), (key_time, key_values));
                        }
                    }
                }
                if let Some(quat_node) = node.child("MuslinQuaternion") {
                    let ticks = match quat_node.prop(0) {
                        Some(FbxProp::ArrayI64(v)) => v.clone(),
                        _ => Vec::new(),
                    };
                    let flat = match quat_node.prop(1) {
                        Some(FbxProp::ArrayF64(v)) => v.clone(),
                        _ => Vec::new(),
                    };
                    if flat.len() % 4 != 0 || flat.len() / 4 != ticks.len() {
                        return Err(export_error(format!(
                            "FBX binary clip '{clip_name}' joint {joint} MuslinQuaternion has {} values for {} key times",
                            flat.len(),
                            ticks.len()
                        )));
                    }
                    let mut keys = Vec::with_capacity(ticks.len());
                    for i in 0..ticks.len() {
                        keys.push([
                            flat[i * 4],
                            flat[i * 4 + 1],
                            flat[i * 4 + 2],
                            flat[i * 4 + 3],
                        ]);
                    }
                    clip_times.get_or_insert_with(|| {
                        ticks.iter().map(|t| ticks_to_seconds(*t)).collect()
                    });
                    per_joint.entry(joint).or_default().0 = Some(keys);
                } else if !axes.is_empty() && kind_name != "Translation" {
                    let mut times: BTreeSet<i64> = BTreeSet::new();
                    for (key_time, _) in axes.values() {
                        times.extend(key_time.iter().copied());
                    }
                    let times: Vec<i64> = times.into_iter().collect();
                    let sample = |axis: &str, tick: i64| -> f64 {
                        match axes.get(axis) {
                            Some((key_time, key_values)) => {
                                sample_curve(key_time, key_values, tick)
                            }
                            None => 0.0,
                        }
                    };
                    let keys: Vec<[f64; 4]> = times
                        .iter()
                        .map(|&tick| {
                            euler_xyz_deg_to_quat([
                                sample("d|X", tick),
                                sample("d|Y", tick),
                                sample("d|Z", tick),
                            ])
                        })
                        .collect();
                    warnings.push(format!(
                        "clip '{clip_name}' joint {joint} had Euler XYZ curves and no MuslinQuaternion keys; rotations converted from Euler"
                    ));
                    clip_times.get_or_insert_with(|| {
                        times.iter().map(|t| ticks_to_seconds(*t)).collect()
                    });
                    per_joint.entry(joint).or_default().0 = Some(keys);
                }
                if let Some(trans_node) = node.child("MuslinTranslation") {
                    let ticks = match trans_node.prop(0) {
                        Some(FbxProp::ArrayI64(v)) => v.clone(),
                        _ => Vec::new(),
                    };
                    let flat = match trans_node.prop(1) {
                        Some(FbxProp::ArrayF64(v)) => v.clone(),
                        _ => Vec::new(),
                    };
                    if flat.len() % 3 != 0 || flat.len() / 3 != ticks.len() {
                        return Err(export_error(format!(
                            "FBX binary clip '{clip_name}' joint {joint} MuslinTranslation has {} values for {} key times",
                            flat.len(),
                            ticks.len()
                        )));
                    }
                    let keys: Vec<[f64; 3]> = (0..ticks.len())
                        .map(|i| [flat[i * 3], flat[i * 3 + 1], flat[i * 3 + 2]])
                        .collect();
                    clip_times.get_or_insert_with(|| {
                        ticks.iter().map(|t| ticks_to_seconds(*t)).collect()
                    });
                    per_joint.entry(joint).or_default().1 = Some(keys);
                } else if kind_name == "Translation" && !axes.is_empty() {
                    let mut times: BTreeSet<i64> = BTreeSet::new();
                    for (key_time, _) in axes.values() {
                        times.extend(key_time.iter().copied());
                    }
                    let times: Vec<i64> = times.into_iter().collect();
                    let mut keys: Vec<[f64; 3]> = Vec::with_capacity(times.len());
                    for &tick in &times {
                        let mut values = [0.0f64; 3];
                        for (axis_index, axis) in ["d|X", "d|Y", "d|Z"].iter().enumerate() {
                            if let Some((key_time, key_values)) = axes.get(*axis) {
                                if key_time.len() == key_values.len() && !key_time.is_empty() {
                                    values[axis_index] = sample_curve(key_time, key_values, tick);
                                }
                            }
                        }
                        keys.push(values);
                    }
                    warnings.push(format!(
                        "clip '{clip_name}' joint {joint} had Translation curves and no MuslinTranslation keys; translations sampled from the curves"
                    ));
                    clip_times.get_or_insert_with(|| {
                        times.iter().map(|t| ticks_to_seconds(*t)).collect()
                    });
                    per_joint.entry(joint).or_default().1 = Some(keys);
                }
            }
            let mut times_s = if times_s.is_empty() {
                clip_times.unwrap_or_default()
            } else {
                times_s
            };
            if times_s.is_empty() {
                warnings.push(format!(
                    "clip '{clip_name}' has no key times (no curves and no MuslinClip node); skipped"
                ));
                continue;
            }
            times_s.truncate(times_s.len());
            let mut tracks: Vec<RigTrack> = Vec::new();
            for (joint, (rotations, translations)) in per_joint {
                let rotations =
                    rotations.unwrap_or_else(|| vec![[0.0, 0.0, 0.0, 1.0]; times_s.len()]);
                if rotations.len() != times_s.len() {
                    return Err(export_error(format!(
                        "FBX binary clip '{clip_name}' joint {joint} has {} rotation keys for {} clip times",
                        rotations.len(),
                        times_s.len()
                    )));
                }
                let translations = translations.unwrap_or_default();
                if !translations.is_empty() && translations.len() != times_s.len() {
                    return Err(export_error(format!(
                        "FBX binary clip '{clip_name}' joint {joint} has {} translation keys for {} clip times",
                        translations.len(),
                        times_s.len()
                    )));
                }
                tracks.push(RigTrack {
                    joint,
                    rotations,
                    translations,
                });
            }
            clips.push(RigClip {
                name: clip_name,
                times_s,
                tracks,
                easings,
            });
        }
        // Source frame count: MuslinMeta first, then the first clip's MuslinClip value.
        let source_frame_count = roots
            .iter()
            .find(|n| n.name == "MuslinMeta")
            .and_then(|n| n.prop(0).and_then(integer_prop))
            .map(|v| v.max(0) as usize)
            .unwrap_or_else(|| {
                stacks
                    .values()
                    .next()
                    .and_then(|stack| stack.child("MuslinClip"))
                    .and_then(|clip| clip.prop(2).and_then(integer_prop))
                    .map(|v| v.max(0) as usize)
                    .unwrap_or(0)
            });
        let rig = RigData {
            schema_version: crate::rig::RIG_SCHEMA_VERSION,
            joints,
            skin_joints: (0..joint_models.len()).collect(),
            vertex_joints,
            vertex_weights,
            clips,
            source_frame_count,
            ik_handles: Vec::new(),
            secondary_rig: None,
        };
        rig.validate(vertex_count)?;
        Some(rig)
    };
    Ok(FbxImport {
        document,
        rig,
        format: "fbx_binary".to_owned(),
        warnings,
    })
}

/// Import either a binary FBX file or an ASCII FBX text (auto-detected). ASCII files yield a
/// mesh-only `FbxImport` with `rig: None` (ASCII FBX stays mesh only).
pub fn import_fbx_auto(bytes: &[u8]) -> Result<FbxImport> {
    if is_fbx_binary(bytes) {
        return import_fbx_binary(bytes);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| {
        export_error(
            "FBX import cannot read the file: it is neither binary FBX (missing binary header) nor UTF-8 ASCII FBX text",
        )
    })?;
    let document = crate::fbx::import_fbx_string(text)?;
    Ok(FbxImport {
        document,
        rig: None,
        format: "fbx_ascii".to_owned(),
        warnings: Vec::new(),
    })
}

/// Write a binary FBX file (mesh + optional rig) and return the number of bytes written.
pub fn write_fbx_binary_document(
    document: &MeshDocument,
    rig: Option<&RigData>,
    muslin_version: &str,
    path: &std::path::Path,
) -> Result<usize> {
    let bytes = export_fbx_binary_rig(document, rig, muslin_version)?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, &bytes)?;
    Ok(bytes.len())
}

/// Counts of array properties in a binary FBX file and the bytes their payloads use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ArrayEncodingStats {
    /// Array properties stored zlib compressed (encoding 1).
    pub compressed: usize,
    /// Array properties stored raw (encoding 0).
    pub raw: usize,
    /// Raw payload bytes of the compressed arrays before compression.
    pub compressed_raw_bytes: usize,
    /// Payload bytes actually stored for the compressed arrays.
    pub compressed_stored_bytes: usize,
    /// Payload bytes of the raw arrays.
    pub raw_bytes: usize,
}

/// Walk the record container of a binary FBX file and count array property encodings. Used by
/// tests and measurements to prove that compressed array records are written and read.
pub fn array_encoding_stats(bytes: &[u8]) -> Result<ArrayEncodingStats> {
    if !is_fbx_binary(bytes) {
        return Err(export_error(
            "FBX binary header is missing: cannot count array encodings",
        ));
    }
    if bytes.len() < HEADER_LEN {
        return Err(export_error("FBX binary file is truncated at the header"));
    }
    let version = u32::from_le_bytes([bytes[23], bytes[24], bytes[25], bytes[26]]);
    if !(MIN_READ_VERSION..=MAX_READ_VERSION).contains(&version) {
        return Err(export_error(format!(
            "FBX binary version {version} is not supported"
        )));
    }
    let wide = version >= 7500;
    let mut stats = ArrayEncodingStats::default();
    let mut pos = HEADER_LEN;
    fn scan_props(
        bytes: &[u8],
        pos: &mut usize,
        count: usize,
        stats: &mut ArrayEncodingStats,
    ) -> Result<()> {
        for _ in 0..count {
            if *pos >= bytes.len() {
                return Err(export_error(
                    "FBX binary file is truncated in a property list",
                ));
            }
            let code = bytes[*pos];
            *pos += 1;
            let take = |pos: &mut usize, n: usize| -> Result<&[u8]> {
                let end = pos
                    .checked_add(n)
                    .ok_or_else(|| export_error("offset overflow"))?;
                if end > bytes.len() {
                    return Err(export_error("FBX binary file is truncated in a property"));
                }
                let s = &bytes[*pos..end];
                *pos = end;
                Ok(s)
            };
            match code {
                b'Y' => {
                    take(pos, 2)?;
                }
                b'C' => {
                    take(pos, 1)?;
                }
                b'I' | b'F' => {
                    take(pos, 4)?;
                }
                b'D' | b'L' => {
                    take(pos, 8)?;
                }
                b'S' | b'R' => {
                    let len =
                        u32::from_le_bytes(take(pos, 4)?.try_into().unwrap_or([0; 4])) as usize;
                    take(pos, len)?;
                }
                b'f' | b'd' | b'i' | b'l' | b'b' => {
                    let elem = match code {
                        b'f' | b'i' => 4,
                        b'd' | b'l' => 8,
                        _ => 1,
                    };
                    let header = take(pos, 12)?;
                    let count =
                        u32::from_le_bytes(header[0..4].try_into().unwrap_or([0; 4])) as usize;
                    let encoding = u32::from_le_bytes(header[4..8].try_into().unwrap_or([0; 4]));
                    let stored =
                        u32::from_le_bytes(header[8..12].try_into().unwrap_or([0; 4])) as usize;
                    let raw_len = count
                        .checked_mul(elem)
                        .ok_or_else(|| export_error("FBX binary array length overflows"))?;
                    match encoding {
                        0 => {
                            if stored != 0 && stored != raw_len {
                                return Err(export_error(
                                    "FBX binary raw array declares an inconsistent stored length",
                                ));
                            }
                            take(pos, raw_len)?;
                            stats.raw += 1;
                            stats.raw_bytes += raw_len;
                        }
                        1 => {
                            take(pos, stored)?;
                            stats.compressed += 1;
                            stats.compressed_raw_bytes += raw_len;
                            stats.compressed_stored_bytes += stored;
                        }
                        other => {
                            return Err(export_error(format!(
                                "FBX binary array uses unknown encoding {other}"
                            )));
                        }
                    }
                }
                other => {
                    return Err(export_error(format!(
                        "FBX binary property type 0x{other:02x} is not supported"
                    )));
                }
            }
        }
        Ok(())
    }
    fn scan_nodes(
        bytes: &[u8],
        pos: &mut usize,
        wide: bool,
        depth: usize,
        stats: &mut ArrayEncodingStats,
    ) -> Result<bool> {
        if depth > MAX_DEPTH {
            return Err(export_error("FBX binary node nesting is too deep"));
        }
        let header = if wide { 8 + 8 + 8 + 1 } else { 4 + 4 + 4 + 1 };
        if *pos + header > bytes.len() {
            return Ok(false);
        }
        let (end_offset, num_props, name_len) = if wide {
            let end = u64::from_le_bytes(bytes[*pos..*pos + 8].try_into().unwrap_or([0; 8]));
            let props = u64::from_le_bytes(bytes[*pos + 8..*pos + 16].try_into().unwrap_or([0; 8]));
            let name_len = bytes[*pos + 24] as usize;
            (end, props as usize, name_len)
        } else {
            let end = u32::from_le_bytes(bytes[*pos..*pos + 4].try_into().unwrap_or([0; 4])) as u64;
            let props =
                u32::from_le_bytes(bytes[*pos + 4..*pos + 8].try_into().unwrap_or([0; 4])) as usize;
            let name_len = bytes[*pos + 12] as usize;
            (end, props, name_len)
        };
        if end_offset == 0 && num_props == 0 && name_len == 0 {
            // Null record.
            *pos += if wide { 25 } else { 13 };
            return Ok(false);
        }
        if end_offset > bytes.len() as u64 || end_offset <= *pos as u64 {
            return Err(export_error(format!(
                "FBX binary node at byte {} has a bad end offset {end_offset}",
                *pos
            )));
        }
        *pos += header + name_len;
        scan_props(bytes, pos, num_props, stats)?;
        while *pos < end_offset as usize {
            if !scan_nodes(bytes, pos, wide, depth + 1, stats)? {
                break;
            }
        }
        if *pos != end_offset as usize {
            return Err(export_error(format!(
                "FBX binary node at byte {} does not end at its end offset",
                *pos
            )));
        }
        Ok(true)
    }
    while pos < bytes.len() {
        if bytes.len() - pos >= if wide { 25 } else { 13 }
            && bytes[pos..pos + if wide { 25 } else { 13 }]
                .iter()
                .all(|&b| b == 0)
        {
            break;
        }
        if !scan_nodes(bytes, &mut pos, wide, 0, &mut stats)? {
            break;
        }
    }
    Ok(stats)
}
