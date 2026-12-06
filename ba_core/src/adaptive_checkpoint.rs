// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Versioned persistence for adaptive BA state.
//!
//! The checkpoint deliberately stores allostatic regional state and local unit
//! phenotype/plasticity values. It excludes wall/monotonic clocks, clock epochs,
//! telemetry samples, provider sequences, hysteresis history and scheduler state.
//! A restored runtime must create a new TemporalAdaptiveCycle from a fresh clock.

use crate::allostasis::{AllostasisSystem, AllostaticRegion};
use crate::homeostasis::{HomeostasisSystem, HomeostaticRegion};
use crate::World;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

const MAGIC: &[u8; 8] = b"BAADPT01";
const FORMAT_VERSION: u16 = 1;
const HEADER_LEN: usize = 20;
const CHECKSUM_LEN: usize = 8;
const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;
const MAX_REGIONS: usize = 4_096;
const MAX_UNITS: usize = 100_000;
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

static TEMP_FILE_SEQUENCE: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CheckpointSaveStage {
    PartialWrite,
    CompleteWrite,
    FileSync,
    Rename,
}

/// A unit's persistent phenotype and local plasticity parameters.
///
/// Environmental readings, signal concentrations and the unit's surrounding
/// region are intentionally not included. They are reconstructed from the
/// current world and current providers after restore.
#[derive(Clone, Debug, PartialEq)]
pub struct UnitAdaptiveState {
    pub region_id: u32,
    pub unit_id: u64,
    pub phenotype: [f64; 2],
    pub sensitivity: [f64; 2],
    pub learning_rate: f64,
}

