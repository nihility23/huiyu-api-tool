# huiyu-gui 框架缺陷已修复归档（对应 `advice.md` 已完成条目）

记录来源：从 `advice.md` 逐条落地到 `huiyu-gui` 框架层后归档。原条目编号保持不变，便于与业务层回退清单、发布总结逐条对照。

**归档范围**：`advice.md` 累计 62 条已修复条目（1–33 归 0.1.12；34–47、49–57 归 0.1.13；59–62、63 归 0.1.14；64 归 0.1.15；#48 为预留空号、#58 为截图误报撤销），**全部在框架侧闭环**；当前未闭环项见 [`advice.md`](advice.md)。

**归属版本**：1–33 归 `huiyu-gui 0.1.12`（见 `huiyu-gui/docs/release/发布总结-0.1.12.md`）；34–47、49–57 归 `huiyu-gui 0.1.13`（见 `huiyu-gui/docs/release/发布总结-0.1.13.md`）；59–62、63 归 `huiyu-gui 0.1.14`（见 `huiyu-gui/docs/release/发布总结-0.1.14.md`）；64 归 `huiyu-gui 0.1.15`（见 `huiyu-gui/docs/release/发布总结-0.1.15.md`）。以下只写框架侧能力与验收口径，不涉及业务工程实现。

---

## 一、主题、样式与 token 系统（1–10）

### 1. 启动期 token 未注册，首屏 `var(--token)` 不展开
- **框架修复**：颜色解析统一收口到 `huiyu-gui-core/src/ui/builder.rs::parse_color`，遇到 `var(--token)` 即按当前 `style_tokens()` 展开；`set_style_tokens` 首次安装时即对已注册视图重放声明式与 inline 样式并请求全量重绘，token 晚于 `.ui` 解析安装也能在缓存树上展开。
- **业务回退**：删除 `skin_store::prepare_startup()` 及 `configure()` 中的提前安装调用。
- **验收单测**：`style_sheet::tests::late_token_install_expands_on_cached_tree_replay`、`color_token_and_mix_tests::parse_color_expands_style_tokens_and_color_mix`。

### 2. inline 颜色压过 `Style` class 的 token 重放
- **框架修复**：`huiyu-gui-ui/src/tree/style.rs` 的 `StyleRule` 增加 `important` 集合与 `strip_important`，声明 `background-color: "var(--primary) !important"` 的 Style 规则按 CSS 口径压过普通 inline，且 inline 中的 `var(--token)` 本身随 token 表重放。普通 inline 仍保持 `inline > #id > .class > tag > theme` 优先级，运行期 `{{}}` 绑定永不被 class 覆盖。
- **业务回退**：主题色可写 inline `var(--token)`，需压过 inline 的场景在 Style 规则加 `!important`，不再禁写 inline 主题色或显式写 `transparent` 防覆盖。
- **验收单测**：`style::tests::important_style_rule_overrides_inline_and_replays_tokens`、`style::tests::inline_var_tokens_replay_on_theme_change`。

### 3. inline `var(--...)` 与 class 重复书写
- **框架修复**：明确 inline 契约——inline `var(--token)` 由 `expand_inline_style_tokens` / `apply_styles_with_tokens` 按当前 token 表参与首屏展开与换肤重放，不必为「首屏怕不生效」在 class 之外重复声明。
- **业务回退**：删除同一属性上的冗余 `background-color: "var(--surface)"` 重复写法。

### 4. `box-shadow` 不支持 token / `color-mix`
- **框架修复**：`STYLE_PROPS` / `ALL_STYLE_PROPS` 纳入 `box-shadow`；`parse_color` 新增 CSS `color-mix(in srgb, <color> [pct%], <color> [pct%])` 与 `rgb()/rgba()` 解析（支持 `var(--token)` 与 `transparent`，按顶层逗号切分不被内部逗号干扰；混合按预乘 alpha 口径，`transparent` 不压暗主色），`parse_box_shadow_str` 复用它。阴影色随 Style 与 token 重放。
- **业务回退**：`box-shadow: 0 3px 10px color-mix(in srgb, var(--primary) 30%, transparent)` 可直接声明，不再为每套皮肤硬编码十六进制阴影。
- **验收单测**：`color_token_and_mix_tests::parse_color_expands_style_tokens_and_color_mix`。

### 5. 换肤胶囊选中环颜色硬编码
- **框架修复**：`border-color` 属 `STYLE_PROPS` 且走统一 `parse_color`，支持 `var(--text)` 并随换肤重放。
- **业务回退**：选中描边改 `var(--text)`。

### 6. 历史卡片次要文字色硬编码
- **框架修复**：文本 `color` 同样走统一 `parse_color` + Style token 重放，Repeater 内的 Label 不例外。
- **业务回退**：次要文字改 `var(--text-muted)`。

### 7. 方法徽标颜色在静态 PNG 资源中与色板双源维护
- **框架修复**：Tree 行模板的 `color` / `background-color` / 伪类色支持行数据插值与 `var(--token)`（见第 11 条），业务层可用纯文本 + 语义色类渲染徽标，不再依赖预生成 PNG。
- **业务回退**：删除 `{m,md}_*.png` 徽标、生成脚本与 `method_badge()` 皮肤路径映射。

### 8. 换肤胶囊的样式与状态由 ViewModel 手工计算
- **框架修复**：`Style` 选择器支持属性 / 状态选择器 `[selected=true]`、`[data-status=ok]`（与 `.class` / `#id` / 后代链组合，权重等价于 class）；`RadioGroup` 已有 `options: {{list}}` / `value: {{v}}` 绑定与 `get_selected_value()`。选中态的背景 / 描边宽度完全由 Style 按 `selected` 状态驱动。
- **业务回退**：删除 `SkinItem { bg, ring, active, border_width }` 等 UI 派生字段与 `on_skin_click` 中的列表重算。
- **验收单测**：`style::tests::attribute_selector_matches_data_and_state_attrs`。

### 9. 状态徽标与响应状态色由 ViewModel 按皮肤重算并 inline 绑定
- **框架修复**：`Style` 属性选择器 `[data-status=ok]` / `[data-method=post]` 可直接匹配 Repeater 烘焙出的状态属性，颜色映射全部落在声明式 `Style` + `var(--token)`，视图模型只输出语义枚举值。
- **业务回退**：删除 `status_color` / `status_pill_bg` / `method_color` / `method_bg` 等按皮肤拼十六进制的字段，改用 `data-status` / `data-method` + 语义 class。
- **验收单测**：`style::tests::attribute_selector_matches_data_and_state_attrs`。

