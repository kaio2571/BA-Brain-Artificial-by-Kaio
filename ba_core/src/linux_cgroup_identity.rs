// Copyright (C) 2026 K410Sh4
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only Linux identity discovery for the current process's cgroup v2.
//!
//! The collector correlates procfs membership, cgroup2 mount metadata,
//! fdinfo, and metadata from an opened directory descriptor. It never writes
//! procfs/sysfs/cgroupfs, changes process state, or invokes external commands.
//!
//! The result identifies the object opened during collection. It does not prove
//! delegation, authorize control, or guarantee identity after the descriptor closes.

use crate::adaptive_remediation::CgroupTargetIdentity;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

const PROVIDER_ID: &str = "linux-cgroup2-identity-readonly-v1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinuxCgroupIdentityError {
    Io {
        source: &'static str,
        kind: io::ErrorKind,
    },
    InvalidBootId,
    InvalidTimeNamespace,
    MissingUnifiedMembership,
    DuplicateUnifiedMembership,
    InvalidMembershipPath,
    InvalidMountInfo,
    NoMatchingCgroup2Mount,
    AmbiguousCgroup2Mount,
    InvalidMountPath,
    MembershipOutsideMountRoot,
    MountPointCanonicalization,
    TargetCanonicalization,
    TargetOutsideMountPoint,
    NonCanonicalMountPath,
    TargetIsNotDirectory,
    DescriptorPathMismatch,
    DescriptorDeleted,
    InvalidDescriptorMountId,
    DescriptorMountMismatch,
    DeviceMismatch,
    InvalidDeviceNumber,
    InvalidControlFileName,
    ControlFileTooLarge,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cgroup2MountInfo {
    pub mount_id: u64,
    pub device_major: u32,
    pub device_minor: u32,
    pub root: PathBuf,
    pub mount_point: PathBuf,
}

#[derive(Debug)]
pub struct LinuxCgroupIdentitySnapshot {
    /// Existing decision-engine identity shape. Delegation is deliberately false:
    /// procfs identity discovery cannot prove delegated ownership or scope.
    pub target: CgroupTargetIdentity,
    pub membership_path: PathBuf,
    pub mount_root: PathBuf,
    pub mount_point: PathBuf,
    pub opened_directory_mount_id: u64,
    pub opened_directory_device_major: u32,
    pub opened_directory_device_minor: u32,
    pub opened_directory_inode: u64,
    /// Canonical path is diagnostic only, not a durable identity.
    pub canonical_directory: PathBuf,
    pub provider_id: &'static str,
    // Keep the exact read-only directory descriptor alive while this snapshot is used.
    _directory: File,
}

impl LinuxCgroupIdentitySnapshot {
    /// Read one explicitly allowlisted cgroup-v2 memory file through the held
    /// directory descriptor. The filename cannot contain a path or be caller
    /// selected outside the fixed read-only telemetry set.
    pub fn read_control_file(&self, file_name: &str) -> Result<String, LinuxCgroupIdentityError> {
        const MAX_CONTROL_FILE_BYTES: usize = 64 * 1024;
        if !matches!(
            file_name,
            "memory.current"
                | "memory.high"
                | "memory.max"
                | "memory.swap.current"
                | "memory.swap.max"
                | "memory.events"
                | "memory.events.local"
                | "memory.stat"
                | "memory.pressure"
        ) {
            return Err(LinuxCgroupIdentityError::InvalidControlFileName);
        }

        let fd = self._directory.as_raw_fd();
        let descriptor_relative_path = format!("/proc/self/fd/{fd}/{file_name}");
        let file = File::open(descriptor_relative_path)
            .map_err(|error| io_error("cgroup_control_file", error))?;
        let mut reader = file.take((MAX_CONTROL_FILE_BYTES + 1) as u64);
        let mut bytes = Vec::new();
        reader
            .read_to_end(&mut bytes)
            .map_err(|error| io_error("cgroup_control_file", error))?;
        if bytes.len() > MAX_CONTROL_FILE_BYTES {
            return Err(LinuxCgroupIdentityError::ControlFileTooLarge);
        }
        String::from_utf8(bytes).map_err(|error| {
            io_error(
                "cgroup_control_file_utf8",
                io::Error::new(io::ErrorKind::InvalidData, error),
            )
        })
    }
}