/// A validated snapshot of adaptive state, independent of any runtime clock.
///
/// The checksum is a corruption detector, not a cryptographic authenticity
/// mechanism. Do not use this format as an untrusted interchange format.
#[derive(Clone, Debug, PartialEq)]
pub struct AdaptiveCheckpoint {
    allostasis: AllostasisSystem,
    homeostasis: HomeostasisSystem,
    world_region_ids: Vec<u32>,
    units: Vec<UnitAdaptiveState>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckpointError {
    Io(&'static str),
    /// Rename committed the replacement, but directory durability was not confirmed.
    CommittedButDurabilityUnconfirmed,
    InvalidAllostasis,
    InvalidHomeostasis,
    InvalidWorld,
    InvalidSnapshot,
    IncompatibleAllostasisTopology,
    IncompatibleHomeostasisTopology,
    IncompatibleWorldTopology,
    FileTooLarge,
    Truncated,
    InvalidMagic,
    UnsupportedVersion(u16),
    UnsupportedFlags,
    InvalidLength,
    ChecksumMismatch,
    TrailingPayload,
    LimitExceeded,
    ArithmeticOverflow,
}

impl AdaptiveCheckpoint {
    /// Capture allostatic state and unit phenotype/plasticity values.
    ///
    /// Region environments and signal concentrations are deliberately excluded:
    /// they represent the current environment, not acquired adaptive state.
    pub fn capture(
        allostasis: &AllostasisSystem,
        homeostasis: &HomeostasisSystem,
        world: &World,
    ) -> Result<Self, CheckpointError> {
        allostasis
            .validate()
            .map_err(|_| CheckpointError::InvalidAllostasis)?;
        homeostasis
            .validate()
            .map_err(|_| CheckpointError::InvalidHomeostasis)?;
        world
            .validate()
            .map_err(|_| CheckpointError::InvalidWorld)?;

        if allostasis.regions.len() > MAX_REGIONS
            || homeostasis.regions.len() > MAX_REGIONS
            || world.regions.len() > MAX_REGIONS
        {
            return Err(CheckpointError::LimitExceeded);
        }

        let unit_count = world
            .regions
            .iter()
            .try_fold(0usize, |count, region| {
                count.checked_add(region.units.len())
            })
            .ok_or(CheckpointError::ArithmeticOverflow)?;
        if unit_count > MAX_UNITS {
            return Err(CheckpointError::LimitExceeded);
        }

        let mut units = Vec::with_capacity(unit_count);
        for region in &world.regions {
            for unit in &region.units {
                units.push(UnitAdaptiveState {
                    region_id: region.id,
                    unit_id: unit.id,
                    phenotype: unit.phenotype,
                    sensitivity: unit.sensitivity,
                    learning_rate: unit.learning_rate,
                });
            }
        }

        let checkpoint = Self {
            allostasis: allostasis.clone(),
            homeostasis: homeostasis.clone(),
            world_region_ids: world.regions.iter().map(|region| region.id).collect(),
            units,
        };
        checkpoint.validate()?;
        Ok(checkpoint)
    }

    pub fn allostasis(&self) -> &AllostasisSystem {
        &self.allostasis
    }

    pub fn homeostasis(&self) -> &HomeostasisSystem {
        &self.homeostasis
    }

    pub fn unit_states(&self) -> &[UnitAdaptiveState] {
        &self.units
    }

    /// Apply the checkpoint only when the destination has the same region/unit
    /// identities. The operation stages both systems and commits neither on error.
    ///
    /// Current environmental conditions, signals, topology and diffusion settings
    /// are preserved from the destination World.
    pub fn restore_into(
        &self,
        allostasis: &mut AllostasisSystem,
        homeostasis: &mut HomeostasisSystem,
        world: &mut World,
    ) -> Result<(), CheckpointError> {
        self.validate()?;
        allostasis
            .validate()
            .map_err(|_| CheckpointError::InvalidAllostasis)?;
        homeostasis
            .validate()
            .map_err(|_| CheckpointError::InvalidHomeostasis)?;
        world
            .validate()
            .map_err(|_| CheckpointError::InvalidWorld)?;

        let expected_allostasis: BTreeSet<u32> =
            allostasis.regions.iter().map(|region| region.id).collect();
        let checkpoint_allostasis: BTreeSet<u32> = self
            .allostasis
            .regions
            .iter()
            .map(|region| region.id)
            .collect();
        if expected_allostasis != checkpoint_allostasis {
            return Err(CheckpointError::IncompatibleAllostasisTopology);
        }

        let expected_homeostasis: BTreeSet<u32> =
            homeostasis.regions.iter().map(|region| region.id).collect();
        let checkpoint_homeostasis: BTreeSet<u32> = self
            .homeostasis
            .regions
            .iter()
            .map(|region| region.id)
            .collect();
        if expected_homeostasis != checkpoint_homeostasis {
            return Err(CheckpointError::IncompatibleHomeostasisTopology);
        }

        let checkpoint_region_ids: BTreeSet<u32> = self.world_region_ids.iter().copied().collect();
        let destination_region_ids: BTreeSet<u32> =
            world.regions.iter().map(|region| region.id).collect();
        if checkpoint_region_ids != destination_region_ids {
            return Err(CheckpointError::IncompatibleWorldTopology);
        }

        let mut destination_units = BTreeMap::new();
        for (region_index, region) in world.regions.iter().enumerate() {
            for (unit_index, unit) in region.units.iter().enumerate() {
                destination_units.insert((region.id, unit.id), (region_index, unit_index));
            }
        }

        let checkpoint_keys: BTreeSet<(u32, u64)> = self
            .units
            .iter()
            .map(|unit| (unit.region_id, unit.unit_id))
            .collect();
        let destination_keys: BTreeSet<(u32, u64)> = destination_units.keys().copied().collect();
        if checkpoint_keys != destination_keys {
            return Err(CheckpointError::IncompatibleWorldTopology);
        }

        let mut staged_world = world.clone();
        for state in &self.units {
            let (region_index, unit_index) = destination_units
                .get(&(state.region_id, state.unit_id))
                .copied()
                .ok_or(CheckpointError::IncompatibleWorldTopology)?;
            let unit = &mut staged_world.regions[region_index].units[unit_index];
            unit.phenotype = state.phenotype;
            unit.sensitivity = state.sensitivity;
            unit.learning_rate = state.learning_rate;
        }
        staged_world
            .validate()
            .map_err(|_| CheckpointError::InvalidSnapshot)?;

        let staged_allostasis = self.allostasis.clone();
        staged_allostasis
            .validate()
            .map_err(|_| CheckpointError::InvalidSnapshot)?;
        let staged_homeostasis = self.homeostasis.clone();
        staged_homeostasis
            .validate()
            .map_err(|_| CheckpointError::InvalidSnapshot)?;

        *allostasis = staged_allostasis;
        *homeostasis = staged_homeostasis;
        *world = staged_world;
        Ok(())
    }

    /// Encode the checkpoint in a deterministic, bounded, versioned binary format.
    pub fn to_bytes(&self) -> Result<Vec<u8>, CheckpointError> {
        self.validate()?;

        let mut payload = Vec::new();
        put_u32(
            &mut payload,
            u32::try_from(self.allostasis.regions.len())
                .map_err(|_| CheckpointError::LimitExceeded)?,
        );
        for region in &self.allostasis.regions {
            encode_allostatic_region(&mut payload, region);
        }

        put_u32(
            &mut payload,
            u32::try_from(self.homeostasis.regions.len())
                .map_err(|_| CheckpointError::LimitExceeded)?,
        );
        for region in &self.homeostasis.regions {
            encode_homeostatic_region(&mut payload, region);
        }

        put_u32(
            &mut payload,
            u32::try_from(self.world_region_ids.len())
                .map_err(|_| CheckpointError::LimitExceeded)?,
        );
        for region_id in &self.world_region_ids {
            put_u32(&mut payload, *region_id);
        }

        put_u32(
            &mut payload,
            u32::try_from(self.units.len()).map_err(|_| CheckpointError::LimitExceeded)?,
        );
        for unit in &self.units {
            put_u32(&mut payload, unit.region_id);
            put_u64(&mut payload, unit.unit_id);
            for value in unit.phenotype {
                put_f64(&mut payload, value);
            }
            for value in unit.sensitivity {
                put_f64(&mut payload, value);
            }
            put_f64(&mut payload, unit.learning_rate);
        }

        let payload_len =
            u64::try_from(payload.len()).map_err(|_| CheckpointError::ArithmeticOverflow)?;
        let mut bytes = Vec::with_capacity(
            HEADER_LEN
                .checked_add(payload.len())
                .and_then(|length| length.checked_add(CHECKSUM_LEN))
                .ok_or(CheckpointError::ArithmeticOverflow)?,
        );
        bytes.extend_from_slice(MAGIC);
        put_u16(&mut bytes, FORMAT_VERSION);
        put_u16(&mut bytes, 0);
        put_u64(&mut bytes, payload_len);
        bytes.extend_from_slice(&payload);

        if bytes
            .len()
            .checked_add(CHECKSUM_LEN)
            .ok_or(CheckpointError::ArithmeticOverflow)?
            > MAX_FILE_BYTES
        {
            return Err(CheckpointError::FileTooLarge);
        }

        let digest = checksum(&bytes);
        put_u64(&mut bytes, digest);
        Ok(bytes)
    }

    /// Decode and fully validate a checkpoint before returning it.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CheckpointError> {
        if bytes.len() > MAX_FILE_BYTES {
            return Err(CheckpointError::FileTooLarge);
        }
        if bytes.len() < HEADER_LEN + CHECKSUM_LEN {
            return Err(CheckpointError::Truncated);
        }
        if &bytes[..MAGIC.len()] != MAGIC {
            return Err(CheckpointError::InvalidMagic);
        }

        let mut header = Reader::new(&bytes[MAGIC.len()..HEADER_LEN]);
        let version = header.read_u16()?;
        let flags = header.read_u16()?;
        let payload_len =
            usize::try_from(header.read_u64()?).map_err(|_| CheckpointError::InvalidLength)?;

        if version != FORMAT_VERSION {
            return Err(CheckpointError::UnsupportedVersion(version));
        }
        if flags != 0 {
            return Err(CheckpointError::UnsupportedFlags);
        }

        let expected_len = HEADER_LEN
            .checked_add(payload_len)
            .and_then(|length| length.checked_add(CHECKSUM_LEN))
            .ok_or(CheckpointError::ArithmeticOverflow)?;
        if expected_len != bytes.len() {
            return Err(CheckpointError::InvalidLength);
        }

        let checksum_offset = bytes.len() - CHECKSUM_LEN;
        let stored_checksum = u64::from_le_bytes(
            bytes[checksum_offset..]
                .try_into()
                .map_err(|_| CheckpointError::Truncated)?,
        );
        if checksum(&bytes[..checksum_offset]) != stored_checksum {
            return Err(CheckpointError::ChecksumMismatch);
        }

        let payload_end = HEADER_LEN
            .checked_add(payload_len)
            .ok_or(CheckpointError::ArithmeticOverflow)?;
        let mut reader = Reader::new(&bytes[HEADER_LEN..payload_end]);

        let region_count = reader.read_count(MAX_REGIONS)?;
        if region_count == 0 {
            return Err(CheckpointError::InvalidSnapshot);
        }
        let mut regions = Vec::with_capacity(region_count);
        for _ in 0..region_count {
            regions.push(decode_allostatic_region(&mut reader)?);
        }

        let homeostasis_count = reader.read_count(MAX_REGIONS)?;
        if homeostasis_count == 0 {
            return Err(CheckpointError::InvalidSnapshot);
        }
        let mut homeostasis_regions = Vec::with_capacity(homeostasis_count);
        for _ in 0..homeostasis_count {
            homeostasis_regions.push(decode_homeostatic_region(&mut reader)?);
        }

        let world_region_count = reader.read_count(MAX_REGIONS)?;
        if world_region_count == 0 {
            return Err(CheckpointError::InvalidSnapshot);
        }
        let mut world_region_ids = Vec::with_capacity(world_region_count);
        for _ in 0..world_region_count {
            world_region_ids.push(reader.read_u32()?);
        }

        let unit_count = reader.read_count(MAX_UNITS)?;
        let mut units = Vec::with_capacity(unit_count);
        for _ in 0..unit_count {
            let region_id = reader.read_u32()?;
            let unit_id = reader.read_u64()?;
            let phenotype = [reader.read_f64()?, reader.read_f64()?];
            let sensitivity = [reader.read_f64()?, reader.read_f64()?];
            let learning_rate = reader.read_f64()?;
            units.push(UnitAdaptiveState {
                region_id,
                unit_id,
                phenotype,
                sensitivity,
                learning_rate,
            });
        }

        if !reader.is_empty() {
            return Err(CheckpointError::TrailingPayload);
        }

        let checkpoint = Self {
            allostasis: AllostasisSystem { regions },
            homeostasis: HomeostasisSystem {
                regions: homeostasis_regions,
            },
            world_region_ids,
            units,
        };
        checkpoint.validate()?;
        Ok(checkpoint)
    }

    /// Load a checkpoint with a strict size limit before allocating its contents.
    pub fn load(path: &Path) -> Result<Self, CheckpointError> {
        let file = File::open(path).map_err(|_| CheckpointError::Io("open"))?;
        let metadata = file
            .metadata()
            .map_err(|_| CheckpointError::Io("metadata"))?;
        if !metadata.is_file() {
            return Err(CheckpointError::InvalidSnapshot);
        }
        if metadata.len() > MAX_FILE_BYTES as u64 {
            return Err(CheckpointError::FileTooLarge);
        }

        let mut bytes = Vec::with_capacity(metadata.len() as usize);
        file.take((MAX_FILE_BYTES as u64) + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| CheckpointError::Io("read"))?;
        Self::from_bytes(&bytes)
    }

    /// Atomically replace a checkpoint using a same-directory temporary file.
    ///
    /// The temporary file is exclusively created with mode 0600 on Unix,
    /// synchronized before rename, and removed on any pre-rename failure.
    /// The parent directory is synchronized after rename on Unix.
    ///
    /// Concurrent saves to the same destination each publish a complete snapshot.
    /// The last successful rename wins; callers must coordinate save ordering when
    /// a newer logical snapshot must never be replaced by an older one.
    pub fn save_atomic(&self, path: &Path) -> Result<(), CheckpointError> {
        self.save_atomic_with_hook(path, |_| Ok(()))
    }

    /// Internal stage hook used to inject deterministic failures at persistence
    /// boundaries. Production callers use save_atomic with a no-op hook.
    fn save_atomic_with_hook<F>(
        &self,
        path: &Path,
        after_stage: F,
    ) -> Result<(), CheckpointError>
    where
        F: FnMut(CheckpointSaveStage) -> Result<(), CheckpointError>,
    {
        self.save_atomic_with_hooks(path, after_stage, sync_parent_directory)
    }

    /// Inject the parent-directory sync operation as well as write-stage failures.
    /// This distinguishes a pre-commit failure from a failure after rename published
    /// the replacement but before directory-entry durability was confirmed.
    fn save_atomic_with_hooks<F, S>(
        &self,
        path: &Path,
        mut after_stage: F,
        sync_parent: S,
    ) -> Result<(), CheckpointError>
    where
        F: FnMut(CheckpointSaveStage) -> Result<(), CheckpointError>,
        S: FnOnce(&Path) -> Result<(), CheckpointError>,
    {
        let bytes = self.to_bytes()?;
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let file_name = path
            .file_name()
            .ok_or(CheckpointError::InvalidSnapshot)?
            .to_string_lossy();

        let sequence = loop {
            let current = TEMP_FILE_SEQUENCE.load(Ordering::Relaxed);
            let next = current
                .checked_add(1)
                .ok_or(CheckpointError::ArithmeticOverflow)?;
            if TEMP_FILE_SEQUENCE
                .compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
            {
                break current;
            }
        };
        let temporary_name = format!(".{file_name}.tmp-{}-{sequence}", std::process::id());
        let temporary_path = parent.join(temporary_name);

        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);

        let write_result = (|| {
            let mut file = options
                .open(&temporary_path)
                .map_err(|_| CheckpointError::Io("create temporary checkpoint"))?;
            let split_at = (bytes.len() / 2).max(1);
            file.write_all(&bytes[..split_at])
                .map_err(|_| CheckpointError::Io("write temporary checkpoint"))?;
            after_stage(CheckpointSaveStage::PartialWrite)?;
            file.write_all(&bytes[split_at..])
                .map_err(|_| CheckpointError::Io("write temporary checkpoint"))?;
            after_stage(CheckpointSaveStage::CompleteWrite)?;
            file.sync_all()
                .map_err(|_| CheckpointError::Io("sync temporary checkpoint"))?;
            after_stage(CheckpointSaveStage::FileSync)?;
            drop(file);

            fs::rename(&temporary_path, path)
                .map_err(|_| CheckpointError::Io("atomic checkpoint rename"))?;
            after_stage(CheckpointSaveStage::Rename)?;
            classify_post_rename_directory_sync(sync_parent(parent))?;
            Ok(())
        })();

        if write_result.is_err() {
            let _ = fs::remove_file(&temporary_path);
        }
        write_result
    }

