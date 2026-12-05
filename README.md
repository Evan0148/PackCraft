# PackCraft

把 **1.20.x 时代（Forge + OptiFine 生态）的 Minecraft Java 资源包**迁移到 1.21.10 / 26.x，也支持反向降级与任意受支持目标版本之间的转换；并附带一个从零合成 PVP 覆盖包（准星、附魔流光、鱼竿线、方块选框、HUD、单物品缩放）的图形工作台。

这是原 C# / Avalonia 项目的 Rust 重写：转换逻辑、报告结构与校验语义与 C# 版一致，GUI 换成 Tauri 2 + React。资源包处理在本机完成；应用更新仅在用户操作时联网。

- **目标版本**：1.6.1 – 26.4（按 pack_format 机制分 30 代）
- **输入**：`.zip` / `.rar`（原生固实 RAR）/ 解包目录
- **确定性**：同一输入与参数下，GUI 与 CLI 产出的 zip 字节一致
- **报告**：降级项显式记录，绝不静默丢弃

---

## 目录结构

```
ResourcePack-Conversion-Rust/
├─ Cargo.toml                     ← Rust workspace
├─ crates/
│  ├─ rpc-core/                   ← 全部转换逻辑（无 GUI 依赖）
│  │  ├─ src/
│  │  │  ├─ engine.rs             ← 流水线编排、进度/取消契约
│  │  │  ├─ contracts.rs          ← 选项、报告、校验结果
│  │  │  ├─ target_profile.rs     ← 30 个版本代的机制开关
│  │  │  ├─ io/                   ← zip / rar / 目录 / 确定性写出
│  │  │  ├─ imaging/              ← 纯 Rust PNG / JPEG 编解码
│  │  │  ├─ ir/                   ← CIT / overrides 统一 IR
│  │  │  ├─ migrators/            ← 20+ 个迁移器
│  │  │  ├─ parsers/              ← CIT / overrides 解析
│  │  │  ├─ verification/         ← 输出校验器
│  │  │  └─ resources.rs          ← 内嵌官方着色器 / 音效清单
│  │  ├─ resources/               ← 内嵌资源（zip/txt）
│  │  └─ tests/                   ← 黄金基准 + 版本矩阵 + 坑位测试
│  └─ rpc-cli/                    ← 命令行入口（二进制名 ResourcePack-Conversion）
├─ src-tauri/                     ← Tauri 2 桌面壳（26 个命令）
│  └─ src/{lib,commands,dto,state}.rs
├─ ui/                            ← React 19 + TypeScript + Tailwind 4 前端
│  ├─ src/pages/                  ← 转换 / 覆盖包工坊 / 批量转换 / 校验 / 报告 / 设置 / 分离覆盖包 / 音效包工坊
│  ├─ src/components/             ← 设计系统与外壳
│  └─ public/fonts/               ← HarmonyOS Sans SC
└─ docs/mc-version-research.md    ← 版本代研究
```

### 技术栈

| 层 | 技术 |
|---|---|
| 核心 | Rust 2024 · serde · zip · flate2 · regex · sha2 · unrar · thiserror |
| CLI | 手写参数解析，退出码 `0/1/2/3` |
| 桌面 | Tauri 2.12 · WebView2 |
| 前端 | React 19 · TypeScript 5.9 · Vite 8 · Tailwind CSS 4 · motion · lucide-react · zustand |
| 字体 | HarmonyOS Sans SC（随包携带，离线可用） |

`rpc-core` 与 `rpc-cli` 的依赖树中没有任何 Web / GUI 依赖；桌面层只通过 `rpc-core` 的公开 API 调用转换引擎。

---

## 构建与运行