/// Read-only Linux collector. with_root is intended for isolated fixtures
/// and alternate filesystem roots; the default reads the running host.
pub struct LinuxCgroupIdentityCollector {
    root: PathBuf,
}

impl Default for LinuxCgroupIdentityCollector {
    fn default() -> Self {
        Self::with_root("/")
    }
}

impl LinuxCgroupIdentityCollector {
    pub fn with_root(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Discover the current process's unified cgroup v2 identity.
    ///
    /// The collector opens the resolved directory read-only, then cross-checks
    /// inode/device metadata and mount ID against procfs. The returned
    /// target.delegated_non_root is always false.
    pub fn collect_current_process(
        &self,
    ) -> Result<LinuxCgroupIdentitySnapshot, LinuxCgroupIdentityError> {
        let proc_root = self.root.join("proc");
        let mountinfo = read_text(&proc_root.join("self/mountinfo"), "proc_self_mountinfo")?;
        let membership = read_text(&proc_root.join("self/cgroup"), "proc_self_cgroup")?;
        let boot_id = parse_boot_id(&read_text(
            &proc_root.join("sys/kernel/random/boot_id"),
            "proc_boot_id",
        )?)?;
        let time_namespace = read_time_namespace(&proc_root.join("self/ns/time"))?;

        let membership_path = parse_unified_membership(&membership)?;
        let mounts = parse_cgroup2_mounts(&mountinfo)?;
        let mount = select_matching_mount(&mounts, &membership_path)?;
        let mapped_path = map_membership_to_mount(&membership_path, mount)?;

        let canonical_mount_point = fs::canonicalize(&mount.mount_point)
            .map_err(|_| LinuxCgroupIdentityError::MountPointCanonicalization)?;
        let canonical_directory = fs::canonicalize(&mapped_path)
            .map_err(|_| LinuxCgroupIdentityError::TargetCanonicalization)?;
        if !canonical_directory.starts_with(&canonical_mount_point) {
            return Err(LinuxCgroupIdentityError::TargetOutsideMountPoint);
        }
        if canonical_mount_point != mount.mount_point || canonical_directory != mapped_path {
            return Err(LinuxCgroupIdentityError::NonCanonicalMountPath);
        }

        // File::open opens a directory read-only on Linux. No control file is opened.
        let directory = File::open(&canonical_directory)
            .map_err(|error| io_error("open_cgroup_directory", error))?;
        let metadata = directory
            .metadata()
            .map_err(|error| io_error("fstat_cgroup_directory", error))?;
        if !metadata.is_dir() {
            return Err(LinuxCgroupIdentityError::TargetIsNotDirectory);
        }

        let fd = directory.as_raw_fd();
        let descriptor_path = fs::read_link(proc_root.join(format!("self/fd/{fd}")))
            .map_err(|error| io_error("proc_self_fd_link", error))?;
        if descriptor_path.to_string_lossy().ends_with(" (deleted)") {
            return Err(LinuxCgroupIdentityError::DescriptorDeleted);
        }
        if descriptor_path != canonical_directory {
            return Err(LinuxCgroupIdentityError::DescriptorPathMismatch);
        }

        let fdinfo = read_text(
            &proc_root.join(format!("self/fdinfo/{fd}")),
            "proc_self_fdinfo",
        )?;
        let opened_directory_mount_id = parse_fdinfo_mount_id(&fdinfo)?;
        if opened_directory_mount_id != mount.mount_id {
            return Err(LinuxCgroupIdentityError::DescriptorMountMismatch);
        }

        let (actual_major, actual_minor) = linux_device_major_minor(metadata.dev());
        if actual_major != mount.device_major || actual_minor != mount.device_minor {
            return Err(LinuxCgroupIdentityError::DeviceMismatch);
        }

        let inode = metadata.ino();
        if inode == 0 {
            return Err(LinuxCgroupIdentityError::TargetIsNotDirectory);
        }

        let telemetry_device_id = format!(
            "cgroup2:{}:{}:{}:{}:{}",
            boot_id, opened_directory_mount_id, actual_major, actual_minor, inode
        );
        let target = CgroupTargetIdentity {
            boot_id,
            time_namespace_id: time_namespace,
            cgroup_mount_id: opened_directory_mount_id,
            cgroup_device_major: actual_major,
            cgroup_device_minor: actual_minor,
            cgroup_inode: inode,
            diagnostic_path: canonical_directory.to_string_lossy().into_owned(),
            telemetry_device_id,
            // Delegation is an operator/runtime scope declaration, not inferred
            // from procfs mount or membership metadata.
            delegated_non_root: false,
        };

        Ok(LinuxCgroupIdentitySnapshot {
            target,
            membership_path,
            mount_root: mount.root.clone(),
            mount_point: mount.mount_point.clone(),
            opened_directory_mount_id,
            opened_directory_device_major: actual_major,
            opened_directory_device_minor: actual_minor,
            opened_directory_inode: inode,
            canonical_directory,
            provider_id: PROVIDER_ID,
            _directory: directory,
        })
    }
}

fn read_text(path: &Path, source: &'static str) -> Result<String, LinuxCgroupIdentityError> {
    fs::read_to_string(path).map_err(|error| io_error(source, error))
}

fn io_error(source: &'static str, error: io::Error) -> LinuxCgroupIdentityError {
    LinuxCgroupIdentityError::Io {
        source,
        kind: error.kind(),
    }
}

fn parse_boot_id(input: &str) -> Result<String, LinuxCgroupIdentityError> {
    let value = input.trim();
    let groups: Vec<&str> = value.split('-').collect();
    if groups.len() != 5
        || [8, 4, 4, 4, 12]
            .iter()
            .zip(groups.iter())
            .any(|(expected, group)| {
                group.len() != *expected || !group.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
    {
        return Err(LinuxCgroupIdentityError::InvalidBootId);
    }
    Ok(value.to_ascii_lowercase())
}

fn read_time_namespace(path: &Path) -> Result<String, LinuxCgroupIdentityError> {
    let link = fs::read_link(path).map_err(|error| io_error("proc_self_time_namespace", error))?;
    parse_time_namespace_link(&link.to_string_lossy())
}

fn parse_time_namespace_link(value: &str) -> Result<String, LinuxCgroupIdentityError> {
    let identifier = value
        .strip_prefix("time:[")
        .and_then(|value| value.strip_suffix(']'))
        .filter(|value| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()))
        .ok_or(LinuxCgroupIdentityError::InvalidTimeNamespace)?;
    Ok(format!("time:[{identifier}]"))
}

fn parse_unified_membership(input: &str) -> Result<PathBuf, LinuxCgroupIdentityError> {
    let mut unified = None;
    for line in input.lines() {
        let mut fields = line.splitn(3, ':');
        let hierarchy = fields.next();
        let controllers = fields.next();
        let path = fields.next();
        if hierarchy == Some("0") && controllers == Some("") {
            if unified.is_some() {
                return Err(LinuxCgroupIdentityError::DuplicateUnifiedMembership);
            }
            let path = path.ok_or(LinuxCgroupIdentityError::InvalidMembershipPath)?;
            let parsed = PathBuf::from(path);
            if !is_safe_absolute_path(&parsed) {
                return Err(LinuxCgroupIdentityError::InvalidMembershipPath);
            }
            unified = Some(parsed);
        }
    }
    unified.ok_or(LinuxCgroupIdentityError::MissingUnifiedMembership)
}

fn parse_cgroup2_mounts(input: &str) -> Result<Vec<Cgroup2MountInfo>, LinuxCgroupIdentityError> {
    let mut mounts = Vec::new();
    for line in input.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let separator = fields
            .iter()
            .position(|field| *field == "-")
            .ok_or(LinuxCgroupIdentityError::InvalidMountInfo)?;
        if fields.len() <= separator + 3 || fields.len() < 6 {
            return Err(LinuxCgroupIdentityError::InvalidMountInfo);
        }
        if fields[separator + 1] != "cgroup2" {
            continue;
        }
        let mount_id = fields[0]
            .parse::<u64>()
            .map_err(|_| LinuxCgroupIdentityError::InvalidMountInfo)?;
        let (device_major, device_minor) = parse_device_number(fields[2])?;
        let root = decode_mount_field(fields[3])?;
        let mount_point = decode_mount_field(fields[4])?;
        if mount_id == 0 || !is_safe_absolute_path(&root) || !is_safe_absolute_path(&mount_point) {
            return Err(LinuxCgroupIdentityError::InvalidMountPath);
        }
        mounts.push(Cgroup2MountInfo {
            mount_id,
            device_major,
            device_minor,
            root,
            mount_point,
        });
    }
    if mounts.is_empty() {
        return Err(LinuxCgroupIdentityError::NoMatchingCgroup2Mount);
    }
    Ok(mounts)
}

fn parse_device_number(value: &str) -> Result<(u32, u32), LinuxCgroupIdentityError> {
    let (major, minor) = value
        .split_once(':')
        .ok_or(LinuxCgroupIdentityError::InvalidDeviceNumber)?;
    let major = major
        .parse::<u32>()
        .map_err(|_| LinuxCgroupIdentityError::InvalidDeviceNumber)?;
    let minor = minor
        .parse::<u32>()
        .map_err(|_| LinuxCgroupIdentityError::InvalidDeviceNumber)?;
    Ok((major, minor))
}

fn decode_mount_field(value: &str) -> Result<PathBuf, LinuxCgroupIdentityError> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\\' {
            if index + 3 >= bytes.len()
                || !bytes[index + 1..index + 4]
                    .iter()
                    .all(|byte| (b'0'..=b'7').contains(byte))
            {
                return Err(LinuxCgroupIdentityError::InvalidMountPath);
            }
            let octal = u16::from(bytes[index + 1] - b'0') * 64
                + u16::from(bytes[index + 2] - b'0') * 8
                + u16::from(bytes[index + 3] - b'0');
            if octal > u16::from(u8::MAX) {
                return Err(LinuxCgroupIdentityError::InvalidMountPath);
            }
            decoded.push(octal as u8);
            index += 4;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    let decoded =
        String::from_utf8(decoded).map_err(|_| LinuxCgroupIdentityError::InvalidMountPath)?;
    let path = PathBuf::from(decoded);
    if !is_safe_absolute_path(&path) {
        return Err(LinuxCgroupIdentityError::InvalidMountPath);
    }
    Ok(path)
}

