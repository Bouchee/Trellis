# Trellis 1.0.0-rc.1

本候选版适用于 Windows AMD64 和 macOS ARM64。工作区格式为 1，内置工作流基于 pstack-ste 1.3.1。运行原生命令无需 Python、Node.js、npm 或 Rust 工具链。Git 操作仍需要 Git。

## 安装和升级

1. 通过独立可信渠道确认 Ed25519 公钥，验证 SHA256SUMS.sig 和对应压缩包的 SHA-256。签名为十六进制编码，签名对象为原始 SHA256SUMS 字节。
2. 解压后在 Windows 运行 PowerShell 安装脚本 install.ps1，或在 macOS 运行 sh install.sh。已有受信版本可先运行 `trellis upgrade --package DIR --key PUBLIC_KEY_HEX`，确认后添加 --yes。保留输出的回滚摘要。
3. 重启终端和编辑器，使用 `trellis version --json` 核对程序、工作区和工作流版本。

## 共享项目

先升级所有设备的 CLI，再更新共享项目。旧客户端可能把 Rust 版本号当成历史模板编号。已有共享身份和会话默认保留。新项目按设备隔离状态。

原 Python 项目先运行 `trellis update --migrate --dry-run`，检查自定义脚本及钩子冲突后再运行 `trellis update --migrate --yes`。妥善保管迁移恢复目录和 SHA-256，避免同步私人恢复数据。程序回滚与项目恢复是两个独立操作。

## 已知限制

本版本供试用，不提供后台自动升级。旧版客户端可能误跑历史迁移。请在隔离项目先验证更新及恢复。macOS 的架构和代码签名检查不代表已完成 Apple 公证。Linux 目前只做兼容性测试。
