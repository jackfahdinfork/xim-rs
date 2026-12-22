# ZzClawTerm 的 XIM 补丁

[组织仓](https://github.com/jackfahdinfork/xim-rs) 的 `main` 跟踪
[zed-industries/xim-rs](https://github.com/zed-industries/xim-rs)；
产品分支为 `zzclawterm`。本轮基线为 `16f35a2c881b815a2b6cdfd6687988e84f8447d8`。
NyaTerm v2.1.7 通过 GPUI 间接引用 [nyakang/xim-rs](https://github.com/nyakang/xim-rs)，
参考范围为上述基线到 `d422786a20d3da13e610ca8faec6b518dc008f5f`。

## 接入约定

在 GPUI 的 `crates/gpui_platform_linux/Cargo.toml` 中把别名 `xim` 指向本组织仓的
完整提交 SHA，保留包名 `zed-xim`、版本 `0.4.0-zed` 及特性 `x11rb-client`、
`x11rb-xcb`。这一步在 GPUI 迁移时进行。主程序无需直接声明 XIM 依赖。

库只管理客户端私有的通信窗口，应用继续持有共享 X11 连接。找不到有效所有者、
服务窗口被销毁或转换请求失败时，由 GPUI 丢弃当前客户端、清理预编辑状态并安排重连。
重新握手后的焦点、输入上下文和光标位置也由 GPUI 恢复。

| 参考提交 | 本仓提交 | 内容 |
| --- | --- | --- |
| `e36393aa` | `27d21b7`、`cae5937` | 找到可用服务后才创建窗口；客户端接管清理，保留已有事件掩码，监听所有者及独立通信窗口销毁，拒绝失败的选择转换。 |
| `913e7613` | `7cd4cf9` | 公开既有的 ClientCore，直接返回重置回调结果。 |
| `d422786a` | `cae5937`、`9559035` | 在 RustConnection 和 XCBConnection 上检测服务退出、无所有者、重建及独立通信窗口销毁。 |

完整构建还暴露了几项上游问题，均单独提交：`6302249` 修复服务端下划线常量，
`d0ea0bf` 修正示例的包名和 nightly 依赖，`b6adee4` 修复日文切回 ASCII 时
误输出 `(B` 的问题。`1e000ce` 为产品分支增加独立的 Linux CI。

## Linux 验证

使用 Rust 1.100.0、Xvfb、xauth 和 libxcb。仓库忽略 Cargo.lock，首次构建由 Cargo 生成。
测试会改写根窗口的 XIM_SERVERS，务必在专用显示器上执行。

```sh
cargo fmt --all -- --check
cargo build --workspace --all-features
cargo check --locked --workspace --all-features --all-targets
cargo test --locked --workspace --all-features
cargo test --locked -p zed-xim --lib --no-default-features --features client
cargo clippy --locked --workspace --all-features --all-targets
xvfb-run -a sh -c 'XIM_TEST_DISPLAY="$DISPLAY" cargo test --locked --features x11rb-client,x11rb-xcb --test x11_lifecycle -- --ignored --test-threads=1'
```

- 工作区 27 项测试通过（编码 9、解析器 17、重置回调 1）。无默认特性下重置测试也通过。
  格式检查通过，Clippy 成功但仍有上游生命周期、模式匹配和迭代写法警告。
- 独立 Xvfb 测试显式运行普通测试跳过的 1 项。每种连接各做 100 次缺失服务尝试和
  100 次成功初始化再释放，检查根窗口子列表、所有者事件掩码和断开错误。
- 另用临时探针，在专用 Xvfb、D-Bus 和独立配置目录中启动 Fcitx5 5.1.19，
  在同一 XCB 连接上两次完成 XIM Open，分别终止服务并收到 NoXimServer，
  释放客户端后根窗口子列表恢复原状。
- 取 NyaTerm 锁定的 GPUI `ab8c47c1b14a9fd56fb1b8add297ac75a43b7276` 中的
  `xim_handler.rs` 和配套测试，在临时 crate 中原样引用本地库，8 项通过。
  本轮验证范围为协议与处理器，完整应用的候选窗位置、实际输入和失焦恢复留待 GPUI 联调。

## 后续同步

记录旧基线与旧产品分支尖端，审查上游增量并快进 `main`。将 `zzclawterm` 逐项变基，
删除已被上游覆盖的补丁，执行 `git range-diff 旧基线..旧尖端 main..zzclawterm`。
复跑以上检查，尤其要确认重连后旧窗口的事件不会影响新客户端。更新本表后由 GPUI 固定新提交。