fn is_safe_absolute_path(path: &Path) -> bool {
    path.is_absolute()
        && path
            .components()
            .all(|component| matches!(component, Component::RootDir | Component::Normal(_)))
}

fn select_matching_mount<'a>(
    mounts: &'a [Cgroup2MountInfo],
    membership: &Path,
) -> Result<&'a Cgroup2MountInfo, LinuxCgroupIdentityError> {
    let mut matching: Vec<&Cgroup2MountInfo> = mounts
        .iter()
        .filter(|mount| membership.starts_with(&mount.root))
        .collect();
    if matching.is_empty() {
        return Err(LinuxCgroupIdentityError::MembershipOutsideMountRoot);
    }
    matching.sort_by_key(|mount| std::cmp::Reverse(mount.root.as_os_str().len()));
    if matching.len() > 1
        && matching[0].root.as_os_str().len() == matching[1].root.as_os_str().len()
    {
        return Err(LinuxCgroupIdentityError::AmbiguousCgroup2Mount);
    }
    Ok(matching[0])
}

fn map_membership_to_mount(
    membership: &Path,
    mount: &Cgroup2MountInfo,
) -> Result<PathBuf, LinuxCgroupIdentityError> {
    if !is_safe_absolute_path(membership) || !is_safe_absolute_path(&mount.root) {
        return Err(LinuxCgroupIdentityError::InvalidMountPath);
    }
    let relative = membership
        .strip_prefix(&mount.root)
        .map_err(|_| LinuxCgroupIdentityError::MembershipOutsideMountRoot)?;
    let mapped = mount.mount_point.join(relative);
    if !is_safe_absolute_path(&mapped) {
        return Err(LinuxCgroupIdentityError::InvalidMountPath);
    }
    Ok(mapped)
}

