#!/usr/bin/env python3
"""Fetch upstream-sync facts for QMR Zed (read-only git, stdlib only).

--mode sync-point  Where the fork last synced upstream (SYNC_STATE.md first, heuristic fallback).
--mode pending     Raw list of upstream commits after the baseline (no classification).
"""

from __future__ import annotations

import argparse
from collections import Counter, defaultdict
from dataclasses import dataclass, field
import json
from pathlib import Path
import re
import subprocess
import sys
from typing import Any

RECORD_SEP = "\x1e"
FIELD_SEP = "\x1f"
STATE_FILE_DEFAULT = ".agents/skills/qmr-upstream/SYNC_STATE.md"
STATE_KEYS = ("last_reviewed_sha", "last_ported_sha", "merge_base_sha", "updated_at")
STATE_LINE_RE = re.compile(r"^(%s):[ \t]*(\S+)" % "|".join(STATE_KEYS), re.MULTILINE)
CHERRY_PICK_RE = re.compile(r"\(cherry picked from commit ([0-9a-f]{7,40})\)")
UPSTREAM_PR_LINE_RE = re.compile(r"^Upstream-PR:[ \t]*(.+)$", re.IGNORECASE | re.MULTILINE)
PR_NUMBER_RE = re.compile(r"(?:pull/|#)(\d+)")
SUBJECT_PR_RE = re.compile(r"\(#(\d+)\)")
HEX_RE = re.compile(r"\b[0-9a-f]{7,40}\b")
MAINTAINER_MARKERS = ("qu mingrui", "sanstoolow", "3021018823")
MAX_PATHS_SHOWN = 8


@dataclass
class Commit:
    sha: str
    author: str
    email: str
    date: str
    subject: str
    body: str = ""
    files: list[str] = field(default_factory=list)
    index: int = -1  # position in the upstream list, 0 = newest

    @property
    def pr(self) -> str | None:
        found = SUBJECT_PR_RE.findall(self.subject)
        return found[-1] if found else None

    @property
    def maintainer(self) -> bool:
        who = f"{self.author} {self.email}".lower()
        return any(marker in who for marker in MAINTAINER_MARKERS)


def run_git(args: list[str], *, check: bool = True) -> str:
    done = subprocess.run(
        ["git", "--no-pager", *args], capture_output=True, text=True,
        encoding="utf-8", errors="replace", check=False,
    )
    if check and done.returncode != 0:
        raise RuntimeError(f"git {' '.join(args)} failed: {done.stderr.strip()}")
    return done.stdout


def resolve_sha(ref: str | None) -> str | None:
    if not ref or ref.lower() == "unknown":
        return None
    return run_git(["rev-parse", "--verify", "--quiet", f"{ref}^{{commit}}"], check=False).strip() or None


def git_log(rev_args: list[str]) -> list[Commit]:
    """Non-merge commits with touched files."""
    fmt = "%x1e%H%x1f%an%x1f%ae%x1f%ad%x1f%s%x1f%b%x1f"
    raw = run_git(["-c", "core.quotepath=false", "log", "--no-merges", "--name-only",
                   "--date=short", f"--format={fmt}", *rev_args])
    commits = []
    for chunk in raw.split(RECORD_SEP):
        parts = chunk.split(FIELD_SEP)
        if len(parts) < 7:
            continue
        commits.append(Commit(
            sha=parts[0].strip(), author=parts[1].strip(), email=parts[2].strip(),
            date=parts[3].strip(), subject=parts[4].strip(), body=parts[5],
            files=[line.strip() for line in parts[6].splitlines() if line.strip()],
        ))
    return commits


def load_state(path: str) -> dict[str, Any]:
    state: dict[str, Any] = {"path": path, "exists": Path(path).is_file(), "deferred": []}
    if not state["exists"]:
        return state
    text = Path(path).read_text(encoding="utf-8", errors="replace")
    state.update(STATE_LINE_RE.findall(text))
    in_deferred = False
    for line in text.splitlines():
        if line.startswith("## "):
            in_deferred = "挂起" in line
        elif in_deferred and line.lstrip().startswith("|"):
            first_cell = line.strip().strip("|").split("|", 1)[0].lower()
            state["deferred"].extend(HEX_RE.findall(first_cell))
    return state


def normalize_subject(subject: str) -> str:
    return re.sub(r"\s*\(#\d+\)\s*$", "", subject).strip().lower()


