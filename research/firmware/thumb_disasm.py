#!/usr/bin/env python3
"""
Lightweight ARMv7E-M (Cortex-M4F) Thumb-1 / Thumb-2 / FPv4-SP disassembler for
static analysis of raw firmware images (no external dependencies required).
"""

from __future__ import annotations

import struct
from typing import Optional

REGS = [
    "r0", "r1", "r2", "r3", "r4", "r5", "r6", "r7",
    "r8", "r9", "r10", "r11", "r12", "sp", "lr", "pc",
]
CONDS = [
    "eq", "ne", "cs", "cc", "mi", "pl", "vs", "vc",
    "hi", "ls", "ge", "lt", "gt", "le", "al", "nv",
]


def sign_extend(val: int, bits: int) -> int:
    sign = 1 << (bits - 1)
    return (val & (sign - 1)) - (val & sign)


def reglist(mask: int) -> str:
    return "{" + ", ".join(REGS[i] for i in range(16) if mask & (1 << i)) + "}"


def thumb_expand_imm(i: int, imm3: int, imm8: int) -> int:
    imm12 = (i << 11) | (imm3 << 8) | imm8
    if (imm12 >> 10) == 0:
        op = (imm12 >> 8) & 3
        if op == 0:
            return imm8
        if op == 1:
            return (imm8 << 16) | imm8
        if op == 2:
            return (imm8 << 24) | (imm8 << 8)
        return (imm8 << 24) | (imm8 << 16) | (imm8 << 8) | imm8
    unrot = 0x80 | (imm8 & 0x7F)
    rot = (imm12 >> 7) & 0x1F
    return ((unrot >> rot) | (unrot << (32 - rot))) & 0xFFFFFFFF