### 10. 换肤后必须由业务层手动逐个刷新各区域
- **框架修复**：新增 `style_sheet::on_style_tokens_changed` / `StyleTokensListener`（Drop 自动注销）主题变更订阅，回调在 `STYLE_TOKENS` / `VIEW_REGISTRY` 锁外执行，集中失效无法用 `var(--token)` 表达的派生资源；`set_style_tokens` 已自动重放声明式样式与 inline token 并发起全量重绘。
- **业务回退**：删除 `on_skin_click` 里逐区（skins / tree / history / open_tabs / status_label）颜色重算，改为一次 token 安装 + 订阅者集中处理。
- **验收单测**：`style_sheet::tests::token_change_listener_notifies_and_unsubscribes`。

---

## 二、`Tree` 组件（11–16、30）

### 11. 行模板不支持颜色插值
- **框架修复**：`Tree::resolve_template_color` 统一解析 `AttrValue::Color` / `String` / `Interpolation` / `Template` / `Expression`，支持 `{{field}}` / `$field` / `$row.field` / `var(--token)`；`render_hlayout_item`、`render_label_at`、`render_button_at`（含 hover 色）全部改走它。
- **业务回退**：删除预生成带文字 PNG 徽标与色板双源维护。
- **验收单测**：`tree::tests::row_template_color_interpolates_fields_and_bare_dollar_fields`。

### 12. 行模板自定义字段语法与常规绑定不一致
- **框架修复**：`Tree::resolve_template_with_data` 在既有 `$index` / `$key` / `$name` / `$row.field` / `{{field}}` 之外补齐裸 `$field`（仅当行数据确有该字段时替换，未命中原样保留，零回归）。
- **业务回退**：行模板可统一使用 `{{field}}` 或 `$field`。
- **验收单测**：同上。

### 13. 节点 `icon` 字段触发隐式自动绘图并挤占模板
- **框架修复**：Tree 新增 `auto-icon` 属性（默认 `true` 保历史语义），设 `false` 后 `node_icon_room` 恒 0、`node_icon_path` 自动绘图跳过，业务可自由使用 `icon` 字段名承载徽标文本等数据。
- **业务回退**：`TreeNode.badge` 改回 `icon` 并加 `auto-icon: false`。
- **验收单测**：`tree::tests::auto_icon_false_disables_implicit_icon_field_hijack`。

### 14. 行内按钮点击不携带屏幕坐标，右键菜单位置被硬编码
- **框架修复**：`Event::pointer_pos: Option<(f32, f32)>` 统一携带鼠标窗口逻辑坐标，由 `WidgetRegistry::handle_mouse_click` / `handle_mouse_dbclick` / `handle_context_menu` 三条派发链回填（含浮层作用域入口）。
- **业务回退**：删除 `168.0 + row * 30.0` 布局常量硬编码，回调直接读 `event.pointer_pos` 锚定菜单。
- **验收单测**：`mouse_session_rebuild_tests::mouse_events_carry_pointer_pos`。

### 15. `@contextmenu` 事件未携带目标节点 key
- **框架修复**：`Tree::node_data_at_point(x, y)` 按与绘制同源的命中判据反查落点节点；`WidgetRegistry::tree_node_at_point` 与 `WidgetFactory::enrich_event_context` 在事件派发入口以 `try_lock` 补 `Event::target_node_key` / `target_node_data`（回调可 `downcast_ref` 取行结构）。
- **业务回退**：删除 `peek_widget_by_id::<Tree>("collection_tree", |t| t.get_selected_key())` 兜底。
- **验收单测**：`advice_event_context_tests::pointer_event_carries_tree_node_key_and_data`。

### 16. 运行期无法数据驱动「展开全部 / 收起全部」
- **框架修复**：Tree 新增可绑定属性 `expand-level`（数字，0 = 全部收起，n = 展开至第 n 层）与 `expanded-keys`（逗号分隔 key 列表，自动展开祖先路径），两者均做同值短路避免冲掉用户手点展开；新增 `Tree::expand_by_key`。
- **业务回退**：删除 `with_tree_by_id(...).expand_all()` / `collapse_all()` 命令式调用。
- **验收单测**：`tree::tests::bindable_expand_level_and_expanded_keys`。

### 30. `Tree` 行模板子件尺寸不支持按行插值
- **框架修复**：`calc_hlayout_child_positions` 接收行上下文 `RowDataCtx`，`size_or_row` 对子件 `width` / `height` 与行 `space` 支持 `{{field}}` / `$field` 数值插值，绘制与 `get_clicked_child` 命中共用同一算式（画在哪就点在哪）。未声明插值时逐位回退 `layout_util::size_or`。
- **业务回退**：删除 `folder_badge.png` 画布偏移与固定 40px 徽标槽，文件夹行直接写 `width: "{{badge_width}}"` 收为 16px。
- **验收单测**：`tree::tests::row_template_size_interpolates_per_row_fields`。

---

## 三、`Select` 与 `Repeater`（17–20）

### 17. `Select { options: {{list}} }` 动态绑定不生效，产生死代码
- **框架修复**：确认 `#[view]` 宏为 `Vec<String>` / `Vec<T: SelectOption>` 自动生成 `get_select_options`，`WidgetFactory::sync_view_data_inner` 在视图数据回灌时同步至 Select/RadioGroup；对标量字段误绑 `options:` 增加定向诊断（不再静默留空下拉框）。诊断下沉到 `get_field_any` 分支且不短路数据链，避免误伤单根 Tree 的 `data: {{tree_data}}` 首次同步（真机 `ac/list_tree` 三棵 Tree 首次进页空白回归）。
- **业务回退**：恢复 `options: {{methods}}`，删除内联静态 `Option` 与 `MethodOption` / `seed_methods()` / `methods` 死代码。
- **验收单测**：`select_options_binding::select_options_binding_syncs_from_view_data`、`scalar_tree_root_sync_tests::scalar_tree_root_syncs_on_first_sync_view_data`。

### 18. `Repeater` 不支持条件 / 三元表达式，迫使 ViewModel 派生大量「纯 UI 字段」
- **框架修复**：`repeater::bake_attr_value` 的表达式局部烘值从仅识别 `index` 扩展到本行可解出的全部字段，且覆盖所有属性键（视图字段原样保留交视图级绑定兜底），支持 `{{checked ? "#409EFF" : "transparent"}}`、`{{done && show ? 1 : 0}}` 等行/视图混写条件与三元；`collect_template_fields` 同步把全部表达式的行字段计入变更签名；`expand_repeaters_in` 支持 `Empty { ... }` 空列表占位模板（非空不展开）。
- **业务回退**：删除 `KVItem.checked`、`SkinItem.border_width`、`ReqTabItem.tab_indicator`、`history_has_items`、`status_idle` 等派生字段。
- **验收单测**：`repeater::tests::bake_ternary_expression_with_row_field_partially`、`repeater::tests::bake_hidden_expression_partially_when_mixing_row_and_view_fields`。

