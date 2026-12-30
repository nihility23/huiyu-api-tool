//! 高层仓库：集合树 CRUD、级联删除、请求保存、历史与设置读写。

use huiyu_db_mapper::huiyu_db_mapper_core::query::query_wrapper::QueryWrapper;
use huiyu_db_mapper::huiyu_db_mapper_impl::query::base_mapper::BaseMapper;
use std::collections::HashMap;
use uuid::Uuid;

use crate::db::entities::{ApiHistoryEntity, ApiNodeEntity, ApiRequestEntity, AppSettingEntity};
use crate::db::mappers::{HistoryMapper, NodeMapper, RequestMapper, SchemaMapper, SettingMapper};
use crate::model::{FormField, KVItem};
use crate::transfer::{self, CollectionFile, ExportFormField, ExportItem, ExportKV, FORMAT_ID, FORMAT_VERSION};

pub fn now_str() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn new_id() -> String {
    Uuid::new_v4().simple().to_string()
}

/// 建表；首次运行时按 PDF 原型种入「电商服务平台」多级示例集合，便于开箱体验。
pub async fn init_schema() -> Result<(), String> {
    SchemaMapper::create_node_table().await.map_err(|e| e.to_string())?;
    SchemaMapper::create_request_table().await.map_err(|e| e.to_string())?;
    SchemaMapper::create_history_table().await.map_err(|e| e.to_string())?;
    SchemaMapper::create_setting_table().await.map_err(|e| e.to_string())?;
    // 旧库升级：补齐 form_data_json 列（列已存在时报错，忽略即可）
    let _ = SchemaMapper::add_form_data_column().await;

    let nodes = load_nodes().await?;
    if nodes.is_empty() {
        seed_demo().await?;
    }
    Ok(())
}

