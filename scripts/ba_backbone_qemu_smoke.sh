#!/usr/bin/env bash
# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail

if [[ $# -ne 1 ]]; then
  echo "usage: $0 <ba_setup.efi>" >&2
  exit 2
fi

ARTIFACT="$(realpath "$1")"
if [[ ! -s "$ARTIFACT" ]]; then
  echo "UEFI artifact is missing or empty: $ARTIFACT" >&2
  exit 2
fi

find_ovmf() {
  local candidate
  for candidate in "$@"; do
    if [[ -s "$candidate" ]]; then
      printf '%s\n' "$candidate"
      return 0
    fi
  done
  return 1
}

OVMF_CODE="$(find_ovmf \
  /usr/share/OVMF/OVMF_CODE_4M.fd \
  /usr/share/OVMF/OVMF_CODE.fd \
  /usr/share/edk2/ovmf/OVMF_CODE.fd)" || {
    echo "OVMF_CODE firmware image not found" >&2
    exit 1
  }

OVMF_VARS_TEMPLATE="$(find_ovmf \
  /usr/share/OVMF/OVMF_VARS_4M.fd \
  /usr/share/OVMF/OVMF_VARS.fd \
  /usr/share/edk2/ovmf/OVMF_VARS.fd)" || {
    echo "OVMF_VARS template not found" >&2
    exit 1
  }

WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT
ESP="$WORK_DIR/esp"
mkdir -p "$ESP/EFI/BOOT"
cp "$ARTIFACT" "$ESP/EFI/BOOT/BOOTX64.EFI"
cp "$OVMF_VARS_TEMPLATE" "$WORK_DIR/OVMF_VARS.fd"
DEBUG_LOG="$WORK_DIR/ovmf-debug.log"
GPT_DISK="$WORK_DIR/ba-gpt-probe.img"
GPT_CLONE_DISK="$WORK_DIR/ba-gpt-clone.img"
GPT_PARTITION_CLONE_DISK="$WORK_DIR/ba-partition-guid-clone.img"

# Create three disposable GPT disks:
# A and B are exact identity clones (same Disk GUID and Partition GUID).
# C has a different Disk GUID but reuses the same Partition GUID.
# This is a temporary CI fixture; no physical disk is ever attached.
truncate -s 64M "$GPT_DISK"
truncate -s 64M "$GPT_CLONE_DISK"
truncate -s 64M "$GPT_PARTITION_CLONE_DISK"
python3 - "$GPT_DISK" "$GPT_CLONE_DISK" "$GPT_PARTITION_CLONE_DISK" <<'PY'
import struct
import sys
import uuid
import zlib

sector_size = 512
sectors = (64 * 1024 * 1024) // sector_size
last_lba = sectors - 1
entry_count = 128
entry_size = 128
array_bytes = entry_count * entry_size
array_blocks = array_bytes // sector_size

partition_guid = uuid.UUID("abcdef01-2345-6789-abcd-ef0123456789").bytes_le
esp_type_guid = uuid.UUID("c12a7328-f81f-11d2-ba4b-00a0c93ec93b").bytes_le
disk_guids = [
    "10203040-5060-7080-90a0-b0c0d0e0f000",
    "10203040-5060-7080-90a0-b0c0d0e0f000",
    "50607080-90a0-b0c0-d0e0-f00010203040",
]

first_usable = 34
last_usable = last_lba - array_blocks - 1
backup_array_lba = last_lba - array_blocks

def make_header(disk_guid, my_lba, alternate_lba, entry_lba, array_crc):
    block = bytearray(sector_size)
    block[0:8] = b"EFI PART"
    struct.pack_into("<IIIIQQQQ", block, 8,
                     0x00010000, 92, 0, 0,
                     my_lba, alternate_lba,
                     first_usable, last_usable)
    block[56:72] = disk_guid
    struct.pack_into("<QIII", block, 72,
                     entry_lba, entry_count, entry_size, array_crc)
    header_crc = zlib.crc32(block[:92]) & 0xffffffff
    struct.pack_into("<I", block, 16, header_crc)
    return block

def create_disk(path, disk_guid_text):
    disk_guid = uuid.UUID(disk_guid_text).bytes_le
    entries = bytearray(array_bytes)
    entry = bytearray(entry_size)
    entry[0:16] = esp_type_guid
    entry[16:32] = partition_guid
    struct.pack_into("<QQQ", entry, 32, 2048, 8191, 0)
    name = "BA GPT CLONE TEST".encode("utf-16le")
    entry[56:56 + len(name)] = name
    entries[:entry_size] = entry
    array_crc = zlib.crc32(entries) & 0xffffffff

    mbr = bytearray(sector_size)
    protective = bytearray(16)
    protective[1:4] = b"\x00\x02\x00"
    protective[4] = 0xEE
    protective[5:8] = b"\xff\xff\xff"
    struct.pack_into("<II", protective, 8, 1, min(last_lba, 0xffffffff))
    mbr[446:462] = protective
    mbr[510:512] = b"\x55\xaa"

    with open(path, "r+b") as disk:
        disk.seek(0)
        disk.write(mbr)
        disk.seek(sector_size)
        disk.write(make_header(disk_guid, 1, last_lba, 2, array_crc))
        disk.seek(2 * sector_size)
        disk.write(entries)
        disk.seek(backup_array_lba * sector_size)
        disk.write(entries)
        disk.seek(last_lba * sector_size)
        disk.write(make_header(disk_guid, last_lba, 1, backup_array_lba, array_crc))

for path, disk_guid in zip(sys.argv[1:], disk_guids, strict=True):
    create_disk(path, disk_guid)
PY

set +e
timeout 20s qemu-system-x86_64 \
  -machine q35,accel=tcg \
  -m 256M \
  -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
  -drive "if=pflash,format=raw,file=$WORK_DIR/OVMF_VARS.fd" \
  -drive "format=raw,file=fat:rw:$ESP" \
  -device ich9-ahci,id=ba_sata \
  -drive "if=none,id=ba_gpt,format=raw,file=$GPT_DISK" \
  -device ide-hd,drive=ba_gpt,bus=ba_sata.0 \
  -drive "if=none,id=ba_gpt_clone,format=raw,file=$GPT_CLONE_DISK" \
  -device ide-hd,drive=ba_gpt_clone,bus=ba_sata.1 \
  -drive "if=none,id=ba_partition_guid_clone,format=raw,file=$GPT_PARTITION_CLONE_DISK" \
  -device ide-hd,drive=ba_partition_guid_clone,bus=ba_sata.2 \
  -boot order=c,menu=off \
  -display none \
  -serial none \
  -monitor none \
  -debugcon "file:$DEBUG_LOG" \
  -global isa-debugcon.iobase=0x402 \
  >/dev/null 2>&1
QEMU_STATUS=$?
set -e

if [[ "$QEMU_STATUS" -ne 0 && "$QEMU_STATUS" -ne 124 ]]; then
  echo "QEMU exited unexpectedly with status $QEMU_STATUS" >&2
  [[ -f "$DEBUG_LOG" ]] && cat "$DEBUG_LOG" >&2
  exit "$QEMU_STATUS"
fi

if ! grep -Fq "BA_BACKBONE_SETUP_QEMU_SMOKE_OK" "$DEBUG_LOG"; then
  echo "BA Setup did not emit the QEMU debugcon success marker" >&2
  [[ -f "$DEBUG_LOG" ]] && cat "$DEBUG_LOG" >&2
  exit 1
fi

if ! grep -Fq "BA_BACKBONE_PCI_ROOT_BRIDGE_OK" "$DEBUG_LOG"; then
  echo "BA Setup did not complete a read-only PCI configuration scan through a UEFI root bridge" >&2
  [[ -f "$DEBUG_LOG" ]] && cat "$DEBUG_LOG" >&2
  exit 1
fi

if ! grep -Fq "BA_BACKBONE_GPT_PARTITION_GUID_OK" "$DEBUG_LOG"; then
  echo "BA Setup did not validate a disposable GPT Disk GUID and partition GUID" >&2
  [[ -f "$DEBUG_LOG" ]] && cat "$DEBUG_LOG" >&2
  exit 1
fi

if ! grep -Fq "BA_BACKBONE_DUPLICATE_DISK_GUID_OK" "$DEBUG_LOG"; then
  echo "BA did not detect the deliberately cloned GPT Disk GUIDs" >&2
  [[ -f "$DEBUG_LOG" ]] && cat "$DEBUG_LOG" >&2
  exit 1
fi

if ! grep -Fq "BA_BACKBONE_DUPLICATE_PARTITION_GUID_OK" "$DEBUG_LOG"; then
  echo "BA did not detect the deliberately duplicated GPT Partition GUID" >&2
  [[ -f "$DEBUG_LOG" ]] && cat "$DEBUG_LOG" >&2
  exit 1
fi

echo "PASS: OVMF booted BA Setup; the read-only probe validated primary/backup GPT; the identity assessor detected duplicate Disk GUIDs and duplicate Partition GUIDs across three disposable disks."
