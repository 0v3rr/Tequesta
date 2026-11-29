//! Renderer port #5: the title's constant buffers read by the card where the
//! title has them (`VICTORY_PORT_CBV=1`, off by default; read in [`on`]).
//!
//! Off by default. With it on, shaders are translated to read constant
//! buffers as raw bytes (`victory_shader::emit::constants_raw`): a table's
//! through the raw twin of its slot, a root one as a root SRV. A raw view
//! starts on 16 bytes, a root SRV on 4, so a constant buffer of a table in
//! title memory in place is a raw view of the title's bytes, made in the
//! twin of its slot, and nothing is copied or done at submission; a root one
//! is bound at its address as root SRVs are. Constant buffers anywhere else
//! are copied as before.
//!
//! Assumes what the card reads of a constant buffer at a draw is what the
//! title's CPU wrote before it submitted, as for every other title buffer in
//! place: before, the copy at submission was taken then whatever the title
//! wrote after.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Whether renderer port #5 is on.
pub(crate) fn on() -> bool {
    victory_shader::emit::constants_raw()
}

/// Whether a table's constant buffer in title memory in place is given to the
/// card where it is.
pub(crate) fn in_place_on() -> bool {
    on() && crate::toggled!("VICTORY_PORT_CBV_PLACE")
}

static STATS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

pub(crate) fn in_place(size: u32) {
    STATS[0].fetch_add(1, Relaxed);
    STATS[1].fetch_add(u64::from(size), Relaxed);
}

pub(crate) fn copied(aligned: bool) {
    STATS[if aligned { 2 } else { 3 }].fetch_add(1, Relaxed);
}

pub(crate) fn twinned() {
    STATS[4].fetch_add(1, Relaxed);
}

pub(crate) fn raw_ok(gpu: u64) -> bool {
    gpu.is_multiple_of(16)
}

pub(crate) fn log(frames: f64) {
    if !on() {
        return;
    }
    let s: Vec<f64> = STATS.iter().map(|s| s.swap(0, Relaxed) as f64 / frames.max(1e-9)).collect();
    tracing::info!(
        "renderer port 5 (VICTORY_PORT_CBV=1) per frame: {:.0} tables' constant buffers read by the card in place ({:.1} KB not copied); \
         copied as before: {:.0} not in place, {:.0} not on 16 bytes; {:.0} title slots' constant buffers with a raw twin",
        s[0],
        s[1] / 1024.0,
        s[2],
        s[3],
        s[4],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_views_need_sixteen_bytes() {
        assert!(raw_ok(0x3500_0010));
        assert!(raw_ok(0x3500_0100));
        assert!(!raw_ok(0x3500_0008));
        assert!(!raw_ok(0x3500_0004));
    }
}