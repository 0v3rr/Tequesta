//! The PC the launcher runs on: total RAM, the dedicated VRAM and name of the
//! best hardware adapter (DXGI), and the CPU's hardware threads.
//!
//! Only APIs already in the workspace are used: `GlobalMemoryStatusEx` from
//! Windows, `IDXGIFactory1`/`IDXGIAdapter1::GetDesc1` from DXGI, and
//! `std::thread::available_parallelism`.

use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

/// What the launcher found when it started.
#[derive(Debug, Clone)]
pub struct Hardware {
    /// Installed physical memory, in bytes.
    pub ram_bytes: u64,
    /// Dedicated video memory of the chosen adapter, in bytes (None: no
    /// hardware adapter could be read).
    pub vram_bytes: Option<u64>,
    pub gpu: Option<String>,
    /// CPU hardware threads, as `available_parallelism` reports them.
    pub cores: usize,
}

impl Hardware {
    /// Installed physical memory, in GiB.
    pub fn ram_gib(&self) -> f64 {
        self.ram_bytes as f64 / GIB
    }

    /// Dedicated video memory of the chosen adapter, in GiB (None: no
    /// hardware adapter could be read).
    pub fn vram_gib(&self) -> Option<f64> {
        self.vram_bytes.map(|bytes| bytes as f64 / GIB)
    }

    /// The detected configuration in one line, for the Play tab.
    pub fn summary(&self) -> String {
        let gpu = self.gpu.as_deref().unwrap_or("unknown GPU");
        let vram = self.vram_gib().map_or_else(
            || "VRAM unknown".to_owned(),
            |gib| format!("{gib:.0} GB VRAM"),
        );
        format!(
            "{gpu} · {vram} · {:.0} GB RAM · {} threads",
            self.ram_gib(),
            self.cores
        )
    }
}

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

/// Reads the machine. Every call is best-effort: a failure leaves that field
/// unknown rather than stopping the launcher.
pub fn detect() -> Hardware {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let (vram_bytes, gpu) = best_adapter();
    Hardware {
        ram_bytes: total_ram(),
        vram_bytes,
        gpu,
        cores,
    }
}

/// `GlobalMemoryStatusEx`'s `ullTotalPhys`.
fn total_ram() -> u64 {
    // SAFETY: a plain, sized structure the call fills in.
    unsafe {
        let mut status: MEMORYSTATUSEX = std::mem::zeroed();
        status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut status) != 0 {
            status.ullTotalPhys
        } else {
            0
        }
    }
}

/// The hardware adapter with the most dedicated memory, skipping WARP and the
/// Basic Render Driver that Windows reports when no driver is installed.
fn best_adapter() -> (Option<u64>, Option<String>) {
    // SAFETY: plain DXGI queries; every failure is treated as "no adapter".
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return (None, None);
        };
        let mut best: Option<(u64, String)> = None;
        let mut index = 0;
        loop {
            let Ok(adapter) = factory.EnumAdapters1(index) else {
                break;
            };
            index += 1;
            let Ok(desc) = adapter.GetDesc1() else {
                continue;
            };
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let len = desc
                .Description
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(desc.Description.len());
            let name = String::from_utf16_lossy(&desc.Description[..len]);
            let lower = name.to_ascii_lowercase();
            if lower.contains("microsoft basic render") || lower.contains("warp") {
                continue;
            }
            let vram = desc.DedicatedVideoMemory as u64;
            if vram == 0 {
                continue;
            }
            if best.as_ref().is_none_or(|(most, _)| vram > *most) {
                best = Some((vram, name));
            }
        }
        match best {
            Some((vram, name)) => (Some(vram), Some(name)),
            None => (None, None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_names_what_was_read() {
        let hw = Hardware {
            ram_bytes: 16 * 1024 * 1024 * 1024,
            vram_bytes: Some(8 * 1024 * 1024 * 1024),
            gpu: Some("NVIDIA GeForce RTX 4060".to_owned()),
            cores: 16,
        };
        assert_eq!(
            hw.summary(),
            "NVIDIA GeForce RTX 4060 · 8 GB VRAM · 16 GB RAM · 16 threads"
        );
    }

    #[test]
    fn an_unknown_adapter_still_summarises_the_machine() {
        let hw = Hardware { ram_bytes: 8 * 1024 * 1024 * 1024, vram_bytes: None, gpu: None, cores: 4 };
        assert_eq!(hw.summary(), "unknown GPU · VRAM unknown · 8 GB RAM · 4 threads");
    }
}
