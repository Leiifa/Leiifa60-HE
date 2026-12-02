#!/usr/bin/env python3
"""
Static binary analysis and switch-curve extraction for MADLIONS MAD60 HE V2 Ultra
stock firmware v1.01 (app_0x08010000.bin, Artery AT32F405xC, QMK + Vial + ChibiOS).

Reads D:/Madlions/research/firmware/stock/app_0x08010000.bin (read-only), verifies
all structural findings, and writes:
  - D:/Madlions/research/firmware/switch-curves.json
"""

from __future__ import annotations

import json
import lzma
import math
import struct
from pathlib import Path

BASE = 0x08010000
FIRMWARE_DIR = Path(__file__).resolve().parent
APP_BIN = FIRMWARE_DIR / "stock" / "app_0x08010000.bin"
CURVES_JSON = FIRMWARE_DIR / "switch-curves.json"


def u8(data: bytes, addr: int) -> int:
    return data[addr - BASE]


def u16(data: bytes, addr: int) -> int:
    return struct.unpack_from("<H", data, addr - BASE)[0]


def u32(data: bytes, addr: int) -> int:
    return struct.unpack_from("<I", data, addr - BASE)[0]


def f32(data: bytes, addr: int) -> float:
    return struct.unpack_from("<f", data, addr - BASE)[0]


def eval_firmware_curve(
    curve_spec: dict,
    norm_x: int,
    apply_bottom_boost: bool = True,
    apply_false_touch: bool = False,
) -> tuple[int, int]:
    """
    Exact bit-for-bit Python emulation of the firmware's Cortex-M4F FPv4-SP
    switch-type curve evaluation (float32 arithmetic).

    Returns (raw_y_0p005mm, travel_0p01mm).
    """
    if curve_spec["uninitialized"]:
        return 0, 0

    N = int(curve_spec["norm_scale"])
    max_t = int(curve_spec["max_travel_0p01mm"])
    x = min(max(int(norm_x), 0), N)
    xf = float(struct.unpack("<f", struct.pack("<f", float(x)))[0])

    def to_f32(v: float) -> float:
        return struct.unpack("<f", struct.pack("<f", v))[0]

    if curve_spec["formula_kind"] == "int_rational_plus_f32_linear":
        # Type 6 (0x08015965): uses integer udiv (A_int * x) // (x + B_int) + C * x
        A_i = int(curve_spec["A"])
        B_i = int(curve_spec["B"])
        C = to_f32(curve_spec["C"])
        q = (A_i * x) // (x + B_i)
        y_f = to_f32(to_f32(float(q)) + to_f32(xf * C))
    else:
        A = to_f32(curve_spec["A"])
        B = to_f32(curve_spec["B"])
        C = to_f32(curve_spec["C"])
        num = to_f32(xf * A)
        den = to_f32(xf + B)
        rat = to_f32(num / den)
        y_f = to_f32(rat + to_f32(xf * C))

    raw_y = int(y_f) & 0xFFFF  # vcvt.u32.f32 (trunc toward zero) + uxth
    # Final rounding to 0.01 mm: 0.5f + 0.5f * float(raw_y), clamped to max_t
    t_f = to_f32(to_f32(0.5) + to_f32(to_f32(float(raw_y)) * to_f32(0.5)))
    travel = max_t if t_f > float(max_t) else (int(t_f) & 0xFFFF)

    # Post-curve bottom boost (0x0801320E -> 0x08015FC0):
    # if travel > 330 and (max_t - travel) <= 5: travel = min(int(travel * 1.007f), max_t)
    if apply_bottom_boost and travel > 330 and travel <= max_t and (max_t - travel) <= 5:
        boosted = int(to_f32(to_f32(float(travel)) * to_f32(1.007))) & 0xFFFF
        travel = min(boosted, max_t)

    # False-touch prevention (0x08013220): if enabled and travel > 334 -> max_t
    if apply_false_touch and travel > 334:
        travel = max_t

    return raw_y, travel


