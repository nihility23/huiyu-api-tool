//! SQLite 数据层集成测试：建表、示例数据、多级文件夹 CRUD、请求/历史/设置读写。
//! 通过 HUIYU_API_TOOL_DB 指向临时库，避免污染真实数据。

use huiyu_api_tool::db;
use huiyu_api_tool::db::entities::{ApiHistoryEntity, ApiRequestEntity};
use huiyu_api_tool::db::repository;
use huiyu_api_tool::model::KVItem;

#[tokio::test]
async fn sqlite_schema_and_crud_roundtrip() {
    let dir = std::env::temp_dir().join(format!("huiyu_api_tool_test_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let db_file = dir.join("test.db");
    let _ = std::fs::remove_file(&db_file);
    unsafe { std::env::set_var("HUIYU_API_TOOL_DB", &db_file) };

    db::init_datasource();

    // 1. 建表 + 首次种入示例多级集合
    repository::init_schema().await.expect("init_schema 应成功");
    assert!(db_file.exists(), "SQLite 文件应已创建");
    let nodes = repository::load_nodes().await.expect("load_nodes 应成功");
    assert!(nodes.len() >= 7, "示例集合应包含文件夹与请求节点，实际 {}", nodes.len());
    assert!(
        nodes.iter().any(|n| n.node_type.as_deref() == Some("folder")),
        "应包含文件夹节点"
    );
    assert!(
        nodes.iter().any(|n| n.node_type.as_deref() == Some("request")),
        "应包含请求节点"
    );

    // 2. 多级文件夹：根 -> 子文件夹 -> 孙文件夹 -> 请求
    let root = repository::create_node("", "集成测试根", "folder")
        .await
        .expect("创建根文件夹");
    let child = repository::create_node(&root, "子文件夹", "folder")
        .await
        .expect("创建子文件夹");
    let grand = repository::create_node(&child, "孙文件夹", "folder")
        .await
        .expect("创建孙文件夹");
    let req_id = repository::create_node(&grand, "测试请求", "request")
        .await
        .expect("创建请求");
    assert_eq!(
        repository::load_request(&req_id).await.unwrap().unwrap().name.as_deref(),
        Some("测试请求")
    );

    // 3. 重命名 + 保存请求详情
    repository::rename_node(&req_id, "已重命名请求")
        .await
        .expect("重命名应成功");
    let api_req = ApiRequestEntity {
        id: Some(req_id.clone()),
        name: None,
        method: Some("POST".into()),
        url: Some("https://httpbin.org/post".into()),
        params_json: Some("[]".into()),
        headers_json: Some("[]".into()),
        body_type: Some("json".into()),
        body: Some("{\"a\":1}".into()),
        form_data_json: Some("[]".into()),
        auth_type: Some("bearer".into()),
        auth_value: Some("tok-{{token}}".into()),
        created_at: Some(repository::now_str()),
        updated_at: Some(repository::now_str()),
    };
    repository::save_request(&api_req).await.expect("保存请求应成功");
    let saved = repository::load_request(&req_id).await.unwrap().unwrap();
    assert_eq!(saved.method.as_deref(), Some("POST"));
    assert_eq!(saved.body_type.as_deref(), Some("json"));
    assert_eq!(
        saved.name.as_deref(),
        Some("已重命名请求"),
        "保存请求不应覆盖节点名称"
    );

    // 4. 环境变量与设置持久化
    let env = vec![KVItem {
        id: "e1".into(),
        enabled: 1,
        k: "token".into(),
        v: "abc123".into(),
    }];
    repository::save_env_vars(&env).await.expect("保存环境变量应成功");
    let loaded_env = repository::load_env_vars().await;
    assert_eq!(loaded_env.len(), 1);
    assert_eq!(loaded_env[0].v, "abc123");

    // 5. 历史记录写入与清空
    let h = ApiHistoryEntity {
        id: Some(repository::new_id()),
        request_id: Some(req_id.clone()),
        name: Some("历史".into()),
        method: Some("POST".into()),
        url: Some("https://httpbin.org/post".into()),
        status_code: Some(200),
        duration_ms: Some(42),
        size_bytes: Some(128),
        response_body: Some("{\"ok\":true}".into()),
        response_headers: Some("content-type: application/json".into()),
        error: Some(String::new()),
        created_at: Some(repository::now_str()),
    };
    repository::save_history(&h).await.expect("保存历史应成功");
    let hist = repository::load_history().await.expect("加载历史应成功");
    assert_eq!(hist.len(), 1);
    assert_eq!(hist[0].status_code, Some(200));
    repository::clear_history().await.expect("清空历史应成功");
    assert!(repository::load_history().await.unwrap().is_empty());

    // 6. 级联删除：删除根文件夹应移除所有子孙节点与请求详情
    repository::delete_node_cascade(&root)
        .await
        .expect("级联删除应成功");
    let after = repository::load_nodes().await.unwrap();
    assert!(!after.iter().any(|n| n.id.as_deref() == Some(&req_id)));
    assert!(!after.iter().any(|n| n.id.as_deref() == Some(&grand)));
    assert!(repository::load_request(&req_id).await.unwrap().is_none());

    let _ = std::fs::remove_dir_all(&dir);
}
