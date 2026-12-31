# Huiyu API Tool

[![Rust](https://img.shields.io/badge/Rust-edition%202024-orange.svg)](https://www.rust-lang.org/)
[![License: Apache--2.0](https://img.shields.io/badge/License-Apache--2.0-blue.svg)](LICENSE)
[![SQLite](https://img.shields.io/badge/Storage-SQLite-4479A1.svg)](https://www.sqlite.org/)

一个免登录、纯本地的 API 调试与接口管理工具，基于 Rust 与自绘声明式 GUI 框架 [`huiyu-gui`](../huiyu-gui) 构建。集合树、请求草稿、环境变量与响应历史全部保存在本地 SQLite，无需账号、不上传任何数据。

![主界面与集合树右键菜单](docs/gui/screenshot-main.png)

> **状态**：早期版本（0.1.0），仍在活跃开发中。

---

## 特性

- **免登录、纯本地**：打开即用，所有数据落盘到本机 SQLite，无云端同步、无遥测。
- **多级集合树**：任意深度的文件夹与请求嵌套；双击节点或顶部页签可在原文字位置直接改名，失焦或回车自动保存，Esc 取消。
- **页签工作流**：顶部请求页签支持右键「关闭当前 / 关闭非当前 / 全部关闭 / 关闭保存 / 保存后全部关闭」，保存失败时不关闭，避免丢失未保存草稿。
- **完整 HTTP 请求能力**：
  - Query 参数、请求头（可逐行启用/禁用）
  - Body 类型：`none` / `json` / `raw` / `form`（`x-www-form-urlencoded`）/ `form-data`（文本字段与本地文件上传）
  - Bearer Token 认证
  - `{{变量名}}` 环境变量替换，作用于 URL、参数、请求头、Body 与认证值
- **响应查看与下载**：状态码与耗时、响应头、JSON 自动美化 / 原始视图切换；二进制响应不展示乱码，可直接下载保存，文件名按 `Content-Disposition > URL 末段 > MIME` 自动推断。
- **本地历史**：每次请求自动写入 SQLite 历史，可随时回看当时的响应内容。
- **集合导入导出**：支持 JSON 集合文件导入 / 导出（全部、当前目录、当前请求），以及导出带目录结构的 Markdown 接口文档。
- **四套皮肤**：默认蓝、护眼绿、典雅紫、暗夜黑；运行期切换，窗口底色与页面背景同步变化，无需重建组件树。

---

## 快速开始

### 环境要求

- Rust 工具链（edition 2024，建议 1.85 及以上）
- 同级目录下存在本地 GUI 框架仓库 `huiyu-gui`（`Cargo.toml` 中通过 `path = "../huiyu-gui/huiyu-gui"` 引用）
- 桌面端编译工具链（Windows 上需 MSVC 或 GNU 工具链；TLS 使用纯 Rust 的 `rustls`，不依赖系统 OpenSSL）

### 构建与运行

```bash
# 克隆本仓库与 huiyu-gui 到同一父目录
# parent/
# ├── huiyu-api-tool/
# └── huiyu-gui/

cd huiyu-api-tool
cargo run --offline
```

开发档已配置优化（`opt-level = 2`、依赖 `opt-level = 3`），以提升渲染热路径流畅度。

```bash
# 仅构建
cargo build --offline

# 运行单元测试与集成测试
cargo test --offline

# 运行进程内全功能点测（通过框架事件注入驱动全部回调）
cargo test --offline --features clicktest
```

---

## 数据与配置

| 项目 | 说明 |
| --- | --- |
| 数据库位置 | 可执行文件同目录下的 `data/huiyu_api_tool.db`，首次启动自动建表 |
| 自定义数据库 | 设置环境变量 `HUIYU_API_TOOL_DB=/path/to/your.db` |
| 皮肤 | 顶部皮肤胶囊切换，选择持久化在 `app_setting(skin)` |

主要数据表：`api_node`（集合树）、`api_request`（请求草稿）、`api_history`（响应历史）、`app_setting`（皮肤与环境变量等设置）。

> 注意：历史记录保存响应文本与元信息，不保存原始二进制字节；二进制附件请在收到响应时点击下载按钮保存。

---

## 使用提示

1. **新建请求**：左侧「+ 文件夹 / + 请求」，或在节点上右键选择「新建子文件夹 / 新建请求 / 重命名 / 删除」。右键请求节点时，新建的子项会直接落在该请求下。
2. **原地改名**：双击左侧树节点名称或顶部页签标题，直接在原文字位置编辑；回车或点击别处即保存，Esc 取消。
3. **环境变量**：在「环境变量」页签添加启用的变量，例如 `base_url = https://httpbin.org`，即可在 URL 中写 `{{base_url}}/get`。
4. **文件上传**：Body 选择 `form-data`，字段类型切换为「文件」后选择本地文件，上传时自动按扩展名推断 MIME。
5. **页签管理**：右键顶部请求页签可批量关闭，并在关闭前保存当前编辑器草稿。
6. **导入导出**：点击顶栏「导入 / 导出」菜单，支持 JSON 集合与 Markdown 文档。

---

## 项目结构

```text
├── assets/ui/
│   ├── main.ui                    # 主界面声明式 UI 与事件绑定
│   └── common/skin_styles.ui      # 语义样式表（全部颜色走 var(--token)）
├── src/
│   ├── main.rs / lib.rs           # 应用入口与装配
│   ├── model.rs                   # 视图模型与请求/响应结构
│   ├── skin_store.rs              # 四套皮肤色板、Theme 与运行期 token
│   ├── http_client.rs             # reqwest 异步请求执行、变量替换、下载文件名推断
│   ├── transfer.rs                # JSON 集合导入导出与 Markdown 文档生成
│   ├── db/                        # SQLite 数据源、实体与仓储
│   └── view/
│       ├── main_view.rs           # 主视图状态与全部业务回调
│       └── clicktest.rs           # 进程内全功能点测
├── tests/                         # 数据库 / HTTP / 导入导出集成测试
└── docs/gui/                      # 界面截图与框架问题清单
```

### 技术栈

- GUI：[`huiyu-gui`](../huiyu-gui)（自绘声明式 UI + 运行期换肤）
- 数据库：[`huiyu-db-mapper`](https://crates.io/crates/huiyu-db-mapper)（SQLite）
- HTTP：`reqwest` + `rustls-tls` + `multipart`
- 序列化与工具：`serde` / `serde_json` / `mime_guess` / `uuid` / `chrono` / `tokio` / `tracing`

---

## 贡献

欢迎提交 Issue 与 Pull Request：

- 提交前请运行 `cargo test --offline`，新增交互功能时建议补充 `clicktest` 回归用例。
- 界面颜色请统一使用 `var(--token)`，不要在产品代码中按皮肤硬编码十六进制色值。
- 涉及 GUI 框架本身的缺陷，请在 `huiyu-gui` 仓库反馈或提 PR，并在 `docs/gui/advice.md` 记录。

---

## 许可证

本项目采用 [Apache License 2.0](LICENSE) 开源。

正式公开发布到代码托管平台前，还需注意：

1. `Cargo.toml` 当前通过本地路径依赖 `../huiyu-gui/huiyu-gui`，请同步开源 `huiyu-gui`，或将其发布到 crates.io 后改为版本依赖；
2. 若分发包含第三方依赖的二进制发行包，请按 Apache-2.0 要求附带相应许可证与 NOTICE 声明。
