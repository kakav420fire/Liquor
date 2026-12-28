# Liquor

**Join our Fluxer:** https://fluxer.gg/OXYboyfe | **Testers Wanted — Exclusive Perks for Testers!**

**Base created with Liquor, modified engine off [Tequila](https://github.com/recompdev/tequila).** Liquor is a modified version of Tequila v0.7.2 by recompdev and contributors.

**Liquor v0.1.0** is a compatibility layer focused on achieving 1:1 visual parity with console versions while delivering playable frame rates without relying on frame generation.

> **GPU Support: NVIDIA RTX only.** AMD Radeon and Intel Arc GPUs are currently not supported.

> **Free and open-source under GPL-3.0-or-later.** See [LICENSE](LICENSE) for licensing details and [ATTRIBUTION.md](ATTRIBUTION.md) for a breakdown of original projects, contributions, and credits.

> No game files, copyrighted assets, or proprietary NVIDIA, AMD, or Intel runtime DLLs are distributed with this repository or its releases.

---

## Recommended Hardware

| Component | Entry (8–10 GB VRAM) | Recommended (12 GB VRAM) | High-End (16 GB+ VRAM) |
|---|---|---|---|
| **GPU** | NVIDIA RTX 20/30/40/50 Series | RTX 4070 / 4070 SUPER / 5070 | RTX 4080 / 4090 / 5070 Ti+ |
| **CPU** | 6C/12T with AVX2 (`x86-64-v3`) | 8C/16T (Ryzen X3D or Intel Hybrid) | 8C–16C X3D / Intel 13th–14th Gen |
| **RAM** | 16 GB (disable pipeline RAM retention if needed) | 32 GB | 32 GB+ |
| **Storage** | SSD / NVMe SSD | NVMe SSD | PCIe 4.0 NVMe SSD |
| **OS** | Windows 10/11 64-bit | Windows 11 64-bit, HAGS + VRR | Windows 11 64-bit, HAGS + VRR |

---

## Quick Start & Updating

- **Updating:** The launcher shows in the top-right corner when a new version is out. Download the new `liquor-win64.zip` and extract it into a fresh folder. Your saves and `settings.ini` will be preserved.
- **Fresh Installation:** Download `liquor-win64.zip` from Releases, extract it, launch `liquor-launcher.exe`, select your game directory, and install the official runtimes on the Runtimes page.
- **First Launch:** Shaders are compiled during the initial setup. Subsequent launches are significantly faster.
- **Mods & Advanced Configuration:** See [docs/mods.md](docs/mods.md), [docs/frame-warp.md](docs/frame-warp.md), and [docs/RECOMMENDED_CONFIG.md](docs/RECOMMENDED_CONFIG.md).

---

## Native Version (Optional)

Liquor includes an optional native PC renderer that transforms your existing game installation into a standalone Windows application. The classic renderer remains the default, and Liquor automatically falls back to it if the native renderer cannot start.

- **Enable:** Disabled by default. The launcher has no switch for it yet: close the launcher and set `engine` under `launch` to `"native"` in `launcher-config.json`.
- **Initial Setup:** The first launch requires two preparation stages:
  1. **Shader Conversion:** Approximately 10 minutes on a fast processor.
  2. **Pipeline Generation:** A few minutes to 30 minutes, depending on your hardware.

  The Play page displays preparation progress and estimated time remaining. You can select **Play Now** to launch immediately while the remaining preparation continues after you close the game.
- **Pause or Cancel:** Preparation can be cancelled at any time. Completed work is preserved, allowing the process to resume later.
- **After Updates:** Shaders are reconverted only when required by changes in Liquor. Selecting Play Now allows you to use previously generated shaders for that session.
- **Storage Requirements:** Approximately 7.5 GB of free space is required on the drive containing Liquor during initial setup. Around 1.5 GB remains permanently allocated, with up to an additional 3 GB required for pipeline caching.
- **File Locations:** All native renderer files are stored in the `native` folder alongside `liquor.exe`. Nothing is written directly into the original game directory.
- **Important:** `native/render.pack` and `native/liquor.exe` are generated using your own game installation and must not be redistributed.
- **Unsupported Options:** Kept Mips, Texture Streaming Policy, LOD Fade Variants, Rain Streak Barrier Fix, Shader Preparation, and Lazy Pipeline Compilation are exclusive to the classic renderer.
- **Troubleshooting:** If the native renderer fails to start, check the launcher's Logs page. Additional diagnostics are in `liquor-native.log`.

The native renderer incorporates contributions from Hustler, Darner, and LarpSandwich Native. See [ATTRIBUTION.md](ATTRIBUTION.md) for details.

---

## Building from Source (Windows x64)

### Requirements

- Rust toolchain (`x86_64-pc-windows-msvc`)
- LLVM / Clang
- Windows SDK
- DirectX Shader Compiler (`dxc.exe`)
- Node.js 22 or newer (launcher frontend)

### Build Commands

```powershell
$env:LIQUOR_BUILD_ID = "0.1.0"
$env:RUSTFLAGS = "-C target-cpu=x86-64-v3 -C lto=fat -C codegen-units=1"
cargo build --release --locked -p larp --bin liquor
```

The compiled engine binary will be available at:

`target/release/liquor.exe`

This command builds the classic renderer only. To build the complete release package, including the native renderer and its separate workspace, use:

`scripts/build-release.ps1`

---

**Liquor — Console Visual Fidelity. PC Performance. No Frame Generation Required.**