### 19. `Repeater` 内 `Rectangle.background-color` 绑定不渲染
- **框架修复**：`create_widget_inner` 新增 `"Rectangle" | "VLayout"` 共用建件臂，复用 VLayout 的背景 / 边框 / 圆角 / `box-shadow` / token 绑定管线；`catalog.rs` 登记 `Rectangle` 属性白名单。
- **业务回退**：指示线改回 `Rectangle { background-color: {{tab_indicator}} }`，不再用无文本 `Label` 冒充。
- **验收单测**：`mouse_session_rebuild_tests::rectangle_widget_supports_background_color_binding`。

### 20. `Repeater` 行事件需全局 API 反查行数据
- **框架修复**：`WidgetFactory::repeater_item_snapshot` + `enrich_event_context` 在事件派发入口统一补 `Event::repeater_item_key` / `repeater_item_index` / `repeater_item_data`（与 `global_api::repeater_item_field` 同源快照，跨树重建存活）。
- **业务回退**：删除 10 处 `global_api::repeater_item_field(event.widget_id, ...)` 反查，回调直接读 `event.repeater_item_*`。
- **验收单测**：`advice_event_context_tests::repeater_event_carries_row_key_index_and_data`。

---

## 四、布局、组件与文案（21、22、25、26）

### 21. `HLayout` 固定宽度溢出只告警、不收缩
- **框架修复**：顺序流容器新增 `shrink-overflow: true`，对主轴显式定长子件按可用空间等比收缩并同步结果盒（`weight` / `match_parent` / `wrap_content` 语义不变）；溢出告警附带父容器 id 与溢出子件清单（站点 + 尺寸 + 起点，最多 5 条），并提示 `shrink-overflow` 选项。未声明时几何逐位不变。
- **业务回退**：移除手算的标签宽度收敛常量（172 → 156 → 36+110+22），或按需在容器显式声明 `shrink-overflow: true`。
- **验收单测**：`locate::tests::shrink_overflow_scales_fixed_children_to_fit`。

### 22. `.ui` 字面量 `{{变量}}` 被当作绑定表达式
- **框架修复**：`interp::render_template` 与 `fields_of_binding` 支持 `\{{` / `\{` / `\\` 转义，反引号模板中写 `` `请填写 \{{变量名}}` `` 即渲染字面 `{{变量名}}` 且不登记绑定、不出诊断；双引号串本就是字面量口径保持不变。
- **业务回退**：恢复提示文案中的 `{{变量}}` 示例（加反斜杠转义）。
- **验收单测**：`interp::tests::escaped_double_braces_render_literally_and_register_no_fields`。

### 25. `Dialog` 默认按钮栏样式不可定制，被迫关闭内置按钮
- **框架修复**：Dialog 已具备 `confirm-text` / `cancel-text` / `show-cancel` / `button-width` / `button-font-size` / `confirm-color` / `cancel-color`；本版将后四项纳入 `STYLE_PROPS` / `ALL_STYLE_PROPS`，`Style` 类可直接定制内置按钮栏尺寸与配色并随 token 重放。
- **业务回退**：去掉 `show-buttons: false` 与手工拼装的「取消 / 确定」「知道了」HLayout + Button，改用 `Style` 类 + 文案属性。

### 26. `ContextMenuItem` 图标只能用 Unicode 字符
- **框架修复**：`ContextMenuItem.icon` 支持 `.svg` / `.png` / `.jpg` / `.jpeg` / `.webp` 资源路径，经 `asset_image::load_rgba` 光栅化后按 16×16 内居中绘制；非资源路径仍按字形文本绘制，零回归。
- **业务回退**：`icon: "▣" "＋" "✎" "✕"` 改为 SVG 资源路径，消除跨平台字形差异。

### 23. 顶部请求标签栏放弃 `Tab` 组件，手工拼装
- **框架修复**：`TabItemLayout` / `TabLabelTemplate` 升级为逐页复合 header 模板：
  - `TabPage` 新增 `header_vars`（DSL `TabPage { data-method: "GET" }`，或命令式 `tab.set_tab_item_vars(i, vars)`）；`TabDynamicPage.vars` 同步驱动 header 与内容模板；
  - `TabControl::instantiate_item_template` 在渲染前按页实例化整棵模板子树，支持 `{{title}}` / `{{field}}` / `$field` / `$row.field` / `${field}` 与整值 `{{field}}` 插值；标签宽度按逐页变量重新估算；
  - header 模板 `Label` 支持 `background-color` 与 `var(--token)` / `color-mix`（统一走 `parse_color`），配合 `TabItemLayout` 内的 `HLayout` + 徽标 + 标题 + `tab-style: "line"` 选中指示线即可组合「方法徽标 + 标题 + 关闭 × + 顶部 2px 指示线」；
  - `TabItemLayout` / `TabLabelTemplate` / `TabLeading` / `TabTrailing` 一并登记为布局与工厂模板跳过标签，杜绝对模板子树建幽灵 widget。
- **业务回退**：用 `Tab { closable: true; tab-style: "line"; TabItemLayout { ... } }` 替换 `Repeater` + `VLayout` + `Label` + `Image` + 多 `Button` 手拼标签栏；逐页方法徽标改用 `data-method` / `set_tab_item_vars`，不再自行维护选中态与指示线。
- **验收单测**：`tab::item_header_template_tests::item_template_instantiates_per_page_vars_and_title`、`header_vars_support_dollar_and_row_dot_forms`、`data_dynamic_pages_carry_vars_to_header`。

### 24. 响应子标签栏右侧无法挂载附加操作
- **框架修复**：`Tab` 新增 `TabLeading` / `TabTrailing` 插槽（命令式 `set_leading_slot` / `set_trailing_slot`）：
  - `strip_rect()` / `strip_main_extent()` 自动扣除左右插槽长度，页签滚动、溢出箭头、+ 按钮与命中全部落在页区；`strip_full_rect()` 供条带底色、分界线与插槽绘制覆盖完整宽度；
  - `render_slots` 在滚动裁剪区之外绘制插槽子节点，`slot_click_handler_at` 按同一几何命中 `@click` 并派发 Click 事件；
  - 未声明插槽时几何与绘制逐位不变。
- **业务回退**：把「原始 / 美化」与复制按钮移回 `Tab { TabTrailing { Button { ... } } }`，删除响应头 HLayout 右侧的临时外挂。
- **验收单测**：`tab::slot_tests::trailing_slot_reserves_strip_space_and_hits_child_handlers`、`leading_slot_offsets_page_strip_and_hits_handler`。

