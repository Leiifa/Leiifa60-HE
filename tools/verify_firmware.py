#!/usr/bin/env python3
"""
Offline safety gate & IapFileInfo packer/verifier for MADLIONS MAD60 HE V2 Ultra
(Artery AT32F405RCT7, DuckBread IAP bootloader 373B:210D, app base 0x08010000).

Enforces every hard pre-flash invariant before any firmware image can be packaged
or sent over USB:
  - Load base strictly 0x08010000 (never touches 0x08000000..0x08007FFF bootloader)
  - Max payload 176 KB (0x2C000, ends <= 0x0803C000)
  - Initial SP aligned and strictly inside 96 KB SRAM (<= 0x20017FF0 for custom builds,
    preserving 0x20017FF0..0x20017FFF crash cookie + DuckBread 0x96969696 mailbox)
  - Reset/NMI/HardFault/MemManage/BusFault/UsageFault vectors are valid Thumb addrs
  - For custom builds (--custom): HardFault_Handler MUST NOT be `b .` (0xE7FE)
  - Exact IapFileInfo checksum: (0x55555555 - sum(payload)) & 0xFFFFFFFF
"""

from __future__ import annotations

import argparse
import hashlib
import struct
import sys
import zlib
from pathlib import Path

APP_BASE = 0x08010000
APP_MAX_LEN = 120 * 1024  # 0x1E000 -> 0x0802E000 (below libhmk WL_BASE_ADDRESS)
APP_MAX_LEN_STOCK = 176 * 1024  # 0x2C000 -> 0x0803C000
BOOT_HDR_MAGIC = b"MD60"  # 0x3036444D LE
SRAM_BASE = 0x20000000
SRAM_END_96K = 0x20018000
SRAM_CUSTOM_TOP = 0x20017FF0  # reserves 16 B for crash cookie + 0x20017FFC mailbox

NORMAL_VID = 0x373B
NORMAL_PID = 0x1122
BOOT_VID = 0x373B
BOOT_PID = 0x210D
CHECKSUM_SEED = 0x55555555


def calc_checksum(payload: bytes) -> int:
    return (CHECKSUM_SEED - sum(payload)) & 0xFFFFFFFF


