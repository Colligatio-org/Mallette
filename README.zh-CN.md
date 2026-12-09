# Mallette

[English](README.md) · **简体中文** · [Français](README.fr.md) · [Deutsch](README.de.md) · [日本語](README.ja.md)

Windows 上的离线开发者工具箱：JSON、正则、编码哈希、时间戳，全部塞进一个约 1.3 MB 的原生可执行文件。版本 1.0.0-rc2，许可 GPL-3.0-or-later。


## 截图

以下截图取自 Windows 7（内部版本 7600），测试对象是一份 20 MB 的 JSON：

| | |
| --- | --- |
| ![导入并格式化 20 MB JSON](docs/win7-json.jpg) | ![关于对话框](docs/win7-about.jpg) |
| 导入并格式化 20 MB JSON | 关于：版本与许可证声明 |
| ![SHA-256 计算](docs/win7-hash.jpg) | ![时间戳转换](docs/win7-timestamp.jpg) |
| 编码哈希：SHA-256 | 时间戳：本地与 UTC |
| ![实时正则匹配](docs/win7-regex.jpg) | |
| 正则：实时匹配，可见区域命中 98 处 | |

## 包内有什么

| 路径 | 说明 |
| --- | --- |
| `Mallette.exe` | 程序本体。单文件，免安装，无运行时依赖。 |
| `README.md` | 本文档。 |
| `README.zh-CN.md` | 简体中文 |
| `README.fr.md` | Français |
| `README.de.md` | Deutsch |
| `README.ja.md` | 日本語 |
| `LICENSE` | GNU 通用公共许可证第 3 版全文。 |
| `CHANGELOG.md` | 版本变更记录。 |
| `source/src/main.rs` | 全部应用代码（单文件，无模块拆分）。 |
| `source/Cargo.toml` | 依赖：`winapi` 0.3（按 feature 裁剪）与 `regex` 1。 |
| `source/Cargo.lock` | 依赖版本锁定。 |
| `source/.cargo/config.toml` | 静态 CRT 链接参数（`+crt-static`）。 |
| `source/build.ps1` | 发布打包：编译、路径 remap、zip、SHA-256。 |
| `source/build.rs` | 用 windres 编译图标与版本资源。 |
| `source/src/mallette.rc` | 图标与 VERSIONINFO 定义。 |
| `source/src/mallette.ico` | 应用图标，含多个分辨率。 |

附上 `source/` 是因为 GPL 要求二进制的接收者也能取得源码。

## 怎么编译

依赖 Rust stable 与 Windows 上的 GNU 工具链。

```powershell
rustup target add x86_64-pc-windows-gnu
cd <解压目录>\Mallette-1.0.0-rc2-win64\source
cargo build --release
```

仓库在 `rust-toolchain.toml` 里把工具链固定在 Rust 1.77.0。更新的工具链会链接 Windows 10 的 API，编出来的程序在 Win7 上起不来；要升版本请先在真机 Win7 上验证。

图标和 VERSIONINFO 由 `windres` 编译，它属于 GNU binutils。如果它不在 `PATH` 里，可以用 `WINDRES` 指向它，或把 MinGW 的 `bin` 目录加入 `PATH`；没有它照样能编译成功，只是产物没有图标和版本信息。

产物是 `target\release\mallette.exe`。请通过 Cargo 构建而不是直接调用 `rustc`，否则 `.cargo/config.toml` 里的参数不会生效。

要重新生成发布包：

```powershell
.\build.ps1
```

`build.ps1` 会在构建时传入 `--remap-path-prefix=<你的用户目录>=/build`，让编进二进制的依赖路径不带账号名，并在打包前检查一遍，发现名字仍在就中止。不要把这条参数搬进 `.cargo/config.toml`：那份文件随源码一起发布。

release 配置：`opt-level = "z"`、`lto = true`、`strip = true`、`panic = "abort"`、`codegen-units = 1`。

## 运行

Windows 7 x64 及以上，双击即用，无需安装。不需要 .NET、VC++ 运行库或 WebView2。程序只链接系统 DLL，不会发起任何网络连接。

四个工作区并排在标签栏上，各自保留输入、输出与额外参数的状态。

| 工作区 | 用途 |
| --- | --- |
| **JSON** | 格式化（2 空格缩进）或压缩，带语法着色的代码视图与可折叠的**树状**视图。 |
| **正则** | 实时匹配，红色高亮并统计命中数，输入防抖 150 毫秒。 |
| **编码哈希** | Base64、URL、MD5、SHA-256 —— 全部手写，不依赖加密库。 |
| **时间戳** | Unix 秒级时间戳 ⇄ UTC / 本地时间字符串。 |

界面支持中文与英文，可在 **Language** 菜单随时切换。

### JSON

把 JSON 粘进（或导入到）*输入区*，按 **执行**。