---

## 五、宏与状态（27、28）

### 27. `#[view("...")]` 宏强制 `#[state]` 字段类型实现 `Default`
- **框架修复**：`field_default_lit` / `meta_default_lit` 兼容 `#[default = "字面量"]` 与 `#[state(default = "Skin::Blue")]`；`field_default_inits` 对路径 / 构造表达式直接落为 Rust 字段初值，不再要求字段类型实现 `Default` 或 `FromStr`。
- **业务回退**：移除业务枚举 `Skin` 的 `Default` 派生。
- **验收单测**：`view_default_and_init_tests::field_default_lit_reads_state_default_alias`。

### 28. `#[state] bool` 在 `on_init()` 中设为 `true` 后仍表现为默认 `false`
- **框架核实**：`#[view]` 生成的 `new()` 严格按「`Self::default()` 完成全部字段初值 → 立即调用一次 `v.on_init()`」顺序执行，`on_init()` 赋值不会被后续默认值覆盖。
- **业务回退**：把 `response_raw_mode` 反转语义改回直观的 `response_pretty`（在 `on_init()` 中赋 `true`）。
- **既有门禁**：`view_default_and_init_tests::default_and_on_init_independent_signals`、`huiyu-gui-example/src/view/m106_stack_layout_pages.rs::on_init_seeds_hint_at_new`。

### 29. 平台能力需业务层直接调用 `global_api` 过程式接口
- **框架修复**：新增 `huiyu-gui-core/src/common/named_overlay.rs`（`DialogName` / `MenuName` 零开销强类型句柄 + `show_dialog` / `hide_dialog` / `toggle_dialog` / `popup_menu` 转发门面）与 `const fn overlay_name_declared` / `assert_overlay_name_in_ui`（编译期扫描 `.ui` 源串的 `name:` / `ui-name:` 声明）；`huiyu-gui-macros` 新增 `#[overlay_names(ui = "...")]` 属性宏，在枚举变体上以 `#[dialog("...")]` / `#[menu("...")]` 声明浮层，生成 `dialog_name()` / `menu_name()` / `show()` / `hide()` / `toggle()` / `popup(x, y)` / `ALL`，并在编译期 `include_str!` 校验名称存在且无重复——名称与 `.ui` 失配从运行期静默失效变为 `cargo check` 硬错误。
- **业务回退**：把 `"name_dialog"` / `"help_dialog"` / `"tree_menu"` 等魔法字符串收进一个 `#[overlay_names(ui = "assets/ui/main.ui")]` 枚举，所有弹窗/菜单调用改为 `AppOverlay::NameDialog.show()` / `AppOverlay::TreeMenu.popup(x, y)`。
- **验收单测**：`common::named_overlay::tests::typed_handles_and_const_name_check`、`huiyu-gui-example/src/lib.rs::named_overlay_tests::overlay_names_generate_typed_handles_and_compile_time_check`（真实 `.ui` 编译期校验）。

---

---

## 六、启动生命周期、钩子与 Tab 声明式页集合（31–33）

### 31. 启动期 `on_create()` 落在「孤儿视图」的控件注册表上，命令式控件 API 对最终窗口无效
- **框架修复**：
  - 四端 `load_ui` 统一调用 `WidgetFactory::register_startup_orphan_view(view)`；core 侧新增该入口，建出共享 `ViewRef` 与孤儿组件树，但**不在孤儿树上调用 `on_create()`**，把 `(孤儿 id, ViewRef)` 记入 `PENDING_STARTUP_ON_CREATE`；
  - `register_view_with_components_and_view_ref` 以同一个 `ViewRef` 登记最终窗口视图后，从此表认领并**恰好执行一次 `on_create()`**，此时 `with_*_by_id` 全部命中真正渲染的窗口注册表，且避免孤儿/窗口双次执行 DB 初始化等副作用；`remove_orphan_view` 不清待投递表，保证四端「先删孤儿、再建窗口」时序成立。
- **业务回退**：`open_tabs` 声明式绑定落地后，`sync_req_tab_widget()` 内所有 `global_api::with_tab_by_id` / `TabDynamicPage` 命令式拼装删除；不再需要 `on_render` / 定时器 / 延迟重推绕过。
- **验收单测**：`ui::widget_factory::advice31_startup_orphan_lifecycle_tests::on_create_deferred_to_final_window_view_hits_surviving_registry`。

### 32. `#[view]` 运行期注册调用 `default()` 而非 `new()`，`on_init()` 钩子从不执行
- **框架修复**：`huiyu-gui-macros/src/lib.rs` 的 `#[view_impl]` 视图工厂改为按 `impl_has_on_init(&struct_name)` 分流：声明了同步 `fn on_init(&mut self)` 的视图调用 `#struct_name::new()`，否则维持 `#struct_name::default()` 零回归；启动路径 `global_api::create_view` 因此真正执行 `on_init()`。同步修订 §28 验收口径：`on_init()` 是启动期有效钩子，`#[default = "..."]` 与 `on_init()` 可按需分工。
- **业务回退**：可按需把 `#[default = "..."]` 播种的首屏派生初值迁回 `on_init()`；`Select.options` 已不受此条阻塞。
- **验收单测**：`huiyu-gui-example/src/view/m106_stack_layout_pages.rs::tests::on_init_runs_through_global_api_create_view`（直接经 `global_api::create_view` 断言 `on_init` 播种生效）。

### 33. `Tab` 缺少逐页 `header_vars` / 声明式 `pages` 通道，原型「子标签计数 pill」与「标签 dirty 圆点」无法高保真还原
- **框架修复**（与 §31 方案 A 合并交付）：
  - `Tab { pages: {{field}} }` 声明式页集合：`register_bindings` 将 `pages` 登记进 `options_bindings`，`WidgetFactory::sync_view_data_inner` 经 `WidgetRegistry::is_widget_tab` 优先分流到 `set_tab_pages_data`，与 Tree/Select/Repeater 一样完全由视图模型驱动；重建保留当前选中页与分屏态，页集合未变时不标脏。
  - `View::get_tab_pages` 默认实现复用 `get_field_as_any_vec`：`Vec<TabDynamicPage>` 直接采用；`Vec<T: FieldGettable>` 逐项派生 `title`（`title` / `name` / `display_value`）、`type_key`（`type` / `template`）与全部标量字段 `vars`。`#[derive(FieldAccessor)]` 生成 `FieldGettable::get_field_names`，`ListItemData` 同步转发。
  - `TabControl::page_header_vars(index)` 统一读取逐页变量（静态 `data-*` / 命令式 `set_tab_item_vars` / 声明式 `pages` 三通道同口径）；`TabItemLayout` 模板子件支持按逐页变量求值 `hidden: {{dirty == 0}}` / `visible: {{count > 0}}` 条件表达式（`interp` 唯一求值器），隐藏节点既不渲染也不占页宽；`text` / `color` 等属性除整值插值外补齐复合表达式求值。
