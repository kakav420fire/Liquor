//! The card this renderer draws with (`docs/PC_RENDER.md`, "The card"): which one, what it has to be able to do, its device.
//!
//! A console has one chip, and the game was built for it. A PC has any card or several, so what the game takes for granted is asked here, once and
//! before anything is made: a card that is not enough is named together with all it lacks.
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, PCSTR};

use super::{crash, cvv, driver_profile, sampler_places};
use crate::d3d::err;

use cvv::probe::{cards, check, in_turn, listed, name_of, named};
pub(super) use cvv::probe::{ADAPTER_LUID, luid};

// Darner 667a533 and f45d664 (GPL-3.0-or-later).
/// AMD's cards by their kind: what their driver is spared goes by that ([`radeon`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Radeon {
    /// The RX 6000 cards, and those inside a processor of that time.
    Rdna2,
    /// The RX 7000 cards for sure.
    Rdna3,
    /// Every other.
    Later,
}

impl Radeon {
    /// By a card's maker and number.
    fn of(vendor: u32, device: u32) -> Option<Radeon> {
        (vendor == 0x1002).then_some(match device {
            0x744c | 0x747e | 0x73f0 | 0x7480 | 0x7483 | 0x7499 | 0x749f => Radeon::Rdna3,
            0x73a0..=0x73ff | 0x7420..=0x743f | 0x163f | 0x1435 | 0x1681 | 0x164e | 0x13c0 | 0x1506 => Radeon::Rdna2,
            _ => Radeon::Later,
        })
    }
}

#[cfg(test)]
thread_local! {
    /// What [`radeon`] says on this thread (tests).
    pub(super) static TEST_RADEON: std::cell::Cell<Option<Radeon>> = const { std::cell::Cell::new(None) };
}

/// Which of AMD's cards the renderer's is, if it is one. (Nobody's until there is one.)
pub(super) fn radeon() -> Option<Radeon> {
    #[cfg(test)]
    if let Some(kind) = TEST_RADEON.get() {
        return Some(kind);
    }
    get().and_then(|card| card.radeon)
}

/// Until a card is chosen, leave the player's setting alone.
pub(super) fn traces() -> bool {
    get().is_none_or(|card| card.traces)
}

pub(super) fn rays_of(device: &ID3D12Device) -> i32 {
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS5::default();
    // SAFETY: a plain query into our own structure.
    unsafe { device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS5, (&raw mut options).cast(), size_of_val(&options) as u32) }
        .map_or(0, |()| options.RaytracingTier.0)
}

/// The card's device and the queue for graphics, once [`make`] has made them, and the bytes of memory it has.
pub(super) struct Card {
    pub(super) device: ID3D12Device,
    pub(super) graphics: ID3D12CommandQueue,
    pub(super) memory: u64,
    /// Who made it (PCI's number).
    pub(super) vendor: u32,
    radeon: Option<Radeon>,
    traces: bool,
    /// (Kept, so that the samplers keep their places.)
    _samplers: Vec<ID3D12RootSignature>,
}

static CARD: OnceLock<Card> = OnceLock::new();

pub(super) fn get() -> Option<&'static Card> {
    CARD.get()
}

/// What this process has of the card's own memory, and how much it may have: what Windows gives it (beyond that, some of it is put
/// away elsewhere), or less if the player says so ([`super::limit`]).
pub(super) fn memory_used() -> Option<[u64; 2]> {
    memory_of(DXGI_MEMORY_SEGMENT_GROUP_LOCAL).map(|[used, room]| [used, super::limit::of(room)])
}

/// So much of what Windows gives us is left free, or the card's memory is short.
const SHORT: u64 = 768 << 20;
static IS_SHORT: AtomicBool = AtomicBool::new(false);

/// Until when it counts as short whatever Windows says, for memory was refused ([`again`]).
static REFUSED: Mutex<Option<Instant>> = Mutex::new(None);

