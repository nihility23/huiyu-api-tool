# huiyu-gui 框架缺陷清单（0.1.12 真机验收新增：34–39；0.1.13 真机高保真复刻新增：40–47、49–55）

> 背景：1–33 已全部归档至 [`advice-finished.md`](advice-finished.md)。本清单记录按 §31–§33 进行业务侧高保真回退与真机启动验收时发现的新框架缺口；业务端不新增绕过，逐条在框架侧补齐并回归。
>
> 编号说明：#48 为预留空号（未产生缺陷条目），代码与 0.1.13 文档中保留 #49–#54 原编号以与修复注释一一对应。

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

## 40. `Tab → ScrollView → Repeater → Input` 页内输入框不可聚焦、不可编辑

- **现象**：Params / Headers / 环境变量表中由 `Repeater` 展开的 `Input` 点击无光标、键入无响应，业务侧一度考虑命令式接管输入。
- **根因**：`TabControl` 缓存子件仅覆盖直接子 `ScrollView`，不认识 `ScrollView` 内 `Repeater` 展开出的 `Input`；且 `Input::set_cursor_from_click_cached` 一类无 `Render` 上下文的光标定位入口缺失。
- **框架修复**：`tab.rs` 新增 `TabNoopRender`、`page_scrollviews()` 与 `handle_content_click` / `handle_char_input` / `handle_key_event` / `has_focused_input` 下钻；`input.rs` 新增 `set_cursor_from_click_cached`、`start_drag_selection_cached`，并在点击定位后冒泡 `@input`。
- **业务回退**：无（业务继续声明式 `Input { value: {{k}} @input: "on_param_key_input" }`）。
- **验收**：`page_scrollview_input_downlink_supports_click_char_and_key`、`page_input_click_focuses_bubbles_input_and_excludes_sibling`；真机参数名/参数值、请求头、环境变量可逐字编辑并落库。

## 41. `Empty` 空列表占位模板触发「未知组件标签」告警

- **现象**：启动日志出现 `未知组件标签 'Empty' ... 已跳过、不创建 widget`，空列表占位文案不显示。
- **根因**：`widget_factory.rs::expand_repeaters_in` 空列表分支把 `Empty` 原样注入骨架，`create_widget` 无该标签实现。
- **框架修复**：注入骨架时把 `Empty` 归一化为透明 `VLayout`（复用现有布局容器管线）。
- **业务回退**：无。
- **验收**：真机启动日志不再出现该告警。

## 42. Tab 顶缘 2px 主色指示线（`tab-indicator-position: "top"`）

- **现象**：原型 `.req-tab.active` 的 2px 主色线在页签**顶缘**，框架仅有底部指示线。
- **根因**：`TabControl` 无顶缘指示线属性；`widget_trait.rs` Tab 建件臂与 `catalog.rs` 白名单未解析该属性。
- **框架修复**：`tab.rs` 增 `tab_indicator_top`，`widget_trait.rs` 建件臂解析 `tab-indicator-position: "top" | "bottom"`，`catalog.rs` 登记属性；顶缘绘制 2px 主色线。
- **业务回退**：`req_tab_strip` 声明 `tab-indicator-position: "top"`。
- **验收**：真机顶部请求标签选中页顶缘出现 2px 主色线，底部指示线消失。

## 43. Tab 页签右缘 1px 竖分隔线（`tab-item-divider: true`）

- **现象**：原型 `.req-tab` 之间由右缘 1px 竖线分隔，框架页签无分隔线。
- **根因**：`TabControl` 无竖分隔线开关，DSL 属性未解析。
- **框架修复**：`tab.rs` 增 `tab_item_divider`，`widget_trait.rs` / `catalog.rs` 解析 `tab-item-divider: true`，页签右缘绘制 1px 分隔线。
- **业务回退**：`req_tab_strip` 声明 `tab-item-divider: true`。
- **验收**：真机多请求标签之间可见 1px 竖分隔线。

## 44. Splitter 面板内 `Select` 无命中分支，下拉恒不展开

