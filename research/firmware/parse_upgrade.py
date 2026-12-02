#!/usr/bin/env python3
"""
Unpacker and validator for DuckBread / MADLIONS IapFileInfo firmware containers.

Container layout (all multi-byte integers are big-endian):
  0x00..0x02  u16be  normal_vid
  0x02..0x04  u16be  normal_pid
  0x04..0x06  u16be  boot_vid
  0x06..0x08  u16be  boot_pid
  0x08        u8     ver_maj (hex formatted, e.g. 0x01 -> "1")
  0x09        u8     ver_min (2-digit hex formatted, e.g. 0x01 -> "01")
  0x0A..0x0E  u32be  firmware_len
  0x0E..end-4 u8[]   raw ARM Cortex-M application payload (base 0x08010000 for Yateli/AT32)
  end-4..end  u32be  checksum = (0x55555555 - sum(payload_bytes)) & 0xFFFFFFFF
"""

from __future__ import annotations

import argparse
import hashlib
import json
import struct
import sys
from dataclasses import asdict, dataclass
from pathlib import Path

HEADER_SIZE = 0x0E
FOOTER_SIZE = 0x04
OVERHEAD = HEADER_SIZE + FOOTER_SIZE
CHECKSUM_SEED = 0x55555555
YATELI_APP_BASE = 0x08010000
YATELI_PAGE_SIZE = 0x0800


@dataclass
class IapHeader:
    normal_vid: int
    normal_pid: int
    boot_vid: int
    boot_pid: int
    ver_maj: int
    ver_min: int
    firmware_len: int
    stored_checksum: int
    computed_checksum: int
    checksum_valid: bool
    file_size: int
    container_sha256: str
    payload_sha256: str
    initial_sp: int
    reset_vector: int
    page_count_2kb: int

    @property
    def version_str(self) -> str:
        return f"{self.ver_maj:x}.{self.ver_min:02x}"


def parse_iap_bytes(data: bytes) -> tuple[IapHeader, bytes]:
    if len(data) < OVERHEAD:
        raise ValueError(f"File too small ({len(data)} bytes); minimum is {OVERHEAD} bytes")

    normal_vid, normal_pid, boot_vid, boot_pid, ver_maj, ver_min, fw_len = struct.unpack_from(
        ">HHHHBBI", data, 0
    )

    expected_total = OVERHEAD + fw_len
    if len(data) != expected_total:
        raise ValueError(
            f"Length mismatch: header declares firmware_len={fw_len} (0x{fw_len:X}), "
            f"expected total file size {expected_total}, got {len(data)}"
        )

    payload = data[HEADER_SIZE : HEADER_SIZE + fw_len]
    (stored_checksum,) = struct.unpack_from(">I", data, HEADER_SIZE + fw_len)
    computed_checksum = (CHECKSUM_SEED - sum(payload)) & 0xFFFFFFFF

    initial_sp, reset_vector = (0, 0)
    if len(payload) >= 8:
        initial_sp, reset_vector = struct.unpack_from("<II", payload, 0)

    page_count = (fw_len + YATELI_PAGE_SIZE - 1) // YATELI_PAGE_SIZE

    header = IapHeader(
        normal_vid=normal_vid,
        normal_pid=normal_pid,
        boot_vid=boot_vid,
        boot_pid=boot_pid,
        ver_maj=ver_maj,
        ver_min=ver_min,
        firmware_len=fw_len,
        stored_checksum=stored_checksum,
        computed_checksum=computed_checksum,
        checksum_valid=(stored_checksum == computed_checksum),
        file_size=len(data),
        container_sha256=hashlib.sha256(data).hexdigest(),
        payload_sha256=hashlib.sha256(payload).hexdigest(),
        initial_sp=initial_sp,
        reset_vector=reset_vector,
        page_count_2kb=page_count,
    )
    return header, payload


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Parse, verify, and unpack MADLIONS / DuckBread IapFileInfo .bin firmware."
    )
    parser.add_argument("input", type=Path, help="Path to IapFileInfo .bin container")
    parser.add_argument(
        "-e",
        "--extract",
        type=Path,
        default=None,
        help="Output path for extracted raw ARM payload (e.g. app_0x08010000.bin)",
    )
    parser.add_argument("--json", action="store_true", help="Print metadata as JSON")
    args = parser.parse_args(argv)

    data = args.input.read_bytes()
    header, payload = parse_iap_bytes(data)

    if args.extract is not None:
        args.extract.parent.mkdir(parents=True, exist_ok=True)
        args.extract.write_bytes(payload)

    if args.json:
        out = asdict(header)
        out["version"] = header.version_str
        out["normal_vid_pid"] = f"{header.normal_vid:04X}:{header.normal_pid:04X}"
        out["boot_vid_pid"] = f"{header.boot_vid:04X}:{header.boot_pid:04X}"
        out["initial_sp_hex"] = f"0x{header.initial_sp:08X}"
        out["reset_vector_hex"] = f"0x{header.reset_vector:08X}"
        out["stored_checksum_hex"] = f"0x{header.stored_checksum:08X}"
        out["computed_checksum_hex"] = f"0x{header.computed_checksum:08X}"
        print(json.dumps(out, indent=2))
    else:
        print(f"File:             {args.input}")
        print(f"File size:        {header.file_size} bytes (0x{header.file_size:X})")
        print(f"Normal VID:PID:   {header.normal_vid:04X}:{header.normal_pid:04X}")
        print(f"Boot   VID:PID:   {header.boot_vid:04X}:{header.boot_pid:04X}")
        print(f"Version:          v{header.version_str} (raw 0x{header.ver_maj:02X}, 0x{header.ver_min:02X})")
        print(f"Payload length:   {header.firmware_len} bytes (0x{header.firmware_len:X}, {header.page_count_2kb} x 2KB pages)")
        print(f"Stored checksum:  0x{header.stored_checksum:08X}")
        print(f"Computed check:   0x{header.computed_checksum:08X} ({'OK' if header.checksum_valid else 'MISMATCH'})")
        print(f"Container SHA256: {header.container_sha256}")
        print(f"Payload   SHA256: {header.payload_sha256}")
        print(f"ARM Initial SP:   0x{header.initial_sp:08X}")
        print(f"ARM Reset_Handler:0x{header.reset_vector:08X}")
        if args.extract is not None:
            print(f"Extracted raw payload -> {args.extract}")

    return 0 if header.checksum_valid else 2


if __name__ == "__main__":
    raise SystemExit(main())