/// 按 PDF 原型首屏种入 12 个文件夹、11 个请求；`sort_order` 与深度优先展示顺序一致，
/// 保证首次打开的请求为「获取短信验证码」（POST `{{baseUrl}}/api/auth/sms-code`）。
async fn seed_demo() -> Result<(), String> {
    let t = now_str();
    let mut folder_ids: HashMap<&str, String> = HashMap::new();

    // (语义 key, 父文件夹 key, 名称, sort_order)
    let folders = [
        ("ecom", "", "电商服务平台", 0),
        ("user", "ecom", "用户中心", 1),
        ("auth", "user", "认证与登录", 2),
        ("profile", "user", "用户资料", 3),
        ("goods", "ecom", "商品与库存", 4),
        ("goods_mgr", "goods", "商品管理", 5),
        ("stock", "goods", "库存查询（三级目录）", 6),
        ("stock_snap", "stock", "实时快照", 7),
        ("pay", "ecom", "支付网关", 8),
        ("order", "pay", "订单服务", 9),
        ("refund", "pay", "退款服务", 10),
        ("tools", "ecom", "公共工具", 11),
    ];
    for (key, parent, name, sort_order) in folders {
        let id = new_id();
        let parent_id = folder_ids.get(parent).cloned().unwrap_or_default();
        let e = ApiNodeEntity {
            id: Some(id.clone()),
            parent_id: Some(parent_id),
            name: Some(name.into()),
            node_type: Some("folder".into()),
            sort_order: Some(sort_order),
            created_at: Some(t.clone()),
            updated_at: Some(t.clone()),
        };
        NodeMapper::insert(&mut e.clone()).await.map_err(|e| e.to_string())?;
        folder_ids.insert(key, id);
    }

    // (父文件夹 key, 名称, method, url, params_json, headers_json, body_type, body, sort_order)
    let reqs = [
        (
            "auth", "获取短信验证码", "POST", "{{baseUrl}}/api/auth/sms-code",
            r#"[{"id":"p_sms_scene","enabled":1,"k":"scene","v":"login"}]"#,
            r#"[{"id":"h_sms_ct","enabled":1,"k":"Content-Type","v":"application/json"}]"#,
            "none", "", 12,
        ),
        ("auth", "手机号登录", "POST", "{{baseUrl}}/api/auth/login", "[]", "[]", "json", "{\n  \"phone\": \"138****8000\",\n  \"code\": \"\"\n}", 13),
        ("profile", "查询用户详情", "GET", "{{baseUrl}}/api/users/profile", "[]", "[]", "none", "", 14),
        ("profile", "更新用户资料", "PUT", "{{baseUrl}}/api/users/profile", "[]", "[]", "json", "{\n  \"nickname\": \"\"\n}", 15),
        ("goods_mgr", "商品列表", "GET", "{{baseUrl}}/api/products", "[]", "[]", "none", "", 16),
        ("goods_mgr", "创建商品", "POST", "{{baseUrl}}/api/products", "[]", "[]", "json", "{\n  \"name\": \"\"\n}", 17),
        ("stock_snap", "查询 SKU 库存", "GET", "{{baseUrl}}/api/inventory/sku", "[]", "[]", "none", "", 18),
        ("order", "创建订单", "POST", "{{baseUrl}}/api/orders", "[]", "[]", "json", "{\n  \"skuId\": \"\"\n}", 19),
        ("order", "查询订单", "GET", "{{baseUrl}}/api/orders", "[]", "[]", "none", "", 20),
        ("refund", "申请退款", "POST", "{{baseUrl}}/api/refunds", "[]", "[]", "json", "{\n  \"orderId\": \"\"\n}", 21),
        ("tools", "健康检查", "GET", "{{baseUrl}}/api/health", "[]", "[]", "none", "", 22),
    ];
    for (parent, name, method, url, params_json, headers_json, body_type, body, sort_order) in reqs {
        let id = new_id();
        let parent_id = folder_ids.get(parent).cloned().unwrap_or_default();
        let node = ApiNodeEntity {
            id: Some(id.clone()),
            parent_id: Some(parent_id),
            name: Some(name.to_string()),
            node_type: Some("request".into()),
            sort_order: Some(sort_order),
            created_at: Some(t.clone()),
            updated_at: Some(t.clone()),
        };
        NodeMapper::insert(&mut node.clone()).await.map_err(|e| e.to_string())?;
        let req = ApiRequestEntity {
            id: Some(id),
            name: Some(name.to_string()),
            method: Some(method.into()),
            url: Some(url.into()),
            params_json: Some(params_json.into()),
            headers_json: Some(headers_json.into()),
            body_type: Some(body_type.into()),
            body: Some(body.into()),
            form_data_json: Some("[]".into()),
            auth_type: Some("none".into()),
            auth_value: Some(String::new()),
            created_at: Some(t.clone()),
            updated_at: Some(t.clone()),
        };
        RequestMapper::insert(&mut req.clone()).await.map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub async fn load_nodes() -> Result<Vec<ApiNodeEntity>, String> {
    let w = QueryWrapper::<ApiNodeEntity>::new().order_by_asc("sort_order");
    NodeMapper::select(&w).await.map_err(|e| e.to_string())
}

pub async fn load_requests() -> Result<Vec<ApiRequestEntity>, String> {
    let w = QueryWrapper::<ApiRequestEntity>::new().order_by_asc("created_at");
    RequestMapper::select(&w).await.map_err(|e| e.to_string())
}

pub async fn load_request(id: &str) -> Result<Option<ApiRequestEntity>, String> {
    RequestMapper::select_by_key(&id.to_string())
        .await
        .map_err(|e| e.to_string())
}

/// 新增文件夹或请求节点。请求节点同时写入 `api_request`。
pub async fn create_node(
    parent_id: &str,
    name: &str,
    node_type: &str,
) -> Result<String, String> {
    let id = new_id();
    let t = now_str();
    let count = load_nodes().await?.len() as i32;
    let node = ApiNodeEntity {
        id: Some(id.clone()),
        parent_id: Some(parent_id.to_string()),
        name: Some(name.to_string()),
        node_type: Some(node_type.to_string()),
        sort_order: Some(count),
        created_at: Some(t.clone()),
        updated_at: Some(t.clone()),
    };
    NodeMapper::insert(&mut node.clone()).await.map_err(|e| e.to_string())?;
    if node_type == "request" {
        let req = ApiRequestEntity {
            id: Some(id.clone()),
            name: Some(name.to_string()),
            method: Some("GET".into()),
            url: Some("https://httpbin.org/get".into()),
            params_json: Some("[]".into()),
            headers_json: Some("[]".into()),
            body_type: Some("none".into()),
            body: Some(String::new()),
            form_data_json: Some("[]".into()),
            auth_type: Some("none".into()),
            auth_value: Some(String::new()),
            created_at: Some(t.clone()),
            updated_at: Some(t),
        };
        RequestMapper::insert(&mut req.clone()).await.map_err(|e| e.to_string())?;
    }
    Ok(id)
}

pub async fn rename_node(id: &str, name: &str) -> Result<(), String> {
    let mut node = NodeMapper::select_by_key(&id.to_string())
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "节点不存在".to_string())?;
    node.name = Some(name.to_string());
    node.updated_at = Some(now_str());
    NodeMapper::update_by_key(&node).await.map_err(|e| e.to_string())?;
    if node.node_type.as_deref() == Some("request") {
        let mut req = RequestMapper::select_by_key(&id.to_string())
            .await
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "请求详情不存在".to_string())?;
        req.name = Some(name.to_string());
        req.updated_at = Some(now_str());
        RequestMapper::update_by_key(&req).await.map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 删除节点及其所有子孙，同时删除关联请求详情。
pub async fn delete_node_cascade(id: &str) -> Result<(), String> {
    let nodes = load_nodes().await?;
    let mut ids = vec![id.to_string()];
    let mut i = 0;
    while i < ids.len() {
        let cur = ids[i].clone();
        for n in &nodes {
            if n.parent_id.as_deref() == Some(cur.as_str())
                && let Some(child_id) = &n.id
                && !ids.contains(child_id)
            {
                ids.push(child_id.clone());
            }
        }
        i += 1;
    }
    let w_node = QueryWrapper::<ApiNodeEntity>::new().in_values("id", ids.clone());
    NodeMapper::delete(&w_node).await.map_err(|e| e.to_string())?;
    let w_req = QueryWrapper::<ApiRequestEntity>::new().in_values("id", ids);
    RequestMapper::delete(&w_req).await.map_err(|e| e.to_string())?;
    Ok(())
}

/// 保存请求详情（存在则更新，否则插入）。
pub async fn save_request(req: &ApiRequestEntity) -> Result<(), String> {
    let mut req = req.clone();
    req.updated_at = Some(now_str());
    if req.created_at.as_deref().unwrap_or("").is_empty() {
        req.created_at = Some(now_str());
    }
    let id = req.id.clone().ok_or_else(|| "请求缺少 id".to_string())?;
    if RequestMapper::select_by_key(&id)
        .await
        .map_err(|e| e.to_string())?
        .is_some()
    {
        RequestMapper::update_by_key(&req).await.map_err(|e| e.to_string())?;
    } else {
        RequestMapper::insert(&mut req.clone()).await.map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn parse_kv(json: &str) -> Vec<KVItem> {
    serde_json::from_str::<Vec<KVItem>>(json).unwrap_or_default()
}

pub fn to_kv_json(items: &[KVItem]) -> String {
    serde_json::to_string(items).unwrap_or_else(|_| "[]".into())
}

pub fn parse_form_fields(json: &str) -> Vec<FormField> {
    serde_json::from_str::<Vec<FormField>>(json).unwrap_or_default()
}

pub fn to_form_json(items: &[FormField]) -> String {
    serde_json::to_string(items).unwrap_or_else(|_| "[]".into())
}

/// 规范化 form-data 行：补齐派生展示字段并保证至少有一行空字段。
pub fn normalize_form_fields(items: &mut Vec<FormField>) {
    if items.is_empty() {
        items.push(FormField {
            id: new_id(),
            enabled: 1,
            k: String::new(),
            v: String::new(),
            kind: "text".into(),
            file_name: String::new(),
            display: String::new(),
            value_hint: "字段值".into(),
            kind_label: "文本".into(),
        });
    }
    for f in items.iter_mut() {
        if f.id.is_empty() {
            f.id = new_id();
        }
        if f.kind != "file" {
            f.kind = "text".into();
        }
        if f.kind == "file" {
            let filename = if f.file_name.trim().is_empty() {
                std::path::Path::new(&f.v)
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default()
            } else {
                f.file_name.clone()
            };
            f.display = if filename.is_empty() {
                "选择文件…".into()
            } else {
                filename
            };
            f.kind_label = "文件".into();
            f.value_hint = "选择文件…".into();
        } else {
            f.file_name.clear();
            f.display = f.v.clone();
            f.kind_label = "文本".into();
            f.value_hint = "字段值".into();
        }
    }
}

pub async fn save_history(h: &ApiHistoryEntity) -> Result<(), String> {
    let mut h = h.clone();
    if h.created_at.as_deref().unwrap_or("").is_empty() {
        h.created_at = Some(now_str());
    }
    HistoryMapper::insert(&mut h.clone()).await.map_err(|e| e.to_string())?;
    Ok(())
}

/// 最近 100 条历史（倒序）。
pub async fn load_history() -> Result<Vec<ApiHistoryEntity>, String> {
    let w = QueryWrapper::<ApiHistoryEntity>::new()
        .order_by_desc("created_at")
        .limit(100);
    HistoryMapper::select(&w).await.map_err(|e| e.to_string())
}

pub async fn clear_history() -> Result<(), String> {
    let w = QueryWrapper::<ApiHistoryEntity>::new().not_null("id");
    HistoryMapper::delete(&w).await.map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn get_setting(key: &str) -> Option<String> {
    SettingMapper::select_by_key(&key.to_string())
        .await
        .ok()
        .flatten()
        .and_then(|s| s.value)
}

pub async fn set_setting(key: &str, value: &str) -> Result<(), String> {
    let mut e = AppSettingEntity {
        key: Some(key.to_string()),
        value: Some(value.to_string()),
    };
    if SettingMapper::select_by_key(&key.to_string())
        .await
        .map_err(|e| e.to_string())?
        .is_some()
    {
        SettingMapper::update_by_key(&e).await.map_err(|e| e.to_string())?;
    } else {
        SettingMapper::insert(&mut e).await.map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 环境变量集合（setting key 前缀 `env.`）。
pub async fn load_env_vars() -> Vec<KVItem> {
    get_setting("env.vars")
        .await
        .and_then(|v| serde_json::from_str::<Vec<KVItem>>(&v).ok())
        .unwrap_or_default()
}

pub async fn save_env_vars(items: &[KVItem]) -> Result<(), String> {
    set_setting("env.vars", &to_kv_json(items)).await
}

// ===========================================================================
// 集合导入 / 导出（简洁 JSON 格式，见 crate::transfer）
// ===========================================================================

/// 导入结果统计，用于界面提示。
#[derive(Clone, Debug, Default)]
pub struct ImportSummary {
    pub folders: usize,
    pub requests: usize,
    pub variables: usize,
}

fn sorted_children<'a>(nodes: &'a [ApiNodeEntity], parent: &str) -> Vec<&'a ApiNodeEntity> {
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
}

fn build_export_item(
    node: &ApiNodeEntity,
    nodes: &[ApiNodeEntity],
    requests: &HashMap<String, ApiRequestEntity>,
) -> ExportItem {
    let id = node.id.clone().unwrap_or_default();
    let name = node.name.clone().unwrap_or_else(|| "未命名".into());
    if node.node_type.as_deref() == Some("folder") {
        let children = sorted_children(nodes, &id)
            .into_iter()
            .map(|c| build_export_item(c, nodes, requests))
            .collect();
        ExportItem::Folder { name, children }
    } else {
        let req = requests.get(&id);
        let kv = |json: &Option<String>| -> Vec<ExportKV> {
            parse_kv(json.as_deref().unwrap_or(""))
                .iter()
                .map(ExportKV::from)
                .collect()
        };
        ExportItem::Request {
            name,
            method: req
                .and_then(|r| r.method.clone())
                .unwrap_or_else(|| "GET".into()),
            url: req.and_then(|r| r.url.clone()).unwrap_or_default(),
            params: kv(&req.and_then(|r| r.params_json.clone())),
            headers: kv(&req.and_then(|r| r.headers_json.clone())),
            body_type: req
                .and_then(|r| r.body_type.clone())
                .unwrap_or_else(|| "none".into()),
            body: req.and_then(|r| r.body.clone()).unwrap_or_default(),
            form_data: parse_form_fields(
                req.and_then(|r| r.form_data_json.clone())
                    .as_deref()
                    .unwrap_or(""),
            )
            .iter()
            .map(ExportFormField::from)
            .collect(),
            auth_type: req
                .and_then(|r| r.auth_type.clone())
                .unwrap_or_else(|| "none".into()),
            auth_value: req.and_then(|r| r.auth_value.clone()).unwrap_or_default(),
            description: String::new(),
        }
    }
}

/// 导出集合：
/// - `root_id = None` 导出完整集合；
/// - `root_id = Some(id)` 导出该节点子树（文件夹或单个请求）。
pub async fn export_collection(root_id: Option<&str>) -> Result<CollectionFile, String> {
    let nodes = load_nodes().await?;
    let requests = load_requests().await?;
    let req_map: HashMap<String, ApiRequestEntity> = requests
        .into_iter()
        .filter_map(|r| r.id.clone().map(|id| (id, r)))
        .collect();
    let variables = load_env_vars()
        .await
        .iter()
        .map(ExportKV::from)
        .collect();

    let (name, items) = match root_id {
        Some(id) => {
            let node = nodes
                .iter()
                .find(|n| n.id.as_deref() == Some(id))
                .ok_or_else(|| "要导出的节点不存在".to_string())?;
            let name = node.name.clone().unwrap_or_else(|| "导出集合".into());
            (Some(name), vec![build_export_item(node, &nodes, &req_map)])
        }
        None => (
            Some("Huiyu API Tool 接口集合".into()),
            sorted_children(&nodes, "")
                .into_iter()
                .map(|n| build_export_item(n, &nodes, &req_map))
                .collect(),
        ),
    };

    Ok(CollectionFile {
        format: FORMAT_ID.into(),
        version: FORMAT_VERSION,
        name,
        exported_at: Some(now_str()),
        variables,
        items,
    })
}

/// 导入集合：保留原有目录层级，为所有节点/请求重新生成 ID，追加到 `parent_id` 下；
/// 同时按变量名合并环境变量（同名覆盖、新名追加），不破坏已有数据。
pub async fn import_collection(
    file: &CollectionFile,
    parent_id: &str,
) -> Result<ImportSummary, String> {
    let mut summary = ImportSummary::default();

    // 环境变量合并
    if !file.variables.is_empty() {
        let mut env = load_env_vars().await;
        for v in &file.variables {
            if v.key.trim().is_empty() {
                continue;
            }
            if let Some(existing) = env.iter_mut().find(|e| e.k == v.key) {
                existing.v = v.value.clone();
                existing.enabled = if v.enabled { 1 } else { 0 };
            } else {
                env.push(KVItem::from(v));
                summary.variables += 1;
            }
        }
        save_env_vars(&env).await?;
    }

    for item in &file.items {
        import_item(item, parent_id.to_string(), &mut summary).await?;
    }

    if summary.folders == 0 && summary.requests == 0 && summary.variables == 0 {
        return Err("文件中没有可导入的目录、请求或环境变量".into());
    }
    Ok(summary)
}

fn import_item<'a>(
    item: &'a ExportItem,
    parent_id: String,
    summary: &'a mut ImportSummary,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send + 'a>> {
    // 递归 async 需要装箱； lifetimes 显式绑定以兼容 Rust 2024。
    Box::pin(async move {
        match item {
            ExportItem::Folder { name, children } => {
                let folder_name = if name.trim().is_empty() {
                    "未命名目录"
                } else {
                    name.as_str()
                };
                let id = create_node(&parent_id, folder_name, "folder").await?;
                summary.folders += 1;
                for child in children {
                    import_item(child, id.clone(), summary).await?;
                }
            }
            ExportItem::Request {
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
                ..
            } => {
                let req_name = if name.trim().is_empty() {
                    "未命名请求"
                } else {
                    name.as_str()
                };
                let id = create_node(&parent_id, req_name, "request").await?;
                let now = now_str();
                let req = ApiRequestEntity {
                    id: Some(id),
                    name: None,
                    method: Some(method.to_uppercase()),
                    url: Some(url.clone()),
                    params_json: Some(to_kv_json(
                        &params.iter().map(KVItem::from).collect::<Vec<_>>(),
                    )),
                    headers_json: Some(to_kv_json(
                        &headers.iter().map(KVItem::from).collect::<Vec<_>>(),
                    )),
                    body_type: Some(body_type.clone()),
                    body: Some(body.clone()),
                    form_data_json: Some(to_form_json(
                        &form_data.iter().map(FormField::from).collect::<Vec<_>>(),
                    )),
                    auth_type: Some(auth_type.clone()),
                    auth_value: Some(auth_value.clone()),
                    created_at: Some(now.clone()),
                    updated_at: Some(now),
                };
                save_request(&req).await?;
                summary.requests += 1;
            }
        }
        Ok(())
    })
}

/// 生成单条请求的导出文件（供「导出当前请求」使用）。
pub async fn export_single_request(id: &str) -> Result<CollectionFile, String> {
    let mut file = export_collection(Some(id)).await?;
    file.name = file.items.first().map(ExportItem::name).map(str::to_string);
    file.variables.clear();
    Ok(file)
}

/// 把集合导出为可直接落盘的 JSON 文本。
pub fn collection_to_json(file: &CollectionFile) -> Result<String, String> {
    transfer::to_json(file)
}
