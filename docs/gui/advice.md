# huiyu-gui 框架缺陷清单（0.1.12 真机验收新增：34–39）

> 背景：1–33 已全部归档至 [`advice-finished.md`](advice-finished.md)。本清单记录按 §31–§33 进行业务侧高保真回退与真机启动验收时发现的新框架缺口；业务端不新增绕过，逐条在框架侧补齐并回归。

---

## 34. `TabItemLayout` / `TabLeading` / `TabTrailing` 子树被视图级布局绑定通道下钻

- **现象**：`TabItemLayout` 内写 `hidden: {{dirty == 0}}` / `hidden: {{count == 0}}` 时，启动日志报 `绑定表达式 {{{{dirty == 0}}}} 诊断 [列 2]: 未知字段 dirty`，随后报 `view=2 整树重建后仍有 2/7 条布局绑定未解析回具体值`；模板逐页条件表达式被视图级求值器消费，条件显隐失效。
- **根因**：`huiyu-gui-core/src/ui/widget_factory.rs::collect_layout_bindings_from_tree` 把 `TabItemLayout | TabLabelTemplate | TabLeading | TabTrailing` 列为 `(false, true)`（自身不登记、子件下钻），`register_dialog_inner_bindings` 的模板跳过表也漏了这四个标签。模板子树的 `{{field}}` 作用域是 `TabControl` 的逐页 `header_vars`，不是视图模型字段。
- **框架修复**：两处均按 `Repeater` 委托母版口径改为 `(false, false)` / 直接跳过；模板绑定只由 `TabControl::instantiate_item_template` + `item_node_hidden` 按逐页 vars 求值；`item_node_hidden` 的稀疏 `header_vars` 查找对未声明变量兜底为 `"0"`（`count == 0` / `dirty == 0` 天然隐藏），消除无变量页签上残留的一次性 `未知字段 count` 误报诊断。
- **业务回退**：无（业务 `TabItemLayout` 条件表达式写法保持不变）。
- **验收**：真机启动日志不再出现 `未知字段 dirty` / `未知字段 count` 与未解析布局绑定告警；`tab::item_header_template_tests::item_template_hidden_and_visible_expressions_follow_page_vars`（含空 vars 缺省断言）保持通过。

## 35. `TabItemLayout` 逻辑包裹未剥离，带模板的 `Tab` 整条页签栏空白

- **现象**：`Tab { TabItemLayout { HLayout { ... } } }` 在真机中页签栏完全空白（只剩选中下划线），日志出现 `未知组件标签 'TabItemLayout' ... 已跳过、不创建 widget`。无 `TabItemLayout` 的响应区 `Tab`（Body/Headers）显示正常。
- **根因**：`widget_trait.rs` 的 `create_widget("Tab")` 把 `child.clone()`（根标签仍为 `TabItemLayout`）直接交给 `tab.set_item_template`；而 `TabControl::render_tab_item` 的 match 只处理 `HLayout | BoxLayout | VLayout | Label | Text`，`TabItemLayout` 落入 `_ => render_child_component`，按 `component.id` 查不到 widget（模板标签不建件）⇒ 整棵模板子树什么都不画。
- **框架修复**：收集 `TabItemLayout | TabLabelTemplate` 时改用 `wrap_content(child)` 取其内容子树作为 `item_template` 根（单子直接取、多子包 VLayout），与 §23「first-child 包裹修复」同口径；同时 `render_tab_item` 的 Label 分支改为 `resolve_item_text_with_vars(comp, title, vars)`，与宽度估算共用逐页变量口径。
- **业务回退**：无（业务继续用 `TabItemLayout { HLayout { ... } }` 声明式模板）。
- **验收**：真机启动后顶部请求标签栏与请求子标签栏标题均正常渲染，日志不再出现 `未知组件标签 'TabItemLayout'`；`tab::item_header_template_tests` 4 项保持通过。

## 36. Splitter 内 `Tab { pages: {{field}} }` 声明式页集合恒为空