- *额外参数*留空 → 按 2 空格缩进格式化。
- *额外参数*填 `compact`（或 `压缩`）→ 压缩，去掉字符串字面量之外的所有空白。
- 把 **代码** 切到 **树状**，即可按树浏览文档；树仅在输入不超过 100 KB 时构建。

格式化只是重新缩进，不做校验：格式错误的文档照样会被重排。结构能不能解析，请看树状视图。

### 正则

这个工作区把角色反过来：*输入区* 填**正则表达式**，*额外参数* 填**被测文本**（也可以 **导入**）。

匹配随输入实时进行，150 毫秒防抖；命中处标红并在状态栏计数（`实时匹配: N 处`），上限 10,000 处。按 **执行** 可手动重跑。编译失败只在状态栏报错，不会崩溃。

引擎是 Rust 的 [`regex`](https://docs.rs/regex)：线性时间、无回溯，因此不支持反向引用与环视。

### 编码哈希

*输入区* 是文本，操作由*额外参数*里的关键字决定（不区分大小写的子串匹配）：

| *额外参数* 填 | 操作 |
| --- | --- |
| `md5` | 对输入字节求 MD5 → 32 位小写十六进制 |
| `sha256` | 对输入字节求 SHA-256 → 64 位小写十六进制 |
| `b64d` 或 `Base64解码` | Base64 解码 |
| `urld` 或 `URL解码` | URL 解码 |
| `url` | URL 编码 |
| *（留空）* | Base64 编码（默认） |

输入按 UTF-8 处理；解码有损（非法序列会被替换），所以本工作区面向文本，不面向二进制。

### 时间戳

*输入区* 可以是数字或日期字符串。

- **数字** → 按 Unix 秒级时间戳解释，输出 `Local: …` 与 `UTC: …` 两行；*额外参数*填 `utc` 或 `local` 则只输出一行。
- **日期字符串**（`YYYY-MM-DD HH:MM:SS`，可用 `T`）→ 转成 Unix 秒；*额外参数*含 `utc` 或以 `Z` 结尾按 UTC 解释，否则按本地时间。

不自动识别毫秒。本地时间使用当前 Windows 时区的 bias 计算。

## 菜单与快捷键

| 位置 | 命令 | 作用 |
| --- | --- | --- |
| 文件 | 退出 | 关闭窗口 |
| 视图 | 总在最前 | 切换 `WS_EX_TOPMOST`，写入 `Mallette.ini` |
| 语言 | 中文 / English | 切换界面语言 |
| 工具 | 获取当前时间戳 | 把 epoch 秒填进*输入区*，同时显示 UTC 与本地时间 |
| 帮助 | 操作说明 | 内置速查表 |
| 帮助 | 关于 | 版本、署名、免责声明 |

| 快捷键 | 动作 |
| --- | --- |
| `Ctrl+Alt+L` | 随时显示 / 隐藏窗口（全局） |
| `Ctrl+Alt+T` | 切换置顶（全局） |
| `Esc` | 隐藏窗口 |

`Esc` 与 `Ctrl+Alt+L` 都只是隐藏窗口；只有 **文件 → 退出** 或标题栏的 × 才真正结束进程。

## 配置

`Mallette.ini` 位于可执行文件同目录，首次运行自动生成：

```ini
[ui]
topmost=0
```

文件里就这一个开关。语言、窗口位置与标签状态每次启动重置。删掉即恢复默认。

## 已知限制

- **输出区是自绘的只读视图** —— 不能选中、不能复制。要取出结果请用 **导出**。
- 超过 1,024 字节的行在显示时会被强制折行，导出跟随折行后的内容，因此极长的压缩 JSON 可能多出换行。
- **JSON 格式化不做校验**；结构正确性请看树状视图。
- 树状解析器很精简：字符串里的 `\uXXXX` 不会被还原；超过 100 KB 时树视图禁用。
- 正则高亮上限 10,000 处（计数器显示 `10000+`）。
- 时间戳只支持秒级。
- Base64 / URL 解码按 UTF-8 有损处理，不支持二进制往返。
- 导入按 1 MiB 分块以 UTF-8 读取原始字节：不检测 GBK/UTF-16，不剥离 BOM。导出恒为无 BOM 的 UTF-8。
- 没有拖放、托盘图标、单实例锁、最近文件列表。
- 界面假定系统中存在 `Microsoft YaHei` 与 `Consolas`。

## 许可证

Mallette 是自由软件：可依据 **GNU 通用公共许可证第 3 版或任何更高版本** 重新分发和/或修改 —— 全文见 [LICENSE](LICENSE)。

本程序希望它有用，但**不提供任何担保**，甚至不提供适销性或特定用途适用性的默示担保。

## 致谢

用 Rust 编写，依赖 [winapi](https://crates.io/crates/winapi) 绑定与 [regex](https://crates.io/crates/regex) 引擎，未链接其他第三方代码。

© 2026 Colligatio.
