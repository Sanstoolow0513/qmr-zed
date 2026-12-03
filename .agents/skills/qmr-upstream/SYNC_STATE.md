# 上游跟进记录

## 当前状态

```text
last_reviewed_sha: 4a587c2f844b5c17722844412e7441d64ca085f4
last_ported_sha: 14f6074079fc621e2612dba255f17324be2c9761
merge_base_sha: 26363aabdb31a0c016728634202e1ad5067033aa
updated_at: 2026-12-03
```

本轮核对 `f126950f9d3b62666f97437ae5d4ccac2272c4db` 至 `4a587c2f844b5c17722844412e7441d64ca085f4`（不含起点），共 194 项。109 项已移植、1 项部分移植、1 项由后续实现覆盖、1 项已有等效行为、54 项不适用、28 项挂起。该范围内有 29 个待续 SHA，含部分移植的剩余工作。[逐项核对清单](reviews/2026-12-02-4a587c2f84.md)

fork 对照提交为 `437b5245a991c41f4ddcc5fc8e779863079815a9`。共同祖先至本轮起点共 555 个提交，历史记录映射了 117 条移植，其余未逐项核对。下表开头保留原种子记录。

## 本轮验证

| 范围 | 验证结果 |
|---|---|
| Windows 应用及 CLI | `cargo check --locked -p zed -p cli` 通过。通过仓库的 `./script/clippy` 检查本批相关 crate，包括 release、全部 target 和 feature。构建脚本在 Clippy 输出目录中提示缺少 ConPTY 分发文件，本轮没有制作安装包。 |
| Windows 单元测试 | 30 个 crate 合计 4,231 项通过，4 项按仓库标记忽略。首次整跑发现两项测试夹具与 fork 不匹配。修正后完整复跑 `file_finder`（92 项）与 `git_ui`（192 项）均通过，计数以各 crate 最终结果为准。 |
| 远程开发、协作与数据库 | 项目和远程服务端的 11 项定向集成测试通过。运行协作服务端的 2 项 SQLite 事务回归测试和 `sqlez` 的 21 项单元测试，均通过。 |
| GPUI 跨平台检查 | Linux musl 的 Wayland/X11 与 WGPU、macOS ARM64 的 Apple 字体与运行时着色器、WebAssembly 单线程 Web 后端均通过编译检查。另执行 4 项 Naga 着色器验证。iOS 键盘交互、macOS 实机字体和 Linux GPU 显示尚未实测。 |

## PR #20 审查修复

| 上游改动 | fork 修订 | 回归覆盖 |
|---|---|---|
| #66953，Git blame | `694ffac052` | 未信任仓库读取原始 blob，工作树和指定版本的 blame 都禁用 textconv。受信任测试仓库继续验证转换后的行归属。 |
| #67539、#66470，GPUI 字体 | `7cfa8371b7` | 混合字体中的彩色和单色字形使用对应图集。Apple 和 Windows 仅为含 Tab 的文本缓存度量，最多各 256 项。 |
| #67315，开发容器 | `7e5a3aedaa` | 宿主机字符串初始化命令使用系统 shell，显式数组保留参数，非零退出阻止启动；容器内的字符串继续由 `/bin/sh` 执行。 |
| #67494，SQLite 降级 | `3b0b8e7928` | 用旧版插入语句验证新增可空列、默认值、必填列和 CHECK 约束，遇到无法确认兼容的列定义时触发原有回退。 |
| #61507，Git 面板 | `fb8df9ee84` | 采用 #67661 的分区多选修复。部分暂存文件的两行可分别打开对应 diff。 |
| #67428，vtsls 缩进 | `88e2d9b13f` | 工作区默认值应用根级通配规则。针对具体文件的查询使用其路径，覆盖同名文件例外和子目录设置。 |

修复后在 Windows 完成应用及 CLI 构建和 10 个相关 crate 的仓库 Clippy 检查。8 个 crate 的单元测试共 626 项通过，另有 4 项项目 blame 集成测试通过。Git 面板跨分区多选回归另以 20 个调度种子复测通过。Linux musl 和 macOS ARM64 的相关 GPUI 测试目标通过交叉编译，macOS 实机渲染未验证。Windows 构建仍有 ConPTY 文件复制警告，输出目录已有所需文件，本轮未验证全新安装包。

## 评审记录

