//! 请求集合导入/导出与 Markdown 接口文档手册生成。
//!
//! 存储格式采用人类可读的 UTF-8 JSON：文件夹与请求以嵌套 `items` 表达，
//! 参数/请求头/环境变量使用 `enabled` / `key` / `value` 三字段，便于手工阅读与二次编辑。
//!
//! 示例：
//! ```json
//! {
//!   "format": "huiyu-api-collection",
//!   "version": 1,
//!   "name": "电商服务平台",
//!   "variables": [{ "enabled": true, "key": "baseUrl", "value": "https://api.example.com" }],
//!   "items": [
//!     {
//!       "type": "folder",
//!       "name": "认证与登录",
//!       "children": [
//!         {
//!           "type": "request",
//!           "name": "获取短信验证码",
//!           "method": "POST",
//!           "url": "{{baseUrl}}/api/auth/sms-code",
//!           "params": [{ "enabled": true, "key": "scene", "value": "login" }],
//!           "headers": [{ "enabled": true, "key": "Content-Type", "value": "application/json" }],
//!           "body_type": "none",
//!           "body": "",
//!           "form_data": [{ "enabled": true, "key": "avatar", "value": "C:/tmp/avatar.png", "kind": "file", "file_name": "avatar.png" }],
//!           "auth_type": "none",
//!           "auth_value": ""
//!         }
//!       ]
//!     }
//!   ]
//! }
//! ```

use serde::{Deserialize, Serialize};

use crate::model::{FormField, KVItem};

pub const FORMAT_ID: &str = "huiyu-api-collection";
pub const FORMAT_VERSION: u32 = 1;
const MAX_DEPTH: usize = 32;

fn default_true() -> bool {
    true
}
fn default_method() -> String {
    "GET".into()
}
fn default_none() -> String {
    "none".into()
}
fn default_field_text() -> String {
    "text".into()
}
fn default_format() -> String {
    FORMAT_ID.into()
}
fn default_version() -> u32 {
    FORMAT_VERSION
}

/// 键值对（导出/导入格式）：比数据库里的 `enabled: 0/1` 更直观。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ExportKV {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub value: String,
}

impl From<&KVItem> for ExportKV {
    fn from(kv: &KVItem) -> Self {
        Self {
            enabled: kv.enabled != 0,
            key: kv.k.clone(),
            value: kv.v.clone(),
        }
    }
}

impl From<&ExportKV> for KVItem {
    fn from(kv: &ExportKV) -> Self {
        Self {
            id: String::new(),
            enabled: if kv.enabled { 1 } else { 0 },
            k: kv.key.clone(),
            v: kv.value.clone(),
        }
    }
}

/// form-data 字段（导出/导入格式）：`kind` 为 `text` 或 `file`。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ExportFormField {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub value: String,
    #[serde(default = "default_field_text")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub file_name: String,
}

impl From<&FormField> for ExportFormField {
    fn from(f: &FormField) -> Self {
        Self {
            enabled: f.enabled != 0,
            key: f.k.clone(),
            value: f.v.clone(),
            kind: if f.kind == "file" { "file".into() } else { "text".into() },
            file_name: f.file_name.clone(),
        }
    }
}

impl From<&ExportFormField> for FormField {
    fn from(f: &ExportFormField) -> Self {
        Self {
            id: String::new(),
            enabled: if f.enabled { 1 } else { 0 },
            k: f.key.clone(),
            v: f.value.clone(),
            kind: if f.kind == "file" { "file".into() } else { "text".into() },
            file_name: f.file_name.clone(),
            ..Default::default()
        }
    }
}

/// 集合树节点（文件夹或请求），以 `type` 字段区分。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ExportItem {
    Folder {
        name: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        children: Vec<ExportItem>,
    },
    Request {
        name: String,
        #[serde(default = "default_method")]
        method: String,
        #[serde(default)]
        url: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        params: Vec<ExportKV>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        headers: Vec<ExportKV>,
        #[serde(default = "default_none")]
        body_type: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        body: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        form_data: Vec<ExportFormField>,
        #[serde(default = "default_none")]
        auth_type: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        auth_value: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        description: String,
    },
}