- **业务回退**：`req_tab_strip` 声明 `pages: {{open_tabs}}`，`ReqTabItem` 增 `dirty` 字段，用 `TabItemLayout` 内 `hidden: {{dirty == 0}}` 渲染 `.dirty-dot`；`req_tab` 的 Params / Headers / History 计数由 `TabPage { data-params-count: ... }` / `header_vars` 驱动 `pill` 子件并以 `hidden: {{count == 0}}` 显隐；删除 `sync_req_tab_widget()` 中的命令式 `with_tab_by_id` / `TabDynamicPage` 拼装。
- **验收单测**：`ui::widget_factory::advice33_tab_declarative_pages_tests::declarative_pages_drive_tab_pages_and_header_vars`、`tab::item_header_template_tests::item_template_hidden_and_visible_expressions_follow_page_vars`。

---

## 归档完成

33 条已全部解除，框架侧修复与业务回退指引一一对应。真机验收 0.1.12 时又发现 6 处与 §31–§33 同根的框架缺口（编号 34–39），0.1.13 高保真复刻再发现 15 处（编号 40–47、49–54），均已重新登记于 [`advice.md`](advice.md) 并在框架侧补齐。

---

## 七、0.1.13 真机高保真复刻（34–47、49–55）

> 本批 21 条的详细修复说明、业务回退与验收命令见 `huiyu-gui/docs/release/发布总结-0.1.13.md`。以下逐条归档框架修复要点，编号与修复注释一一对应（#48 为预留空号）。

### 34–38. Tab 声明式页集合与复合 header
- **34**：`collect_layout_bindings_from_tree` / `register_dialog_inner_bindings` 对 `TabItemLayout` / `TabLabelTemplate` / `TabLeading` / `TabTrailing` 模板子树停钻，避免模板 `{{}}` 被视图级求值；`item_node_hidden` 稀疏 `header_vars` 缺省 `"0"`。
- **35**：`create_widget("Tab")` 用 `wrap_content(child)` 剥离 `TabItemLayout` / `TabLabelTemplate` 逻辑包裹，`render_tab_item` 的 Label 改走 `resolve_item_text_with_vars`。
- **36**：新增 `WidgetRegistry::find_tab_ptr_by_id` 穿透 Splitter，`is_widget_tab` / `set_tab_pages_data` 同口径，页集合变化时请求全量重绘。
- **37**：`set_pages_from_data` 在 `item_template` 存在时按逐页 `header_vars` 调用 `estimate_item_width_with_vars` 重算页宽。
- **38**：`TabPage { data-*={{field}} }` 以 `page:{idx}:{var}` 伪属性登记进 Tab 自身 `attr_bindings`；`set_widget_attr` 经 `find_tab_ptr_by_id` 分发到 `TabControl::set_page_header_var`；建件期跳过 `Interpolation` / `Expression` 字面化。
- **验收**：`advice33_tab_declarative_pages_tests`、`tab::item_header_template_tests`；真机标签栏、计数 pill、dirty 圆点声明式驱动。

### 39–43. Tab 纹理、输入下钻与空态
- **39**（自 0.1.12 顺延）：`resolve_item_text_with_vars` 仅在未声明 `text` 时回退页标题；Label 分支按自身 `height` / `v-align` / `h-align` / `border-radius` 计算背景盒，不拉成竖条。
- **40**：`TabNoopRender` + `page_scrollviews()` 下钻 `ScrollView → Repeater → Input` 的点击/字符/按键/焦点；`input.rs` 补 `set_cursor_from_click_cached` / `start_drag_selection_cached` 并冒泡 `@input`。
- **41**：`expand_repeaters_in` 空列表分支把 `Empty` 归一化为透明 `VLayout`。
- **42**：新增 `tab-indicator-position: "top" | "bottom"`（`tab.rs::tab_indicator_top`），顶缘绘制 2px 主色线。
- **43**：新增 `tab-item-divider: true`（`tab.rs::tab_item_divider`），页签右缘绘制 1px 竖线。
- **验收**：`tab::item_header_template_tests::item_template_decorative_label_keeps_own_box_and_empty_text`、`page_scrollview_input_downlink_supports_click_char_and_key`；真机 Params/Headers 逐字可编辑。

### 44–47. Splitter 内 Select 与 Tree 行模板
- **44**：`splitter.rs::hit_content_child` 补 `Select` 分支，冒泡 `InnerSelectOverlayReq` / `@change`，`take_pending_overlay` 交 `widget_trait.rs` 登记 `overlay_inner_sources`。
- **45**：`widget_trait.rs` Tree 建件臂补齐 `auto-icon` 解析，消除双图标重叠。
- **46**：`tree.rs::visible_hlayout_children` 按 `RowDataCtx` 逐行解析 `hidden: "{{field}}"`，绘制与命中共用 `calc_hlayout_child_positions`。
- **47**：`tree.rs::render_label_at` 解析 `font-weight`（含行插值），`550 → SemiBold` / `700 → Bold` / `450 → Medium`。
- **验收**：`splitter_panel_select_expands_and_bubbles_overlay`、`tree_auto_icon_false_honored_at_creation`、`row_template_hlayout_hidden_interpolates_per_row`；`tree::tests` 全绿。

### 49–54. Overlay 冒泡、视口、绑定与换肤重放
- **49**：`splitter.rs`（`TabStripAction::Ignored`、嵌套 Splitter）与 `scrollview.rs`（Tab 转发）回收 `tab.take_pending_overlay()`。
- **50**：`splitter.rs` / `scrollview.rs` 同步 `tab.viewport_width / viewport_height`；`tab.rs` / `splitter.rs` Select 视口回退改为 `self.x + self.width` / `self.y + self.height`。
- **51**：`splitter.rs::find_widget_by_id` 下钻 `TabControl` / `ScrollView`（`cw.as_ref()` 避免双重解引用），打通 Overlay 命中反查。
- **52**：`TabControl.bound_current` 记录 `current: {{field}}` 目标，页集合重注后优先重放。
- **53**：`reapply_styles_to_live_views` 移除 `view.components = styled;`，始终保留原始 `var(--token)` 重放源。
- **54**：`expand_repeaters_in` 注入合成节点前调用 `style_sheet::capture_inline(&injected)`，`style.rs` 抽出 `inline_styles_of(comp)`，换肤重放守住行数据烘出的 inline 色。
- **验收**：`splitter_bubbles_tab_page_select_overlay`、`bound_current_survives_pages_reinjection`、`advice53_skin_replay_tests::consecutive_skin_changes_replay_from_original_token_refs`、`tree::style::tests::synthetic_repeater_node_keeps_baked_inline_over_class_rule`。

