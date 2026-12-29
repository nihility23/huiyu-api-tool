//! 本地 SQLite 数据层（基于 huiyu-db-mapper）。

pub mod entities;
pub mod mappers;
pub mod repository;

use huiyu_db_mapper::huiyu_db_mapper_core::base::config::DbConfig;
use huiyu_db_mapper::huiyu_db_mapper_core::base::db_type::DbType;
use huiyu_db_mapper::huiyu_db_mapper_impl::query::db_type_wrapper::DbTypeWrapper;
use std::path::PathBuf;

/// 数据库文件路径：优先取 `HUIYU_API_TOOL_DB` 环境变量，否则为可执行文件同目录 `data/huiyu_api_tool.db`。
pub fn db_path() -> PathBuf {
    if let Ok(path) = std::env::var("HUIYU_API_TOOL_DB")
        && !path.trim().is_empty()
    {
        return PathBuf::from(path);
    }
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("data");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("huiyu_api_tool.db")
}

/// 注册默认 SQLite 数据源。以 "default" 命名，使 `BaseMapper` 无需 `#[datasource]` 即可取用。
pub fn init_datasource() {
    let path = db_path();
    let config = DbConfig::new(
        DbType::Sqlite,
        "default".to_string(),
        Some(path.to_string_lossy().to_string()),
        None,
        None,
    );
    DbTypeWrapper::register_dbs(vec![config]).expect("注册 SQLite 数据源失败");
    tracing::info!("[DB] SQLite initialized: {}", path.display());
}