def map_to_upstream(commit: Commit, by_sha: dict[str, Commit], by_pr: dict[str, list[str]],
                    by_subject: dict[str, list[str]]) -> list[tuple[str, str]]:
    """Upstream SHAs a fork commit corresponds to, as [(sha, method)]."""
    found: dict[str, str] = {}
    text = f"{commit.subject}\n{commit.body}"
    for short in CHERRY_PICK_RE.findall(text):
        for sha in by_sha:
            if sha.startswith(short):
                found.setdefault(sha, "cherry-pick 标记")
    for line in UPSTREAM_PR_LINE_RE.findall(commit.body):
        for pr in PR_NUMBER_RE.findall(line):
            for sha in by_pr.get(pr, []):
                found.setdefault(sha, "Upstream-PR 标记")
    if not found and not commit.maintainer:
        for sha in by_pr.get(commit.pr or "", []):
            found.setdefault(sha, "标题 PR 号")
        if not found:
            for sha in by_subject.get(normalize_subject(commit.subject), []):
                found.setdefault(sha, "标题完全一致")
    return list(found.items())


def patch_ids(log_args: list[str]) -> dict[str, str]:
    """{patch-id: commit sha} for `git log -p <log_args>`."""
    log = subprocess.run(["git", "--no-pager", "log", "-p", "--no-color", "--no-merges", *log_args],
                         capture_output=True, check=False)
    if log.returncode != 0 or not log.stdout:
        return {}
    pid = subprocess.run(["git", "patch-id", "--stable"], input=log.stdout, capture_output=True, check=False)
    pairs = (line.split() for line in pid.stdout.decode("utf-8", errors="replace").splitlines())
    return {p[0]: p[1] for p in pairs if len(p) == 2}


def commit_info(commit: Commit | None, extra: Commit | None = None) -> dict[str, Any] | None:
    if commit is None:
        return None
    info = {"sha": commit.sha, "date": commit.date, "pr": commit.pr, "subject": commit.subject}
    if extra is not None:
        info["via_fork_commit"] = {"sha": extra.sha, "author": extra.author, "date": extra.date}
    return info


def detect_sync_point(target: str, upstream: str, state_path: str) -> dict[str, Any]:
    merge_base = run_git(["merge-base", target, upstream]).strip()
    upstream_commits = git_log([f"{merge_base}..{upstream}"])
    for position, commit in enumerate(upstream_commits):
        commit.index = position
    by_sha = {c.sha: c for c in upstream_commits}
    by_pr: dict[str, list[str]] = defaultdict(list)
    by_subject: dict[str, list[str]] = defaultdict(list)
    for commit in upstream_commits:
        if commit.pr:
            by_pr[commit.pr].append(commit.sha)
        by_subject[normalize_subject(commit.subject)].append(commit.sha)

    fork_commits = git_log([f"{upstream}..{target}"])
    mapped: list[tuple[Commit, Commit, str]] = []  # (fork, upstream, method)
    unmapped_external = []
    for fork in fork_commits:
        matches = map_to_upstream(fork, by_sha, by_pr, by_subject)
        mapped += [(fork, by_sha[sha], method) for sha, method in matches]
        if not matches and not fork.maintainer:
            unmapped_external.append(fork)

    if unmapped_external:  # last resort: patch-id equivalence
        upstream_ids = patch_ids([f"{merge_base}..{upstream}"])
        fork_ids = patch_ids(["--no-walk", *[c.sha for c in unmapped_external]])
        by_fork = {c.sha: c for c in unmapped_external}
        for patch_id, fork_sha in fork_ids.items():
            if upstream_ids.get(patch_id) in by_sha:
                mapped.append((by_fork[fork_sha], by_sha[upstream_ids[patch_id]], "patch-id 等价"))
        matched = {fork.sha for fork, _, _ in mapped}
        unmapped_external = [c for c in unmapped_external if c.sha not in matched]

    latest = min(mapped, key=lambda m: m[1].index, default=None)
    latest_external = min((m for m in mapped if not m[0].maintainer), key=lambda m: m[1].index, default=None)

    state = load_state(state_path)
    ported = resolve_sha(state.get("last_ported_sha"))
    reviewed = resolve_sha(state.get("last_reviewed_sha"))
    if reviewed:
        baseline, source = reviewed, "SYNC_STATE.last_reviewed_sha"
    elif ported:
        baseline, source = ported, "SYNC_STATE.last_ported_sha（last_reviewed_sha 未知）"
    elif latest:
        baseline, source = latest[1].sha, "启发式探测（无可用 SYNC_STATE）"
    else:
        baseline, source = merge_base, "merge-base（无记录也无移植痕迹）"

    warnings = []
    if ported in by_sha and latest and latest[1].index < by_sha[ported].index:
        warnings.append(f"启发式发现比 SYNC_STATE.last_ported_sha 更新的移植 {latest[1].sha[:10]}，记录可能过期。")
    if state["exists"] and state.get("last_ported_sha", "unknown") != "unknown" and not ported:
        warnings.append("SYNC_STATE.last_ported_sha 无法在本地解析，请先 fetch upstream。")
    if latest and latest_external and latest[1].sha != latest_external[1].sha:
        warnings.append(
            f"仅他人作者口径最新={latest_external[1].sha[:10]}({latest_external[1].date})，"
            f"含维护者整合提交最新={latest[1].sha[:10]}({latest[1].date})；以后者为准。")
    if unmapped_external:
        warnings.append(f"{len(unmapped_external)} 个他人作者的 fork 提交无法映射到上游。")

    return {
        "target": target, "upstream": upstream, "upstream_head": resolve_sha(upstream),
        "merge_base": merge_base, "upstream_since_merge_base": len(upstream_commits),
        "fork_commits": len(fork_commits), "mapped_pairs": len(mapped),
        "state": state,
        "heuristic_latest": commit_info(latest[1], latest[0]) if latest else None,
        "heuristic_latest_external_only": commit_info(latest_external[1], latest_external[0]) if latest_external else None,
        "baseline": baseline, "baseline_source": source,
        "baseline_info": commit_info(by_sha.get(baseline)),
        "pending_after_baseline": int(run_git(["rev-list", "--count", f"{baseline}..{upstream}"]).strip()),
        "warnings": warnings,
        "_covered": {up.sha for _, up, _ in mapped},
    }