- **现象**：`assets/ui/main.ui` 中 `req_tab_strip` 位于 `SplitterPanel → VLayout` 内，声明 `pages: {{open_tabs}}` 后首屏 `pages=0`，顶部请求标签栏无任何页签；命令式 `with_tab_by_id` 却能命中同一 Tab。
- **根因**：`WidgetRegistry::is_widget_tab` 只查主注册表与 `find_nested_widget`，`set_tab_pages_data` 更只查 `self.widgets.get(&widget_id)`；而 Splitter 面板子件由 `Splitter::create_and_push` 创建并内部持有（不进主注册表），与 `with_tab_by_id` 已有的 Splitter 下钻路径不同口径。
- **框架修复**：新增 `WidgetRegistry::find_tab_ptr_by_id`，复用 `Splitter::find_widget_by_id` 穿透 Splitter；`is_widget_tab` 与 `set_tab_pages_data` 统一走该入口；页集合变化时若目标不在主注册表则 `request_full_render()`，让 Splitter 宿主自绘立刻重画。
- **业务回退**：业务侧 `req_tab_strip` 声明 `pages: {{open_tabs}}` + `current: {{active_tab_index}}`，`src/view/main_view.rs` 删除 `sync_req_tab_widget()` 的全部 `with_tab_by_id` / `TabDynamicPage` 拼装（§31 方案 A 完整落地）。
- **验收**：真机首屏顶部显示 `GET 获取用户列表` + `+` 追加按钮；`ui::widget_factory::advice33_tab_declarative_pages_tests::declarative_pages_drive_tab_pages_and_header_vars` 保持通过。

## 37. `set_pages_from_data` 未按逐页 `header_vars` 重算模板页宽

- **现象**：声明式 `pages: {{open_tabs}}` 注入多个请求标签后，方法徽标与标题、相邻标签互相压字（如「创建用户」的「户」被下一个 `GET` 徽标覆盖），而静态 DSL `TabPage` 宽度正确。
- **根因**：静态页在建件完成阶段由 `apply_item_template` 按逐页 `header_vars` 折算 `page.width`；动态页注入发生在之后，`set_pages_from_data` 只调 `refresh_page_widths()`，而该函数在 `item_template.is_some()` 时直接返回，导致动态页沿用默认窄宽。
- **框架修复**：`set_pages_from_data` 在 `item_template` 存在时逐页调用 `estimate_item_width_with_vars(&tpl, &page.title, &page.header_vars)` 写入 `page.width`，与静态页 `apply_item_template` 同口径。
- **业务回退**：无。
- **验收**：真机多标签（GET/POST 混合方法 + 中文标题）页签宽度互不重叠，关闭 × 与 + 追加按钮定位正常。

## 38. `TabPage { data-*={{field}} }` 缺少运行期声明式回灌通道

- **现象**：请求子标签的 Params / Headers / 历史计数 pill（原型 `.subtab .pill`）在首屏无法由模型声明式驱动；若业务改走 `on_create` / 回调里 `with_tab_by_id("req_tab", set_tab_item_vars)` 命令式注入，会被后续整树重建清回 `data-count: "0"`，首屏 pill 消失。
- **根因**：
  1. `widget_trait.rs` 解析 `TabPage` 的 `data-*` 时把 `AttrValue::Interpolation(s)` 当作**字面字符串** `s` 写入 `header_vars`（`data-count: {{params_count}}` 变成 `count="params_count"`，pill 显示字段名）；
  2. 静态 `TabPage` 的逐页变量只有建件期静态字面量与命令式 `set_tab_item_vars`，没有随视图模型 `{{}}` 绑定的运行期回灌通道，整树重建后命令式注入的 vars 不重放。
- **框架修复**：
  - `register_bindings` 的 `Tab` 分支与 `register_dialog_inner_bindings`（覆盖 Splitter / Dialog 内 Tab）把 `TabPage { data-*={{field}} }` 以伪属性 `page:{页索引}:{变量名}` 登记进 Tab 自身的 `attr_bindings`，与标量绑定共用同一套视图模型求值、脏/指纹重放与重建后重推；**页索引只计 `TabPage` / `TabItem`**（跳过 `TabItemLayout`、`TabLeading`、`TabTrailing`，否则计数整体错位一页）；
  - `WidgetRegistry::set_widget_attr` 拦截 `page:` 伪属性，经 `find_tab_ptr_by_id` 命中 Tab（含 Splitter 内），调用新增的 `TabControl::set_page_header_var(index, key, value)` 更新逐页变量并重算页宽；
  - `TabPage` 建件期对 `data-*` 的 `AttrValue::Interpolation` / `Expression` 跳过，不把字段名当字面值。