- **现象**：请求方法下拉点击后无任何浮层；即使浮层出现，选中 `POST` 保存后 SQLite 中 `method = "0"`。
- **根因**：
  1. `Splitter::hit_content_child` 无 `Select` 分支，点击落入末尾被吞；
  2. `#[view]` 宏对 `Vec<String>` 生成的 `SelectOption` 以数组下标作 `value`（`"0"~"7"`），`options: {{methods}}` 导致回灌/保存写出 `"0"`。
- **框架修复**：`splitter.rs` 新增 `Select` 命中臂，展开/收起冒泡 `InnerSelectOverlayReq::Register/Unregister`、选中项冒泡 `@change`，并新增 `pending_overlay` / `take_pending_overlay`；`widget_trait.rs` 消费 `splitter.take_pending_overlay()` 并登记 `overlay_inner_sources`。
- **业务回退**：`assets/ui/main.ui` 方法 `Select` 由 `options: {{methods}}` 改为 8 个显式 `Option { label: "GET" value: "GET" }`；修复既有测试库中 `method='0'` 的脏记录。
- **验收**：`splitter_panel_select_expands_and_bubbles_overlay`；真机选择 `POST` 后保存，SQLite `update api_request` 日志中 `method = "POST"`。

## 45. Tree 建件臂未解析 `auto-icon: false`，模板自绘图标与隐式图标重叠

- **现象**：左侧集合树文件夹图标出现重影/双图标。
- **根因**：`widget_trait.rs` Tree 建件臂未解析 DSL `auto-icon: false`，虽 `Tree::set_attr("auto-icon", ..)` 支持，建件期仍默认自动绘制一份图标，与 `TreeItemLayout` 中的 `Image { src: "{{icon}}" }` 重叠。
- **框架修复**：建件臂补齐 `auto-icon` 解析（与 `set_attr` 同口径）。
- **业务回退**：无（业务继续声明式 `auto-icon: false` + 行模板自绘图标）。
- **验收**：`tree_auto_icon_false_honored_at_creation`；真机树图标无重影。

## 46. Tree 行模板 HLayout 逐行 `hidden: "{{field}}"` 未解析

- **现象**：非激活树节点也显示行尾「⋯」按钮。
- **根因**：`Tree` 自绘 HLayout 用 `layout_util::visible_children` 静态判 `hidden`，插值字符串恒判可见；绘制与命中共用同一过滤口径。
- **框架修复**：`tree.rs` 新增 `visible_hlayout_children`，按 `RowDataCtx` 逐行解析 `hidden: "{{field}}"` 并回落静态 `hidden` 判定；`calc_hlayout_child_positions` 同步采用，绘制与热区一致。
- **业务回退**：`TreeItemLayout` 行尾 `Button { hidden: "{{more_hidden}}" }`，`MainView::apply_tree_active` 仅对激活行输出 `"false"`。
- **验收**：`row_template_hlayout_hidden_interpolates_per_row`；真机仅激活请求行显示「⋯」。

## 47. Tree 行模板 Label 不支持 `font-weight`

- **现象**：激活请求行无法按原型 `.tree-node.selected { font-weight: 550 }` 加粗。
- **根因**：`tree.rs::render_label_at` 固定用 `Font::new(theme.font_family, font_size)`，未解析节点 `font-weight`（含 `{{field}}` 行插值）。
- **框架修复**：按 `RowDataCtx` 解析 `font-weight` 字面量/插值，映射到 `FontWeight`（`550 → SemiBold`、`700 → Bold`、`450 → Medium`）。
- **业务回退**：行模板名称 `Label { font-weight: "{{name_weight}}" }`，激活行输出 `"550"`、其余 `"400"`。
- **验收**：`tree::tests` 54 项通过；真机激活行加粗、主色文字、浅主色底。

## 49. Splitter→Tab / ScrollView→Tab 页内 `Select` 的 Overlay 请求未冒泡

- **现象**：Body / Auth 类型下拉点击后 `is_expanded` 已变 `true`，但浮层未注册、不可见。
- **根因**：`TabControl::pending_overlay` 未被 `Splitter` 与 `ScrollView` 回收上抛，`WidgetRegistry` 收不到 `InnerSelectOverlayReq::Register`。
- **框架修复**：`splitter.rs` 在 `TabStripAction::Ignored` 与嵌套 Splitter 分支回收 `tab.take_pending_overlay()` / `inner.take_pending_overlay()`；`scrollview.rs` 在 Tab 转发路径回收 `tab.take_pending_overlay()`。
- **业务回退**：无。
- **验收**：`splitter_bubbles_tab_page_select_overlay`；真机 Body / Auth 类型浮层可见并可展开。