    fn validate(&self) -> Result<(), CheckpointError> {
        self.allostasis
            .validate()
            .map_err(|_| CheckpointError::InvalidAllostasis)?;
        self.homeostasis
            .validate()
            .map_err(|_| CheckpointError::InvalidHomeostasis)?;

        if self.allostasis.regions.len() > MAX_REGIONS
            || self.homeostasis.regions.len() > MAX_REGIONS
            || self.units.len() > MAX_UNITS
        {
            return Err(CheckpointError::LimitExceeded);
        }

        if self.world_region_ids.is_empty() || self.world_region_ids.len() > MAX_REGIONS {
            return Err(CheckpointError::LimitExceeded);
        }
        let world_region_ids: BTreeSet<u32> = self.world_region_ids.iter().copied().collect();
        if world_region_ids.len() != self.world_region_ids.len() {
            return Err(CheckpointError::InvalidSnapshot);
        }

        let mut unit_keys = BTreeSet::new();
        let mut unit_ids = BTreeSet::new();
        for unit in &self.units {
            if !world_region_ids.contains(&unit.region_id) {
                return Err(CheckpointError::InvalidSnapshot);
            }
            let values = [
                unit.phenotype[0],
                unit.phenotype[1],
                unit.sensitivity[0],
                unit.sensitivity[1],
                unit.learning_rate,
            ];
            if values
                .iter()
                .any(|value| !value.is_finite() || !(0.0..=1.0).contains(value))
            {
                return Err(CheckpointError::InvalidSnapshot);
            }
            if !unit_keys.insert((unit.region_id, unit.unit_id)) || !unit_ids.insert(unit.unit_id) {
                return Err(CheckpointError::InvalidSnapshot);
            }
        }
        Ok(())
    }
}

