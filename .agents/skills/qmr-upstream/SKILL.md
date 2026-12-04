---
name: qmr-upstream
description: 跟进 Zed 上游（QMR Zed）。逐项核对上游有哪些改进、与 fork 当前实现有无冲突，以及需要哪些前置改动。执行同步时移植兼容的改动并更新 SYNC_STATE.md。适用于上游盘点、冲突核对和移植。
---

# 跟进 Zed 上游（QMR Zed）

先读 `AGENTS.md` 和 `.rules`。`upstream`（zed-industries/zed）只用于 fetch。获授权推送或开 PR 时只用 `origin`（Sanstoolow0513/qmr-zed），PR 目标为 `dev`。

## 1. 固定核对范围

1. 查看 `git status --short`，保留无关改动。运行 `git fetch upstream` 和 `git fetch origin`，用两边的完整 SHA 固定本轮对照。

   ```powershell
   $forkHead = git rev-parse --verify origin/dev
   $upstreamHead = git rev-parse --verify upstream/main
   $upstreamStatus = '.agents/skills/qmr-upstream/scripts/upstream_status.py'
   python $upstreamStatus --mode sync-point --target $forkHead --upstream $upstreamHead
   ```

2. 从 [SYNC_STATE.md](SYNC_STATE.md) 的 `last_reviewed_sha` 继续。尚无评审记录时，以 `last_ported_sha` 为起点。缺少可用记录时，核查脚本探测出的上游对应提交，结合 cherry-pick 标记、`Upstream-PR:` 和维护者整合提交确认起点。对照 `upstream/main` 历史核实异常，说明基线来源和仍有疑问的范围。
3. 用脚本枚举范围内的上游提交。脚本提供 SHA、日期、标题、PR 和涉及的 crate 或目录，完整保留有历史匹配的提交。补查截至基线的历史时用 `--scope gap`，指定起点用 `--baseline <sha>`，批量读取用 `--format json`。同时复查 `SYNC_STATE.md` 中已挂起的提交，按 SHA 去重。

   ```powershell
   python $upstreamStatus --mode pending --target $forkHead --upstream $upstreamHead
   ```

## 2. 逐项核对改进和冲突

1. 按脚本给出的上游顺序读实际补丁（`git show <upstream-sha>`），说明修复了什么问题或改变了什么行为。结合 PR、测试、后续修订和回退，确认在固定上游快照中的最终效果。同一改进的关联提交可以合写，保留各 SHA。对合并提交核查独立的合并变化，子提交的改进只记录一次。
2. 用 `git show <fork-sha>:<path>` 和 `git grep` 查看固定版本的实现，沿调用入口和设置确认原问题是否仍存在、是否已实现等价行为。移植标记和等价补丁是历史线索，有匹配也要检查后续是否回退或改写。涉及已移除功能时，核对补丁是否也改变了 fork 仍在使用的公共逻辑。
3. 判断引入改动会不会与 fork 的当前行为冲突，说明依据所在文件或符号。区分补丁应用冲突、实际行为冲突和缺失的前置依赖，指出能保留 fork 行为的适配方式。证据不足时写明具体缺少的实现、前置提交或验证。

## 3. 报告核对结果

给出基线、两边的快照和实际核对进度，以脚本枚举的 SHA 检查遗漏。按上游顺序提供三列，核对结论由你根据补丁和 fork 代码得出。

| 上游 PR / SHA | 上游改进 | fork 当前行为与冲突依据 |
|---|---|---|

提交较多时可以分批核对，把完整清单存为可打开的 Markdown 文件。回复附清单链接，概述实际冲突和仍有疑问的部分。单独盘点时，这份清单就是交付结果。

## 4. 执行同步并记录进度

1. 用户要求同步时，从最新 `origin/dev` 建分支，按依赖顺序移植 fork 尚未具备、可以兼容的改动。能保留 fork 行为的冲突直接适配。遇到必须在相互排斥的行为间选择的情况，说明具体取舍，其余改动继续同步。
2. 直接移植用 `git cherry-pick -x`。适配移植在提交正文保留原 SHA 和 `Upstream-PR: https://github.com/zed-industries/zed/pull/<N>`（每个 PR 一行），说明适配原因。修改源码时遵守 `.rules` 的 README 审阅提示规则。
3. 运行相关 crate 的测试和 `./script/clippy`，记录结果。开 PR 时写明上游来源、适配理由、测试和仍待处理的提交。
4. 将同步结果写入 `SYNC_STATE.md`，与移植放进同一个 PR。更新日期并用 `--mode sync-point` 验证记录。

   - `last_reviewed_sha` 从现有起点推进到逐项核对并留有结果的连续范围末尾。仍缺证据或受阻的提交写入「挂起」，注明依据和待验证项，下一轮重新检查。
   - `last_ported_sha` 取已有记录和成功移植的提交中按上游顺序最新的完整 SHA。
   - 「评审记录」写入已核对和已移植的结果。已处理的挂起项移出「挂起」并补记结果。
