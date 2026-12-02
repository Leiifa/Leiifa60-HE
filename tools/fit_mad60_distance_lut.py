#!/usr/bin/env python3
"""
Reproducible Hall-Effect Distance LUT Analysis & Fitting Tool for MAD60 HE V2.

Compares MAD60 HE V2's factory-measured `512` Hall sensor rational curves
(`research/firmware/switch-curves.json`: Type 3 = 3.4 mm Jade/Raptor HE V2,
Type 4 = 3.5 mm Wanci Factory, Type 5 = 4.0 mm Hejin Amber) against `libhmk`'s
current upstream GEON `distance_lut[1024]` (`firmware/libhmk/include/distance.h`).

Evaluates:
  1. Pure curve discrepancy (normalized 0..255 units and physical mm) across the
     full stroke and standard milestones (0.1..4.0 mm).
  2. Real-world `MATRIX_REST_DEADBAND` (9 vs 6 vs 5 ADC counts) and
     `MATRIX_BOTTOM_DEADBAND` (40 counts) impact across measured board ADC spans
     (1100, 1250, 1350 counts), including actual physical actuation mm when
     configured to 0.10 mm, 0.20 mm, 0.50 mm, 1.00 mm, 2.00 mm, etc.
  3. Fitted `distance_lut[1024]` tables (exact Wanci/Type 4, board-weighted
     54x Type 4 + 5x Type 5 + 2x Type 3, minimax across Types 3/4/5, and
     upstream `distance_lut.py` log-model fit) ready for a future `v2.06` build.

STRICTLY READ-ONLY: never touches hardware or firmware files.
"""

from __future__ import annotations

import argparse
import json
import math
import re
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parent.parent
SWITCH_CURVES_PATH = REPO_ROOT / "research" / "firmware" / "switch-curves.json"
DISTANCE_H_PATH = REPO_ROOT / "firmware" / "libhmk" / "include" / "distance.h"
CONFIG_H_PATH = REPO_ROOT / "firmware" / "libhmk" / "keyboards" / "mad60he-v2" / "config.h"

TARGET_SWITCH_IDS = [3, 4, 5]
# Owner's physical board population: 54x Factory (Type 4), 5x 4.0mm on Z-B (Type 5), 2x Raptor on L/' (Type 3)
BOARD_WEIGHTS = {3: 2.0, 4: 54.0, 5: 5.0}
MILESTONES_BASE = [0.10, 0.20, 0.50, 1.00, 1.50, 2.00, 2.50, 3.00]
TEST_SPANS = [1100, 1250, 1350]
TEST_REST_DEADBANDS = [9, 6, 5]


def load_switch_curves(path: Path) -> dict[int, dict[str, Any]]:
    data = json.loads(path.read_text(encoding="utf-8"))
    out: dict[int, dict[str, Any]] = {}
    for entry in data["switch_types"]:
        if not entry.get("uninitialized", False):
            out[int(entry["switch_type_id"])] = entry
    return out


def load_geon_lut(path: Path) -> tuple[int, list[int]]:
    text = path.read_text(encoding="utf-8")
    m_size = re.search(r"#define\s+DISTANCE_LUT_SIZE\s+(\d+)", text)
    if not m_size:
        raise ValueError(f"DISTANCE_LUT_SIZE not found in {path}")
    lut_size = int(m_size.group(1))
    m_arr = re.search(r"distance_lut\[\]\s*=\s*\{([^}]+)\}", text)
    if not m_arr:
        raise ValueError(f"distance_lut[] array not found in {path}")
    vals = [int(x) for x in re.findall(r"\d+", m_arr.group(1))]
    if len(vals) != lut_size:
        raise ValueError(f"LUT length mismatch: parsed {len(vals)}, expected {lut_size}")
    return lut_size, vals


