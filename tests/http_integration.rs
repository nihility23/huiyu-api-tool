//! HTTP 执行器集成测试：本地回显服务器验证 Query / Header / Bearer / JSON Body / 变量替换。

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

use huiyu_api_tool::http_client;
use huiyu_api_tool::model::{FormField, KVItem, RequestSpec};

fn kv(k: &str, v: &str) -> KVItem {
    KVItem {
        id: format!("{k}-{v}"),
        enabled: 1,
        k: k.into(),
        v: v.into(),
    }
}

#[tokio::test]
async fn execute_with_vars_query_headers_auth_and_json_body() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("绑定本地端口");
    let port = listener.local_addr().unwrap().port();

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("接受连接");
        let mut buf = [0u8; 8192];
        let mut req = String::new();
        loop {
            let n = stream.read(&mut buf).expect("读取请求");
            if n == 0 {
                break;
            }
            req.push_str(&std::str::from_utf8(&buf[..n]).unwrap_or(""));
            if req.contains("\r\n\r\n") {
                let head_end = req.find("\r\n\r\n").unwrap() + 4;
                let headers = &req[..head_end];
                let declared: usize = headers
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        if k.eq_ignore_ascii_case("content-length") {
                            v.trim().parse().ok()
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                if req.len() - head_end >= declared {
                    break;
                }
            }
        }
        let body = req.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
        let first_line = req.lines().next().unwrap_or("").to_string();
        let json = serde_json::json!({
            "request_line": first_line,
            "authorization": req.lines().find_map(|l| l.strip_prefix("authorization: ")).unwrap_or(""),
            "x_demo": req.lines().find_map(|l| l.strip_prefix("x-demo: ")).unwrap_or(""),
            "body": body,
        });
        let payload = serde_json::to_string(&json).unwrap();
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            payload.len(),
            payload
        );
        stream.write_all(resp.as_bytes()).expect("写回响应");
    });

    let env = vec![
        kv("host", &format!("127.0.0.1:{port}")),
        kv("token", "secret-123"),
    ];
    let spec = RequestSpec {
        id: String::new(),
        name: String::new(),
        method: "POST".into(),
        url: "http://{{host}}/echo".into(),
        params: vec![kv("page", "2"), KVItem { enabled: 0, ..kv("skip", "1") }],
        headers: vec![kv("X-Demo", "{{token}}")],
        form_fields: vec![],
        body_type: "json".into(),
        body: "{\"user\":\"{{token}}\"}".into(),
        auth_type: "bearer".into(),
        auth_value: "{{token}}".into(),
    };

    let resp = http_client::execute(&spec, &env).await;
    server.join().expect("服务器线程结束");

    assert!(resp.error.is_empty(), "请求不应失败: {}", resp.error);
    assert_eq!(resp.status_code, 200);
    assert!(resp.headers.contains("content-type: application/json"));
    assert!(resp.body.contains('\n'), "JSON 响应应被 pretty-print");
    let parsed: serde_json::Value = serde_json::from_str(&resp.body).expect("响应体是合法 JSON");
    assert_eq!(parsed["request_line"], "POST /echo?page=2 HTTP/1.1");
    assert_eq!(parsed["authorization"], "Bearer secret-123");
    assert_eq!(parsed["x_demo"], "secret-123");
    assert_eq!(parsed["body"], "{\"user\":\"secret-123\"}");
}