Windows 单文件版：从 [GitHub Releases](https://github.com/Evan0148/PackCraft/releases) 下载 `PackCraft.exe` 后直接运行。自行编译则运行 `target/release/rpc-desktop.exe`。目标电脑需安装 Microsoft Edge WebView2 Runtime。

前置：当前稳定版 Rust、Node.js 22.12+、Windows 10/11（WebView2 Runtime）。生成安装包还需要 [Inno Setup 6](https://jrsoftware.org/isinfo.php)。

```powershell
# 1. 安装前端依赖
npm --prefix ui ci

# 2. 构建桌面应用并生成 Inno Setup 安装包
./scripts/build-inno.ps1 -Tag v0.4.0
# → target/release-assets/PackCraft-v0.4.0-windows-x64-setup.exe
# → target/inno-source/PackCraft.exe
```

只构建可执行文件（不生成安装包）：

```powershell
cargo build --release -p rpc-desktop
# → target/release/rpc-desktop.exe
```

开发模式（前端热更新）：

```bash
npm --prefix ui run dev          # 浏览器打开 http://localhost:1420（内置演示数据，不依赖 Tauri）
```

桌面壳始终加载 `ui/dist` 中的静态资源。改完前端后重新执行 `npm --prefix ui run build`，再 `cargo build -p rpc-desktop` 即可看到最新界面；`ui` 在浏览器里有一套与 Tauri 命令同构的演示数据，方便只调 UI 时快速预览。

CLI 构建：

```bash
cargo build --release -p rpc-cli
# → target/release/ResourcePack-Conversion.exe
```

测试：

```bash
cargo test -p rpc-core
```

覆盖黄金基准语义回归、坑位单测、版本矩阵、贴图/音效诊断、RAR 输入等 7 个测试二进制、93 个用例，全绿。

## 应用更新与发布

Windows x64 正式构建在「设置 → 关于 → 检查更新」按 GitHub、Gitee 的顺序读取 `latest.json`；某个源不可用时继续尝试下一个。发现更高的正式版本后，点击「下载并安装」即可验签、安装并重启；某个源下载失败时会自动换用下一个同版本镜像。Inno Setup 安装版用于首次安装或手动重装；自动更新始终下载便携 ZIP 并替换单文件 EXE（安装器只装这一个 EXE），保留文件名，旧 EXE 留在同目录的 `.packcraft-update-*` 下，可用于手动恢复。确认新版可用后可删除旧副本。旧版用户需先手动换用一次支持更新的正式构建。普通本地构建与分支 CI 产物不带发布公钥，不会联网检查。

GitHub Actions 在分支推送和 PR 时构建前端、运行 `cargo test --workspace --locked`，并编译上传 Windows 桌面和 CLI 产物。只有推送与 `Cargo.toml` 中 `[workspace.package].version` 一致的正式标签（如 `v0.3.1`），且测试通过，才会打包并发布 GitHub Release。版本晋级规则见 [AGENTS.md](AGENTS.md)。

首次发布前，维护者需要生成并备份 Tauri 更新签名密钥。请将密钥写到仓库外，例如在 PowerShell 中运行：

```powershell
npm exec --yes --package=@tauri-apps/cli@2.13.0 -- tauri signer generate -w "$HOME/packcraft-update.key"
```

在 GitHub 仓库的 **Settings → Secrets and variables → Actions** 中设置：

| 类型 | 名称 | 内容 |
|---|---|---|
| Variable | `PACKCRAFT_UPDATER_PUBLIC_KEY` | `.key.pub` 文件内容 |
| Secret | `TAURI_SIGNING_PRIVATE_KEY` | `.key` 文件内容；不要提交到仓库 |
| Secret | `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | 生成私钥时设置的密码（若有） |

Gitee 镜像（可选）：

1. 创建一个**独立的公开更新仓库**（例如 `Saskia-Gitee/PackCraft-Update`），默认分支 `master`，至少有一个提交。不要把 `update/latest.json` 放进 GitHub 自动镜像的代码仓库，镜像同步会覆盖它；代码镜像仓库可以继续单独存在。Gitee 发行版附件单文件上限 100MB、单仓库附件总容量 1GB；本项目的便携 ZIP 与 Inno Setup 安装包均在此限制内，长期发布需按需清理旧附件。
2. 在 Gitee「设置 → 私人令牌」创建令牌，勾选 `projects` 权限。粘贴到 GitHub Secret 时不要带换行或空格，否则附件上传会返回 401。
3. 在 GitHub 仓库的 Actions 设置中补充：

| 类型 | 名称 | 内容 |
|---|---|---|
| Secret | `GITEE_TOKEN` | Gitee 私人令牌 |
| Variable | `GITEE_OWNER` | Gitee 用户名或组织 |
| Variable | `GITEE_REPO` | Gitee 更新仓库名（不要用代码镜像仓库） |
| Variable | `GITEE_BRANCH` | 清单所在分支，通常 `master` |
| Variable | `PACKCRAFT_GITEE_FEED` | `https://gitee.com/{owner}/{repo}/raw/{branch}/update/latest.json` |

推送正式标签后，`mirror-gitee` job 会创建同名 Gitee 发行版，上传与 GitHub 完全相同的便携 ZIP 和 Inno Setup 安装包（保留原始字节和签名），并把指向 Gitee 资产的 `latest.json` 写入 Gitee 仓库的 `update/latest.json`。Gitee 发行版不重复托管独立的 `PackCraft.exe`，首次安装请下载 Inno Setup 安装包或便携 ZIP。客户端按 GitHub、Gitee 的顺序检查清单；某个源下载失败时会自动尝试下一个同版本镜像。Gitee 地址在构建时写入应用，因此设置好变量后的第一个正式版才会带上 Gitee 备用源。已发布客户端绑定其内置公钥，请用同一签名密钥发布后续版本。

当前维护者配置：代码镜像 `Saskia-Gitee/PackCraft`，更新仓库 `Saskia-Gitee/PackCraft-Update`，分支 `master`，`PACKCRAFT_GITEE_FEED=https://gitee.com/Saskia-Gitee/PackCraft-Update/raw/master/update/latest.json`。代码镜像仓库的 Releases 也会同步同一份安装包，方便浏览和手动下载；应用更新只读取更新仓库的清单，因为代码镜像同步会覆盖 `update/latest.json`。v0.3.0 的 Gitee 回退地址指向代码镜像，已被镜像同步覆盖；v0.3.1 起改用独立更新仓库。

---

## CLI 用法

```bash
ResourcePack-Conversion analyze       <input.zip|rar|dir> [--report report.json]
ResourcePack-Conversion convert       <input> -o <output.zip> [选项]
ResourcePack-Conversion verify        <input> [--target <ver>] [--report verify.json]
ResourcePack-Conversion overlay       -o <overlay.zip> [定制选项]
ResourcePack-Conversion split         <input> -o <output-dir> [--target <ver>] [--groups <list>] [--combined]
ResourcePack-Conversion client-audio  [--client-dir <path>] [--pack <converted.zip>]
```

`convert` 常用选项：

| 选项 | 默认 | 说明 |
|---|---|---|
| `-o, --output` | 必需（dry-run 可省） | 输出 zip 路径 |
| `--target` | `1.21.10` | 1.6.1–26.4 全部版本 |
| `--prefix` | 从包名推导 | 新模型/贴图的命名空间前缀 |
| `--report` | 无 | 导出结构化 JSON 报告 |
| `--dry-run` | false | 只分析 + 校验，不写文件 |
| `--keep-optifine-cit` | false | 保留 `optifine/cit`（默认删除） |
| `--font-size <px>` | 保持原包 | 覆盖自定义 TTF 字体大小；`shift` 按比例缩放，8 接近原版 UI |
| `--fix-integrity` | false | 模型指纹清理、断链/槽位修复、blocks 图集补全 |
| `--netherite` / `--netherite-sword` | false | 从钻石装备调色合成下界合金外观 |
| `--sky <mode>` | preserve | `auto` / `optifine` / `fsb` / `nuit` |
| `--glint-color` / `--rainbow-glint` | 无 | 附魔流光颜色 / 彩虹流动 |
| `--fishing-line-*` / `--block-outline-*` | 无 | 鱼竿线、方块选框配色与线宽 |
| `--via-items` / `--via-sounds` | false | 跨协议外观与音效补全 |

退出码：`0` 成功 · `1` 转换失败 · `2` 输入非法 · `3` 校验未通过。

`split` 常用选项：

| 选项 | 默认 | 说明 |
|---|---|---|
| `-o, --output <dir>` | 必需 | 覆盖包输出目录 |
| `--target <ver>` | 1.21.10 | 输出 `pack.mcmeta` 的目标版本 |
| `--groups <list>` | 全部检测到的 | `crosshair,sky,glint,lines,hud,font,cit,sound` |
| `--combined` | false | 合并成一个覆盖包（默认每个功能一个 zip） |
| `--description` / `--icon` | 自动 | 覆盖包简介与图标 |

---

## 桌面工作台

八个页面，全部通过 Tauri IPC 调用同一个 `rpc-core`：

1. **转换** — 拖入 zip/rar/目录后自动分析；展示 CIT 规则数、overrides、着色器、字体、旧版贴图、伪装 JPEG、自定义天空全景预览；目标版本选择器按机制代分组；高级面板覆盖天空运行时、字体大小、模型完整性、下界合金、Via、备份、附魔/线条配色与客户端部署。右侧任务卡显示 11 阶段进度、取消、结果统计。
2. **覆盖包工坊** — 15×15 准星像素画布（左键绘制、拖动连续、右键擦除）、33 款内置预设、参数生成器（十字/圆点/圆环/菱形）、附魔流光、鱼竿线、方块选框、7 项 PVP HUD、单物品缩放/描边/改名、封面图与包简介。
3. **批量转换** — 队列参数（目标版本、前缀、输出目录、保留 CIT、并行数量 1–8、高级兼容/天空/PVP 扩展）+ 单包覆盖（点击包名），单个失败不阻断、整批取消、逐行进度与耗时、结束汇总。
4. **校验** — 按目标版本规范检查：mcmeta 字段、JSON 严格解析、items 定义、引用可解析、残留清理、着色器版本；通过率环 + 状态筛选 + 明细展开。
5. **报告** — 输出路径、目标/源格式、校验徽章、六项统计、迁移物品、显式降级、着色器、警告；导出 JSON、复制摘要、打开输出、资源管理器定位。
6. **设置** — 跟随系统 / 浅色 / 深色主题、默认输出目录、默认目标版本、保留 CIT、日志级别；设置持久化到 `%AppData%\ResourcePack-Conversion\settings.json`（与 C# 版同路径、同 schema）。
7. **分离覆盖包** — 读入多合一材质包，按功能拆出准星 / 天空 / 附魔流光 / 鱼竿线+选框 / PVP HUD / 字体 / CIT 物品 / 音效；每个功能单独一个 zip，或合并成一个覆盖包；自动处理伪装 JPEG、CFF→TrueType 字体与包图标。
8. **音效包工坊** — 导入 mp3 / wav / flac / m4a（已合规 OGG 自动跳过），FFmpeg WASM 本地转 44.1kHz 立体声 OGG Vorbis；按 1857 个原版声音事件（中文标签搜索）或自定义事件分配，生成 `pack.mcmeta`、`sounds.json` 与 OGG 并打包保存（Java）。音效流程参考 MC SoundsGen（MIT）。

> 音效包工坊首次转码会从 CDN 加载 FFmpeg 核心（约 32MB），之后使用浏览器缓存；直接导入已符合规格的 OGG 时完全离线。

界面细节：无边框自绘标题栏、可折叠侧栏、容器查询自适应双栏、暗色/亮色双主题、`motion` 弹簧过渡、HarmonyOS Sans SC 字体、像素网格与极光背景。

---

## 支持的转换项（与 C# 版一致）

| 类别 | 处理 |
|---|---|
| `pack.mcmeta` | 重写为 `min_format/max_format`，保留 description（含 § 颜色码） |
| OptiFine CIT | 统一 IR → `items/<item>.json` 条件树；count/damage → `range_dispatch`；附魔 → `has_component` |
| 方块物品默认模型 | 1.21.4+ 原版已移除方块物品的 `models/item/<方块>.json`，默认分支按原版清单指向 `minecraft:block/<方块>`（栅栏/墙/活板门等映射到 `*_inventory` / `_bottom`），旧包内残留的 `item/<方块>` 引用同步修正 |
| 原版 overrides | 同一套 IR；盾牌 `using_item` + `special`；指南针 → 1.21.10 lodestone 双分支 |
| 着色器 | 与官方基线一致 → 对齐替换（含改名）；自定义 → 机械升级，无法等价则显式降级 |
| 字体 | 前置 space/default/unifont 三个 reference provider；1.21.9+ 的 CFF/OTF（`OTTO`）字体会自动转换为 TrueType（glyf）并保留，转换失败才移除该 provider 回退原版 |
| 方块模型 | 删 `format_version`；`grass` → `short_grass` |
| 贴图/图集 | 伪装 JPEG 重编码、非正方形全景正方形化、GUI/容器精灵拆分、九宫格 mcmeta、画作图集拆分、装备贴图迁移、1.21.6 mob_effect 提取、天空 celestial 拆分 |
| OptiFine 其他 | sky/colormap/lightmap 保留；CTM metadata 升级；mob → random/entity 重映射 |
| 清理 | optifine/cit（可保留）、shader program json、过期 unicode 页、孤立 mcmeta |
| 音效 | 同名替换即可生效；可播放性诊断（未引用自定义音效、缺失引用、死资源、非 ogg） |

显式降级（报告中可见）：`damageMask`、`nbt.*` 深度匹配、`hand=main/off`、`type=armor/elytra`、遗留 `enchantmentIDs`、damage 百分比、自定义 blend 状态、无法对齐的自定义 core shader。

---

## 架构要点

- **流水线**：分析 → mcmeta → 物品模型 → 着色器 → 字体 → 方块模型 → 贴图 → 音效 → 打包 → 校验 → 报告。
- **确定性写出**：条目按路径 ordinal 排序、时间戳固定 1980-01-01、压缩级别固定、先写 `.tmp` 再原子替换。
- **流式 IO**：输入 zip 随机访问 + 流式复制，3000+ 文件不整包进内存。
- **进度/取消**：`ConversionProgress { stage, message, percent }` + 协作式 `CancellationToken`；Tauri 通过 `job-progress` 事件转发，取消后不留下半成品。
- **错误分类**：`cancelled / invalid / failed` 三态返回给前端，UI 区分提示。
- **零第三方图像库**：PNG（含索引色/16 位）与基线 JPEG 解码器为纯 Rust 实现。

---

## 已知限制

- 引用校验对 `minecraft:` 命名空间的缺失资产按「假定原版存在」计数（离线不内置完整原版清单）。
- 自定义着色器机械升级覆盖常见模式（version/import/uniform→include/fog API）；更深的管线概念变更按规范放弃并回退原版，报告中记录。
- 目标低于输入包版本时为降级转换，只做 mcmeta 与 ID 改名反向适配并警告。
- 单文件对话框一次只能选一个包；批量页支持多选。

---

## 与原 C# 项目的关系

- 领域规则、报告字段、校验条目、黄金基准全部沿用。
- CLI 参数与退出码保持兼容。
- 设置文件路径与 schema 保持兼容（camelCase 写入，同时兼容读取 C# 的 PascalCase）。
- GUI 从 FluentAvalonia 迁移到 Tauri + React，信息架构保持一致（转换 / 覆盖包工坊 / 批量转换 / 校验 / 报告 / 设置）。