fn parse_fdinfo_mount_id(input: &str) -> Result<u64, LinuxCgroupIdentityError> {
    let mut result = None;
    for line in input.lines() {
        if let Some(value) = line.strip_prefix("mnt_id:") {
            if result.is_some() {
                return Err(LinuxCgroupIdentityError::InvalidDescriptorMountId);
            }
            let parsed = value
                .trim()
                .parse::<u64>()
                .map_err(|_| LinuxCgroupIdentityError::InvalidDescriptorMountId)?;
            if parsed == 0 {
                return Err(LinuxCgroupIdentityError::InvalidDescriptorMountId);
            }
            result = Some(parsed);
        }
    }
    result.ok_or(LinuxCgroupIdentityError::InvalidDescriptorMountId)
}

fn linux_device_major_minor(device: u64) -> (u32, u32) {
    let major = ((device >> 8) & 0x0fff) | ((device >> 32) & 0xffff_f000);
    let minor = (device & 0x00ff) | ((device >> 12) & 0xffff_ff00);
    (major as u32, minor as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_boot_id_and_normalizes_hex_case() {
        assert_eq!(
            parse_boot_id("AABBCCDD-1122-3344-5566-778899AABBCC\n").unwrap(),
            "aabbccdd-1122-3344-5566-778899aabbcc"
        );
        assert_eq!(
            parse_boot_id("not-a-boot-id"),
            Err(LinuxCgroupIdentityError::InvalidBootId)
        );
    }

    #[test]
    fn parses_time_namespace_link_without_guessing_namespace_kind() {
        assert_eq!(
            parse_time_namespace_link("time:[4026531834]").unwrap(),
            "time:[4026531834]"
        );
        assert_eq!(
            parse_time_namespace_link("mnt:[4026531834]"),
            Err(LinuxCgroupIdentityError::InvalidTimeNamespace)
        );
    }

    #[test]
    fn parses_only_one_unified_cgroup_membership() {
        let input = "12:cpu,cpuacct:/legacy\n0::/user.slice/user-1000.slice/session-2.scope\n";
        assert_eq!(
            parse_unified_membership(input).unwrap(),
            PathBuf::from("/user.slice/user-1000.slice/session-2.scope")
        );
        assert_eq!(
            parse_unified_membership("12:cpu:/legacy\n"),
            Err(LinuxCgroupIdentityError::MissingUnifiedMembership)
        );
        assert_eq!(
            parse_unified_membership("0::/a\n0::/b\n"),
            Err(LinuxCgroupIdentityError::DuplicateUnifiedMembership)
        );
        assert_eq!(
            parse_unified_membership("0::/../outside\n"),
            Err(LinuxCgroupIdentityError::InvalidMembershipPath)
        );
    }

    #[test]
    fn parses_cgroup2_mount_and_decodes_procfs_escapes() {
        let input = "29 22 0:27 /delegated /sys/fs/cgroup/my\\040scope rw,nosuid,nodev,noexec,relatime - cgroup2 cgroup rw\n";
        let mounts = parse_cgroup2_mounts(input).unwrap();
        assert_eq!(mounts.len(), 1);
        assert_eq!(mounts[0].mount_id, 29);
        assert_eq!(mounts[0].device_major, 0);
        assert_eq!(mounts[0].device_minor, 27);
        assert_eq!(mounts[0].root, PathBuf::from("/delegated"));
        assert_eq!(
            mounts[0].mount_point,
            PathBuf::from("/sys/fs/cgroup/my scope")
        );
    }

    #[test]
    fn chooses_the_most_specific_mount_root_and_rejects_ties() {
        let general = Cgroup2MountInfo {
            mount_id: 10,
            device_major: 0,
            device_minor: 27,
            root: PathBuf::from("/"),
            mount_point: PathBuf::from("/sys/fs/cgroup"),
        };
        let specific = Cgroup2MountInfo {
            mount_id: 11,
            device_major: 0,
            device_minor: 27,
            root: PathBuf::from("/delegated"),
            mount_point: PathBuf::from("/sys/fs/cgroup/delegated"),
        };
        assert_eq!(
            select_matching_mount(
                &[general.clone(), specific.clone()],
                Path::new("/delegated/a")
            )
            .unwrap()
            .mount_id,
            11
        );
        let duplicate_root = Cgroup2MountInfo {
            mount_id: 12,
            ..specific
        };
        assert_eq!(
            select_matching_mount(
                &[
                    duplicate_root,
                    general,
                    Cgroup2MountInfo {
                        mount_id: 13,
                        device_major: 0,
                        device_minor: 27,
                        root: PathBuf::from("/delegated"),
                        mount_point: PathBuf::from("/alternate/delegated"),
                    }
                ],
                Path::new("/delegated/a")
            ),
            Err(LinuxCgroupIdentityError::AmbiguousCgroup2Mount)
        );
    }

    #[test]
    fn maps_membership_relative_to_the_cgroup2_mount_root() {
        let mount = Cgroup2MountInfo {
            mount_id: 29,
            device_major: 0,
            device_minor: 27,
            root: PathBuf::from("/delegated"),
            mount_point: PathBuf::from("/sys/fs/cgroup"),
        };
        assert_eq!(
            map_membership_to_mount(Path::new("/delegated/app"), &mount).unwrap(),
            PathBuf::from("/sys/fs/cgroup/app")
        );
        assert_eq!(
            map_membership_to_mount(Path::new("/other/app"), &mount),
            Err(LinuxCgroupIdentityError::MembershipOutsideMountRoot)
        );
    }

    #[test]
    fn rejects_invalid_fdinfo_mount_id_and_duplicate_fields() {
        assert_eq!(
            parse_fdinfo_mount_id("pos: 0\nflags: 0100000\n"),
            Err(LinuxCgroupIdentityError::InvalidDescriptorMountId)
        );
        assert_eq!(
            parse_fdinfo_mount_id("mnt_id: nope\n"),
            Err(LinuxCgroupIdentityError::InvalidDescriptorMountId)
        );
        assert_eq!(
            parse_fdinfo_mount_id("mnt_id: 29\nmnt_id: 30\n"),
            Err(LinuxCgroupIdentityError::InvalidDescriptorMountId)
        );
        assert_eq!(parse_fdinfo_mount_id("mnt_id:\t29\n").unwrap(), 29);
    }

    #[test]
    fn decodes_linux_device_numbers() {
        assert_eq!(linux_device_major_minor(27), (0, 27));
        assert_eq!(linux_device_major_minor((8 << 8) | 1), (8, 1));
        assert_eq!(parse_device_number("8:1").unwrap(), (8, 1));
        assert_eq!(
            parse_device_number("8"),
            Err(LinuxCgroupIdentityError::InvalidDeviceNumber)
        );
    }

    #[test]
    fn control_file_reads_are_descriptor_relative_bounded_and_allowlisted() {
        let id = std::process::id();
        let root = std::env::temp_dir().join(format!("ba-cgroup-fd-{id}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("memory.current"), "4096\n").unwrap();
        fs::write(root.join("memory.stat"), vec![b'x'; 65 * 1024]).unwrap();

        let directory = File::open(&root).unwrap();
        let snapshot = LinuxCgroupIdentitySnapshot {
            target: CgroupTargetIdentity {
                boot_id: "00000000-0000-0000-0000-000000000000".to_owned(),
                time_namespace_id: "time:[1]".to_owned(),
                cgroup_mount_id: 1,
                cgroup_device_major: 0,
                cgroup_device_minor: 1,
                cgroup_inode: 1,
                diagnostic_path: root.to_string_lossy().into_owned(),
                telemetry_device_id: "fixture".to_owned(),
                delegated_non_root: false,
            },
            membership_path: PathBuf::from("/fixture"),
            mount_root: PathBuf::from("/"),
            mount_point: root.clone(),
            opened_directory_mount_id: 1,
            opened_directory_device_major: 0,
            opened_directory_device_minor: 1,
            opened_directory_inode: 1,
            canonical_directory: root.clone(),
            provider_id: PROVIDER_ID,
            _directory: directory,
        };

        assert_eq!(
            snapshot.read_control_file("memory.current").unwrap(),
            "4096\n"
        );
        assert_eq!(
            snapshot.read_control_file("../memory.current"),
            Err(LinuxCgroupIdentityError::InvalidControlFileName)
        );
        assert_eq!(
            snapshot.read_control_file("memory.stat"),
            Err(LinuxCgroupIdentityError::ControlFileTooLarge)
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn collector_fails_closed_when_procfs_is_not_available() {
        let collector = LinuxCgroupIdentityCollector::with_root("/definitely-not-a-ba-root");
        assert!(matches!(
            collector.collect_current_process(),
            Err(LinuxCgroupIdentityError::Io {
                source: "proc_self_mountinfo",
                kind: io::ErrorKind::NotFound,
            })
        ));
    }

    #[test]
    fn procfs_escape_decoder_rejects_malformed_sequences() {
        assert_eq!(
            decode_mount_field("/sys/fs/cgroup/with\\040space").unwrap(),
            PathBuf::from("/sys/fs/cgroup/with space")
        );
        assert_eq!(
            decode_mount_field("/sys/fs/cgroup/with\\09x"),
            Err(LinuxCgroupIdentityError::InvalidMountPath)
        );
        assert_eq!(
            decode_mount_field("/sys/fs/cgroup/../escape"),
            Err(LinuxCgroupIdentityError::InvalidMountPath)
        );
        assert_eq!(
            decode_mount_field("/sys/fs/cgroup/\\377"),
            Err(LinuxCgroupIdentityError::InvalidMountPath)
        );
    }
}
