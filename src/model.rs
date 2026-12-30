//! 视图数据模型（供 `.ui` 的 `{{}}` / `$field` 绑定使用）。
//!
//! 颜色一律输出语义 token 名或状态码，不按皮肤拼接十六进制；
//! 样式映射全部落在 `assets/ui/common/skin_styles.ui` 与 `Tree` 行模板。

use huiyu_gui::huiyu_gui_macros::FieldAccessor;

/// 集合树节点（多级文件夹 + 请求）；字段直接喂给 Tree 的行模板。
#[derive(Clone, Debug, Default, FieldAccessor)]
pub struct TreeNode {
    #[key]
    pub key: String,
    /// 显示名（纯名称，图标与方法标签由行模板绘制）
    pub name: String,
    /// 文件夹行图标资源路径；请求行为空字符串（不自动绘图，配合 `auto-icon: false`）
    pub icon: String,
    /// 文件夹图标宽度 16px；请求行 0px（行模板尺寸按行插值）
    pub icon_width: i32,
    /// HTTP 方法文字；文件夹为空
    pub method: String,
    /// 方法徽标前景 token（如 `var(--m-get)`）；文件夹为 `transparent`
    pub method_color: String,
    /// 方法徽标底色 token（如 `var(--m-get-bg)`）；文件夹为 `transparent`
    pub method_bg: String,
    /// 方法徽标宽度 40px；文件夹 0px（不预留 GET/POST 胶囊宽度）
    pub method_width: i32,
    /// 方法徽标是否隐藏（文件夹行为 true，避免 0 宽 Label 仍占一份 HLayout 间距）
    pub method_hidden: String,
    /// 行模板 HLayout 间距：4px（图标与名称之间只留一份 gap）
    pub row_space: i32,
    /// 行尾「⋯」操作按钮是否隐藏（仅当前激活请求显示，对齐原型）
    pub more_hidden: String,
    /// 行底色（激活请求 var(--primary-light)，其余 transparent）
    pub row_bg: String,
    /// 行名称文字色（激活请求 var(--primary)，其余 var(--text)）
    pub name_color: String,
    /// 行名称字重（激活请求 550，其余 400）
    pub name_weight: String,
    pub children: Vec<TreeNode>,
}

/// 顶部打开的请求标签（经 `Tab { pages: {{open_tabs}} }` 声明式驱动 `TabItemLayout` + 逐页 `header_vars`）。
#[derive(Clone, Debug, Default, FieldAccessor)]
pub struct ReqTabItem {
    #[key]
    pub key: String,
    pub method: String,
    pub title: String,
    /// 方法徽标前景 token（如 `var(--m-get)`）
    pub method_color: String,
    /// 方法徽标底色 token（如 `var(--m-get-bg)`）
    pub method_bg: String,
    /// 未保存标记（0/1），驱动页签 dirty 圆点（`hidden: {{dirty == 0}}`）
    pub dirty: i32,
}

/// 历史记录卡片行（语义状态码由 Style 属性选择器着色）。
#[derive(Clone, Debug, Default, FieldAccessor)]
pub struct HistoryCard {
    #[key]
    pub key: String,
    pub method: String,
    pub url: String,
    pub status: String,
    /// 语义状态：`ok` / `warn` / `err`，由 Style `[data-status=...]` 选择器着色
    pub data_status: String,
    pub duration: String,
    pub time: String,
}

/// 键值对行（Params / Headers / 环境变量）。
#[derive(Clone, Debug, Default, FieldAccessor, serde::Serialize, serde::Deserialize)]
pub struct KVItem {
    #[key]
    #[serde(default)]
    pub id: String,
    /// 0/1 启用状态；Repeater 复选框以 `{{enabled == 1}}` 绑定
    pub enabled: i32,
    pub k: String,
    pub v: String,
}

fn default_field_text() -> String {
    "text".into()
}