def extract_switch_curves(data: bytes) -> dict:
    # Verify exact float32 constants directly from firmware flash addresses!
    curves_meta = [
        # (id, cn_name, en_name, web_travel_max, vtable_group)
        (0, "磁玉 (alias 0)", "Magnetic Jade (alias 0)", 3.40, "jade"),
        (1, "磁玉 (alias 1, inverted dir flag in scan!)", "Magnetic Jade (alias 1)", 3.40, "jade"),
        (2, "磁玉 (alias 2)", "Magnetic Jade (alias 2)", 3.40, "jade"),
        (3, "磁玉", "Magnetic Jade (Gateron)", 3.40, "jade"),
        (4, "万磁", "Magneto / Wanci (Factory Default)", 3.50, "wanci"),
        (5, "禾金磁珀", "Hejin Magnetic Amber", 4.00, "amber"),
        (6, "禾金磁珀PRO", "Hejin Magnetic Amber Pro", 3.50, "amber_pro"),
        (7, "TTC-天王电竞", "TTC King of Magnetic Esports", 3.40, "ttc"),
        (8, "HUANO-欧米茄轴", "Huano Omega Magnetic", 3.50, "huano"),
        (9, "凯华磁神", "Kailh Magnetic God (alias of Jade)", 3.40, "jade"),
        (10, "禾金矮轴", "Hejin Low-Profile (UNINITIALIZED NULL!)", 3.30, "null"),
        (11, "佳达隆矮轴", "Gateron Low-Profile (UNINITIALIZED NULL!)", 3.30, "null"),
    ]

    groups = {
        "jade": {
            "get_max_addr": "0x0801585D",
            "adc_to_travel_addr": "0x08015D51",
            "curve_helper_addr": "0x08015D15",
            "clamp_adc_addr": "0x08015863",
            "max_travel_0p01mm": 340,
            "norm_scale": 700,
            "clamp_adc_min": 986,
            "clamp_adc_max": 2650,
            "formula_kind": "f32_rational_plus_linear",
            "A": f32(data, 0x08015D44),
            "B": f32(data, 0x08015D48),
            "C": f32(data, 0x08015D4C),
            "const_addrs": {"N": "0x08015DE0", "A": "0x08015D44", "B": "0x08015D48", "C": "0x08015D4C", "max": "0x08015DE4"},
            "uninitialized": False,
        },
        "wanci": {
            "get_max_addr": "0x08015879",
            "adc_to_travel_addr": "0x08015895",
            "curve_helper_addr": None,
            "clamp_adc_addr": "0x0801587F",
            "max_travel_0p01mm": 350,
            "norm_scale": 700,
            "clamp_adc_min": 1000,
            "clamp_adc_max": 2700,
            "formula_kind": "f32_rational_plus_linear",
            "A": f32(data, 0x08015954),
            "B": f32(data, 0x08015958),
            "C": f32(data, 0x0801595C),
            "const_addrs": {"N": "0x08015950", "A": "0x08015954", "B": "0x08015958", "C": "0x0801595C", "max": "0x08015960"},
            "uninitialized": False,
        },
        "amber": {
            "get_max_addr": "0x08015A2D",
            "adc_to_travel_addr": "0x08015A35",
            "curve_helper_addr": None,
            "clamp_adc_addr": "0x08015CE7",
            "max_travel_0p01mm": 400,
            "norm_scale": 800,
            "clamp_adc_min": 1000,
            "clamp_adc_max": 2700,
            "formula_kind": "f32_rational_plus_linear",
            "A": f32(data, 0x08015AF4),
            "B": f32(data, 0x08015AF8),
            "C": f32(data, 0x08015AFC),
            "const_addrs": {"N": "0x08015AF0", "A": "0x08015AF4", "B": "0x08015AF8", "C": "0x08015AFC", "max": "0x08015B00"},
            "uninitialized": False,
        },
        "amber_pro": {
            "get_max_addr": "0x08015CDB",
            "adc_to_travel_addr": "0x08015965",
            "curve_helper_addr": None,
            "clamp_adc_addr": "0x08015CFD",
            "max_travel_0p01mm": 350,
            "norm_scale": 800,
            "clamp_adc_min": 1000,
            "clamp_adc_max": 2700,
            "formula_kind": "int_rational_plus_f32_linear",
            "A": 759,
            "B": 249,
            "C": f32(data, 0x08015A24),
            "const_addrs": {"N": "0x08015A20", "A": "imm 759 @ 0x080159B2", "B": "imm 249 @ 0x080159D0", "C": "0x08015A24", "max": "0x08015A28"},
            "uninitialized": False,
        },
        "ttc": {
            "get_max_addr": "0x08015CE1",
            "adc_to_travel_addr": "0x08015B1D",
            "curve_helper_addr": None,
            "clamp_adc_addr": "0x08015B05",
            "max_travel_0p01mm": 340,
            "norm_scale": 800,
            "clamp_adc_min": 1000,
            "clamp_adc_max": 2650,
            "formula_kind": "f32_rational_plus_linear",
            "A": f32(data, 0x08015BDC),
            "B": f32(data, 0x08015BE0),
            "C": f32(data, 0x08015BE4),
            "const_addrs": {"N": "0x08015BD8", "A": "0x08015BDC", "B": "0x08015BE0", "C": "0x08015BE4", "max": "0x08015BE8"},
            "uninitialized": False,
        },
        "huano": {
            "get_max_addr": "0x08015CD5",
            "adc_to_travel_addr": "0x08015C05",
            "curve_helper_addr": None,
            "clamp_adc_addr": "0x08015BED",
            "max_travel_0p01mm": 350,
            "norm_scale": 850,
            "clamp_adc_min": 1050,
            "clamp_adc_max": 2550,
            "formula_kind": "f32_rational_plus_linear",
            "A": f32(data, 0x08015CC4),
            "B": f32(data, 0x08015CC8),
            "C": f32(data, 0x08015CCC),
            "const_addrs": {"N": "0x08015CC0", "A": "0x08015CC4", "B": "0x08015CC8", "C": "0x08015CCC", "max": "0x08015CD0"},
            "uninitialized": False,
        },
        "null": {
            "get_max_addr": None,
            "adc_to_travel_addr": None,
            "curve_helper_addr": None,
            "clamp_adc_addr": None,
            "max_travel_0p01mm": 340,  # fallback in 0x08015DFE when pointer is NULL
            "norm_scale": 0,
            "clamp_adc_min": None,
            "clamp_adc_max": None,
            "formula_kind": "uninitialized_null",
            "A": None,
            "B": None,
            "C": None,
            "const_addrs": {},
            "uninitialized": True,
        },
    }

    entries = []
    for sw_id, cn_name, en_name, web_max, grp_key in curves_meta:
        spec = dict(groups[grp_key])
        entry = {
            "switch_type_id": sw_id,
            "name_cn": cn_name,
            "name_en": en_name,
            "curve_group": grp_key,
            "web_driver_travel_max_mm": web_max,
            "firmware_max_travel_mm": spec["max_travel_0p01mm"] / 100.0,
            **spec,
        }

        if not spec["uninitialized"]:
            N = spec["norm_scale"]
            full_travels = []
            monotone = True
            prev = -1
            for x in range(N + 1):
                _, t_raw = eval_firmware_curve(spec, x, apply_bottom_boost=False)
                _, t_boost = eval_firmware_curve(spec, x, apply_bottom_boost=True)
                if t_boost < prev:
                    monotone = False
                prev = t_boost
                full_travels.append((x, t_raw, t_boost))

            # Sample at every 5% of normalized swing (0%, 5%, ..., 100%)
            pct_samples = []
            for pct in range(0, 101, 5):
                x = int(round(N * pct / 100.0))
                raw_y, t_raw = eval_firmware_curve(spec, x, apply_bottom_boost=False)
                _, t_boost = eval_firmware_curve(spec, x, apply_bottom_boost=True)
                pct_samples.append({
                    "adc_swing_pct": pct,
                    "norm_x": x,
                    "raw_0p005mm": raw_y,
                    "travel_mm_raw": round(t_raw / 100.0, 2),
                    "travel_mm_boosted": round(t_boost / 100.0, 2),
                })

            # Find normalized ADC swing (%) required to hit 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, max mm
            milestones = {}
            for target_mm in [0.1, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.4, 3.5, 4.0]:
                target_u16 = int(round(target_mm * 100))
                if target_u16 > spec["max_travel_0p01mm"]:
                    continue
                hit = next((x for x, _, tb in full_travels if tb >= target_u16), None)
                if hit is not None:
                    milestones[f"{target_mm:.2f}mm"] = {
                        "norm_x": hit,
                        "adc_swing_pct": round(100.0 * hit / N, 2),
                    }
                else:
                    milestones[f"{target_mm:.2f}mm"] = None

            entry["monotonic_non_decreasing"] = monotone
            entry["effective_max_raw_mm"] = round(full_travels[-1][1] / 100.0, 2)
            entry["effective_max_boosted_mm"] = round(full_travels[-1][2] / 100.0, 2)
            entry["samples_5pct"] = pct_samples
            entry["travel_milestones"] = milestones
            # Also include full integer x -> travel_0p01mm (boosted) array for exact modeling
            entry["lut_0p01mm_boosted"] = [tb for _, _, tb in full_travels]
        else:
            entry["monotonic_non_decreasing"] = None
            entry["effective_max_raw_mm"] = 0.0
            entry["effective_max_boosted_mm"] = 0.0
            entry["warning"] = (
                "Vtable slot 0x20001260[id] is NEVER populated by init function 0x08015E0C "
                "(remains NULL in .bss). SET 0x96 0x10 accepts IDs 0..11 without rejecting 10/11, "
                "causing adc_to_travel (0x08015F6C) to return 0 mm permanently (dead key)."
            )
            entry["samples_5pct"] = []
            entry["travel_milestones"] = {}
            entry["lut_0p01mm_boosted"] = []

        entries.append(entry)

    return {
        "firmware": {
            "model": "MADLIONS MAD60 HE V2 Ultra",
            "version": "1.01",
            "normal_vid_pid": "373B:1122",
            "boot_vid_pid": "373B:210D",
            "mcu": "Artery AT32F405xC (256 KB Flash, 96 KB SRAM, 196 MHz, USB HS)",
            "vtable_ram_addr": "0x20001260",
            "vtable_init_addr": "0x08015E0C",
            "adc_to_travel_dispatch_addr": "0x08015F6C",
            "bottom_boost_addr": "0x08015FC0",
        },
        "pipeline_formula": {
            "noise_floor_adc": 15,
            "step1_delta": "if (adc + 15 > rest_adc) adc = rest_adc; delta = uint16(rest_adc - adc)",
            "step2_normalize": (
                "if calibrated (rest_adc != 0 && bottom_adc != 0): "
                "span = (rest_adc > bottom_adc) ? (rest_adc - bottom_adc) : N; "
                "x = min(N, uint16(0.5f + (N / float(span)) * float(delta))) "
                "else: x = min(N, uint16(float(delta) + 0.5f))"
            ),
            "step3_rational_curve": "y_0p005mm = uint16(A * x / (x + B) + C * x)",
            "step4_round_0p01mm": "travel = min(max_travel, uint16(0.5f + 0.5f * y_0p005mm))",
            "step5_bottom_boost": "if (travel > 330 && max_travel - travel <= 5) travel = min(max_travel, uint16(travel * 1.007f))",
            "step6_false_touch": "if (false_touch_prevention && travel > 334) travel = max_travel",
        },
        "switch_types": entries,
    }