## 50. Tab / Splitter 页内 `Select` 误用组件自身宽高作视口，下拉上翻盖住主体

- **现象**：Body / Auth 类型下拉向上翻转，浮层盖住 Select 自身与上方内容。
- **根因**：页内 `Select` 计算下拉方向时 `viewport_width / viewport_height` 取自身宽高或 0，未同步整窗视口。
- **框架修复**：`splitter.rs` / `scrollview.rs` 同步 `tab.viewport_width / viewport_height`；`tab.rs` / `splitter.rs` 中 `Select` 视口回退改为 `self.x + self.width` / `self.y + self.height`。
- **业务回退**：无。
- **验收**：真机 Body / Auth 下拉按整窗高度判定方向，不再上翻覆盖主体。

## 51. `Splitter::find_widget_by_id` 不下钻 Tab / ScrollView，Overlay 命中链反查失败

- **现象**：浮层选项点击已命中 `Select` 的 id，但 `overlay_inner_sources` 反查不到真实子件指针，选项选择无反应。
- **根因**：Splitter 面板子件不进主 `WidgetRegistry::widgets`，`Splitter::find_widget_by_id` 仅下钻嵌套 Splitter，未下钻 `TabControl` / `ScrollView`。
- **框架修复**：`splitter.rs::find_widget_by_id` 补齐 `TabControl` / `ScrollView` 下钻（注意 `cw.as_ref()` 避免 `Box<dyn Widget>` 双重解引用）。
- **业务回退**：无。
- **验收**：真机 Body / Auth 下拉选项可选，`@change` 回灌模型。

## 52. 声明式 `current: {{field}}` 先于 `pages: {{open_tabs}}` 下发时被压回旧标签

- **现象**：点击集合树「创建用户」加载了正确请求，但顶部请求标签仍停留在「获取用户列表」。
- **根因**：同一帧内 `pages` 与 `current` 绑定的下发顺序不固定；`set_pages_from_data` / `restore_data_pages` 按旧 `selected_index` 重置选中态，覆盖了已下发的 `current`。
- **框架修复**：`tab.rs` 新增 `TabControl.bound_current`，`set_attr("current", ..)` 记录绑定目标，页集合重注后优先重放。
- **业务回退**：无。
- **验收**：`bound_current_survives_pages_reinjection`；真机点击树请求后顶部标签同步切换为「创建用户」。

## 53. 连续换肤时 `reapply_styles_to_live_views` 覆盖 `view.components`，丢失 `var(--token)` 重放源

- **现象**：默认蓝 → 护眼绿正常，护眼绿 → 默认蓝时侧栏等 Splitter 面板底色残留旧皮肤色。
- **根因**：`widget_factory.rs::reapply_styles_to_live_views` 末尾 `view.components = styled;` 把原始组件树覆盖为 token 展开后的树，下一次换肤再 diff 时已辨不出哪些属性随 token 变化。
- **框架修复**：移除该覆盖，`view.components` 始终保留原始 `var(--token)` 引用作为重放源，仅把 diff 下发给活件。
- **业务回退**：无（`on_skin_click` 增加 `mark_dirty("skins")` / `mark_dirty("skin_name")` 仅刷新皮肤圆点与名称）。
- **验收**：`advice53_skin_replay_tests::consecutive_skin_changes_replay_from_original_token_refs`；真机蓝→绿→蓝→紫→蓝往返，主体各区域底色逐次同步回退。

## 54. Repeater 合成节点不在解析期 inline 快照，换肤重放冲掉行数据烘出的 inline 色