def load_board_config(path: Path) -> dict[str, int]:
    text = path.read_text(encoding="utf-8")
    out: dict[str, int] = {}
    for name in (
        "MATRIX_REST_DEADBAND",
        "MATRIX_BOTTOM_DEADBAND",
        "MATRIX_MED_DELTA_COUNTS",
        "MATRIX_FAST_DELTA_COUNTS",
    ):
        m = re.search(rf"#define\s+{name}\s+(\d+)U?", text)
        if m:
            out[name] = int(m.group(1))
    return out


def stock_raw_mm(sw: dict[str, Any], u: float) -> float:
    """Continuous physical travel (mm) from normalized ADC swing fraction u in [0, 1]."""
    u = max(0.0, min(1.0, u))
    n = float(sw["norm_scale"])
    a = float(sw["A"])
    b = float(sw["B"])
    c = float(sw["C"])
    tmax = float(sw["firmware_max_travel_mm"])
    x = n * u
    y_0p005mm = (a * x) / (x + b) + c * x
    return min(tmax, y_0p005mm * 0.005)


def stock_norm_frac(sw: dict[str, Any], u: float) -> float:
    """Normalized travel fraction in [0, 1] at ADC swing fraction u in [0, 1]."""
    return stock_raw_mm(sw, u) / float(sw["firmware_max_travel_mm"])


def stock_u_for_mm(sw: dict[str, Any], target_mm: float) -> float:
    """Inverse of stock_raw_mm: find ADC swing fraction u in [0, 1] for physical target_mm."""
    tmax = float(sw["firmware_max_travel_mm"])
    if target_mm <= 0.0:
        return 0.0
    if target_mm >= stock_raw_mm(sw, 1.0) - 1e-12:
        # Find earliest u that hits tmax (some curves saturate slightly before u=1.0)
        lo, hi = 0.0, 1.0
        for _ in range(80):
            mid = 0.5 * (lo + hi)
            if stock_raw_mm(sw, mid) < tmax - 1e-9:
                lo = mid
            else:
                hi = mid
        return hi
    lo, hi = 0.0, 1.0
    for _ in range(80):
        mid = 0.5 * (lo + hi)
        if stock_raw_mm(sw, mid) < target_mm:
            lo = mid
        else:
            hi = mid
    return 0.5 * (lo + hi)


def stock_initial_slope_mm_per_u(sw: dict[str, Any]) -> float:
    """Derivative d(mm)/du at u = 0 (steepest point near rest)."""
    n = float(sw["norm_scale"])
    a = float(sw["A"])
    b = float(sw["B"])
    c = float(sw["C"])
    return (n * 0.005) * (a / b + c)


def libhmk_adc_to_distance(
    lut: list[int],
    delta_adc: int,
    span: int,
    rest_db: int,
    bot_db: int,
    gate_only: bool = False,
) -> int:
    """
    Mirror of firmware/libhmk/src/matrix.c + include/distance.h integer math.
    - gate_only=False (current v2.05): shifts origin to `rest + rest_db`.
    - gate_only=True  (stock-style noise gate): zeros `delta <= rest_db`,
      but normalizes from true `rest` (0) once outside the deadband.
    """
    lut_size = len(lut)
    eff_rest = rest_db
    eff_bot = (span - bot_db) if (span > eff_rest + bot_db + 64) else span
    if delta_adc <= eff_rest or eff_rest >= eff_bot:
        return 0
    if delta_adc >= eff_bot:
        return 255
    origin = 0 if gate_only else eff_rest
    normalized = ((delta_adc - origin) * (lut_size - 1)) // (eff_bot - origin)
    return lut[normalized]