- **业务回退**：`assets/ui/main.ui` 改 `TabPage { title: "Params" data-count: {{params_count}} }` / `Headers: {{headers_count}}` / `历史: {{history_count}}`；`MainView` 增三个纯模型派生计数字段，`refresh_subtab_counts()` 只写模型字段，删除 `sync_req_subtab_counts()` 与全部 `global_api::with_tab_by_id("req_tab", ...)` 调用。业务侧对 `Tab` 的命令式注入清零。
- **验收**：真机首屏 Params / Headers 显示启用项计数 pill、历史为 0 时隐藏；增删/勾选参数或请求头、清空历史后计数实时变化；整树重建与换肤后 pill 不丢失。真机首屏截图核对：`Params 1`、`Headers 1`、`Body / Auth / 环境变量 / 历史` 无 pill（历史计数 0）；点击「+ 添加参数」后 `Params` 实时变为 `2`。

## 39. `TabItemLayout` 模板 Label 忽略显式空文本、自身 `height` 与 `border-radius`

- **现象**：编辑请求触发 `dirty` 圆点显示后，页签内出现一条 5px 宽、38px 高的橙色竖条，且页签标题被重绘一遍并压住关闭 `×`；请求子标签的计数 pill 背景同样被拉成 18×38 的竖条而非 18×15 的小圆角胶囊。
- **根因**：
  1. `tab.rs::resolve_item_text_with_vars` 在 `resolve_item_vars` 结果为空时一律回退 `title.to_string()`，原本是为兼容「未写 `text` 的旧模板」，但模板里显式写 `text: ""` 的装饰性 Label（dirty 圆点）也被回退成页标题；该 Label 仅 5px 宽，按 `tx = x + (w - tw) * 0.5` 向左溢出，重绘一份标题并盖住关闭按钮；
  2. `tab.rs::render_tab_item` 的 `"Label" | "Text"` 分支用父容器传入的整条页签高 `h` 画 `background-color` 矩形，且垂直居中、文本对齐全部基于 `h`，完全忽略模板节点自己声明的 `height`、`v-align`、`h-align`、`border-radius`。
- **框架修复**：
  - `resolve_item_text_with_vars` 仅在**未声明 `text` 属性**时回退页标题；显式 `text: ""` 保持空文本，渲染时跳过文字绘制；
  - `render_tab_item` 的 Label 分支按节点自身 `height` / `v-align` 计算盒位置 `ny, node_h`，底色矩形改用 `Rectangle::new_with_radius` 并按 `border-radius` 不超过短边一半钳制；文本按 `h-align` 定位、以 `ny, node_h` 垂直居中。
- **业务回退**：无（业务 `TabItemLayout` 继续声明 `text: ""` + `width: 5px` + `height: 5px` + `border-radius: 3px` 的 dirty 圆点，以及 `width: 18px` + `height: 15px` + `border-radius: 5px` 的计数 pill）。
- **验收**：`tab::item_header_template_tests::item_template_decorative_label_keeps_own_box_and_empty_text` 钉住「显式空文本不回退标题、5×5 圆点背景盒、radius 钳制」；真机交互确认：点击「+ 添加参数」后 `Params` pill 实时递增、`Headers 1` 为 18×15 小圆角胶囊（修复前为 18×38 竖条），选中页签出现 5×5 橙色 dirty 圆点且标题与关闭 `×` 无压字；点击「保存」后日志记录 DB update 与底部居中 Toast。

---

## 当前状态与口径

- **39 条全部在框架侧修复或修复中**，业务端不新增绕过；顶部请求标签栏（`pages` / `current` / `dirty` 圆点）与请求子标签栏（计数 pill）均按 `View` 模型声明式驱动。
- **高保真既有能力**（不计入缺陷）：`Notification` 底部居中 Toast、`Code` JSON 语法高亮（`language: {{response_lang}}` / `readonly`）、`Button.icon` SVG 图标、`TabTrailing` 响应区附加操作、`TabPage { data-*="字面量" }` 静态逐页 header_vars。
- **验收命令**：`cargo check --all-targets`、`cargo test`、`cargo test -p huiyu-gui-core --lib -- advice3`、`cargo test -p huiyu-gui-core --lib -- item_header_template`，以及桌面端真机启动截图核对。