def crate_dirs(ref: str) -> set[str]:
    raw = run_git(["ls-tree", "--name-only", ref, "crates/"], check=False)
    return {line.split("/", 1)[1] for line in raw.splitlines() if "/" in line}


def touched_paths(files: list[str]) -> list[str]:
    """Compact touched areas: crate name for crates/<name>/..., else the top-level dir or file."""
    seen: dict[str, None] = {}
    for path in files:
        parts = path.split("/")
        seen[parts[1] if parts[0] == "crates" and len(parts) > 2 else parts[0]] = None
    return list(seen)


def list_pending(sync: dict[str, Any], target: str, upstream: str, scope: str,
                 baseline_override: str | None) -> dict[str, Any]:
    baseline = resolve_sha(baseline_override) if baseline_override else sync["baseline"]
    if baseline is None:
        raise RuntimeError(f"无法解析 --baseline {baseline_override}")
    covered = sync["_covered"] | {
        line.split()[1] for line in run_git(["cherry", "-v", target, upstream]).splitlines()
        if line.startswith("- ")
    }
    deferred = {resolve_sha(sha) for sha in sync["state"]["deferred"]} - {None}
    deleted_crates = crate_dirs(sync["merge_base"]) - crate_dirs(target)

    ranges = []
    if scope in ("pending", "all"):
        ranges.append(("pending", f"{baseline}..{upstream}"))
    if scope in ("gap", "all"):
        ranges.append(("gap", f"{sync['merge_base']}..{baseline}"))

    rows: list[dict[str, Any]] = []
    excluded: Counter[str] = Counter()
    for label, rev_range in ranges:
        for commit in reversed(git_log([rev_range])):  # oldest first
            if commit.sha in covered:
                excluded["已覆盖"] += 1
            elif commit.sha in deferred:
                excluded["已挂起"] += 1
            else:
                crates = touched_paths(commit.files)
                rows.append({
                    "range": label, "sha": commit.sha, "date": commit.date, "pr": commit.pr,
                    "subject": commit.subject, "touched": crates,
                    "only_deleted_crates": bool(crates) and all(c in deleted_crates for c in crates),
                })
    return {"baseline": baseline, "scope": scope, "excluded": dict(excluded), "commits": rows}


