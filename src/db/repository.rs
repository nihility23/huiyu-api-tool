//! 高层仓库：集合树 CRUD、级联删除、请求保存、历史与设置读写。

use huiyu_db_mapper::huiyu_db_mapper_core::query::query_wrapper::QueryWrapper;
use huiyu_db_mapper::huiyu_db_mapper_impl::query::base_mapper::BaseMapper;
use uuid::Uuid;

use crate::db::entities::{ApiHistoryEntity, ApiNodeEntity, ApiRequestEntity, AppSettingEntity};
use crate::db::mappers::{HistoryMapper, NodeMapper, RequestMapper, SchemaMapper, SettingMapper};
use crate::model::KVItem;

pub fn now_str() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn new_id() -> String {
    Uuid::new_v4().simple().to_string()
}

/// 建表；首次运行时种入一组多级文件夹示例，便于开箱体验。
pub async fn init_schema() -> Result<(), String> {
    SchemaMapper::create_node_table().await.map_err(|e| e.to_string())?;
    SchemaMapper::create_request_table().await.map_err(|e| e.to_string())?;
    SchemaMapper::create_history_table().await.map_err(|e| e.to_string())?;
    SchemaMapper::create_setting_table().await.map_err(|e| e.to_string())?;

    let nodes = load_nodes().await?;
    if nodes.is_empty() {
        seed_demo().await?;
    }
    Ok(())
}

async fn seed_demo() -> Result<(), String> {
    let t = now_str();
    let root = new_id();
    let users = new_id();
    let orders = new_id();

    let folders = [
        (root.clone(), String::new(), "示例集合", 0),
        (users.clone(), root.clone(), "用户管理", 0),
        (orders.clone(), root.clone(), "订单管理", 1),
    ];
    for (id, parent_id, name, sort_order) in folders {
        let e = ApiNodeEntity {
            id: Some(id),
            parent_id: Some(parent_id),
            name: Some(name.into()),
            node_type: Some("folder".into()),
            sort_order: Some(sort_order),
            created_at: Some(t.clone()),
            updated_at: Some(t.clone()),
        };
        NodeMapper::insert(&mut e.clone()).await.map_err(|e| e.to_string())?;
    }

    let reqs = [
        (
            new_id(), users.clone(), "获取用户列表", "GET",
            "https://httpbin.org/get", "[]",
            r#"[{"enabled":true,"k":"page","v":"1"},{"enabled":true,"k":"size","v":"20"}]"#,
            "none", "", "none", "",
        ),
        (
            new_id(), users.clone(), "创建用户", "POST",
            "https://httpbin.org/post", "[]",
            r#"[{"enabled":true,"k":"Content-Type","v":"application/json"}]"#,
            "json", "{\n  \"name\": \"张三\",\n  \"age\": 28\n}", "none", "",
        ),
        (
            new_id(), orders.clone(), "查询订单", "GET",
            "https://httpbin.org/get", "[]", "[]", "none", "", "none", "",
        ),
        (
            new_id(), String::new(), "健康检查", "GET",
            "https://httpbin.org/status/200", "[]", "[]", "none", "", "none", "",
        ),
    ];
    for (id, parent_id, name, method, url, params_json, headers_json, body_type, body, auth_type, auth_value) in reqs {
        let node = ApiNodeEntity {
            id: Some(id.clone()),
            parent_id: Some(parent_id),
            name: Some(name.to_string()),
            node_type: Some("request".into()),
            sort_order: Some(0),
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
            auth_type: Some(auth_type.into()),
            auth_value: Some(auth_value.into()),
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