/// `multipart/form-data` 字段行：支持文本值与本地文件两种类型。
#[derive(Clone, Debug, Default, FieldAccessor, serde::Serialize, serde::Deserialize)]
pub struct FormField {
    #[key]
    #[serde(default)]
    pub id: String,
    pub enabled: i32,
    pub k: String,
    /// 文本值或本地文件绝对路径（支持 `{{变量名}}`）
    pub v: String,
    /// "text" | "file"
    #[serde(default = "default_field_text")]
    pub kind: String,
    /// 上传时使用的原始文件名（为空则取路径末段）
    #[serde(default)]
    pub file_name: String,
    /// 值列展示文案：文本内容或文件名，供 Repeater 模板绑定
    #[serde(default)]
    pub display: String,
    /// 值列占位提示：文件字段为「选择文件…」，文本字段为「字段值」
    #[serde(default)]
    pub value_hint: String,
    /// 类型切换按钮文案：「文本」/「文件」
    #[serde(default)]
    pub kind_label: String,
}

/// 历史记录行（保留供可见性订阅与兼容）。
#[derive(Clone, Debug, Default, FieldAccessor)]
pub struct HistoryRow {
    #[key]
    pub key: String,
    pub time: String,
    pub method: String,
    pub status: String,
    pub url: String,
    pub duration: String,
}

/// 皮肤选择条项（选中环宽度由 Style `[selected=true]` 驱动）。
#[derive(Clone, Debug, Default, FieldAccessor)]
pub struct SkinItem {
    #[key]
    pub key: String,
    pub label: String,
    pub bg: String,
    pub selected: bool,
}

/// 一次请求的完整输入。
#[derive(Clone, Debug, Default)]
pub struct RequestSpec {
    pub id: String,
    pub name: String,
    pub method: String,
    pub url: String,
    pub params: Vec<KVItem>,
    pub headers: Vec<KVItem>,
    /// `body_type == "form-data"` 时使用的表单字段（文本 / 文件）
    pub form_fields: Vec<FormField>,
    pub body_type: String,
    pub body: String,
    pub auth_type: String,
    pub auth_value: String,
}

/// 一次请求的响应结果。
#[derive(Clone, Debug, Default)]
pub struct ResponseData {
    pub status_code: i32,
    pub status_text: String,
    pub duration_ms: i64,
    pub size_bytes: i64,
    pub headers: String,
    /// 美化后的 JSON 正文（用于默认展示）
    pub body: String,
    /// 原始未格式化正文（用于「原始 / 美化」切换；二进制响应为可读提示）
    pub raw_body: String,
    /// 原始响应字节（下载时保真写出；从历史记录恢复时为空，降级用 raw_body 的 UTF-8 字节）
    pub raw_bytes: Vec<u8>,
    /// 建议下载文件名（Content-Disposition > URL 末段 > MIME 推断）
    pub suggest_filename: String,
    /// 响应 Content-Type（不含 charset 等参数）
    pub content_type: String,
    /// 是否为二进制响应（不展示乱码，提示下载保存）
    pub is_binary: bool,
    pub error: String,
}

impl ResponseData {
    pub fn status_label(&self) -> String {
        if !self.error.is_empty() {
            return "ERROR".into();
        }
        if self.status_code > 0 {
            format!("{} {}", self.status_code, self.status_text)
        } else {
            "—".into()
        }
    }

    /// 语义状态枚举，供 Style `[data-status=...]` 着色。
    pub fn data_status(&self) -> &'static str {
        if !self.error.is_empty() || self.status_code == 0 {
            return "err";
        }
        if (200..300).contains(&self.status_code) {
            "ok"
        } else if (300..400).contains(&self.status_code) {
            "warn"
        } else {
            "err"
        }
    }

    pub fn size_label(&self) -> String {
        if self.size_bytes < 1024 {
            format!("{} B", self.size_bytes)
        } else if self.size_bytes < 1024 * 1024 {
            format!("{:.1} KB", self.size_bytes as f64 / 1024.0)
        } else {
            format!("{:.2} MB", self.size_bytes as f64 / (1024.0 * 1024.0))
        }
    }
}
