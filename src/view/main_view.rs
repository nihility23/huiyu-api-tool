//! 主视图模型：集合树、请求编辑、发送、历史、换肤。
//!
//! 所有颜色由 `var(--token)` + 语义 Style 选择器驱动；事件上下文直接读
//! `Event::pointer_pos` / `target_node_key` / `repeater_item_*`，不在业务层反查控件或硬编码坐标。

use std::collections::{HashMap, HashSet};

use huiyu_gui::common::{Value, value};
use huiyu_gui::core::common::global_api;
use huiyu_gui::core::component::widget::common::MessageType;
use huiyu_gui::core::component::widget::notification::NotificationPosition;
use huiyu_gui::core::event::Event;
use huiyu_gui::core::platform::{self, clipboard_put};
use huiyu_gui::huiyu_gui_macros::{overlay_names, view, view_impl};

use crate::db::entities::{ApiHistoryEntity, ApiNodeEntity, ApiRequestEntity};
use crate::db::repository;
use crate::http_client;
use crate::model::{FormField, HistoryCard, HistoryRow, KVItem, ReqTabItem, RequestSpec, ResponseData, SkinItem, TreeNode};
use crate::skin_store::{self, Skin};
use crate::transfer::{self, CollectionFile};

const METHODS: [&str; 8] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS", "TRACE"];

/// 类型安全的浮层句柄：编译期校验名称在 `assets/ui/main.ui` 中确有声明（advice §29）。
#[overlay_names(ui = "../../assets/ui/main.ui")]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum AppOverlay {
    #[dialog("name_dialog")]
    NameDialog,
    #[dialog("help_dialog")]
    HelpDialog,
    #[menu("tree_menu")]
    TreeMenu,
    #[menu("io_menu")]
    IoMenu,
    #[menu("tab_menu")]
    TabMenu,
}

fn event_text(event: &Event) -> String {
    event
        .value
        .as_ref()
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

/// 文件名净化：去掉 Windows 非法字符，避免导出时系统保存框报错。
fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    let short: String = trimmed.chars().take(60).collect();
    if short.is_empty() {
        "Huiyu_API".into()
    } else {
        short
    }
}

fn blank_kv() -> KVItem {
    KVItem {
        id: repository::new_id(),
        enabled: 1,
        k: String::new(),
        v: String::new(),
    }
}

fn blank_form_field() -> FormField {
    let mut items = vec![FormField {
        id: repository::new_id(),
        enabled: 1,
        k: String::new(),
        v: String::new(),
        kind: "text".into(),
        file_name: String::new(),
        display: String::new(),
        value_hint: "字段值".into(),
        kind_label: "文本".into(),
    }];
    repository::normalize_form_fields(&mut items);
    items.remove(0)
}

fn seed_form_fields() -> Vec<FormField> {
    vec![blank_form_field()]
}

fn seed_methods() -> Vec<String> {
    METHODS.iter().map(|m| (*m).into()).collect()
}

fn seed_kv() -> Vec<KVItem> {
    vec![blank_kv()]
}

fn seed_skins_default() -> Vec<SkinItem> {
    seed_skins(Skin::Blue)
}

fn seed_skins(active: Skin) -> Vec<SkinItem> {
    skin_store::ALL
        .iter()
        .map(|s| SkinItem {
            key: s.name().into(),
            label: s.label().into(),
            bg: s.chip_color().into(),
            selected: *s == active,
        })
        .collect()
}

/// 按名称筛选集合树：保留命中节点、其祖先链；命中文件夹时保留其整棵子树。
fn filter_nodes<'a>(nodes: &'a [ApiNodeEntity], filter: &str) -> Vec<&'a ApiNodeEntity> {
    let f = filter.trim().to_lowercase();
    if f.is_empty() {
        return nodes.iter().collect();
    }
    let by_id: HashMap<String, &ApiNodeEntity> = nodes
        .iter()
        .filter_map(|n| n.id.clone().map(|id| (id, n)))
        .collect();
    let mut by_parent: HashMap<&str, Vec<&ApiNodeEntity>> = HashMap::new();
    for n in nodes {
        by_parent.entry(n.parent_id.as_deref().unwrap_or("")).or_default().push(n);
    }
    let matched: Vec<String> = nodes
        .iter()
        .filter(|n| n.name.as_deref().unwrap_or("").to_lowercase().contains(&f))
        .filter_map(|n| n.id.clone())
        .collect();
    let mut keep: HashSet<String> = HashSet::new();
    for id in matched {
        keep.insert(id.clone());
        let mut cur = by_id.get(&id).and_then(|n| n.parent_id.as_deref()).unwrap_or("").to_string();
        while !cur.is_empty() {
            keep.insert(cur.clone());
            cur = by_id.get(&cur).and_then(|n| n.parent_id.as_deref()).unwrap_or("").to_string();
        }
        if by_id.get(&id).map(|n| n.node_type.as_deref() == Some("folder")).unwrap_or(false) {
            let mut stack = vec![id];
            while let Some(parent) = stack.pop() {
                if let Some(children) = by_parent.get(parent.as_str()) {
                    for c in children {
                        let cid = c.id.clone().unwrap_or_default();
                        if !cid.is_empty() && keep.insert(cid.clone()) {
                            stack.push(cid);
                        }
                    }
                }
            }
        }
    }
    nodes
        .iter()
        .filter(|n| n.id.as_ref().map(|id| keep.contains(id)).unwrap_or(false))
        .collect()
}

fn build_tree(nodes: &[ApiNodeEntity], parent: &str, methods: &HashMap<String, String>, active_id: &str) -> Vec<TreeNode> {
    let mut children: Vec<&ApiNodeEntity> = nodes
        .iter()
        .filter(|n| n.parent_id.as_deref().unwrap_or("") == parent)
        .collect();
    children.sort_by_key(|n| {
        (
            n.node_type.as_deref() != Some("folder"),
            n.sort_order.unwrap_or(0),
            n.name.clone().unwrap_or_default(),
        )
    });
    children
        .into_iter()
        .map(|n| {
            let id = n.id.clone().unwrap_or_default();
            let name = n.name.clone().unwrap_or_default();
            let is_folder = n.node_type.as_deref() == Some("folder");
            let method = if is_folder {
                String::new()
            } else {
                methods.get(&id).cloned().unwrap_or_else(|| "GET".into())
            };
            // 文件夹行只画 16px 图标，方法徽标直接隐藏（0 宽 Label 仍会占一份 HLayout gap，
            // 导致图标与名称间距翻倍），不预留 GET/POST 胶囊间隙（advice §30）
            let (icon, icon_width, method_color, method_bg, method_width, method_hidden, row_space) = if is_folder {
                (
                    "assets/ui/common/icons/folder.svg".into(),
                    16,
                    "transparent".into(),
                    "transparent".into(),
                    0,
                    "true".into(),
                    4,
                )
            } else {
                let (fg, bg) = Skin::method_tokens(&method);
                (String::new(), 0, fg.into(), bg.into(), 40, "false".into(), 4)
            };
            let is_active = !is_folder && id == active_id;
            TreeNode {
                key: id.clone(),
                name,
                icon,
                icon_width,
                method,
                method_color,
                method_bg,
                method_width,
                method_hidden,
                row_space,
                more_hidden: if is_active { "false" } else { "true" }.into(),
                row_bg: if is_active { "var(--primary-light)" } else { "transparent" }.into(),
                name_color: if is_active { "var(--primary)" } else { "var(--text)" }.into(),
                name_weight: if is_active { "550" } else { "400" }.into(),
                children: build_tree(nodes, &id, methods, active_id),
            }
        })
        .collect()
}

fn all_folder_keys(tree: &[TreeNode]) -> Vec<String> {
    let mut out = Vec::new();
    for n in tree {
        if n.method.is_empty() || !n.children.is_empty() {
            out.push(n.key.clone());
            out.extend(all_folder_keys(&n.children));
        }
    }
    out
}

/// 生成 `expanded-keys` 表达式：追加不可命中的哨兵键，保证重复点击「展开全部」时
/// 绑定值仍变化，不被 Tree 的同值短路吞掉，也不必命令式反查实例（advice §16）。
fn expanded_keys_spec(tree: &[TreeNode], nonce: u64) -> String {
    let mut keys = all_folder_keys(tree);
    keys.push(format!("__expand_{nonce}__"));
    keys.join(",")
}