### 55. `Style` 属性选择器 `[key=value]` 不随 `{{field}}` 运行期绑定重算
- **现象**：响应状态徽标 `405 Method Not Allowed` 与历史卡片 `POST` / 状态码始终为默认灰，未套用 `.skin-status-pill[data-status=err]`、`.skin-hist-method[data-method=POST]`、`.skin-hist-status[data-status=err]` 的主题色。
- **根因**：`huiyu-gui-ui/src/tree/style.rs::apply_styles_rec` 在解析期按 `INLINE_STYLES` 快照 + `StyleRule` 烘进属性选择器结果；`data-status: {{data_status}}` / `data-method: {{method}}` 在解析期是 `AttrValue::Interpolation`，无法匹配 `[data-status=err]`。运行期 `WidgetFactory::sync_view_data` 只把求值字面值写进 `view.components` 与活件 `set_widget_attr`，**不重跑 `apply_to_tree`**，故选择器规则永不被重新求值。
- **框架修复**：
  - `huiyu-gui-ui/src/tree/style.rs`：新增 `StyleRule::has_attr_selector` / `attr_selector_keys` / `has_class_selector`，`component_path` / `component_at_path(_mut)` 与 `apply_styles_at_path_with_tokens`——按路径局部重放规则并构造从根到父的真实祖先链，使后代属性选择器（如 `[data-theme=dark] .card`）仍命中；inline 基线与 `live_bindings` 保护沿用 #54 口径。
  - `huiyu-gui-core/src/ui/style_sheet.rs`：新增进程级 `ATTR_SELECTOR_KEYS`（解析 `Style` 时登记 `[key=value]` 键与 `.class`）、`has_attribute_selectors` / `selector_attr_keys` / `reapply_styles_at_path`（全局规则走带祖先链的局部重放，私有规则按 `apply_to_tree` 同口径的路径作用域叠加）。
  - `huiyu-gui-core/src/ui/widget_factory.rs`：`apply_attr_bindings` 与 `apply_attr_bindings_min` 两条重放出口收集选择器相关属性的求值结果，在释放视图/widget 锁后调用 `refresh_selector_styles`——登记运行期覆盖层、局部重算样式并把差异下发活件 + 请求全量重绘；无属性选择器规则时零分配早退。锁序固定 `VIEW_REGISTRY` → `widget_registry`。
  - **#56 修订**：覆盖值不再写 `view.components`（首版冲掉 `{{}}` 绑定源，被 #56 修正），改存 `ViewInfo::runtime_selector_attrs` 覆盖层；详见 §56。
- **业务回退**：无需回退；业务侧 `status_fg` / `status_bg`、`method_color` / `method_bg` / `status_color` 声明式颜色字段保持兼容，可按需迁回纯 `[key=value]` 选择器。
- **验收单测**：`tree::style::tests::apply_styles_at_path_recomputes_attribute_selectors_with_ancestors`（祖先链、inline 基线、运行期绑定保护、兄弟隔离）、`ui::widget_factory::advice55_attr_selector_tests::runtime_data_attr_binding_recomputes_style_attribute_selector`（全量与最小重放两条出口、覆盖层与绑定源共存）；`cargo check --workspace --all-targets` 0 warning / 0 error，`cargo test --workspace --lib` 全绿（`huiyu-gui-core` 1720、`huiyu-gui-ui` 248）。

### 56. `Style` 属性选择器在回调收尾最小重放路径漏推绑定；活件样式属性插值未入绑定表
- **现象**：按 #55 回退纯 `[key=value]` 后，点击「发送」的 `apply_attr_bindings_min` 唯独漏推 `attr=data-status`，状态徽标停在默认灰；`color: "{{status_fg}}"` / `background-color: "{{status_bg}}"` 在两条重放路径均无下发。
- **根因（回归单测证实，非 `attr_index_ready` 陈旧）**：#55 首版 `refresh_selector_styles` 把求值字面值写进 `view.components`，将 `data-status: {{data_status}}` 冲成静态串；随后 `apply_layout_bindings` 整树重建 `attr_bindings.clear()` 后从失绑定的组件树重登，该绑定永久消失。另有双引号 `color: "{{field}}"` 被 tokenizer 产成 `AttrValue::String` 而未登记；初始 `hidden` 组件被主递归整支跳过、其 `{{}}` 绑定也未登记。
- **框架修复**：
  - `huiyu-gui-ui/src/tree/style.rs`：新增 `RuntimeAttrOverrides` 与 `matches_with` / `Ancestor::of_with` / `matches_chain_with` / `apply_styles_*_with_overrides`，选择器匹配（含后代链）优先读覆盖层，组件树始终保留原始 DSL 与 `{{}}` 重放源。
  - `huiyu-gui-core/src/ui/style_sheet.rs`：`apply_to_tree_with_overrides` / `reapply_styles_at_path_with_overrides` 及私有作用域规则同步消费覆盖层。
  - `huiyu-gui-core/src/ui/widget_factory.rs`：`ViewInfo::runtime_selector_attrs` + `runtime_style_applied`；`refresh_selector_styles` 在克隆树上局部重算并以「上次推给活件样式」为基线 diff（修复 `err → ok` 回落零 diff）；`reapply_styles_to_live_views` 同步消费覆盖层并刷新账本；四类建件登记器共用 `quoted_interpolation_expr` 支持双引号样式插值并展开 `var(--token)`；`is_hidden_component` 分支改走 `register_hidden_subtree_bindings`（与主递归共用 `register_attr_bindings_for_component`），隐藏件绑定照常登记。
- **业务回退**：三枚静态 `data-status` Label + `hidden` 表达式回退可保留（显示后 `text: {{status_label}}` 已可送达）；历史卡片派生色字段可按需迁回纯 `[data-method]` / `[data-status]` 选择器。
- **验收单测**：`tree::style::tests::runtime_attr_overrides_match_selectors_without_mutating_bindings`、`ui::widget_factory::advice55_attr_selector_tests::{min_replay_keeps_selector_binding_across_layout_rebuild, quoted_style_attr_interpolation_replays_and_expands_tokens, initially_hidden_component_keeps_attr_bindings_for_reveal}`；`cargo check --workspace --all-targets` 0 warning / 0 error，`cargo test --workspace --lib` 全绿（`huiyu-gui-core` 1720、`huiyu-gui-ui` 248）。

