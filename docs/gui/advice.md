# huiyu-gui 框架缺陷与业务层绕过清单（已全部解除）

记录来源：按 `docs/prototype/index.html` 高保真复刻 Huiyu API Tool 桌面工程过程中实际遇到、定位并验证的框架能力缺口。

> ## ✅ 框架修复进展（2026-12-29）
>
> 原清单 **30 条全部已在 `huiyu-gui 0.1.12` 框架侧修复并归档至 [`advice-finished.md`](advice-finished.md)**。
> 本文件不再保留阻塞条目；业务层可逐组删除全部绕过代码，按归档文档中每条的「业务回退」执行。
> 禁止再以「框架尚未支持」为由新增绕过。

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

- **30 条全部解除**：完整框架修复、业务回退指引与验收单测见 [`advice-finished.md`](advice-finished.md)。
- **版本归属**：`huiyu-gui 0.1.12`（见 `huiyu-gui/docs/release/发布总结-0.1.12.md`）。
- **保持现状**：`docs/prototype/index.html` 原型、Ardot 画板与当前已编译通过的业务工程均保持可用；业务层按归档逐组回退即可继续高保真还原。
