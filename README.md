# RayEtch

**Free, open-source laser cutting and engraving software for GRBL lasers — Windows, macOS and Linux.**
A familiar, LightBurn-style workflow: design, organize layers, set power and speed, preview, and send the job to your laser.

[![Latest release](https://img.shields.io/github/v/release/areax99/RayEtch?include_prereleases&label=release)](https://github.com/areax99/RayEtch/releases)
[![Downloads](https://img.shields.io/github/downloads/areax99/RayEtch/total)](https://github.com/areax99/RayEtch/releases)
[![License: Apache 2.0](https://img.shields.io/badge/license-Apache%202.0-blue)](LICENSE)
![Platforms](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey)
![Written in Rust](https://img.shields.io/badge/written%20in-Rust-orange)

⬇️ **[Download the latest beta](https://github.com/areax99/RayEtch/releases)** · 🌐 [Website](https://areax99.github.io/RayEtch/) · 🐞 [Report a bug](https://github.com/areax99/RayEtch/issues)

[English](README.md) · [Italiano](README.it.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [简体中文](README.zh-CN.md)

<p align="center">
  <img src="assets/rayetch-workspace.png" alt="RayEtch workspace with the drawing canvas, cuts/layers panel, laser controls and color layer palette" width="100%">
  <br>
  <em>RayEtch workspace: drawing canvas, cuts/layers panel, laser controls and layer palette.</em>
</p>

> **Public beta — testers wanted.** If you own a GRBL laser engraver, please try RayEtch and tell us how it works on your machine (see [Tested hardware](#tested-hardware)).

## Features

- **Drawing and editing:** vector shapes, text, resizing, rotation, mirroring, alignment, distribution, grouping, and undo/redo.
- **Shape tools:** combine shapes, create offset contours, and measure distances.
- **Layer-based processing:** 30 processing layers and two non-output tool layers, with speed, power, passes, and scan interval settings.
- **Cutting and engraving:** Line, Fill, Offset Fill, and Image modes; threshold, dithering, and grayscale image processing.
- **File import:** SVG, DXF, common bitmap formats, and additional vector, project, 3D, and PCB formats, with varying levels of support.
- **xTool and LightBurn:** Import vector shapes from xTool projects (`.xs`, `.xcs`). Open LightBurn projects (`.lbrn`, `.lbrn2`) with their groups and layer settings.
- **Projects and export:** save and reopen `.rayetch` projects; export SVG and G-code.
- **Job preview:** animated toolpaths, travel moves, power shading, and estimated processing times.
- **Laser control:** serial connection to GRBL, GRBL-M3, and grblHAL controllers; device discovery, manual configuration, jogging, framing, and job start, pause, and stop.
- **Calibration tools:** material test grids and scan interval tests.
- **Languages:** English, Italian, Spanish, French, German, and Simplified Chinese.

## Installation

Download the package for your system from the [Releases page](https://github.com/areax99/RayEtch/releases) or the [website](https://areax99.github.io/RayEtch/#downloads).

### Windows

Run the installer (`-setup.exe`), or extract the portable `.zip`. Packages are available for x86-64 and ARM64.

RayEtch is not code-signed yet, so Windows may say the file *"isn't commonly downloaded"*. This means the file is new and not widely downloaded; it does not mean a virus was found.

1. **In Edge:** open the downloads list, hover over the file and choose **… → Keep**, then **Show more → Keep anyway**.
2. **At launch,** if *"Windows protected your PC"* appears, choose **More info → Run anyway**.

Do this only for files from the [official Releases page](https://github.com/areax99/RayEtch/releases). If Windows names a specific virus, do not open the file and [tell us](https://github.com/areax99/RayEtch/issues).

### macOS

The macOS app is not notarized by Apple, so macOS may block it the first time you open it. The Universal version supports both Apple Silicon and Intel Macs.

1. Unzip the download and move **RayEtch.app** to **Applications**.
2. Double-click the app. If macOS blocks it, dismiss the warning.
3. Open **System Settings → Privacy & Security**, scroll down to **Security**, and click **Open Anyway** next to the RayEtch message.
4. Authenticate if prompted and confirm **Open**.

The button is available for about one hour after the blocked launch; try opening the app again if it has disappeared. After authorization, you can normally open the app by double-clicking it. If macOS reports malware or a damaged app, do not bypass the warning; verify the download and contact the developer. See [Apple Support](https://support.apple.com/en-us/102445).

### Linux

Extract the `.tar.gz` installer for your architecture (x86-64 or ARM64) and run, from the extracted folder:

```sh
sh install.sh                      # installs RayEtch for the current user, no sudo
sh install-with-dependencies.sh    # Debian/Ubuntu, Fedora, Arch, openSUSE: also installs runtime packages (asks for sudo)
```

Run `sh uninstall.sh` from the same folder to remove it.

**Serial port access:** if RayEtch cannot open your laser's USB port (`/dev/ttyUSB*` or `/dev/ttyACM*`), use the in-app option to allow laser access. It installs a udev rule, so you don't need to join the `dialout` group or log out.

### Build from source

Want to compile RayEtch yourself? See the [build guide](RELEASE-GUIDE.md) for Rust setup and build instructions for macOS, Windows, and Linux.

## Typical workflow

1. Create a design with the drawing tools or import an existing file.
2. Organize shapes into layers and set the cutting or engraving parameters for each layer.
3. Preview the toolpaths and estimated job time; then connect a compatible laser to frame or run the job.

## Tested hardware

RayEtch talks to lasers through serial **GRBL**, **GRBL-M3** and **grblHAL** controllers. Most diode laser engravers use one of these, but every machine is a little different, so this list grows with community reports.

| Machine | Controller / firmware | OS | RayEtch version | Status | Notes |
| ------- | --------------------- | -- | --------------- | ------ | ----- |
| *Your machine here* | | | | | |

✅ works · ⚠️ works with issues · ❌ doesn't work

Tested RayEtch on your laser? [Open an issue](https://github.com/areax99/RayEtch/issues/new) with your machine model, controller and firmware version, operating system, RayEtch version and what worked or didn't. Ruida, Trocen and other DSP controllers are not supported at the moment.

## Reporting bugs and contributing

You can report a bug directly from the app or [open an issue on GitHub](https://github.com/areax99/RayEtch/issues). Please include:

- RayEtch version and operating system;
- laser machine, controller and firmware;
- the steps to reproduce the problem and, if possible, the project or file that triggers it.

Feature requests and pull requests are welcome too.

## Beta status and compatibility

RayEtch is in beta. Features may change, bugs may occur, and file import may not preserve every element or setting. Full compatibility with LightBurn projects, features, or hardware is not guaranteed. Processing times are estimates.

## Safety

Always check the preview, work area, speed, and power before running a job. Use suitable eye protection and ventilation, follow your machine's safety instructions, and never leave an operating laser unattended.

## Code signing policy

See the [code signing policy and privacy policy](https://areax99.github.io/RayEtch/code-signing.html).

## License

Copyright 2026 servimmagine. RayEtch is licensed under the [Apache License 2.0](LICENSE); see also [NOTICE](NOTICE). Third-party components remain subject to their respective licenses.

LightBurn is a trademark of its respective owner. RayEtch is not affiliated with or endorsed by LightBurn.