fn encode_allostatic_region(output: &mut Vec<u8>, region: &AllostaticRegion) {
    put_u32(output, region.id);
    output.push(u8::from(region.adaptation_active));
    for value in [
        region.target,
        region.reference_target,
        region.desired_target,
        region.lower_target_bound,
        region.upper_target_bound,
        region.persistence_tau,
        region.persistence_memory,
        region.activation_threshold,
        region.deactivation_threshold,
        region.adaptation_gain,
        region.max_target_change_rate,
        region.adaptation_reserve,
        region.adaptation_cost_per_unit,
        region.allostatic_load,
        region.maintenance_load_rate,
        region.load_recovery_rate,
    ] {
        put_f64(output, value);
    }
}

fn decode_allostatic_region(reader: &mut Reader<'_>) -> Result<AllostaticRegion, CheckpointError> {
    let id = reader.read_u32()?;
    let adaptation_active = match reader.read_u8()? {
        0 => false,
        1 => true,
        _ => return Err(CheckpointError::InvalidSnapshot),
    };

    Ok(AllostaticRegion {
        id,
        adaptation_active,
        target: reader.read_f64()?,
        reference_target: reader.read_f64()?,
        desired_target: reader.read_f64()?,
        lower_target_bound: reader.read_f64()?,
        upper_target_bound: reader.read_f64()?,
        persistence_tau: reader.read_f64()?,
        persistence_memory: reader.read_f64()?,
        activation_threshold: reader.read_f64()?,
        deactivation_threshold: reader.read_f64()?,
        adaptation_gain: reader.read_f64()?,
        max_target_change_rate: reader.read_f64()?,
        adaptation_reserve: reader.read_f64()?,
        adaptation_cost_per_unit: reader.read_f64()?,
        allostatic_load: reader.read_f64()?,
        maintenance_load_rate: reader.read_f64()?,
        load_recovery_rate: reader.read_f64()?,
    })
}

fn encode_homeostatic_region(output: &mut Vec<u8>, region: &HomeostaticRegion) {
    put_u32(output, region.id);
    for value in [
        region.state,
        region.target,
        region.lower_bound,
        region.upper_bound,
        region.gain,
        region.max_adjustment_rate,
        region.energy_reserve,
        region.energy_cost_per_unit,
    ] {
        put_f64(output, value);
    }
}

fn decode_homeostatic_region(
    reader: &mut Reader<'_>,
) -> Result<HomeostaticRegion, CheckpointError> {
    Ok(HomeostaticRegion {
        id: reader.read_u32()?,
        state: reader.read_f64()?,
        target: reader.read_f64()?,
        lower_bound: reader.read_f64()?,
        upper_bound: reader.read_f64()?,
        gain: reader.read_f64()?,
        max_adjustment_rate: reader.read_f64()?,
        energy_reserve: reader.read_f64()?,
        energy_cost_per_unit: reader.read_f64()?,
    })
}

fn put_u16(output: &mut Vec<u8>, value: u16) {
    output.extend_from_slice(&value.to_le_bytes());
}

fn put_u32(output: &mut Vec<u8>, value: u32) {
    output.extend_from_slice(&value.to_le_bytes());
}

fn put_u64(output: &mut Vec<u8>, value: u64) {
    output.extend_from_slice(&value.to_le_bytes());
}

fn put_f64(output: &mut Vec<u8>, value: f64) {
    output.extend_from_slice(&value.to_bits().to_le_bytes());
}

fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(FNV_OFFSET_BASIS, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(FNV_PRIME)
    })
}

/// Rename has already published the new snapshot; report durability uncertainty distinctly.
fn classify_post_rename_directory_sync(
    result: Result<(), CheckpointError>,
) -> Result<(), CheckpointError> {
    result.map_err(|_| CheckpointError::CommittedButDurabilityUnconfirmed)
}

fn sync_parent_directory(parent: &Path) -> Result<(), CheckpointError> {
    #[cfg(unix)]
    {
        File::open(parent)
            .and_then(|directory| directory.sync_all())
            .map_err(|_| CheckpointError::Io("sync checkpoint directory"))?;
    }
    #[cfg(not(unix))]
    {
        let _ = parent;
    }
    Ok(())
}

struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn read_exact<const N: usize>(&mut self) -> Result<[u8; N], CheckpointError> {
        let end = self
            .offset
            .checked_add(N)
            .ok_or(CheckpointError::ArithmeticOverflow)?;
        let slice = self
            .bytes
            .get(self.offset..end)
            .ok_or(CheckpointError::Truncated)?;
        self.offset = end;
        slice.try_into().map_err(|_| CheckpointError::Truncated)
    }

    fn read_u8(&mut self) -> Result<u8, CheckpointError> {
        Ok(self.read_exact::<1>()?[0])
    }

    fn read_u16(&mut self) -> Result<u16, CheckpointError> {
        Ok(u16::from_le_bytes(self.read_exact()?))
    }

    fn read_u32(&mut self) -> Result<u32, CheckpointError> {
        Ok(u32::from_le_bytes(self.read_exact()?))
    }

    fn read_u64(&mut self) -> Result<u64, CheckpointError> {
        Ok(u64::from_le_bytes(self.read_exact()?))
    }

    fn read_f64(&mut self) -> Result<f64, CheckpointError> {
        Ok(f64::from_bits(self.read_u64()?))
    }

    fn read_count(&mut self, maximum: usize) -> Result<usize, CheckpointError> {
        let count =
            usize::try_from(self.read_u32()?).map_err(|_| CheckpointError::LimitExceeded)?;
        if count > maximum {
            return Err(CheckpointError::LimitExceeded);
        }
        Ok(count)
    }

    fn is_empty(&self) -> bool {
        self.offset == self.bytes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::homeostasis::{HomeostasisRegionId, HomeostaticRegion};
    use crate::{Connection, EnvironmentState, Region, Unit, World};
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn allostatic_region(id: u32, target: f64) -> AllostaticRegion {
        AllostaticRegion {
            id,
            target,
            reference_target: 0.0,
            desired_target: target,
            lower_target_bound: -1.0,
            upper_target_bound: 1.0,
            persistence_tau: 2.0,
            persistence_memory: 0.25,
            activation_threshold: 0.4,
            deactivation_threshold: 0.1,
            adaptation_active: true,
            adaptation_gain: 0.2,
            max_target_change_rate: 0.15,
            adaptation_reserve: 0.7,
            adaptation_cost_per_unit: 0.5,
            allostatic_load: 0.3,
            maintenance_load_rate: 0.05,
            load_recovery_rate: 0.02,
        }
    }

    fn allostasis() -> AllostasisSystem {
        AllostasisSystem {
            regions: vec![allostatic_region(1, 0.35), allostatic_region(2, -0.2)],
        }
    }

    fn homeostatic_region(id: HomeostasisRegionId, state: f64) -> HomeostaticRegion {
        HomeostaticRegion {
            id,
            state,
            target: 0.0,
            lower_bound: -1.0,
            upper_bound: 1.0,
            gain: 0.5,
            max_adjustment_rate: 0.2,
            energy_reserve: 0.8,
            energy_cost_per_unit: 0.5,
        }
    }

    fn homeostasis() -> HomeostasisSystem {
        HomeostasisSystem {
            regions: vec![homeostatic_region(11, 0.2), homeostatic_region(12, -0.3)],
        }
    }

    fn world() -> World {
        World {
            regions: vec![
                Region {
                    id: 10,
                    niche_id: 100,
                    environment: EnvironmentState {
                        conditions: [0.1, 0.2],
                    },
                    signal: 0.3,
                    units: vec![
                        Unit {
                            id: 1001,
                            phenotype: [0.8, 0.2],
                            sensitivity: [0.6, 0.7],
                            learning_rate: 0.15,
                        },
                        Unit {
                            id: 1002,
                            phenotype: [0.4, 0.9],
                            sensitivity: [0.8, 0.3],
                            learning_rate: 0.25,
                        },
                    ],
                },
                Region {
                    id: 20,
                    niche_id: 200,
                    environment: EnvironmentState {
                        conditions: [0.7, 0.6],
                    },
                    signal: 0.9,
                    units: vec![Unit {
                        id: 2001,
                        phenotype: [0.2, 0.8],
                        sensitivity: [0.9, 0.5],
                        learning_rate: 0.1,
                    }],
                },
                Region {
                    id: 30,
                    niche_id: 300,
                    environment: EnvironmentState {
                        conditions: [0.5, 0.5],
                    },
                    signal: 0.5,
                    units: vec![],
                },
            ],
            connections: vec![Connection {
                a: 10,
                b: 20,
                permeability: 0.25,
            }],
            diffusion_rate: 0.2,
        }
    }

    fn temporary_path(label: &str) -> std::path::PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "ba-checkpoint-{label}-{}-{nonce}.bin",
            std::process::id()
        ))
    }

    #[test]
    fn checkpoint_round_trip_restores_adaptation_but_preserves_current_environment() {
        let mut source_allostasis = allostasis();
        source_allostasis.regions[0].target = 0.62;
        source_allostasis.regions[0].adaptation_reserve = 0.41;
        source_allostasis.regions[0].allostatic_load = 0.88;
        source_allostasis.regions[1].persistence_memory = -0.34;

        let mut source_homeostasis = homeostasis();
        source_homeostasis.regions[0].state = 0.73;
        source_homeostasis.regions[0].energy_reserve = 0.22;

        let mut source_world = world();
        source_world.regions[0].units[0].phenotype = [0.95, 0.05];
        source_world.regions[0].units[0].sensitivity = [0.3, 0.4];
        source_world.regions[0].units[0].learning_rate = 0.33;

        let checkpoint =
            AdaptiveCheckpoint::capture(&source_allostasis, &source_homeostasis, &source_world)
                .unwrap();
        let encoded = checkpoint.to_bytes().unwrap();
        let decoded = AdaptiveCheckpoint::from_bytes(&encoded).unwrap();
        assert_eq!(decoded, checkpoint);
        assert_eq!(decoded.to_bytes().unwrap(), encoded);

        let mut destination_allostasis = allostasis();
        let mut destination_homeostasis = homeostasis();
        let mut destination_world = world();
        destination_world.regions[0].environment.conditions = [0.55, 0.45];
        destination_world.regions[0].signal = 0.77;
        let current_environment = destination_world.regions[0].environment;
        let current_signal = destination_world.regions[0].signal;
        let current_connections = destination_world.connections.clone();

        decoded
            .restore_into(
                &mut destination_allostasis,
                &mut destination_homeostasis,
                &mut destination_world,
            )
            .unwrap();

        assert_eq!(destination_allostasis, source_allostasis);
        assert_eq!(destination_homeostasis, source_homeostasis);
        assert_eq!(
            destination_world.regions[0].units[0].phenotype,
            [0.95, 0.05]
        );
        assert_eq!(
            destination_world.regions[0].units[0].sensitivity,
            [0.3, 0.4]
        );
        assert_eq!(destination_world.regions[0].units[0].learning_rate, 0.33);
        assert_eq!(
            destination_world.regions[0].environment,
            current_environment
        );
        assert_eq!(destination_world.regions[0].signal, current_signal);
        assert_eq!(destination_world.connections, current_connections);
    }

    #[test]
    fn restore_rejects_incompatible_world_topology_without_partial_mutation() {
        let checkpoint =
            AdaptiveCheckpoint::capture(&allostasis(), &homeostasis(), &world()).unwrap();
        let mut destination_allostasis = allostasis();
        let mut destination_homeostasis = homeostasis();
        let mut destination_world = world();
        destination_world.regions[0].units[0].id = 9999;
        let before_allostasis = destination_allostasis.clone();
        let before_homeostasis = destination_homeostasis.clone();
        let before_world = destination_world.clone();

        assert_eq!(
            checkpoint.restore_into(
                &mut destination_allostasis,
                &mut destination_homeostasis,
                &mut destination_world,
            ),
            Err(CheckpointError::IncompatibleWorldTopology)
        );
        assert_eq!(destination_allostasis, before_allostasis);
        assert_eq!(destination_homeostasis, before_homeostasis);
        assert_eq!(destination_world, before_world);
    }

    #[test]
    fn restore_rejects_changed_empty_world_region_identity() {
        let checkpoint =
            AdaptiveCheckpoint::capture(&allostasis(), &homeostasis(), &world()).unwrap();
        let mut destination_allostasis = allostasis();
        let mut destination_homeostasis = homeostasis();
        let mut destination_world = world();
        destination_world.regions[2].id = 31;
        let before_allostasis = destination_allostasis.clone();
        let before_homeostasis = destination_homeostasis.clone();
        let before_world = destination_world.clone();

        assert_eq!(
            checkpoint.restore_into(
                &mut destination_allostasis,
                &mut destination_homeostasis,
                &mut destination_world,
            ),
            Err(CheckpointError::IncompatibleWorldTopology)
        );
        assert_eq!(destination_allostasis, before_allostasis);
        assert_eq!(destination_homeostasis, before_homeostasis);
        assert_eq!(destination_world, before_world);
    }

    #[test]
    fn restore_rejects_incompatible_allostasis_topology_without_partial_mutation() {
        let checkpoint =
            AdaptiveCheckpoint::capture(&allostasis(), &homeostasis(), &world()).unwrap();
        let mut destination_allostasis = allostasis();
        destination_allostasis.regions[0].id = 999;
        let mut destination_homeostasis = homeostasis();
        let mut destination_world = world();
        let before_allostasis = destination_allostasis.clone();
        let before_homeostasis = destination_homeostasis.clone();
        let before_world = destination_world.clone();

        assert_eq!(
            checkpoint.restore_into(
                &mut destination_allostasis,
                &mut destination_homeostasis,
                &mut destination_world,
            ),
            Err(CheckpointError::IncompatibleAllostasisTopology)
        );
        assert_eq!(destination_allostasis, before_allostasis);
        assert_eq!(destination_homeostasis, before_homeostasis);
        assert_eq!(destination_world, before_world);
    }

    #[test]
    fn restore_rejects_incompatible_homeostasis_topology_without_partial_mutation() {
        let checkpoint =
            AdaptiveCheckpoint::capture(&allostasis(), &homeostasis(), &world()).unwrap();
        let mut destination_allostasis = allostasis();
        let mut destination_homeostasis = homeostasis();
        destination_homeostasis.regions[0].id = 999;
        let mut destination_world = world();
        let before_allostasis = destination_allostasis.clone();
        let before_homeostasis = destination_homeostasis.clone();
        let before_world = destination_world.clone();

        assert_eq!(
            checkpoint.restore_into(
                &mut destination_allostasis,
                &mut destination_homeostasis,
                &mut destination_world,
            ),
            Err(CheckpointError::IncompatibleHomeostasisTopology)
        );
        assert_eq!(destination_allostasis, before_allostasis);
        assert_eq!(destination_homeostasis, before_homeostasis);
        assert_eq!(destination_world, before_world);
    }

    #[test]
    fn checksum_detects_corruption_and_truncation_is_rejected() {
        let checkpoint =
            AdaptiveCheckpoint::capture(&allostasis(), &homeostasis(), &world()).unwrap();
        let encoded = checkpoint.to_bytes().unwrap();

        let mut corrupted = encoded.clone();
        corrupted[HEADER_LEN + 5] ^= 0x40;
        assert_eq!(
            AdaptiveCheckpoint::from_bytes(&corrupted),
            Err(CheckpointError::ChecksumMismatch)
        );
        assert_eq!(
            AdaptiveCheckpoint::from_bytes(&encoded[..encoded.len() - 3]),
            Err(CheckpointError::InvalidLength)
        );
    }

    #[test]
    fn decoder_rejects_unsupported_versions_and_non_finite_state() {
        let checkpoint =
            AdaptiveCheckpoint::capture(&allostasis(), &homeostasis(), &world()).unwrap();
        let mut unsupported = checkpoint.to_bytes().unwrap();
        unsupported[8..10].copy_from_slice(&2u16.to_le_bytes());
        let digest = checksum(&unsupported[..unsupported.len() - CHECKSUM_LEN]);
        let tail = unsupported.len() - CHECKSUM_LEN;
        unsupported[tail..].copy_from_slice(&digest.to_le_bytes());
        assert_eq!(
            AdaptiveCheckpoint::from_bytes(&unsupported),
            Err(CheckpointError::UnsupportedVersion(2))
        );

        let mut non_finite = checkpoint.to_bytes().unwrap();
        let first_allostatic_value_offset = HEADER_LEN + 4 + 4 + 1;
        non_finite[first_allostatic_value_offset..first_allostatic_value_offset + 8]
            .copy_from_slice(&f64::NAN.to_bits().to_le_bytes());
        let digest = checksum(&non_finite[..non_finite.len() - CHECKSUM_LEN]);
        let tail = non_finite.len() - CHECKSUM_LEN;
        non_finite[tail..].copy_from_slice(&digest.to_le_bytes());
        assert_eq!(
            AdaptiveCheckpoint::from_bytes(&non_finite),
            Err(CheckpointError::InvalidAllostasis)
        );
    }

    #[test]
    fn atomic_file_save_load_and_replace_preserve_permissions() {
        let path = temporary_path("atomic");
        let source_allostasis = allostasis();
        let source_homeostasis = homeostasis();
        let source_world = world();
        let checkpoint =
            AdaptiveCheckpoint::capture(&source_allostasis, &source_homeostasis, &source_world)
                .unwrap();

        checkpoint.save_atomic(&path).unwrap();
        let loaded = AdaptiveCheckpoint::load(&path).unwrap();
        assert_eq!(loaded, checkpoint);

        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        }

        let mut replacement_allostasis = allostasis();
        replacement_allostasis.regions[0].adaptation_reserve = 0.11;
        let replacement = AdaptiveCheckpoint::capture(
            &replacement_allostasis,
            &source_homeostasis,
            &source_world,
        )
        .unwrap();
        replacement.save_atomic(&path).unwrap();
        assert_eq!(AdaptiveCheckpoint::load(&path).unwrap(), replacement);

        fs::remove_file(path).unwrap();
    }

    #[test]
    fn concurrent_atomic_saves_keep_destination_reads_complete() {
        use std::sync::{Arc, Barrier};

        const WRITER_COUNT: usize = 8;
        const SAVE_ROUNDS: usize = 8;

        let path = temporary_path("concurrent-saves");
        let source_homeostasis = homeostasis();
        let source_world = world();
        let mut checkpoints = Vec::with_capacity(WRITER_COUNT);

        for writer_index in 0..WRITER_COUNT {
            let mut writer_allostasis = allostasis();
            writer_allostasis.regions[0].adaptation_reserve =
                writer_index as f64 / (WRITER_COUNT - 1) as f64;
            checkpoints.push(
                AdaptiveCheckpoint::capture(&writer_allostasis, &source_homeostasis, &source_world)
                    .unwrap(),
            );
        }

        // Seed the destination so every concurrent reader observes either this
        // complete snapshot or one of the complete replacements.
        checkpoints[0].save_atomic(&path).unwrap();

        let barrier = Arc::new(Barrier::new(WRITER_COUNT + 1));
        let mut writers = Vec::with_capacity(WRITER_COUNT);

        for checkpoint in &checkpoints {
            let checkpoint = checkpoint.clone();
            let writer_path = path.clone();
            let writer_barrier = Arc::clone(&barrier);
            writers.push(std::thread::spawn(move || {
                let mut save_failed = false;
                for _ in 0..SAVE_ROUNDS {
                    writer_barrier.wait();
                    save_failed |= checkpoint.save_atomic(&writer_path).is_err();
                    writer_barrier.wait();
                }
                save_failed
            }));
        }

        let reader_path = path.clone();
        let reader_checkpoints = checkpoints.clone();
        let reader_barrier = Arc::clone(&barrier);
        let reader = std::thread::spawn(move || {
            let mut read_failed = false;
            for _ in 0..SAVE_ROUNDS {
                reader_barrier.wait();
                match AdaptiveCheckpoint::load(&reader_path) {
                    Ok(observed) => {
                        read_failed |= !reader_checkpoints.contains(&observed);
                    }
                    Err(_) => read_failed = true,
                }
                reader_barrier.wait();
            }
            read_failed
        });

        for writer in writers {
            assert!(!writer.join().unwrap(), "concurrent save must not fail");
        }
        assert!(
            !reader.join().unwrap(),
            "concurrent read must observe a complete published snapshot"
        );

        let final_checkpoint = AdaptiveCheckpoint::load(&path).unwrap();
        assert!(
            checkpoints.contains(&final_checkpoint),
            "final destination must contain one complete writer snapshot"
        );

        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let file_name = path.file_name().unwrap().to_string_lossy();
        let temporary_prefix = format!(".{file_name}.tmp-");
        let leftover_temporary =
            fs::read_dir(parent)
                .unwrap()
                .filter_map(Result::ok)
                .any(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with(&temporary_prefix)
                });
        assert!(
            !leftover_temporary,
            "successful concurrent saves must not leave temporary files"
        );

        fs::remove_file(path).unwrap();
    }

    #[test]
    fn injected_save_failures_never_expose_a_partial_checkpoint() {
        let source_homeostasis = homeostasis();
        let source_world = world();

        let mut previous_allostasis = allostasis();
        previous_allostasis.regions[0].adaptation_reserve = 0.17;
        let previous =
            AdaptiveCheckpoint::capture(&previous_allostasis, &source_homeostasis, &source_world)
                .unwrap();

        let mut replacement_allostasis = allostasis();
        replacement_allostasis.regions[0].adaptation_reserve = 0.91;
        let replacement = AdaptiveCheckpoint::capture(
            &replacement_allostasis,
            &source_homeostasis,
            &source_world,
        )
        .unwrap();

        let stages = [
            CheckpointSaveStage::PartialWrite,
            CheckpointSaveStage::CompleteWrite,
            CheckpointSaveStage::FileSync,
            CheckpointSaveStage::Rename,
        ];

        for failed_stage in stages {
            let path = temporary_path("fault-injection");
            previous.save_atomic(&path).unwrap();

            let result = replacement.save_atomic_with_hook(&path, |stage| {
                if stage == failed_stage {
                    Err(CheckpointError::Io("injected checkpoint save failure"))
                } else {
                    Ok(())
                }
            });

            assert!(
                matches!(&result, Err(CheckpointError::Io(_))),
                "expected injected failure at {failed_stage:?}, got {result:?}"
            );

            let expected = if failed_stage == CheckpointSaveStage::Rename {
                &replacement
            } else {
                &previous
            };
            assert_eq!(
                AdaptiveCheckpoint::load(&path).unwrap(),
                *expected,
                "unexpected destination contents after {failed_stage:?}"
            );

            let parent = path.parent().unwrap_or_else(|| Path::new("."));
            let file_name = path.file_name().unwrap().to_string_lossy();
            let temporary_prefix = format!(".{file_name}.tmp-");
            let leftover_temporary =
                fs::read_dir(parent)
                    .unwrap()
                    .filter_map(Result::ok)
                    .any(|entry| {
                        entry
                            .file_name()
                            .to_string_lossy()
                            .starts_with(&temporary_prefix)
                    });
            assert!(
                !leftover_temporary,
                "temporary checkpoint leaked after {failed_stage:?}"
            );

            fs::remove_file(path).unwrap();
        }
    }

    #[test]
    fn injected_directory_sync_failure_reports_committed_replacement() {
        let path = temporary_path("directory-sync-failure");
        let source_homeostasis = homeostasis();
        let source_world = world();
        let previous =
            AdaptiveCheckpoint::capture(&allostasis(), &source_homeostasis, &source_world)
                .unwrap();
        previous.save_atomic(&path).unwrap();

        let mut replacement_allostasis = allostasis();
        replacement_allostasis.regions[0].adaptation_reserve = 0.456;
        let replacement = AdaptiveCheckpoint::capture(
            &replacement_allostasis,
            &source_homeostasis,
            &source_world,
        )
        .unwrap();

        let result = replacement.save_atomic_with_hooks(
            &path,
            |_| Ok(()),
            |_| Err(CheckpointError::Io("injected directory sync failure")),
        );

        assert_eq!(
            result,
            Err(CheckpointError::CommittedButDurabilityUnconfirmed)
        );
        assert_ne!(AdaptiveCheckpoint::load(&path).unwrap(), previous);
        assert_eq!(AdaptiveCheckpoint::load(&path).unwrap(), replacement);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn checkpoint_save_process_termination_probe() {
        let Ok(stage_name) = std::env::var("BA_CHECKPOINT_TERMINATION_STAGE") else {
            return;
        };
        let path = std::path::PathBuf::from(
            std::env::var_os("BA_CHECKPOINT_TERMINATION_PATH")
                .expect("child probe path must be supplied"),
        );
        let failed_stage = match stage_name.as_str() {
            "partial-write" => CheckpointSaveStage::PartialWrite,
            "complete-write" => CheckpointSaveStage::CompleteWrite,
            "file-sync" => CheckpointSaveStage::FileSync,
            "rename" => CheckpointSaveStage::Rename,
            other => panic!("unknown child termination stage: {other}"),
        };

        let source_homeostasis = homeostasis();
        let source_world = world();

        let mut previous_allostasis = allostasis();
        previous_allostasis.regions[0].adaptation_reserve = 0.17;
        let previous =
            AdaptiveCheckpoint::capture(&previous_allostasis, &source_homeostasis, &source_world)
                .unwrap();
        previous.save_atomic(&path).unwrap();

        let mut replacement_allostasis = allostasis();
        replacement_allostasis.regions[0].adaptation_reserve = 0.91;
        let replacement = AdaptiveCheckpoint::capture(
            &replacement_allostasis,
            &source_homeostasis,
            &source_world,
        )
        .unwrap();

        let _ = replacement.save_atomic_with_hook(&path, |stage| {
            if stage == failed_stage {
                // exit() terminates this process without unwinding or running
                // the save path's temporary-file cleanup.
                std::process::exit(86);
            }
            Ok(())
        });
        panic!("child process did not terminate at the requested save boundary");
    }

    #[test]
    fn abrupt_process_termination_preserves_a_complete_destination_checkpoint() {
        let current_exe = std::env::current_exe().unwrap();
        let source_homeostasis = homeostasis();
        let source_world = world();

        let mut previous_allostasis = allostasis();
        previous_allostasis.regions[0].adaptation_reserve = 0.17;
        let previous =
            AdaptiveCheckpoint::capture(&previous_allostasis, &source_homeostasis, &source_world)
                .unwrap();

        let mut replacement_allostasis = allostasis();
        replacement_allostasis.regions[0].adaptation_reserve = 0.91;
        let replacement = AdaptiveCheckpoint::capture(
            &replacement_allostasis,
            &source_homeostasis,
            &source_world,
        )
        .unwrap();

        let stages = [
            ("partial-write", CheckpointSaveStage::PartialWrite),
            ("complete-write", CheckpointSaveStage::CompleteWrite),
            ("file-sync", CheckpointSaveStage::FileSync),
            ("rename", CheckpointSaveStage::Rename),
        ];

        for (stage_name, failed_stage) in stages {
            let path = temporary_path("process-termination");
            let status = Command::new(&current_exe)
                .arg("--exact")
                .arg("adaptive_checkpoint::tests::checkpoint_save_process_termination_probe")
                .arg("--nocapture")
                .env("BA_CHECKPOINT_TERMINATION_STAGE", stage_name)
                .env("BA_CHECKPOINT_TERMINATION_PATH", &path)
                .status()
                .unwrap();

            assert_eq!(
                status.code(),
                Some(86),
                "child did not terminate at {stage_name}: {status:?}"
            );

            let expected_destination = if failed_stage == CheckpointSaveStage::Rename {
                &replacement
            } else {
                &previous
            };
            assert_eq!(
                AdaptiveCheckpoint::load(&path).unwrap(),
                *expected_destination,
                "destination was not a complete expected checkpoint after {stage_name}"
            );

            let parent = path.parent().unwrap_or_else(|| Path::new("."));
            let file_name = path.file_name().unwrap().to_string_lossy();
            let temporary_prefix = format!(".{file_name}.tmp-");
            let temporary_paths: Vec<_> = fs::read_dir(parent)
                .unwrap()
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|entry_path| {
                    entry_path
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with(&temporary_prefix))
                })
                .collect();

            if failed_stage == CheckpointSaveStage::Rename {
                assert!(
                    temporary_paths.is_empty(),
                    "rename boundary should have moved the temporary file"
                );
            } else {
                assert_eq!(
                    temporary_paths.len(),
                    1,
                    "expected one orphaned temporary file after {stage_name}"
                );
                let temporary_bytes = fs::read(&temporary_paths[0]).unwrap();
                match failed_stage {
                    CheckpointSaveStage::PartialWrite => assert!(
                        AdaptiveCheckpoint::from_bytes(&temporary_bytes).is_err(),
                        "partial temporary contents must not decode as a checkpoint"
                    ),
                    CheckpointSaveStage::CompleteWrite | CheckpointSaveStage::FileSync => {
                        assert_eq!(
                            AdaptiveCheckpoint::from_bytes(&temporary_bytes).unwrap(),
                            replacement
                        );
                    }
                    CheckpointSaveStage::Rename => unreachable!(),
                }
            }

            for temporary_path in temporary_paths {
                fs::remove_file(temporary_path).unwrap();
            }
            fs::remove_file(path).unwrap();
        }
    }

    #[test]
    fn capture_rejects_invalid_homeostasis_before_encoding() {
        let mut invalid_homeostasis = homeostasis();
        invalid_homeostasis.regions[0].energy_reserve = f64::NAN;
        assert_eq!(
            AdaptiveCheckpoint::capture(&allostasis(), &invalid_homeostasis, &world()),
            Err(CheckpointError::InvalidHomeostasis)
        );
    }

    #[test]
    fn invalid_capture_and_corrupt_checkpoint_are_rejected() {
        let mut invalid = allostasis();
        invalid.regions[0].adaptation_reserve = f64::NAN;
        assert_eq!(
            AdaptiveCheckpoint::capture(&invalid, &homeostasis(), &world()),
            Err(CheckpointError::InvalidAllostasis)
        );

        let checkpoint =
            AdaptiveCheckpoint::capture(&allostasis(), &homeostasis(), &world()).unwrap();
        let mut bytes = checkpoint.to_bytes().unwrap();
        bytes[HEADER_LEN + 4] ^= 0x01;
        assert_eq!(
            AdaptiveCheckpoint::from_bytes(&bytes),
            Err(CheckpointError::ChecksumMismatch)
        );
    }
}
