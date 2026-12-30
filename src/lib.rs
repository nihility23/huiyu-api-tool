//! Huiyu API Tool —— 免登录本地 API 测试工具。
//!
//! - GUI：[`huiyu_gui`] 声明式 `.ui` + Rust 视图模型，支持运行期换肤
//! - 存储：[`huiyu_db_mapper`] 连接本地 SQLite，集合树 / 请求 / 历史 / 设置全部落盘
//! - HTTP：reqwest 异步请求，UI 不阻塞

pub mod db;
pub mod http_client;
pub mod model;
pub mod skin_store;
pub mod transfer;
pub mod view;

use huiyu_gui::core::app::app::Application;

/// 应用装配：注册 SQLite 数据源（名为 default，供 BaseMapper 直接使用）。
fn configure(_app: &mut Application) {
    db::init_datasource();
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
fn init_logging() {
    let _ = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .try_init();
    tracing::info!("Huiyu API Tool starting");
    #[cfg(feature = "clicktest")]
    crate::view::clicktest::spawn();
}

huiyu_gui::app_main! {
    start_view = "ui/main",
    configure = crate::configure,
    desktop_setup = crate::init_logging,
}
