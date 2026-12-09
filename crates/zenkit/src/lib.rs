//! Rust archive, asset, world/savegame and Daedalus APIs.
//!
//! [`io`] provides byte readers and writers; [`values`] provides math and date
//! records. [`archive`] handles ASCII, BINARY and BIN_SAFE encodings, and
//! [`objects`] manages shared object identity.
//!
//! Start with [`vfs::Vdf`] to read or rewrite an ordinary or Union archive.
//! [`vfs::Vfs`] combines archives, host snapshots and inserted files; see its
//! [composition example](vfs::Vfs#compose-save-and-reopen).
//!
//! Names and paths remain raw bytes; callers choose text decoding. Parsing uses
//! finite [`Limits`]. [`Error`] retains available offsets, paths and I/O sources.
//! [`ContextError`] adds owned runtime labels while preserving the typed error.
//! Compression is a runtime format choice, available without a feature flag.
#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

pub mod animation;
pub mod archive;
pub mod cutscene;
pub mod daedalus;
pub mod model_script;
pub mod morph;

mod compression;
mod error;
pub mod font;
pub mod io;
pub mod logging;
pub mod material;
pub mod mesh;
pub mod objects;
pub mod savegame;
pub mod texture;
pub mod values;
pub mod vfs;
pub mod vob;
pub mod world;

pub use error::{ContextError, Error, ErrorKind, Result};

#[cfg(test)]
mod tests;

/// Game variant; this is distinct from an individual file's format version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameVersion {
    Gothic1,
    Gothic2,
}

/// Finite limits checked before allocating from file-controlled counts.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub input_bytes: usize,
    pub entries: usize,
    pub nesting: usize,
    /// Sum of file payload lengths, including overlapping source ranges.
    pub payload_bytes: usize,
    /// Maximum decoded payload length of one file (ordinary or compressed).
    pub file_payload_bytes: usize,
    /// Total compressed blocks visited, including aliased streams.
    pub compression_blocks: usize,
    /// Maximum decoded block size and compressed block length.
    pub compression_block_bytes: usize,
    /// Total encoded stream bytes visited, including headers and aliased streams.
    pub compression_input_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            input_bytes: 256 * 1024 * 1024,
            entries: 100_000,
            nesting: 128,
            payload_bytes: 256 * 1024 * 1024,
            file_payload_bytes: 64 * 1024 * 1024,
            compression_blocks: 100_000,
            compression_block_bytes: 1024 * 1024,
            compression_input_bytes: 256 * 1024 * 1024,
        }
    }
}

impl Limits {
    /// A preset for whole Gothic I and II installations with their mods.
    ///
    /// The defaults of the crate's limits suit single files and reject whole
    /// installations (a world or an archive of several hundred MiB). Each
    /// `Limits` type of the crate, [`daedalus::DecodeLimits`] and
    /// [`vfs::WriteOptions`] have a `for_installs` preset. Each value is the
    /// next power of two at or above twice the largest use measured over
    /// Gothic I, Gothic II with Night of the Raven and six mods: every file of
    /// each installation that the crate reads with unbounded limits, each
    /// archive mounted, written back, and every instance of every class of
    /// their scripts initialized. A value therefore covers its measured
    /// maximum with a margin of two to four times; the source states both for
    /// each value. Fields that no measured file used (Union compression,
    /// embedded material tables, texture conversion, some script runtime
    /// bounds) keep their defaults.
    ///
    /// The presets are not a superset of the defaults: in places they are
    /// tighter, notably the byte limits of a mesh, a texture and a font, the
    /// VM's fuel, the instruction count of [`daedalus::DecodeLimits`] and the
    /// dimension of a world's lightmaps. A caller reading mods that were not
    /// measured may need the defaults or larger values there.
    ///
    /// Running game logic in [`daedalus::vm`] may need more than the measured
    /// instance initialization. Values that do not fit `usize` on the target
    /// are clamped to `usize::MAX`.
    pub fn for_installs() -> Self {
        Self {
            // measured 5_178_732_118 (a mod's archives together), 3.32x
            input_bytes: clamp_usize(1 << 34),
            // measured 22_653, 2.89x
            entries: 1 << 16,
            // measured 6, 2.67x
            nesting: 16,
            // measured 4_867_724_210, 3.53x
            payload_bytes: clamp_usize(1 << 34),
            // measured 195_300_450 (a world), 2.75x
            file_payload_bytes: 1 << 29,
            // not used by the measured archives: the defaults
            ..Self::default()
        }
    }
}

/// `value`, or `usize::MAX` where `usize` cannot hold it.
pub(crate) const fn clamp_usize(value: u64) -> usize {
    if value > usize::MAX as u64 {
        usize::MAX
    } else {
        value as usize
    }
}
