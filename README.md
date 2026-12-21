<div align="center">

# FSearch Mac

### Everything 风格的 Mac 即时文件搜索工具

输入即出结果，毫秒级搜遍全盘 —— 内置 APFS 盘 + NTFS 外接硬盘（直读 `$MFT`），300 万+ 条目查询仅需几毫秒。

[![Platform](https://img.shields.io/badge/platform-macOS%2011%2B-000000?logo=apple&logoColor=white)](#-支持范围)
[![Rust](https://img.shields.io/badge/core-Rust-orange?logo=rust&logoColor=white)](#-从源码构建)
[![Tauri](https://img.shields.io/badge/UI-Tauri%202-24C8DB?logo=tauri&logoColor=white)](#-从源码构建)
[![License](https://img.shields.io/badge/license-MIT-green)](LICENSE)
[![Release](https://img.shields.io/github/v/release/ratehop/FSearchMac?color=blue&label=release)](../../releases)

[下载安装](#-下载安装) · [功能特性](#-功能特性) · [搜索语法](#-搜索语法) · [常见问题](#-常见问题) · [从源码构建](#-从源码构建)

</div>

<p align="center">
  <img src="docs/screenshot-main.png" width="860" alt="FSearch Mac 主界面">
</p>

---

## ✨ 功能特性

| | 特性 | 说明 |
| --- | --- | --- |
| ⚡ | **即时搜索** | 全盘文件名输入即出结果；300 万+ 条目过滤 + 排序仅需几毫秒，虚拟滚动流畅浏览 |
| 💽 | **APFS + NTFS 双引擎** | 内置盘走 `getattrlistbulk` 高速枚举；NTFS 外接盘直读 `$MFT`（macFUSE / NTFS-3G 挂载即可，**无需 root**） |
| 🔄 | **静默增量更新** | FSEvents 后台同步，列表不闪烁、不打断滚动与输入 |
| 🔍 | **强大搜索语法** | 空格 = 与、`\|` = 或、`!` = 非、通配符 `* ?`，支持 `ext:` `size:` `dm:` `path:` `name:` `type:` `regex:` `case:` |
| 🗂 | **分类筛选** | 搜索框右侧一键筛选：视频 / 音频 / 图片 / 文档 / 压缩包 / 程序 / 文件夹 |
| 📍 | **位置限定** | 下拉选择磁盘，或把硬盘 / 文件夹**直接拖进窗口**，只搜该目录 |
| 🛡 | **一键屏蔽系统与缓存** | 默认隐藏系统文件、缓存、碎片、0 字节文件、应用内部文件、开发中间产物和小尺寸缩略图；点一下即可显示全部 |
| 👁 | **空格快速预览** | 选中文件按空格 Quick Look 预览 / 播放视频，↑↓ 连续切换，Esc 关闭 |
| 📊 | **索引进度提示** | 新磁盘首次检索自动弹出进度条与剩余时间，建好后每次启动直接读取快照 |
| 🔐 | **权限自检面板** | 设置里逐项查看「完全磁盘访问 / 桌面 / 文稿 / 下载」权限状态，一键跳转系统设置或重启应用 |
| 🌏 | **中英文双语** | 跟随系统语言自动切换（含顶部系统菜单栏），也可在「视图 → 语言」手动切换 |
| 🪶 | **原生轻量** | Rust 核心 + Tauri 2，安装包不到 4 MB，界面复刻经典 Windows 文件搜索工具布局 |

## 📸 界面截图

<p align="center">
  <img src="docs/screenshot-settings.png" width="820" alt="设置与权限面板">
</p>
<p align="center"><sub>设置 · 权限状态一目了然，一键跳转系统设置</sub></p>

<p align="center">
  <img src="docs/screenshot-scan.png" width="820" alt="正在创建搜索引导">
</p>
<p align="center"><sub>首次检索某块磁盘时自动建立索引，显示进度与预计剩余时间</sub></p>

## 🖥 支持范围

| 项目 | 支持情况 |
| --- | --- |
| **macOS 版本** | macOS 11 Big Sur 及以上（预编译包为 Apple Silicon；Intel 机型可从源码编译） |
| **内置盘** | APFS（含 macOS 系统卷 / 数据卷统一视图） |
| **NTFS 外接硬盘** | ✅ 直读 `$MFT`，需通过 [macFUSE](https://macfuse.github.io/) + NTFS-3G（如 Nigate 等工具）挂载 |
| **其他外接盘** | exFAT / FAT32 / HFS+ 等本地挂载卷通过目录枚举 + FSEvents 同样支持 |
| **磁盘映像 / 隐藏卷** | DMG 安装映像、Recovery 等 `nobrowse` 卷自动忽略，不会出现在位置列表 |
| **界面语言** | 简体中文 / English（默认跟随系统语言） |

> 文件系统格式支持一览：`APFS` ✅ · `NTFS` ✅（macFUSE）· `exFAT` ✅ · `FAT32` ✅ · `HFS+` ✅

## 📥 下载安装

1. 到 [Releases](../../releases) 下载最新的 `FSearchMac-*.zip` 并解压
2. 把 `FSearch Mac.app` 拖进「应用程序」
3. 首次打开：应用未做 Apple 公证，请 **右键 → 打开**；或在终端执行：

```bash
xattr -cr "/Applications/FSearch Mac.app"
```

4. 首次启动时系统可能询问是否允许访问「下载 / 桌面 / 文稿」文件夹，请点 **允许**；如需索引受保护目录（邮件、信息、Safari 等），到 **工具 → 设置…**（⌘,）里按提示开启「完全磁盘访问权限」并重启应用

## 🚀 使用说明

- **首次启动**：为每块磁盘建立索引（弹窗显示进度与预计时间），之后每次启动直接读取快照，秒开；扫描期间可点「在后台继续」先使用已建好的磁盘索引
- **NTFS 外接硬盘**：挂载后自动识别 `$MFT` 并直读，1,500,000 条目约 30 秒建好索引
- **运行中插入 / 拔出磁盘**：无需重启应用。新插入的磁盘（APFS / exFAT / NTFS 均可）会在约 2 秒内自动出现在「位置」列表中，并在后台建立索引，不打断当前搜索；建好后右下角会弹出提示「新磁盘「xxx」已加载完成，共 N 个对象」，点「查看」可直接把搜索范围切到该磁盘。之前索引过的磁盘插回后直接从快照秒加载。拔出磁盘后对应条目自动消失
- **快捷键**

  | 按键 | 功能 |
  | --- | --- |
  | `Space` | Quick Look 快速预览 / 播放 |
  | `Enter` | 打开选中文件 |
  | `↑` `↓` `PgUp` `PgDn` `Home` `End` | 移动选择 |
  | `Esc` | 关闭预览 / 关闭菜单 / 清空搜索框 |
  | `⌘C` | 复制完整路径 |
  | `⌘F` | 聚焦搜索框 |
  | `⌘,` | 打开设置 |
  | `F5` | 重新扫描全部 |

- **位置按钮**：切换 全部位置 / Macintosh HD / 各外接磁盘；也可把 Finder 里的硬盘或文件夹直接拖到窗口上
- **筛选按钮**：视频 / 音频 / 图片 / 文档 / 压缩包 / 程序 / 文件夹
- **屏蔽按钮（盾牌）**：默认开启，隐藏系统与缓存文件；点一下显示全部
- **工具 → 显示搜索栏右侧按钮**：可隐藏位置 / 筛选 / 屏蔽按钮，只留搜索框

### 默认屏蔽的文件（可一键关闭）

开启「屏蔽」时以下内容不会出现在结果中，关闭后全部可见：

- 隐藏文件 / 目录（`.` 开头）、`._*` AppleDouble 资源叉文件
- 系统目录：`/System`、`/usr`、`/Library`、`/private`、`~/Library`（iCloud Drive 除外）、其他用户目录
- 应用 / 资源包内部文件（`.app` `.framework` `.bundle` `.photoslibrary` … 的内部，`.app` 本体保留）
- 缓存与构建目录：`node_modules`、`Caches`、`DerivedData`、`__pycache__`、`CrashReporter` …
- Windows 残留：`$RECYCLE.BIN`、`System Volume Information`、`Windows`、`Program Files`、`found.*` …
- 0 字节文件、临时 / 日志 / 缓存后缀（`tmp` `cache` `part` `plist` `dylib` `log` `pyc` …）
- 开发中间产物：`uasset` `umap` `dat` `dll` `json` `py` `md` `h` `hpp` `c` `cpp` `oso` `cubin` `ptx` `fatbin` `info` `pdb` `ini` `cfg` `toml` `yaml` `swift` `rs` …
- 小于 16 KB 的图片（`png` `jpg` `gif` `ico` `webp` `svg` …，多为图标 / 缩略图缓存）

## 🔎 搜索语法

| 写法 | 含义 |
| --- | --- |
| `report 2025` | 名称同时包含 report 和 2025 |
| `*.mp4` | 通配符匹配 |
| `a \| b` | 或 |
| `!ext:tmp` | 排除 |
| `ext:mp4;mkv;mov` | 多个扩展名 |
| `size:>1gb` `size:<10mb` | 按大小筛选 |
| `dm:2026-05-27` `dm:>=2026-01-01` `dm:<2025-12-31` | 按修改日期筛选 |
| `path:backup ext:pdf` | 路径包含 backup 的 PDF |
| `name:"2025 Q1"` | 名称包含带空格的短语 |
| `type:file` / `type:folder` | 只看文件 / 只看文件夹 |
| `regex:^clip\d+\.mp4$` | 正则匹配文件名 |
| `case:Foo` / `nocase:foo` | 区分 / 忽略大小写 |

## ❓ 常见问题

<details>
<summary><b>为什么复制到硬盘上的文件「修改日期」显示的是原来的日期，而不是复制当天？</b></summary>

这是文件系统的正常行为：复制文件时通常会保留源文件的修改时间（Finder 详情里看到的也是这个时间）。FSearch Mac 读取的是 NTFS `$STANDARD_INFORMATION` 中的真实修改时间，与 Finder / 资源管理器显示一致；而文件夹的修改时间是复制当天，因为文件被写入了该目录。
</details>

<details>
<summary><b>为什么设置里「完全磁盘访问权限」显示未授权？</b></summary>

macOS 默认不允许应用读取邮件、信息、Safari 数据等受保护目录。到 **工具 → 设置…** 点「打开系统设置」，在「隐私与安全性 → 完全磁盘访问权限」中打开 FSearch Mac 的开关，然后点「重启应用」即可。
</details>

<details>
<summary><b>NTFS 硬盘建索引很慢，或者进度条一直卡在某个百分比？</b></summary>

有两种挂载方式，速度差别很大：

- **macFUSE + NTFS-3G（如 Nigate）挂载**：可以直读 `$MFT`，150 万条目约 30 秒建好索引（推荐）。
- **macOS 自带的 NTFS 驱动（只读）挂载**：系统驱动隐藏了 `$MFT`，只能逐目录遍历，文件多时会明显变慢。此时进度条显示"已索引 N 个对象"（不确定进度），可以点「在后台继续」先使用已建好的其它磁盘索引。

用 `mount | grep ntfs` 可以查看当前挂载方式：显示 `macfuse` 即快速模式，显示 `fskit` 则是系统只读驱动。重新用 Nigate 等工具挂载后重启应用即可恢复快速索引。

索引快照与挂载方式无关：只要在读写模式下建过一次索引，之后即使以只读方式挂载（不打开 Nigate）也会直接读取已有快照，秒开且不会重扫；文件在只读期间不会变化。

</details>

<details>
<summary><b>外接硬盘（APFS / NTFS）搜不到 / 没有出现在位置列表？</b></summary>

应用运行期间会每 2 秒检查一次 `/Volumes`：磁盘挂载后约 2 秒内自动出现在「位置」列表中并在后台建立索引，完成后右下角弹出提示（已有快照的磁盘直接秒加载）；拔出后条目自动移除，全程不打断当前搜索。如果超过几秒仍未出现，请确认 Finder 中能看到盘符；也可以把桌面上的磁盘图标直接拖进窗口限定搜索范围。NTFS 硬盘请确认已通过 macFUSE + NTFS-3G 正常挂载。
</details>

<details>
<summary><b>索引快照保存在哪里？删除会怎样？</b></summary>

保存在 `~/Library/Application Support/FSearchMac/`。删除后下次启动会自动重新扫描并重建索引。
</details>

<details>
<summary><b>打开时提示「无法验证开发者」怎么办？</b></summary>

应用未做 Apple 公证。在「应用程序」里右键 `FSearch Mac.app` → 打开；或终端执行 `xattr -cr "/Applications/FSearch Mac.app"`。
</details>

## 🛠 从源码构建

需要：Rust（stable）、Node.js 18+、Xcode Command Line Tools。

```bash
git clone https://github.com/ratehop/FSearchMac.git
cd FSearchMac/app
npm install

# 构建应用（产物：../target/release/bundle/macos/FSearch Mac.app）
npx tauri build --bundles app
```

### 项目结构

```
FSearchMac/
├── crates/fsearch-core/     # 搜索引擎（Rust）
│   ├── ntfs.rs              #   NTFS $MFT 解析：$FILE_NAME / $STANDARD_INFORMATION / $DATA
│   ├── apfs.rs              #   APFS getattrlistbulk 扫描
│   ├── watcher.rs           #   FSEvents 增量监听
│   ├── store.rs             #   内存索引、快照、屏蔽规则
│   └── query.rs             #   查询语法解析与并行过滤
├── app/src-tauri/           # Tauri 桌面端
│   ├── src/main.rs          #   命令、卷发现、扫描进度、权限检测、原生菜单
│   └── resources/QLHelper.app  # 空格 Quick Look 预览助手（Swift）
├── app/ui/                  # 前端界面（原生 HTML / CSS / JS，虚拟滚动）
└── docs/                    # 截图
```

命令行调试工具：

```bash
cargo run --release -p fsearch-core --bin evcli -- search /Volumes/MyDisk "ext:mp4 size:>1gb" size 20
```

## 📄 开源声明

本软件基于 [MIT License](LICENSE) 开源，可自由使用、修改与分发。

开发者：ratehop · GitHub：[https://github.com/ratehop/FSearchMac](https://github.com/ratehop/FSearchMac)

如果这个工具帮到了你，欢迎点个 ⭐ Star 支持一下！