def render_sync_point(sync: dict[str, Any]) -> str:
    state = sync["state"]
    lines = ["# 上游跟进起点", ""]
    lines.append(f"- 目标 `{sync['target']}`；上游 `{sync['upstream']}` @ `{(sync['upstream_head'] or '')[:10]}`；merge-base `{sync['merge_base'][:10]}`")
    lines.append(f"- 上游自 merge-base 以来 {sync['upstream_since_merge_base']} 个非合并提交；fork 侧 {sync['fork_commits']} 个，映射到上游 {sync['mapped_pairs']} 条")
    lines += ["", "## SYNC_STATE.md"]
    if not state["exists"]:
        lines.append(f"- `{state['path']}` 不存在")
    else:
        lines += [f"- {key}: `{state.get(key, '(缺失)')}`" for key in STATE_KEYS]
        lines.append(f"- 挂起提交：{len(state['deferred'])} 个")
    lines += ["", "## 启发式探测"]
    for title, key in (("最新已移植（含维护者整合提交）", "heuristic_latest"),
                       ("仅他人作者口径", "heuristic_latest_external_only")):
        info = sync[key]
        if not info:
            lines.append(f"- {title}：未找到")
            continue
        via = info["via_fork_commit"]
        lines.append(f"- {title}：`{info['sha'][:10]}` {info['date']} #{info['pr'] or '?'} {info['subject']}（fork `{via['sha'][:10]}` {via['author']} {via['date']}）")
    base = sync["baseline_info"]
    lines += ["", "## 结论",
              f"- **基线**：`{sync['baseline'][:10]}`" + (f" {base['date']} #{base['pr'] or '?'} {base['subject']}" if base else ""),
              f"- 来源：{sync['baseline_source']}",
              f"- 基线之后上游新增：**{sync['pending_after_baseline']}** 个提交"]
    if sync["warnings"]:
        lines += ["", "## 警告"] + [f"- {w}" for w in sync["warnings"]]
    return "\n".join(lines)


def render_pending(result: dict[str, Any], limit: int) -> str:
    commits = result["commits"]
    excluded = "，".join(f"{k} {v}" for k, v in result["excluded"].items()) or "无"
    lines = [f"基线 `{result['baseline'][:10]}`；范围 {result['scope']}；待评估 {len(commits)} 个（已排除：{excluded}）", ""]
    for label in ("pending", "gap"):
        rows = [r for r in commits if r["range"] == label]
        if not rows:
            continue
        if result["scope"] == "all":
            lines += [f"## {label}（{len(rows)}）", ""]
        lines += ["| SHA | 日期 | PR | 标题 | 涉及 | 仅已删crate |", "|---|---|---|---|---|---|"]
        for row in rows[: limit or len(rows)]:
            touched = ",".join(row["touched"][:MAX_PATHS_SHOWN])
            if len(row["touched"]) > MAX_PATHS_SHOWN:
                touched += f",+{len(row['touched']) - MAX_PATHS_SHOWN}"
            title = row["subject"].replace("|", "\\|")
            lines.append(f"| {row['sha'][:10]} | {row['date']} | {row['pr'] or ''} | {title} | {touched} | {'是' if row['only_deleted_crates'] else ''} |")
        if limit and len(rows) > limit:
            lines.append(f"\n（另有 {len(rows) - limit} 个未显示）")
        lines.append("")
    return "\n".join(lines).rstrip()


def main() -> int:
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8", errors="replace")
    parser = argparse.ArgumentParser(description="Fetch QMR Zed upstream-sync facts (no classification).")
    parser.add_argument("--mode", choices=("sync-point", "pending"), default="sync-point")
    parser.add_argument("--target", default="origin/dev")
    parser.add_argument("--upstream", default="upstream/main")
    parser.add_argument("--state-file", default=STATE_FILE_DEFAULT)
    parser.add_argument("--baseline", help="pending：手动指定基线，覆盖自动探测")
    parser.add_argument("--scope", choices=("pending", "gap", "all"), default="pending",
                        help="pending=基线之后；gap=merge-base 到基线之间未覆盖；all=两者")
    parser.add_argument("--format", choices=("markdown", "json"), default="markdown")
    parser.add_argument("--limit", type=int, default=0, help="markdown 每个表最多行数（0 为全部）")
    args = parser.parse_args()

    sync = detect_sync_point(args.target, args.upstream, args.state_file)
    public = {k: v for k, v in sync.items() if not k.startswith("_")}
    if args.mode == "sync-point":
        print(json.dumps(public, ensure_ascii=False, indent=2) if args.format == "json" else render_sync_point(sync))
        return 0
    result = list_pending(sync, args.target, args.upstream, args.scope, args.baseline)
    if args.format == "json":
        print(json.dumps({"sync_point": public, **result}, ensure_ascii=False, indent=2))
    else:
        print(render_pending(result, args.limit))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