fn first_request_id(nodes: &[ApiNodeEntity]) -> Option<String> {
    nodes
        .iter()
        .find(|n| n.node_type.as_deref() == Some("request"))
        .and_then(|n| n.id.clone())
}

fn count_stats(nodes: &[ApiNodeEntity]) -> (usize, usize) {
    let folders = nodes.iter().filter(|n| n.node_type.as_deref() == Some("folder")).count();
    let requests = nodes.iter().filter(|n| n.node_type.as_deref() == Some("request")).count();
    (folders, requests)
}

#[view("ui/main.ui")]
pub struct MainView {
    // ---- 绑定字段（首屏派生初值统一经 #[default = "..."] 在 Default::default() 播种） ----
    pub tree: Vec<TreeNode>,
    #[default = ""]
    pub tree_filter: String,
    #[default = "集合"]
    pub tree_title: String,
    #[default = ""]
    pub tree_stats: String,
    /// 数据驱动 Tree 展开（配合 `auto-icon: false`）
    #[default = ""]
    pub tree_expanded_keys: String,
    #[default = "seed_skins_default()"]
    pub skins: Vec<SkinItem>,
    #[default = "默认蓝"]
    pub skin_name: String,
    /// 顶部请求标签栏的声明式页集合（`Tab { pages: {{open_tabs}} }`）
    pub open_tabs: Vec<ReqTabItem>,
    /// 当前选中请求标签索引（`Tab { current: {{active_tab_index}} }`）
    #[default = "0"]
    pub active_tab_index: i32,
    /// 请求子标签计数 pill（`TabPage { data-count: {{...}} }` 声明式驱动）
    #[default = "0"]
    pub params_count: i32,
    #[default = "0"]
    pub headers_count: i32,
    #[default = "0"]
    pub history_count: i32,
    #[default = "seed_methods()"]
    pub methods: Vec<String>,
    #[default = "GET"]
    pub method: String,
    pub url: String,
    #[default = "seed_kv()"]
    pub params: Vec<KVItem>,
    #[default = "seed_kv()"]
    pub headers: Vec<KVItem>,
    #[default = "seed_form_fields()"]
    pub form_fields: Vec<FormField>,
    #[default = "none"]
    pub body_type: String,
    pub body: String,
    #[default = "none"]
    pub auth_type: String,
    pub auth_value: String,
    #[default = "seed_kv()"]
    pub env_vars: Vec<KVItem>,
    #[default = ""]
    pub status_label: String,
    /// 语义状态 `ok` / `warn` / `err`；由 Style `[data-status=...]` 选择器着色
    #[default = ""]
    pub data_status: String,
    #[default = ""]
    pub meta_text: String,
    pub response_body: String,
    /// 响应体语法高亮语言（`json` / `plain`），由美化态内容是否为合法 JSON 决定
    #[default = "plain"]
    pub response_lang: String,
    pub response_headers: String,
    /// 响应体「原始 / 美化」切换按钮文案（原型：美化态显示「原始」）
    #[default = "原始"]
    pub pretty_toggle_text: String,
    /// 二进制响应隐藏「原始 / 美化」切换（0/1），由 DSL hidden 绑定
    #[default = "0"]
    pub is_binary_response: i32,
    #[default = "未启用认证"]
    pub auth_hint: String,
    pub history: Vec<HistoryRow>,
    pub history_cards: Vec<HistoryCard>,
    pub dlg_title: String,
    pub dlg_hint: String,
    pub dlg_input: String,
    /// 双击内联重命名浮层（定位到被双击的名称处）
    #[default = "false"]
    pub rename_visible: bool,
    #[default = "false"]
    pub rename_focused: bool,
    #[default = "0"]
    pub rename_x: i32,
    #[default = "0"]
    pub rename_y: i32,
    #[default = "160"]
    pub rename_width: i32,
    #[default = "30"]
    pub rename_height: i32,
    pub rename_value: String,
    // ---- 内部状态（#[state] 不参与 DSL 绑定臂生成） ----
    #[state]
    pub current_request_id: String,
    #[state]
    pub ctx_node_id: String,
    #[state]
    pub dlg_mode: String,
    #[state]
    pub dlg_target_id: String,
    #[state]
    pub dlg_parent_id: String,
    #[state]
    pub current_response: ResponseData,
    #[state]
    pub response_raw: String,
    #[state(default = "true")]
    pub response_pretty: bool,
    #[state]
    pub response_note: String,
    #[state]
    pub current_history: Vec<ApiHistoryEntity>,
    #[state]
    pub node_map: HashMap<String, ApiNodeEntity>,
    #[state]
    pub request_methods: HashMap<String, String>,
    #[state(default = "Skin::Blue")]
    pub active_skin: Skin,
    #[state]
    pub active_tab_key: String,
    /// 右键请求 Tab 条带时记录的目标页签索引（供 tab_menu 五项操作使用）
    #[state]
    pub ctx_tab_index: usize,
    /// 当前内联重命名目标节点 id（空串表示未编辑）
    #[state]
    pub inline_rename_id: String,
    #[state]
    pub expand_nonce: u64,
    #[state]
    pub collapse_nonce: u64,
}

impl MainView {
    /// 同步树行的激活态样式与「⋯」显隐（对齐原型 `.tree-node.selected`）。
    fn apply_tree_active(&mut self) {
        fn walk(nodes: &mut [TreeNode], active: &str) {
            for n in nodes {
                let is_active = !n.method.is_empty() && n.key == active;
                n.more_hidden = if is_active { "false" } else { "true" }.into();
                n.row_bg = if is_active { "var(--primary-light)" } else { "transparent" }.into();
                n.name_color = if is_active { "var(--primary)" } else { "var(--text)" }.into();
                n.name_weight = if is_active { "550" } else { "400" }.into();
                walk(&mut n.children, active);
            }
        }
        let active = self.active_tab_key.clone();
        walk(&mut self.tree, &active);
        self.mark_dirty("tree");
    }

    async fn refresh_tree(&mut self) {
        match (repository::load_nodes().await, repository::load_requests().await) {
            (Ok(nodes), Ok(requests)) => {
                self.node_map = nodes
                    .iter()
                    .filter_map(|n| n.id.clone().map(|id| (id, n.clone())))
                    .collect();
                self.request_methods = requests
                    .iter()
                    .filter_map(|r| r.id.clone().map(|id| (id, r.method.clone().unwrap_or_else(|| "GET".into()))))
                    .collect();
                let filtered: Vec<ApiNodeEntity> = filter_nodes(&nodes, &self.tree_filter)
                    .into_iter()
                    .cloned()
                    .collect();
                self.tree = build_tree(&filtered, "", &self.request_methods, &self.active_tab_key);
                self.apply_tree_active();
                if !self.tree_filter.trim().is_empty() {
                    self.expand_nonce += 1;
                    self.tree_expanded_keys = expanded_keys_spec(&self.tree, self.expand_nonce);
                }
                let stats = count_stats(&filtered);
                self.tree_title = format!("集合 · {} 个请求", stats.1);
                self.tree_stats = format!("{} 个文件夹 · {} 个请求", stats.0, stats.1);
                self.refresh_tabs();
                self.sync_active_tab_index();
            }
            (Err(e), _) | (_, Err(e)) => tracing::error!("[Tree] 加载失败: {e}"),
        }
    }

    /// `active_tab_key` → `active_tab_index`，由 `Tab { current: {{active_tab_index}} }` 声明式驱动选中页。
    fn sync_active_tab_index(&mut self) {
        self.active_tab_index = self
            .open_tabs
            .iter()
            .position(|t| t.key == self.active_tab_key)
            .unwrap_or(0) as i32;
    }

    /// 标记当前请求标签为「未保存」（`ReqTabItem.dirty` 经 `pages: {{open_tabs}}` 驱动页签圆点）。
    fn mark_active_tab_dirty(&mut self) {
        let key = self.active_tab_key.clone();
        if let Some(tab) = self.open_tabs.iter_mut().find(|t| t.key == key)
            && tab.dirty == 0
        {
            tab.dirty = 1;
            self.mark_dirty("open_tabs");
        }
    }

    fn clear_active_tab_dirty(&mut self) {
        let key = self.active_tab_key.clone();
        if let Some(tab) = self.open_tabs.iter_mut().find(|t| t.key == key)
            && tab.dirty != 0
        {
            tab.dirty = 0;
            self.mark_dirty("open_tabs");
        }
    }

