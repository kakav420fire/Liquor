# Liquor

**[💬 Join Liquor on Fluxer](https://fluxer.gg/bRXXJq3X)** · **[☕ Support on Buy Me a Coffee](https://buymeacoffee.com/recompdev)**

**Liquor v0.7.2** is a Windows D3D12 compatibility runtime with its own desktop launcher, focused on clean visuals, smooth frame pacing, and stability on NVIDIA RTX GPUs (8 GB to 16 GB+) and modern multi-core CPUs.

> **GPU support: NVIDIA RTX only.** AMD Radeon and Intel Arc GPUs are **not supported**.

> **Free and open-source, GPL-3.0-or-later** ([LICENSE](LICENSE)). Liquor builds on earlier open-source projects: where the code comes from and who made what is in [ATTRIBUTION.md](ATTRIBUTION.md).  
> **No game files, copyrighted assets, or proprietary NVIDIA/AMD/Intel runtime DLLs are distributed in this repository or its releases.**

## Community & Support

- **Chat, updates & support:** [Liquor on Fluxer](https://fluxer.gg/bRXXJq3X)
- **Support development:** [Buy Me a Coffee](https://buymeacoffee.com/recompdev)

---


---

## Recommended Hardware

| Component | Entry (8–10 GB VRAM) | Recommended (12 GB VRAM) | High-End (16 GB+ VRAM) |
|---|---|---|---|
| **GPU** (NVIDIA RTX only) | RTX 20/30/40/50 with 8–10 GB | RTX 4070 / 4070 SUPER / 5070 | RTX 4080 / 4090 / 5070 Ti+ |
| **CPU** | 6C/12T with AVX2 (`x86-64-v3`) | 8C/16T (Ryzen X3D or Intel Hybrid) | 8C–16C X3D / Intel 13th–14th Gen |
| **RAM** | 16 GB *(disable pipeline RAM retention if tight)* | 32 GB | 32 GB+ |
| **Storage** | SSD / NVMe SSD | NVMe SSD | PCIe 4.0 NVMe SSD |
| **OS** | Windows 10/11 64-bit | Windows 11 64-bit, HAGS + VRR | Windows 11 64-bit, HAGS + VRR |

---

## Quick Start & Updating

- **Updating from an earlier Liquor release:** open **`liquor-launcher.exe`** and click the version button at the top right for a 1-click update, or extract **`liquor-win64.zip`** into a fresh folder. Your saves and `settings.ini` are preserved.
- **Fresh install:** download **`liquor-win64.zip`** from **Releases**, extract it, run **`liquor-launcher.exe`**, select your game folder, and install the official runtimes from the **Runtimes** tab.
- **First launch:** shaders are compiled once on a fresh install; later launches are fast. Updating from 0.6.0 keeps them.
- **Mods & advanced tuning:** see [docs/mods.md](docs/mods.md), [docs/frame-warp.md](docs/frame-warp.md), and [docs/RECOMMENDED_CONFIG.md](docs/RECOMMENDED_CONFIG.md).

---

## The Native Version (optional)

Liquor can also run the game as a Windows program of its own, made on your PC from your own copy of the game. The classic version stays the default, and it starts by itself whenever the native one cannot.

- **Turn it on:** launcher → **Play** → **Experimental: Native PC renderer** (off by default). Saves, `settings.ini`, key bindings and mods are the same for both.
- **The first start prepares the game once.** The **Play** tab shows both steps and the time left:
  1. *Converting the game's shaders*, about 10 minutes on a fast processor.
  2. *Building pipelines*, a few minutes up to half an hour. **Play now** starts the game and leaves the rest for after you close it.
- **You can stop at any time** with **Cancel**. What is made is kept, and the next start goes on from there. Later starts have nothing to prepare.
- **After an update** the shaders are converted again only if the new Liquor makes them differently. **Play now** uses the old ones for that session.
- **Space:** 7.5 GB free on the drive with Liquor for the first start, of which about 1.5 GB stay in use, and up to 3 GB for pipelines in the cache folder.
- **Where it is:** everything lies in the `native` folder beside `liquor.exe`. Nothing is written to the game's folder. `native\render.pack` and `native\liquor.exe` are made from your game: do not share them.
- **Options without effect there:** Kept mips, Texture streaming policy, LOD fade variants, Rain streak barrier fix, Shader Preparation and Lazy Pipeline Compilation belong to parts only the classic version has. The launcher says so at each of them.
- **If it does not start,** the reason is in the launcher's **Console**; its log is `liquor-native.log` behind **Open Logs Folder** there.

The native version comes from Hustler, Darner and LarpSandwich Native; see [ATTRIBUTION.md](ATTRIBUTION.md).

---

## Building from Source (Windows x64)

Requirements: Rust toolchain (`x86_64-pc-windows-msvc`), LLVM/Clang, Windows SDK, `dxc.exe`, and Node.js 22+ (for the launcher frontend).

```powershell
$env:LIQUOR_BUILD_ID = "0.7.2"
$env:RUSTFLAGS = "-C target-cpu=x86-64-v3 -C lto=fat -C codegen-units=1"
cargo build --release --locked -p larp --bin liquor
```
portwatch-verify-rdcogir2tawp

The compiled engine binary is output to `target\release\liquor.exe`. It has the classic version alone; `scripts\build-release.ps1` builds the whole package with the native version (`native/`, a workspace of its own).