impl ExportItem {
    pub fn name(&self) -> &str {
        match self {
            ExportItem::Folder { name, .. } | ExportItem::Request { name, .. } => name,
        }
    }

    pub fn is_folder(&self) -> bool {
        matches!(self, ExportItem::Folder { .. })
    }

    pub fn children(&self) -> &[ExportItem] {
        match self {
            ExportItem::Folder { children, .. } => children,
            ExportItem::Request { .. } => &[],
        }
    }

    /// 统计子树中的文件夹与请求数量。
    pub fn stats(&self) -> (usize, usize) {
        match self {
            ExportItem::Folder { children, .. } => {
                let mut folders = 1;
                let mut requests = 0;
                for c in children {
                    let (f, r) = c.stats();
                    folders += f;
                    requests += r;
                }
                (folders, requests)
            }
            ExportItem::Request { .. } => (0, 1),
        }
    }
}

/// 可导入/导出的请求集合文件。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CollectionFile {
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exported_at: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<ExportKV>,
    #[serde(default)]
    pub items: Vec<ExportItem>,
}

impl Default for CollectionFile {
    fn default() -> Self {
        Self {
            format: FORMAT_ID.into(),
            version: FORMAT_VERSION,
            name: None,
            exported_at: None,
            variables: Vec::new(),
            items: Vec::new(),
        }
    }
}

impl CollectionFile {
    pub fn stats(&self) -> (usize, usize) {
        let mut folders = 0;
        let mut requests = 0;
        for item in &self.items {
            let (f, r) = item.stats();
            folders += f;
            requests += r;
        }
        (folders, requests)
    }
}

/// 序列化为缩进 JSON（UTF-8）。
pub fn to_json(file: &CollectionFile) -> Result<String, String> {
    serde_json::to_string_pretty(file).map_err(|e| format!("序列化集合失败：{e}"))
}

/// 解析导入的 JSON；给出可读的中文错误原因。
pub fn parse_collection(text: &str) -> Result<CollectionFile, String> {
    let file: CollectionFile = serde_json::from_str(text)
        .map_err(|e| format!("JSON 解析失败（请确认是本工具导出的集合文件）：{e}"))?;
    if !file.format.is_empty() && file.format != FORMAT_ID {
        return Err(format!(
            "集合格式不匹配：期望 {FORMAT_ID}，实际为 {}",
            file.format
        ));
    }
    if file.version > FORMAT_VERSION {
        return Err(format!(
            "集合版本 {} 高于当前支持的版本 {FORMAT_VERSION}，请升级工具后再导入",
            file.version
        ));
    }
    for item in &file.items {
        check_depth(item, 1)?;
    }
    Ok(file)
}

