# ONScripter-EN Rust 移植总结

已在 `rust/` 下完成 ONScripter-EN 的 Rust 移植工程，约 **12,846 行 Rust**，并已通过 `cargo build --release` 与 **29 个单元测试**。

## 主要成果

- **Cargo 工程**：[rust/Cargo.toml](Cargo.toml)，生成可执行文件 `onscripter`。
- **归档读取**：SAR / NSA / NS2、LZSS / SPB 解压、key table、直接文件访问，对应 [rust/src/readers/](src/readers/)。
- **脚本系统**：`ScriptHandler` 字节级分词器、标签/变量/数组/表达式、SJIS/UTF-8 文本、`if`/`for`/`gosub`/`goto` 等，对应 [rust/src/script_handler.rs](src/script_handler.rs) 与 [rust/src/engine/commands.rs](src/engine/commands.rs)。
- **图形与文本**：软件 32bpp Surface、背景/立绘/精灵/仿射精灵、`lsp`/`lsp2`/`msp`/`vsp`/`csp`、按钮与 `select`、文字窗口、TrueType 渲染、clickwait/newpage、BMP 截图，对应 [rust/src/surface.rs](src/surface.rs)、[rust/src/animation_info.rs](src/animation_info.rs)、[rust/src/engine/text.rs](src/engine/text.rs)。
- **声音**：`symphonia` 解码 MP3/OGG/WAV，`cpal` 软件混音，支持 BGM/SE/loop/fade，对应 [rust/src/platform/audio.rs](src/platform/audio.rs)。
- **命令覆盖**：原版 `func_lut` 中的 **362 个命令名全部可识别**；核心命令按原语义实现，少数插件/特效类命令为安全空实现。
- **CLI**：支持 `--root`、`--save`、`--font`、`--window-width`、`--nsa-offset`、`ons.cfg` 等原版选项，见 [rust/src/cli.rs](src/cli.rs)。
- **文档**：[rust/README.md](README.md) 包含模块映射、构建运行方法和限制说明。

## 验证

```text
cargo test        -> 29 passed, 0 failed
cargo build --release -> success
```

另外用小型测试脚本实际运行并截图验证了：英文/Shift-JIS 日文文字渲染、PNG 背景、`for`/`if`/`gosub`/`goto`、`prnum`、`bar`、WAV 播放流程。

## 已知限制

以下部分未做到 1:1 移植，README 中有完整列表：

- `movie` / `avi` 视频播放未实现（命令可识别但跳过）。
- `Layer.cpp` 的 oldmovie/snow/hana 图层特效未移植。
- 原版数十种像素级转场目前统一简化为淡入/交叉淡入/擦除。
- 存档使用 Rust 自有格式 `ONSRUST1`，**不兼容原版 ONScripter 存档**。
- `textgosub`/`pretextgosub`、完整 `rmenu`/回想、`input` GUI 输入框、CD 音频、LUA、`--key-exe` 等为简化或未实现。
- `--fullscreen` 仅接受参数，minifb 下没有真正全屏切换。

构建时 `target/` 已删除（约 900 MB），运行 `cd rust && cargo build --release` 即可重新生成。
