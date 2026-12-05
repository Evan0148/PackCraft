# PackCraft 版本与发布规则

## 提交署名

- 保留 Git 提交的主作者信息，不得在提交消息中添加 `Co-authored-by:` 或其他形式的共同署名。此规则也适用于 AI 工具生成的提交、合并提交和压缩提交。

## 版本号

- 应用采用语义化版本 `MAJOR.MINOR.PATCH`。唯一版本源是根目录 `Cargo.toml` 的 `[workspace.package].version`；Rust 各 crate 和桌面应用继承此版本。`ui/package.json` 是私有前端构建包，不决定应用版本。
- `PATCH`：兼容的缺陷修复、文案调整与性能改进。`MINOR`：兼容的新功能，例如应用内更新、扩展转换选项或新增目标版本。`MAJOR`：对已公开的 CLI、设置、报告结构或发布/更新契约作不兼容变更。`0.x` 阶段允许在 `MINOR` 中引入破坏性变更，但必须在发布说明中说明影响和迁移方式。
- 发布前修改 workspace 版本、用 Cargo 刷新 `Cargo.lock`，运行 `npm --prefix ui ci`、`npm --prefix ui run build` 和 `cargo test --workspace --locked`。不要在 Tauri 配置、脚本或工作流另写一套应用版本号。
- 发布前在 `ui/src/lib/changelog.ts` 顶部新增当前版本的更新日志条目，`version` 必须与 workspace 版本一致；应用更新后首次启动会展示一次，设置页可再次查看。

## 正式发布

- 正式版使用 `vMAJOR.MINOR.PATCH` 标签，须与被标记提交中的 workspace 版本一致。分支推送、PR 和手动运行只构建、测试及保留 CI 产物；当前没有预览发布渠道。
- 推送正式标签后由 `.github/workflows/windows.yml` 测试并生成 Windows x64 签名发行资产（便携版、Inno Setup 安装版和 `latest.json`）。确认发行版已公开且资产齐全再宣布发布成功。不要移动已发布的标签或覆盖其资产；修复后发布更高版本。
- 更新端仅接受更高的正式版本，以及使用内置公钥验证通过、且签名绑定版本号的更新包。维护者须备份同一套发布密钥；私钥只进 GitHub Actions Secrets，不进 Git、日志或发行资产。镜像必须保留原始资产字节和签名，只能调整下载地址。配置步骤见 [README](README.md#应用更新与发布)。

## Windows 安装器

- 安装器使用 Inno Setup（`installer/PackCraft.iss`），安装器与卸载器图标使用 `src-tauri/icons/icon.ico`；发布前需安装 Inno Setup 6。
- 自动更新通过便携 ZIP 替换单文件 EXE；Tauri NSIS 安装已停用，旧 NSIS 用户需重新下载 Inno Setup 安装器。

## Gitee 镜像

- 正式标签发布后，`mirror-gitee` job 将同一份签名资产同步到 Gitee；Gitee 令牌只进 GitHub Actions Secrets，不得写入仓库、日志或发行资产。
- Gitee 清单固定为 `https://gitee.com/{owner}/{repo}/raw/{branch}/update/latest.json`，`PACKCRAFT_GITEE_FEED` 必须与之一致；镜像失败时不得宣布该版本已完整发布。
- 更新清单和发行资产放在独立的更新仓库，不能放进 GitHub 自动镜像的代码仓库；代码镜像同步会覆盖 `update/latest.json`。