/// A frame ended: whether the card's memory is short is looked at anew.
pub(super) fn look() {
    let refused = REFUSED.lock().unwrap_or_else(PoisonError::into_inner).is_some_and(|until| Instant::now() < until);
    let memory = memory_used();
    let short = refused || memory.is_some_and(|[used, room]| used + SHORT > room);
    IS_SHORT.store(short, Relaxed);
    super::rr::has_room(memory.map_or(0, |[_, room]| room), short);
}

/// Makes something that takes memory of the card's. If there is none to be had, `give` gives back what nobody uses, all others give back theirs in the
/// next frames, and it is tried once more. From Liquor's `crates/larp-gpu/src/cardmem/commit.rs` (GPL-3.0-or-later); `LARP_COMMIT_GIVE_BACK=0`: once is
/// enough.
pub(super) fn again<T>(mut make: impl FnMut() -> windows::core::Result<T>, give: impl FnOnce()) -> windows::core::Result<T> {
    static ON: OnceLock<bool> = OnceLock::new();
    static SAID: AtomicUsize = AtomicUsize::new(0);
    // (No memory; the same of Windows; no more that Windows could promise.)
    const NONE: [u32; 3] = [0x8007_000e, 0x8007_0008, 0x8007_05af];
    let first = make();
    let Err(why) = &first else { return first };
    let on = || *ON.get_or_init(|| !std::env::var("LARP_COMMIT_GIVE_BACK").is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no")));
    if !NONE.contains(&(why.code().0 as u32)) || !on() {
        return first;
    }
    *REFUSED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now() + KEPT);
    IS_SHORT.store(true, Relaxed);
    give();
    let second = make();
    if SAID.fetch_add(1, Relaxed) < 8 {
        let memory = memory().map_or(String::new(), |memory| format!("; {}", memory_line(memory)));
        tracing::warn!("PC renderer: memory was refused ({why}); tried once more: {}{memory}", if second.is_ok() { "there" } else { "refused again" });
    }
    second
}

/// Whether the card's memory is short: what is only kept for the next one who might want it goes back at once then.
pub(super) fn short() -> bool {
    IS_SHORT.load(Relaxed)
}

/// What is kept for so long with nothing in it is not wanted any more.
const KEPT: Duration = Duration::from_secs(5);

/// Whether memory nothing has been in since then goes back to the card. (By the clock and not by frames alone: those are longest when there is not
/// enough memory.)
pub(super) fn is_done_with(since: Instant) -> bool {
    short() || since.elapsed() >= KEPT
}

/// This memory of the card's is to stay there when there is not enough for everybody. Windows puts away what counts least, and what it put away lies
/// in ordinary memory then, which the card reads fifty times slower, long after there is room again. By itself it holds textures that are drawn to
/// above all the rest; what a frame cannot do without comes to them or above them (`above`), and the textures of the files are the first to go.
pub(super) fn stays(device: &ID3D12Device, heap: &ID3D12Heap, above: bool) {
    let how = if above { D3D12_RESIDENCY_PRIORITY_MAXIMUM } else { D3D12_RESIDENCY_PRIORITY_HIGH };
    // SAFETY: a live heap; both lists live for the call. (If it fails the heap counts as others do.)
    let _ = unsafe { device.cast::<ID3D12Device1>().and_then(|d| d.SetResidencyPriority(1, &heap.cast().ok(), &how)) };
}

/// The bytes in the card's memory, how many there is room for, and how many lie beside it: ordinary memory the card reads, slowly. Some are there on
/// purpose, and what was put away for want of room comes on top.
pub(super) fn memory() -> Option<[u64; 3]> {
    let ([used, room], [beside, _]) = (memory_used()?, memory_of(DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL)?);
    Some([used, room, beside])
}

/// What Windows gives this process and what it has, of the card's own memory and of the PC's beside it. (Its own word: what the player says of
/// it, [`super::limit`], is a wish of ours, and no lack of memory.)
pub(super) fn groups() -> Option<[[u64; 2]; 2]> {
    let of = |kind| memory_of(kind).map(|[used, room]| [room, used]);
    Some([of(DXGI_MEMORY_SEGMENT_GROUP_LOCAL)?, of(DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL)?])
}