### 57. 运行期选择器样式未覆盖「Repeater 合成节点」与「首次由 hidden 翻可见的新建件」
- **现象**：按 #56 归档回退单个动态 `data-status` Label 与纯 `[data-method]` / `[data-status]` 选择器后，全新启动不换肤直接点击「发送」得到 `200 OK`：状态徽标白底黑字、历史卡片 `GET` / `200` 停在默认灰；换一次肤立即恢复，跨连续换肤保持。
- **根因（两条复现单测钉死）**：① 回调收尾阶段 ① 属性最小重放先于阶段 ② 布局重建，新建件样式取自 `view.components` 的 DSL 烘值，① 下发的运行期选择器样式落在尚不存在的控件上；② Repeater 合成节点由 `expand_repeaters_in` 在行数据烘值后注入、不在 `attr_bindings` 里，`refresh_selector_styles` 按 `component_path` 遍历不到；同时 #54 的 `capture_inline(&injected)` 把解析期 Style 烘进模板母版的默认色误登记成 inline 基线，永久压住属性选择器。
- **框架修复**：
  - `huiyu-gui-core/src/ui/widget_factory.rs`：新增 `sync_runtime_selector_styles`，在 `build_widgets_for_view_sync` 与 `build_widgets_incremental_for_view_sync` 出 VIEW 写锁后统一收尾——克隆树按 `runtime_selector_attrs` 重跑 `apply_to_tree_with_overrides`，以 `runtime_style_applied` 为基线 diff 下发并刷新模板子件/继承底色；视图级早退避免全局 `ATTR_SELECTOR_KEYS` 被无关视图污染，`view.components` 仍是原始重放源。
  - `huiyu-gui-ui/src/tree/style.rs`：新增 `capture_synthetic_inline_styles`，合成节点 inline 基线 = 模板母版解析期原始 inline + 骨架 `{{}}` 样式绑定烘值（含双引号字符串插值），不固化解析期 Style 烘入的默认色。
  - `huiyu-gui-core/src/ui/style_sheet.rs`：`capture_synthetic_inline_into` / `commit_synthetic_inline` 读写锁分离，按轮覆盖合成节点 inline 基线（骨架按 index 复用时 id 不变、烘值可变）。
- **业务回退（已解除）**：可删除 `HistoryCard.method_color` / `method_bg` / `status_color` 派生色字段，合并为单个动态 `data-status: {{data_status}}` Label 与纯 `[data-method]` / `[data-status]` 选择器。
- **验收单测**：`ui::widget_factory::advice55_attr_selector_tests::{hidden_reveal_without_skin_replay_hits_runtime_selector_style, repeater_synthetic_node_without_skin_replay_hits_runtime_selector_style}`、`tree::style::tests::synthetic_inline_baseline_excludes_baked_class_defaults`；`cargo check --workspace --all-targets` 0 warning / 0 error，`cargo test --workspace --lib` 全绿（`huiyu-gui-core` 1722、`huiyu-gui-ui` 249）。

### 59. Repeater 合成 / Tab 页内 `Input` 光标常亮不闪烁、失焦残影清不掉
- **现象**：「环境变量」页点击「变量值」输入框后蓝色光标常亮不闪烁；点击 URL 输入框 / 空白区 / 切换标签后光标残影仍不消失；进程内 `focused_widget_id()` / `has_focused_input()` 为 `None / false`。
- **根因**：Tab → ScrollView → Repeater 合成 `Input` 不在主 `WidgetRegistry.widgets`，`LoadingTick → tick_cursor_blink` 与 `clear_base_layer_focus_and_hover → clear_input_focus()` 原先未下钻到页内 ScrollView，故 `cursor_visible` 不翻转、失焦不隐藏，且宿主 Tab 未标脏擦除旧光标像素。
- **框架修复**：
  - `tab.rs`：`tick_cursor(&self)` 与 `clear_focused_editors_except(&self, except)` 下钻 `page_scrollviews()`；`clear_input_focus(&mut self)` 下钻 `ScrollView::clear_input_focus()` 并回收 `take_pending_events()`，有跃变即返回 `true` 令宿主 Tab 标脏整控件重绘擦净残影。
  - `widget_trait.rs::clear_base_layer_focus_and_hover` 据返回值把 Tab 标脏；`tick_cursor_blink` 据返回值把 Tab 标脏。
- **业务回退**：无需回退；不隐藏原生光标、不自绘光标。
- **验收单测**：`tab::advice_59_60_61_tests::page_scrollview_input_blinks_and_loses_focus_via_tab`、`cargo check --workspace --all-targets` 0 warning / 0 error、`cargo test --workspace --lib` 全绿。

### 60. 运行期换肤（默认蓝 → 暗夜黑）在标签交互后残留蓝色/白色底色块
- **现象**：激活子标签或发生 Tab 事件后切暗夜黑，树区域、TabPage 内容区留白、`.skin-kv-head` 表头行与响应区外缘残留 `#f7f9fd` / `#fbfcfe` / `#f3f7fd`，深色文字叠白底；持续存在不自行恢复。
- **根因**：建件期 `compute_inherited_bg_map` 把祖先纯色烘成 `BgSource::Explicit` 存入 `TabControl` / `ScrollView` 的 `inner_bg_map` 与自持子件的 `inherited_bg`；`reapply_styles_to_live_views → refresh_inherited_bg` 只扫主注册表，触不到宿主自持的 `cached_widgets` / `content_widgets` / `split_pages`。
- **框架修复**：
  - `widget_trait.rs`：抽出 `apply_inherited_bg_for_id`（按 `(tag, template_id)`）与新增 `apply_inherited_bg_for_widget`（按具体类型）；`refresh_inherited_bg` 在主树遍历后下钻 `TabControl` / `ScrollView` 的 `refresh_inner_inherited_bg(&bg_map)`。
  - `tab.rs` / `scrollview.rs`：新增 `refresh_inner_inherited_bg`，同步刷新 `inner_bg_map` 与全部自持子件；Tab 覆盖主栏 + 分屏副栏、`cached_widgets` + `content_widgets` 两条构建路径。
- **业务回退**：无需回退；不硬编码底色、不强制重建视图。
- **验收单测**：`tab::advice_59_60_61_tests::skin_replay_refreshes_inner_inherited_bg_of_hosted_children`（三条宿主路径均从 `#f7f9fd` 同步为 `#111827`）。

