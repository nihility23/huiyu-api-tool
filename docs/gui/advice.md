# huiyu-gui 框架缺陷与业务层绕过清单（1–30 已解除，31–32 阻塞）

记录来源：按 `docs/prototype/index.html` 高保真复刻 Huiyu API Tool 桌面工程过程中实际遇到、定位并验证的框架能力缺口。

> ## ✅ 框架修复进展（2026-12-29）
>
> 原清单 **30 条全部已在 `huiyu-gui 0.1.12` 框架侧修复并归档至 [`advice-finished.md`](advice-finished.md)**。
> 1–30 的业务层绕过已逐组回退；禁止再以「框架尚未支持」为由新增业务层绕过。
>
> ## ⛔ 新增阻塞（31–32，需框架修复后再继续）
>
> 回退 1–30 过程中新发现两处框架生命周期缺口，均需框架侧修改，业务层不做临时绕过，按下文「阻塞范围」等待框架修复。

---

## 新增阻塞清单（BLOCKED）

### 31. 启动期 `on_create()` 落在「孤儿视图」的控件注册表上，命令式控件 API 对最终窗口无效
- **状态**：`BLOCKED`（需框架修复；业务层禁止用 `on_render` 重放、定时重推、延迟回调等绕过）
- **现象**：按归档 §23 把顶部请求标签栏改为 `Tab { id: "req_tab_strip"; TabItemLayout { ... } }` 后，视图模型通过 `global_api::with_tab_by_id("req_tab_strip", |tab| tab.set_pages_from_data(pages))` 注入动态页。`on_create()` 内诊断显示 `Tab count=1`（命中成功），但最终窗口首屏顶部标签栏整条空白（连 `Tab` 的底色 / 分隔线 / `+` 按钮都没有，符合 `TabControl::render` 在 `pages.is_empty()` 时早退的特征）。
- **根因（框架启动链路）**：
  1. `huiyu-gui/huiyu-gui-platform-desktop/src/handler.rs:245` `load_ui()` → `global_api::create_view(&ui_name)` → `#[view]` 注册工厂 `huiyu-gui/huiyu-gui-macros/src/lib.rs:2295` 生成 `|| Box::new(#struct_name::default())`，建出视图实例；
  2. `handler.rs:266` `WidgetFactory::register_view_from_box(view)` → `huiyu-gui/huiyu-gui-core/src/ui/widget_factory.rs:3782` 在这棵**孤儿视图**上调用 `v.on_create().await`；此时 `with_tab_by_id` 命中孤儿视图的 `TabControl`，`set_pages_from_data` 只写入孤儿注册表；
  3. `handler.rs:317` `WidgetFactory::remove_orphan_view(orphan_view_id)` 销毁孤儿组件树（仅保留 `ViewRef` 模型）；
  4. `handler.rs:327` `WidgetFactory::register_view_with_components_and_view_ref(..., Some(vr.clone()))` 用**共享的同一个模型**另建真正渲染的窗口视图。`widget_factory.rs:4434–4452` 只做 `sync_view_data` / `apply_attr_bindings` / `apply_layout_bindings`，**不再调用 `on_create()`**，也没有把孤儿注册表上的命令式控件态迁移过来；
  5. 结果：`on_create()` 里所有 `with_*_by_id` 命令式调用（Tab 动态页、`set_tab_item_vars` 等）对屏幕上存活的控件树全部失效。模型字段通过绑定回灌能恢复（Tree、Select.options、Repeater 正常），但**没有声明式数据通道的控件态**（Tab 动态页）永久丢失。
- **框架侧需修复（二选一，推荐 A）**：
  - **A. 给 `Tab` 增加声明式视图数据绑定**（如 `pages: {{open_tabs}}` / `data: {{open_tabs}}`，由 `sync_view_data` 按 `Vec<TabDynamicPage>` 或带字段的结构列表统一重建页集合与 `header_vars`），使动态页与 Tree/Select/Repeater 一样完全由模型驱动，消除 `on_create` 阶段的命令式注入依赖；
  - **B. 修正启动生命周期**：在 `register_view_with_components_and_view_ref` 建好窗口视图注册表后，对共享 `ViewRef` 再调用一次 `on_create()`（需保证幂等、避免孤儿实例重复执行 DB 初始化 / 副作用），或把孤儿注册表上的 `data_pages_snapshot()` 在窗口视图注册时迁移过去，并为 `TabItemLayout` 模板一并重建。
- **业务回退动作（框架修复后执行）**：
  - 若走 A：`assets/ui/main.ui` 的 `req_tab_strip` 声明 `pages: {{open_tabs}}`（或等价绑定），删除 `src/view/main_view.rs::sync_req_tab_widget()` 中所有 `global_api::with_tab_by_id` 与 `TabDynamicPage` 拼装代码，`open_tabs` 成为唯一权威源；
  - 若走 B：保留 `sync_req_tab_widget()`，但确认 `on_create()` 在最终窗口视图执行一次且幂等，并补「窗口首次渲染后标签栏含方法徽标 + 标题 + 关闭/追加」的端到端验收。