/// The same in a few words, for the log.
pub(super) fn memory_line([used, room, beside]: [u64; 3]) -> String {
    format!("{} of {} MiB on the card, {} beside it", used >> 20, room >> 20, beside >> 20)
}

/// What this process has of one kind of memory, and what Windows gives it.
fn memory_of(kind: DXGI_MEMORY_SEGMENT_GROUP) -> Option<[u64; 2]> {
    static ADAPTER: OnceLock<Option<IDXGIAdapter3>> = OnceLock::new();
    let device = &get()?.device;
    // SAFETY: plain creations and questions.
    let adapter = ADAPTER.get_or_init(|| unsafe {
        let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).ok()?;
        factory.EnumAdapterByLuid(device.GetAdapterLuid()).ok()
    });
    let mut said = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
    // SAFETY: as above.
    unsafe { adapter.as_ref()?.QueryVideoMemoryInfo(0, kind, &mut said) }.ok()?;
    Some([said.CurrentUsage, said.Budget])
}

/// The card the player chose, by its number among [`listed`]; nought: none.
static CHOSEN: AtomicUsize = AtomicUsize::new(0);
pub(super) fn choose(which: Option<usize>) {
    CHOSEN.store(which.unwrap_or(0), Relaxed);
}


pub(super) fn names() -> Vec<String> {
    let all = cards().map(|cards| named(&cards)).unwrap_or_default();
    listed(&all).into_iter().map(|i| all[i].0.clone()).collect()
}

/// What is to watch over the device has to be there before it: the debug layer (`LARP_D3D12_DEBUG`) and the record of what the card was at when
/// it stopped (`LARP_D3D12_DRED`, [`crash`]). Both cost speed.
fn watched() {
    // SAFETY: plain calls, before there is a device.
    unsafe {
        if std::env::var_os("LARP_D3D12_DEBUG").is_some() {
            let mut layer: Option<ID3D12Debug> = None;
            match D3D12GetDebugInterface(&mut layer) {
                Ok(()) => layer.iter().for_each(|l| l.EnableDebugLayer()),
                Err(e) => tracing::warn!(error = %e, "PC renderer: there is no debug layer of Direct3D on this PC (LARP_D3D12_DEBUG)"),
            }
        }
        if crash::watched() {
            let mut record: Option<ID3D12DeviceRemovedExtendedDataSettings> = None;
            match D3D12GetDebugInterface(&mut record) {
                Ok(()) => record.iter().for_each(|r| {
                    if crash::crumbs() {
                        r.SetAutoBreadcrumbsEnablement(D3D12_DRED_ENABLEMENT_FORCED_ON);
                    }
                    r.SetPageFaultEnablement(D3D12_DRED_ENABLEMENT_FORCED_ON);
                }),
                Err(e) => tracing::warn!(error = %e, "PC renderer: there is no record of what the card does (LARP_D3D12_DRED)"),
            }
        }
    }
}

/// A message of the debug layer's without its numbers: one says the same of many objects.
fn kind(text: &str) -> String {
    let number = |word: &str| word.starts_with("0x") || word.bytes().all(|c| c.is_ascii_digit());
    text.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !number(word)).collect::<Vec<_>>().join(" ")
}

/// What the debug layer says goes into the log: what it says of many objects for the first two of them, and so many different things at the most.
fn hear(device: &ID3D12Device) {
    const TIMES: usize = 2;
    const KINDS: usize = 500;
    unsafe extern "system" fn said(_: D3D12_MESSAGE_CATEGORY, severity: D3D12_MESSAGE_SEVERITY, id: D3D12_MESSAGE_ID, text: PCSTR, _: *mut c_void) {
        static HEARD: Mutex<BTreeMap<(i32, String), usize>> = Mutex::new(BTreeMap::new());
        if severity.0 > D3D12_MESSAGE_SEVERITY_WARNING.0 {
            return;
        }
        // SAFETY: the layer's text, there until this returns.
        let text = unsafe { text.to_string() }.unwrap_or_default();
        let mut heard = HEARD.lock().unwrap_or_else(PoisonError::into_inner);
        let kinds = heard.len();
        let times = heard.entry((id.0, kind(&text))).or_default();
        *times += 1;
        if *times <= TIMES && kinds < KINDS {
            drop(heard);
            // (It also has something to say while a thread goes, which can write no log any more.)
            let _ = std::panic::catch_unwind(|| tracing::warn!("PC renderer: Direct3D's debug layer ({}): {text}", id.0));
        }
    }
    if std::env::var_os("LARP_D3D12_DEBUG").is_some()
        && let Ok(messages) = device.cast::<ID3D12InfoQueue1>()
    {
        let mut kept = 0;
        // SAFETY: a function that is always there.
        let heard = unsafe { messages.RegisterMessageCallback(Some(said), D3D12_MESSAGE_CALLBACK_FLAG_NONE, std::ptr::null_mut(), &mut kept) };
        tracing::info!("PC renderer: Direct3D's debug layer watches{}", if heard.is_ok() { "; what it says stands here" } else { "" });
    }
}