def verify_raw_payload(
    payload: bytes,
    *,
    custom: bool = False,
    elf_path: Path | None = None,
) -> list[str]:
    """Return list of error strings (empty == PASS)."""
    errors: list[str] = []
    n = len(payload)

    if n < 0x100:
        errors.append(f"Payload too small ({n} bytes < 256)")
        return errors
    if n >= 16 and payload[-10:-7] == b"UFD":
        errors.append(
            "Payload has a 16-byte dfu-util suffix ('UFD') appended by PlatformIO — "
            "extract raw binary from firmware.elf with arm-none-eabi-objcopy -O binary!"
        )
    max_len = APP_MAX_LEN if custom else APP_MAX_LEN_STOCK
    if n > max_len:
        errors.append(
            f"Payload too large ({n} bytes > {max_len} max app slot)"
        )

    vecs = struct.unpack_from("<16I", payload, 0)
    sp = vecs[0]
    reset = vecs[1]
    max_sp = SRAM_CUSTOM_TOP if custom else SRAM_END_96K

    if sp < SRAM_BASE + 0x400 or sp > max_sp:
        errors.append(
            f"Initial MSP 0x{sp:08X} outside safe 96 KB SRAM range "
            f"[0x{SRAM_BASE + 0x400:08X}..0x{max_sp:08X}]"
        )
    if sp & 0x7:
        errors.append(f"Initial MSP 0x{sp:08X} is not 8-byte aligned (AAPCS requirement)")

    vec_names = [
        (1, "Reset_Handler"),
        (2, "NMI_Handler"),
        (3, "HardFault_Handler"),
        (4, "MemManage_Handler"),
        (5, "BusFault_Handler"),
        (6, "UsageFault_Handler"),
    ]
    app_end = APP_BASE + n
    for idx, name in vec_names:
        v = vecs[idx]
        if (v & 1) == 0:
            errors.append(f"{name} vector 0x{v:08X} missing Thumb bit (bit 0 == 0)")
        addr = v & ~1
        if not (APP_BASE <= addr < app_end):
            errors.append(
                f"{name} vector 0x{v:08X} outside app range [0x{APP_BASE:08X}..0x{app_end:08X})"
            )

    if custom:
        # Verify Reset + NMI + Fault handlers are ALL pinned inside Page 0 (first 2 KB)
        # and NMI/Fault handlers are NOT dead `b .` (0xE7FE) loops
        for idx, name in vec_names:
            addr = vecs[idx] & ~1
            if not (APP_BASE <= addr < APP_BASE + 2048):
                errors.append(
                    f"{name} at 0x{addr:08X} is outside Page 0 [0x{APP_BASE:08X}..0x{APP_BASE + 2048:08X}) — "
                    "custom builds MUST pin startup & fault recovery inside Page 0!"
                )
        for idx, name in [
            (2, "NMI_Handler"),
            (3, "HardFault_Handler"),
            (4, "MemManage_Handler"),
            (5, "BusFault_Handler"),
            (6, "UsageFault_Handler"),
        ]:
            off = (vecs[idx] & ~1) - APP_BASE
            if 0 <= off <= n - 2:
                hw = struct.unpack_from("<H", payload, off)[0]
                if hw == 0xE7FE:
                    errors.append(
                        f"{name} at 0x{APP_BASE + off:08X} starts with infinite `b .` (0xE7FE) — "
                        "custom builds MUST trap faults back to 373B:210D bootloader!"
                    )

        # Verify binary contains DuckBread bootloader mailbox address (0x20017FFC) & magic (0x96969696)
        # Note: Thumb-2 encodes 0x96969696 as `mov.w rX, #0x96969696` (bytes 4F F0 96 3X)!
        if struct.pack("<I", 0x20017FFC) not in payload:
            errors.append("Custom payload does not reference DuckBread mailbox 0x20017FFC")
        has_magic = (struct.pack("<I", 0x96969696) in payload) or any(
            bytes([0x4F, 0xF0, 0x96, 0x30 | r]) in payload for r in range(16)
        )
        if not has_magic:
            errors.append("Custom payload does not contain DuckBread magic 0x96969696 (literal or mov.w)")
        if struct.pack("<I", APP_BASE) not in payload:
            errors.append("Custom payload does not reference VTOR base 0x08010000")

        # Verify Page-0 MD60 power-outage self-CRC32 header
        hdr_off = payload[:2048].find(BOOT_HDR_MAGIC)
        if hdr_off < 0 or hdr_off + 16 > 2048:
            errors.append("Custom payload missing Page-0 MD60 self-CRC32 header inside first 2 KB")
        else:
            hdr_len, hdr_crc = struct.unpack_from("<II", payload, hdr_off + 4)
            if hdr_len != n:
                errors.append(f"MD60 header app_len={hdr_len} != payload length {n}")
            else:
                tmp = bytearray(payload)
                struct.pack_into("<II", tmp, hdr_off + 4, 0, 0)
                calc_crc = zlib.crc32(tmp) & 0xFFFFFFFF
                if calc_crc != hdr_crc:
                    errors.append(
                        f"MD60 Page-0 self-CRC32 mismatch: header 0x{hdr_crc:08X} != calc 0x{calc_crc:08X}"
                    )

    if elf_path is not None:
        try:
            from elftools.elf.elffile import ELFFile

            with elf_path.open("rb") as f:
                elf = ELFFile(f)
                symtab = elf.get_section_by_name(".symtab")
                syms = {s.name: s["st_value"] for s in symtab.iter_symbols()} if symtab else {}
                for req in ("_estack", "Reset_Handler"):
                    if req not in syms:
                        errors.append(f"ELF missing required symbol: {req}")
                if custom:
                    if "_board_bootloader_flag" in syms and syms["_board_bootloader_flag"] != 0x20017FFC:
                        errors.append(
                            f"ELF _board_bootloader_flag is 0x{syms['_board_bootloader_flag']:08X}, "
                            "expected 0x20017FFC"
                        )
                    if "_estack" in syms and syms["_estack"] > SRAM_CUSTOM_TOP:
                        errors.append(
                            f"ELF _estack is 0x{syms['_estack']:08X} > 0x{SRAM_CUSTOM_TOP:08X}"
                        )
        except Exception as exc:
            errors.append(f"Failed to inspect ELF {elf_path}: {exc}")

    return errors