#[tokio::test]
async fn execute_form_data_uploads_local_file_as_multipart() {
    let dir = std::env::temp_dir().join("huiyu_api_tool_upload_test");
    std::fs::create_dir_all(&dir).unwrap();
    let file_path = dir.join("hello.txt");
    std::fs::write(&file_path, b"hello-from-file").unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").expect("绑定本地端口");
    let port = listener.local_addr().unwrap().port();

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("接受连接");
        let mut buf = [0u8; 16384];
        let mut raw = Vec::new();
        loop {
            let n = stream.read(&mut buf).expect("读取请求");
            if n == 0 {
                break;
            }
            raw.extend_from_slice(&buf[..n]);
            let text = String::from_utf8_lossy(&raw);
            if let Some(head_end) = text.find("\r\n\r\n") {
                let headers = &text[..head_end];
                let declared: usize = headers
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        if k.eq_ignore_ascii_case("content-length") {
                            v.trim().parse().ok()
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                if raw.len() - (head_end + 4) >= declared {
                    break;
                }
            }
        }
        let text = String::from_utf8_lossy(&raw).to_string();
        let json = serde_json::json!({ "raw": text });
        let payload = serde_json::to_string(&json).unwrap();
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            payload.len(),
            payload
        );
        stream.write_all(resp.as_bytes()).expect("写回响应");
    });

    let env = vec![kv("host", &format!("127.0.0.1:{port}"))];
    let spec = RequestSpec {
        id: String::new(),
        name: String::new(),
        method: "POST".into(),
        url: "http://{{host}}/upload".into(),
        params: vec![],
        headers: vec![kv("Content-Type", "application/json")],
        form_fields: vec![
            FormField {
                id: "f1".into(),
                enabled: 1,
                k: "uid".into(),
                v: "1001".into(),
                kind: "text".into(),
                ..Default::default()
            },
            FormField {
                id: "f2".into(),
                enabled: 1,
                k: "avatar".into(),
                v: file_path.to_string_lossy().to_string(),
                kind: "file".into(),
                file_name: "hello.txt".into(),
                ..Default::default()
            },
            FormField {
                id: "f3".into(),
                enabled: 0,
                k: "ignored".into(),
                v: "off".into(),
                kind: "text".into(),
                ..Default::default()
            },
        ],
        body_type: "form-data".into(),
        body: String::new(),
        auth_type: "none".into(),
        auth_value: String::new(),
    };

    let resp = http_client::execute(&spec, &env).await;
    server.join().expect("服务器线程结束");

    assert!(resp.error.is_empty(), "请求不应失败: {}", resp.error);
    assert_eq!(resp.status_code, 200);
    let parsed: serde_json::Value = serde_json::from_str(&resp.body).expect("响应体是合法 JSON");
    let raw = parsed["raw"].as_str().unwrap();
    assert!(raw.contains("multipart/form-data; boundary="), "应由 reqwest 生成 boundary：{raw}");
    assert!(raw.contains("name=\"uid\"") && raw.contains("1001"), "应包含文本字段：{raw}");
    assert!(raw.contains("name=\"avatar\"; filename=\"hello.txt\""), "应包含文件名：{raw}");
    assert!(raw.contains("hello-from-file"), "应包含文件二进制内容：{raw}");
    assert!(!raw.contains("name=\"ignored\""), "禁用字段不应发送：{raw}");

    let _ = std::fs::remove_file(&file_path);
    let _ = std::fs::remove_dir(&dir);
}

#[tokio::test]
async fn execute_downloads_binary_response_without_corruption() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("绑定本地端口");
    let port = listener.local_addr().unwrap().port();
    let pdf_bytes: Vec<u8> = b"%PDF-1.4\n\x00\xff\x89binary-content".to_vec();
    let zip_bytes: Vec<u8> = b"PK\x03\x04\x00\x00\x00\x00\xffzip-payload".to_vec();
    let pdf_c = pdf_bytes.clone();
    let zip_c = zip_bytes.clone();

    let server = thread::spawn(move || {
        for (payload, disposition, ctype) in [
            (pdf_c, "attachment; filename*=UTF-8''%E6%8A%A5%E5%91%8A.pdf", "application/pdf"),
            (zip_c, "", "application/zip"),
        ] {
            let (mut stream, _) = listener.accept().expect("接受连接");
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf).expect("读取请求");
            let mut resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n",
                payload.len()
            ).into_bytes();
            if !disposition.is_empty() {
                resp.extend_from_slice(format!("Content-Disposition: {disposition}\r\n").as_bytes());
            }
            resp.extend_from_slice(b"\r\n");
            resp.extend_from_slice(&payload);
            stream.write_all(&resp).expect("写回响应");
        }
    });

    let env = vec![kv("host", &format!("127.0.0.1:{port}"))];
    let base = RequestSpec {
        id: String::new(),
        name: String::new(),
        method: "GET".into(),
        url: String::new(),
        params: vec![],
        headers: vec![],
        form_fields: vec![],
        body_type: "none".into(),
        body: String::new(),
        auth_type: "none".into(),
        auth_value: String::new(),
    };

    let spec_disposition = RequestSpec { url: "http://{{host}}/download".into(), ..base.clone() };
    let r1 = http_client::execute(&spec_disposition, &env).await;
    assert!(r1.error.is_empty(), "请求不应失败: {}", r1.error);
    assert_eq!(r1.status_code, 200);
    assert!(r1.is_binary, "PDF 应识别为二进制响应");
    assert_eq!(r1.suggest_filename, "报告.pdf");
    assert_eq!(r1.content_type, "application/pdf");
    assert_eq!(r1.raw_bytes, pdf_bytes, "原始字节应保真");
    assert_eq!(r1.size_bytes as usize, pdf_bytes.len());
    assert!(r1.body.contains("点击右上角「下载」保存为 报告.pdf"), "二进制响应应给出下载提示: {}", r1.body);

    let spec_url = RequestSpec { url: "http://{{host}}/files/export.zip".into(), ..base };
    let r2 = http_client::execute(&spec_url, &env).await;
    assert!(r2.error.is_empty(), "请求不应失败: {}", r2.error);
    assert!(r2.is_binary);
    assert_eq!(r2.suggest_filename, "export.zip");
    assert_eq!(r2.raw_bytes, zip_bytes);

    server.join().expect("服务器线程结束");
}
