# FSearch Mac

**macOS 即时文件搜索工具 · instant file search for macOS**

当前版本：`v0.4.0`

基于 Tauri / Rust 实现的原生文件搜索工具，打字即搜，快速定位本机文件。

## 安装

要求：macOS 11.0+，Apple Silicon（arm64）。

1. 从 [Releases](../../releases) 下载 `FSearchMac-0.4.0-macOS.zip`。
2. 解压后把 `FSearch Mac.app` 拖进「应用程序」文件夹。
3. 首次打开被 Gatekeeper 拦截时：右键 App →「打开」，或执行
   `xattr -dr com.apple.quarantine "/Applications/FSearch Mac.app"`。

> 发布包为 ad-hoc 签名、未公证。