def evaluate_rt_slope(
    sw: dict[str, Any], lut: list[int], rt_setting_mm: float = 0.10
) -> list[dict[str, Any]]:
    """
    Evaluate actual physical travel required to trigger a Rapid Trigger step
    of `rt_setting_mm` at various depths along the stroke (pure curve, no deadband).
    """
    tmax = float(sw["firmware_max_travel_mm"])
    lut_size = len(lut)
    rt_d = max(1, mm_to_dist_for(rt_setting_mm, tmax))
    depths = [0.30, 0.50, 1.00, 1.50, 2.00, 2.50, 3.00]
    out: list[dict[str, Any]] = []
    for depth in depths:
        if depth + rt_setting_mm > tmax:
            continue
        u0 = stock_u_for_mm(sw, depth)
        idx0 = min(lut_size - 1, int(round(u0 * (lut_size - 1))))
        d0 = lut[idx0]
        target_d = min(255, d0 + rt_d)
        idx1 = idx0
        while idx1 < lut_size - 1 and lut[idx1] < target_d:
            idx1 += 1
        actual_mm_delta = stock_raw_mm(sw, idx1 / (lut_size - 1)) - stock_raw_mm(
            sw, idx0 / (lut_size - 1)
        )
        out.append(
            {
                "depth_mm": depth,
                "rt_setting_mm": rt_setting_mm,
                "rt_d": rt_d,
                "actual_rt_mm": actual_mm_delta,
                "ratio": actual_mm_delta / rt_setting_mm,
            }
        )
    return out


def mm_to_dist_for(mm: float, travel_mm: float) -> int:
    """Mirror of Rust madctl::libhmk::mm_to_dist_for."""
    max_t = round(max(travel_mm, 0.1) * 1000.0) / 1000.0
    m = round(max(0.0, min(mm, travel_mm)) * 10000.0) / 10000.0
    return max(0, min(255, int(round((m / max_t) * 255.0))))


def build_rational_lut(
    switches: dict[int, dict[str, Any]],
    lut_size: int,
    weights: dict[int, float],
) -> list[int]:
    """Build monotonic uint8[lut_size] LUT from weighted average of normalized curves."""
    total_w = sum(weights.values())
    lut: list[int] = []
    for i in range(lut_size):
        u = i / (lut_size - 1)
        frac = sum(w * stock_norm_frac(switches[sid], u) for sid, w in weights.items()) / total_w
        d = int(round(255.0 * frac))
        d = max(0, min(255, d))
        if lut and d < lut[-1]:
            d = lut[-1]
        lut.append(d)
    lut[0] = 0
    lut[-1] = 255
    return lut


def build_minimax_lut(
    switches: dict[int, dict[str, Any]],
    lut_size: int,
    sids: list[int],
) -> list[int]:
    """Pointwise midpoint between min and max normalized travel across sids (minimizes worst-case % error)."""
    lut: list[int] = []
    for i in range(lut_size):
        u = i / (lut_size - 1)
        vals = [stock_norm_frac(switches[sid], u) for sid in sids]
        frac = 0.5 * (min(vals) + max(vals))
        d = int(round(255.0 * frac))
        d = max(0, min(255, d))
        if lut and d < lut[-1]:
            d = lut[-1]
        lut.append(d)
    lut[0] = 0
    lut[-1] = 255
    return lut


def build_log_lut(a: float, lut_size: int) -> list[int]:
    """Exact mirror of firmware/libhmk/tools/distance_lut.py formula."""
    denom = math.log(1.0 + a * lut_size)
    lut: list[int] = []
    for x in range(lut_size):
        numer = 255.0 * math.log(1.0 + a * x)
        d = max(0, min(255, int(round(numer / denom))))
        lut.append(d)
    return lut


def fit_log_param_a(target_lut: list[int]) -> tuple[float, list[int]]:
    """Grid + golden-section search for upstream distance_lut.py parameter `a`."""
    lut_size = len(target_lut)

    def rmse(a: float) -> float:
        denom = math.log(1.0 + a * lut_size)
        err2 = 0.0
        for x, y in enumerate(target_lut):
            pred = 255.0 * math.log(1.0 + a * x) / denom
            diff = pred - y
            err2 += diff * diff
        return math.sqrt(err2 / lut_size)

    best_a = 0.01
    best_err = float("inf")
    # Coarse log sweep from 1e-4 to 1.0
    for k in range(400):
        a = 10.0 ** (-4.0 + 4.0 * k / 399.0)
        e = rmse(a)
        if e < best_err:
            best_err = e
            best_a = a
    # Golden-section refinement
    lo, hi = best_a * 0.5, best_a * 2.0
    phi = (math.sqrt(5.0) - 1.0) / 2.0
    for _ in range(60):
        c1 = hi - phi * (hi - lo)
        c2 = lo + phi * (hi - lo)
        if rmse(c1) < rmse(c2):
            hi = c2
        else:
            lo = c1
    best_a = 0.5 * (lo + hi)
    return best_a, build_log_lut(best_a, lut_size)


