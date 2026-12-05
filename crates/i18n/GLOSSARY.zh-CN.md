# 简体中文术语表（zh-CN）

`locales/zh-CN.json` 的翻译约定。新增或修改中文文案时请遵循本表，保持全包一致。

## 风格

- 用简洁、自然的开发者中文，参照 VS Code / JetBrains 中文界面的习惯；不逐词直译。
- 短标签保持简短（`保存`、`全部折叠`）；说明文字用完整短句，以“。”结尾。
- 命令面板条目统一写作 `命名空间：动作`，如 `编辑器：切换自动换行`（全角冒号）。
- 中文与英文、数字之间加一个半角空格（`Git 面板`、`第 3 级`）；占位符 `{...}`、反引号代码、
  按键和设置项名称保持原样，不翻译。
- 中文句子用全角标点；代码、路径、命令周围保持半角。
- 惯用英文的技术名词保留英文：LSP、Git、Vim、Helix、SSH、JSON、REPL、CodeLens、token、
  Agent、Shell、glob、modeline、flycheck、kill ring、which-key。
- “Toggle X” 作标签时写“切换 X”；作说明时按语义写“显示或隐藏 / 打开或关闭 / 开启或关闭 X”。

## 术语

| English | 中文 | 备注 |
| --- | --- | --- |
| item (pane item) | 标签页 | 窗格中的项就是标签页；列表中的 item 用“项”。不用“项目” |
| project | 项目 | 仅指项目 |
| entry | 条目 | 项目树、大纲等列表中的一行 |
| pane / panel / dock | 窗格 / 面板 / 停靠区 | |
| sidebar | 侧边栏 | 不用“侧栏” |
| activate (pane, tab) | 切换到 | “激活”仅用于虚拟环境、诊断等 |
| focus | 聚焦（动词）/ 焦点（名词） | |
| go to | 跳转到 | 跳转到定义、跳转到行 |
| buffer | 缓冲区；界面标签中可写“文件” | Buffer Search → 文件内搜索 |
| multibuffer / excerpt | 多缓冲区 / 摘录 | |
| hunk | 变更块 | 不用“差异块” |
| diff / diff base | 差异 / 差异基准 | |
| stage / unstage | 暂存 / 取消暂存 | |
| stash | 储藏 | 与 VS Code 一致，避免与“暂存”混淆 |
| fetch / pull / push | 提取 / 拉取 / 推送 | |
| amend | 修改上次提交 | |
| discard / restore | 放弃 / 还原 | |
| blame | 追溯 | |
| worktree | 工作树 | |
| trash | 回收站 | |
| keymap / keybinding | 快捷键方案 / 快捷键 | |
| command palette | 命令面板 | |
| action | 操作 | |
| picker / modal / popover | 选择器 / 对话框 / 弹窗、悬停提示 | |
| context menu | 右键菜单 | |
| completion / edit prediction | 补全 / 编辑预测 | |
| inlay hint | 内嵌提示 | |
| inline (blame / diagnostics) | 行内 | |
| gutter / minimap | 边栏 / 缩略图 | |
| soft wrap / rewrap | 自动换行 / 重新折行 | |
| wrap guide / indent guide | 换行参考线 / 缩进参考线 | |
| whitespace | 空白字符 | |
| selection / cursor | 选区 / 光标 | |
| syntax node / text object | 语法节点 / 文本对象 | larger → 外一层，smaller → 内一层 |
| yank | 复制（yank） | Vim 语境首次出现时附英文 |
| normal / insert / visual mode | 普通 / 插入 / 可视模式 | |
| breakpoint / stack frame / call stack | 断点 / 栈帧 / 调用栈 | |
| step into / out / over | 单步进入 / 单步跳出 / 单步跳过 | |
| thread (agent) / thread (debugger) | 会话 / 线程 | |
| channel / call / follow | 频道 / 通话 / 跟随 | |
| dev container | 开发容器 | |
| dev extension | 开发中的扩展 | |
| settings profile | 设置方案 | |
| restricted mode | 受限模式 | |
| account | 账号 | |
| release notes | 更新说明 | |
| onboarding | 新手引导 | |