    /// Params / Headers / 历史计数：纯模型派生字段，声明式驱动
    /// `TabPage { data-count: {{...}} }` → `TabItemLayout` 的 `{{count}}` + `hidden: {{count == 0}}`。
    /// 整树重建后随属性绑定重放，无需命令式反查控件。
    fn refresh_subtab_counts(&mut self) {
        self.params_count = self.params.iter().filter(|k| k.enabled == 1).count() as i32;
        self.headers_count = self.headers.iter().filter(|k| k.enabled == 1).count() as i32;
        self.history_count = self.current_history.len() as i32;
    }

    fn refresh_tabs(&mut self) {
        for tab in &mut self.open_tabs {
            if let Some(node) = self.node_map.get(&tab.key) {
                tab.title = node.name.clone().unwrap_or_else(|| "新请求".into());
            }
            if let Some(method) = self.request_methods.get(&tab.key) {
                tab.method = method.clone();
            }
            let (fg, bg) = Skin::method_tokens(&tab.method);
            tab.method_color = fg.into();
            tab.method_bg = bg.into();
        }
    }

    /// 双击树行 / 页签后，在原文字位置弹出内联编辑框并直接聚焦（回车/失焦保存，Esc 取消）。
    ///
    /// `rect` 由框架按行/页签模板中 `inline-edit: "true"` 的 Label 几何算出（窗口逻辑像素），
    /// 编辑框严丝合缝覆盖原名称；仅在事件未带 rect 时退回按鼠标落点估算。
    fn start_inline_rename(&mut self, id: &str, rect: Option<(f32, f32, f32, f32)>, pos: (f32, f32)) {
        let Some(name) = self.node_map.get(id).and_then(|n| n.name.clone()) else {
            return;
        };
        self.inline_rename_id = id.to_string();
        self.rename_value = name.clone();
        if let Some((x, y, w, h)) = rect {
            self.rename_x = x.round().max(0.0) as i32;
            self.rename_y = y.round().max(0.0) as i32;
            self.rename_width = w.round().max(48.0) as i32;
            self.rename_height = h.round().max(20.0) as i32;
        } else {
            self.rename_x = (pos.0 - 12.0).round().max(0.0) as i32;
            self.rename_y = (pos.1 - 14.0).round().max(0.0) as i32;
            self.rename_width = ((name.chars().count() as i32) * 14 + 44).clamp(110, 260);
            self.rename_height = 30;
        }
        self.rename_focused = true;
        self.rename_visible = true;
    }

    fn cancel_inline_rename(&mut self) {
        self.inline_rename_id.clear();
        self.rename_value.clear();
        self.rename_focused = false;
        self.rename_visible = false;
    }

    async fn commit_inline_rename(&mut self, text: Option<String>) {
        if self.inline_rename_id.is_empty() {
            return;
        }
        if let Some(t) = text {
            self.rename_value = t;
        }
        let id = std::mem::take(&mut self.inline_rename_id);
        let name = self.rename_value.trim().to_string();
        self.rename_value.clear();
        self.rename_focused = false;
        self.rename_visible = false;
        let old = self.node_map.get(&id).and_then(|n| n.name.clone()).unwrap_or_default();
        if name.is_empty() || name == old {
            return;
        }
        match repository::rename_node(&id, &name).await {
            Ok(_) => {
                self.refresh_tree().await;
                self.toast(format!("已重命名：{name}"));
            }
            Err(e) => self.toast(format!("重命名失败：{e}")),
        }
    }

    async fn refresh_history(&mut self) {
        match repository::load_history().await {
            Ok(items) => {
                self.history = items
                    .iter()
                    .map(|h| HistoryRow {
                        key: h.id.clone().unwrap_or_default(),
                        time: h.created_at.clone().unwrap_or_default(),
                        method: h.method.clone().unwrap_or_default(),
                        status: if h.error.as_deref().unwrap_or("").is_empty() {
                            h.status_code.unwrap_or(0).to_string()
                        } else {
                            "ERR".into()
                        },
                        url: h.url.clone().unwrap_or_default(),
                        duration: format!("{} ms", h.duration_ms.unwrap_or(0)),
                    })
                    .collect();
                self.history_cards = items
                    .iter()
                    .map(|h| {
                        let method = h.method.clone().unwrap_or_else(|| "GET".into());
                        let status = if h.error.as_deref().unwrap_or("").is_empty() {
                            h.status_code.unwrap_or(0).to_string()
                        } else {
                            "ERR".into()
                        };
                        let code = h.status_code.unwrap_or(0);
                        let data_status = if !h.error.as_deref().unwrap_or("").is_empty() || code == 0 {
                            "err"
                        } else if (200..300).contains(&code) {
                            "ok"
                        } else if (300..400).contains(&code) {
                            "warn"
                        } else {
                            "err"
                        };
                        HistoryCard {
                            key: h.id.clone().unwrap_or_default(),
                            method,
                            url: h.url.clone().unwrap_or_default(),
                            status,
                            data_status: data_status.into(),
                            duration: format!("{} ms", h.duration_ms.unwrap_or(0)),
                            time: h.created_at.clone().unwrap_or_default(),
                        }
                    })
                    .collect();
                self.current_history = items;
                self.refresh_subtab_counts();
            }
            Err(e) => tracing::error!("[History] 加载失败: {e}"),
        }
    }

    /// 认证区提示文案对齐原型：「当前解析值：<解析后的 Token>」或「未启用认证」。
    fn refresh_auth_hint(&mut self) {
        self.auth_hint = if self.auth_type == "bearer" {
            let resolved = http_client::apply_vars(&self.auth_value, &self.env_vars);
            format!("当前解析值：{}", if resolved.trim().is_empty() { "—" } else { resolved.as_str() })
        } else {
            "未启用认证".into()
        };
    }

    async fn load_request_to_editor(&mut self, id: &str) {
        let Some(req) = repository::load_request(id).await.ok().flatten() else {
            return;
        };
        self.current_request_id = id.to_string();
        self.method = req.method.unwrap_or_else(|| "GET".into());
        self.url = req.url.unwrap_or_default();
        let mut params = repository::parse_kv(&req.params_json.unwrap_or_default());
        if params.is_empty() {
            params.push(blank_kv());
        }
        let mut headers = repository::parse_kv(&req.headers_json.unwrap_or_default());
        if headers.is_empty() {
            headers.push(blank_kv());
        }
        let mut form_fields = repository::parse_form_fields(
            &req.form_data_json.unwrap_or_default(),
        );
        repository::normalize_form_fields(&mut form_fields);
        self.params = params;
        self.headers = headers;
        self.form_fields = form_fields;
        self.body_type = req.body_type.unwrap_or_else(|| "none".into());
        self.body = req.body.unwrap_or_default();
        self.auth_type = req.auth_type.unwrap_or_else(|| "none".into());
        self.auth_value = req.auth_value.unwrap_or_default();
        self.response_note = format!("已加载请求：{}", req.name.unwrap_or_default());
        self.refresh_auth_hint();
        self.clear_active_tab_dirty();
        self.refresh_subtab_counts();
    }

    fn target_folder_id(&self) -> String {
        let sel = if !self.ctx_node_id.is_empty() {
            &self.ctx_node_id
        } else if !self.current_request_id.is_empty() {
            &self.current_request_id
        } else {
            ""
        };
        if let Some(node) = self.node_map.get(sel) {
            if node.node_type.as_deref() == Some("folder") {
                return sel.to_string();
            }
            return node.parent_id.clone().unwrap_or_default();
        }
        String::new()
    }

    /// 新建子文件夹/子请求的目标父节点：优先取当前右键或选中节点（文件夹或请求均可作为父节点），
    /// 仅当该节点已不在树中时回退到其所属文件夹。与 `target_folder_id` 区分，避免影响导出/导入/保存语义。
    fn creation_parent_id(&self) -> String {
        let sel = if !self.ctx_node_id.is_empty() {
            &self.ctx_node_id
        } else if !self.current_request_id.is_empty() {
            &self.current_request_id
        } else {
            ""
        };
        if self.node_map.contains_key(sel) {
            sel.to_string()
        } else {
            self.target_folder_id()
        }
    }

    /// 目标父文件夹的展示路径（如「认证与登录 /」），对齐 PDF 原型新建请求弹窗的「位置：」提示。
    fn target_folder_path(&self) -> String {
        self.path_of_node(&self.target_folder_id())
    }

    /// 新建子项的目标父节点展示路径（若父节点是请求，末尾会带上该请求名）。
    fn creation_parent_path(&self) -> String {
        self.path_of_node(&self.creation_parent_id())
    }