/// `D3D12_ERROR_INVALID_REDIST`: the runtime that the program names is not where it says.
const NO_RUNTIME: i32 = 0x887E_0003_u32 as i32;

fn device_of(card: &IDXGIAdapter1) -> Result<ID3D12Device, String> {
    let mut device: Option<ID3D12Device> = None;
    // SAFETY: a plain creation.
    unsafe { D3D12CreateDevice(card, D3D_FEATURE_LEVEL_12_0, &mut device) }.map_err(|e| {
        let why = err("no Direct3D 12 device")(e.clone());
        // (The program names the runtime it wants: `system::program`.)
        if e.code().0 == NO_RUNTIME { format!("{why} (the folder D3D12 with Microsoft's D3D12Core.dll belongs beside the program)") } else { why }
    })?;
    device.ok_or_else(|| "no Direct3D 12 device".into())
}

/// Makes the device of the first card that can do all it takes. An error says what each card lacks. Call once.
pub(super) fn make() -> Result<(), String> {
    watched();
    cvv::probe::ask_windows();
    let mut refused = Vec::new();
    let which = Some(CHOSEN.load(Relaxed)).filter(|&n| n > 0);
    for (card, said) in in_turn(which)? {
        let name = name_of(&said);
        let id = luid(said.AdapterLuid);
        if said.VendorId == driver_profile::NVIDIA {
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(super::unlock::before_the_device);
            driver_profile::ask_for_room();
        }
        let device = match device_of(&card) {
            Ok(device) => device,
            Err(why) => {
                refused.push(format!("{name}: {why}"));
                continue;
            }
        };
        let (can, upload) = match check(&device, &said, cvv::requested()) {
            Ok(found) => found,
            Err(why) => {
                let reason = format!("{name} (LUID {id:016x}) {why}");
                tracing::warn!("PC renderer: {reason}");
                refused.push(reason);
                continue;
            }
        };
        super::guard::for_card(said.VendorId, said.DeviceId);
        super::driver::leaves_programs(&device, said.VendorId);
        tracing::info!("PC renderer: {name} (LUID {id:016x}) uses {}", upload.description());
        cvv::select(upload, &device);
        hear(&device);
        super::ledger::start(&device);
        // (What the game's heaps are made of is opened from here on, before the game has it.)
        crate::system::pieces::open_with(&device)?;
        // (Before anything else is made with the device.)
        let samplers = sampler_places::take(&device)?;
        // SAFETY: plain creations and queries.
        let (graphics, driver) = unsafe {
            let graphics: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                .map_err(err("the queue for graphics"))?;
            (graphics, card.CheckInterfaceSupport(&IDXGIDevice::IID).unwrap_or(0) as u64)
        };
        super::theirs::for_card(said.VendorId, &name, driver);
        let version: Vec<_> = (0..4).rev().map(|i| (driver >> (16 * i) & 0xffff).to_string()).collect();
        tracing::info!("PC renderer: the card: {name}, LUID {id:016x}, {} MiB, driver {}; {can:x?}", said.DedicatedVideoMemory >> 20, version.join("."));
        let radeon = Radeon::of(said.VendorId, said.DeviceId);
        if let Some(kind) = radeon {
            tracing::info!("PC renderer: AMD {kind:?} ({:#06x}), using safe ray structure builds", said.DeviceId);
        }
        let _ = CARD.set(Card { device, graphics, memory: said.DedicatedVideoMemory as u64, vendor: said.VendorId, radeon, traces: can.traces(), _samplers: samplers });
        return Ok(());
    }
    Err(if refused.is_empty() { "this PC has no graphics card".into() } else { refused.join("; ") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_that_is_refused_is_asked_for_once_more() {
        use windows::Win32::Foundation::{E_INVALIDARG, E_OUTOFMEMORY};
        let tries = |errors: &[windows::core::HRESULT]| {
            let (mut n, mut gave) = (0, 0);
            let made = again(|| { n += 1; errors.get(n - 1).map_or(Ok(n), |e| Err((*e).into())) }, || gave += 1);
            (made.ok(), n, gave)
        };
        assert_eq!(tries(&[]), (Some(1), 1, 0));
        assert_eq!(tries(&[E_INVALIDARG]), (None, 1, 0));
        assert_eq!(tries(&[E_OUTOFMEMORY]), (Some(2), 2, 1));
        assert!(short());
        assert_eq!(tries(&[E_OUTOFMEMORY, E_OUTOFMEMORY]), (None, 2, 1));
        *REFUSED.lock().unwrap() = None;
        look();
    }

    #[test]
    fn a_player_chooses_among_real_cards() {
        let of = |all: &[(&str, u64)]| listed(&all.iter().map(|&(name, gib)| (name.to_owned(), gib << 30)).collect::<Vec<_>>());
        assert_eq!(of(&[("large", 16), ("in the processor", 0), ("small", 8), ("large", 16)]), [0, 2]);
        assert_eq!(of(&[("in the processor", 0)]), [0]);
        assert!(of(&[]).is_empty());
    }

    #[test]
    fn amds_cards_are_told_apart() {
        let of = |device| Radeon::of(0x1002, device);
        assert_eq!([0x73df, 0x73ff, 0x73ef].map(of), [Some(Radeon::Rdna2); 3]);
        assert_eq!([0x744c, 0x73f0].map(of), [Some(Radeon::Rdna3); 2]);
        assert_eq!([0x7550, 0x7590, 0x15bf].map(of), [Some(Radeon::Later); 3]);
        assert_eq!(Radeon::of(0x10de, 0x73df), None);
    }

    #[test]
    fn what_is_said_of_many_objects_is_one_kind() {
        let said = |object, slot| kind(&format!("ID3D12Device::CreateView: Resource (0x{object:016X}:'window {object:#x}') in slot {slot} is no 2D texture"));
        assert_eq!(said(0x255_B8B8_5D10_u64, 7), said(0x9, 341_573));
        assert_ne!(said(9, 7), kind("ID3D12Device::CreateView: Resource (0x9:'window 0x9') in slot 7 is no 3D texture"));
    }

    #[test]
    fn a_device_redirected_to_another_luid_is_refused() {
        let Some(gpu) = crate::render::testgpu::Gpu::get() else { return };
        // SAFETY: a plain query on the test device.
        let mut id = unsafe { gpu.device.GetAdapterLuid() };
        id.HighPart ^= 1;
        let desc = DXGI_ADAPTER_DESC1 { AdapterLuid: id, ..Default::default() };
        let why = check(&gpu.device, &desc, false).err().expect("wrong adapter");
        assert!(why.contains(&format!("selected LUID {:016x}", luid(id))));
    }

    #[test]
    fn the_card_the_tests_draw_with_is_enough() {
        use cvv::probe::Can;
        if crate::render::testgpu::Gpu::get().is_none() {
            return;
        }
        let all = cards().unwrap();
        let enough = all.iter().any(|(card, _)| device_of(card).is_ok_and(|device| Can::of(&device, cvv::has(&device)).lacks().is_empty()));
        assert!(enough, "{:?}", all.iter().map(|(card, _)| device_of(card).map(|d| Can::of(&d, cvv::has(&d)))).collect::<Vec<_>>());
    }
}