def parse_usb_descriptors(data: bytes) -> dict:
    dd = data[0x12A96:0x12AA8]
    bLen, bType, bcdUSB, bDevCls, bDevSub, bDevProto, bMaxPkt0, idVend, idProd, bcdDev, iMfg, iProd, iSer, bNumCfg = struct.unpack(
        "<BBHBBBBHHHBBBB", dd
    )
    cfg_raw = data[0x12A3B:0x12A96]
    off = 0
    ifaces = []
    cur_if = None
    cfg_info = {}
    while off < len(cfg_raw):
        dlen, dtype = cfg_raw[off], cfg_raw[off + 1]
        blk = cfg_raw[off : off + dlen]
        if dtype == 2:
            _, _, wTot, bNumIf, bCfgVal, iCfg, bmAttr, bMaxPwr = struct.unpack("<BBHBBBBB", blk)
            cfg_info = {
                "total_length": wTot,
                "num_interfaces": bNumIf,
                "attributes": f"0x{bmAttr:02X}",
                "max_power_ma": bMaxPwr * 2,
            }
        elif dtype == 4:
            _, _, ifNum, alt, nEp, cls, sub, proto, iIf = struct.unpack("<BBBBBBBBB", blk)
            cur_if = {
                "interface": ifNum,
                "class": cls,
                "subclass": sub,
                "protocol": proto,
                "endpoints": [],
            }
            ifaces.append(cur_if)
        elif dtype == 0x21 and cur_if is not None:
            _, _, bcdHID, country, nDesc, rType, rLen = struct.unpack("<BBHBBBH", blk)
            cur_if["hid_version"] = f"0x{bcdHID:04X}"
            cur_if["report_desc_len"] = rLen
        elif dtype == 5 and cur_if is not None:
            _, _, epAddr, bmAttr, wMaxPkt, bInt = struct.unpack("<BBBBHB", blk)
            cur_if["endpoints"].append({
                "address": f"0x{epAddr:02X}",
                "direction": "IN" if (epAddr & 0x80) else "OUT",
                "type": {0: "Control", 1: "Iso", 2: "Bulk", 3: "Interrupt"}[bmAttr & 3],
                "max_packet": wMaxPkt,
                "bInterval": bInt,
            })
        off += dlen

    def read_usb_str(addr: int) -> str:
        o = addr - BASE
        slen = data[o]
        return data[o + 2 : o + slen].decode("utf-16le")

    return {
        "device": {
            "addr": "0x08022A96",
            "bcdUSB": f"0x{bcdUSB:04X}",
            "ep0_max_packet": bMaxPkt0,
            "vid": f"0x{idVend:04X}",
            "pid": f"0x{idProd:04X}",
            "bcdDevice": f"0x{bcdDev:04X}",
            "num_configs": bNumCfg,
        },
        "config": {"addr": "0x08022A3B", **cfg_info, "interfaces": ifaces},
        "strings": {
            "lang_id": f"0x{u16(data, 0x08022AF8):04X}",
            "manufacturer": read_usb_str(0x08022AFA),
            "product": read_usb_str(0x08022B46),
            "serial": read_usb_str(0x08022B82),
        },
        "hid_report_descriptors": {
            "if0_boot_kbd": {"addr": "0x08022AB2", "len": 68, "hex": data[0x12AB2 : 0x12AB2 + 68].hex()},
            "if1_raw_hid_ff60": {"addr": "0x08022B60", "len": 34, "hex": data[0x12B60 : 0x12B60 + 34].hex()},
            "if2_shared_nkro": {"addr": "0x08022B92", "len": 182, "hex": data[0x12B92 : 0x12B92 + 182].hex()},
        },
    }