def inspect_iap(path: Path, *, custom: bool = False) -> tuple[bytes, dict, list[str]]:
    raw = path.read_bytes()
    errors: list[str] = []
    if len(raw) < 18:
        return b"", {}, [f"File too small ({len(raw)} bytes < 18-byte IapFileInfo wrapper)"]

    n_vid, n_pid, b_vid, b_pid, ver_maj, ver_min, fw_len = struct.unpack_from(">HHHHBBI", raw, 0)
    if len(raw) != fw_len + 18:
        errors.append(f"Length mismatch: file is {len(raw)} B, header says {fw_len} + 18 = {fw_len + 18} B")
    payload = raw[14 : 14 + fw_len]
    stored_cksum = struct.unpack_from(">I", raw, len(raw) - 4)[0]
    expected_cksum = calc_checksum(payload)

    if (n_vid, n_pid) != (NORMAL_VID, NORMAL_PID):
        errors.append(f"Wrong normal VID:PID {n_vid:04X}:{n_pid:04X} (expected 373B:1122)")
    if (b_vid, b_pid) != (BOOT_VID, BOOT_PID):
        errors.append(f"Wrong boot VID:PID {b_vid:04X}:{b_pid:04X} (expected 373B:210D)")
    if stored_cksum != expected_cksum:
        errors.append(f"Checksum mismatch: stored 0x{stored_cksum:08X} != expected 0x{expected_cksum:08X}")

    errors.extend(verify_raw_payload(payload, custom=custom))
    meta = {
        "file": str(path),
        "total_bytes": len(raw),
        "payload_bytes": len(payload),
        "pages_2k": (len(payload) + 2047) // 2048,
        "version": f"{ver_maj:X}.{ver_min:02X}",
        "normal_vid_pid": f"{n_vid:04X}:{n_pid:04X}",
        "boot_vid_pid": f"{b_vid:04X}:{b_pid:04X}",
        "checksum": f"0x{stored_cksum:08X}",
        "sha256_file": hashlib.sha256(raw).hexdigest(),
        "sha256_payload": hashlib.sha256(payload).hexdigest(),
    }
    if len(payload) >= 28:
        vecs = struct.unpack_from("<7I", payload, 0)
        meta["msp"] = f"0x{vecs[0]:08X}"
        meta["reset"] = f"0x{vecs[1]:08X}"
        meta["hardfault"] = f"0x{vecs[3]:08X}"
    return payload, meta, errors


def patch_boot_crc(payload: bytes) -> tuple[bytes, int, int]:
    """Locate Page-0 MD60 header and patch (app_len, IEEE CRC32) for power-outage shield."""
    off = payload[:2048].find(BOOT_HDR_MAGIC)
    if off < 0 or off + 16 > 2048:
        raise ValueError("Missing Page-0 MD60 boot header (.mad60_boot_hdr) inside first 2048 bytes")
    buf = bytearray(payload)
    # Zero (app_len, app_crc32) during CRC calculation (matches mad60_verify_app_crc)
    struct.pack_into("<II", buf, off + 4, 0, 0)
    crc = zlib.crc32(buf) & 0xFFFFFFFF
    struct.pack_into("<II", buf, off + 4, len(buf), crc)
    return bytes(buf), off, crc


