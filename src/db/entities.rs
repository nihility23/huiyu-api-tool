//! 数据库实体定义（huiyu-db-mapper `#[derive(Entity)]`）。

use huiyu_db_mapper::huiyu_db_mapper_macros::Entity;
use serde::{Deserialize, Serialize};

/// 集合树节点：文件夹与请求共用一张表，通过 `parent_id` 实现任意层级嵌套。
#[derive(Clone, Debug, Default, Serialize, Deserialize, Entity)]
#[table(name = "api_node", case_sensitive = true)]
pub struct ApiNodeEntity {
    #[id(column = "id")]
    pub id: Option<String>,
    #[field(column = "parent_id")]
    pub parent_id: Option<String>,
    #[field(column = "name")]
    pub name: Option<String>,
    /// "folder" | "request"
    #[field(column = "node_type")]
    pub node_type: Option<String>,
    #[field(column = "sort_order")]
    pub sort_order: Option<i32>,
    #[field(column = "created_at")]
    pub created_at: Option<String>,
    #[field(column = "updated_at")]
    pub updated_at: Option<String>,
}

/// 请求详情：与 `api_node` 中 `node_type = "request"` 的行一一对应（同 id）。
#[derive(Clone, Debug, Default, Serialize, Deserialize, Entity)]
#[table(name = "api_request", case_sensitive = true)]
pub struct ApiRequestEntity {
    #[id(column = "id")]
    pub id: Option<String>,
    #[field(column = "name")]
    pub name: Option<String>,
    #[field(column = "method")]
    pub method: Option<String>,
    #[field(column = "url")]
    pub url: Option<String>,
    #[field(column = "params_json")]
    pub params_json: Option<String>,
    #[field(column = "headers_json")]
    pub headers_json: Option<String>,
    /// "none" | "json" | "raw" | "form" | "form-data"
    #[field(column = "body_type")]
    pub body_type: Option<String>,
    /// form-data 字段 JSON（文本 / 文件），兼容旧库默认空数组
    #[field(column = "form_data_json")]
    pub form_data_json: Option<String>,
    #[field(column = "body")]
    pub body: Option<String>,
    /// "none" | "bearer"
    #[field(column = "auth_type")]
    pub auth_type: Option<String>,
    #[field(column = "auth_value")]
    pub auth_value: Option<String>,
    #[field(column = "created_at")]
    pub created_at: Option<String>,
    #[field(column = "updated_at")]
    pub updated_at: Option<String>,
}

/// 请求历史记录。
#[derive(Clone, Debug, Default, Serialize, Deserialize, Entity)]
#[table(name = "api_history", case_sensitive = true)]
pub struct ApiHistoryEntity {
    #[id(column = "id")]
    pub id: Option<String>,
    #[field(column = "request_id")]
    pub request_id: Option<String>,
    #[field(column = "name")]
    pub name: Option<String>,
    #[field(column = "method")]
    pub method: Option<String>,
    #[field(column = "url")]
    pub url: Option<String>,
    #[field(column = "status_code")]
    pub status_code: Option<i32>,
    #[field(column = "duration_ms")]
    pub duration_ms: Option<i64>,
    #[field(column = "size_bytes")]
    pub size_bytes: Option<i64>,
    #[field(column = "response_body")]
    pub response_body: Option<String>,
    #[field(column = "response_headers")]
    pub response_headers: Option<String>,
    #[field(column = "error")]
    pub error: Option<String>,
    #[field(column = "created_at")]
    pub created_at: Option<String>,
}

/// 应用设置（皮肤偏好、环境变量等）。
#[derive(Clone, Debug, Default, Serialize, Deserialize, Entity)]
#[table(name = "app_setting", case_sensitive = true)]
pub struct AppSettingEntity {
    #[id(column = "key")]
    pub key: Option<String>,
    #[field(column = "value")]
    pub value: Option<String>,
}