    fn path_of_node(&self, start: &str) -> String {
        let mut parts = Vec::new();
        let mut cur = start.to_string();
        let mut seen = std::collections::HashSet::new();
        while !cur.is_empty() && seen.insert(cur.clone()) {
            match self.node_map.get(&cur) {
                Some(node) => {
                    if let Some(name) = node.name.as_deref() {
                        if !name.is_empty() {
                            parts.push(name.to_string());
                        }
                    }
                    cur = node.parent_id.clone().unwrap_or_default();
                }
                None => break,
            }
        }
        parts.reverse();
        if parts.is_empty() {
            "/".into()
        } else {
            format!("{} /", parts.join(" / "))
        }
    }

    /// 底部居中轻提示（对齐原型 `toast(msg)`，使用框架 `Notification` 能力）
    fn toast(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        self.response_note = msg.clone();
        global_api::notification_with_position(
            "",
            &msg,
            MessageType::Info,
            2400,
            NotificationPosition::BottomCenter,
        );
    }

    /// 美化态且为合法 JSON 时启用 `Code` 组件语法高亮（对齐原型 `syntaxJson`）
    fn response_lang_for(body: &str, pretty: bool) -> String {
        if pretty
            && !body.trim().is_empty()
            && serde_json::from_str::<serde_json::Value>(body).is_ok()
        {
            "json".into()
        } else {
            "plain".into()
        }
    }

    fn open_name_dialog(&mut self, mode: &str, title: &str, hint: &str, initial: &str) {
        self.dlg_mode = mode.into();
        self.dlg_title = title.into();
        self.dlg_hint = hint.into();
        self.dlg_input = initial.into();
        AppOverlay::NameDialog.show();
    }

    fn current_spec(&self) -> RequestSpec {
        RequestSpec {
            id: self.current_request_id.clone(),
            name: String::new(),
            method: self.method.clone(),
            url: self.url.clone(),
            params: self.params.clone(),
            headers: self.headers.clone(),
            form_fields: self.form_fields.clone(),
            body_type: self.body_type.clone(),
            body: self.body.clone(),
            auth_type: self.auth_type.clone(),
            auth_value: self.auth_value.clone(),
        }
    }

    fn apply_response(&mut self, resp: ResponseData, note: String) {
        if resp.status_code == 0 && resp.error.is_empty() {
            self.status_label.clear();
            self.data_status.clear();
            self.meta_text.clear();
            self.response_body.clear();
            self.response_lang = "plain".into();
            self.response_headers.clear();
            self.response_raw.clear();
            self.is_binary_response = 0;
            self.response_note = note;
            self.current_response = resp;
            return;
        }
        self.response_raw = resp.raw_body.clone();
        self.status_label = resp.status_label();
        self.data_status = resp.data_status().into();
        self.is_binary_response = if resp.is_binary { 1 } else { 0 };
        self.response_body = if !resp.error.is_empty() {
            resp.error.clone()
        } else if resp.is_binary || !self.response_pretty {
            resp.raw_body.clone()
        } else {
            resp.body.clone()
        };
        self.response_lang = Self::response_lang_for(&self.response_body, self.response_pretty);
        self.pretty_toggle_text = if self.response_pretty { "原始" } else { "美化" }.into();
        self.meta_text = format!("{} ms  ·  {}", resp.duration_ms, resp.size_label());
        self.response_headers = resp.headers.clone();
        self.response_note = note;
        self.current_response = resp;
    }

    async fn open_request_tab(&mut self, id: &str) {
        if !self.open_tabs.iter().any(|t| t.key == id) {
            let title = self
                .node_map
                .get(id)
                .and_then(|n| n.name.clone())
                .unwrap_or_else(|| "新请求".into());
            let method = self
                .request_methods
                .get(id)
                .cloned()
                .unwrap_or_else(|| self.method.clone());
            let (fg, bg) = Skin::method_tokens(&method);
            self.open_tabs.push(ReqTabItem {
                key: id.into(),
                method,
                title,
                method_color: fg.into(),
                method_bg: bg.into(),
                dirty: 0,
            });
            self.mark_dirty("open_tabs");
        }
        self.active_tab_key = id.into();
        self.sync_active_tab_index();
        self.apply_tree_active();
        self.load_request_to_editor(id).await;
    }

    fn update_kv_by_event(list: &mut [KVItem], event: &Event, field: &str, text: String) {
        if let Some(id) = &event.repeater_item_key
            && let Some(item) = list.iter_mut().find(|i| &i.id == id)
        {
            match field {
                "k" => item.k = text,
                "v" => item.v = text,
                _ => {}
            }
        }
    }

    fn remove_kv_by_event(list: &mut Vec<KVItem>, event: &Event) {
        if let Some(id) = &event.repeater_item_key {
            list.retain(|i| &i.id != id);
        }
        if list.is_empty() {
            list.push(blank_kv());
        }
    }

    /// 调起原生保存面板并写出 UTF-8 内容（JSON 集合或 Markdown 手册）。
    async fn export_to_file(&mut self, file: CollectionFile, markdown: bool) {
        let (default_name, content, filters): (String, String, &[(&str, &[&str])]) = if markdown {
            let stem = sanitize_filename(file.name.as_deref().unwrap_or("Huiyu_API"));
            (
                format!("{stem}_接口文档.md"),
                transfer::render_markdown(&file),
                &[("Markdown 文档", &["md", "markdown"])],
            )
        } else {
            let stem = sanitize_filename(file.name.as_deref().unwrap_or("Huiyu_API_集合"));
            match transfer::to_json(&file) {
                Ok(json) => (
                    format!("{stem}.json"),
                    json,
                    &[("JSON 集合", &["json"])],
                ),
                Err(e) => {
                    self.toast(format!("导出失败：{e}"));
                    return;
                }
            }
        };
        let Some(path) = platform::pick_save("导出文件", &default_name, filters).await else {
            return;
        };
        match platform::write_file(&path, content.into_bytes()).await {
            Ok(_) => self.toast(format!("已导出到：{path}")),
            Err(e) => self.toast(format!("导出失败：{e}")),
        }
    }

    /// `scope`：all / folder / request；`markdown` 决定输出 Markdown 手册或 JSON 集合。
    async fn do_export(&mut self, scope: &str, markdown: bool) {
        let result = match scope {
            "folder" => {
                let id = self.target_folder_id();
                if id.is_empty() {
                    self.toast("请先选中要导出的目录或请求");
                    return;
                }
                repository::export_collection(Some(&id)).await
            }
            "request" => {
                let id = self.current_request_id.clone();
                if id.is_empty() {
                    self.toast("请先选中要导出的请求");
                    return;
                }
                repository::export_single_request(&id).await
            }
            _ => repository::export_collection(None).await,
        };
        match result {
            Ok(file) => self.export_to_file(file, markdown).await,
            Err(e) => self.toast(format!("导出失败：{e}")),
        }
    }

    /// 调起原生打开面板，解析 JSON 集合并追加到当前目录，同时按变量名合并环境变量。
    async fn do_import(&mut self) {
        let Some(path) = platform::pick_open("导入请求集合（JSON）", &[("JSON 集合", &["json"])]).await
        else {
            return;
        };
        let text = match platform::read_text(&path).await {
            Ok(text) => text,
            Err(e) => {
                self.toast(format!("导入失败：{e}"));
                return;
            }
        };
        let file = match transfer::parse_collection(&text) {
            Ok(file) => file,
            Err(e) => {
                self.toast(format!("导入失败：{e}"));
                return;
            }
        };
        let parent = self.target_folder_id();
        let location = self.target_folder_path();
        match repository::import_collection(&file, &parent).await {
            Ok(summary) => {
                self.refresh_tree().await;
                self.expand_nonce += 1;
                self.tree_expanded_keys = expanded_keys_spec(&self.tree, self.expand_nonce);
                self.toast(format!(
                    "已导入到 {location}：{} 个文件夹、{} 个请求{}",
                    summary.folders,
                    summary.requests,
                    if summary.variables > 0 {
                        format!("、{} 个环境变量", summary.variables)
                    } else {
                        String::new()
                    }
                ));
            }
            Err(e) => self.toast(format!("导入失败：{e}")),
        }
    }
}

