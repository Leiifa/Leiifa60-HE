//! MAD60 HE V2 configuration protocol.
//!
//! Standard VIA commands (protocol 9) plus the vendor "custom" channel
//! (`0x02/0x03, 0x96, sub-command, ...`). Layouts were derived from the
//! official web driver and verified against the keyboard.
//! Distances are big-endian u16 in units of 0.01 mm.

use crate::device::{Keyboard, REPORT_LEN, Report};
use anyhow::{Result, bail, ensure};
use std::{thread::sleep, time::Duration};

pub const ROWS: usize = 5;
pub const COLS: usize = 14;
pub const KEYS: usize = ROWS * COLS;

// VIA command IDs
pub const VIA_PROTOCOL_VERSION: u8 = 0x01;
pub const VIA_GET: u8 = 0x02;
pub const VIA_SET: u8 = 0x03;
pub const VIA_GET_KEYCODE: u8 = 0x04;
pub const VIA_SET_KEYCODE: u8 = 0x05;
pub const VIA_EEPROM_RESET: u8 = 0x0A;
pub const VIA_BOOTLOADER_JUMP: u8 = 0x0B;
pub const VIA_LAYER_COUNT: u8 = 0x11;

// Vendor channel
pub const CUSTOM_ID: u8 = 0x96;
pub const IAP_ID: u8 = 0x98; // firmware-update channel: never used by this tool
mod sub {
    pub const VERSION: u8 = 0x00;
    pub const ONE_ACTUATION: u8 = 0x03;
    pub const ONE_RT: u8 = 0x07;
    pub const DEADZONE: u8 = 0x0B;
    pub const BUF_ACTUATION: u8 = 0x0D;
    pub const BUF_RT: u8 = 0x0E;
    pub const SWITCH_TYPE: u8 = 0x10;
    pub const RESET_ALL: u8 = 0x15;
    pub const CAL_START: u8 = 0x18;
    pub const CAL_FINISH: u8 = 0x19;
    pub const LIVE_STATUS: u8 = 0x1C;
    pub const CAL_STATUS: u8 = 0x1F;
}
pub const SUB_RESET_ALL: u8 = sub::RESET_ALL;

// switch-type sub-fields
const ST_START_CFG: u8 = 1;
const ST_SAVE_CFG: u8 = 2;
const ST_GET_BUFFER: u8 = 4;
const ST_SET_KEY: u8 = 5;
const ST_SET_ALL: u8 = 7;

// flash operations for buffered writes
const FLASH_NORMAL: u8 = 0;
const FLASH_ERASE: u8 = 1;
const FLASH_WRITE: u8 = 2;

