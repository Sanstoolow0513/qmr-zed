---
name: qmr-upstream
description: 审核 QMR Zed 的 `dev` 仍缺哪些 Zed 上游修复，核实历史移植来源与人工审阅，再为用户选定的修复开分支和 PR。适用于跟进上游、更进上游、补漏和 backport 审核。
---

# 跟进 Zed 上游

读取仓库根目录的 `AGENTS.md` 和 `.rules`。`upstream` 指向 `zed-industries/zed`，只拉取。提交和 PR 使用个人 fork `Sanstoolow0513/qmr-zed` 的 `origin`。仅要求「跟进上游」时，先完成下面的只读审核并交付候选清单。

## 审核历史修复

1. 拉取 `origin/dev` 和 `upstream/main`，记录两端的 SHA，后续判断以这两个快照为准。默认从 `git merge-base origin/dev upstream/main` 开始检查。用户给定范围时使用该范围。即使以前做过同步，也检查从分叉以来尚未覆盖的旧修复。
2. 用 `git log --first-parent <merge-base>..upstream/main` 找上游修复及关联 PR。用 `git cherry -v origin/dev upstream/main` 找补丁等价项，再从 `origin/dev` 可达的历史查 `(cherry picked from commit …)`、`Upstream-PR:`、PR 编号和提交主题。一个 fork 提交可以记录多个上游 PR，例如 `e9e564f7cd`。只在其他分支或未合并 PR 出现的提交仍需用 `dev` 的实现核对。
3. 对照每个候选的上游 diff、测试和 `dev` 当前代码，确认问题是否仍存在。检查等价实现、适配移植、部分移植、后续回退以及依赖。对已移除功能标为不适用。`git cherry` 的 `+` 或缺少来源记录都只是线索。遇到曾回退的修复，记录回退原因并核实上游是否已解决。
4. 单独核实人工审阅。Git 提交、reflog、合并提交和自动 review 可以说明历史操作。人工审阅状态以对应提交的人工 PR review 或用户的明确确认为依据。证据缺失时标记「人工审阅未确认」。关闭的 PR 可供追溯，其关闭状态不代表采纳或驳回了每条修复。
5. 汇报本次检查的基线、上游截点和实际覆盖范围。每条候选附上游 PR 或 SHA、`dev` 中的证据、用户影响、依赖或适配点、人工审阅状态。按「仍缺失」「已覆盖」「不适用」「待核实」标记。优先列出影响最大的至多五项，并指出尚待审核的范围。等待用户选定要移植的条目。

## 移植选定修复

1. 从最新 `origin/dev` 创建指向具体问题的 `fix/<issue>` 或 `chore/<scope>` 分支。一个分支处理一个问题或一组直接相关的提交。开始前复核该修复在最新 `dev` 的状态。
2. 移植选定的修复及必要依赖。直接移植用 `git cherry-pick -x`，适配时在提交正文记录原 SHA 或 `Upstream-PR:`，并说明调整原因。按 `.rules` 和受影响功能运行相关检查，记录覆盖范围和已知失败。
3. 推送具体分支到 `origin` 并开 PR 指向 `dev`。PR 写明来源、为什么 `dev` 需要这项修复、适配和验证结果。由用户审阅后决定合并。发版按仓库独立的发版流程执行。