#[view_impl]
impl MainView {
    async fn on_create(&mut self) {
        if let Err(e) = repository::init_schema().await {
            tracing::error!("[DB] 初始化失败: {e}");
            self.response_note = format!("数据库初始化失败: {e}");
            return;
        }
        let skin = skin_store::init().await;
        self.active_skin = skin;
        self.skins = seed_skins(skin);
        self.skin_name = skin.label().into();
        self.env_vars = repository::load_env_vars().await;
        if self.env_vars.is_empty() {
            self.env_vars.push(blank_kv());
        }
        self.refresh_tree().await;
        self.refresh_history().await;
        self.expand_nonce += 1;
        self.tree_expanded_keys = expanded_keys_spec(&self.tree, self.expand_nonce);

        let nodes = repository::load_nodes().await.unwrap_or_default();
        if let Some(id) = first_request_id(&nodes) {
            self.open_request_tab(&id).await;
        }
        self.refresh_subtab_counts();
        self.response_note = "就绪 · 点击「发送」发起请求，结果自动存入 SQLite".into();
    }

    // ================= 换肤：仅安装 token，其余由框架样式重放 =================
    #[callback]
    async fn on_skin_click(&mut self, event: &Event) {
        let Some(key) = event.repeater_item_key.clone() else {
            return;
        };
        let skin = Skin::from_name(&key);
        skin_store::apply(skin).await;
        self.active_skin = skin;
        self.skins = seed_skins(skin);
        self.mark_dirty("skins");
        self.skin_name = skin.label().into();
        self.mark_dirty("skin_name");
    }

    // ================= 集合树 =================
    #[callback]
    async fn on_tree_click(&mut self, key: Value, _item_value: value::ItemValue<TreeNode>) {
        if let Some(id) = key.as_str().map(|s| s.to_string()) {
            self.ctx_node_id = id.clone();
            if let Some(node) = self.node_map.get(&id)
                && node.node_type.as_deref() == Some("request")
            {
                self.open_request_tab(&id).await;
            }
            self.refresh_tree().await;
        }
    }

    #[callback]
    async fn on_tree_more(&mut self, event: &Event) {
        if let Some(key) = event.target_node_key.clone() {
            self.ctx_node_id = key;
        }
        let (x, y) = event.pointer_pos.unwrap_or((120.0, 168.0));
        AppOverlay::TreeMenu.popup(x, y);
    }

    #[callback]
    async fn on_tree_filter(&mut self, event: &Event) {
        self.tree_filter = event_text(event);
        self.refresh_tree().await;
    }

    #[callback]
    async fn on_tree_filter_clear(&mut self) {
        self.tree_filter.clear();
        self.refresh_tree().await;
    }

    #[callback]
    async fn on_expand_all(&mut self) {
        self.expand_nonce += 1;
        self.tree_expanded_keys = expanded_keys_spec(&self.tree, self.expand_nonce);
    }

    #[callback]
    async fn on_collapse_all(&mut self) {
        self.collapse_nonce += 1;
        self.tree_expanded_keys = format!("__collapse_{}__", self.collapse_nonce);
    }

    // ================= 顶部请求标签栏（Tab 组件） =================
    #[callback]
    async fn on_req_tab_change(&mut self, event: &Event) {
        if let Some(idx) = event.item_index
            && let Some(tab) = self.open_tabs.get(idx).cloned()
        {
            self.active_tab_key = tab.key.clone();
            self.active_tab_index = idx as i32;
            self.apply_tree_active();
            self.load_request_to_editor(&tab.key).await;
        }
    }

    /// 清空编辑器（所有请求标签已关闭时的空态）
    fn reset_editor_for_empty_tabs(&mut self) {
        self.current_request_id.clear();
        self.ctx_node_id.clear();
        self.active_tab_key.clear();
        self.method = "GET".into();
        self.url.clear();
        self.params = vec![blank_kv()];
        self.headers = vec![blank_kv()];
        self.form_fields = seed_form_fields();
        self.body.clear();
        self.body_type = "none".into();
        self.auth_type = "none".into();
        self.auth_value.clear();
        self.refresh_auth_hint();
        self.refresh_subtab_counts();
    }

    /// 关闭指定索引页签；若关的是当前激活页签，切到最后一个并加载其请求，空则重置编辑器。
    async fn close_tab_at(&mut self, idx: usize) {
        if idx >= self.open_tabs.len() {
            return;
        }
        let closed = self.open_tabs.remove(idx);
        self.mark_dirty("open_tabs");
        if self.active_tab_key == closed.key {
            self.active_tab_key = self.open_tabs.last().map(|t| t.key.clone()).unwrap_or_default();
            if self.active_tab_key.is_empty() {
                self.reset_editor_for_empty_tabs();
            } else {
                let next = self.active_tab_key.clone();
                self.load_request_to_editor(&next).await;
            }
        }
        self.sync_active_tab_index();
    }

    /// 关闭全部页签并回到空态。
    fn close_all_tabs(&mut self) {
        if self.open_tabs.is_empty() {
            return;
        }
        self.open_tabs.clear();
        self.mark_dirty("open_tabs");
        self.reset_editor_for_empty_tabs();
        self.sync_active_tab_index();
    }

    #[callback]
    async fn on_req_tab_close(&mut self, event: &Event) {
        if let Some(idx) = event.item_index {
            self.close_tab_at(idx).await;
        }
    }

    #[callback]
    async fn on_req_tab_add(&mut self) {
        // 标脏 open_tabs 让回调收尾以声明式 `pages: {{open_tabs}}` 收回框架追加的占位页，
        // 再走业务侧新建请求流程（不命令式反查 Tab 控件）。
        self.mark_dirty("open_tabs");
        self.sync_active_tab_index();
        self.dlg_parent_id = String::new();
        self.open_name_dialog("sub_request", "新建请求", "输入请求名称（保存在根目录）", "新请求");
    }

    // ================= 请求 Tab 右键菜单 =================
    #[callback]
    async fn on_req_tab_ctx(&mut self, event: &Event) {
        self.ctx_tab_index = event
            .item_index
            .filter(|idx| *idx < self.open_tabs.len())
            .unwrap_or_else(|| self.active_tab_index.max(0) as usize);
        let (x, y) = event.pointer_pos.unwrap_or((320.0, 19.0));
        AppOverlay::TabMenu.popup(x, y);
    }

    #[callback]
    async fn on_tab_menu_select(&mut self, event: &Event) {
        let label = event_text(event);
        let idx = self.ctx_tab_index.min(self.open_tabs.len().saturating_sub(1));
        match label.as_str() {
            "关闭当前" => self.close_tab_at(idx).await,
            "关闭非当前" => {
                let Some(keep) = self.open_tabs.get(idx).cloned() else {
                    return;
                };
                let was_active = self.active_tab_key == keep.key;
                self.open_tabs = vec![keep.clone()];
                self.mark_dirty("open_tabs");
                self.active_tab_key = keep.key.clone();
                if !was_active {
                    self.apply_tree_active();
                    self.load_request_to_editor(&keep.key).await;
                }
                self.sync_active_tab_index();
            }
            "全部关闭" => self.close_all_tabs(),
            // 「保存」始终落当前编辑器内容（不切页签、不丢未保存草稿），再按右键目标关闭。
            "关闭保存" => {
                if self.save_current_request().await {
                    self.close_tab_at(self.ctx_tab_index.min(self.open_tabs.len().saturating_sub(1))).await;
                }
            }
            "保存后全部关闭" => {
                if self.save_current_request().await {
                    self.close_all_tabs();
                }
            }
            _ => {}
        }
    }

    // ================= 双击内联重命名 =================
    #[callback]
    async fn on_tree_dblclick(&mut self, event: &Event) {
        let Some(key) = event.target_node_key.clone() else {
            return;
        };
        let Some(pos) = event.pointer_pos else {
            return;
        };
        self.start_inline_rename(&key, event.inline_edit_rect, pos);
    }

    #[callback]
    async fn on_req_tab_doubleclick(&mut self, event: &Event) {
        let Some(idx) = event.item_index else {
            return;
        };
        let Some(tab) = self.open_tabs.get(idx).cloned() else {
            return;
        };
        let pos = event.pointer_pos.unwrap_or((320.0, 19.0));
        self.start_inline_rename(&tab.key, event.inline_edit_rect, pos);
    }

    #[callback]
    async fn on_inline_rename_input(&mut self, event: &Event) {
        self.rename_value = event_text(event);
    }

    #[callback]
    async fn on_inline_rename_confirm(&mut self, event: &Event) {
        let text = event_text(event);
        self.commit_inline_rename(Some(text)).await;
    }