def fit_geon_a(geon_lut: list[int]) -> float:
    a, _ = fit_log_param_a(geon_lut)
    return a


def evaluate_pure_curve(
    sw: dict[str, Any], lut: list[int]
) -> dict[str, Any]:
    """Compare pure LUT (no deadband) against a switch's true rational curve."""
    tmax = float(sw["firmware_max_travel_mm"])
    lut_size = len(lut)

    # Full-sweep error across all 1024 LUT entries
    abs_errs_mm: list[float] = []
    signed_errs_mm: list[float] = []
    abs_errs_d: list[float] = []
    worst_mm = (0.0, 0.0, 0.0)  # (signed_err_mm, u, true_mm)
    for i in range(lut_size):
        u = i / (lut_size - 1)
        true_mm = stock_raw_mm(sw, u)
        lut_mm = (lut[i] / 255.0) * tmax
        err_mm = lut_mm - true_mm
        err_d = lut[i] - (255.0 * true_mm / tmax)
        signed_errs_mm.append(err_mm)
        abs_errs_mm.append(abs(err_mm))
        abs_errs_d.append(abs(err_d))
        if abs(err_mm) > abs(worst_mm[0]):
            worst_mm = (err_mm, u, true_mm)

    rmse_mm = math.sqrt(sum(e * e for e in signed_errs_mm) / lut_size)
    rmse_d = math.sqrt(sum(e * e for e in abs_errs_d) / lut_size)

    milestones = MILESTONES_BASE + [tmax]
    rows: list[dict[str, Any]] = []
    for target_mm in milestones:
        u = stock_u_for_mm(sw, target_mm)
        idx = min(lut_size - 1, int(u * (lut_size - 1)))
        lut_d = lut[idx]
        true_d = 255.0 * (target_mm / tmax)
        lut_mm = (lut_d / 255.0) * tmax
        rows.append(
            {
                "true_mm": target_mm,
                "u_pct": 100.0 * u,
                "lut_idx": idx,
                "true_d": true_d,
                "lut_d": lut_d,
                "lut_mm": lut_mm,
                "err_d": lut_d - true_d,
                "err_mm": lut_mm - target_mm,
            }
        )

    return {
        "rmse_mm": rmse_mm,
        "rmse_d": rmse_d,
        "max_abs_err_mm": max(abs_errs_mm),
        "worst_signed_err_mm": worst_mm[0],
        "worst_u_pct": worst_mm[1] * 100.0,
        "worst_true_mm": worst_mm[2],
        "milestones": rows,
    }


