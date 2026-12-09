use zenkit::{
    GameVersion, Limits, animation, daedalus, font,
    mesh::{self, ModelMesh, MultiResolutionMesh},
    objects::{self, Graph, Link, Metadata, Object, ObjectArchive},
    texture,
    vfs::{Overwrite, ReadOptions, Vdf, Vfs, WriteOptions},
    world::{self, World},
};

const VDF: &[u8] = include_bytes!("../tests/fixtures/synthetic-vdf-minimal-g2.vdf");
const FONT: &[u8] = include_bytes!("../tests/fixtures/synthetic-font-g2.fnt");
const MRM: &[u8] = include_bytes!("../tests/fixtures/synthetic-mesh-mrm-g2.mrm");
const MDM: &[u8] = include_bytes!("../tests/fixtures/synthetic-mesh-mdm-g2.mdm");
const MAN: &[u8] = include_bytes!("../tests/fixtures/synthetic-animation-man-g1.man");
const MMB: &[u8] = include_bytes!("../tests/fixtures/synthetic-animation-mmb-g1.mmb");

#[test]
fn presets_for_installs_read_and_write_synthetic_files() {
    let archive = Vdf::from_owned(
        VDF.to_vec(),
        ReadOptions {
            limits: Limits::for_installs(),
        },
    )
    .unwrap();
    assert_eq!(
        archive
            .to_bytes_with_options(WriteOptions::for_installs())
            .unwrap(),
        VDF
    );
    let mut vfs = Vfs::new(Limits::for_installs());
    vfs.mount_archive(archive, b"/", Overwrite::ReplaceExisting)
        .unwrap();
    font::Font::from_bytes(FONT, font::Limits::for_installs()).unwrap();
    MultiResolutionMesh::from_bytes(MRM, GameVersion::Gothic2, mesh::Limits::for_installs())
        .unwrap();
    ModelMesh::from_bytes(MDM, GameVersion::Gothic2, mesh::Limits::for_installs()).unwrap();
    animation::ModelAnimation::from_bytes(MAN, animation::Limits::for_installs()).unwrap();
    zenkit::morph::MorphMesh::from_bytes(
        MMB,
        GameVersion::Gothic1,
        animation::Limits::for_installs(),
    )
    .unwrap();

    let mut graph = Graph::new().unwrap();
    let world = graph
        .insert(Object::World(World::new(GameVersion::Gothic2, false)))
        .unwrap();
    graph
        .add_root(Link::new(b"world".to_vec(), Some(world)))
        .unwrap();
    let document = ObjectArchive {
        metadata: Metadata::new(zenkit::archive::Format::BinSafe),
        game: GameVersion::Gothic2,
        graph,
    };
    let bytes = document.to_bytes(objects::Limits::for_installs()).unwrap();
    ObjectArchive::from_bytes(
        &bytes,
        GameVersion::Gothic2,
        objects::Limits::for_installs(),
    )
    .unwrap();
}

#[test]
fn preset_fields_no_measured_file_used_keep_their_defaults() {
    let (vfs, vfs_default) = (Limits::for_installs(), Limits::default());
    assert_eq!(vfs.compression_blocks, vfs_default.compression_blocks);
    assert_eq!(
        vfs.compression_block_bytes,
        vfs_default.compression_block_bytes
    );
    assert_eq!(
        vfs.compression_input_bytes,
        vfs_default.compression_input_bytes
    );
    assert_eq!(
        WriteOptions::for_installs().compression,
        WriteOptions::default().compression
    );
    let (m, m_default) = (mesh::Limits::for_installs(), mesh::Limits::default());
    assert_eq!(m.material_table_keys, m_default.material_table_keys);
    assert_eq!(m.material_table_entries, m_default.material_table_entries);
    assert_eq!(m.material_table_bytes, m_default.material_table_bytes);
    assert_eq!(m.texture.bytes, m_default.texture.bytes);
    let (a, a_default) = (
        animation::Limits::for_installs(),
        animation::Limits::default(),
    );
    assert_eq!(a.material_table_bytes, a_default.material_table_bytes);
    assert_eq!(
        texture::Limits::for_installs().conversion_bytes,
        texture::Limits::default().conversion_bytes
    );
    let (v, v_default) = (
        daedalus::vm::Limits::for_installs(),
        daedalus::vm::Limits::default(),
    );
    assert_eq!(v.host_depth, v_default.host_depth);
    assert_eq!(v.trace_frames, v_default.trace_frames);
    let w = world::Limits::for_installs();
    assert_eq!(
        w.geometry.texture.rgba_bytes,
        texture::Limits::default().rgba_bytes
    );
    assert_eq!(
        objects::Limits::for_installs().archive,
        zenkit::archive::Limits::for_installs()
    );
}

#[test]
fn decode_preset_is_finite_and_below_the_default() {
    let preset = daedalus::DecodeLimits::for_installs().instructions;
    assert_eq!(preset, 1 << 21);
    assert!(preset < daedalus::DecodeLimits::default().instructions);
}

#[test]
fn preset_values_beyond_usize_clamp() {
    let vfs = Limits::for_installs();
    let output = WriteOptions::for_installs().output_bytes;
    if usize::BITS >= 64 {
        assert_eq!(vfs.input_bytes as u64, 1 << 34);
        assert_eq!(vfs.payload_bytes as u64, 1 << 34);
        assert_eq!(output as u64, 1 << 32);
    } else {
        assert_eq!(vfs.input_bytes, usize::MAX);
        assert_eq!(vfs.payload_bytes, usize::MAX);
        assert_eq!(output, usize::MAX);
    }
}
