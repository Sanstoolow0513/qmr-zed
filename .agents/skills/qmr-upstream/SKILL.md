---
name: qmr-upstream
description: 跟进 Zed 上游（QMR Zed）：定位上次跟到的上游提交，列出此后上游新增提交并按终端/编辑器/Git/性能等领域分类，评估是否适配 fork，用户选定后移植，并更新 SYNC_STATE.md。适用于跟进上游、盘点移植进度、适配评估与 backport。
---

# 跟进 Zed 上游（QMR Zed）

先读 `AGENTS.md` 和 `.rules`。

## 硬性规则

- `upstream`（zed-industries/zed）只能 fetch，禁止 push，禁止在其上开 PR。
- 分支和 PR 只用 `origin`（Sanstoolow0513/qmr-zed），目标分支 `dev`。
- 第 1–3 步只读。第 3 步必须停下，等用户选定后才能移植。
- 不替用户拍板「待核实」项。
- 修改源码时遵守 `.rules` 里关于 `README.md` 审阅提示行的规则。

## 文件

- `.agents/skills/qmr-upstream/SYNC_STATE.md`：跟进记录，只存数据。
- `.agents/skills/qmr-upstream/scripts/upstream_status.py`：只读脚本，`--mode sync-point | pending`，只取事实。

## 流程

### 0. 准备

1. `git status`，不动无关的未提交改动。
2. `git fetch upstream`，`git fetch origin`。

### 1. 定位起点

```powershell
python .agents/skills/qmr-upstream/scripts/upstream_status.py --mode sync-point
```

1. 基线取 `SYNC_STATE.md` 的 `last_reviewed_sha`；为 `unknown` 时取 `last_ported_sha`。
2. 记录不存在或有警告时，用脚本的启发式结果：
   - 在 `upstream/main..origin/dev` 里找带上游标记的提交，不论作者。只看他人作者会低估进度，因为维护者的发版提交会一次带入多个 PR。
   - 按优先级映射回上游：`cherry picked from commit` → `Upstream-PR:` → 标题 `(#PR)` → 标题完全一致 → patch-id。
   - 取上游顺序最新的那个，不是 fork 提交时间最新的。
3. 记录与启发式冲突时，如实报告，由用户确认。
4. 脚本结果存疑时手工核对：

```powershell
git log upstream/main..origin/dev --no-merges --format='%h %an %ad %s' --date=short
git log upstream/main --grep='(#<PR>)' --format='%h %ad %s' --date=short
```

### 2. 列出待评估提交

```powershell
python .agents/skills/qmr-upstream/scripts/upstream_status.py --mode pending
```

- 脚本只取事实，不分类：基线之后的上游提交，旧到新，每行 SHA、日期、PR、标题、涉及的 crate/目录。「仅已删crate」为「是」表示只改了 fork 已删除的 crate。
- 已覆盖（已映射或补丁等价）和已挂起的提交已被排除。
- 可选参数：`--scope gap`（merge-base 到基线之间未覆盖的提交）、`--scope all`、`--baseline <sha>`、`--limit N`、`--format json`。

### 3. 分类并交给用户挑选

分类由你（LLM）根据标题、涉及的 crate 和必要时的 diff 完成。每个提交归入一类：

- 终端、编辑器、Git、工作区/面板、项目/文件系统、远程、语言/LSP、Vim、GPUI/平台、设置/keymap/主题
- 不适用：已移除功能（AI、agent、copilot、edit prediction、debugger、tasks）
- 无需跟进：文档、CI、依赖、发版

另外加标签：性能（perf、faster、cache、allocation、latency、leak 等）、Windows。

然后：

1. 汇报基线（SHA、日期、PR、来源）、基线后新增数量、警告。
2. 每类一张表：SHA、日期、PR、标题、适配提示（是否碰已移除功能或 fork 定制文件）。性能和 Windows 另列汇总。
3. 说明拿不准的提交及原因。
4. 停下，等用户逐条或按类别决定：移植 / 不适用 / 跳过 / 挂起。

### 4. 评估适配（只针对选定提交）

逐条核对：

1. 修改的文件或功能在 `origin/dev` 是否还存在。
2. 根因在 `origin/dev` 是否仍成立。
3. 调用或新增的函数、字段、设置、前置 PR 是否齐全。参考 `d646e78ce9`：缺 editor task-lifecycle 上下文，被 Revert。
4. 命中 Fork 定制文件时，用 `git diff <merge-base>..origin/dev -- <file>` 对照，不得覆盖 fork 逻辑。被 Revert 过的移植不算已覆盖（`git log origin/dev --grep='^Revert'` 查看）。

fork 架构边界，命中时需适配或判不适用：

- 已裁撤：AI / Agent / Edit Prediction / Copilot / task / debugger / dap。
- 定制的工作区侧边栏、标题栏工具按钮、统一工作区终端。
- 远程服务端下载指向 fork Release、`QMRZed` 品牌与数据目录、禁用官方自动更新。
- 中英双语与默认字体 Maple Mono NF CN。

不确定时，在干净的临时 worktree 里 `git cherry-pick --no-commit <sha>`，再 `cargo check -p <crate>` / `cargo test -p <crate>`，结束后还原。

每个提交给出一个结论：

- **可直接移植**：根因存在、依赖齐全、未碰定制边界。
- **需适配移植**：写明要改的文件、保留的 fork 钩子、前置 PR、重点测试。
- **不适用**：功能已移除，无公共逻辑外溢。
- **已覆盖**：已有等价实现且未被回退。
- **待核实 / 挂起**：高风险（并发、生命周期、IME、底层渲染、大型重构）。附证据，交用户决定。

### 5. 移植

1. 从最新 `origin/dev` 建 `fix/<issue>` 或 `chore/<scope>` 分支，一个问题一个分支。
2. 直接移植用 `git cherry-pick -x`。需要适配时，提交正文写 `Upstream-PR: https://github.com/zed-industries/zed/pull/<N>`（每个 PR 一行）和原 SHA，说明改动原因。这些标记是下次探测起点的依据，必须写。
3. 运行 `./script/clippy` 和 `cargo test -p <crate>`。
4. 更新 `SYNC_STATE.md`（见下）。
5. 只推到 `origin`，PR 指向 `dev`。正文写上游来源、原因、适配说明、测试命令、未覆盖项。

### 6. 更新 SYNC_STATE.md（每轮必做，与移植同一个 PR）

1. `last_ported_sha`：本轮移植的最新上游提交的完整 SHA（按上游顺序）。没移植则不改。
2. `last_reviewed_sha`：本轮评审到的最新上游提交的完整 SHA。只有该范围内每个提交都有决定时才前移。
3. `updated_at`：今天的日期。
4. 「评审记录」顶部新增行：已移植的逐条写；不适用和跳过的可按范围或类别合并成一行。
5. 「挂起」表：加入新挂起的 SHA；已处理的删除，并在评审记录补一行结果。
6. 运行 `--mode sync-point`，确认基线等于写入值且无警告。