def evaluate_end_to_end_actuation(
    sw: dict[str, Any],
    lut: list[int],
    span: int,
    rest_db: int,
    bot_db: int,
    setpoints_mm: list[float],
    gate_only: bool = False,
) -> dict[str, Any]:
    """
    Simulate actual firmware actuation:
    For a physical press sweeping delta_adc = 0..span, find the first delta_adc
    where libhmk_adc_to_distance >= mm_to_dist_for(setpoint_mm, tmax), and map
    that exact delta_adc back through the real 512 sensor curve to true physical mm.
    """
    tmax = float(sw["firmware_max_travel_mm"])
    cliff_mm = stock_raw_mm(sw, rest_db / span)
    first_nonzero_delta = None
    for d_adc in range(0, span + 1):
        if libhmk_adc_to_distance(lut, d_adc, span, rest_db, bot_db, gate_only=gate_only) > 0:
            first_nonzero_delta = d_adc
            break
    first_nonzero_mm = (
        stock_raw_mm(sw, first_nonzero_delta / span) if first_nonzero_delta is not None else tmax
    )
    bot_lock_mm = stock_raw_mm(sw, max(0, span - bot_db) / span)
    bot_lock_margin_mm = tmax - bot_lock_mm

    actuations: list[dict[str, Any]] = []
    for sp_mm in setpoints_mm:
        if sp_mm > tmax:
            continue
        target_d = max(1, mm_to_dist_for(sp_mm, tmax))
        trig_delta = span
        for d_adc in range(0, span + 1):
            if (
                libhmk_adc_to_distance(lut, d_adc, span, rest_db, bot_db, gate_only=gate_only)
                >= target_d
            ):
                trig_delta = d_adc
                break
        actual_mm = stock_raw_mm(sw, trig_delta / span)
        actuations.append(
            {
                "set_mm": sp_mm,
                "target_d": target_d,
                "trig_delta_adc": trig_delta,
                "actual_mm": actual_mm,
                "err_mm": actual_mm - sp_mm,
            }
        )

    return {
        "span": span,
        "rest_db": rest_db,
        "bot_db": bot_db,
        "gate_only": gate_only,
        "cliff_mm": cliff_mm,
        "first_nonzero_delta": first_nonzero_delta,
        "first_nonzero_mm": first_nonzero_mm,
        "bot_lock_mm": bot_lock_mm,
        "bot_lock_margin_mm": bot_lock_margin_mm,
        "actuations": actuations,
    }


def format_c_array(lut: list[int], comment: str) -> str:
    lines = [
        f"// {comment}",
        f"#define DISTANCE_LUT_SIZE {len(lut)}",
        "static const uint8_t distance_lut[] = {",
    ]
    for i in range(0, len(lut), 15):
        chunk = lut[i : i + 15]
        formatted = ", ".join(f"{v:3d}" for v in chunk)
        lines.append(f"    {formatted},")
    lines.append("};")
    return "\n".join(lines)


