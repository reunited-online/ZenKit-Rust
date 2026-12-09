//! Lenient mesh and model parsing: one synthetic input per tolerated fault kind,
//! each made from a valid document written by this crate or a synthetic fixture.
use zenkit::{
    GameVersion::Gothic2,
    material::{Material, MaterialRecord},
    mesh::*,
    values::{Vec2, Vec3},
};

const MDM2: &[u8] = include_bytes!("../tests/fixtures/synthetic-mesh-mdm-g2.mdm");
const MDL2: &[u8] = include_bytes!("../tests/fixtures/synthetic-mesh-mdl-g2.mdl");

fn lenient() -> ParseOptions {
    ParseOptions::new(Limits::default()).tolerance(Tolerance::Lenient)
}
fn strict() -> ParseOptions {
    ParseOptions::new(Limits::default())
}

fn record(name: &[u8]) -> MaterialRecord {
    let mut material = Material::new(Gothic2);
    material.name = name.to_vec();
    MaterialRecord {
        prefix: name.to_vec(),
        prefix_field_name: None,
        object_name: b"%".to_vec(),
        material,
    }
}

/// A G2 MRM with one triangle per material: a B100 section and an empty B1FF end.
fn mrm(materials: &[&[u8]]) -> Vec<u8> {
    let mut mesh = MultiResolutionMesh::new(Gothic2);
    mesh.positions = vec![
        Vec3::from([0.0, 0.0, 0.0]),
        Vec3::from([1.0, 0.0, 0.0]),
        Vec3::from([0.0, 1.0, 0.0]),
    ];
    for name in materials {
        let mut sub = SubMesh::new(record(name));
        sub.wedges = (0..3)
            .map(|i| Wedge {
                index: i,
                texture: Vec2::from([f32::from(i), 0.5]),
                ..Wedge::default()
            })
            .collect();
        sub.triangles = vec![[0, 1, 2]];
        mesh.submeshes.push(sub);
    }
    mesh.to_bytes(Limits::default()).unwrap()
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
fn set_u32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
/// Offset of the first chunk with `id`, walking a chunk sequence from `at`.
fn chunk(bytes: &[u8], mut at: usize, id: u16) -> usize {
    while u16::from_le_bytes([bytes[at], bytes[at + 1]]) != id {
        at += 6 + u32_at(bytes, at + 2) as usize;
    }
    at
}
/// Offsets of the BINARY material records' length fields, for records whose
/// object name is "%".
fn material_records(bytes: &[u8]) -> Vec<usize> {
    let header_end = b"%\0zCMaterial\0";
    bytes
        .windows(header_end.len())
        .enumerate()
        .filter(|(_, w)| *w == header_end)
        // length (4), version (2) and index (4) precede the object name
        .map(|(i, _)| i - 10)
        .collect()
}
fn diagnostics<T>(parsed: &Parsed<T>) -> Vec<(usize, DiagnosticKind)> {
    parsed
        .diagnostics
        .iter()
        .map(|d| (d.offset, d.kind))
        .collect()
}
fn mrm_strict_fails(bytes: &[u8]) {
    assert!(MultiResolutionMesh::from_bytes(bytes, Gothic2, Limits::default()).is_err());
    assert!(MultiResolutionMesh::parse(bytes, Gothic2, strict()).is_err());
}
fn read(bytes: &[u8]) -> MultiResolutionMesh {
    MultiResolutionMesh::from_bytes(bytes, Gothic2, Limits::default()).unwrap()
}

#[test]
fn strict_parse_equals_from_bytes_and_valid_input_has_no_diagnostics() {
    let bytes = mrm(&[b"A"]);
    let parsed = MultiResolutionMesh::parse(&bytes, Gothic2, strict()).unwrap();
    assert!(parsed.diagnostics.is_empty());
    assert_eq!(parsed.value, read(&bytes));
    let parsed = MultiResolutionMesh::parse(&bytes, Gothic2, lenient()).unwrap();
    assert!(parsed.diagnostics.is_empty());
    assert_eq!(parsed.value, read(&bytes));
    let m = ModelMesh::parse(MDM2, Gothic2, lenient()).unwrap();
    assert!(m.diagnostics.is_empty());
    assert_eq!(
        m.value,
        ModelMesh::from_bytes(MDM2, Gothic2, Limits::default()).unwrap()
    );
    let m = Model::parse(MDL2, Gothic2, lenient()).unwrap();
    assert!(m.diagnostics.is_empty());
    assert_eq!(
        m.value,
        Model::from_bytes(MDL2, Gothic2, Limits::default()).unwrap()
    );
}

/// Fault kind 1: the mesh chunk's length counts its own header, or is a few
/// bytes off in either direction. The section is read by its own structure.
#[test]
fn mesh_chunk_length_off_reads_the_section_by_its_structure() {
    let bytes = mrm(&[b"A"]);
    let body = u32_at(&bytes, 2);
    for delta in [6i64, 3, -3] {
        let mut patched = bytes.clone();
        let declared = u32::try_from(i64::from(body) + delta).unwrap();
        set_u32(&mut patched, 2, declared);
        mrm_strict_fails(&patched);
        let parsed = MultiResolutionMesh::parse(&patched, Gothic2, lenient()).unwrap();
        assert_eq!(parsed.value, read(&bytes), "delta {delta}");
        assert_eq!(
            diagnostics(&parsed),
            [(
                0,
                DiagnosticKind::ChunkLength {
                    id: 0xb100,
                    declared,
                    read: body as usize,
                }
            )]
        );
        assert!(!parsed.is_lossy());
    }
}

/// Fault kind 2: a complete mesh chunk followed by bytes that are not the end
/// chunk (here a header whose length runs past the input, then nothing).
#[test]
fn garbage_instead_of_the_end_chunk_ends_the_mesh() {
    let bytes = mrm(&[b"A"]);
    let end = bytes.len() - 6;
    assert_eq!(&bytes[end..], &[0xff, 0xb1, 0, 0, 0, 0]);
    for garbage in [
        &[0x34, 0x12, 0, 0, 0, 0x40][..],
        &[0x34, 0x12, 9][..],
        &[][..],
    ] {
        let mut patched = bytes[..end].to_vec();
        patched.extend_from_slice(garbage);
        mrm_strict_fails(&patched);
        let parsed = MultiResolutionMesh::parse(&patched, Gothic2, lenient()).unwrap();
        assert_eq!(parsed.value, read(&bytes));
        let expected = if garbage.is_empty() {
            DiagnosticKind::MissingChunk { id: 0xb1ff }
        } else {
            DiagnosticKind::TrailingBytes {
                bytes: garbage.len(),
            }
        };
        assert_eq!(diagnostics(&parsed), [(end, expected)]);
        assert!(parsed.is_lossy());
    }
}

/// Fault kind 3: an unknown chunk id where the mesh chunk is expected. An
/// unknown chunk is skipped by its length; without a mesh chunk the MRM is empty.
#[test]
fn unknown_leading_chunk_is_skipped() {
    let bytes = mrm(&[b"A"]);
    // An unknown chunk before the mesh chunk.
    let mut patched = vec![0x07, 0xb1, 2, 0, 0, 0, 0xaa, 0xbb];
    patched.extend_from_slice(&bytes);
    mrm_strict_fails(&patched);
    let parsed = MultiResolutionMesh::parse(&patched, Gothic2, lenient()).unwrap();
    assert_eq!(
        parsed.value.positions,
        read(&bytes).positions,
        "mesh after the skipped chunk"
    );
    assert_eq!(
        diagnostics(&parsed),
        [(0, DiagnosticKind::UnknownChunk { id: 0xb107 })]
    );
    assert!(parsed.is_lossy());

    // The mesh chunk's own id replaced by an unknown one.
    let mut patched = bytes.clone();
    patched[0] = 0x07;
    mrm_strict_fails(&patched);
    let parsed = MultiResolutionMesh::parse(&patched, Gothic2, lenient()).unwrap();
    assert_eq!(parsed.value, MultiResolutionMesh::new(Gothic2));
    let end = bytes.len() - 6;
    assert_eq!(
        diagnostics(&parsed),
        [
            (0, DiagnosticKind::UnknownChunk { id: 0xb107 }),
            (end, DiagnosticKind::MissingChunk { id: 0xb100 }),
        ]
    );

    // A model mesh whose header chunk id is unknown keeps the default version.
    let mut mdm = MDM2.to_vec();
    assert_eq!(&mdm[..2], &[0x00, 0xd0]);
    mdm[0] = 0x07;
    assert!(ModelMesh::from_bytes(&mdm, Gothic2, Limits::default()).is_err());
    let parsed = ModelMesh::parse(&mdm, Gothic2, lenient()).unwrap();
    let mut expected = ModelMesh::from_bytes(MDM2, Gothic2, Limits::default()).unwrap();
    expected.version = ModelMesh::new(Gothic2).version;
    assert_eq!(parsed.value, expected);
    let end = chunk(&mdm, 0, 0xd040);
    assert_eq!(
        diagnostics(&parsed),
        [
            (0, DiagnosticKind::UnknownChunk { id: 0xd007 }),
            (end, DiagnosticKind::MissingChunk { id: 0xd000 }),
        ]
    );
}

/// Fault kind 4: a BINARY material record that declares fewer bytes than its
/// fields take. The fields are read by the material schema.
#[test]
fn material_record_shorter_than_its_fields_is_read_by_the_schema() {
    let bytes = mrm(&[b"A", b"B"]);
    let records = material_records(&bytes);
    assert_eq!(records.len(), 2);
    for (i, &at) in records.iter().enumerate() {
        let length = u32_at(&bytes, at);
        let mut patched = bytes.clone();
        set_u32(&mut patched, at, length - 4);
        mrm_strict_fails(&patched);
        let parsed = MultiResolutionMesh::parse(&patched, Gothic2, lenient()).unwrap();
        assert_eq!(parsed.value, read(&bytes), "record {i}");
        assert_eq!(
            diagnostics(&parsed),
            [(
                at,
                DiagnosticKind::MaterialRecordLength {
                    declared: length as usize - 4,
                    read: length as usize,
                }
            )]
        );
        assert!(!parsed.is_lossy());
    }
}

/// Fault kind 5: a BINARY material record that declares more bytes than its
/// fields take (as if it had extra fields). The record ends where the material
/// schema ends; the next record, or the mesh's fields, follow there.
#[test]
fn material_record_longer_than_its_fields_is_read_by_the_schema() {
    let bytes = mrm(&[b"A", b"B"]);
    for (i, &at) in material_records(&bytes).iter().enumerate() {
        let length = u32_at(&bytes, at);
        let mut patched = bytes.clone();
        set_u32(&mut patched, at, length + 3);
        mrm_strict_fails(&patched);
        let parsed = MultiResolutionMesh::parse(&patched, Gothic2, lenient()).unwrap();
        assert_eq!(parsed.value, read(&bytes), "record {i}");
        assert_eq!(
            diagnostics(&parsed),
            [(
                at,
                DiagnosticKind::MaterialRecordLength {
                    declared: length as usize + 3,
                    read: length as usize,
                }
            )]
        );
    }
}

/// A material record that really holds extra bytes after its fields, its length
/// counting them, followed by the next record: the extra bytes are skipped.
#[test]
fn material_record_with_extra_data_before_the_next_record_skips_it() {
    let bytes = mrm(&[b"A", b"B"]);
    let at = material_records(&bytes)[0];
    let length = u32_at(&bytes, at);
    let mut patched = bytes.clone();
    patched.splice(
        at + length as usize..at + length as usize,
        [0xAB; 5].iter().copied(),
    );
    set_u32(&mut patched, at, length + 5);
    set_u32(&mut patched, 2, u32_at(&bytes, 2) + 5);
    mrm_strict_fails(&patched);
    let parsed = MultiResolutionMesh::parse(&patched, Gothic2, lenient()).unwrap();
    assert_eq!(parsed.value, read(&bytes));
    assert_eq!(
        diagnostics(&parsed),
        [(
            at + length as usize,
            DiagnosticKind::TrailingBytes { bytes: 5 }
        )]
    );
    assert!(parsed.is_lossy());
}

/// A record whose declared length runs over the next record to the start of
/// the one after: a record starts where its fields end, so the declared length
/// is wrong and nothing is skipped.
#[test]
fn material_record_declaring_the_next_record_too_is_read_by_the_schema() {
    let bytes = mrm(&[b"A", b"A", b"A"]);
    let records = material_records(&bytes);
    assert_eq!(records.len(), 3);
    let (at, length) = (records[0], u32_at(&bytes, records[0]));
    // the third record's name field ("A\0") precedes its object
    let declared = (records[2] - 2 - at) as u32;
    let mut patched = bytes.clone();
    set_u32(&mut patched, at, declared);
    mrm_strict_fails(&patched);
    let parsed = MultiResolutionMesh::parse(&patched, Gothic2, lenient()).unwrap();
    assert_eq!(parsed.value, read(&bytes));
    assert_eq!(
        diagnostics(&parsed),
        [(
            at,
            DiagnosticKind::MaterialRecordLength {
                declared: declared as usize,
                read: length as usize,
            }
        )]
    );
    assert!(!parsed.is_lossy());
}

/// A mesh chunk that declares more than its section, its declared end inside
/// bytes that are no chunk: the declared length is wrong, the section is read
/// by its structure, and the bytes after it are trailing bytes.
#[test]
fn mesh_chunk_declared_end_inside_garbage_is_read_by_its_structure() {
    let bytes = mrm(&[b"A"]);
    let body = u32_at(&bytes, 2);
    let end = bytes.len() - 6;
    let mut patched = bytes[..end].to_vec();
    patched.extend([0xEE; 10]);
    set_u32(&mut patched, 2, body + 4);
    mrm_strict_fails(&patched);
    let parsed = MultiResolutionMesh::parse(&patched, Gothic2, lenient()).unwrap();
    assert_eq!(parsed.value, read(&bytes));
    assert_eq!(
        diagnostics(&parsed),
        [
            (
                0,
                DiagnosticKind::ChunkLength {
                    id: 0xb100,
                    declared: body + 4,
                    read: body as usize,
                }
            ),
            (end, DiagnosticKind::TrailingBytes { bytes: 10 }),
        ]
    );
}

/// A mesh chunk that really holds extra bytes after its section, its length
/// counting them, followed by the end chunk: the extra bytes are skipped and
/// noted as trailing bytes, not as a wrong chunk length.
#[test]
fn mesh_chunk_with_extra_data_before_the_end_chunk_skips_it() {
    let bytes = mrm(&[b"A"]);
    let end = bytes.len() - 6;
    for (extra, at_end) in [(7usize, false), (7, true)] {
        let mut patched = bytes.clone();
        patched.splice(end..end, std::iter::repeat_n(0xCD, extra));
        if at_end {
            // no end chunk: the declared end is the end of the input
            patched.truncate(end + extra);
        }
        set_u32(&mut patched, 2, u32_at(&bytes, 2) + extra as u32);
        mrm_strict_fails(&patched);
        let parsed = MultiResolutionMesh::parse(&patched, Gothic2, lenient()).unwrap();
        assert_eq!(parsed.value, read(&bytes));
        let mut expected = vec![(end, DiagnosticKind::TrailingBytes { bytes: extra })];
        if at_end {
            expected.push((end + extra, DiagnosticKind::MissingChunk { id: 0xb1ff }));
        }
        assert_eq!(diagnostics(&parsed), expected);
        assert!(parsed.is_lossy());
    }
}

/// Models: an attachment's and a soft-skin mesh's chunk length off, in an MDM
/// and in an MDL (hierarchy followed by the model mesh).
#[test]
fn model_mesh_sections_are_read_by_their_structure() {
    for (bytes, start) in [(MDM2, 0), (MDL2, chunk(MDL2, 0, 0xd000))] {
        let attachment = chunk(bytes, start, 0xb100);
        let skins = chunk(bytes, start, 0xd030);
        // The skins follow their 0xD030 chunk; the first skin's section is in it.
        let skin = chunk(bytes, skins + 6 + u32_at(bytes, skins + 2) as usize, 0xb100);
        for (at, delta) in [(attachment, 6i64), (attachment, -2), (skin, 6), (skin, -2)] {
            let mut patched = bytes.to_vec();
            let body = u32_at(bytes, at + 2);
            let declared = u32::try_from(i64::from(body) + delta).unwrap();
            set_u32(&mut patched, at + 2, declared);
            let expected = DiagnosticKind::ChunkLength {
                id: 0xb100,
                declared,
                read: body as usize,
            };
            if start == 0 {
                assert!(ModelMesh::from_bytes(&patched, Gothic2, Limits::default()).is_err());
                let parsed = ModelMesh::parse(&patched, Gothic2, lenient()).unwrap();
                let original = ModelMesh::from_bytes(bytes, Gothic2, Limits::default()).unwrap();
                assert_eq!(parsed.value, original);
                assert_eq!(diagnostics(&parsed), [(at, expected)]);
            } else {
                assert!(Model::from_bytes(&patched, Gothic2, Limits::default()).is_err());
                assert!(Model::parse(&patched, Gothic2, strict()).is_err());
                let parsed = Model::parse(&patched, Gothic2, lenient()).unwrap();
                let original = Model::from_bytes(bytes, Gothic2, Limits::default()).unwrap();
                assert_eq!(parsed.value, original);
                assert_eq!(diagnostics(&parsed), [(at, expected)]);
            }
        }
    }
}

/// Faults the lenient mode does not tolerate still fail: a section whose own
/// structure runs past the input, and an unknown chunk running past the input
/// before any mesh.
#[test]
fn broken_sections_still_fail_leniently() {
    let bytes = mrm(&[b"A"]);
    let cut = &bytes[..bytes.len() - 30];
    assert!(MultiResolutionMesh::parse(cut, Gothic2, lenient()).is_err());
    let mut unknown = vec![0x07, 0xb1, 0xff, 0xff, 0, 0];
    unknown.extend_from_slice(&bytes);
    assert!(MultiResolutionMesh::parse(&unknown, Gothic2, lenient()).is_err());
}

#[test]
fn every_truncation_and_length_patch_is_a_result() {
    let bytes = mrm(&[b"A", b"B"]);
    for n in 0..bytes.len() {
        let _ = MultiResolutionMesh::parse(&bytes[..n], Gothic2, lenient());
    }
    for n in 0..MDL2.len() {
        let _ = Model::parse(&MDL2[..n], Gothic2, lenient());
        let _ = ModelMesh::parse(&MDM2[..n.min(MDM2.len())], Gothic2, lenient());
    }
    for at in material_records(&bytes) {
        for length in [0, 1, 12, u32::MAX] {
            let mut patched = bytes.clone();
            set_u32(&mut patched, at, length);
            let _ = MultiResolutionMesh::parse(&patched, Gothic2, lenient());
        }
    }
}
