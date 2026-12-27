//! Memory of the card's that the processor writes in place, by NVIDIA's driver: for its cards of which Windows says they have none.
//!
//! Windows offers such heaps (`GPU_UPLOAD`) from Windows 11 24H2 on, and not for every card, however much of the card's memory the processor can
//! reach. An older one, 10 included, has them for a program that asks before its first device, in Developer Mode only (`probe::ask_windows`).
//! NVIDIA's driver makes them where Windows does not (`NvAPI_D3D12_CreateHeap2`), and says how much there is
//! (`NvAPI_D3D12_QueryCpuVisibleVidmem`). It is asked where Windows has none, unless `LARP_CVV=0` says not to.
//! With Resizable BAR off a card shows up to 256 MiB, which is not enough. From Darner's `nvapi.rs` (GPL-3.0-or-later).
//!
//! Where there is neither (Resizable BAR is off, or an older Windows with a card of another maker), ordinary memory that the card reads over the bus
//! stands in only with `LARP_PC_RENDER_SHARED=1` (slower the more of it a frame reads: players had 7 to 15 a second). Otherwise the classic version draws.
//! A heap that NVIDIA's driver refuses comes from ordinary memory as well. (After `space.rs` of LarpSandwich Native by MochaMishu, GPL-3.0-or-later, where
//! it is what every such card gets.)
//!
//! `LARP_PC_RENDER_GPU_UPLOAD=0` does as if Windows had none, to try this on a card that has both.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::*};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

// The launcher and Native are separate Cargo workspaces. Compile the same
// read-only probe in both, keeping device state and heap allocation here.
#[path = "../../../../../apps/larp/src/native/card.rs"]
pub(crate) mod probe;
pub(crate) use probe::{Options, options};
use probe::{CreateHeap, Params, Upload, VERSION};

/// `NV_D3D12_HEAP_FLAG_CPUVISIBLE_VIDMEM`.
const SEEN: u32 = 1;

static ASKED: AtomicBool = AtomicBool::new(false);
/// Only the selected card can supply the heap creator, and only for that LUID.
static MAKES: OnceLock<(u64, CreateHeap)> = OnceLock::new();

/// What the setting says. Before the card is chosen.
pub(crate) fn ask(on: bool) {
    ASKED.store(on, Relaxed);
}

pub(super) fn by_windows(device: &ID3D12Device) -> bool {
    probe::windows_upload(device) == probe::WindowsUpload::Supported
}

/// Only publish a creator after the adapter passed every capability check.
pub(super) fn select(upload: Upload, device: &ID3D12Device) {
    if let Upload::Nvidia((_, makes)) = upload {
        let _ = MAKES.set((identity(device), makes));
    }
}

fn identity(device: &ID3D12Device) -> u64 {
    // SAFETY: a plain query on a live device.
    probe::luid(unsafe { device.GetAdapterLuid() })
}

fn creator(device: &ID3D12Device) -> Option<CreateHeap> {
    let &(id, makes) = MAKES.get()?;
    for_adapter(id, makes, identity(device))
}

fn for_adapter(id: u64, makes: CreateHeap, selected: u64) -> Option<CreateHeap> {
    (id == selected).then_some(makes)
}

pub(super) fn requested() -> bool {
    ASKED.load(Relaxed) || probe::driver_allowed(std::env::var("LARP_CVV").ok().as_deref())
}

/// A provider of local heaps. Individual NVAPI requests may still fall back to L0.
pub(super) fn on_card(device: &ID3D12Device) -> bool {
    creator(device).is_some() || by_windows(device)
}

/// Whether heaps can be had, by whichever way the card was chosen with.
pub(super) fn has(device: &ID3D12Device) -> bool {
    on_card(device) || probe::shared()
}

#[cfg(test)]
pub(super) fn tried(device: &ID3D12Device) {
    if !by_windows(device) && std::env::var("LARP_CVV").as_deref() != Ok("0") && let Ok(found) = probe::seen(device) {
        select(Upload::Nvidia(found), device);
    }
}

/// Ordinary memory that the processor writes in place and the card reads.
const BESIDE: D3D12_HEAP_PROPERTIES = D3D12_HEAP_PROPERTIES {
    Type: D3D12_HEAP_TYPE_CUSTOM,
    CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_WRITE_COMBINE,
    MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
    CreationNodeMask: 0,
    VisibleNodeMask: 0,
};

fn windows_own(device: &ID3D12Device, desc: &D3D12_HEAP_DESC) -> Result<ID3D12Heap, String> {
    let mut heap = None;
    // SAFETY: a plain creation.
    unsafe { device.CreateHeap(desc, &mut heap) }.map_err(crate::d3d::err("a heap"))?;
    heap.ok_or_else(|| "no heap".into())
}

/// A heap for buffers in memory of the card's that the processor writes in place: `desc` is one of Windows' own kind.
pub(super) fn heap(device: &ID3D12Device, desc: &D3D12_HEAP_DESC) -> Result<ID3D12Heap, String> {
    heap_with_location(device, desc).map(|(heap, _)| heap)
}

