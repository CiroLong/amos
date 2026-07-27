# Amos 仓库指南

## 项目定位

Amos 是个人使用的 Windows/macOS 本地 token 用量统计工具。应用基于 Tauri 2，以菜单栏/系统托盘弹出面板为主要入口；当前采集 Codex Desktop / Codex CLI、Claude Code 和 Kimi Code 的本地会话日志，数据不会上传。

后续接入 Cursor、AntiGravity 等工具时，应扩展 collector 层，不要把新来源的解析逻辑写入 scanner、storage 或前端。

## 技术栈

- 前端：React 18、TypeScript、Vite、`lucide-react`。
- 桌面端：Tauri 2、Rust 2021。
- 存储：`rusqlite` + bundled SQLite，数据库位于 Tauri app data 目录下的 `amos.sqlite`。
- 测试：Vitest + Testing Library；Rust 模块内置单元测试。

## 当前运行行为

- 主窗口配置在 `src-tauri/tauri.conf.json`：`360 x 520`、无边框、不可缩放、默认隐藏且不出现在任务栏。
- macOS 启动后隐藏 Dock 图标；应用通过菜单栏/托盘常驻。
- 左键点击托盘图标切换面板显示，面板会定位到托盘锚点附近；失焦后自动隐藏。
- 启动时异步扫描一次。面板 Refresh 按钮会触发扫描；当前没有定时/周期扫描任务。
- 托盘菜单包含 Open Statistics、Refresh Now、Pause Collection 和 Quit。`Refresh Now` 目前只发出 `amos://refresh-requested` 事件，前端尚未监听该事件。
- Pause Collection 只保存在当前进程内，重启后不会恢复暂停状态。

不要在没有同步修改实现和测试的情况下，把“周期扫描”“持久化暂停状态”或“托盘菜单刷新已完整接通”写成现有能力。

## 数据流与核心约束

```text
collector 发现文件
  -> parser 生成 TokenEntry
  -> scanner 合并缓存并去重
  -> aggregator 聚合半小时 UsageBucket
  -> storage 幂等写入 SQLite
  -> analytics 查询 UsageOverview
  -> React 面板展示
```

- `UsageCollector` 是来源扩展点。新增来源时新增 collector 模块，并在 `src-tauri/src/state.rs` 注册。
- Codex collector 从 `$CODEX_HOME` 或 `~/.codex` 下的 `sessions/`、`archived_sessions/` 发现 `.jsonl` 和 `.jsonl.zst`。
- Claude Code collector 从 `$CLAUDE_CONFIG_DIR`、`~/.claude` 和 CAC 环境目录下的 `projects/` 发现 `.jsonl`，包含 Task 子代理日志。
- Kimi Code collector 从 `$KIMI_SHARE_DIR`、`~/.kimi-code` 或 `~/.kimi` 下发现新旧两代 `wire.jsonl`，只读取本地日志和项目元数据，不读取凭据或请求网络。
- 只持久化统计条目和解析状态；不要采集或存储 prompt、completion、消息正文或工具输出。
- token 总量是 input、output、cached input、cache creation input、reasoning output 五类 token 之和，各字段不得重叠。
- 去重后，同一个 `(source, model, project, bucket_start)` 聚合为 30 分钟 bucket。
- `scan_files` 保存每个文件的完整 entries 快照、offset 和 parser state。可追加的未压缩文件优先增量解析；压缩文件完整重扫。
- append 解析必须用“旧缓存 entries + 新 entries”重新聚合完整 bucket，不能只把新增行累加到已落库值。
- `usage_buckets` 使用 `(source, model, project, bucket_start)` 唯一约束，并以字段 `MAX` 幂等更新，避免重复扫描导致重复计数。
- 单文件解析失败时尽量保留已有缓存快照；缺失文件要清理对应扫描缓存。
- 未知模型保留 token，费用为 0，并出现在 `price_unknown_models`。
- 模型价格表是 `src-tauri/src/pricing.rs` 中的静态数据；更新价格时同时补充或调整单元测试。

## 目录职责

### 前端

