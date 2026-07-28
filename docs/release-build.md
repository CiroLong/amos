# Amos 发布构建

本文记录 Amos 桌面产物的构建、位置和发布前检查。应用采用菜单栏/托盘优先模式：启动后不主动显示主窗口，退出入口位于托盘菜单。

## 环境

- Node.js 和 npm。
- Rust stable toolchain。
- 在 macOS 构建 macOS 产物，在 Windows 构建 Windows 产物。Tauri 的平台 bundle 依赖本机系统工具，不支持直接在 macOS 生成完整 Windows 安装包。

首次构建前安装前端依赖：

```bash
npm install
```

## 图标

源图标 `src-tauri/icons/icon.png` 必须是 RGBA PNG。更新源图标后重新生成平台图标：

```bash
npm run tauri -- icon src-tauri/icons/icon.png
```

提交时至少保留：

- `32x32.png`
- `128x128.png`
- `128x128@2x.png`
- `icon.png`
- `icon.icns`（macOS）
- `icon.ico`（Windows）

## GitHub Release

`.github/workflows/release.yml` 使用 GitHub-hosted macOS 和 Windows runner 构建跨平台 Release。发布产物刻意只保留面向普通用户的安装包：

| 平台 | Release 文件 | 说明 |
| --- | --- | --- |
| macOS | `Amos_<version>_universal.dmg` | 同时支持 Apple Silicon 和 Intel |
| Windows | `Amos_<version>_x64-setup.exe` | NSIS 安装程序，适合直接下载和安装 |

CI 不上传 `.app` 目录、裸可执行文件或 `.msi`，避免同一平台出现多个用途相近的下载项。需要企业软件分发或 Microsoft Store 时，再单独增加 MSI。

### 触发发布

正式发布前，把 `package.json`、`src-tauri/Cargo.toml` 和 `src-tauri/tauri.conf.json` 中的版本保持一致并提交，然后推送版本 tag：

```bash
git tag v0.1.2
git push origin v0.1.2
```

也可以在 GitHub 仓库的 Actions → Release → Run workflow 中手动输入 tag。

工作流会创建 Draft Release，并附加 universal DMG 与 Windows x64 NSIS installer。先在两种系统上完成安装和运行检查，再手动发布 Draft。

当前构建使用 ad-hoc macOS 签名，Windows 安装程序未做代码签名，因此系统可能显示安全警告。正式公开分发前应配置 Apple notarization 和 Windows code signing。

## 本地构建

```bash
npm run tauri build
```

该命令先执行 `npm run build` 生成前端 `dist/`，随后执行 Rust release 构建和 Tauri bundle。打包配置位于 `src-tauri/tauri.conf.json`，当前 `bundle.active` 为 `true`，`bundle.targets` 为 `all`。

macOS 的 DMG 阶段会调用 `hdiutil`。受限沙箱可能只能生成 release 可执行文件和 `.app`，无法完成 `.dmg`；遇到此情况应在普通终端重新执行构建。

## 本地产物

通用 release 目录：

```text
src-tauri/target/release/
```

平台 bundle 目录：

```text
src-tauri/target/release/bundle/
```

常见子目录：

- macOS：`bundle/macos/`、`bundle/dmg/`
- Windows：`bundle/nsis/`、`bundle/msi/`

实际产物取决于当前平台及已安装的打包工具。

## 运行检查

- 启动后应用常驻后台，主窗口保持隐藏。
- macOS 不显示 Dock 图标，Windows 主窗口不显示在任务栏。
- 左键点击托盘/菜单栏图标可显示或隐藏统计面板。
- 面板失焦后隐藏，应用进程继续运行。
- 面板 Refresh 按钮可手动扫描本地 Codex、Claude Code 和 Kimi Code 日志。
- 使用托盘菜单中的 Quit 退出应用。

## 发布前验证

```bash
npm test
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri build
git diff --check
```
