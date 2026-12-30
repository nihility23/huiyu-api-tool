//! 集合导入/导出与 Markdown 文档手册集成测试（独立临时 SQLite 库）。

use huiyu_api_tool::db;
use huiyu_api_tool::db::repository;
use huiyu_api_tool::model::KVItem;
use huiyu_api_tool::transfer::{self, CollectionFile, ExportItem, FORMAT_ID};

async fn setup() {
    let dir = std::env::temp_dir().join(format!(
        "huiyu_api_tool_transfer_test_{}",
        std::process::id()
    ));
    let _ = std::fs::create_dir_all(&dir);
    let db_file = dir.join("test.db");
    let _ = std::fs::remove_file(&db_file);
    unsafe { std::env::set_var("HUIYU_API_TOOL_DB", &db_file) };
    db::init_datasource();
    repository::init_schema().await.expect("init_schema");
}

#[tokio::test]
async fn export_import_roundtrip_and_markdown_manual() {
    setup().await;

    // 1. 导出完整集合
    let file = repository::export_collection(None).await.expect("export_collection");
    assert_eq!(file.format, FORMAT_ID);
    assert!(file.name.as_deref().unwrap_or("").contains("Huiyu API Tool"));
    let (folders, requests) = file.stats();
    assert_eq!(folders, 12, "示例集合应有 12 个文件夹");
    assert_eq!(requests, 11, "示例集合应有 11 个请求");

    let json = repository::collection_to_json(&file).expect("collection_to_json");
    let parsed = transfer::parse_collection(&json).expect("parse_collection");
    assert_eq!(parsed.stats(), (12, 11));

    // 2. Markdown 手册包含真实接口信息
    let md = transfer::render_markdown(&parsed);
    assert!(md.contains("获取短信验证码"));
    assert!(md.contains("{{baseUrl}}/api/auth/sms-code"));
    assert!(md.contains("### `POST` 获取短信验证码"));
    assert!(md.contains("## 接口目录"));

    // 3. 导入到新根目录下，层级与请求详情完整保留且 ID 全部重建
    let root = repository::create_node("", "导入目标", "folder")
        .await
        .expect("create_node");
    let before = repository::load_nodes().await.unwrap().len();
    let summary = repository::import_collection(&parsed, &root)
        .await
        .expect("import_collection");
    assert_eq!(summary.folders, 12);
    assert_eq!(summary.requests, 11);
    let after = repository::load_nodes().await.unwrap();
    assert_eq!(after.len(), before + 23);

    let imported_top = after
        .iter()
        .find(|n| n.parent_id.as_deref() == Some(&root) && n.name.as_deref() == Some("电商服务平台"))
        .expect("导入的顶层目录应挂在导入目标下");
    let imported_top_id = imported_top.id.as_deref().unwrap();
    assert_ne!(imported_top_id, "");

    // 只沿导入目标子树查找，避免命中原始示例
    let map: std::collections::HashMap<_, _> = after
        .iter()
        .filter_map(|n| n.id.clone().map(|id| (id, n.clone())))
        .collect();
    let mut sms = String::new();
    let mut stack = vec![imported_top_id.to_string()];
    while let Some(cur) = stack.pop() {
        if let Some(node) = map.get(&cur) {
            if node.name.as_deref() == Some("获取短信验证码") {
                sms = cur;
                break;
            }
            for c in after.iter().filter(|n| n.parent_id.as_deref() == Some(cur.as_str())) {
                if let Some(cid) = &c.id {
                    stack.push(cid.clone());
                }
            }
        }
    }
    assert!(!sms.is_empty(), "导入子树中应包含「获取短信验证码」");
    let mut cur = sms.clone();
    let mut path = Vec::new();
    while let Some(node) = map.get(&cur) {
        path.push(node.name.clone().unwrap_or_default());
        cur = node.parent_id.clone().unwrap_or_default();
        if cur.is_empty() {
            break;
        }
    }
    path.reverse();
    assert_eq!(
        path.join(" / "),
        "导入目标 / 电商服务平台 / 用户中心 / 认证与登录 / 获取短信验证码"
    );

    let req = repository::load_request(&sms).await.unwrap().unwrap();
    assert_eq!(req.method.as_deref(), Some("POST"));
    assert_eq!(req.url.as_deref(), Some("{{baseUrl}}/api/auth/sms-code"));
    assert_eq!(req.params_json.as_deref(), Some(r#"[{"id":"","enabled":1,"k":"scene","v":"login"}]"#));
    assert_eq!(req.headers_json.as_deref(), Some(r#"[{"id":"","enabled":1,"k":"Content-Type","v":"application/json"}]"#));

    // 4. 导出子树与单请求
    let subtree = repository::export_collection(Some(imported_top_id))
        .await
        .expect("export subtree");
    assert_eq!(subtree.stats(), (12, 11));
    assert_eq!(subtree.name.as_deref(), Some("电商服务平台"));

    let single = repository::export_single_request(&sms)
        .await
        .expect("export single request");
    assert_eq!(single.stats(), (0, 1));
    assert_eq!(single.name.as_deref(), Some("获取短信验证码"));
    assert!(single.variables.is_empty());

    // 5. 环境变量按名合并；空文件被拒绝
    repository::save_env_vars(&[KVItem {
        id: "e1".into(),
        enabled: 1,
        k: "baseUrl".into(),
        v: "http://old".into(),
    }])
    .await
    .unwrap();
    let merge = CollectionFile {
        variables: vec![
            transfer::ExportKV {
                enabled: true,
                key: "baseUrl".into(),
                value: "http://new".into(),
            },
            transfer::ExportKV {
                enabled: false,
                key: "token".into(),
                value: "abc".into(),
            },
        ],
        items: vec![ExportItem::Request {
            name: "导入的接口".into(),
            method: "post".into(),
            url: "{{baseUrl}}/x".into(),
            params: vec![],
            headers: vec![],
            body_type: "json".into(),
            body: "{\"a\":1}".into(),
            form_data: vec![],
            auth_type: "bearer".into(),
            auth_value: "{{token}}".into(),
            description: String::new(),
        }],
        ..Default::default()
    };
    let merged = repository::import_collection(&merge, "").await.unwrap();
    assert_eq!(merged.requests, 1);
    assert_eq!(merged.variables, 1, "同名变量应覆盖而非重复追加");
    let env = repository::load_env_vars().await;
    assert_eq!(env.len(), 2);
    assert_eq!(env.iter().find(|x| x.k == "baseUrl").unwrap().v, "http://new");
    assert_eq!(env.iter().find(|x| x.k == "token").unwrap().enabled, 0);
    let imported = repository::load_requests()
        .await
        .unwrap()
        .into_iter()
        .find(|r| r.url.as_deref() == Some("{{baseUrl}}/x"))
        .expect("导入的请求应落库");
    assert_eq!(imported.method.as_deref(), Some("POST"));
    assert_eq!(imported.auth_type.as_deref(), Some("bearer"));
    assert!(repository::import_collection(&CollectionFile::default(), "")
        .await
        .is_err());
}