def pack_iap(raw_bin: Path, out_iap: Path, ver_maj: int, ver_min: int, *, custom: bool, elf: Path | None) -> int:
    payload = raw_bin.read_bytes()
    if custom:
        try:
            payload, hdr_off, app_crc = patch_boot_crc(payload)
            print(f"Patched Page-0 MD60 self-CRC32 @ offset 0x{hdr_off:03X}: len={len(payload)}, crc32=0x{app_crc:08X}")
        except ValueError as exc:
            print(f"REFUSED TO PACK: {exc}", file=sys.stderr)
            return 1

    errors = verify_raw_payload(payload, custom=custom, elf_path=elf)
    if errors:
        print("REFUSED TO PACK — safety checks FAILED:", file=sys.stderr)
        for e in errors:
            print(f"  [FAIL] {e}", file=sys.stderr)
        return 1

    header = struct.pack(">HHHHBBI", NORMAL_VID, NORMAL_PID, BOOT_VID, BOOT_PID, ver_maj, ver_min, len(payload))
    cksum = struct.pack(">I", calc_checksum(payload))
    container = header + payload + cksum
    out_iap.parent.mkdir(parents=True, exist_ok=True)
    out_iap.write_bytes(container)

    # Re-verify the written container
    _, meta, re_errors = inspect_iap(out_iap, custom=custom)
    if re_errors:
        print("INTERNAL ERROR: packed container failed re-verification!", file=sys.stderr)
        for e in re_errors:
            print(f"  [FAIL] {e}", file=sys.stderr)
        return 1

    print(f"PASS — packed safe IapFileInfo container: {out_iap}")
    for k, v in meta.items():
        print(f"  {k}: {v}")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description="MAD60 HE V2 offline firmware safety verifier & IapFileInfo packer")
    sub = ap.add_subparsers(dest="cmd", required=True)

    p_ins = sub.add_parser("inspect", help="Verify an IapFileInfo .bin container")
    p_ins.add_argument("file", type=Path)
    p_ins.add_argument("--custom", action="store_true", help="Enforce strict custom-firmware failsafe rules")

    p_raw = sub.add_parser("verify-raw", help="Verify a raw ARM binary linked at 0x08010000")
    p_raw.add_argument("file", type=Path)
    p_raw.add_argument("--elf", type=Path, default=None)
    p_raw.add_argument("--custom", action="store_true", help="Enforce strict custom-firmware failsafe rules")

    p_pack = sub.add_parser("pack", help="Verify raw ARM binary and wrap into IapFileInfo .bin")
    p_pack.add_argument("raw_bin", type=Path)
    p_pack.add_argument("out_iap", type=Path)
    p_pack.add_argument("--major", type=int, default=2)
    p_pack.add_argument("--minor", type=int, default=0)
    p_pack.add_argument("--elf", type=Path, default=None)
    p_pack.add_argument("--custom", action="store_true", default=True)

    args = ap.parse_args()
    if args.cmd == "inspect":
        _, meta, errors = inspect_iap(args.file, custom=args.custom)
        for k, v in meta.items():
            print(f"  {k}: {v}")
        if errors:
            for e in errors:
                print(f"  [FAIL] {e}", file=sys.stderr)
            return 1
        print("VERDICT: PASS")
        return 0
    if args.cmd == "verify-raw":
        payload = args.file.read_bytes()
        errors = verify_raw_payload(payload, custom=args.custom, elf_path=args.elf)
        vecs = struct.unpack_from("<7I", payload, 0) if len(payload) >= 28 else ()
        print(f"  file: {args.file}")
        print(f"  payload_bytes: {len(payload)} ({(len(payload) + 2047) // 2048} x 2 KB pages)")
        if vecs:
            print(f"  msp: 0x{vecs[0]:08X} | reset: 0x{vecs[1]:08X} | hardfault: 0x{vecs[3]:08X}")
        print(f"  checksum: 0x{calc_checksum(payload):08X}")
        if errors:
            for e in errors:
                print(f"  [FAIL] {e}", file=sys.stderr)
            return 1
        print("VERDICT: PASS")
        return 0
    if args.cmd == "pack":
        return pack_iap(args.raw_bin, args.out_iap, args.major, args.minor, custom=args.custom, elf=args.elf)
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