pub fn mm_to_raw(mm: f32) -> u16 {
    (mm * 100.0).round() as u16
}
pub fn raw_to_mm(raw: u16) -> f32 {
    raw as f32 / 100.0
}
pub fn be16(r: &Report, i: usize) -> u16 {
    u16::from_be_bytes([r[i], r[i + 1]])
}
pub fn key_index(row: usize, col: usize) -> usize {
    row * COLS + col
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Rt {
    pub on: bool,
    pub press: f32,
    pub release: f32,
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Deadzone {
    pub top: f32,
    pub bottom: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct LiveKey {
    pub adc: u16,
    pub depth: f32,
    pub status: u8,
}

pub fn custom(kb: &mut Keyboard, get: bool, sub: u8, rest: &[u8]) -> Result<Report> {
    let mut req = vec![if get { VIA_GET } else { VIA_SET }, CUSTOM_ID, sub];
    req.extend_from_slice(rest);
    kb.xfer(&req)
}

fn validate_buffer_read_geometry(per_packet: usize, width: usize) -> Result<usize> {
    ensure!(
        per_packet > 0 && width > 0,
        "invalid buffer_read geometry (per_packet={per_packet}, width={width})"
    );
    let chunk_bytes = per_packet
        .checked_mul(width)
        .ok_or_else(|| anyhow::anyhow!("buffer_read chunk size overflow"))?;
    ensure!(
        chunk_bytes <= REPORT_LEN - 8,
        "buffer_read chunk size {chunk_bytes} exceeds report payload limit {}",
        REPORT_LEN - 8
    );
    Ok(chunk_bytes)
}

fn validate_buffer_write_geometry(per_packet: usize, width: usize, data_len: usize) -> Result<usize> {
    ensure!(
        per_packet > 0 && width > 0,
        "invalid buffer_write geometry (per_packet={per_packet}, width={width})"
    );
    ensure!(data_len > 0, "buffer_write called with empty payload");
    let chunk_bytes = per_packet
        .checked_mul(width)
        .ok_or_else(|| anyhow::anyhow!("buffer_write chunk size overflow"))?;
    // Write header occupies 9 bytes: [VIA_SET, CUSTOM_ID, sub, 0, 0, off_hi, off_lo, size, op].
    ensure!(
        chunk_bytes <= REPORT_LEN - 9,
        "buffer_write chunk size {chunk_bytes} exceeds report payload limit {}",
        REPORT_LEN - 9
    );
    Ok(chunk_bytes)
}

/// Buffered reads share one layout: offset u16 @5, size @7, data from @8.
pub fn buffer_read(kb: &mut Keyboard, sub: u8, per_packet: usize, width: usize) -> Result<Vec<u8>> {
    validate_buffer_read_geometry(per_packet, width)?;
    let mut out = Vec::with_capacity(KEYS * width);
    let mut off = 0;
    while off < KEYS {
        let n = per_packet.min(KEYS - off);
        let o = (off as u16).to_be_bytes();
        let r = custom(kb, true, sub, &[0, 0, o[0], o[1], n as u8])?;
        out.extend_from_slice(&r[8..8 + n * width]);
        off += n;
    }
    Ok(out)
}

/// Buffered writes: offset u16 @5, size @7, flash op @8, data from @9.
/// First packet erases, last packet commits, exactly like the official driver.
pub fn buffer_write(kb: &mut Keyboard, sub: u8, per_packet: usize, width: usize, data: &[u8]) -> Result<()> {
    let chunk_bytes = validate_buffer_write_geometry(per_packet, width, data.len())?;
    let chunks: Vec<&[u8]> = data.chunks(chunk_bytes).collect();
    if chunks.len() == 1 {
        let o = 0u16.to_be_bytes();
        for op in [FLASH_ERASE, FLASH_WRITE] {
            let mut rest = vec![0, 0, o[0], o[1], per_packet as u8, op];
            rest.extend_from_slice(chunks[0]);
            custom(kb, false, sub, &rest)?;
            sleep(Duration::from_millis(200));
        }
        return Ok(());
    }
    let last = chunks.len() - 1;
    for (i, chunk) in chunks.iter().enumerate() {
        let op = if i == last { FLASH_WRITE } else if i == 0 { FLASH_ERASE } else { FLASH_NORMAL };
        let o = ((i * per_packet) as u16).to_be_bytes();
        let mut rest = vec![0, 0, o[0], o[1], per_packet as u8, op];
        rest.extend_from_slice(chunk);
        custom(kb, false, sub, &rest)?;
        if i == 0 || i == last {
            sleep(Duration::from_millis(200));
        }
    }
    Ok(())
}

// ---------- VIA ----------

pub fn via_protocol(kb: &mut Keyboard) -> Result<u16> {
    Ok(be16(&kb.xfer(&[VIA_PROTOCOL_VERSION])?, 1))
}
pub fn uptime_ms(kb: &mut Keyboard) -> Result<u32> {
    let r = kb.xfer(&[VIA_GET, 0x01])?;
    Ok(u32::from_be_bytes([r[2], r[3], r[4], r[5]]))
}
pub fn layer_count(kb: &mut Keyboard) -> Result<u8> {
    Ok(kb.xfer(&[VIA_LAYER_COUNT])?[1])
}
pub fn get_keycode(kb: &mut Keyboard, layer: u8, row: u8, col: u8) -> Result<u16> {
    Ok(be16(&kb.xfer(&[VIA_GET_KEYCODE, layer, row, col])?, 4))
}
pub fn set_keycode(kb: &mut Keyboard, layer: u8, row: u8, col: u8, code: u16) -> Result<()> {
    let c = code.to_be_bytes();
    kb.xfer(&[VIA_SET_KEYCODE, layer, row, col, c[0], c[1]])?;
    Ok(())
}

// ---------- Hall-effect settings ----------

pub fn he_version(kb: &mut Keyboard) -> Result<String> {
    let r = custom(kb, true, sub::VERSION, &[])?;
    Ok(format!("{:x}.{:02x}", r[5], r[6]))
}

pub fn get_actuation(kb: &mut Keyboard, row: u8, col: u8) -> Result<f32> {
    Ok(raw_to_mm(be16(&custom(kb, true, sub::ONE_ACTUATION, &[row, col])?, 5)))
}
pub fn set_actuation(kb: &mut Keyboard, row: u8, col: u8, mm: f32) -> Result<()> {
    let v = mm_to_raw(mm).to_be_bytes();
    custom(kb, false, sub::ONE_ACTUATION, &[row, col, v[0], v[1]])?;
    Ok(())
}
pub fn get_actuation_all(kb: &mut Keyboard) -> Result<Vec<f32>> {
    let d = buffer_read(kb, sub::BUF_ACTUATION, 12, 2)?;
    Ok(d.chunks(2).map(|c| raw_to_mm(u16::from_be_bytes([c[0], c[1]]))).collect())
}
pub fn set_actuation_all(kb: &mut Keyboard, mm: &[f32]) -> Result<()> {
    if mm.len() != KEYS {
        bail!("expected {KEYS} actuation values");
    }
    let data: Vec<u8> = mm.iter().flat_map(|&v| mm_to_raw(v).to_be_bytes()).collect();
    buffer_write(kb, sub::BUF_ACTUATION, 11, 2, &data)
}

fn parse_rt(b: &[u8]) -> Rt {
    Rt {
        on: b[0] != 0,
        release: raw_to_mm(u16::from_be_bytes([b[1], b[2]])),
        press: raw_to_mm(u16::from_be_bytes([b[3], b[4]])),
    }
}
fn encode_rt(rt: &Rt) -> [u8; 5] {
    let r = mm_to_raw(rt.release).to_be_bytes();
    let p = mm_to_raw(rt.press).to_be_bytes();
    [rt.on as u8, r[0], r[1], p[0], p[1]]
}
pub fn get_rt(kb: &mut Keyboard, row: u8, col: u8) -> Result<Rt> {
    let r = custom(kb, true, sub::ONE_RT, &[row, col])?;
    Ok(parse_rt(&r[5..10]))
}
pub fn set_rt(kb: &mut Keyboard, row: u8, col: u8, rt: &Rt) -> Result<()> {
    let mut rest = vec![row, col];
    rest.extend_from_slice(&encode_rt(rt));
    custom(kb, false, sub::ONE_RT, &rest)?;
    Ok(())
}
pub fn get_rt_all(kb: &mut Keyboard) -> Result<Vec<Rt>> {
    Ok(buffer_read(kb, sub::BUF_RT, 4, 5)?.chunks(5).map(parse_rt).collect())
}
pub fn set_rt_all(kb: &mut Keyboard, rts: &[Rt]) -> Result<()> {
    if rts.len() != KEYS {
        bail!("expected {KEYS} rapid-trigger entries");
    }
    let data: Vec<u8> = rts.iter().flat_map(encode_rt).collect();
    buffer_write(kb, sub::BUF_RT, 4, 5, &data)
}

pub fn get_deadzone(kb: &mut Keyboard) -> Result<Deadzone> {
    let r = custom(kb, true, sub::DEADZONE, &[])?;
    Ok(Deadzone { top: raw_to_mm(be16(&r, 3)), bottom: raw_to_mm(be16(&r, 5)) })
}
pub fn set_deadzone(kb: &mut Keyboard, dz: &Deadzone) -> Result<()> {
    let t = mm_to_raw(dz.top).to_be_bytes();
    let b = mm_to_raw(dz.bottom).to_be_bytes();
    custom(kb, false, sub::DEADZONE, &[t[0], t[1], b[0], b[1]])?;
    Ok(())
}

pub fn get_switch_types(kb: &mut Keyboard) -> Result<Vec<u8>> {
    // layout differs from the other buffers: sub-field @5, offset @6, size @8, data @9
    let mut out = Vec::with_capacity(KEYS);
    let mut off = 0;
    while off < KEYS {
        let n = 23.min(KEYS - off);
        let o = (off as u16).to_be_bytes();
        let r = custom(kb, true, sub::SWITCH_TYPE, &[0, 0, ST_GET_BUFFER, o[0], o[1], n as u8])?;
        out.extend_from_slice(&r[9..9 + n]);
        off += n;
    }
    Ok(out)
}
/// Switch-type writes only stick inside a config session on HE 1.01:
/// outside one the keyboard answers status 0x02 at byte 7 and keeps the old
/// type. Session = START_CFG (sent as a GET, sub-field 1) → set → SAVE_CFG
/// (sub-field 2). Verified on hardware 2026-12-01 (B and C set to type 5).
fn switch_type_session(kb: &mut Keyboard, sets: &[[u8; 4]]) -> Result<()> {
    custom(kb, true, sub::SWITCH_TYPE, &[0, 0, ST_START_CFG])?;
    let mut result = Ok(());
    for s in sets {
        let r = custom(kb, false, sub::SWITCH_TYPE, s)?;
        if r[7] != 0 && result.is_ok() {
            result = Err(anyhow::anyhow!("keyboard refused switch type {} (status {:#04x})", s[3], r[7]));
        }
    }
    // always close the session, even after a refusal
    custom(kb, false, sub::SWITCH_TYPE, &[0, 0, ST_SAVE_CFG])?;
    result
}
/// Set several keys' switch types in one session (one flash save).
pub fn set_switch_types(kb: &mut Keyboard, keys: &[(u8, u8, u8)]) -> Result<()> {
    for &(_, _, t) in keys {
        crate::switches::check_writable(t)?;
    }
    let sets: Vec<[u8; 4]> = keys.iter().map(|&(r, c, t)| [r, c, ST_SET_KEY, t]).collect();
    switch_type_session(kb, &sets)
}
pub fn set_switch_type(kb: &mut Keyboard, row: u8, col: u8, t: u8) -> Result<()> {
    set_switch_types(kb, &[(row, col, t)])
}
/// Sets all 70 matrix positions, including the 9 empty ones.
pub fn set_switch_type_all(kb: &mut Keyboard, t: u8) -> Result<()> {
    crate::switches::check_writable(t)?;
    switch_type_session(kb, &[[0, 0, ST_SET_ALL, t]])
}

pub fn calibration_start(kb: &mut Keyboard) -> Result<()> {
    custom(kb, false, sub::CAL_START, &[])?;
    Ok(())
}
pub fn calibration_finish(kb: &mut Keyboard) -> Result<()> {
    custom(kb, false, sub::CAL_FINISH, &[])?;
    sleep(Duration::from_millis(500));
    Ok(())
}
pub fn calibration_status(kb: &mut Keyboard) -> Result<Vec<u8>> {
    buffer_read(kb, sub::CAL_STATUS, 24, 1)
}

/// Live sensor reading for every key: raw ADC, depth in mm, status byte.
pub fn live(kb: &mut Keyboard) -> Result<Vec<LiveKey>> {
    Ok(buffer_read(kb, sub::LIVE_STATUS, 4, 5)?
        .chunks(5)
        .map(|c| LiveKey {
            adc: u16::from_be_bytes([c[0], c[1]]),
            depth: raw_to_mm(u16::from_be_bytes([c[2], c[3]])),
            status: c[4],
        })
        .collect())
}

/// Refuse requests that can wipe settings, reflash, or brick-until-replug.
pub fn check_raw_safety(req: &[u8]) -> Result<()> {
    match req {
        [VIA_EEPROM_RESET, ..] => bail!("0x0A (EEPROM reset) is blocked"),
        [VIA_BOOTLOADER_JUMP, ..] => bail!("0x0B (bootloader jump) is blocked"),
        // Real DuckBread bootloader/DFU/reset commands start with `96 96 96 <op>`
        // (0x98 = IAP bootloader, 0x96 = AT32 ROM USB DFU, 0x97 = wipe + reset)
        // and unconditionally erase QMK EEPROM + all EasyFlash settings first.
        [CUSTOM_ID, CUSTOM_ID, CUSTOM_ID, op, ..] => bail!(
            "96 96 96 {op:02X} (bootloader/DFU/reset — wipes all settings first) is blocked"
        ),
        [CUSTOM_ID, CUSTOM_ID, CUSTOM_ID] => bail!("96 96 96 (bootloader/DFU command prefix) is blocked"),
        [_, IAP_ID, ..] => bail!("0x98 (firmware update channel) is blocked"),
        [VIA_SET, CUSTOM_ID, SUB_RESET_ALL, ..] => bail!("custom 0x15 (factory reset) is blocked"),
        // Undocumented factory QC / RGB test mode (`03 96 96`): overwrites calibration to rest=2100/bottom=1200.
        [VIA_SET | VIA_GET, CUSTOM_ID, CUSTOM_ID, ..] => {
            bail!("custom 0x96 (factory QC/RGB test mode — overwrites calibration) is blocked")
        }
        [0x06, ..] => bail!("0x06 (reset whole keymap) is blocked; use `madctl keymap reset` per key"),
        _ => Ok(()),
    }
}

/// True for requests known to only read. Note: a few vendor "get" requests
/// have side effects (switch-type sub-field 1 opens a config session), so
/// only the sub-commands the web app reads on load are listed.
pub fn is_read_request(req: &[u8]) -> bool {
    match req {
        // VIA: protocol, get value, get keycode, lighting get, macro count/size/buffer, layer count, keymap buffer
        [0x01 | 0x04 | 0x08 | 0x0C | 0x0D | 0x0E | 0x11 | 0x12, ..] => true,
        [VIA_GET, CUSTOM_ID, sub, rest @ ..] => match *sub {
            sub::SWITCH_TYPE => matches!(rest, [_, _, 3 | 4, ..]),
            0x00 | 0x03 | 0x07 | 0x0B | 0x0D | 0x0E | 0x0F | 0x11 | 0x13 | 0x1C | 0x1D | 0x1E | 0x1F | 0x20 | 0x21
            | 0x24 => true,
            _ => false,
        },
        [VIA_GET, 0x01..=0x03, ..] => true, // uptime, layout options, matrix state
        [0xFE, 0x0D, 0x01, ..] => true,            // Vial tap-dance get
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_safety_blocks_destructive_bootloader_dfu_and_qc_commands() {
        for blocked in [
            &[0x0A][..],
            &[0x0B][..],
            &[0x06][..],
            &[0x03, 0x98, 0x00][..],
            &[0x03, 0x96, 0x15][..],
            &[0x96, 0x96, 0x96, 0x98][..], // DuckBread IAP bootloader (wipes settings)
            &[0x96, 0x96, 0x96, 0x96][..], // AT32 ROM USB DFU jump (wipes settings)
            &[0x96, 0x96, 0x96, 0x97][..], // Wipe settings + NVIC_SystemReset
            &[0x96, 0x96, 0x96][..],
            &[0x03, 0x96, 0x96][..], // Factory QC/RGB test mode (overwrites calibration)
            &[0x02, 0x96, 0x96][..],
        ] {
            assert!(check_raw_safety(blocked).is_err(), "expected {blocked:02X?} to be blocked");
        }

        // Legitimate VIA and vendor 0x96 commands stay allowed.
        for allowed in [
            &[0x01][..],
            &[0x02, 0x96, 0x00][..],
            &[0x03, 0x96, 0x03, 0x02, 0x01, 0x00, 0x96][..],
            &[0x03, 0x96, 0x10, 0x00, 0x00, 0x02][..],
            &[0x08, 0x41][..],
            &[0xFE, 0x0D, 0x01, 0x00][..],
        ] {
            assert!(check_raw_safety(allowed).is_ok(), "expected {allowed:02X?} to be allowed");
        }
    }

    #[test]
    fn buffer_geometry_bounds_are_enforced() {
        // Valid stock protocol geometries
        assert_eq!(validate_buffer_read_geometry(12, 2).unwrap(), 24);
        assert_eq!(validate_buffer_read_geometry(4, 5).unwrap(), 20);
        assert_eq!(validate_buffer_read_geometry(24, 1).unwrap(), 24);
        assert_eq!(validate_buffer_write_geometry(11, 2, 140).unwrap(), 22);
        assert_eq!(validate_buffer_write_geometry(4, 5, 350).unwrap(), 20);

        // Reject zero / overflow / oversized packets
        assert!(validate_buffer_read_geometry(0, 2).is_err());
        assert!(validate_buffer_read_geometry(12, 0).is_err());
        assert!(validate_buffer_read_geometry(13, 2).is_err());
        assert!(validate_buffer_read_geometry(usize::MAX, 2).is_err());

        assert!(validate_buffer_write_geometry(0, 2, 10).is_err());
        assert!(validate_buffer_write_geometry(11, 2, 0).is_err());
        assert!(validate_buffer_write_geometry(12, 2, 140).is_err());
        assert!(validate_buffer_write_geometry(usize::MAX, 2, 10).is_err());
    }
}