- **阻塞范围**：顶部请求标签栏（归档 §23–§24）的最终显示与「新建/关闭/切换请求标签」联动验收；在此之前**不新增 `on_render` / 定时器 / 延迟重推等绕过**。

### 32. `#[view]` 运行期注册调用 `default()` 而非 `new()`，`on_init()` 钩子从不执行
- **状态**：`BLOCKED`（框架行为与归档 §28 / `#[view]` 文档契约不一致；业务层已用框架 §27 的 `#[default = "..."]` 兜住首屏派生初值，但框架契约仍需修正）
- **现象**：`#[view]` 生成 `new()` 并在 `impl_has_on_init` 为真时插入 `__hyui_v.on_init()`（`huiyu-gui/huiyu-gui-macros/src/lib.rs:1261–1270`），`advice-finished.md` §28 亦明确「`new()` 里 `Self::default()` 之后立即调一次 `v.on_init()`」。但运行期视图工厂注册写死 `|| Box::new(#struct_name::default())`（同文件 `:2295`），实际启动路径从不调用 `new()`，因此 `on_init()` 内所有赋值均不生效。实测诊断：`on_create()` 时 `self.methods.len() == 0`，`Select { options: {{methods}} }` 下拉空白，且 `[Diag] on_init` 日志一次未出现。
- **框架侧需修复**：把 `#[view]` 的注册工厂改为 `|| Box::new(#struct_name::new())`（在 `impl_has_on_init` 为真时；否则保持 `default()` 零回归），并加一条启动路径单测断言 `on_init()` 经 `global_api::create_view` 至少执行一次；同步修订 `advice-finished.md` §28 的验收口径。
- **业务层当前处置**：不保留无效的 `on_init()`；首屏派生初值统一改由框架 §27 支持的字段属性 `#[default = "..."]` 在 `Default::default()` 播种（`methods: seed_methods()`、`skins: seed_skins_default()`、`params/headers/env_vars: seed_kv()` 等），已恢复 `Select.options` 与首屏文案。此为框架既有能力的正当使用，非绕过；待框架修复 #32 后可按需回迁到 `on_init()`。
- **阻塞范围**：`on_init()` 作为启动期钩子的框架契约与回归测试；业务侧 `Select.options` 已不阻塞。

---

## 解除汇总

| 类别 | 原条目 | 框架交付 | 业务回退动作 |
| --- | --- | --- | --- |
| 主题 / 样式 / token | 1–10 | 统一 `parse_color`（含 `var(--token)` / `color-mix` / `rgb()`）、Style `!important` 与 `[key=value]` 属性选择器、`on_style_tokens_changed` 订阅 | 删除 `skin_store::prepare_startup()`、按皮肤手算的阴影/徽标/状态色、逐区手动刷新 |
| Tree 行模板与事件 | 11–16、30 | 行模板颜色/尺寸插值、`auto-icon`、可绑定 `expand-level` / `expanded-keys`、`node_data_at_point`、`Event` 指针/行/节点上下文 | 删除 10 张方法徽标 PNG、`folder_badge.png`、手算像素宽度、`with_tree_by_id` 展开调用、`repeater_item_field` 反查 |
| Select / Repeater | 17–20 | `Select.options` 绑定诊断、Repeater 全键表达式局部烘值与 `Empty` 占位、`Rectangle` 管线、事件行上下文 | 删除 `MethodOption`/`seed_methods()`、派生纯 UI 字段、无文本 Label 冒充指示线 |
| 布局 / 组件 / 文案 | 21–26 | `shrink-overflow` 与溢出诊断、`\{{` 转义、Dialog 按钮栏 Style 化、右键菜单图标资源路径、**Tab 逐页复合 header 模板（`TabItemLayout` + `data-*` / `vars`）**、**Tab leading/trailing 插槽** | 删除坐标硬编码、Dialog 手拼按钮栏；用 `Tab` 替换 `Repeater` 手拼标签栏，把「原始/美化」与复制按钮移回响应子标签栏右侧 |
| 宏 / 状态 / 平台 | 27–29 | `#[state(default = "Path::Variant")]`、**`#[overlay_names(ui = "...")]` 类型安全弹窗/菜单服务与编译期名称校验** | 删除 `Skin::Default` 派生；把 `"name_dialog"` / `"tree_menu"` 等魔法字符串替换为类型安全句柄 |

## 当前状态

- **1–30 全部解除**：完整框架修复、业务回退指引与验收单测见 [`advice-finished.md`](advice-finished.md)。
- **31–32 阻塞中**：均为启动期视图生命周期 / `on_init` 钩子的框架缺口，须框架侧修改后业务层再继续对应回退；业务层不新增绕过。
- **版本归属**：`huiyu-gui 0.1.12`（见 `huiyu-gui/docs/release/发布总结-0.1.12.md`）。
- **保持现状**：`docs/prototype/index.html` 原型、Ardot 画板与当前已编译通过的业务工程均保持可用；除阻塞项外，业务层按归档逐组回退继续高保真还原。