- `index.html`：菜单栏面板的文档级主题和根节点配置。
- `src/App.tsx`：加载 overview、刷新和错误状态编排。
- `src/components/SummaryPanel.tsx`：当前唯一主要面板。
- `src/styles.css`：紧凑菜单栏 UI 和 genshin 浅色视觉 token。
- `src/lib/tauriApi.ts`：Tauri command 的类型化封装。
- `src/types.ts`：与 Rust analytics response 对齐的 DTO。
- `src/components/SummaryPanel.test.tsx`：面板结构与交互测试。
- `src/indexHtml.test.ts`：入口主题配置测试。
- `src/releaseConfig.test.ts`：Tauri 发布配置和发布文档契约测试。

### Rust

- `src-tauri/src/lib.rs`：Tauri builder、插件、state、tray、commands 和启动扫描。
- `src-tauri/src/state.rs`：初始化 SQLite、pricing、collectors 和 scanner。
- `src-tauri/src/domain.rs`：`TokenBreakdown`、`TokenEntry`、`UsageBucket`。
- `src-tauri/src/collector/mod.rs`：`UsageCollector` trait 和 collector 共享类型。
- `src-tauri/src/collector/codex.rs`：Codex 日志发现、JSONL/Zstd 解析和去重 key。
- `src-tauri/src/collector/claude.rs`：Claude Code 日志发现、usage/thinking 解析和稳定消息去重。
- `src-tauri/src/collector/kimi.rs`：Kimi Code 新旧 wire 格式、项目映射和 token 解析。
- `src-tauri/src/scanner.rs`：扫描调度、增量缓存、错误隔离、去重和落库。
- `src-tauri/src/aggregator.rs`：去重、30 分钟取整和 bucket 聚合。
- `src-tauri/src/storage.rs`：SQLite schema、扫描缓存、bucket upsert 和查询。
- `src-tauri/src/analytics.rs`：today、7 days、all time、趋势、7D/3M/1Y 热力图、Top Models 和 scan status。
- `src-tauri/src/pricing.rs`：静态模型价格和模型 family 识别。
- `src-tauri/src/commands.rs`：前端可调用的 Tauri commands。
- `src-tauri/src/tray.rs`：后台应用、托盘菜单、窗口定位和失焦隐藏。

## 前端约束

- `SummaryPanel` 是 `360 x 520` 菜单栏小窗，不是普通网页 dashboard。
- 保持现有紧凑信息密度：基础字号约 `13px`，token strip 约 `14px`，汇总数字约 `22px`。
- 保留面板正文滚动能力，检查长模型名、警告和空状态不会溢出或挤压布局。
- 不添加营销 hero、大面积渐变、光斑、宽松大卡片或额外说明文案。
- 当前面板顶部的今日/7 天/全部汇总、aggregate summary 和 Activity 始终展示所有工具的总和；来源卡片和 Top Models 跟随 Codex/Claude Code/Kimi Code 来源 tabs 切换。Activity 支持 7D/3M/1Y 范围切换。后端 `trend` 字段仍保留，但当前 UI 不渲染单独的 7 日趋势图。
- 来源 tabs 必须以后端 collector 和 analytics 数据为准；切换来源时同一 `source_filter` 要贯穿所有汇总、热力图和模型排行。
- 修改 Rust response 字段时，同步修改 `src/types.ts`、前端消费处和测试 fixture。

## 常用命令

```bash
npm test
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri dev
npm run tauri build
git diff --check
```

## 验证要求

- 只改文档：至少运行 `git diff --check`，并检查文档引用没有失效。
- 修改前端或 Tauri 配置：运行 `npm test` 和 `npm run build`。
- 修改 collector、scanner、aggregator、storage、analytics、pricing 或 commands：运行 `cargo test --manifest-path src-tauri/Cargo.toml`。
- 修改跨端 DTO 或完整数据流：同时运行前端测试、前端构建和 Rust 测试。
- 修改打包配置或图标：按 `docs/release-build.md` 验证；正式发布前运行 `npm run tauri build`。

## 协作与文档约定

- 发布主线是 `main`，功能开发分支使用 `feat/*`。
- 文档和用户可见内容优先使用中文；代码标识符、上游字段名和命令保持原文。
- `docs/` 只保留仍需维护的操作说明。一次性设计稿、已执行计划和 agent 工作记录不要长期提交到该目录。
- 不提交 `node_modules/`、`dist/`、`src-tauri/target/`、`src-tauri/gen/` 或 `.DS_Store`。
- 工作区可能包含他人的未提交改动。除非用户明确要求，不要删除、回滚或覆盖不属于当前任务的修改。