### 61. Tab 条带缺少左内边距属性，首个页签无法与上方表单控件左对齐
- **现象**：`req_tab` 的 Params 与选中下划线起点紧贴左侧分隔线，而上方请求栏 `.skin-request-bar` 声明 `padding-left: 16px`，两者错位约 15px。
- **框架修复**：
  - `tab.rs`：`TabControl` 新增 `strip_padding_left`；`strip_content_main_start()` 计入该值、`strip_viewport_main_raw()` 同步扣除，使页签排布、指示条、裁剪视口、溢出判定与点击命中共享同一几何源；`set_attr("padding-left" | "tab-strip-padding-left", ..)` 支持运行期修改并刷新页宽，`widget_trait.rs` Tab 建件臂解析静态字面量（含 `"16px"`）。
  - `catalog.rs`：`Tab` 属性白名单登记 `"padding-left"` 与 `"tab-strip-padding-left"`。
- **业务回退**：在 `req_tab` 声明 `padding-left: 16px` 即与 POST 下拉框左缘对齐，无需占位元素。
- **验收单测**：`tab::advice_59_60_61_tests::strip_padding_left_shifts_start_viewport_and_hit`。

### 62. #59 修复进行中导致 `huiyu-gui-core` 编译失败（编译阻塞，已随 #59 解除）
- **现象**：业务侧 `cargo check --offline --all-targets` 报 `E0596: cannot borrow self.pending_events as mutable, as it is behind a & reference`（`tab.rs::clear_input_focus(&self)` 内写 `self.pending_events`）。
- **框架修复**：`clear_input_focus` 签名改为 `&mut self`，核对所有调用点均已持有可变借用。
- **业务回退**：无需回退；`huiyu-api-tool` 路径依赖框架工作区，`cargo check --offline --all-targets` 复验通过，本条随之撤销。

### 63. ⛔ BLOCKED：打开并关闭浮层（Dialog / Menu）后运行期换肤大面积残留默认蓝浅色块（0.1.14）
- **现象**：默认蓝下打开 `help_dialog` 并关闭，再切「暗夜黑」后左侧集合树整体残留 `#f7f9fd` 白底 + 浅灰字；Params `TabPage` 外缘、`.skin-kv-head` 表头、Repeater 行内 `Input` 与删除按钮残留 `#ffffff` / `#f3f7fd`；响应头「响应」标题文字残留默认蓝深色；深/浅色块交错且持续不恢复。对照排除：暗夜黑直接启动、默认蓝直接切暗夜黑（无浮层）、无浮层多次往返、Body hidden 子树切换后换肤均正常。
- **根因（三层叠加，均已框架侧闭环）**：
  1. `reapply_styles_to_live_views` 计算并下发深色 `changes` 无误，但 `Tree` / `TabControl` / `ScrollView` / `List` / `Table` / `Dialog` / `Drawer` / `FloatLayout` / `Popup` / `GridView` 等 16 类控件在建树期读 `get_attr_color_style(component, "background-color")` 写入 `background_color`，运行期既未派生 `BindableWidget`、手写 `set_attr` 也无 `background-color` 臂 ⇒ `set_widget_attr` 静默丢弃，浮层往返后只走样式重放不整树重建时永久停在旧皮肤色；
  2. `refresh_inherited_bg`（#60）只刷新顶层 `TabControl` / `ScrollView` 的直接自持子件，未沿 `child_widget_entries` 递归下钻「Tab → ScrollView → VLayout → HLayout → Label」多层宿主 ⇒ 内层 `Label` 的 `BgSource::Explicit` 停在旧皮肤，换肤后表头 24px 文字带残留旧浅色；
  3. Dialog 关闭时 `Event::new(Click, id).with_value("confirm")` 与 `@confirm` 路由并存，`callback_route` 把结果枚举 `"confirm"` 误当 handler 名，产生「回调无人处理：handler confirm」伪告警。
- **框架修复**：
  - `widget_trait.rs`：新增 `apply_runtime_background_color` + `set_widget_attr_with_common`，按 `as_any_mut` 统一补齐 `background-color` 运行期写通道；主注册表 `set_widget_attr` 与 7 个宿主内部穿透口（`scrollview` / `splitter` / `tab` / `dialog` / `drawer` / `float_layout` / `badge`）统一收口；`refresh_inherited_bg` 改为沿 `child_widget_entries` 逐层递归（深度 ≤ 8），并保留 Tab/ScrollView 的 `inner_bg_map` 刷新。
  - `widget_factory.rs::callback_route`：浮层结果枚举 `"close" | "confirm" | "cancel"` 在 `(widget_id, Click)` 无路由时不再当 handler 名，消除伪告警。
- **业务回退**：无需回退；不硬编码底色、不强制重建视图、不逐控件补色。
- **验收单测**：`widget_trait::advice_63_tests::runtime_background_color_reaches_widgets_without_build_only_arm`、`widget_trait::advice_63_tests::nested_host_inherited_bg_refreshes_on_skin_replay`；三步实机复现浅色残留 0，暗夜黑 → 蓝 / 绿 / 紫往返无残留。

### 64. 圆角矩形描边居中于边界导致贴视口一侧边框变细（0.1.15）
- **现象**：Params 页贴近 `ScrollView` 视口左缘的圆角控件左侧边框被裁掉半线宽：「+ 添加参数」按钮（`border-width: 2px`、`border-radius: 6px`）左 1px、右/上/下 2px（200% DPI 下 2px vs 4px 物理像素）；参数表容器 `skin-kv-table`（`border-width: 1px`、`border-radius: 8px`）左边框 1px、上/下边框 2px 物理像素，同一容器边框粗细不一致。
- **根因**：圆角矩形走 `Rectangle::new_with_radius` + 居中 stroke，描边外半圈落在控件矩形外；方角按钮走 `draw_square_border` 把边框完整画在矩形内，两者口径不一。按钮左缘与 `ScrollView` 内容视口左缘重合时外半圈被裁掉，脏子件增量重绘又以子件紧包围盒裁剪，进一步截掉外描边。
- **框架修复**：
  - `tiny_skia_render.rs::draw_rectangle` / `inset_rect_for_stroke`：带描边矩形路径内缩 `stroke_width / 2`（圆角半径同步内缩，保留 f32 半像素精度），使居中描边外缘与原矩形边界对齐，四边完整对称。
  - `scrollview.rs::dirty_child_clip_rect`：脏子件增量重绘裁剪框四周预留 4px 描边余量后再夹到视口。
- **业务回退**：无需回退；不调按钮 `border-width`、不改业务裁剪。
- **验收单测**：`tiny_skia_render::tests::stroked_round_rect_insets_path_by_half_stroke_width`、`scrollview::scrollbar_theme_tests::dirty_child_clip_rect_keeps_stroke_room_and_clamps_to_viewport`。

---

## 全部归档完成

`advice.md` 累计 62 条已修复条目（1–33 归 0.1.12；34–47、49–57 归 0.1.13；59–62、63 归 0.1.14；64 归 0.1.15；#48 预留空号、#58 截图误报撤销）已全部在框架侧修复并归档，`advice.md` 已清空。