class FirmwareImage:
    def __init__(self, data: bytes, base: int = 0x08010000):
        self.data = data
        self.base = base
        self.end = base + len(data)

    def read_u8(self, addr: int) -> Optional[int]:
        off = addr - self.base
        if 0 <= off < len(self.data):
            return self.data[off]
        return None

    def read_u16(self, addr: int) -> Optional[int]:
        off = addr - self.base
        if 0 <= off <= len(self.data) - 2:
            return struct.unpack_from("<H", self.data, off)[0]
        return None

    def read_u32(self, addr: int) -> Optional[int]:
        off = addr - self.base
        if 0 <= off <= len(self.data) - 4:
            return struct.unpack_from("<I", self.data, off)[0]
        return None

    def read_f32(self, addr: int) -> Optional[float]:
        off = addr - self.base
        if 0 <= off <= len(self.data) - 4:
            return struct.unpack_from("<f", self.data, off)[0]
        return None

    def read_f64(self, addr: int) -> Optional[float]:
        off = addr - self.base
        if 0 <= off <= len(self.data) - 8:
            return struct.unpack_from("<d", self.data, off)[0]
        return None

    def read_cstr(self, addr: int, maxlen: int = 64) -> Optional[str]:
        off = addr - self.base
        if not (0 <= off < len(self.data)):
            return None
        out = []
        for b in self.data[off : off + maxlen]:
            if b == 0:
                break
            if 0x20 <= b < 0x7F:
                out.append(chr(b))
            else:
                return None
        return "".join(out) if len(out) >= 3 else None

    def disasm_one(self, addr: int) -> tuple[int, str, str]:
        """Return (size_bytes, mnemonic_str, comment_str)."""
        hw1 = self.read_u16(addr)
        if hw1 is None:
            return 2, "<EOF>", ""

        # Check if 32-bit Thumb-2 instruction
        top5 = hw1 >> 11
        if top5 in (0x1D, 0x1E, 0x1F):
            hw2 = self.read_u16(addr + 2)
            if hw2 is None:
                return 2, f".short 0x{hw1:04X}", ""
            mnem, comment = self._disasm32(addr, hw1, hw2)
            return 4, mnem, comment

        mnem, comment = self._disasm16(addr, hw1)
        return 2, mnem, comment

    def _annotate_lit32(self, lit_addr: int) -> str:
        val = self.read_u32(lit_addr)
        if val is None:
            return f"[0x{lit_addr:08X}]"
        s = self.read_cstr(val) if self.base <= val < self.end else None
        if s:
            return f"=0x{val:08X} ({s!r})"
        return f"=0x{val:08X}"

    def _disasm16(self, addr: int, hw: int) -> tuple[str, str]:
        pc = addr + 4
        op = hw >> 10
        # Shift / Add / Sub / Mov / Cmp imm
        if (hw >> 14) == 0:
            sub = (hw >> 11) & 7
            rd = hw & 7
            rn = (hw >> 3) & 7
            imm5 = (hw >> 6) & 0x1F
            if sub == 0:
                return (f"movs {REGS[rd]}, {REGS[rn]}" if imm5 == 0 else f"lsls {REGS[rd]}, {REGS[rn]}, #{imm5}"), ""
            if sub == 1:
                return f"lsrs {REGS[rd]}, {REGS[rn]}, #{imm5 or 32}", ""
            if sub == 2:
                return f"asrs {REGS[rd]}, {REGS[rn]}, #{imm5 or 32}", ""
            if sub == 3:
                opc = (hw >> 9) & 3
                rm = (hw >> 6) & 7
                if opc == 0: return f"adds {REGS[rd]}, {REGS[rn]}, {REGS[rm]}", ""
                if opc == 1: return f"subs {REGS[rd]}, {REGS[rn]}, {REGS[rm]}", ""
                if opc == 2: return f"adds {REGS[rd]}, {REGS[rn]}, #{rm}", ""
                return f"subs {REGS[rd]}, {REGS[rn]}, #{rm}", ""
            rd8 = (hw >> 8) & 7
            imm8 = hw & 0xFF
            mnems = {4: "movs", 5: "cmp", 6: "adds", 7: "subs"}
            return f"{mnems[sub]} {REGS[rd8]}, #0x{imm8:X}", f"{imm8}"

        # Data-processing register (010000)
        if op == 0x10:
            alu = (hw >> 6) & 0xF
            rm = (hw >> 3) & 7
            rd = hw & 7
            names = [
                "ands", "eors", "lsls", "lsrs", "asrs", "adcs", "sbcs", "rors",
                "tst", "rsbs", "cmp", "cmn", "orrs", "muls", "bics", "mvns",
            ]
            if alu == 9:
                return f"rsbs {REGS[rd]}, {REGS[rm]}, #0", ""
            return f"{names[alu]} {REGS[rd]}, {REGS[rm]}", ""

        # Special data & branch exchange (010001)
        if op == 0x11:
            sub = (hw >> 8) & 3
            d = (hw >> 7) & 1
            rm = (hw >> 3) & 0xF
            rd = (d << 3) | (hw & 7)
            if sub == 0: return f"add {REGS[rd]}, {REGS[rm]}", ""
            if sub == 1: return f"cmp {REGS[rd]}, {REGS[rm]}", ""
            if sub == 2: return f"mov {REGS[rd]}, {REGS[rm]}", ""
            if d == 0: return f"bx {REGS[rm]}", ""
            return f"blx {REGS[rm]}", ""

        # LDR literal (01001)
        if (hw >> 11) == 0x09:
            rt = (hw >> 8) & 7
            imm = (hw & 0xFF) << 2
            lit = (pc & ~3) + imm
            return f"ldr {REGS[rt]}, [pc, #0x{imm:X}]", self._annotate_lit32(lit)

        # Load/store register offset (0101)
        if (hw >> 12) == 0x5:
            opc = (hw >> 9) & 7
            rm = (hw >> 6) & 7
            rn = (hw >> 3) & 7
            rt = hw & 7
            names = ["str", "strh", "strb", "ldrsb", "ldr", "ldrh", "ldrb", "ldrsh"]
            return f"{names[opc]} {REGS[rt]}, [{REGS[rn]}, {REGS[rm]}]", ""

        # Load/store word/byte imm (011x)
        if (hw >> 13) == 0x3:
            b = (hw >> 12) & 1
            l = (hw >> 11) & 1
            imm5 = (hw >> 6) & 0x1F
            rn = (hw >> 3) & 7
            rt = hw & 7
            scale = 1 if b else 4
            mn = ("ldr" if l else "str") + ("b" if b else "")
            return f"{mn} {REGS[rt]}, [{REGS[rn]}, #0x{imm5 * scale:X}]", ""

        # Load/store halfword imm (1000)
        if (hw >> 12) == 0x8:
            l = (hw >> 11) & 1
            imm5 = ((hw >> 6) & 0x1F) * 2
            rn = (hw >> 3) & 7
            rt = hw & 7
            return f"{'ldrh' if l else 'strh'} {REGS[rt]}, [{REGS[rn]}, #0x{imm5:X}]", ""

        # Load/store SP-relative (1001)
        if (hw >> 12) == 0x9:
            l = (hw >> 11) & 1
            rt = (hw >> 8) & 7
            imm = (hw & 0xFF) * 4
            return f"{'ldr' if l else 'str'} {REGS[rt]}, [sp, #0x{imm:X}]", ""

        # ADR / ADD SP (1010)
        if (hw >> 12) == 0xA:
            sp_flag = (hw >> 11) & 1
            rd = (hw >> 8) & 7
            imm = (hw & 0xFF) * 4
            if sp_flag:
                return f"add {REGS[rd]}, sp, #0x{imm:X}", ""
            target = (pc & ~3) + imm
            return f"adr {REGS[rd]}, #0x{imm:X}", f"=0x{target:08X}"

        # Misc 16-bit (1011)
        if (hw >> 12) == 0xB:
            if (hw & 0xFF80) == 0xB000:
                return f"add sp, #0x{(hw & 0x7F)*4:X}", ""
            if (hw & 0xFF80) == 0xB080:
                return f"sub sp, #0x{(hw & 0x7F)*4:X}", ""
            if (hw & 0xF500) == 0xB100:
                nz = (hw >> 11) & 1
                i = (hw >> 9) & 1
                imm5 = (hw >> 3) & 0x1F
                rn = hw & 7
                off = ((i << 5) | imm5) << 1
                return f"{'cbnz' if nz else 'cbz'} {REGS[rn]}, 0x{pc + off:08X}", ""
            if (hw & 0xFF00) == 0xB200:
                sub = (hw >> 6) & 3
                rn = (hw >> 3) & 7
                rd = hw & 7
                names = ["sxth", "sxtb", "uxth", "uxtb"]
                return f"{names[sub]} {REGS[rd]}, {REGS[rn]}", ""
            if (hw & 0xFE00) == 0xB400:
                mask = (hw & 0xFF) | (((hw >> 8) & 1) << 14)
                return f"push {reglist(mask)}", ""
            if (hw & 0xFE00) == 0xBC00:
                mask = (hw & 0xFF) | (((hw >> 8) & 1) << 15)
                return f"pop {reglist(mask)}", ""
            if (hw & 0xFF00) == 0xBA00:
                sub = (hw >> 6) & 3
                rn = (hw >> 3) & 7
                rd = hw & 7
                names = ["rev", "rev16", "unk", "revsh"]
                return f"{names[sub]} {REGS[rd]}, {REGS[rn]}", ""
            if (hw & 0xFF00) == 0xB600:
                if hw == 0xB672: return "cpsid i", ""
                if hw == 0xB662: return "cpsie i", ""
                if hw == 0xB673: return "cpsid if", ""
                if hw == 0xB663: return "cpsie if", ""
            if (hw & 0xFF00) == 0xBF00:
                if hw == 0xBF00: return "nop", ""
                if hw == 0xBF20: return "wfe", ""
                if hw == 0xBF30: return "wfi", ""
                if hw == 0xBF40: return "sev", ""
                firstcond = (hw >> 4) & 0xF
                mask = hw & 0xF
                if mask != 0:
                    fc0 = firstcond & 1
                    suffix = ""
                    # decode IT mask
                    bits = [(mask >> 3) & 1, (mask >> 2) & 1, (mask >> 1) & 1, mask & 1]
                    last1 = max(idx for idx, b in enumerate(bits) if b)
                    for b in bits[:last1]:
                        suffix += "t" if b == fc0 else "e"
                    return f"it{suffix} {CONDS[firstcond]}", ""
            if (hw & 0xFF00) == 0xBE00:
                return f"bkpt #0x{hw & 0xFF:X}", ""

        # LDM / STM (1100)
        if (hw >> 12) == 0xC:
            l = (hw >> 11) & 1
            rn = (hw >> 8) & 7
            mask = hw & 0xFF
            bang = "" if (l and (mask & (1 << rn))) else "!"
            return f"{'ldm' if l else 'stm'} {REGS[rn]}{bang}, {reglist(mask)}", ""

        # Conditional branch / SVC (1101)
        if (hw >> 12) == 0xD:
            cond = (hw >> 8) & 0xF
            if cond == 0xF:
                return f"svc #0x{hw & 0xFF:X}", ""
            if cond == 0xE:
                return f"udf #0x{hw & 0xFF:X}", ""
            off = sign_extend(hw & 0xFF, 8) << 1
            return f"b{CONDS[cond]} 0x{pc + off:08X}", ""

        # Unconditional branch (11100)
        if (hw >> 11) == 0x1C:
            off = sign_extend(hw & 0x7FF, 11) << 1
            return f"b 0x{pc + off:08X}", ""

        return f".short 0x{hw:04X}", ""

    def _disasm32(self, addr: int, hw1: int, hw2: int) -> tuple[str, str]:
        pc = addr + 4
        op1 = (hw1 >> 11) & 3
        op2 = (hw1 >> 4) & 0x7F
        op = (hw2 >> 15) & 1

        # Branches & misc control: op1 == 2, op == 1
        if op1 == 2 and op == 1:
            bop = (hw2 >> 12) & 7
            S = (hw1 >> 10) & 1
            J1 = (hw2 >> 13) & 1
            J2 = (hw2 >> 11) & 1
            if (bop & 5) == 5:  # BL
                I1 = 1 ^ (J1 ^ S)
                I2 = 1 ^ (J2 ^ S)
                imm25 = (S << 24) | (I1 << 23) | (I2 << 22) | ((hw1 & 0x3FF) << 12) | ((hw2 & 0x7FF) << 1)
                target = pc + sign_extend(imm25, 25)
                return f"bl 0x{target:08X}", ""
            if (bop & 5) == 1:  # B.W
                I1 = 1 ^ (J1 ^ S)
                I2 = 1 ^ (J2 ^ S)
                imm25 = (S << 24) | (I1 << 23) | (I2 << 22) | ((hw1 & 0x3FF) << 12) | ((hw2 & 0x7FF) << 1)
                target = pc + sign_extend(imm25, 25)
                return f"b.w 0x{target:08X}", ""
            if (bop & 5) == 0 and ((hw1 >> 6) & 0xF) < 0xE:  # B<cond>.W
                cond = (hw1 >> 6) & 0xF
                imm21 = (S << 20) | (J2 << 19) | (J1 << 18) | ((hw1 & 0x3F) << 12) | ((hw2 & 0x7FF) << 1)
                target = pc + sign_extend(imm21, 21)
                return f"b{CONDS[cond]}.w 0x{target:08X}", ""
            # MSR / MRS / DSB / DMB / ISB
            if (hw1 & 0xFFF0) == 0xF380:
                rn = hw1 & 0xF
                sysm = hw2 & 0xFF
                sysmap = {8: "msp", 9: "psp", 16: "primask", 17: "basepri", 20: "control"}
                return f"msr {sysmap.get(sysm, hex(sysm))}, {REGS[rn]}", ""
            if (hw1 & 0xFFFF) == 0xF3EF:
                rd = (hw2 >> 8) & 0xF
                sysm = hw2 & 0xFF
                sysmap = {8: "msp", 9: "psp", 16: "primask", 17: "basepri", 20: "control"}
                return f"mrs {REGS[rd]}, {sysmap.get(sysm, hex(sysm))}", ""
            if hw1 == 0xF3BF:
                if (hw2 & 0xFFF0) == 0x8F40: return "dsb sy", ""
                if (hw2 & 0xFFF0) == 0x8F50: return "dmb sy", ""
                if (hw2 & 0xFFF0) == 0x8F60: return "isb sy", ""

        # Data-processing (plain binary immediate): op1 == 2, op == 0, bit 9 of hw1 == 1
        if op1 == 2 and op == 0 and ((hw1 >> 9) & 1) == 1:
            sub = (hw1 >> 4) & 0x1F
            rn = hw1 & 0xF
            rd = (hw2 >> 8) & 0xF
            i = (hw1 >> 10) & 1
            imm3 = (hw2 >> 12) & 7
            imm8 = hw2 & 0xFF
            if sub in (0x04, 0x0C):  # MOVW / MOVT
                imm16 = (rn << 12) | (i << 11) | (imm3 << 8) | imm8
                return f"{'movt' if sub == 0x0C else 'movw'} {REGS[rd]}, #0x{imm16:04X}", f"{imm16}"
            if sub in (0x00, 0x0A):  # ADDW / SUBW
                imm12 = (i << 11) | (imm3 << 8) | imm8
                if rn == 15:
                    target = ((pc & ~3) + imm12) if sub == 0 else ((pc & ~3) - imm12)
                    return f"adr.w {REGS[rd]}, 0x{target:08X}", ""
                return f"{'addw' if sub == 0 else 'subw'} {REGS[rd]}, {REGS[rn]}, #0x{imm12:X}", f"{imm12}"
            if sub in (0x14, 0x1C):  # SBFX / UBFX
                lsb = (imm3 << 2) | ((hw2 >> 6) & 3)
                width = (hw2 & 0x1F) + 1
                return f"{'ubfx' if sub == 0x1C else 'sbfx'} {REGS[rd]}, {REGS[rn]}, #{lsb}, #{width}", ""
            if sub == 0x16:  # BFI / BFC
                lsb = (imm3 << 2) | ((hw2 >> 6) & 3)
                msb = hw2 & 0x1F
                w = msb - lsb + 1
                if rn == 15:
                    return f"bfc {REGS[rd]}, #{lsb}, #{w}", ""
                return f"bfi {REGS[rd]}, {REGS[rn]}, #{lsb}, #{w}", ""

        # Data-processing (modified immediate): op1 == 2, op == 0, bit 9 == 0
        if op1 == 2 and op == 0 and ((hw1 >> 9) & 1) == 0:
            sub = (hw1 >> 5) & 0xF
            s = (hw1 >> 4) & 1
            rn = hw1 & 0xF
            rd = (hw2 >> 8) & 0xF
            i = (hw1 >> 10) & 1
            imm3 = (hw2 >> 12) & 7
            imm8 = hw2 & 0xFF
            imm = thumb_expand_imm(i, imm3, imm8)
            ss = "s" if s else ""
            if sub == 0 and rd == 15 and s: return f"tst.w {REGS[rn]}, #0x{imm:X}", ""
            if sub == 2 and rn == 15: return f"mov{ss}.w {REGS[rd]}, #0x{imm:X}", f"{imm}"
            if sub == 3 and rn == 15: return f"mvn{ss}.w {REGS[rd]}, #0x{imm:X}", f"~0x{imm:X}"
            if sub == 8 and rd == 15 and s: return f"cmn.w {REGS[rn]}, #0x{imm:X}", f"{imm}"
            if sub == 13 and rd == 15 and s: return f"cmp.w {REGS[rn]}, #0x{imm:X}", f"{imm}"
            if sub == 4 and rd == 15 and s: return f"teq.w {REGS[rn]}, #0x{imm:X}", ""
            names = {
                0: "and", 1: "bic", 2: "orr", 3: "orn", 4: "eor",
                8: "add", 10: "adc", 11: "sbc", 13: "sub", 14: "rsb",
            }
            if sub in names:
                return f"{names[sub]}{ss}.w {REGS[rd]}, {REGS[rn]}, #0x{imm:X}", f"{imm}"

        # Load/Store multiple (op1 == 1, (op2 & 0x64) == 0x00)
        if op1 == 1 and (op2 & 0x64) == 0x00:
            opc = (hw1 >> 7) & 3
            w = (hw1 >> 5) & 1
            l = (hw1 >> 4) & 1
            rn = hw1 & 0xF
            if rn == 13 and w:
                if opc == 2 and l == 0:
                    return f"push.w {reglist(hw2)}", ""
                if opc == 1 and l == 1:
                    return f"pop.w {reglist(hw2)}", ""
            mn = ("ldm" if l else "stm") + ("db" if opc == 2 else "ia")
            return f"{mn}.w {REGS[rn]}{'!' if w else ''}, {reglist(hw2)}", ""

        # Load/store dual / exclusive / table branch (op1 == 1, (op2 & 0x64) == 0x04)
        if op1 == 1 and (op2 & 0x64) == 0x04:
            rn = hw1 & 0xF
            rt = (hw2 >> 12) & 0xF
            rt2 = (hw2 >> 8) & 0xF
            if (hw1 & 0xFFF0) == 0xE8D0 and (hw2 & 0x00E0) == 0x0000:
                rm = hw2 & 0xF
                h = (hw2 >> 4) & 1
                return f"{'tbh' if h else 'tbb'} [{REGS[rn]}, {REGS[rm]}{', lsl #1' if h else ''}]", ""
            # LDRD / STRD
            if (hw1 & 0xFE50) in (0xE840, 0xE850, 0xE940, 0xE950):
                p = (hw1 >> 8) & 1
                u = (hw1 >> 7) & 1
                w = (hw1 >> 5) & 1
                l = (hw1 >> 4) & 1
                imm = (hw2 & 0xFF) * 4
                sgn = "" if u else "-"
                mn = "ldrd" if l else "strd"
                if p:
                    return f"{mn} {REGS[rt]}, {REGS[rt2]}, [{REGS[rn]}, #{sgn}0x{imm:X}]{'!' if w else ''}", ""
                return f"{mn} {REGS[rt]}, {REGS[rt2]}, [{REGS[rn]}], #{sgn}0x{imm:X}", ""

        # Data-processing (shifted register): op1 == 1, (op2 & 0x60) == 0x20
        if op1 == 1 and (op2 & 0x60) == 0x20:
            sub = (hw1 >> 5) & 0xF
            s = (hw1 >> 4) & 1
            rn = hw1 & 0xF
            rd = (hw2 >> 8) & 0xF
            rm = hw2 & 0xF
            imm5 = (((hw2 >> 12) & 7) << 2) | ((hw2 >> 6) & 3)
            stype = (hw2 >> 4) & 3
            snames = ["lsl", "lsr", "asr", "ror"]
            sh = f", {snames[stype]} #{imm5}" if imm5 or stype else ""
            ss = "s" if s else ""
            if sub == 2 and rn == 15:
                if imm5 == 0 and stype == 0:
                    return f"mov{ss}.w {REGS[rd]}, {REGS[rm]}", ""
                return f"{snames[stype]}{ss}.w {REGS[rd]}, {REGS[rm]}, #{imm5}", ""
            if sub == 3 and rn == 15:
                return f"mvn{ss}.w {REGS[rd]}, {REGS[rm]}{sh}", ""
            if sub == 13 and rd == 15 and s:
                return f"cmp.w {REGS[rn]}, {REGS[rm]}{sh}", ""
            if sub == 0 and rd == 15 and s:
                return f"tst.w {REGS[rn]}, {REGS[rm]}{sh}", ""
            names = {
                0: "and", 1: "bic", 2: "orr", 3: "orn", 4: "eor",
                8: "add", 10: "adc", 11: "sbc", 13: "sub", 14: "rsb",
            }
            if sub in names:
                return f"{names[sub]}{ss}.w {REGS[rd]}, {REGS[rn]}, {REGS[rm]}{sh}", ""

        # Load/Store single data item (op1 == 3, (op2 & 0x60) == 0x00)
        if op1 == 3 and (op2 & 0x60) == 0x00:
            l = (hw1 >> 4) & 1
            size = (hw1 >> 5) & 3
            u_ext = (hw1 >> 7) & 1
            s_ext = (hw1 >> 8) & 1
            rn = hw1 & 0xF
            rt = (hw2 >> 12) & 0xF
            sz_mn = {0: "b", 1: "h", 2: ""}[size] if size in (0, 1, 2) else "?"
            mn = ("ldr" if l else "str") + ("s" if (l and s_ext) else "") + sz_mn + ".w"
            if rn == 15 and l:
                imm12 = hw2 & 0xFFF
                lit = ((pc & ~3) + imm12) if u_ext else ((pc & ~3) - imm12)
                return f"{mn} {REGS[rt]}, [pc, #{'+' if u_ext else '-'}0x{imm12:X}]", self._annotate_lit32(lit)
            if u_ext:  # 12-bit positive imm
                imm12 = hw2 & 0xFFF
                return f"{mn} {REGS[rt]}, [{REGS[rn]}, #0x{imm12:X}]", ""
            if (hw2 & 0x0FC0) == 0:  # register offset (bits 11:6 == 0)
                rm = hw2 & 0xF
                sh = (hw2 >> 4) & 3
                shs = f", lsl #{sh}" if sh else ""
                return f"{mn} {REGS[rt]}, [{REGS[rn]}, {REGS[rm]}{shs}]", ""
            # 8-bit imm with P/U/W
            p = (hw2 >> 10) & 1
            u = (hw2 >> 9) & 1
            w = (hw2 >> 8) & 1
            imm8 = hw2 & 0xFF
            sgn = "" if u else "-"
            if p:
                return f"{mn} {REGS[rt]}, [{REGS[rn]}, #{sgn}0x{imm8:X}]{'!' if w else ''}", ""
            return f"{mn} {REGS[rt]}, [{REGS[rn]}], #{sgn}0x{imm8:X}", ""

        # Data-processing register (op1 == 3, (op2 & 0x70) == 0x20): LSL/LSR/ASR/ROR reg, SXTH/UXTH/CLZ/etc.
        if op1 == 3 and (op2 & 0x70) == 0x20:
            sub = (hw1 >> 4) & 0xF
            rn = hw1 & 0xF
            rd = (hw2 >> 8) & 0xF
            rm = hw2 & 0xF
            op2_lo = (hw2 >> 4) & 0xF
            if op2_lo == 0 and sub in (0, 1, 2, 3, 4, 5, 6, 7):
                s = "s" if (sub & 1) else ""
                nm = ["lsl", "lsr", "asr", "ror"][sub >> 1]
                return f"{nm}{s}.w {REGS[rd]}, {REGS[rn]}, {REGS[rm]}", ""
            if rn == 15 and (op2_lo & 0xC) == 8:
                ext_map = {0: "sxth", 1: "uxth", 4: "sxtb", 5: "uxtb"}
                if sub in ext_map:
                    return f"{ext_map[sub]}.w {REGS[rd]}, {REGS[rm]}", ""
            if sub == 0xB and op2_lo == 0x8:
                return f"clz {REGS[rd]}, {REGS[rm]}", ""

        # Multiply / Divide (op1 == 3, (op2 & 0x70) == 0x30)
        if op1 == 3 and (op2 & 0x70) == 0x30:
            rn = hw1 & 0xF
            ra = (hw2 >> 12) & 0xF
            rd = (hw2 >> 8) & 0xF
            rm = hw2 & 0xF
            op1m = (hw1 >> 4) & 7
            op2m = (hw2 >> 4) & 0xF
            if (hw1 & 0xFF80) == 0xFB00:
                if op1m == 0 and op2m == 0:
                    if ra == 15:
                        return f"mul {REGS[rd]}, {REGS[rn]}, {REGS[rm]}", ""
                    return f"mla {REGS[rd]}, {REGS[rn]}, {REGS[rm]}, {REGS[ra]}", ""
                if op1m == 0 and op2m == 1:
                    return f"mls {REGS[rd]}, {REGS[rn]}, {REGS[rm]}, {REGS[ra]}", ""
            if (hw1 & 0xFFF0) == 0xFB90 and op2m == 0xF:
                return f"sdiv {REGS[rd]}, {REGS[rn]}, {REGS[rm]}", ""
            if (hw1 & 0xFFF0) == 0xFBB0 and op2m == 0xF:
                return f"udiv {REGS[rd]}, {REGS[rn]}, {REGS[rm]}", ""
            if (hw1 & 0xFFF0) == 0xFB80 and op2m == 0:
                return f"smull {REGS[ra]}, {REGS[rd]}, {REGS[rn]}, {REGS[rm]}", ""
            if (hw1 & 0xFFF0) == 0xFBA0 and op2m == 0:
                return f"umull {REGS[ra]}, {REGS[rd]}, {REGS[rn]}, {REGS[rm]}", ""

        # VFP / FPU instructions (0xEDxx / 0xECxx / 0xEExx)
        if (hw1 & 0xFE00) == 0xEC00:
            cp = (hw2 >> 8) & 0xF
            if cp in (0xA, 0xB):
                dbl = (cp == 0xB)
                p = (hw1 >> 8) & 1
                u = (hw1 >> 7) & 1
                d = (hw1 >> 6) & 1
                w = (hw1 >> 5) & 1
                l = (hw1 >> 4) & 1
                rn = hw1 & 0xF
                vd_hi = (hw2 >> 12) & 0xF
                imm = (hw2 & 0xFF) * 4
                vreg = f"d{(d << 4) | vd_hi}" if dbl else f"s{(vd_hi << 1) | d}"
                if p == 1 and w == 0:  # VLDR / VSTR
                    mn = "vldr" if l else "vstr"
                    if rn == 15 and l:
                        lit = ((pc & ~3) + imm) if u else ((pc & ~3) - imm)
                        if dbl:
                            fv = self.read_f64(lit)
                            c = f"={fv!r} (0x{lit:08X})"
                        else:
                            fv = self.read_f32(lit)
                            c = f"={fv!r} (0x{lit:08X})"
                        return f"{mn} {vreg}, [pc, #{'+' if u else '-'}0x{imm:X}]", c
                    return f"{mn} {vreg}, [{REGS[rn]}, #{'' if u else '-'}0x{imm:X}]", ""
                if (hw1 & 0xFFE0) == 0xEC40:  # VMOV 2-reg <-> D
                    rt = vd_hi
                    rt2 = rn
                    dm = (((hw2 >> 5) & 1) << 4) | (hw2 & 0xF)
                    if l:
                        return f"vmov {REGS[rt]}, {REGS[rt2]}, d{dm}", ""
                    return f"vmov d{dm}, {REGS[rt]}, {REGS[rt2]}", ""
                if (hw1 & 0xFE10) == 0xEC00 or (hw1 & 0xFE10) == 0xEC10:
                    # VPUSH / VPOP
                    if rn == 13 and w:
                        cnt = (hw2 & 0xFF) // (2 if dbl else 1)
                        return f"{'vpop' if l else 'vpush'} {{{vreg}..+{cnt}}}", ""

        if (hw1 & 0xFF00) == 0xEE00:
            cp = (hw2 >> 8) & 0xF
            if cp in (0xA, 0xB):
                dbl = (cp == 0xB)
                D = (hw1 >> 6) & 1
                vd4 = (hw2 >> 12) & 0xF
                vn4 = hw1 & 0xF
                vm4 = hw2 & 0xF
                N = (hw2 >> 7) & 1
                M = (hw2 >> 5) & 1
                def vr(r4, bit):
                    return f"d{(bit << 4) | r4}" if dbl else f"s{(r4 << 1) | bit}"
                opc1 = (hw1 >> 4) & 0xF
                opc2 = (hw2 >> 4) & 0xF
                if (hw2 & 0x10) == 0:  # VFP data processing
                    vd = vr(vd4, D); vn = vr(vn4, N); vm = vr(vm4, M)
                    sz = ".f64" if dbl else ".f32"
                    if (opc1 & 0xB) == 0x3 and (opc2 & 0x4) == 0: return f"vadd{sz} {vd}, {vn}, {vm}", ""
                    if (opc1 & 0xB) == 0x3 and (opc2 & 0x4) == 4: return f"vsub{sz} {vd}, {vn}, {vm}", ""
                    if (opc1 & 0xB) == 0x2 and (opc2 & 0x4) == 0: return f"vmul{sz} {vd}, {vn}, {vm}", ""
                    if (opc1 & 0xB) == 0x8 and (opc2 & 0x4) == 0: return f"vdiv{sz} {vd}, {vn}, {vm}", ""
                    if (opc1 & 0xB) == 0x0 and (opc2 & 0x4) == 0: return f"vmla{sz} {vd}, {vn}, {vm}", ""
                    if (opc1 & 0xB) == 0xB:
                        if vn4 == 0 and (opc2 & 0x4) == 4: return f"vmov{sz} {vd}, {vm}", ""
                        if vn4 == 0 and (opc2 & 0x4) == 4: return f"vabs{sz} {vd}, {vm}", ""
                        if vn4 == 1 and (opc2 & 0x4) == 4: return f"vneg{sz} {vd}, {vm}", ""
                        if vn4 in (4, 5): return f"vcmp{sz} {vd}, {vm if vn4 == 4 else '#0.0'}", ""
                        if vn4 == 8: return f"vcvt{sz}.{'s32' if N else 'u32'} {vd}, s{(vm4<<1)|M}", ""
                        if vn4 in (0xC, 0xD): return f"vcvt.{'s32' if vn4==0xD else 'u32'}{sz} s{(vd4<<1)|D}, {vm}", ""
                        if vn4 == 7: return f"vcvt.{'f32.f64' if dbl else 'f64.f32'} {f's{(vd4<<1)|D}' if dbl else f'd{(D<<4)|vd4}'}, {vm}", ""
                else:  # VMOV core <-> single / VMRS
                    if hw1 == 0xEEF1 and (hw2 & 0x0FFF) == 0x0A10:
                        rt = (hw2 >> 12) & 0xF
                        return f"vmrs {'APSR_nzcv' if rt == 15 else REGS[rt]}, fpscr", ""
                    if (hw1 & 0xFFE0) == 0xEE00 and (hw2 & 0x0F5F) == 0x0A10:
                        l = (hw1 >> 4) & 1
                        sn = (vn4 << 1) | N
                        if l: return f"vmov {REGS[vd4]}, s{sn}", ""
                        return f"vmov s{sn}, {REGS[vd4]}", ""

        return f".word 0x{hw1:04X}_{hw2:04X}", ""

    def disasm_range(self, start: int, end: int) -> list[str]:
        addr = start & ~1
        lines = []
        while addr < end:
            sz, mnem, comment = self.disasm_one(addr)
            raw = (
                f"{self.read_u16(addr):04X}     "
                if sz == 2
                else f"{self.read_u16(addr):04X} {self.read_u16(addr+2):04X}"
            )
            cstr = f"  ; {comment}" if comment else ""
            lines.append(f"0x{addr:08X}: {raw}  {mnem}{cstr}")
            addr += sz
        return lines


if __name__ == "__main__":
    import sys
    from pathlib import Path
    if len(sys.argv) < 3:
        print("Usage: thumb_disasm.py <bin> <start_hex> [length_hex]")
        raise SystemExit(1)
    img = FirmwareImage(Path(sys.argv[1]).read_bytes(), 0x08010000)
    st = int(sys.argv[2], 0)
    ln = int(sys.argv[3], 0) if len(sys.argv) > 3 else 0x100
    for line in img.disasm_range(st, st + ln):
        print(line)