    #[callback]
    async fn on_inline_rename_blur(&mut self, event: &Event) {
        let text = event_text(event);
        // Blur 携带编辑框当前文本；无 value 时沿用 @input 已回灌的 rename_value
        self.commit_inline_rename(if text.is_empty() { None } else { Some(text) }).await;
    }

    #[callback]
    async fn on_inline_rename_keydown(&mut self, event: &Event) {
        if event_text(event) == "Escape" {
            self.cancel_inline_rename();
        }
    }

    // ================= 导入 / 导出与接口文档 =================
    #[callback]
    async fn on_io_menu(&mut self, event: &Event) {
        let (x, y) = event.pointer_pos.unwrap_or((1120.0, 46.0));
        AppOverlay::IoMenu.popup(x, y);
    }

    #[callback]
    async fn on_io_menu_select(&mut self, event: &Event) {
        match event_text(event).as_str() {
            "导入集合（JSON）" => self.do_import().await,
            "导出全部集合（JSON）" => self.do_export("all", false).await,
            "导出当前目录（JSON）" => self.do_export("folder", false).await,
            "导出当前请求（JSON）" => self.do_export("request", false).await,
            "导出接口文档（Markdown）" => self.do_export("all", true).await,
            "导出当前目录文档（Markdown）" => self.do_export("folder", true).await,
            _ => {}
        }
    }

    // ================= 帮助与复制 =================
    #[callback]
    async fn on_show_help(&mut self) {
        AppOverlay::HelpDialog.show();
    }

    #[callback]
    async fn on_help_close(&mut self) {
        AppOverlay::HelpDialog.hide();
    }

    #[callback]
    async fn on_copy_response(&mut self) {
        if self.current_response.is_binary {
            self.toast("二进制响应请点击右侧「下载」保存为文件");
            return;
        }
        if self.current_response.error.is_empty() {
            clipboard_put(&self.response_body);
            self.toast("响应内容已复制");
        } else {
            clipboard_put(&self.current_response.error);
            self.toast("错误信息已复制");
        }
    }

