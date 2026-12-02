//! Live-reading helpers for the Switch Selector page (no UI code, no packets).
//!
//! * [`SwingMeter`] watches live readings and flags keys whose sensor swing
//!   looks like a longer switch than their type says ("check it"). It never
//!   picks a type: the readings overlap between switch models.
//! * [`CalProgress`] counts which keys were pressed fully during calibration,
//!   the same way the CLI and the old window do (deepest press past 0.5 mm).

use crate::proto::{KEYS, LiveKey};
use crate::switches;
use std::collections::BTreeSet;

/// A key counts as "pressed fully" during calibration once its deepest press
/// passes this (same as `madctl calibrate` and the old window).
pub const CAL_PRESSED_MM: f32 = 0.5;
/// A key is "at rest" below this depth.
const REST_MM: f32 = 0.05;
/// A key "bottomed out" when it got this close to its switch's travel.
const BOTTOM_MARGIN_MM: f32 = 0.15;

/// Per-key sensor swing: the raw reading at rest minus the raw reading at the
/// deepest press, once the key has been pressed all the way down.
#[derive(Clone, Debug)]
pub struct SwingMeter {
    rest: Vec<Option<u16>>,
    deepest: Vec<f32>,
    deep_adc: Vec<u16>,
}

impl Default for SwingMeter {
    fn default() -> Self {
        Self { rest: vec![None; KEYS], deepest: vec![0.0; KEYS], deep_adc: vec![0; KEYS] }
    }
}

impl SwingMeter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update(&mut self, live: &[LiveKey]) {
        for (i, k) in live.iter().enumerate().take(KEYS) {
            if k.depth < REST_MM {
                // the resting value drifts a little; keep the latest one
                self.rest[i] = Some(k.adc);
            }
            if k.depth > self.deepest[i] {
                self.deepest[i] = k.depth;
                self.deep_adc[i] = k.adc;
            }
        }
    }

    /// Swing of one key, once it was seen at rest and pressed to the bottom
    /// of a switch of type `switch_type`.
    pub fn swing(&self, i: usize, switch_type: u8) -> Option<u16> {
        let travel = switches::get(switch_type).map_or(3.5, |s| s.travel_max);
        let rest = self.rest.get(i).copied().flatten()?;
        (self.deepest[i] >= travel - BOTTOM_MARGIN_MM).then(|| rest.abs_diff(self.deep_adc[i]))
    }

    /// How many of `keys` have a swing reading so far.
    pub fn measured(&self, keys: impl IntoIterator<Item = usize>, types: &[u8]) -> usize {
        keys.into_iter()
            .filter(|&i| types.get(i).is_some_and(|&t| self.swing(i, t).is_some()))
            .count()
    }

    /// Keys (with their swing) that read like a longer switch than their type.
    pub fn flagged(&self, keys: impl IntoIterator<Item = usize>, types: &[u8]) -> Vec<(usize, u16)> {
        keys.into_iter()
            .filter_map(|i| {
                let &t = types.get(i)?;
                self.swing(i, t).filter(|&s| switches::reads_longer(t, s)).map(|s| (i, s))
            })
            .collect()
    }
}

/// Calibration progress for the keys you asked to calibrate.
#[derive(Clone, Debug)]
pub struct CalProgress {
    /// The keys this run is for (all keys, or the selected ones).
    pub targets: BTreeSet<usize>,
    peaks: Vec<f32>,
}

impl CalProgress {
    pub fn new(targets: BTreeSet<usize>) -> Self {
        Self { targets, peaks: vec![0.0; KEYS] }
    }

    pub fn update(&mut self, live: &[LiveKey]) {
        for (p, k) in self.peaks.iter_mut().zip(live) {
            *p = p.max(k.depth);
        }
    }

    pub fn pressed(&self, i: usize) -> bool {
        self.peaks.get(i).is_some_and(|&p| p > CAL_PRESSED_MM)
    }

    pub fn done(&self) -> usize {
        self.targets.iter().filter(|&&i| self.pressed(i)).count()
    }

    pub fn left(&self) -> Vec<usize> {
        self.targets.iter().copied().filter(|&i| !self.pressed(i)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(vals: &[(usize, u16, f32)]) -> Vec<LiveKey> {
        let mut v = vec![LiveKey { adc: 3000, depth: 0.0, status: 0 }; KEYS];
        for &(i, adc, depth) in vals {
            v[i] = LiveKey { adc, depth, status: 0 };
        }
        v
    }

    #[test]
    fn swing_needs_rest_and_a_full_press() {
        let mut m = SwingMeter::new();
        let types = vec![4u8; KEYS];
        m.update(&frame(&[(5, 3050, 0.0)]));
        assert_eq!(m.swing(5, 4), None, "not pressed yet");
        m.update(&frame(&[(5, 2200, 2.0)]));
        assert_eq!(m.swing(5, 4), None, "only half way");
        m.update(&frame(&[(5, 1700, 3.5)]));
        assert_eq!(m.swing(5, 4), Some(1350));
        assert_eq!(m.flagged([5usize, 6], &types), vec![(5, 1350)]);
        assert_eq!(m.measured([5usize, 6], &types), 1);
    }

    #[test]
    fn factory_like_swing_is_not_flagged() {
        let mut m = SwingMeter::new();
        let mut types = vec![4u8; KEYS];
        m.update(&frame(&[(7, 3100, 0.0), (8, 3044, 0.0)]));
        m.update(&frame(&[(7, 1870, 3.5), (8, 1645, 4.0)]));
        assert_eq!(m.swing(7, 4), Some(1230));
        types[8] = 5; // already a 4 mm type: no hint, whatever it reads
        assert!(m.flagged([7usize, 8], &types).is_empty());
    }

    #[test]
    fn calibration_counts_only_the_target_keys() {
        let mut c = CalProgress::new([3usize, 4].into_iter().collect());
        c.update(&frame(&[(3, 2000, 0.4), (9, 1500, 3.5)]));
        assert_eq!(c.done(), 0);
        c.update(&frame(&[(3, 1700, 3.4)]));
        assert_eq!(c.done(), 1);
        assert_eq!(c.left(), vec![4]);
        assert!(c.pressed(9), "other keys are tracked but don't count");
    }
}
