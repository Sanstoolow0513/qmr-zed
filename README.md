> [!IMPORTANT]
> Remove this line to confirm you've reviewed this PR before submitting.
# QMR Zed

This qmr-zed fork focuses on software development without built-in AI. Projects
and terminal sessions use the independent [workspace sidebar](docs/src/workspace-terminals.md).
The project row shows its active Git branch. Run builds and tests in a workspace
terminal, or execute notebook cells with Jupyter. The editor includes language
servers, Git, collaboration and remote development.

项目行显示当前 Git 分支。窗口顶栏右侧固定显示文件树、Git 面板和工作区终端按钮，
大纲、搜索和项目诊断位于“更多”。构建和测试可在所属项目的终端中运行。

QMR Zed defaults to Simplified Chinese. Switch between **简体中文** and **English**
in **Settings → General → Display Language** (设置 → 通用 → 显示语言), then restart
to apply the change. The JSON setting is `"display_language": "zh-CN"` or `"en"`.
Changing it in `settings.json` also shows a restart notification.

The regular, italic, bold, and bold italic faces of **Maple Mono NF CN** are bundled.
Other requested weights use the nearest available face. Release builds compress
these four faces together without removing Chinese glyphs, Nerd Font icons, or ligatures.
The interface and editor use this family by default, and terminals inherit the
editor font unless overridden. Custom font settings remain supported. The
original [font license](assets/fonts/maple-mono-nf-cn/LICENSE.txt) is included.

### QMR Zed releases

Release assets use these names and package types:

- Windows: `QMRZed-x86_64.exe` and `QMRZed-aarch64.exe` (Inno Setup installers)
- macOS: `Zed-x86_64.dmg` and `Zed-aarch64.dmg`
- Linux: `zed-linux-x86_64.tar.gz` and `zed-linux-aarch64.tar.gz`
- Linux sandbox: `bwrap-linux-x86_64.gz` and `bwrap-linux-aarch64.gz`
- Remote servers for Linux, macOS, and Windows on x86_64 and aarch64

The Windows editor is installed as `QMRZed.exe`, with the `qmrzed` command in
its `bin` directory. The installed application uses its own install location, file
associations, and `%APPDATA%\QMRZed` / `%LOCALAPPDATA%\QMRZed` data directories,
separate from official Zed. Automatic updates to official Zed builds are
disabled. Download updates from this fork's
[releases](https://github.com/Sanstoolow0513/qmr-zed/releases).

These packages are unsigned: the fork does not have Apple or Azure signing
certificates. Windows SmartScreen and macOS Gatekeeper show a warning. The
Windows installer enables "Open with QMR Zed" for files, folders, folder
backgrounds, and drives by default. On Windows 11, these entries are available
under **Show more options** even when the unsigned Explorer package cannot
register. File and folder context menus can be disabled separately during setup.

Build one platform locally with the upstream bundlers. Set
`ZED_RELEASE_CHANNEL` to `stable`, `preview`, `nightly`, or `dev` first; when
it is unset, the scripts use `crates/zed/RELEASE_CHANNEL`.

```powershell
$env:ZED_RELEASE_CHANNEL = 'stable'
pwsh -File script/bundle-windows.ps1
```

```bash
export ZED_RELEASE_CHANNEL=stable
./script/bundle-mac
./script/bundle-linux --skip-sentry
```

Windows needs PowerShell 7, the MSVC Rust toolchain, Visual Studio C++ and
CMake, the Windows SDK, and Inno Setup 6. macOS needs Xcode. Linux needs the
packages installed by `script/linux`, including LLD 12 or newer.

SSH, WSL, and dev-container connections download matching remote servers from
this fork's GitHub Release. QMR Zed uses `YYYY.M.D` release versions (for example,
`2026.10.15`) for compatibility with the Windows installer. The version in
`crates/zed/Cargo.toml` must match the `zed` package in `Cargo.lock`. Release
tags add `v` to this version. The **QMR Zed release**
workflow builds every client package and remote server from the same commit,
then the static `bwrap` binaries. It publishes only after all of those assets
pass validation. Linux servers are static musl binaries. A release version and
its tag must never be reused for different source code.

The workflow also supports a manual run against an existing tag and checks the
remote tag against the built commit before publishing. It requires no upstream
credentials or private runners. A locally built client needs the matching fork
Release before its first remote connection can download the server. The client
reports an error when the matching fork Release is missing.