- **现象**：连续换肤后顶栏皮肤圆点只保留本次 `selected` 变化的 2 个，其余圆点被涂成与底栏同色而「消失」；窗口重排（全量渲染）后 4 个圆点又全部出现。
- **根因**：`huiyu-gui-ui/src/tree/style.rs::apply_styles_rec` 以 `snap.get(&comp.id)` 取解析期 inline 快照；`INLINE_STYLES` 只在 DSL 解析期抓拍，Repeater 展开出的合成节点换发新 id、不在快照中，于是 `.skin-skin-dot { background-color: "var(--surface-alt)" }` 在换肤重放时冲掉了行数据烘出的 `background-color: "{{bg}}"`；仅 `selected` 变化的 2 个合成节点随后被 Repeater 增量重烘救回。
- **框架修复**：`widget_factory.rs::expand_repeaters_in` 在注入合成节点前调用新增的 `style_sheet::capture_inline(&injected)`，把行数据烘出的 inline 样式按新 id 登记进快照；`style.rs` 抽出 `inline_styles_of(comp)` 供单节点抓拍复用，`apply_styles_rec` 仍严格按快照守「inline 恒胜（`!important` 除外）」。
- **业务回退**：无。
- **验收**：`tree::style::tests::synthetic_repeater_node_keeps_baked_inline_over_class_rule`；真机连续换肤 4 个皮肤圆点始终齐全、颜色正确。

## 55. Style 属性选择器 `[key=value]` 不随 `{{field}}` 运行期绑定重算（仅登记，待框架修复）

- **状态**：**待框架修复**（按用户口径，本轮不改框架代码，仅登记）。
- **现象**：响应状态徽标 `405 Method Not Allowed` 与历史卡片方法徽标 `POST` / 状态码始终为默认灰色，未套用 `.skin-status-pill[data-status=err]`、`.skin-hist-method[data-method=POST]`、`.skin-hist-status[data-status=err]` 的主题色；原型中 405 为红底红字、POST 为橙底橙字。
- **根因**：`huiyu-gui-ui/src/tree/style.rs::apply_styles_rec` 在解析期按 `INLINE_STYLES` 快照 + `StyleRule` 把属性选择器结果烘进组件树；`data-status: {{data_status}}` / `data-method: {{method}}` 在解析期是 `AttrValue::Interpolation`，无法匹配 `[data-status=err]`。运行期 `WidgetFactory::sync_view_data` 只把求值后的字面值写进 `view.components` 与活件 `set_widget_attr`，**不重跑 `apply_to_tree`**，故属性选择器规则永不被重新求值。
- **框架修复口径（待办）**：在 `set_widget_attr` 或 `sync_view_data` 回灌带选择器相关属性后，对受影响节点重跑一次样式规则应用（保留 inline 基线，见 #54）并把命中的样式属性下发活件；需补「运行期 `data-*` 变化驱动 `[key=value]` 选择器」单测与换肤重放回归。
- **业务侧声明式处理**：`MainView` 增 `status_fg` / `status_bg`、`HistoryCard` 增 `method_color` / `method_bg` / `status_color`，按 `data_status` 与 `Skin::method_tokens` 输出 `var(--success)` / `var(--danger)` / `var(--m-post)` 等 token 引用，由 `.ui` 的 `color: "{{status_fg}}"` / `background-color: "{{method_bg}}"` 直接绑定（仍是声明式数据绑定，无命令式控件操作）。

---

## 当前状态与口径

- **34–47、49–54 共 20 条已在框架侧修复**，业务端不新增绕过；顶部请求标签栏（`pages` / `current` / `dirty` 圆点）、请求子标签栏（计数 pill）、集合树行模板、参数 KV 表、Body / Auth 下拉与换肤重放均按 `View` 模型声明式驱动。
- **#55 仅登记、待框架修复**；业务侧暂以声明式绑定颜色字段保持高保真。
- **高保真既有能力**（不计入缺陷）：`Notification` 底部居中 Toast、`Code` JSON 语法高亮（`language: {{response_lang}}` / `readonly`）、`Button.icon` SVG 图标、`TabTrailing` 响应区附加操作、`TabPage { data-*="字面量" }` 静态逐页 header_vars。
- **验收命令**：`cargo check --all-targets`、`cargo test`、`cargo test -p huiyu-gui-core --lib -- advice3`、`cargo test -p huiyu-gui-core --lib -- item_header_template`，以及桌面端真机启动截图核对。