/// Whether this particular allocation is local. NVAPI uses a custom L0 descriptor even on success.
pub(super) fn heap_with_location(device: &ID3D12Device, desc: &D3D12_HEAP_DESC) -> Result<(ID3D12Heap, bool), String> {
    if by_windows(device) {
        return windows_own(device, desc).map(|heap| (heap, true));
    }
    let desc = D3D12_HEAP_DESC { Properties: BESIDE, ..*desc };
    let Some(makes) = creator(device) else {
        return if probe::shared() { windows_own(device, &desc).map(|heap| (heap, false)) } else { Err("there is no CPU-visible heap provider for this adapter".into()) };
    };
    by_nvidia(makes, device, &desc).map(|heap| (heap, true)).or_else(|why| {
        // (What the processor sees of the card may be used up. The game goes on, slower.)
        static SAID: AtomicUsize = AtomicUsize::new(0);
        if SAID.fetch_add(1, Relaxed) < 8 {
            tracing::warn!("PC renderer: {why}: {} MiB of ordinary memory instead", desc.SizeInBytes >> 20);
        }
        windows_own(device, &desc).map(|heap| (heap, false))
    })
}

/// `desc` is of [`BESIDE`]: the flag is what makes it the card's.
fn by_nvidia(makes: CreateHeap, device: &ID3D12Device, desc: &D3D12_HEAP_DESC) -> Result<ID3D12Heap, String> {
    let params = Params { version: VERSION, flags: SEEN };
    let mut made = std::ptr::null_mut();
    // SAFETY: a live device and descriptions that live for the call; what comes back is a heap that is ours.
    unsafe {
        match makes(device.as_raw(), desc, &params, &ID3D12Heap::IID, &mut made) {
            0 if !made.is_null() => Ok(ID3D12Heap::from_raw(made)),
            said => Err(format!("a heap by NvAPI_D3D12_CreateHeap2: {said}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testgpu::Gpu;
    use super::*;
    use std::ffi::c_void;
    use windows::core::GUID;

    #[test]
    fn a_creator_is_bound_to_the_validated_adapter() {
        extern "C" fn dummy(_: *mut c_void, _: *const D3D12_HEAP_DESC, _: *const Params, _: *const GUID, _: *mut *mut c_void) -> i32 {
            unreachable!()
        }
        assert!(for_adapter(1, dummy, 1).is_some());
        assert!(for_adapter(1, dummy, 2).is_none());
        assert!(for_adapter(1, dummy, 0x1_0000_0001).is_none());
    }

    /// Ordinary memory in a heap of the kind that stands in for the card's: written by the processor at its mapping, copied by the card.
    #[test]
    fn ordinary_memory_can_stand_in_for_the_cards() {
        let Some(gpu) = Gpu::get() else { return };
        let desc = D3D12_HEAP_DESC {
            SizeInBytes: 1 << 20,
            Properties: BESIDE,
            Alignment: D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT.into(),
            Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
        };
        extern "C" fn refuses(_: *mut c_void, _: *const D3D12_HEAP_DESC, _: *const Params, _: *const GUID, _: *mut *mut c_void) -> i32 {
            -5
        }
        let refuses: CreateHeap = refuses;
        assert!(by_nvidia(refuses, &gpu.device, &desc).unwrap_err().contains("-5"));
        let heap = windows_own(&gpu.device, &desc).unwrap();
        // SAFETY: plain creations over a live heap; the mapping is as long as the buffer.
        unsafe {
            let plain = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: 1 << 20,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                ..Default::default()
            };
            let (mut from, mut to): (Option<ID3D12Resource>, Option<ID3D12Resource>) = (None, None);
            gpu.device.CreatePlacedResource(&heap, 0, &plain, D3D12_RESOURCE_STATE_COMMON, None, &mut from).unwrap();
            let back = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
            let into = D3D12_RESOURCE_DESC { Flags: D3D12_RESOURCE_FLAG_NONE, ..plain };
            gpu.device.CreateCommittedResource(&back, D3D12_HEAP_FLAG_NONE, &into, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut to).unwrap();
            let (from, to) = (from.unwrap(), to.unwrap());
            let mapped = |r: &ID3D12Resource| {
                let mut at = std::ptr::null_mut();
                r.Map(0, None, Some(&mut at)).unwrap();
                at.cast::<u32>()
            };
            let at = mapped(&from);
            (0..1 << 18).for_each(|i| at.add(i).write_volatile(i as u32 * 7));
            gpu.run(|list| list.CopyBufferRegion(&to, 0, &from, 0, 1 << 20));
            let at = mapped(&to);
            assert!((0..1 << 18).all(|i| at.add(i).read_volatile() == i as u32 * 7));
        }
        assert_eq!(gpu.complaints(), Vec::<String>::new());
    }

    /// (Passes by on a card without it.)
    #[test]
    fn the_drivers_heaps_are_written_by_the_processor_and_read_by_the_card() {
        let Some(gpu) = Gpu::get() else { return };
        let all = match probe::seen(&gpu.device) {
            Ok((all, _)) => all,
            Err(why) => return println!("none here: {why:?}"),
        };
        println!("the driver shows {} MiB", all >> 20);
        let desc = D3D12_HEAP_DESC {
            SizeInBytes: 4 << 20,
            Alignment: D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT.into(),
            Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS | D3D12_HEAP_FLAG_CREATE_NOT_ZEROED,
            ..Default::default()
        };
        if by_windows(&gpu.device) {
            // (`heap` would go to Windows: the driver's own way is what is tried here.)
            println!("Windows has it too; LARP_PC_RENDER_GPU_UPLOAD=0 tries the driver's");
            return;
        }
        let heap = heap(&gpu.device, &desc).expect("a heap");
        // SAFETY: a plain question.
        assert_eq!(unsafe { heap.GetDesc() }.SizeInBytes, desc.SizeInBytes);
    }
}
