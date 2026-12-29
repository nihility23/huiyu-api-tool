//! HTTP 执行器集成测试：本地回显服务器验证 Query / Header / Bearer / JSON Body / 变量替换。

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

use huiyu_api_tool::http_client;
use huiyu_api_tool::model::{KVItem, RequestSpec};

fn kv(k: &str, v: &str) -> KVItem {
    KVItem {
        id: format!("{k}-{v}"),
        enabled: 1,
        checked: true,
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