def print_report(
    switches: dict[int, dict[str, Any]],
    geon_lut: list[int],
    board_cfg: dict[str, int],
    candidates: dict[str, list[int]],
    geon_a: float,
    wanci_log_a: float,
) -> None:
    lut_size = len(geon_lut)
    rest_db_cur = board_cfg.get("MATRIX_REST_DEADBAND", 9)
    bot_db_cur = board_cfg.get("MATRIX_BOTTOM_DEADBAND", 40)

    print("=" * 88)
    print("MAD60 HE V2 (512 Hall Sensor) vs libhmk Upstream GEON distance_lut Analysis")
    print("=" * 88)
    print(f"distance.h LUT size   : {lut_size} entries (indices 0..{lut_size - 1})")
    print(f"Upstream GEON fit `a` : {geon_a:.6f} (in 255 * log(1 + a*x) / log(1 + a*{lut_size}))")
    print(f"Fitted Wanci log `a`  : {wanci_log_a:.6f} (for libhmk/tools/distance_lut.py)")
    print(f"Current config.h      : MATRIX_REST_DEADBAND={rest_db_cur}, MATRIX_BOTTOM_DEADBAND={bot_db_cur}")
    print()

    print("--- 1. Pure Curve Comparison: Current Upstream GEON LUT vs Factory 512 Curves ---")
    for sid in TARGET_SWITCH_IDS:
        sw = switches[sid]
        tmax = sw["firmware_max_travel_mm"]
        res = evaluate_pure_curve(sw, geon_lut)
        slope0 = stock_initial_slope_mm_per_u(sw)
        print(
            f"\nType {sid}: {sw['name_en']} ({tmax:.1f} mm) | B/N={sw['B']/sw['norm_scale']:.4f} "
            f"| initial slope={slope0:.2f} mm/full-span"
        )
        print(
            f"  GEON LUT -> RMSE={res['rmse_mm']:.3f} mm ({res['rmse_d']:.2f} d) | "
            f"Max error={res['worst_signed_err_mm']:+.3f} mm at true={res['worst_true_mm']:.2f} mm "
            f"(u={res['worst_u_pct']:.1f}%)"
        )
        print(
            f"  {'True mm':>7} {'ADC%':>6} {'Idx':>4} | {'True d':>6} {'GEON d':>6} {'GEON mm':>7} | {'Err d':>7} {'Err mm':>8}"
        )
        for row in res["milestones"]:
            print(
                f"  {row['true_mm']:7.2f} {row['u_pct']:5.1f}% {row['lut_idx']:4d} | "
                f"{row['true_d']:6.1f} {row['lut_d']:6d} {row['lut_mm']:7.2f} | "
                f"{row['err_d']:+7.1f} {row['err_mm']:+8.3f}"
            )

    print("\n--- 2. Candidate Fitted distance_lut[1024] Accuracy Comparison (Pure Curve) ---")
    header = f"{'Candidate LUT':<22} | " + " | ".join(
        f"Type {sid} RMSE / MaxErr" for sid in TARGET_SWITCH_IDS
    )
    print(header)
    print("-" * len(header))
    all_luts = {"GEON (current v2.05)": geon_lut, **candidates}
    for name, lut in all_luts.items():
        parts = []
        for sid in TARGET_SWITCH_IDS:
            r = evaluate_pure_curve(switches[sid], lut)
            parts.append(f"{r['rmse_mm']:.3f} / {r['worst_signed_err_mm']:+.3f}mm")
        print(f"{name:<22} | " + " | ".join(f"{p:<21}" for p in parts))

    print("\n--- 3. Milestone Comparison: GEON (v2.05) vs Board-Weighted MAD60 512 LUT ---")
    best_lut = candidates["weighted (54/5/2)"]
    for sid in TARGET_SWITCH_IDS:
        sw = switches[sid]
        r_g = evaluate_pure_curve(sw, geon_lut)
        r_m = evaluate_pure_curve(sw, best_lut)
        print(f"\nType {sid}: {sw['name_en']} ({sw['firmware_max_travel_mm']:.1f} mm)")
        print(
            f"  {'True mm':>7} {'ADC%':>6} | {'GEON mm':>7} {'GEON err':>9} | {'MAD60 mm':>8} {'MAD60 err':>9}"
        )
        for rg, rm in zip(r_g["milestones"], r_m["milestones"]):
            print(
                f"  {rg['true_mm']:7.2f} {rg['u_pct']:5.1f}% | "
                f"{rg['lut_mm']:7.2f} {rg['err_mm']:+8.3f}mm | "
                f"{rm['lut_mm']:8.2f} {rm['err_mm']:+8.3f}mm"
            )

    print("\n--- 4. Deadband Impact (MATRIX_REST_DEADBAND = 9 vs 6 vs 5, BOTTOM = 40) ---")
    print("Note: How much TRUE physical travel (mm) is consumed BEFORE distance > 0,")
    print("and what the current GEON LUT falsely assumes vs the real 512 Hall sensor:")
    print(
        f"  {'Switch':<18} {'Span':>4} {'DB':>2} | {'True Cliff':>10} {'GEON Implied':>12} | "
        f"{'1st d>0 (GEON)':>14} {'1st d>0 (MAD60)':>15} | {'BotLock Margin':>14}"
    )
    for sid in TARGET_SWITCH_IDS:
        sw = switches[sid]
        tmax = sw["firmware_max_travel_mm"]
        for span in TEST_SPANS:
            for db in TEST_REST_DEADBANDS:
                eg = evaluate_end_to_end_actuation(sw, geon_lut, span, db, bot_db_cur, [0.10])
                em = evaluate_end_to_end_actuation(sw, best_lut, span, db, bot_db_cur, [0.10])
                # What GEON LUT (without deadband) says db counts is worth:
                geon_idx = min(lut_size - 1, int((db / span) * (lut_size - 1)))
                geon_implied_mm = (geon_lut[geon_idx] / 255.0) * tmax
                print(
                    f"  T{sid} ({tmax:.1f}mm)       {span:4d} {db:2d} | "
                    f"{eg['cliff_mm']:8.3f}mm {geon_implied_mm:10.3f}mm | "
                    f"{eg['first_nonzero_mm']:12.3f}mm {em['first_nonzero_mm']:13.3f}mm | "
                    f"{em['bot_lock_margin_mm']:12.3f}mm"
                )

    print("\n--- 5. Real-World Actuation Accuracy (User Sets mm -> Actual Physical mm Trigger) ---")
    setpoints = [0.10, 0.20, 0.50, 1.00, 1.50, 2.00, 2.50, 3.00]
    typical_span = 1250
    for sid in TARGET_SWITCH_IDS:
        sw = switches[sid]
        tmax = sw["firmware_max_travel_mm"]
        print(f"\nType {sid}: {sw['name_en']} ({tmax:.1f} mm) @ typical span={typical_span} cnt, bot_db={bot_db_cur}")
        e_g9 = evaluate_end_to_end_actuation(sw, geon_lut, typical_span, 9, bot_db_cur, setpoints)
        e_m9 = evaluate_end_to_end_actuation(sw, best_lut, typical_span, 9, bot_db_cur, setpoints)
        e_m6 = evaluate_end_to_end_actuation(sw, best_lut, typical_span, 6, bot_db_cur, setpoints)
        e_m5 = evaluate_end_to_end_actuation(sw, best_lut, typical_span, 5, bot_db_cur, setpoints)
        e_m6g = evaluate_end_to_end_actuation(
            sw, best_lut, typical_span, 6, bot_db_cur, setpoints, gate_only=True
        )
        print(
            f"  {'Set mm':>6} | {'GEON+DB9':>16} | {'MAD60+DB9':>16} | {'MAD60+DB6':>16} | "
            f"{'MAD60+DB5':>16} | {'MAD60+DB6(gate)':>16}"
        )
        for a, b, c, d, e in zip(
            e_g9["actuations"],
            e_m9["actuations"],
            e_m6["actuations"],
            e_m5["actuations"],
            e_m6g["actuations"],
        ):
            print(
                f"  {a['set_mm']:6.2f} | "
                f"{a['actual_mm']:5.2f} ({a['err_mm']:+5.2f}mm) | "
                f"{b['actual_mm']:5.2f} ({b['err_mm']:+5.2f}mm) | "
                f"{c['actual_mm']:5.2f} ({c['err_mm']:+5.2f}mm) | "
                f"{d['actual_mm']:5.2f} ({d['err_mm']:+5.2f}mm) | "
                f"{e['actual_mm']:5.2f} ({e['err_mm']:+5.2f}mm)"
            )

    print("\n--- 6. Rapid Trigger Local Slope Accuracy (0.10 mm RT Setting Across Stroke) ---")
    for sid in TARGET_SWITCH_IDS:
        sw = switches[sid]
        rt_g = evaluate_rt_slope(sw, geon_lut, 0.10)
        rt_m = evaluate_rt_slope(sw, best_lut, 0.10)
        print(f"\nType {sid}: {sw['name_en']} ({sw['firmware_max_travel_mm']:.1f} mm) — target RT = 0.10 mm")
        print(f"  {'Depth':>6} | {'GEON actual RT':>16} | {'MAD60 actual RT':>16}")
        for rg, rm in zip(rt_g, rt_m):
            print(
                f"  {rg['depth_mm']:5.2f}m | "
                f"{rg['actual_rt_mm']:6.3f}mm ({rg['ratio']:4.2f}x) | "
                f"{rm['actual_rt_mm']:6.3f}mm ({rm['ratio']:4.2f}x)"
            )


