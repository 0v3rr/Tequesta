//! The local video memory this process reserves with the system.
//!
//! `IDXGIAdapter3::SetVideoMemoryReservation` tells WDDM's video memory
//! manager our minimum working set on the card's own segment. While it is
//! reserved, background programs cannot trim our budget below it, and idle
//! allocations of others are demoted out of VRAM first.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Dxgi::{
    DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3,
};

/// Whether this process reserves the local video memory Windows offers
/// (`VICTORY_VRAM_RESERVE`, on; `0`: off).
pub(crate) fn reserve_on() -> bool {
    crate::toggled!("VICTORY_VRAM_RESERVE")
}

/// Target local VRAM reservation in bytes, or `None` when the current
/// reservation is already close enough to `available` (within 64 MiB and not
/// above it).
fn reservation_target(available: u64, current: u64) -> Option<u64> {
    if available == 0 {
        return None;
    }
    if current == 0 || current > available || available.abs_diff(current) >= (64 << 20) {
        Some(available)
    } else {
        None
    }
}

/// Last local VRAM reservation asked for, in bytes.
static RESERVED: AtomicU64 = AtomicU64::new(0);

/// Reserves up to `AvailableForReservation` on the local VRAM segment
/// (`VICTORY_VRAM_RESERVE`, on). Safe to call at startup and on budget
/// changes, and cheap when the reservation already matches (it asks the
/// system only when the difference is 64 MiB or more).
pub(crate) fn reserve(adapter: &IDXGIAdapter3) -> Option<u64> {
    if !reserve_on() {
        return None;
    }
    let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
    // SAFETY: plain query on a live adapter.
    unsafe { adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info) }.ok()?;
    let want = match reservation_target(info.AvailableForReservation, info.CurrentReservation) {
        Some(want) => want,
        None => return Some(info.CurrentReservation),
    };
    // SAFETY: `want <= info.AvailableForReservation` on a live adapter.
    match unsafe { adapter.SetVideoMemoryReservation(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, want) } {
        Ok(()) => {
            let prev = RESERVED.swap(want, Relaxed);
            if prev == 0 || prev.abs_diff(want) >= (256 << 20) {
                tracing::info!(
                    reserved_mb = want >> 20,
                    budget_mb = info.Budget >> 20,
                    "reserved local video memory (VICTORY_VRAM_RESERVE)"
                );
            }
            Some(want)
        }
        Err(e) => {
            static WARNED: OnceLock<()> = OnceLock::new();
            WARNED.get_or_init(|| {
                tracing::warn!(
                    error = %e,
                    want_mb = want >> 20,
                    "could not reserve local video memory (VICTORY_VRAM_RESERVE)"
                );
            });
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1 << 20;

    #[test]
    fn reservation_target_updates_when_needed() {
        assert_eq!(reservation_target(0, 0), None);
        assert_eq!(reservation_target(8000 * MB, 0), Some(8000 * MB));
        // Within 64 MiB and not exceeding available: no redundant call.
        assert_eq!(reservation_target(8000 * MB, 7960 * MB), None);
        // Exceeds available: shrink down to available.
        assert_eq!(reservation_target(7500 * MB, 8000 * MB), Some(7500 * MB));
        // Grew by >= 64 MiB: grow reservation.
        assert_eq!(reservation_target(8200 * MB, 8000 * MB), Some(8200 * MB));
    }
}
