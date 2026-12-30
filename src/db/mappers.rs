//! huiyu-db-mapper Mapper 定义与建表 SQL。

use huiyu_db_mapper::huiyu_db_mapper_core::base::db_type::DbType;
use huiyu_db_mapper::huiyu_db_mapper_core::base::error::DatabaseError;
use huiyu_db_mapper::huiyu_db_mapper_core::base::param::ParamValue;
use huiyu_db_mapper::huiyu_db_mapper_core::sql::executor::Executor;
use huiyu_db_mapper::huiyu_db_mapper_impl::query::base_mapper::BaseMapper;
use huiyu_db_mapper::huiyu_db_mapper_impl::query::db_type_wrapper::DbTypeWrapper;
use huiyu_db_mapper::huiyu_db_mapper_impl::execute_impl;
use huiyu_db_mapper::huiyu_db_mapper_macros::mapper;

use crate::db::entities::{ApiHistoryEntity, ApiNodeEntity, ApiRequestEntity, AppSettingEntity};

#[mapper(ApiNodeEntity)]
pub struct NodeMapper;

#[mapper(ApiRequestEntity)]
pub struct RequestMapper;

#[mapper(ApiHistoryEntity)]
pub struct HistoryMapper;

#[mapper(AppSettingEntity)]
pub struct SettingMapper;

/// 建表与初始化 SQL（每张表一条语句，避免驱动对多语句的限制）。
pub struct SchemaMapper;

impl BaseMapper<ApiNodeEntity> for SchemaMapper {}

impl SchemaMapper {
    execute_impl! {
        #[sql("CREATE TABLE IF NOT EXISTS api_node (
            id TEXT PRIMARY KEY,
            parent_id TEXT NOT NULL DEFAULT '',
            name TEXT NOT NULL,
            node_type TEXT NOT NULL,
            sort_order INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL DEFAULT '',
            updated_at TEXT NOT NULL DEFAULT ''
        )")]
        async fn create_node_table() -> Result<u64, DatabaseError>;

        #[sql("CREATE TABLE IF NOT EXISTS api_request (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL DEFAULT '',
            method TEXT NOT NULL DEFAULT 'GET',
            url TEXT NOT NULL DEFAULT '',
            params_json TEXT NOT NULL DEFAULT '[]',
            headers_json TEXT NOT NULL DEFAULT '[]',
            body_type TEXT NOT NULL DEFAULT 'none',
            body TEXT NOT NULL DEFAULT '',
            form_data_json TEXT NOT NULL DEFAULT '[]',
            auth_type TEXT NOT NULL DEFAULT 'none',
            auth_value TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL DEFAULT '',
            updated_at TEXT NOT NULL DEFAULT ''
        )")]
        async fn create_request_table() -> Result<u64, DatabaseError>;

        // 兼容已有数据库：旧表无 form_data_json 列时补加（列已存在时调用方忽略错误）
        #[sql("ALTER TABLE api_request ADD COLUMN form_data_json TEXT NOT NULL DEFAULT '[]'")]
        async fn add_form_data_column() -> Result<u64, DatabaseError>;

        #[sql("CREATE TABLE IF NOT EXISTS api_history (
            id TEXT PRIMARY KEY,
            request_id TEXT NOT NULL DEFAULT '',
            name TEXT NOT NULL DEFAULT '',
            method TEXT NOT NULL DEFAULT 'GET',
            url TEXT NOT NULL DEFAULT '',
            status_code INTEGER NOT NULL DEFAULT 0,
            duration_ms INTEGER NOT NULL DEFAULT 0,
            size_bytes INTEGER NOT NULL DEFAULT 0,
            response_body TEXT NOT NULL DEFAULT '',
            response_headers TEXT NOT NULL DEFAULT '',
            error TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL DEFAULT ''
        )")]
        async fn create_history_table() -> Result<u64, DatabaseError>;

        #[sql("CREATE TABLE IF NOT EXISTS app_setting (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL DEFAULT ''
        )")]
        async fn create_setting_table() -> Result<u64, DatabaseError>;
    }
}