def main() -> None:
    parser = argparse.ArgumentParser(
        description="Compare MAD60 HE V2 512 Hall curves against libhmk GEON distance_lut[1024]."
    )
    parser.add_argument(
        "--emit-c-header",
        choices=["wanci", "weighted", "minimax", "log-wanci", "jade", "amber"],
        help="Print a drop-in C distance_lut[1024] array for the chosen profile.",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Emit full quantitative analysis as JSON instead of formatted tables.",
    )
    args = parser.parse_args()

    switches = load_switch_curves(SWITCH_CURVES_PATH)
    lut_size, geon_lut = load_geon_lut(DISTANCE_H_PATH)
    board_cfg = load_board_config(CONFIG_H_PATH)

    wanci_lut = build_rational_lut(switches, lut_size, {4: 1.0})
    jade_lut = build_rational_lut(switches, lut_size, {3: 1.0})
    amber_lut = build_rational_lut(switches, lut_size, {5: 1.0})
    weighted_lut = build_rational_lut(switches, lut_size, BOARD_WEIGHTS)
    minimax_lut = build_minimax_lut(switches, lut_size, TARGET_SWITCH_IDS)
    geon_a = fit_geon_a(geon_lut)
    wanci_log_a, wanci_log_lut = fit_log_param_a(wanci_lut)

    candidates = {
        "wanci (Type 4)": wanci_lut,
        "weighted (54/5/2)": weighted_lut,
        "minimax (3/4/5)": minimax_lut,
        "log-fit (Wanci a)": wanci_log_lut,
    }

    if args.emit_c_header:
        mapping = {
            "wanci": (wanci_lut, "MAD60 HE V2 (512 Hall sensor) Type 4 Wanci factory curve"),
            "weighted": (
                weighted_lut,
                "MAD60 HE V2 (512 Hall sensor) board-weighted curve (54x Type 4 + 5x Type 5 + 2x Type 3)",
            ),
            "minimax": (minimax_lut, "MAD60 HE V2 (512 Hall sensor) minimax curve across Types 3/4/5"),
            "log-wanci": (
                wanci_log_lut,
                f"MAD60 HE V2 log-model fit to Type 4 Wanci (a = {wanci_log_a:.6f})",
            ),
            "jade": (jade_lut, "MAD60 HE V2 (512 Hall sensor) Type 3 Jade/Raptor curve"),
            "amber": (amber_lut, "MAD60 HE V2 (512 Hall sensor) Type 5 Amber 4.0mm curve"),
        }
        lut, comment = mapping[args.emit_c_header]
        print(format_c_array(lut, comment))
        return

    if args.json:
        payload = {
            "lut_size": lut_size,
            "geon_fit_a": geon_a,
            "wanci_log_fit_a": wanci_log_a,
            "board_config": board_cfg,
            "pure_curve": {
                name: {
                    str(sid): evaluate_pure_curve(switches[sid], lut) for sid in TARGET_SWITCH_IDS
                }
                for name, lut in {"geon": geon_lut, **candidates}.items()
            },
            "end_to_end_span1250": {
                f"db{db}": {
                    "geon": {
                        str(sid): evaluate_end_to_end_actuation(
                            switches[sid], geon_lut, 1250, db, board_cfg.get("MATRIX_BOTTOM_DEADBAND", 40), MILESTONES_BASE
                        )
                        for sid in TARGET_SWITCH_IDS
                    },
                    "weighted": {
                        str(sid): evaluate_end_to_end_actuation(
                            switches[sid], weighted_lut, 1250, db, board_cfg.get("MATRIX_BOTTOM_DEADBAND", 40), MILESTONES_BASE
                        )
                        for sid in TARGET_SWITCH_IDS
                    },
                }
                for db in TEST_REST_DEADBANDS
            },
            "fitted_luts": {
                "wanci": wanci_lut,
                "weighted": weighted_lut,
                "minimax": minimax_lut,
                "log_wanci": wanci_log_lut,
            },
        }
        print(json.dumps(payload, indent=2))
        return

    print_report(switches, geon_lut, board_cfg, candidates, geon_a, wanci_log_a)


if __name__ == "__main__":
    main()