### QMR Zed 发版流程

1. 日常开发从最新的 `origin/dev` 开 `feat/*`、`fix/*` 或 `chore/*` 分支，完成后通过 PR 合回 `dev`。
2. 准备发版时，从选定的 `dev` 提交开临时分支 `release/YYYY.M.D`。更新应用版本和锁文件，由准备发版 PR 的助手对照上一版标签撰写 `release-notes/vYYYY.M.D.md`。使用 `## New Feats` 和 `## Bug Fix`，每条用一句中文说明用户能看到的变化，省略没有内容的栏目。运行 `python script/qmr-release.py check-version` 和 `python script/qmr-release.py check-notes`。[公告示例](release-notes/v2026.12.2.md)
3. 将发版分支通过 PR 合入 `main` 并保留合并提交。在该提交上创建 `check-version` 输出的标签，用实际标签运行 `python script/qmr-release.py check-tag --tag vYYYY.M.D`，再将标签推到 `origin`。发布工作流读取该提交中的公告并附上验证过的安装包。正式版本由 `main` 和标签记录，发版分支可以删除。
4. Release 发布成功后，工作流自动把该版本合回 `dev`。能快进时直接快进，期间有新开发时保留双方提交。遇到冲突，从最新 `dev` 开同步分支，合入已发布标签并解决冲突，再通过 PR 合回 `dev`。若推送时 `dev` 刚有更新，可在原工作流中重跑失败的同步任务。

[![Zed](https://img.shields.io/endpoint?url=https://raw.githubusercontent.com/zed-industries/zed/main/assets/badge/v0.json)](https://zed.dev)
[![QMR Zed release](https://github.com/Sanstoolow0513/qmr-zed/actions/workflows/qmr_release.yml/badge.svg)](https://github.com/Sanstoolow0513/qmr-zed/actions/workflows/qmr_release.yml)

QMR Zed is based on Zed, a high-performance, multiplayer code editor from the creators of [Atom](https://github.com/atom/atom) and [Tree-sitter](https://github.com/tree-sitter/tree-sitter).

---

### Upstream Zed installation

On macOS, Linux, and Windows you can [download Zed directly](https://zed.dev/download) or install Zed via your local package manager ([macOS](https://zed.dev/docs/installation#macos)/[Linux](https://zed.dev/docs/linux#installing-via-a-package-manager)/[Windows](https://zed.dev/docs/windows#package-managers)).

Other platforms are not yet available:

- Web ([tracking discussion](https://github.com/zed-industries/zed/discussions/26195))

### Developing Zed

- [Building Zed for macOS](./docs/src/development/macos.md)
- [Building Zed for Linux](./docs/src/development/linux.md)
- [Building Zed for Windows](./docs/src/development/windows.md)

### Contributing

See [CONTRIBUTING.md](./CONTRIBUTING.md) for ways you can contribute to Zed.

Also... we're hiring! Check out our [jobs](https://zed.dev/jobs) page for open roles.

### Licensing

Zed source code is licensed primarily under GPL-3.0-or-later, with Apache-2.0 components where marked.

License information for third party dependencies must be correctly provided for CI to pass.

We use [`cargo-about`](https://github.com/EmbarkStudios/cargo-about) to automatically comply with open source licenses. If CI is failing, check the following:

- Is it showing a `no license specified` error for a crate you've created? If so, add `publish = false` under `[package]` in your crate's Cargo.toml.
- Is the error `failed to satisfy license requirements` for a dependency? If so, first determine what license the project has and whether this system is sufficient to comply with this license's requirements. If you're unsure, ask a lawyer. Once you've verified that this system is acceptable add the license's SPDX identifier to the `accepted` array in `script/licenses/zed-licenses.toml`.
- Is `cargo-about` unable to find the license for a dependency? If so, add a clarification field at the end of `script/licenses/zed-licenses.toml`, as specified in the [cargo-about book](https://embarkstudios.github.io/cargo-about/cli/generate/config.html#crate-configuration).

## Sponsorship

Zed is developed by **Zed Industries, Inc.**, a for-profit company.

If you’d like to financially support the project, you can do so via GitHub Sponsors.
Sponsorships go directly to Zed Industries and are used as general company revenue.
There are no perks or entitlements associated with sponsorship.
