# Trellis 1.0.0-rc.2

本候选版适用于 macOS ARM64 和 Windows AMD64。工作区格式仍为 1，内置工作流仍为 pstack-ste 1.3.1。

## Codex 和 Droid 启动上下文

SessionStart 仅注入开发者、当前任务摘要和按需查看详情的命令。启动时不再加载完整阶段索引。UserPromptSubmit 继续注入工作流规则。已有工作区使用原生钩子时，升级 CLI 后在新会话中即可生效。

## 其他变化

- 使用 Rust 生成模板资源并签署发布清单。构建和测试无需安装 Node.js。测试和打包仍使用 Python。
- Trellis 源码仓库默认忽略新增的本地任务记录和开发者日志。

## 安装与升级

从源码构建时，在标签对应的仓库根目录运行 `cargo build --locked --release`。使用签名发行包时，先通过独立渠道确认 Ed25519 公钥，验证 `SHA256SUMS.sig` 和压缩包摘要。

完整解压后，在 macOS 运行 `sh install.sh`，在 Windows 运行 `pwsh -NoProfile -File .\install.ps1`。重启终端和编辑器，运行 `trellis --version` 核对版本。

安装 CLI 不会改写已有项目。多设备共享项目时，先升级各设备，再运行 `trellis update --dry-run` 查看项目差异。旧版 Python 工作区请先用 `trellis update --migrate --dry-run` 预览迁移。