    /// 下载响应文件：写出原始响应字节（二进制保真），文件名由服务端/URL/MIME 推断。
    #[callback]
    async fn on_download_response(&mut self, event: &Event) {
        if self.meta_text.is_empty() || !self.current_response.error.is_empty() {
            self.toast("暂无可下载的响应");
            return;
        }
        let resp = self.current_response.clone();
        if resp.is_binary && resp.raw_bytes.is_empty() {
            self.toast("历史记录不含原始文件字节，请重新发送请求后下载");
            return;
        }
        let bytes = if resp.raw_bytes.is_empty() {
            resp.raw_body.clone().into_bytes()
        } else {
            resp.raw_bytes.clone()
        };
        let default_name = if resp.suggest_filename.is_empty() {
            let ext = mime_guess::get_mime_extensions_str(&resp.content_type)
                .and_then(|e| e.first().copied())
                .unwrap_or("txt");
            format!("response.{ext}")
        } else {
            sanitize_filename(&resp.suggest_filename)
        };
        let ext = std::path::Path::new(&default_name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let filters: &[(&str, &[&str])] = match ext.as_str() {
            "png" => &[("PNG 图片", &["png"]), ("所有文件", &["*"])],
            "jpg" | "jpeg" => &[("JPEG 图片", &["jpg", "jpeg"]), ("所有文件", &["*"])],
            "gif" => &[("GIF 图片", &["gif"]), ("所有文件", &["*"])],
            "webp" => &[("WebP 图片", &["webp"]), ("所有文件", &["*"])],
            "pdf" => &[("PDF 文档", &["pdf"]), ("所有文件", &["*"])],
            "zip" => &[("ZIP 压缩包", &["zip"]), ("所有文件", &["*"])],
            "json" => &[("JSON 文件", &["json"]), ("所有文件", &["*"])],
            "md" | "txt" | "csv" | "xml" => {
                &[("文本文件", &["txt", "json", "md", "csv", "xml"]), ("所有文件", &["*"])]
            }
            _ => &[("所有文件", &["*"])],
        };
        // `old_value` 可指定预设保存路径（用于自动化点测）；正常点击时打开系统保存面板
        let preset = event
            .old_value
            .as_ref()
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let path = if !preset.trim().is_empty() {
            preset
        } else {
            let Some(p) = platform::pick_save("下载响应文件", &default_name, filters).await else {
                return;
            };
            p
        };
        match platform::write_file(&path, bytes).await {
            Ok(_) => self.toast(format!("已下载：{path}（{} B）", resp.size_bytes)),
            Err(e) => self.toast(format!("下载失败：{e}")),
        }
    }

    /// 响应体「原始 / 美化」切换（对齐原型 #btnTogglePretty）
    #[callback]
    async fn on_toggle_pretty(&mut self) {
        if self.meta_text.is_empty() || self.current_response.is_binary {
            return;
        }
        self.response_pretty = !self.response_pretty;
        self.pretty_toggle_text = if self.response_pretty { "原始" } else { "美化" }.into();
        self.response_body = if !self.current_response.error.is_empty() {
            self.current_response.error.clone()
        } else if self.response_pretty {
            self.current_response.body.clone()
        } else {
            self.response_raw.clone()
        };
        self.response_lang = Self::response_lang_for(&self.response_body, self.response_pretty);
    }

    #[callback]
    async fn on_tree_ctx(&mut self, event: &Event) {
        if let Some(key) = event.target_node_key.clone() {
            self.ctx_node_id = key;
        }
        let (x, y) = event.pointer_pos.unwrap_or((0.0, 0.0));
        AppOverlay::TreeMenu.popup(x, y);
    }

    #[callback]
    async fn on_tree_menu_select(&mut self, event: &Event) {
        let label = event_text(event);
        let target = self.ctx_node_id.clone();
        match label.as_str() {
            "新建子文件夹" => {
                self.dlg_parent_id = self.creation_parent_id();
                let hint = format!("位置：{}", self.creation_parent_path());
                self.open_name_dialog("sub_folder", "新建子文件夹", &hint, "新文件夹");
            }
            "新建请求" => {
                self.dlg_parent_id = self.creation_parent_id();
                let hint = format!("位置：{}", self.creation_parent_path());
                self.open_name_dialog("sub_request", "新建请求", &hint, "未命名请求");
            }
            "重命名" => {
                if !target.is_empty() {
                    let old = self
                        .node_map
                        .get(&target)
                        .and_then(|n| n.name.clone())
                        .unwrap_or_default();
                    self.dlg_target_id = target;
                    self.open_name_dialog("rename", "重命名", "输入新的名称", &old);
                }
            }
            "删除" => {
                if !target.is_empty() {
                    self.delete_node(&target).await;
                }
            }
            _ => {}
        }
    }

    #[callback]
    async fn on_new_folder(&mut self) {
        self.dlg_parent_id = self.creation_parent_id();
        let hint = format!("位置：{}", self.creation_parent_path());
        self.open_name_dialog("sub_folder", "新建文件夹", &hint, "新文件夹");
    }

    #[callback]
    async fn on_new_request(&mut self) {
        self.dlg_parent_id = self.creation_parent_id();
        let hint = format!("位置：{}", self.creation_parent_path());
        self.open_name_dialog("sub_request", "新建请求", &hint, "未命名请求");
    }

    #[callback]
    async fn on_new_standalone(&mut self) {
        self.dlg_parent_id = String::new();
        self.open_name_dialog("sub_request", "新建请求", "位置：/", "未命名请求");
    }

    #[callback]
    async fn on_rename_node(&mut self) {
        let target = if !self.ctx_node_id.is_empty() {
            self.ctx_node_id.clone()
        } else {
            self.current_request_id.clone()
        };
        if !target.is_empty()
            && let Some(node) = self.node_map.get(&target)
        {
            let old = node.name.clone().unwrap_or_default();
            self.dlg_target_id = target;
            self.open_name_dialog("rename", "重命名", "输入新的名称", &old);
        }
    }

    #[callback]
    async fn on_delete_node(&mut self) {
        let target = if !self.ctx_node_id.is_empty() {
            self.ctx_node_id.clone()
        } else {
            self.current_request_id.clone()
        };
        if !target.is_empty() {
            self.delete_node(&target).await;
        }
    }

    #[callback]
    async fn on_dlg_input(&mut self, event: &Event) {
        self.dlg_input = event_text(event);
    }

    #[callback]
    async fn on_dlg_cancel(&mut self) {
        AppOverlay::NameDialog.hide();
    }

    #[callback]
    async fn on_dlg_confirm(&mut self) {
        let name = self.dlg_input.trim().to_string();
        if name.is_empty() {
            return;
        }
        let mode = self.dlg_mode.clone();
        let result = match mode.as_str() {
            "sub_folder" => repository::create_node(&self.dlg_parent_id, &name, "folder").await,
            "sub_request" => {
                let parent = self.dlg_parent_id.clone();
                repository::create_node(&parent, &name, "request").await
            }
            "rename" => repository::rename_node(&self.dlg_target_id, &name)
                .await
                .map(|_| self.dlg_target_id.clone()),
            _ => Ok(String::new()),
        };
        AppOverlay::NameDialog.hide();
        match result {
            Ok(id) => {
                self.refresh_tree().await;
                if mode.starts_with("sub_") && !id.is_empty() {
                    self.ctx_node_id = id.clone();
                    self.expand_nonce += 1;
                    self.tree_expanded_keys = expanded_keys_spec(&self.tree, self.expand_nonce);
                    if mode == "sub_request" {
                        self.open_request_tab(&id).await;
                    }
                }
                self.toast(format!("已保存：{name}"));
            }
            Err(e) => self.toast(format!("操作失败：{e}")),
        }
    }

    // ================= 请求编辑 =================
    #[callback]
    async fn on_method_change(&mut self, event: &Event) {
        self.method = event_text(event);
        self.mark_active_tab_dirty();
    }

    #[callback]
    async fn on_url_input(&mut self, event: &Event) {
        self.url = event_text(event);
        self.mark_active_tab_dirty();
    }

    #[callback]
    async fn on_body_type_change(&mut self, event: &Event) {
        self.body_type = event_text(event);
        self.mark_active_tab_dirty();
    }

    #[callback]
    async fn on_body_input(&mut self, event: &Event) {
        self.body = event_text(event);
        self.mark_active_tab_dirty();
    }

    // ---- form-data 字段（文本 / 文件上传） ----
    fn form_index_by_event(&self, event: &Event) -> Option<usize> {
        if let Some(id) = &event.repeater_item_key
            && let Some(idx) = self.form_fields.iter().position(|f| &f.id == id)
        {
            return Some(idx);
        }
        event
            .repeater_item_index
            .filter(|&i| i < self.form_fields.len())
    }

    #[callback]
    async fn on_form_toggle(&mut self, event: &Event) {
        let checked = event.value.as_ref().and_then(|v| v.as_bool()).unwrap_or(false);
        if let Some(idx) = self.form_index_by_event(event) {
            self.form_fields[idx].enabled = if checked { 1 } else { 0 };
        }
        self.mark_active_tab_dirty();
    }

    #[callback]
    async fn on_form_key_input(&mut self, event: &Event) {
        if let Some(idx) = self.form_index_by_event(event) {
            self.form_fields[idx].k = event_text(event);
        }
        self.mark_active_tab_dirty();
    }

    #[callback]
    async fn on_form_value_input(&mut self, event: &Event) {
        if let Some(idx) = self.form_index_by_event(event) {
            self.form_fields[idx].v = event_text(event);
            repository::normalize_form_fields(&mut self.form_fields);
        }
        self.mark_active_tab_dirty();
    }

    #[callback]
    async fn on_form_kind_toggle(&mut self, event: &Event) {
        if let Some(idx) = self.form_index_by_event(event) {
            self.form_fields[idx].kind = if self.form_fields[idx].kind == "file" {
                "text".into()
            } else {
                "file".into()
            };
            repository::normalize_form_fields(&mut self.form_fields);
        }
        self.mark_active_tab_dirty();
    }

    #[callback]
    async fn on_form_pick_file(&mut self, event: &Event) {
        let Some(idx) = self.form_index_by_event(event) else {
            return;
        };
        // `old_value` 可指定预设路径（用于自动化点测）；正常点击时打开系统文件选择框
        let preset = event
            .old_value
            .as_ref()
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let path = if !preset.trim().is_empty() {
            preset
        } else {
            let Some(p) = platform::pick_open("选择上传文件", &[("所有文件", &["*"])]).await else {
                return;
            };
            p
        };
        let filename = std::path::Path::new(&path)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let field = &mut self.form_fields[idx];
        field.kind = "file".into();
        field.v = path;
        field.file_name = filename;
        repository::normalize_form_fields(&mut self.form_fields);
        self.mark_active_tab_dirty();
        self.toast(format!("已选择上传文件：{}", self.form_fields[idx].display));
    }

    #[callback]
    async fn on_form_add(&mut self) {
        self.form_fields.push(blank_form_field());
        self.mark_active_tab_dirty();
    }

    #[callback]
    async fn on_form_remove(&mut self, event: &Event) {
        if let Some(idx) = self.form_index_by_event(event) {
            self.form_fields.remove(idx);
        }
        repository::normalize_form_fields(&mut self.form_fields);
        self.mark_active_tab_dirty();
    }

    #[callback]
    async fn on_auth_type_change(&mut self, event: &Event) {
        self.auth_type = event_text(event);
        self.refresh_auth_hint();
        self.mark_active_tab_dirty();
    }

    #[callback]
    async fn on_auth_value_input(&mut self, event: &Event) {
        self.auth_value = event_text(event);
        self.refresh_auth_hint();
        self.mark_active_tab_dirty();
    }

    // ---- Params ----
    #[callback]
    async fn on_param_key_input(&mut self, event: &Event) {
        Self::update_kv_by_event(&mut self.params, event, "k", event_text(event));
        self.mark_active_tab_dirty();
    }
    #[callback]
    async fn on_param_value_input(&mut self, event: &Event) {
        Self::update_kv_by_event(&mut self.params, event, "v", event_text(event));
        self.mark_active_tab_dirty();
    }
    #[callback]
    async fn on_param_toggle(&mut self, event: &Event) {
        let checked = event.value.as_ref().and_then(|v| v.as_bool()).unwrap_or(false);
        if let Some(id) = &event.repeater_item_key
            && let Some(item) = self.params.iter_mut().find(|i| &i.id == id)
        {
            item.enabled = if checked { 1 } else { 0 };
        }
        self.mark_active_tab_dirty();
        self.refresh_subtab_counts();
    }
    #[callback]
    async fn on_param_add(&mut self) {
        self.params.push(blank_kv());
        self.mark_active_tab_dirty();
        self.refresh_subtab_counts();
    }
    #[callback]
    async fn on_param_remove(&mut self, event: &Event) {
        Self::remove_kv_by_event(&mut self.params, event);
        self.mark_active_tab_dirty();
        self.refresh_subtab_counts();
    }

    // ---- Headers ----
    #[callback]
    async fn on_header_key_input(&mut self, event: &Event) {
        Self::update_kv_by_event(&mut self.headers, event, "k", event_text(event));
        self.mark_active_tab_dirty();
    }
    #[callback]
    async fn on_header_value_input(&mut self, event: &Event) {
        Self::update_kv_by_event(&mut self.headers, event, "v", event_text(event));
        self.mark_active_tab_dirty();
    }
    #[callback]
    async fn on_header_toggle(&mut self, event: &Event) {
        let checked = event.value.as_ref().and_then(|v| v.as_bool()).unwrap_or(false);
        if let Some(id) = &event.repeater_item_key
            && let Some(item) = self.headers.iter_mut().find(|i| &i.id == id)
        {
            item.enabled = if checked { 1 } else { 0 };
        }
        self.mark_active_tab_dirty();
        self.refresh_subtab_counts();
    }
    #[callback]
    async fn on_header_add(&mut self) {
        self.headers.push(blank_kv());
        self.mark_active_tab_dirty();
        self.refresh_subtab_counts();
    }
    #[callback]
    async fn on_header_remove(&mut self, event: &Event) {
        Self::remove_kv_by_event(&mut self.headers, event);
        self.mark_active_tab_dirty();
        self.refresh_subtab_counts();
    }

    // ---- 环境变量 ----
    #[callback]
    async fn on_env_key_input(&mut self, event: &Event) {
        Self::update_kv_by_event(&mut self.env_vars, event, "k", event_text(event));
        self.refresh_auth_hint();
        self.mark_active_tab_dirty();
    }
    #[callback]
    async fn on_env_value_input(&mut self, event: &Event) {
        Self::update_kv_by_event(&mut self.env_vars, event, "v", event_text(event));
        self.refresh_auth_hint();
        self.mark_active_tab_dirty();
    }
    #[callback]
    async fn on_env_toggle(&mut self, event: &Event) {
        let checked = event.value.as_ref().and_then(|v| v.as_bool()).unwrap_or(false);
        if let Some(id) = &event.repeater_item_key
            && let Some(item) = self.env_vars.iter_mut().find(|i| &i.id == id)
        {
            item.enabled = if checked { 1 } else { 0 };
        }
        self.refresh_auth_hint();
        self.mark_active_tab_dirty();
    }
    #[callback]
    async fn on_env_add(&mut self) {
        self.env_vars.push(blank_kv());
        self.refresh_auth_hint();
        self.mark_active_tab_dirty();
    }
    #[callback]
    async fn on_env_remove(&mut self, event: &Event) {
        Self::remove_kv_by_event(&mut self.env_vars, event);
        self.refresh_auth_hint();
        self.mark_active_tab_dirty();
    }

    // ================= 保存 / 发送 / 历史 =================
    #[callback]
    async fn on_save_request(&mut self) {
        self.save_current_request().await;
    }

    /// 把当前编辑器内容保存到本地 SQLite；返回是否成功，供右键「关闭保存」等流程把关。
    async fn save_current_request(&mut self) -> bool {
        if let Err(e) = repository::save_env_vars(&self.env_vars).await {
            tracing::warn!("[Env] 保存失败: {e}");
        }
        let id = if self.current_request_id.is_empty() {
            let parent = self.target_folder_id();
            match repository::create_node(&parent, "新请求", "request").await {
                Ok(new_id) => {
                    self.current_request_id = new_id.clone();
                    self.ctx_node_id = new_id.clone();
                    self.active_tab_key = new_id.clone();
                    self.refresh_tree().await;
                    new_id
                }
                Err(e) => {
                    self.toast(format!("创建请求失败: {e}"));
                    return false;
                }
            }
        } else {
            self.current_request_id.clone()
        };

        let now = repository::now_str();
        let req = ApiRequestEntity {
            id: Some(id.clone()),
            name: None, // 不覆盖集合树里的名称
            method: Some(self.method.clone()),
            url: Some(self.url.clone()),
            params_json: Some(repository::to_kv_json(&self.params)),
            headers_json: Some(repository::to_kv_json(&self.headers)),
            body_type: Some(self.body_type.clone()),
            body: Some(self.body.clone()),
            form_data_json: Some(repository::to_form_json(&self.form_fields)),
            auth_type: Some(self.auth_type.clone()),
            auth_value: Some(self.auth_value.clone()),
            created_at: Some(now.clone()),
            updated_at: Some(now),
        };
        // update_by_key 只更新非 None 字段；name=None 会保留库中名称
        match repository::save_request(&req).await {
            Ok(_) => {
                self.clear_active_tab_dirty();
                self.toast(format!("已保存到本地 SQLite（{} {}）", self.method, self.url));
                true
            }
            Err(e) => {
                self.toast(format!("保存失败: {e}"));
                false
            }
        }
    }

    #[callback]
    async fn on_send(&mut self) {
        if let Err(e) = repository::save_env_vars(&self.env_vars).await {
            tracing::warn!("[Env] 保存失败: {e}");
        }
        let spec = self.current_spec();
        let env = self.env_vars.clone();
        let resp = http_client::execute(&spec, &env).await;
        let note = format!("{} {}", spec.method, spec.url);

        // 写历史
        let name = self
            .node_map
            .get(&spec.id)
            .and_then(|n| n.name.clone())
            .unwrap_or_else(|| "临时请求".into());
        let history = ApiHistoryEntity {
            id: Some(repository::new_id()),
            request_id: Some(spec.id.clone()),
            name: Some(name),
            method: Some(spec.method.clone()),
            url: Some(spec.url.clone()),
            status_code: Some(resp.status_code),
            duration_ms: Some(resp.duration_ms),
            size_bytes: Some(resp.size_bytes),
            // 二进制响应不把提示文案写入历史，避免恢复历史时误当作正文
            response_body: Some(if resp.is_binary { String::new() } else { resp.body.clone() }),
            response_headers: Some(resp.headers.clone()),
            error: Some(resp.error.clone()),
            created_at: Some(repository::now_str()),
        };
        if let Err(e) = repository::save_history(&history).await {
            tracing::warn!("[History] 写入失败: {e}");
        }
        self.apply_response(resp, note);
        if !self.data_status.is_empty() {
            self.toast(format!("{} · {}", self.status_label, self.meta_text));
        }
        self.refresh_history().await;
    }

    #[callback]
    async fn on_history_click(&mut self, index: usize, _item_value: value::ItemValue<HistoryRow>) {
        self.restore_history(index).await;
    }

    #[callback]
    async fn on_history_card_click(&mut self, event: &Event) {
        if let Some(key) = &event.repeater_item_key
            && let Some(pos) = self.current_history.iter().position(|h| h.id.as_deref() == Some(key.as_str()))
        {
            self.restore_history(pos).await;
        }
    }

    async fn restore_history(&mut self, index: usize) {
        let Some(h) = self.current_history.get(index).cloned() else {
            return;
        };
        let resp = ResponseData {
            status_code: h.status_code.unwrap_or(0),
            status_text: String::new(),
            duration_ms: h.duration_ms.unwrap_or(0),
            size_bytes: h.size_bytes.unwrap_or(0),
            headers: h.response_headers.clone().unwrap_or_default(),
            body: h.response_body.clone().unwrap_or_default(),
            raw_body: h.response_body.clone().unwrap_or_default(),
            raw_bytes: Vec::new(),
            suggest_filename: String::new(),
            content_type: String::new(),
            is_binary: false,
            error: h.error.clone().unwrap_or_default(),
        };
        let note = format!("历史记录 · {} {}", h.method.clone().unwrap_or_default(), h.url.clone().unwrap_or_default());
        self.apply_response(resp, note);
        if let Some(req_id) = h.request_id.as_deref()
            && !req_id.is_empty()
        {
            self.load_request_to_editor(req_id).await;
        }
    }

    #[callback]
    async fn on_clear_history(&mut self) {
        match repository::clear_history().await {
            Ok(_) => {
                self.refresh_history().await;
                self.toast("历史记录已清空");
            }
            Err(e) => self.toast(format!("清空历史失败: {e}")),
        }
    }

    async fn delete_node(&mut self, id: &str) {
        if let Err(e) = repository::delete_node_cascade(id).await {
            self.toast(format!("删除失败: {e}"));
            return;
        }
        self.open_tabs.retain(|t| t.key != id);
        self.mark_dirty("open_tabs");
        if self.active_tab_key == id {
            self.active_tab_key = self.open_tabs.last().map(|t| t.key.clone()).unwrap_or_default();
        }
        self.sync_active_tab_index();
        if id == self.current_request_id {
            self.current_request_id.clear();
            self.response_body.clear();
            self.response_headers.clear();
            self.response_raw.clear();
            self.is_binary_response = 0;
            self.current_response = ResponseData::default();
            self.status_label.clear();
            self.data_status.clear();
            self.meta_text.clear();
            if !self.active_tab_key.is_empty() {
                let next = self.active_tab_key.clone();
                self.load_request_to_editor(&next).await;
            }
        }
        self.ctx_node_id.clear();
        self.refresh_tree().await;
        self.toast("已删除节点及其子项");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str, parent: &str, name: &str, node_type: &str, sort_order: i32) -> ApiNodeEntity {
        ApiNodeEntity {
            id: Some(id.into()),
            parent_id: Some(parent.into()),
            name: Some(name.into()),
            node_type: Some(node_type.into()),
            sort_order: Some(sort_order),
            created_at: None,
            updated_at: None,
        }
    }

    #[test]
    fn folder_row_hides_method_badge_and_uses_single_gap() {
        let nodes = vec![
            node("f1", "", "用户中心", "folder", 0),
            node("r1", "f1", "登录", "request", 1),
        ];
        let mut methods = HashMap::new();
        methods.insert("r1".into(), "POST".into());
        let tree = build_tree(&nodes, "", &methods, "");
        assert_eq!(tree.len(), 1);

        let folder = &tree[0];
        assert_eq!(folder.icon_width, 16);
        assert_eq!(folder.method_width, 0);
        assert_eq!(folder.method_hidden, "true");
        assert_eq!(folder.row_space, 4);

        let req = &folder.children[0];
        assert_eq!(req.method_width, 40);
        assert_eq!(req.method_hidden, "false");
        assert_eq!(req.row_space, 4);
    }
}