fn check_depth(item: &ExportItem, depth: usize) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err(format!("集合层级超过 {MAX_DEPTH} 层，可能存在循环或异常数据"));
    }
    for child in item.children() {
        check_depth(child, depth + 1)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Markdown 接口文档手册
// ---------------------------------------------------------------------------

fn md_cell(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace("\r\n", " ")
        .replace('\n', " ")
        .replace('\r', " ")
        .trim()
        .to_string()
}

fn md_code_block(content: &str, lang: &str) -> String {
    let mut fence = "```".to_string();
    while content.contains(&fence) {
        fence.push('`');
    }
    let body = if content.ends_with('\n') {
        content.to_string()
    } else {
        format!("{content}\n")
    };
    format!("{fence}{lang}\n{body}{fence}\n")
}

fn curl_example(req: &ExportItem) -> Option<String> {
    let ExportItem::Request {
        method,
        url,
        params,
        headers,
        body_type,
        body,
        form_data,
        auth_type,
        auth_value,
        ..
    } = req
    else {
        return None;
    };
    if url.trim().is_empty() {
        return None;
    }
    let mut lines = vec![format!("curl -X {method} \"{}\"", url.trim())];
    for h in headers.iter().filter(|h| h.enabled && !h.key.trim().is_empty()) {
        lines.push(format!(
            "  -H \"{}: {}\"",
            h.key.trim().replace('"', "\\\""),
            h.value.replace('"', "\\\"")
        ));
    }
    if auth_type == "bearer" && !auth_value.trim().is_empty() {
        lines.push(format!(
            "  -H \"Authorization: Bearer {}\"",
            auth_value.trim().replace('"', "\\\"")
        ));
    }
    if body_type == "form-data" {
        for f in form_data.iter().filter(|f| f.enabled && !f.key.trim().is_empty()) {
            let val = if f.kind == "file" {
                let name = if f.file_name.trim().is_empty() {
                    f.value.trim().to_string()
                } else {
                    f.file_name.clone()
                };
                format!("@{}", name.replace('"', "\\\""))
            } else {
                f.value.replace('"', "\\\"")
            };
            lines.push(format!("  -F \"{}={}\"", f.key.trim(), val));
        }
    } else if body_type != "none" && !body.trim().is_empty() {
        lines.push(format!("  -d '{}'", body.trim().replace('\'', "'\\''")));
    }
    // Query 参数已写在 URL 中时无需重复追加；此处只做易读的命令预览。
    let _ = params;
    Some(format!("{}\n", lines.join(" \\\n")))
}

/// 生成 Markdown 接口文档手册：按目录路径分组、含目录导航、参数表、请求体与 cURL 示例。
pub fn render_markdown(file: &CollectionFile) -> String {
    let (folders, requests) = file.stats();
    let title = file
        .name
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Huiyu API Tool 接口文档手册");

    let mut out = String::new();
    out.push_str(&format!("# {title}\n\n"));
    out.push_str(&format!(
        "> 由 Huiyu API Tool 导出 · {} · {} 个文件夹 · {} 个接口\n\n",
        file.exported_at.as_deref().unwrap_or("-"),
        folders,
        requests
    ));

    if !file.variables.is_empty() {
        out.push_str("## 环境变量\n\n");
        out.push_str("| 启用 | 变量名 | 值 |\n| --- | --- | --- |\n");
        for v in &file.variables {
            out.push_str(&format!(
                "| {} | `{}` | `{}` |\n",
                if v.enabled { "是" } else { "否" },
                md_cell(&v.key),
                md_cell(&v.value)
            ));
        }
        out.push('\n');
    }

    // 按目录路径归组，保持深度优先顺序
    let mut groups: Vec<(String, Vec<&ExportItem>)> = Vec::new();
    collect_groups(&file.items, "", &mut groups);

    if requests > 0 {
        out.push_str("## 接口目录\n\n");
        let mut index = 1;
        for (path, items) in &groups {
            let req_count = items.len();
            out.push_str(&format!("- **{}**（{} 个接口）\n", md_cell(path), req_count));
            for req in items {
                let (method, name) = match req {
                    ExportItem::Request { method, name, .. } => (method.as_str(), name.as_str()),
                    ExportItem::Folder { .. } => unreachable!(),
                };
                out.push_str(&format!(
                    "  - [{method} {name}](#api-{index})\n"
                ));
                index += 1;
            }
        }
        out.push('\n');
    }

    let mut index = 1;
    for (path, items) in &groups {
        out.push_str(&format!("## {}\n\n", md_cell(path)));
        for req in items {
            out.push_str(&format!("<a id=\"api-{index}\"></a>\n\n"));
            index += 1;
            render_request(req, &mut out);
        }
    }

    if requests == 0 {
        out.push_str("_当前集合中没有请求接口。_\n");
    }
    out
}

fn collect_groups<'a>(
    items: &'a [ExportItem],
    prefix: &str,
    out: &mut Vec<(String, Vec<&'a ExportItem>)>,
) {
    let mut local: Vec<&'a ExportItem> = Vec::new();
    for item in items {
        match item {
            ExportItem::Folder { name, children } => {
                let path = if prefix.is_empty() {
                    name.clone()
                } else {
                    format!("{prefix} / {name}")
                };
                collect_groups(children, &path, out);
            }
            ExportItem::Request { .. } => local.push(item),
        }
    }
    if !local.is_empty() {
        out.push((
            if prefix.is_empty() {
                "根目录".to_string()
            } else {
                prefix.to_string()
            },
            local,
        ));
    }
}

fn render_request(req: &ExportItem, out: &mut String) {
    let ExportItem::Request {
        name,
        method,
        url,
        params,
        headers,
        body_type,
        body,
        form_data,
        auth_type,
        auth_value,
        description,
    } = req
    else {
        return;
    };

    out.push_str(&format!("### `{method}` {}\n\n", md_cell(name)));
    if !description.trim().is_empty() {
        out.push_str(&format!("{}\n\n", description.trim()));
    }
    out.push_str(&format!("- **请求地址**：`{}`\n", url.trim()));
    let auth = match auth_type.as_str() {
        "bearer" if !auth_value.trim().is_empty() => format!("Bearer Token（`{}`）", md_cell(auth_value)),
        "bearer" => "Bearer Token（未填写 Token）".into(),
        _ => "无认证".into(),
    };
    out.push_str(&format!("- **认证方式**：{auth}\n\n"));

    out.push_str("#### Query 参数\n\n");
    if params.is_empty() {
        out.push_str("_无_\n\n");
    } else {
        out.push_str("| 启用 | 参数名 | 示例值 |\n| --- | --- | --- |\n");
        for kv in params {
            out.push_str(&format!(
                "| {} | `{}` | `{}` |\n",
                if kv.enabled { "是" } else { "否" },
                md_cell(&kv.key),
                md_cell(&kv.value)
            ));
        }
        out.push('\n');
    }

    out.push_str("#### 请求头\n\n");
    if headers.is_empty() {
        out.push_str("_无_\n\n");
    } else {
        out.push_str("| 启用 | Header 名 | 示例值 |\n| --- | --- | --- |\n");
        for kv in headers {
            out.push_str(&format!(
                "| {} | `{}` | `{}` |\n",
                if kv.enabled { "是" } else { "否" },
                md_cell(&kv.key),
                md_cell(&kv.value)
            ));
        }
        out.push('\n');
    }

    if body_type == "form-data" {
        out.push_str("#### form-data 表单字段\n\n");
        if form_data.is_empty() {
            out.push_str("_无_\n\n");
        } else {
            out.push_str("| 启用 | 字段名 | 类型 | 值 / 文件 |\n| --- | --- | --- | --- |\n");
            for f in form_data {
                let val = if f.kind == "file" {
                    let name = if f.file_name.trim().is_empty() {
                        f.value.as_str()
                    } else {
                        f.file_name.as_str()
                    };
                    format!("文件：{}", md_cell(name))
                } else {
                    md_cell(&f.value)
                };
                out.push_str(&format!(
                    "| {} | `{}` | {} | {} |\n",
                    if f.enabled { "是" } else { "否" },
                    md_cell(&f.key),
                    if f.kind == "file" { "文件" } else { "文本" },
                    val
                ));
            }
            out.push('\n');
        }
    } else if body_type != "none" && !body.trim().is_empty() {
        out.push_str("#### 请求体\n\n");
        let lang = if body_type == "json" { "json" } else { "text" };
        out.push_str(&md_code_block(body, lang));
        out.push('\n');
    }

    if let Some(curl) = curl_example(req) {
        out.push_str("#### cURL 示例\n\n");
        out.push_str(&md_code_block(&curl, "bash"));
        out.push('\n');
    }
    out.push_str("---\n\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_roundtrip_keeps_nested_structure_and_readable_fields() {
        let file = CollectionFile {
            name: Some("电商服务平台".into()),
            variables: vec![ExportKV {
                enabled: true,
                key: "baseUrl".into(),
                value: "https://api.example.com".into(),
            }],
            items: vec![ExportItem::Folder {
                name: "认证与登录".into(),
                children: vec![ExportItem::Request {
                    name: "获取短信验证码".into(),
                    method: "POST".into(),
                    url: "{{baseUrl}}/api/auth/sms-code".into(),
                    params: vec![ExportKV {
                        enabled: true,
                        key: "scene".into(),
                        value: "login".into(),
                    }],
                    headers: vec![],
                    body_type: "none".into(),
                    body: String::new(),
                    form_data: vec![],
                    auth_type: "none".into(),
                    auth_value: String::new(),
                    description: String::new(),
                }],
            }],
            ..Default::default()
        };
        let json = to_json(&file).unwrap();
        assert!(json.contains("\"type\": \"folder\""));
        assert!(json.contains("\"type\": \"request\""));
        assert!(json.contains("\"enabled\": true"));
        let parsed = parse_collection(&json).unwrap();
        assert_eq!(parsed.stats(), (1, 1));
        assert_eq!(parsed.variables.len(), 1);
        let ExportItem::Folder { children, .. } = &parsed.items[0] else {
            panic!("应为文件夹");
        };
        let ExportItem::Request { method, url, params, .. } = &children[0] else {
            panic!("应为请求");
        };
        assert_eq!(method, "POST");
        assert_eq!(url, "{{baseUrl}}/api/auth/sms-code");
        assert_eq!(params[0].key, "scene");
    }

    #[test]
    fn parse_collection_rejects_wrong_format_and_version() {
        assert!(parse_collection("{}").is_ok(), "允许无 format 的朴素集合");
        assert!(parse_collection(r#"{"format":"other","version":1,"items":[]}"#).is_err());
        assert!(parse_collection(r#"{"format":"huiyu-api-collection","version":99,"items":[]}"#).is_err());
        assert!(parse_collection("not json").is_err());
    }

    #[test]
    fn markdown_manual_contains_toc_tables_and_escaped_cells() {
        let file = CollectionFile {
            name: Some("接口手册".into()),
            exported_at: Some("2026-12-30 12:00:00".into()),
            variables: vec![ExportKV {
                enabled: true,
                key: "baseUrl".into(),
                value: "http://localhost".into(),
            }],
            items: vec![ExportItem::Folder {
                name: "用户|中心".into(),
                children: vec![ExportItem::Request {
                    name: "登录".into(),
                    method: "POST".into(),
                    url: "{{baseUrl}}/login".into(),
                    params: vec![ExportKV {
                        enabled: false,
                        key: "a|b".into(),
                        value: "1".into(),
                    }],
                    headers: vec![ExportKV {
                        enabled: true,
                        key: "Content-Type".into(),
                        value: "application/json".into(),
                    }],
                    body_type: "json".into(),
                    body: "{\"phone\":\"138****8000\"}".into(),
                    form_data: vec![],
                    auth_type: "bearer".into(),
                    auth_value: "{{token}}".into(),
                    description: "登录说明".into(),
                }],
            }],
            ..Default::default()
        };
        let md = render_markdown(&file);
        assert!(md.starts_with("# 接口手册"));
        assert!(md.contains("## 环境变量"));
        assert!(md.contains("## 接口目录"));
        assert!(md.contains("用户\\|中心"));
        assert!(md.contains("`a\\|b`"));
        assert!(md.contains("<a id=\"api-1\"></a>"));
        assert!(md.contains("[POST 登录](#api-1)"));
        assert!(md.contains("| 启用 | 参数名 | 示例值 |"));
        assert!(md.contains("Bearer Token（`{{token}}`）"));
        assert!(md.contains("```json"));
        assert!(md.contains("curl -X POST"));
    }

    #[test]
    fn form_data_roundtrip_and_markdown_manual() {
        let file = CollectionFile {
            name: Some("上传接口".into()),
            items: vec![ExportItem::Request {
                name: "上传头像".into(),
                method: "POST".into(),
                url: "https://api.example.com/upload".into(),
                params: vec![],
                headers: vec![],
                body_type: "form-data".into(),
                body: String::new(),
                form_data: vec![
                    ExportFormField {
                        enabled: true,
                        key: "uid".into(),
                        value: "1001".into(),
                        kind: "text".into(),
                        file_name: String::new(),
                    },
                    ExportFormField {
                        enabled: true,
                        key: "avatar".into(),
                        value: "C:/tmp/avatar.png".into(),
                        kind: "file".into(),
                        file_name: "avatar.png".into(),
                    },
                ],
                auth_type: "none".into(),
                auth_value: String::new(),
                description: String::new(),
            }],
            ..Default::default()
        };
        let json = to_json(&file).unwrap();
        assert!(json.contains("\"kind\": \"file\""));
        let parsed = parse_collection(&json).unwrap();
        let md = render_markdown(&parsed);
        assert!(md.contains("#### form-data 表单字段"));
        assert!(md.contains("文件：avatar.png"));
        assert!(md.contains("-F \"avatar=@avatar.png\""));
        assert!(md.contains("-F \"uid=1001\""));
    }
}
