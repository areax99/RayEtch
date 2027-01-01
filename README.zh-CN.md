# RayEtch

[English](README.md) · [Italiano](README.it.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [简体中文](README.zh-CN.md)

<p align="center"><img src="assets/rayetch-workspace.png" alt="RayEtch 工作区" width="100%"></p>

⬇️ **[下载最新版本](https://github.com/areax99/RayEtch/releases)** · [官方网站](https://areax99.github.io/RayEtch/)

**免费、开源的激光切割与雕刻软件，适用于 GRBL 激光器，支持 Windows、macOS 和 Linux。**

RayEtch 是一款激光切割与雕刻桌面应用，工作流程与 LightBurn 类似：设计图形、整理图层、设置加工参数、预览任务，然后发送到兼容的激光器。

使用 **Rust** 开发。

> **公开测试版，招募测试者。** 如果您有 GRBL 激光雕刻机，欢迎试用 RayEtch，并告诉我们它在您机器上的运行情况。

## 功能

- **绘图与编辑：** 矢量形状、文字、缩放、旋转、镜像、对齐、分布、分组以及撤销/重做。
- **形状工具：** 合并形状、创建偏移轮廓、测量距离。
- **按图层加工：** 30 个加工图层和 2 个不输出的工具图层，可设置速度、功率、通过次数和扫描间隔。
- **切割与雕刻：** 线条、填充、偏移填充和图像模式；支持阈值、抖动和灰度图像处理。
- **文件导入：** SVG、DXF、常见位图格式，以及其他矢量、项目、3D 和 PCB 格式（支持程度不一）。
- **项目与导出：** 保存并重新打开 `.rayetch` 项目；导出 SVG 和 G 代码。
- **任务预览：** 动画显示加工路径、空行程、功率分布和预计加工时间。
- **激光控制：** 通过串口连接 GRBL、GRBL-M3 和 grblHAL 控制器；设备查找、手动配置、点动、边框、开始/暂停/停止任务。
- **校准工具：** 材料测试网格和扫描间隔测试。
- **界面语言：** 英语、意大利语、西班牙语、法语、德语和简体中文。

## 安装

请从 [Releases 页面](https://github.com/areax99/RayEtch/releases) 或 [官方网站](https://areax99.github.io/RayEtch/#downloads) 下载适合您系统的安装包。

### Windows

运行安装程序（`-setup.exe`），或解压便携版 `.zip`。提供 x86-64 和 ARM64 版本。

RayEtch 目前尚未进行代码签名，因此 Windows 可能会提示该文件“不常下载”。这表示文件较新、下载量较少，并不表示发现了病毒。

1. **在 Edge 中：** 打开下载列表，将鼠标移到文件上，选择 **… → 保留**，然后选择 **显示更多 → 仍然保留**。
2. **启动时：** 如果出现“Windows 已保护你的电脑”，请选择 **更多信息 → 仍要运行**。

仅对来自 [官方 Releases 页面](https://github.com/areax99/RayEtch/releases) 的文件执行此操作。如果 Windows 显示了具体的病毒名称，请不要打开文件，并 [告诉我们](https://github.com/areax99/RayEtch/issues)。

### macOS

macOS 版本尚未经过 Apple 公证，因此首次打开时可能会被系统阻止。Universal 版本同时支持 Apple 芯片和 Intel 芯片的 Mac。

1. 解压下载的文件，并将 **RayEtch.app** 移动到 **应用程序** 文件夹。
2. 双击打开应用。如果 macOS 阻止打开，请关闭提示。
3. 打开 **系统设置 → 隐私与安全性**，向下滚动到 **安全性**，点击 RayEtch 提示旁的 **仍要打开**。
4. 如有提示，请验证身份并点击 **打开** 确认。

该按钮在打开被阻止后约一小时内可用；如果按钮消失，请再次尝试打开应用。授权后，通常可以直接双击打开。如果 macOS 提示恶意软件或应用已损坏，请不要绕过警告，应核实下载来源并联系开发者。参见 [Apple 支持](https://support.apple.com/zh-cn/102445)。

### Linux

解压与您的架构（x86-64 或 ARM64）对应的 `.tar.gz` 安装包，然后在解压后的文件夹中运行：

```sh
sh install.sh                      # 为当前用户安装 RayEtch，无需 sudo
sh install-with-dependencies.sh    # Debian/Ubuntu、Fedora、Arch、openSUSE：同时安装运行所需的软件包（需要 sudo）
```

在同一文件夹中运行 `sh uninstall.sh` 即可卸载。

**串口访问权限：** 如果 RayEtch 无法打开激光器的 USB 端口（`/dev/ttyUSB*` 或 `/dev/ttyACM*`），请使用软件内的激光器访问权限选项。它会安装一条 udev 规则，无需加入 `dialout` 用户组，也无需重新登录。

### 从源代码编译

如需自行编译 RayEtch，请参阅 [编译指南](RELEASE-GUIDE.md)（英文），其中包含 Rust 环境配置以及 macOS、Windows 和 Linux 的编译说明。

## 典型工作流程

1. 使用绘图工具创建设计，或导入现有文件。
2. 将形状分配到图层，并为每个图层设置切割或雕刻参数。
3. 在预览中检查加工路径和预计时间，然后连接兼容的激光器进行边框定位或开始加工。

## 已测试的硬件

RayEtch 通过串口与 **GRBL**、**GRBL-M3** 和 **grblHAL** 控制器通信。大多数二极管激光雕刻机都使用这类控制器，但每台机器都略有不同。

如果您已在自己的激光器上测试过 RayEtch，请 [提交 Issue](https://github.com/areax99/RayEtch/issues/new)，注明机器型号、控制器和固件版本、操作系统、RayEtch 版本，以及哪些功能正常、哪些有问题。目前不支持 Ruida、Trocen 等 DSP 控制器。

## 报告问题与参与贡献

您可以直接在软件内报告问题，或 [在 GitHub 上提交 Issue](https://github.com/areax99/RayEtch/issues)。请提供：

- RayEtch 版本和操作系统；
- 激光器型号、控制器和固件；
- 复现问题的步骤，如有可能，请附上触发问题的项目或文件。

欢迎提出功能建议和 Pull Request。

## 测试版状态与兼容性

RayEtch 目前处于测试阶段。功能可能会变化，可能出现错误，导入文件时也可能无法保留所有元素或设置。不保证与 LightBurn 的项目、功能或硬件完全兼容。加工时间仅为估算值。

## 安全

每次开始加工前，请务必检查预览、工作区域、速度和功率。请使用合适的护目镜并保持通风，遵守机器的安全说明，切勿让运行中的激光器无人看管。

## 许可证

Copyright 2026 servimmagine。RayEtch 采用 [Apache License 2.0](LICENSE) 许可证；另请参阅 [NOTICE](NOTICE)。第三方组件仍受其各自许可证约束。

LightBurn 是其各自所有者的商标。RayEtch 与 LightBurn 无关联，也未获得其认可。