| 日期 | 上游范围 / SHA | PR | 标题 | 决定 | fork 提交 | 备注 |
|---|---|---|---|---|---|---|
| 2026-12-02 | `f126950f9d` | #67336 | Stop two clients from fighting over one remote server | ported | `e9e564f7cd` | 种子基线（启发式探测） |
| 2026-12-02 | `merge-base..f126950f9d` 其余 | — | 未单独列出的提交 | 未评审 | — | 创建前无记录。其中 117 条已映射为 ported |
| 2026-12-03 | `f62114596325320f5af71399e441cdb76bb9473b` | #67212 | bedrock: Add support for Claude Sonnet 5.5 and Claude Haiku 5.5 | 不适用 | — | fork 无 `crates/bedrock`、`language_models` 及其注册入口。不适用于本版。 |
| 2026-12-03 | `9935ef714a27c00b1ae176b8bfdd896ece2867f0` | #66828 | gpui: Expose the desktop font scaling factor on Linux | 已移植 | `b5bf34d56b3387863d2a267168c6bb6e00f4a81b` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `b699054057010e445c419dcbd510dafa978ba13f` | #67246 | Preserve OpenAI-compatible chat completion errors | 不适用 | — | fork 无 `language_model_core::chat_completion::ResponseStreamError` 或对应聊天入口。仅改动该解析器。 |
| 2026-12-03 | `aee0381deea5ad12af534c8b57d80a55aec29437` | #67260 | copilot_chat: Offer the default model when none is marked for the picker | 不适用 | — | fork 无 `copilot_chat::get_models` 和模型选择器。缺少整个提供方。 |
| 2026-12-03 | `11c07191f2834df175c17b44fe61c1fb7b103d95` | #67259 | gpui_web: Fix keyboard occlusion and refocus on iOS | 已移植 | `9d26b7b8b3cad2df7a1a2f1b81b7e353df31634d`、`c7fb34ccf5fc8ffe02d1837c5a05f846a46c4626` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `d3bba51492c0d68d92de388204f6e257fd2b0740` | #67291 | Update ACP SDK to 5.5.1 and align Zed with schema 1.21.2 | 不适用 | — | fork 无 ACP SDK、`acp_thread` 或 v1/v2 适配器。公共侧栏的变更仅更新 ACP 表单测试，fork 侧栏测试覆盖项目和终端。无需恢复协议栈。 |
| 2026-12-03 | `2fc98e1e9b5b0fef381101f0fad2c811647c3e89` | #67306 | agent_ui: Render ACP v2 descriptions as Markdown | 不适用 | — | fork 无 `agent_ui`。公共 `CompletionDocumentation`、补全菜单和 Markdown 的新分支由 ACP 描述提供值，现有 LSP 文档仍用原有类型。无对应用户入口。 |
| 2026-12-03 | `d551a5fd50ebb12188b2b168423a0832b4d56ac6` | #67346 | Fix hashing of signed zero in Pixels, RenderGlyphParams and DocumentColor | 已移植 | `0ca0780ed12ebd92883da7d5f0cd95f17433c973`、`cd81cd126f71e734dc2049023a468857849f1dd1` | 适配 GPUI、project 的正负零键和 fork 测试夹具。 |
| 2026-12-03 | `9bf75d543485f1778362fedf27faf245146da531` | #63322 | git_ui: Preserve selected commit across graph refreshes | 已移植 | `ca52912c6f647d18da736a664aeec51f213ea63b` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `b77f61f3e39776e91b8bd723d73a5db19ea0b796` | #67229 | icons: Remove unused icons | 已移植 | `85e919cb0c91d57031102bfd05f9cb7d8780629b` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `9d1a1bf541baa812f83f6a23fe38c7e9c9228ab2` | #67315 | dev_container: Run initializeCommand when restarting a container | 已移植 | `2ef527b756b20e4b8f223ea889760ad3680c61e8` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `78edf1df9794e55b68aa1af98cd728102300859c` | #67317 | agent_ui: Search threads by their displayed title | 不适用 | — | fork 无 `agent_ui::threads_archive_view`。项目和终端的侧栏筛选未被补丁涉及。 |
| 2026-12-03 | `d5b6a7f1ec4610dd58ee71a199581eed3ac5ada0` | #67320 | git_ui: Match git graph selection colors | 已移植 | `ec9f55cfbd40a02ae22f235adba8ce45a8b17b73` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `ac22c37e8619a5b48e1b0b60822c63534c974cd0` | #67357 | agent_servers: Retry ACP initialization with v1 after a v2 decode failure | 不适用 | — | fork 无 `agent_servers::acp` 的初始化、调试日志或协议协商入口。 |
| 2026-12-03 | `c671f77ffdb5c2ad20246c72c4251ac65342827e` | #67332 | sum_tree: Insert keyed items in place | 已移植 | `c8a70ba03af12b3f9b96e844f88abd958d2777bb` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `f00a94318c059f03892e04f82343e899fbfaa844` | #67323 | gpui_wgpu: Fall back to textures on GL without shader storage | 已移植 | `fd6bce93e13663627703958cb9394aa724649716` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `3a5180211a79a6157bc774d966436c56d6c1781f` | #67115 | Bump Rust to version 1.100 | 挂起 | — | QMR 构建、协作镜像和 Nix 固定在 Rust 1.98.1。工具链升级需要独立验证整套发布构建。 |
| 2026-12-03 | `0ad670e6ea1f858b37a92c3c70f0487742d5cce5` | #67308 | ci: Use edge snapcraft version | 不适用 | — | fork 的 `qmr_release.yml` 发布 Linux tar.gz。遗留的发布工作流和 xtask 也未找到 Snap 发布步骤。此修复无对应产物。 |
| 2026-12-03 | `5dea5cab32286f8e19bd5e2894b974a36b3ed7d2` | #67360 | compliance: Explicity install default provider | 已移植 | `7b28edfd9c8d881538ba7fffb2e5e339dad30f5d` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `42033befe68c1a73378a3fc15b8680715232090b` | #67268 | Do not notify settings observers when removing a worktree without settings | 已移植 | `41591010b0235ed39d57a8244cc184c1dadc0060` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `de3827f6e91a44c52c9655e319f74e0cbea6f6eb` | #67269 | Keep local settings of remote worktrees on project updates | 已移植 | `98bba91d85b81c41c1d804e2100a63194d54aa63` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `10113795dffdde78b274c9455fc9c1f3234bf564` | #67365 | anthropic: Support per-message reasoning effort | 不适用 | — | fork 无 `anthropic`、`language_model_core`、`agent::thread` 请求链，补丁未改变普通编辑器逻辑。 |
| 2026-12-03 | `c31063a050c987da77bf48053132600b91d383b0` | #67367 | rust: Adopt `trim_{prefix,suffix}` | 挂起 | — | trim_prefix、trim_suffix 依赖 #67115 的 Rust 1.100。升级后只迁移保留的调用方。 |
| 2026-12-03 | `d9089f4eacb16779ff1aed0098c4af38bba49056` | #67261 | ui: Re-render spinner labels only as often as their glyph changes | 已移植 | `d486b868e1dc1808c27f9528de8e2e05feaca671` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `d46358213a6db8b2b45ea37f4cac8aae9e5d01ee` | #67370 | linux_sandbox: Fix network checks in sandbox | 不适用 | — | fork 缺少 `sandbox_linux/src/net.rs` 与端到端示例。其发行物中的 bubblewrap 与此独立网络实现不同。 |
| 2026-12-03 | `1a391ced25745cbc82de8169eddb0e5b36a83935` | #67277 | Fix remote completion trigger context and stale completion refreshes | 挂起 | — | 静态补丁可套用，但缺基线前 #66936（a701d985a8）的按语言服务器选择触发上下文及字符的实现。先适配多服务器逻辑，再验证远端 GetCompletions 与菜单的迟到响应。 |
| 2026-12-03 | `6501df15765d66d6c2a2b66b1eb22434ccef3f86` | #67368 | acp_thread: Normalize line endings in v2 terminal output | 不适用 | — | fork 无 ACP 终端生产入口。公共 `Terminal::replace_display_output` 调用 `write_raw_output`，并有测试约定原始 LF 的列语义。整包将改变该 API，应保留原始字节接口。 |
| 2026-12-03 | `5a63e1a9e336ed0b4c15d0215f1e7f05c6ba3dca` | #67376 | gpui: Fix unit tests building without test-support | 已移植 | `ef0c96be33e64c6b9a16ba830a0e09dbea0ddc71` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `5e407587312349c6554f28035be99eb0e85f3e90` | #66918 | sandbox: Use a native AppContainer sandbox on Windows | 不适用 | — | fork 无 `agent` 或 `sandbox` crate。CLI 是普通 qmrzed 启动入口。共享 `GrantedWritePath` 仍序列化 `on_windows_fs`，引入 CLI 启动分派或删字段均依赖恢复沙箱。打包的 Linux bwrap 是不同路径。 |
| 2026-12-03 | `a4227490e1ddd5846670e0347023c45c1d91eb61` | #67377 | gpui: Fix a panic when an animation chain gets shorter | 已移植 | `dc54d4a5a5aa4ff63ff417948d15de73f7156735` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `8057df9a20f588a7226b95223c35e07a734ac02d` | #67371 | gpui: Schedule chained animations by their own frame cap | 挂起 | — | 原补丁使用 #67261 的时限调度。该前置及 #67377 的边界修复已在本轮接入，下一批可检验动画交接、计时器替换和新段限帧。 |
| 2026-12-03 | `90549abcfd5520eaa58d135aaf97b76570a3e566` | #67222 | gpui: Keep layout nodes between frames | 挂起 | — | 恢复跨帧 Taffy 布局节点需保留 fork 的绝对坐标缓存和像素对齐，验证节点回收及祖先失效。 |
| 2026-12-03 | `e224d55b90b976b951e23e34fa1072dd7c0a839c` | #67247 | project: Fix stale completion position in remote projects | 挂起 | — | 依赖 #67277 的远程补全上下文。待协议与菜单适配后再用锚点和版本校验处理编辑期间返回的结果。 |
| 2026-12-03 | `4aa53044fd5c2e98058a8e5b893b58d34b069c70` | #67380 | ci: Build gpui unit tests without test-support | 不适用 | — | fork 的 `check_workspace_binaries` 可接入。现存 `run_tests.yml` 的 orchestrate 限定上游仓库所有者，直接移植不会在本 fork 触发该检查。与 #67376 配套。 |
| 2026-12-03 | `58fea3d33581871a2dbf94344261bea918ec6c65` | #66001 | gpui_windows: Avoid synchronous system font refresh on startup | 已移植 | `f20b68e48b5db18999d23ff0565dac9e17a6c699` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `831229fe70bbb126d49cde0b703ae6a8b25893d8` | #67403 | linux_sandbox: Allow lan connections | 不适用 | — | fork 无 `sandbox_linux::policy::NetRule` 或对应 `may_reach`，不能应用于现有代理或 bwrap 包装。 |
| 2026-12-03 | `990491f0ea12ceab57a6174436795f5819ed2c67` | #67404 | Remove vendor-specific driver version queries | 已移植 | `08566ed8c258d45808a68781fc35a18dc2026557` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `c506354e4cd62212e8f61754b9d210e0577592d0` | #67406 | Avoid packaged PowerShell in the Windows sandbox | 不适用 | — | 依赖 #66918 的 `windows_psec` 与 Agent 沙箱 shell 选择，两者均缺失。普通工作区终端的 PowerShell 发现与之独立（见 #66687）。 |
| 2026-12-03 | `168964ea32451900149b5c15ccb2d515e4ecb936` | #66869 | agent: Add thread-only picks for the model, profile and thinking effort | 不适用 | — | fork 无线程存储、模型注册和 Agent 面板。公共 visual_test_runner 修改是上游 Agent 线程夹具字段，fork 使用自己的项目/终端侧栏夹具。 |
| 2026-12-03 | `6837f17378d7aae0435f57d1acb2392be217b214` | #67390 | gpui: Apply deferred content masks during prepaint | 已移植 | `4505a58b4cb3709a6d7e9d34e7c4de2ce0446091`、`cd81cd126f71e734dc2049023a468857849f1dd1` | 沿用 fork 的延迟遍历与回归测试夹具。 |
| 2026-12-03 | `d990d327bcb2d1ea7649eb68dbc12a84e4acb59f` | #67388 | git_ui: Keep vertical padding in the wrapped panel header | 已移植 | `6b61314cb36b3b1ec209ff3893033736f35b1f93` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `79af38b26c7571fbbdf84b8dd1f19d4426e58df7` | #67223 | gpui: Keep measured layouts while their inputs are unchanged | 挂起 | — | 先接入 #67222，再按字体代际、缩放、样式及内容缓存测量并验证字形布局失效。 |
| 2026-12-03 | `90c27c388c23265be6d2fc8e62a4f8254d01707b` | #67418 | docs: Update Java requirements to JDK 25 | 已移植 | `a5b1058b062049d840a63cc9a2421d788db2a1a3` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `b67017634da06aff58bc39bbaa02e29da611e131` | #66853 | Student plan model access docs | 不适用 | — | fork 继承 `docs/src/account` 旧文案，但 README 明确主程序无内置 AI。文档补丁可应用，只适合作官方服务说明，不能作为 QMR 功能公告。 |
| 2026-12-03 | `17fe8c6117eff6078628bd703a1c4330ab4151d4` | #67414 | Bump cargo-shear to 1.14.1 | 不适用 | — | fork 的 xtask 和继承工作流仍固定 1.13.4，没有 `agent_ui_benchmarks`。可只取工具与生成工作流版本，仓库所有者过滤限制实际运行。 |
| 2026-12-03 | `2b248e607288f229695be89ca2e73face27e5c54` | #66890 | Update Student plan copy | 不适用 | — | fork 无 AI 入门、云模型提供方或 Git 面板生成提交信息入口，现有 GitPanel 处理手工提交。同名公共文件无此项增益。 |
| 2026-12-03 | `36acbc678fb90ba37f443697c26897e3262813f4` | #66797 | sandbox: Close protected-path bypasses on macOS | 不适用 | — | fork 缺少 `crates/sandbox/src/macos_seatbelt.rs` 和 Agent 沙箱策略生成器，普通终端没有对应入口。 |
| 2026-12-03 | `6673bb0138c4a4cbb3e16d62aff6a56a8ed46457` | #67382 | ci: Run sandbox tests on Windows 11 ARM | 不适用 | — | fork 无 #66918 的 sandbox crate、PSEC 分派和被测套件。现存 `run_tests.yml` 又有上游所有者限制。单移 CI 任务无法验证本版功能。 |
| 2026-12-03 | `3b6227877ba97e1a8fb1a9072b15fa9859caede0` | #67426 | Show a repository's closed checkouts in the worktree picker | 不适用 | — | fork 的 GitStore 已扫描 linked_worktrees，但 `git_ui_core` 无上游 worktree_picker，定制 `sidebar::Entry` 仅管理项目/终端。QMR 2026.12.2 主动移除了该选择器。此改动依赖 #67187。如引入需适配 Git 枚举和远程协议，单独接入现有项目菜单与窗口切换逻辑。 |
| 2026-12-03 | `05c93905c57a70f4177a59281dd096ddcaf4a3fd` | #67383 | workspace: Close multibuffers without closing their files | 已移植 | `03cdb50acdfd454aa853b3ef3cbf07c3bd51f02f`、`b69204b9f06f5a56005b83bb478fe1cd91e33688` | 单文件标签按项目路径跨窗格关闭。多缓冲区与仅有 abs_path 的 InvalidItemView 单独关闭。见对应回归测试及适配提交。 |
| 2026-12-03 | `67c513c8a17dc04f6b49f28c390305ea56fd2d8b` | #67389 | git_ui: Focus the panel when there is no repository | 已移植 | `55731395e4826f7bdcfef075952b1fc9d7338664` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `e7d533615846258688e6b8134f1f3916eb7eb7ac` | #67372 | sandbox: Let callers keep system network services out of the proxy sandbox | 不适用 | — | fork 无 `crates/sandbox` 的 Seatbelt 策略，也无 Agent/ACP 沙箱调用方，补丁中没有独立作用于普通终端的改动。 |
| 2026-12-03 | `f02fe65230545b75e18c5c36e7d6ac74ae0470e8` | #64642 | ollama: Add thinking level selection support | 不适用 | — | fork 无 `crates/ollama` 和 `language_models::provider::ollama`，没有模型选择或构造该请求的入口。 |
| 2026-12-03 | `b0e921dadc50f4030d035a3280cd8082d0be9adb` | #67424 | multi_buffer: Speed up edits in multibuffers with many files | 已移植 | `608e9221092d7fba7ada463e491c852357e20179` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `2acb26ac1acef02b535c7f64f5653439e1c747e2` | #67387 | gpui: Make frame and input latency telemetry consistent across platforms | 挂起 | — | GPU 动画帧依赖基线前 #66896。需协调各后端时钟、窗口可见状态和 fork 限帧接口后再比较延迟统计。 |
| 2026-12-03 | `aa06397a1d88189b779b3c781c3e6835aa0cb888` | #67431 | workspace: Keep pinned tabs when restoring past max_tabs | 已移植 | `0234ecb7671545d2a3bce0faaeac365c99d6960a` | 沿用 fork 的可选恢复任务，省略无对应功能的沙箱夹具。 |
| 2026-12-03 | `f614e6ed9ae658297be8d494e8a96b396a27d152` | #67374 | sum_tree: Build an empty tree in one pass when an edit fills it | 挂起 | — | 基于 #67332 的 SumTree 就地插入。本轮已移入前置，空树批量构造可在下一批验证删除项及重复键行为。 |
| 2026-12-03 | `c016f436e60bfa5105de53837935e9de94eb0867` | #67255 | markdown: Skip the window-wide refresh after parsing once the element is painted | 已移植 | `64b525c7055c32ff4b8312e6b25607d5ca2c34ed` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `0be6d5990f9f6e3917464603a99808502cc824af` | #67435 | Remove deprecated `package.authors` from Cargo manifests | 已移植 | `6a0766a05e2ccb12709c169f2a4da6324a54f015` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `335d29c6d93bccf0814e52dd1445e13c5b204e57` | #67437 | sandbox: Let embedders name the Windows sandbox launcher | 不适用 | — | fork 缺少 `sandbox::windows_psec` 和 launcher 入口，依赖上游 Windows AppContainer 实现 #66918。 |
| 2026-12-03 | `f98c2c100d217ace3ca99564cfc4573612d43d47` | #67319 | terminal: Highlight links on hover in mouse mode | 已移植 | `3ab035e2235a76502b58f5065484495d6ffb6213` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `2664a0aa1eae5dabf8f8273c03f88d53061ca7dc` | #67395 | agent: Speed up locating old text in large files | 不适用 | — | 改动限于 `agent/src/tools/edit_session/streaming_fuzzy_matcher.rs`。fork 已移除此工具，普通编辑器查找不经过该匹配器。 |
| 2026-12-03 | `fa6e2e98c703d6fa65aef299d4f07ddc28b8a466` | #67361 | gpui: Remove `.unwrap()` on every GPUI entity borrow | 挂起 | — | std::mem::DropGuard 依赖 #67115 的 Rust 1.100，当前 GpuiBorrow 仍使用 Option<Lease<T>>。 |
| 2026-12-03 | `77228009dd267dcf8ab9a20eef5802b2a8ea4afa` | #67443 | gpui: Add BoundsTree test suite | 挂起 | — | 需先适配 #66810 的 PrimitiveKind 绘制顺序，再将测试与后续 #67446 对齐并验证内阴影。 |
| 2026-12-03 | `ced6b5e2cd906fc432b98965572e2bac674647ab` | #67258 | bedrock: Rework the provider around run-time model discovery | 不适用 | — | fork 删除 Bedrock、language_models 和模型设置模块。Cargo 工作区与标明上游专属的 use-a-gateway 文档仍在，SDK/锁文件变化服务于被移除的 provider。 |
| 2026-12-03 | `f38d614b4b58bb44cc19d08ef5dd3efba918f9a3` | #67425 | Update Docker logo | 已移植 | `d4283c06936642750ffc37f25309a6ab81657b26` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `e84c6c61adb54bc6140a85b307d18cf970c24ab5` | #67457 | Document hosted Gemini 4 and GPT-6.2 models | 不适用 | — | fork 的 `docs/src/account/zed-hosted-models.md` 仍是较早的上游目录，未提供对应托管模型入口。只涉及参考文档，后续 #67660 又调整 Gemini 价格。 |
| 2026-12-03 | `cd585371e8bf275664f4ae3434bb1e0a7fe6b7e9` | #67423 | gpui: Bump resvg and usvg to 0.49 to fix an SVG filter crash | 已移植 | `c3d9b18e19da05f57f1dccdcccd124fc69558d9d` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `552644414c580ed540f027f6439881ea5c88d02a` | #67467 | Bump Zed to v1.32.0 | 不适用 | — | fork 在 `crates/zed/Cargo.toml` 使用日期版本 2026.12.2，直接移植会改变发行编号。上游在 #67747 又升至 1.33.0。 |
| 2026-12-03 | `65bbc884e995e9ad9fb0e768ead53e1bec638ed4` | #67394 | editor: Search full lines in Vim visual line selections | 已移植 | `8f9bceb151a4125d40b9a4e69f7944cd028e035f` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `4c29482f0a2c8a3011b2bd36fd2cfc8c988605e5` | #67474 | google_ai: Default citation_sources when Gemini omits it | 不适用 | — | fork 无 `crates/google_ai` 的响应结构及反序列化入口，普通项目引用和 LSP 功能不涉及此补丁。 |
| 2026-12-03 | `a6ade22288670bf8062677862da62edb839a46e6` | #67393 | file_finder: Skip the active file when matched by its directory | 已移植 | `f1e63b2bfa33692750e9950986fae4993b34a212`、`2a3982fea843f0dfaa85e671a94c7471940a5da2` | 文件选择器覆盖 fork 可产生的 History / Search 匹配。目录匹配当前文件时也能跳过。上游的 Absolute 分支返回 false，fork 目前无此匹配类型。 |
| 2026-12-03 | `32062546d514d3955939ae408ed5c3c75f2f2111` | #67440 | project: Drop per-buffer LSP data when a buffer is released | 已移植 | `580009fd8146206484899058b16cb3a5c50348fb` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `89722948b89b5c35bbf963721d5148384b75c712` | #67471 | terminal_view: Draw tab cells as spaces | 已移植 | `6a51b392887bd8f6bdd08078167d586f710ae6bc` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `aeabc0823d09452d4c06b4a8e6c64f86df0e0d63` | #67293 | fs: Reduce time spent matching event path ancestors in `watcher_ids_covering` | 已移植 | `3611c9a9e13390507db0b1c1d80e6d265ef27b51` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `dc1a4bfd0582ff16f8d45ea405185dec5ef3a751` | #67078 | trusted_worktrees: Fix case-sensitive path comparison on Windows | 已移植 | `e18bd066b38b48b1bcc5283c90e7842429e0a2a0` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `6ba65ce3be7fc08eec910088ea1472174aa4a002` | #67378 | crashes: Update crash-handler to fix child processes hanging on macOS | 已移植 | `3a9ce9e0957be521b505187f40b5adb0d419eb13` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `8aeb64f7444d25e91e3369bf7f4985d03bf336de` | #66071 | dev_container: Respect readonly mounts | 已移植 | `622654cb3a085223859d47a90c96bdfeb96c0551` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `a3ce8d5e88e35697b2ba1cf9cb3c6816089b8281` | #67470 | search: Replace from the editor while buffer search is open | 已移植 | `4696bbc3d13c7120933a758bcc9fdaab4fe7b866` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `fd0b7732b8da3ef65ea210fb8d6b2eb82857df1d` | #67493 | search: Align query input text with the filter inputs | 已移植 | `c19ef1a2afa6ed15b152849e023e85bf45debc97` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `e4fa16422543ab77b129d7f4ad825630b993ecdd` | #67356 | Keep FIFOs in a project from stalling the scanner and git jobs | 已移植 | `79ce4bac1afa8ec5a3e6a561f49076ba56d82fb2` | 移植普通文件检查至仍使用的扫描、Git 和设置路径。Agent 专属路径已移除。 |
| 2026-12-03 | `8202394e984087c42906aafbf44ff267ab8aff1e` | #67122 | path: Find the first differing byte in RelPath::cmp with XOR | 挂起 | — | 基线前 #67023 才引入 RelPath 分块比较。现有 components().cmp() 没有可替换的块级扫描。 |
| 2026-12-03 | `bbde02be430d018f2c590671d22f89304be03d8b` | #67392 | markdown: Select one line on triple-click in code blocks | 已移植 | `a669d0651920391fe46113379e23cd610c42c012` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `cd848a6671d5929eac22dd505a6ac90184cc906e` | #67477 | Update hosted Claude model references | 不适用 | — | fork 保留标注上游专属的 AI 隐私文档。新增 `docs/AGENTS.md` 规则默认向 main 提 PR，与 fork 只向 origin/dev 提 PR 冲突。参考文档更新可独立评估。 |
| 2026-12-03 | `9727b5a7f6ff3880b1addd537a603ae1809533da` | #67492 | devcontainer: Only set user with chown | 由后续实现覆盖 | — | 后继上传实现在创建目标文件时使用远程用户身份，省去事后修改用户和组。 见 #67528（9ef9e25b3f52）。 |
| 2026-12-03 | `03a874000c6e6c373a84797f0636019ce0c6f5cc` | #66581 | dev_container: Fall back to process environment for localEnv | 已移植 | `7fea1171ac37949c791a6b03195cc98b7780de46` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `be8084623bdee15143ea5d131476ec4685795e81` | #64025 | dev_container: Support array and numeric feature options (#63978) | 已移植 | `f1bef5f474cb0877bac7d45e2c08539004d2eea3` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `a0e666ae930a85ab38947e2d49222b0ea99f1c2f` | #67158 | vim: Show yank highlight in characterwise visual mode | 已移植 | `c888bbf8b83326dfed88b96ea946cc9181dac087` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `961ac220b8b65c293ceee59444ae0df7e2ff0708` | #67516 | outline_panel: Apply default expansion depth to outlines loaded later | 已移植 | `bbd3da678c4499d346a0ee389ed5bdb72b4b926e` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `150c2aaeca8778c2759bba92b19247b0901d536f` | #67508 | editor: Improve performance with many cursors | 已移植 | `4cb397a6456b7e11a16a62b9e372cf946bc55058` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `b47d9288336ac4a37d6365ca753ada32dde2b618` | #67156 | agent_ui: Fix subagent card staying failed after a successful retry | 不适用 | — | fork 缺少 `acp_thread`、Agent 会话模型和 `agent_ui/.../subagent_card.rs`，没有该状态恢复或展示入口。 |
| 2026-12-03 | `46375fbf64574f01dc08fd2d2998aa7bbb7f0377` | #66866 | gpui_linux: Fix X11 file drop position with display scaling | 已移植 | `b322e340054e2ecc147492dab965113fd9a64a6f` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `ae31872139cb5badeb879ded17ec0ac3eaf36354` | #63613 | remote: Fix switching git worktrees inside a dev container | 挂起 | — | 上游按每个 IO 任务回收 Docker 代理，同时把 DockerExecConnection::kill 改为空操作。fork 有模拟断开入口。需保留其行为或先决定取舍，并验证并行工作树关闭与真实重连。 |
| 2026-12-03 | `ed8dc1b6ca115f3ce70117ebb448dfb61ea030bf` | #65778 | Fix TCP-based debugging in dev containers | 不适用 | — | fork 已移除 dap、dap_adapters 和项目调试器。公共 Docker 传输、proto 与 remote_server 还在，`build_command` 仍忽略 port_forward。若只希望拒绝不支持的转发，可独立适配参数检查，完整功能缺调试调用端。 |
| 2026-12-03 | `da3a2740330a76c4c5985a4e34186962b5486db4` | #67486 | gpui_macos: Replace CAMetalDisplayLink with CADisplayLink | 不适用 | — | fork 的 `WindowFrameSource` 是每屏共享 CVDisplayLink，MetalRenderer 自行取 drawable，未引入 #65472 的 CAMetalDisplayLink。原故障路径不同。采用新后端需适配计时接口并保留旧系统订阅及释放保障。 |
| 2026-12-03 | `e5f67788a86a3b9981e3b26e4c29ae93060b3d9a` | #67528 | remote: Upload dev container files as the remote user | 已移植 | `9ef9e25b3f5234b0881c0606f4d5da1c2bcb0a22` | 使用最终的远程用户上传实现，取代 #67492 的中间 chown 方案。 |
| 2026-12-03 | `72bad71c4125e0d5ae84f03df91cb05f786501dd` | #67559 | editor: Improved performance of multi cursor edits within tsx/jsx files | 已移植 | `8b83ec3c8f849f0f3d77b35d6247b86300deed0e` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `11e4141daab052916566e2f617f128b15b5b7d1c` | #67549 | editor: Reduce frame time with many cursors | 已移植 | `abee96c554cdb2d65e359fb4540be0702e2703c6` | 保留独立的多光标渲染优化，按 fork 的滚动条实现适配覆盖。 |
| 2026-12-03 | `8795f8f3b0af7af6be60555314196c4bbe065ae3` | #67575 | Update `Pyrefly` documentation | 不适用 | — | `docs/src/languages/python.md` 没有 Pyrefly 小节，内置适配器 #44262 亦缺失。默认 Python 配置已显式排除 `!pyrefly`。待引入适配器后再采用内置使用说明。 |
| 2026-12-03 | `b0aa2a9a4104a5df9208b503dea19d1192cf55f7` | #67574 | editor: Sync git blame once per buffer in blame_for_rows | 已移植 | `067e803350a690c29e14be28c2152138490d2cbe` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `d1db0e7288eb1865d3a12e22f5a5342745b30c09` | #67570 | editor: Compute sort-lines keys once per line | 已移植 | `3234e84109b3612f78f2d9093950ecc95cadc24c` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `82f4d197c848804207c2850f6771f2cbe22aa888` | #67572 | worktree: Remove unused PathEntry::is_ignored | 已移植 | `e870d61f3bceacafa84416661fa6175e266fe2c4` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `f99301cdff929ec9f499e1dbd951e471d11e17f1` | #67568 | livekit_client: Reuse the pixel buffer pool for remote video frames | 已移植 | `06d82743b9ba95ef6ec55d39fd33b602594bb8f4` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `0f009536a0262b3c0e1e10d25ad87162bab43a7f` | #67573 | language_core: Break reference cycle in the text highlight cache | 已移植 | `784718b4f0b38d9519e8c98bbf71e4cd7ae888f7` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `ec7624f16526fe9756bcb9e097e6a38c4d919d23` | #67584 | editor: Improved responsiveness in large multibuffers | 已移植 | `9c849c3976f13009d4b92c664f41d2d33be3dd6d` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `1ee5d079e0c70319134f3579db345be210b808bb` | #67581 | settings_json: Fix panic removing first array element | 已移植 | `6e8b8f39319bcfb72d47d8c36ac6eb8b5277adbc`、`c826910671a094690dc4c2e8cab97ef9e77e61e0` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `9fa23a0cf0d173f29afc19998b029855ba298326` | #67593 | editor: Avoid unnecessary traversal in zero-column mapping and range summaries | 已移植 | `7ea8276598e272c4314d7b268160479d8e549372` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `fff0e178b4936f6753de84bff4213ad768ba6f22` | #67612 | editor: Improved performance by sharing display snapshots | 已移植 | `013d30a35681f0b1540284b767b8a084c1ecbc6b` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `06e8349f72605d35a4f21557638fe28c657a7e83` | #67555 | keymap: Make shift-escape close git and debug panels in JetBrains keymap | 已移植 | `19a3fb15ddfb6fea0db49a48dcc97a76342d329e` | 移植 Git 面板及对应键位，fork 无调试器面板。 |
| 2026-12-03 | `f83299f6a2b1054a5a432dac74053b721795221c` | #62271 | devcontainer: Fix postStartCommand shell escaping in marker script | 已移植 | `ae2621e308c8626db0f3599640eb4870b552ae80` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `a36d4850f3c087bfef8a3552e2e15d72d97efdf4` | #58500 | Relabel mounts for podman/buildkit cases, to account for SELinux | 已移植 | `e9c510bab91d04f73cbb5436f302004fa43139e7` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `7f4c39105c9384a212c0306d4f713eec2903eda6` | #67608 | dev_container: Fix empty image user fallback in dev containers | 已移植 | `bec52ee1c5c5266d50ac6c576d31119da306b292` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `008f850512daa8334231736c5230f27dbde3048b` | #67630 | Fix/linux resize cursor hitboxes | 已移植 | `0353f9a9337ca05c2721313cea124842b8090d4f` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `f62708284d890e7fed38ebb06e0a022e15d85158` | #55076 | editor: Fix half-scrolled sticky-scroll headers in transparent themes | 已移植 | `02eeea32b7b4e739e96e0e57c04594b4a71bf4a2` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `eadc1a4897a7939533982cfbb1d22e9436a82d94` | #67624 | open_router: Send "deny" for data_collection instead of "disallow" | 不适用 | — | 缺 `settings_content/src/language_model.rs` 和 OpenRouter 请求提供方，仅保留网关文档等资源。没有对应的内置请求需要修复。 |
| 2026-12-03 | `b2cff463b0e8e446165fef6d441270b2e1446aa9` | #67632 | git_panel: Always render the tab bar | 已移植 | `41c30d5c5ea74d2df3f6c59cc6e57800033665a3` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `b1139a1fd71931326a903ce486ebab8c6a9175c8` | #67626 | git_hosting_providers: Fix GitLab merge request link for commits with a body | 已移植 | `c824eee3d08fa9e51bbfc700aa0aab31243b418e` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `0087d6bdcdc15d3e01324b77c3a2e71c9dc9e62e` | #67592 | shell_command_parser: Slice command prefix display by char indices | 已移植 | `602ee7794ce6560e37ddac376a2c55900bea730c` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `eb18cb1e2e848baf8cd77778589fa68165d1bdb6` | #67625 | python: Inject SQL into the first statement of a block | 已移植 | `3b83338a0a5e4098cbf17a8a2bdfe59a7723113c` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `88190608971aeb627a0e573b05bc503b4c0cb30c` | #67638 | multi_buffer: Stop walking every excerpt on each frame | 已移植 | `beac36ae8fa374b99f6e5e58076fe086e4636e82` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `88e9dce0e4901a96f46b889925437b98f5acd11a` | #67607 | Prevent terminal text rendering jitter when resizing the panel | 已移植 | `83f8f8a5dd14079003909f18be6312ee309ac4e5` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `9c31b31d665a3f07972e1c3f0ec4fb2c9765b5ad` | #66930 | theme_selector: Add support for holding alt to preview original theme | 已移植 | `e8bc3772412403bf26c67dd3be1fc442b7f6bc75` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `42c776f3becac5f4f5f07643c8281accdf19b53e` | #67637 | Update community champion list | 不适用 | — | `.github/workflows/pr_issue_labeler.yml` 有此名单，但 job 条件限定 `github.repository == 'zed-industries/zed'`。对 fork 提交的 issue/PR 无运行效果。 |
| 2026-12-03 | `a6e2476913483d02a8ade0b411a6b9086346dc34` | #67514 | agent_ui: Keep terminal permission actions visible for long commands | 不适用 | — | 仅改 `agent_ui` 的会话视图及测试，fork 缺上述模块。工作区终端没有此授权卡片。 |
| 2026-12-03 | `9f2b32cf31cde408798e321fb0fcd48c47c61590` | #66282 | gpui: Preserve grapheme clusters when truncating text | 挂起 | — | 缺基线前 #64624 的字素簇测宽能力。待 LineWrapper 与补全菜单可按同一字素边界截断后验证。 |
| 2026-12-03 | `a733bee2450c64be92a98624aab0211795ceb3ab` | #67585 | gpui: Track entity update callers in GPUI borrow diagnostics | 已移植 | `6cce7bbdbf0738e31a2ddb33cb5a7955da84a7a1` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `e442ac5b7dd64dba7b898dcce325ec5ef79b0d11` | #67631 | gpui_web: Honor transparent window backgrounds on WebGPU | 挂起 | — | WebGPU 透明表面依赖上游 wgpu/naga 成对修订，需与 QMR 当前锁定版本及 Vulkan/WebGL 修复一并验证。 |
| 2026-12-03 | `60de3892e87860401b8a9340918d6ec1113f85c7` | #66287 | Use native notifications for agent and terminal threads | 挂起 | — | 工作区终端已有主屏、全屏幕分发和聚焦撤回策略。采用系统通知需要处理这些行为和 QMR 应用身份。 |
| 2026-12-03 | `66f903806ba73e19abe6a11333dd285bc6e8a124` | #67646 | sandbox_linux: Add negation patterns | 不适用 | — | 无 `crates/sandbox_linux`、路径策略解析器或 Agent 执行入口。仓内 bwrap 打包与测试脚本不消费该策略。 |
| 2026-12-03 | `1dcf2e7fab80f735a8601348e6410fc49fbe8298` | #67538 | Stop reporting every git failure as dubious ownership | 已移植 | `8234192cea5736389adc650dc7353ef99385f9f2` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `5e0441335b1c2f30a2473b77402b804de853559f` | #67494 | db: Detect databases migrated by a newer version of Zed | 已移植 | `5ec0e4382527457682bcbb16f37d3393f7602bd7` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `579a992fa05b4e28a3c76f503ba9bd8abc63808c` | #67636 | gpui: Reduce workspace dependencies | 挂起 | — | GPUI 依赖拆分、集合实现与 tracing 订阅有跨平台影响。先核对公共 API 和 test-support 构建图。 |
| 2026-12-03 | `7c1eaaa3677c91ea88af17b8d4700c7f02a7c01a` | #66470 | gpui: Use four-space tab intervals on Windows and Apple | 已移植 | `df45d87253bf7ac88497f12dd7f88e214ce7b30e`、`5beee7135c80557ea343f655bb3d8eb6d01cc94e` | 保留 fork DirectX 字体构造方式与现有字体降级逻辑。 |
| 2026-12-03 | `90044a96850417fc8ffa2c119d092f7e797f47c9` | #67654 | cloud_api_types: Add the Delta plans to `Plan` | 已移植 | `c2ecd5afa298d944cb3e1d5d184991ab39c72f24` | QMR 共享账号类型采用最终 Delta 枚举。与 #67662 合并，省去托管 AI 专属流程。 |
| 2026-12-03 | `cbe7f44373367c98f35bb944001f85cc074eb208` | #67511 | Apply settings profiles only on confirmation by default | 已移植 | `78ba0a3cd6fb32cbf48907756be2b73902119be2` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `7bd9ab53a1de034e8d086a332b7cd7feda17bfd6` | #67655 | gpui_wgpu: Fix panic on OOM during surface configuration | 已移植 | `7e815745b2b31aca36b7d5044813f8e9cf856361` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `7ac54b354902618be46dccf90c06edffdf0b87dd` | #61507 | git_ui: Show staged or unstaged diff in solo diff view | 已移植 | `a5a0801f232011513407ddd061201767d430b6f9`、`c188fe1bdf753cccdfc61ace1d53f6999d7bb6fe`、`48d079a9b31b2f3db99e6beda3cef6695f0816f1` | 选择器、标签与工具提示使用 QMR 的本地化入口。 |
| 2026-12-03 | `3ee90a227820625a1ab22dfb22b665a82dcf0d39` | #67657 | debugger: Keep Chrome open when debug targets exit | 不适用 | — | fork 缺 DAP 适配器、`project/src/debugger` 和 `debugger_ui`。补丁仅涉及这些路径，现有浏览器打开流程无此会话。 |
| 2026-12-03 | `b2b73317100f23c78037ccd072daeafea9b6d70b` | #67660 | Update Gemini 4 Argon hosted pricing | 不适用 | — | `docs/src/account/zed-hosted-models.md` 仅有旧表，缺 #67457 的 Argon 行，fork 无托管模型提供方。仅在维护上游产品参考文档时随 #67457 合并价格。 |
| 2026-12-03 | `eadffde6e96b08b7016f44cdaba81d62a91198f2` | #67664 | Remove dead code, orphaned files, and unused config entries | 挂起 | — | 上游删除的 move_to_project_path 仍被 fork 的 project_diff 调用。需逐个核对公共代码、配置与 fork 仓库规则。 |
| 2026-12-03 | `356a43efb8fcf49f9c22d81a5df5c47ba9f1f6db` | #67671 | gpui: Add App::set_restart_arguments | 已移植 | `9eb0bd940664fdc888ec86909bbe20cf30230f06` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `6a55b1cc65b3eadd6134174b4ab202b47bba0641` | #67673 | editor: Improve performance by sharing display snapshots with breakpoint indicators | 已移植 | `782db0386310a01c30dcf0915bcabf2ad31aa671` | 共享显示快照用于现有书签路径，已移除的断点 UI 无移植入口。 |
| 2026-12-03 | `9a1128236c49bf49e3e866be655f129838ab6e7c` | #67676 | Don't obtain an LLM token on the Zed Free plan | 不适用 | — | fork 缺 `client/src/llm_token.rs` 和云提供方。`UserStore` 仅保留 `edit_predictions_excluded_from_plan` 等套餐信息，目标后台请求不存在。 |
| 2026-12-03 | `48293a780e93c758b15fe947a6a8e235fa6bde91` | #67686 | gpui: Route mouse presses over native views by the usual hitbox rules | 挂起 | — | 缺 #67311、#67316 原生视图合成和事件分发前置。当前平台无相应的鼠标命中入口。 |
| 2026-12-03 | `55fd8046c71d7530c7038e1fefa82baf9ab8561a` | #67680 | Remove dead code, orphaned templates, and stale config | 挂起 | — | 先核对 fork 仍调用的 pane 搜索操作及 PaneDivRegistrar，再划出可以移除的孤立配置和文件。 |
| 2026-12-03 | `60852b679a20f70c0c0ab91286e7a7dce17452d6` | #66556 | gpui: Sync system window tab groups when a window becomes active | 已移植 | `e278ddd6d89b5aa519b7cacf4b851cbc4e3b24ee` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `824b0f182551f0f4020370a0114738cf35bd239e` | #66687 | Use MSIX PowerShell execution aliases for Windows shell discovery | 已移植 | `f5b81aaaaf8b43d6a3fc0deed2243b0b15e009b5` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `9375f21c2ddb534db23c98cfce98a1e04c2303a3` | #67683 | docs: Clarify diagnostics settings scope | 已移植 | `cbe23ef70804b5135d941ddc62798101f3cf8bb7` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `65ca41bc48871a96a76f59b4611c85852b6547f0` | #67678 | settings_json: Fix key_path shadowing for deeply nested short keys | 已移植 | `24d8ba677d3c20035a4444fd0b9d05dcb136c8f3` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `bedb37f6da7ee27b6d3021137eeecbb0b4a59748` | #67659 | Fix GPU sprite atlas memory leaks for images and animations | 挂起 | — | 需协调 App::drop_image、多窗口所有权与 Metal/WGPU/DirectX 图集回收，验证动画和关闭窗口后的显存。 |
| 2026-12-03 | `b9424ad2ec1bb7d4935d2a167312b91fdd17ab82` | #67667 | gpui: Place each glyph from an anchor when painting a line | 已移植 | `0bd464dcb51504d6d794587f901526c591f9c060` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `68f99572b04e14fa453793a1c3343a61f6ac0567` | #67696 | Fix Google AI response deserialization when role is missing | 不适用 | — | 补丁只改 `google_ai/src/google_ai.rs` 中的响应类型和测试。fork 已移除该 provider，没有对应的反序列化入口。 |
| 2026-12-03 | `6e4a512d3cca4af03edc71567625de66e04e8a01` | #67500 | outline_panel: Fix empty icon shown in place of chevron in directory entry | 已移植 | `aacecbe91a2939655c351651ea3cd4254ef06c80` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `73cbec34cbd4a78180aee019643da09ed401d5c9` | #67446 | gpui: Make BoundsTree self-balancing and take advantage of SIMD | 挂起 | — | BoundsTree 与绘制顺序依赖 #66810、#67443。fork 的内阴影单独计算边界，需验证批次重排。 |
| 2026-12-03 | `95d025b54fdadd69eec3f1d59ca170777d3c0620` | #67224 | editor: Measure auto-height editors only when their rows change | 挂起 | — | 自动高度编辑器依赖 #67222 和 #67223 提供的 request_keyed_measured_layout。 |
| 2026-12-03 | `b4f9ffe2bd0df5f90dd47ae2b3eb7e433734526d` | #67662 | cloud_api_types: Remove `delta_trial_started_at` from `PlanInfo` | 已移植 | `c2ecd5afa298d944cb3e1d5d184991ab39c72f24` | 与 #67654 同一整合提交采用最终字段集合，未引入早期试用时间戳。 |
| 2026-12-03 | `0f03b8cc58d15bcf617489822fa5840832258e06` | #67693 | gpui_windows: Allow cross-compiling Windows release builds with preco… | 已移植 | `c761ae5d1bbbf6204f91a16e0dcab190762abbc2` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `4310129d937c7b1eb40f0d47b626aa5fefc072b9` | #67540 | Update GPUI xtask to create a more detailed publishing plan | 不适用 | — | fork 的 `xtask gpui plan` 打印依赖顺序，`registry.rs` 缺失。依赖基线以前的 #67278 注册表客户端，且应单独确认 QMR 是否需要发布 GPUI crate。 |
| 2026-12-03 | `577a26b78aa5bc63b094eb4cec0506aa7c735608` | #67541 | Add GPUI xtask subcommand to modify crate TOML files | 不适用 | — | fork 的 `GpuiCommand` 只有 `Plan` 和 `Why`。需要 #67540 的发布计划结构，当前 QMR 应用打包流程没有调用这一命令。 |
| 2026-12-03 | `4a7dfe08d41f348bf56edca7a4671011101f35c2` | #67543 | xtask: Add GPUI publishing workflow | 不适用 | — | 新工作流限定 `zed-industries/zed` 的 `main`，使用上游组织身份、注册表凭据和目标仓库。fork 的 `qmr_release.yml` 发布应用及远程服务端，以 #67540/#67541 为基础的上游发包工作流不适用。 |
| 2026-12-03 | `9393b686a1839ca6037d566d288865c9901a265f` | #66681 | gpui: Fix tooltip appearing over the wrong element after scrolling | 已移植 | `be8f10fe1841ac9189da4f75efe0bd331cb1b3ef` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `cdabdc59858ee53d939a3315bc8e0db899ee192d` | #67692 | git_ui: Replace commit editor layout booleans with `CommitEditorLayout` | 已移植 | `bf6b5d5349abf474ef88e7ccd7100a3961ad6f22` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `1b88c16c8d6f57fb086ea5a19e833fea31e3df63` | #67265 | Fix inlay hints duplicating on language server restart | 已移植 | `92363e9782c28ab2672938ad17b94ef740d6267d` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `88ee8d15a145b630a6a671c5ac2d7ca9a95d2055` | #67266 | Stop endless `call_hierarchy` prepare requests after server progress | 已移植 | `7e1cd4b8940fff12c5c0bd64893cc40e18a1f80f`、`29171248b0bcc31d5126effd5e0b0f152d7cd926` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `788005751b11d03d95a8a60118bc964d22d49048` | #67428 | Respect indentation settings when organizing imports with vtsls | 已移植 | `56096a709b25a0a6f274543541d10f453a264a84` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `a446e3572e436b9ddb355c2b71d82be81612817f` | #67704 | linux_sandbox: Generate synthetic IPv6 addrs | 不适用 | — | fork 保留 Linux 发布包中的 `bwrap`，但缺 `sandbox_linux` 的 DNS、broker 和网络实现。发布二进制与此 DNS 路径不同，本项没有运行入口。 |
| 2026-12-03 | `c7bb7fe2f8138f8c5fc4cd09a780833530aaea44` | #67705 | audio: Close output stream after idle timeout | 已移植 | `8f491d3f072ef552c1795f742646bbc5fb1492c5` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `680376087671849ad3f9498fad9f7150fe39453f` | #67708 | Update async-tar to 0.7 | 已移植 | `19a73fd270b2487f9c0ff85f164cccc2cf77b662` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `c016feb790c1f1b4fa8a366d2ed5167b9e0876af` | #67710 | editor: Restore right-biased cursor movement for on-type formatting | 已移植 | `dd84f83c6d1650c687bec1ae24c7bae2e526f1dc` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `e09d1f018fca98faff8e8eb3c8beddf9d29e2231` | #67715 | Fix the community PR board for popular PRs (100+) | 已有等效行为 | — | 仅供上游组织使用的看板查询已取 __typename，fork 保留独立的 reaction 分页实现。 |
| 2026-12-03 | `5a182ce1a0a028381019250001fa11f9131d9f1b` | #67723 | sandbox: Skip PSEC-unsupported fixed drives on Windows | 不适用 | — | fork 缺 #66918 新增的 `sandbox/src/windows_psec.rs` 和 launcher 入口。补丁局限于该后端，对当前 Windows 终端无对应改动。 |
| 2026-12-03 | `bd9596a68254939c0329593d0987bd04c05712f2` | #67718 | collab: Use a project transaction for language server updates | 已移植 | `efc810b13f6bf453e90df6debd44911038be852c` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `383727c80abb64256aa8f933446b1f1c2018b75d` | #67513 | editor: Use selection start for go to definition when text is selected | 已移植 | `48a880db362648ee79f382d2dbfd5d113209addd` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `2a1fed50ce8dc9e662fd0035ec577481f90fba25` | #67733 | Optimize Windows time formatting | 已移植 | `d0d691956312eac1e3294ae1663faf44490589db` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `f0c12aa2b0ca863824f64ec64c00852835931458` | #67738 | gpui_windows: Post toast notifications outside the caller's app update | 已移植 | `d731fdc8db8917111c83fe01b6931a708e8958ff` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `1e928b8fb744dd1c66b30fa75bf3530b9c4b6457` | #67739 | file_finder: Fix absolute paths for Unix remotes on Windows | 部分移植 | `1f131897efa02915f8864e85cd53828509bea596`、`dbc230e22f4e461cc96cb922cc8341e2cc4a7359`、`63c733b2a3d46c1497c505c3f6895c994194665d` | Windows 客户端可以正确解析 Unix 远端工作树内的绝对路径。本地 Windows 路径处理沿用原逻辑。工作树外文件的显示与打开仍依赖基线前 #66227（483b746b56）的 Match::Absolute、选择器与工作区打开路径，需补齐后验证。 |
| 2026-12-03 | `ce4f6196546f5df075a4a82d6b4a7481c6e30f60` | #66680 | gpui_windows: Don't draw the system border around pop-up windows | 已移植 | `af1d6b8b0bee07b82748534adee0344dbe662cc5` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `a0fa6e1d385231fee87bf8bfa7f309f9b582008a` | #67737 | Fix searching for project-external files in agent completions | 不适用 | — | 修改只在 `agent_ui::completion_provider::search_files` 及测试。fork 已移除该 crate。通用 Ctrl+P 的路径问题另见 #67739。 |
| 2026-12-03 | `990565e563c9973425dac6dd72606b0d2dd9e21f` | #67539 | gpui: Detect color glyphs from font tables | 已移植 | `30e31e9d2aba92e10c63c38694ed9727dc77a242` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `1a3f9de444956e28a311aba3ed87ccc0086626eb` | #67329 | project: Reopen buffers in language servers when their worktree root moves | 已移植 | `5c47fae190709b5926f239b2cd3b98c599877905` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `f5644237bcfa1fae4e6f76734db22492127e78bd` | #67747 | Bump Zed to v1.33.0 | 不适用 | — | `crates/zed/Cargo.toml` 为 `2026.12.2`，QMR 发布脚本要求日期版本、锁文件和远程服务端标签一致。与 #67467 一样跳过上游版本号。 |
| 2026-12-03 | `c7f714d9e4f417b0d8481d830a3c8fccfe8e4e25` | #67735 | Document how to remove an external agent | 不适用 | — | `docs/src/ai/external-agents.md` 是遗留页面。fork 没有对应的 `agent::OpenSettings` 操作入口。套用文档会指向不可操作的界面。 |
| 2026-12-03 | `1b4de943e03e6df1dc55863902ae11cb7d18cbd3` | #67748 | languages: Exclude Pyrefly from the "..." language server wildcard | 不适用 | — | fork 有 `is_opt_in_for` 和默认的 `!pyrefly`，但 `languages/src/lib.rs` 未注册内置 Pyrefly 适配器。上游入口来自基线以前的 #44262。引入该适配器时才需这条规则。 |
| 2026-12-03 | `ac5625d58169cdafb176c7f37427a89dbe6abd34` | #67202 | Add macOS Quick Look to the Project Panel | 挂起 | — | macOS Quick Look 依赖 PlatformWindow 预览接口及原生事件桥接，需适配菜单、本地化和空格快捷键。 |
| 2026-12-03 | `1dc3387568519e65b46b550ce50ecdce9558037c` | #66953 | git: Fix blame for files in non-UTF-8 encodings | 已移植 | `ad0eda19c85aee4c4f396d2df3f2cdd56783b484` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `a95b361b224c3066dedbe6a08a55de2807076af7` | #67666 | Retry ChatGPT Subscription model discovery after network failures | 不适用 | — | 补丁只改 `openai_subscribed/src/openai_subscribed.rs`。fork 无该 provider 和订阅模型发现入口。 |
| 2026-12-03 | `aa63306ff9f090a8fe2c8c046a9c9b3462021629` | #67464 | tab_switcher: Fix open in active pane when file is opened in a multibuffer as well | 挂起 | — | 依赖 #67383 的 single_file_project_path。本轮已移入前置，下一批需验证 TabSwitcher 去重和在活动窗格打开时的行为。 |
| 2026-12-03 | `27c23f82fff819c5084677e3a6c4fbd526b3c35c` | #66932 | git_ui: Show additional Git graph references when space permits | 已移植 | `636f59d24c1b8b23b45ee587482381651d2b4955`、`7145bf443d2a358329c44f79689f3851db77fad5` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `80d66a3b035207e37ec72aed8c86143bcddfd366` | #67695 | Isolate Git panel list keybindings from picker input | 挂起 | — | 需要适配 fork 的 Git 面板焦点和嵌套菜单上下文，略去不存在的 #66482 分支模式并调整键位测试。 |
| 2026-12-03 | `0c0ff0988182a63fdb393835503f442ad5b3f604` | #67600 | gpui_apple: Reuse sized CTFonts across layout_line calls | 已移植 | `6947aceb4a77993bc216da1b91c152b66a1a2c3b` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `14f6074079fc621e2612dba255f17324be2c9761` | #67751 | remote: Detect a missing server binary when SSH reports exit status 0 | 已移植 | `d60faa0c883ee2c3890c834b32f26b7b31ffeb41` | 见对应 fork 提交及逐项核对清单。 |
| 2026-12-03 | `c991672024ecefcf99e9b6ac552e8b6a9eadf0be` | #66816 | task: Fix launch.json imports with trailing commas | 不适用 | — | fork 的 `crates/task` 及内置调试器已移除，未保留 `VsCodeDebugTaskFile` 入口。工作区终端不读取这类 launch 配置。 |
| 2026-12-03 | `0ad6d70f1b520918cffe20dd1a4816a10a702023` | #67752 | editor: Keep hunk controls off the cursor line | 挂起 | — | 现有 Git hunk 绘制接口要求返回控件。需在单栏、分栏和已暂存视图共同接入可选控件与光标位置。 |
| 2026-12-03 | `4a587c2f844b5c17722844412e7441d64ca085f4` | #67281 | gpui_windows: Fix reversed RTL text in DirectWrite glyph runs | 挂起 | — | DirectWrite 双向字形需统一 ShapedGlyphs、基线与跨后端索引约定，单改 Windows 回调无法保证样式段顺序。 |
| 2026-12-03 | `cebf2de43bfb71cbc8ef1127b523216a788e3d58` | #67661 | git_ui: Improve tab reuse and multi-selection in file diffs | 部分移植（审查补充） | `fb8df9ee849cc73cdaf363dc716cbf82ab1aacae` | 跨暂存分区多选时按行打开 diff。此提交在连续核对范围之外，切换比较基准时复用标签页的改动留待后续跟进。 |