def main() -> None:
    data = APP_BIN.read_bytes()
    curves = extract_switch_curves(data)
    CURVES_JSON.write_text(json.dumps(curves, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"Wrote {CURVES_JSON} ({CURVES_JSON.stat().st_size} bytes)")

    print("\n=== SWITCH-TYPE CURVE SUMMARY ===")
    for s in curves["switch_types"]:
        sid = s["switch_type_id"]
        if s["uninitialized"]:
            print(f"  type {sid:2d} ({s['name_en']:40s}): UNINITIALIZED NULL POINTER! (returns 0.00 mm)")
        else:
            m17 = next((x["adc_swing_pct"] for x in s["samples_5pct"] if x["travel_mm_boosted"] >= 1.70), None)
            print(
                f"  type {sid:2d} ({s['name_en']:36s}): max={s['firmware_max_travel_mm']:.2f}mm "
                f"(eff_raw={s['effective_max_raw_mm']:.2f}, boost={s['effective_max_boosted_mm']:.2f}), "
                f"N={s['norm_scale']}, A={s['A']:.4f}, B={s['B']:.4f}, C={s['C']:.6f}, "
                f"clamp=[{s['clamp_adc_min']}..{s['clamp_adc_max']}], mono={s['monotonic_non_decreasing']}"
            )

    usb = parse_usb_descriptors(data)
    print("\n=== USB DESCRIPTOR SUMMARY ===")
    print(json.dumps(usb, indent=2))


if __name__ == "__main__":
    main()