## 挂起

| SHA | PR | 标题 | 原因及待验证项 | 日期 |
|---|---|---|---|---|
| `3a5180211a79a6157bc774d966436c56d6c1781f` | #67115 | Bump Rust to version 1.100 | QMR 构建、协作镜像和 Nix 固定在 Rust 1.98.1。工具链升级需要独立验证整套发布构建。 | 2026-12-03 |
| `c31063a050c987da77bf48053132600b91d383b0` | #67367 | rust: Adopt `trim_{prefix,suffix}` | trim_prefix、trim_suffix 依赖 #67115 的 Rust 1.100。升级后只迁移保留的调用方。 | 2026-12-03 |
| `1a391ced25745cbc82de8169eddb0e5b36a83935` | #67277 | Fix remote completion trigger context and stale completion refreshes | 静态补丁可套用，但缺基线前 #66936（a701d985a8）的按语言服务器选择触发上下文及字符的实现。先适配多服务器逻辑，再验证远端 GetCompletions 与菜单的迟到响应。 | 2026-12-03 |
| `8057df9a20f588a7226b95223c35e07a734ac02d` | #67371 | gpui: Schedule chained animations by their own frame cap | 原补丁使用 #67261 的时限调度。该前置及 #67377 的边界修复已在本轮接入，下一批可检验动画交接、计时器替换和新段限帧。 | 2026-12-03 |
| `90549abcfd5520eaa58d135aaf97b76570a3e566` | #67222 | gpui: Keep layout nodes between frames | 恢复跨帧 Taffy 布局节点需保留 fork 的绝对坐标缓存和像素对齐，验证节点回收及祖先失效。 | 2026-12-03 |
| `e224d55b90b976b951e23e34fa1072dd7c0a839c` | #67247 | project: Fix stale completion position in remote projects | 依赖 #67277 的远程补全上下文。待协议与菜单适配后再用锚点和版本校验处理编辑期间返回的结果。 | 2026-12-03 |
| `79af38b26c7571fbbdf84b8dd1f19d4426e58df7` | #67223 | gpui: Keep measured layouts while their inputs are unchanged | 先接入 #67222，再按字体代际、缩放、样式及内容缓存测量并验证字形布局失效。 | 2026-12-03 |
| `2acb26ac1acef02b535c7f64f5653439e1c747e2` | #67387 | gpui: Make frame and input latency telemetry consistent across platforms | GPU 动画帧依赖基线前 #66896。需协调各后端时钟、窗口可见状态和 fork 限帧接口后再比较延迟统计。 | 2026-12-03 |
| `f614e6ed9ae658297be8d494e8a96b396a27d152` | #67374 | sum_tree: Build an empty tree in one pass when an edit fills it | 基于 #67332 的 SumTree 就地插入。本轮已移入前置，空树批量构造可在下一批验证删除项及重复键行为。 | 2026-12-03 |
| `fa6e2e98c703d6fa65aef299d4f07ddc28b8a466` | #67361 | gpui: Remove `.unwrap()` on every GPUI entity borrow | std::mem::DropGuard 依赖 #67115 的 Rust 1.100，当前 GpuiBorrow 仍使用 Option<Lease<T>>。 | 2026-12-03 |
| `77228009dd267dcf8ab9a20eef5802b2a8ea4afa` | #67443 | gpui: Add BoundsTree test suite | 需先适配 #66810 的 PrimitiveKind 绘制顺序，再将测试与后续 #67446 对齐并验证内阴影。 | 2026-12-03 |
| `8202394e984087c42906aafbf44ff267ab8aff1e` | #67122 | path: Find the first differing byte in RelPath::cmp with XOR | 基线前 #67023 才引入 RelPath 分块比较。现有 components().cmp() 没有可替换的块级扫描。 | 2026-12-03 |
| `ae31872139cb5badeb879ded17ec0ac3eaf36354` | #63613 | remote: Fix switching git worktrees inside a dev container | 上游按每个 IO 任务回收 Docker 代理，同时把 DockerExecConnection::kill 改为空操作。fork 有模拟断开入口。需保留其行为或先决定取舍，并验证并行工作树关闭与真实重连。 | 2026-12-03 |
| `9f2b32cf31cde408798e321fb0fcd48c47c61590` | #66282 | gpui: Preserve grapheme clusters when truncating text | 缺基线前 #64624 的字素簇测宽能力。待 LineWrapper 与补全菜单可按同一字素边界截断后验证。 | 2026-12-03 |
| `e442ac5b7dd64dba7b898dcce325ec5ef79b0d11` | #67631 | gpui_web: Honor transparent window backgrounds on WebGPU | WebGPU 透明表面依赖上游 wgpu/naga 成对修订，需与 QMR 当前锁定版本及 Vulkan/WebGL 修复一并验证。 | 2026-12-03 |
| `60de3892e87860401b8a9340918d6ec1113f85c7` | #66287 | Use native notifications for agent and terminal threads | 工作区终端已有主屏、全屏幕分发和聚焦撤回策略。采用系统通知需要处理这些行为和 QMR 应用身份。 | 2026-12-03 |
| `579a992fa05b4e28a3c76f503ba9bd8abc63808c` | #67636 | gpui: Reduce workspace dependencies | GPUI 依赖拆分、集合实现与 tracing 订阅有跨平台影响。先核对公共 API 和 test-support 构建图。 | 2026-12-03 |
| `eadffde6e96b08b7016f44cdaba81d62a91198f2` | #67664 | Remove dead code, orphaned files, and unused config entries | 上游删除的 move_to_project_path 仍被 fork 的 project_diff 调用。需逐个核对公共代码、配置与 fork 仓库规则。 | 2026-12-03 |
| `48293a780e93c758b15fe947a6a8e235fa6bde91` | #67686 | gpui: Route mouse presses over native views by the usual hitbox rules | 缺 #67311、#67316 原生视图合成和事件分发前置。当前平台无相应的鼠标命中入口。 | 2026-12-03 |
| `55fd8046c71d7530c7038e1fefa82baf9ab8561a` | #67680 | Remove dead code, orphaned templates, and stale config | 先核对 fork 仍调用的 pane 搜索操作及 PaneDivRegistrar，再划出可以移除的孤立配置和文件。 | 2026-12-03 |
| `bedb37f6da7ee27b6d3021137eeecbb0b4a59748` | #67659 | Fix GPU sprite atlas memory leaks for images and animations | 需协调 App::drop_image、多窗口所有权与 Metal/WGPU/DirectX 图集回收，验证动画和关闭窗口后的显存。 | 2026-12-03 |
| `73cbec34cbd4a78180aee019643da09ed401d5c9` | #67446 | gpui: Make BoundsTree self-balancing and take advantage of SIMD | BoundsTree 与绘制顺序依赖 #66810、#67443。fork 的内阴影单独计算边界，需验证批次重排。 | 2026-12-03 |
| `95d025b54fdadd69eec3f1d59ca170777d3c0620` | #67224 | editor: Measure auto-height editors only when their rows change | 自动高度编辑器依赖 #67222 和 #67223 提供的 request_keyed_measured_layout。 | 2026-12-03 |
| `1e928b8fb744dd1c66b30fa75bf3530b9c4b6457` | #67739 | file_finder: Fix absolute paths for Unix remotes on Windows | Windows 客户端可以正确解析 Unix 远端工作树内的绝对路径。本地 Windows 路径处理沿用原逻辑。工作树外文件的显示与打开仍依赖基线前 #66227（483b746b56）的 Match::Absolute、选择器与工作区打开路径，需补齐后验证。 | 2026-12-03 |
| `ac5625d58169cdafb176c7f37427a89dbe6abd34` | #67202 | Add macOS Quick Look to the Project Panel | macOS Quick Look 依赖 PlatformWindow 预览接口及原生事件桥接，需适配菜单、本地化和空格快捷键。 | 2026-12-03 |
| `aa63306ff9f090a8fe2c8c046a9c9b3462021629` | #67464 | tab_switcher: Fix open in active pane when file is opened in a multibuffer as well | 依赖 #67383 的 single_file_project_path。本轮已移入前置，下一批需验证 TabSwitcher 去重和在活动窗格打开时的行为。 | 2026-12-03 |
| `80d66a3b035207e37ec72aed8c86143bcddfd366` | #67695 | Isolate Git panel list keybindings from picker input | 需要适配 fork 的 Git 面板焦点和嵌套菜单上下文，略去不存在的 #66482 分支模式并调整键位测试。 | 2026-12-03 |
| `0ad6d70f1b520918cffe20dd1a4816a10a702023` | #67752 | editor: Keep hunk controls off the cursor line | 现有 Git hunk 绘制接口要求返回控件。需在单栏、分栏和已暂存视图共同接入可选控件与光标位置。 | 2026-12-03 |
| `4a587c2f844b5c17722844412e7441d64ca085f4` | #67281 | gpui_windows: Fix reversed RTL text in DirectWrite glyph runs | DirectWrite 双向字形需统一 ShapedGlyphs、基线与跨后端索引约定，单改 Windows 回调无法保证样式段顺序。 | 2026-12-03 |
| `cebf2de43bfb71cbc8ef1127b523216a788e3d58` | #67661 | git_ui: Improve tab reuse and multi-selection in file diffs | 已移入多选分区修复。切换 diff 基准时复用原标签及保留固定状态的改动需单独验证。 | 2026-12-03 |
