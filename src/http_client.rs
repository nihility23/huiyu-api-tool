//! HTTP 请求执行器（reqwest 异步，不阻塞 GUI 消息循环）。

use std::time::{Duration, Instant};

use reqwest::header::{HeaderName, HeaderValue};
use reqwest::{Client, Method};

use crate::model::{KVItem, RequestSpec, ResponseData};

/// 将 `{{变量名}}` 替换为环境变量值。
pub fn apply_vars(text: &str, env: &[KVItem]) -> String {
    let mut out = text.to_string();
    for item in env {
        if item.enabled == 0 || item.k.is_empty() {
            continue;
        }
        let needle = format!("{{{{{}}}}}", item.k);
        out = out.replace(&needle, &item.v);
    }
    out
}

pub async fn execute(spec: &RequestSpec, env: &[KVItem]) -> ResponseData {
    let started = Instant::now();
    let client = match Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
    {
        Ok(c) => c,
        Err(e) => return error_response(started, format!("创建 HTTP 客户端失败: {e}")),
    };

    let method = Method::from_bytes(spec.method.trim().to_uppercase().as_bytes())
        .unwrap_or(Method::GET);
    let url_raw = apply_vars(&spec.url, env).trim().to_string();
    if url_raw.is_empty() {
        return error_response(started, "请输入请求 URL".into());
    }

    let mut url = match reqwest::Url::parse(&url_raw) {
        Ok(u) => u,
        Err(e) => return error_response(started, format!("URL 格式错误: {e}")),
    };

    // 追加启用的 Query 参数
    for p in &spec.params {
        if p.enabled == 0 || p.k.is_empty() {
            continue;
        }
        let k = apply_vars(&p.k, env);
        let v = apply_vars(&p.v, env);
        url.query_pairs_mut().append_pair(&k, &v);
    }

    let mut req = client.request(method, url);

    // 请求头
    let body_type = spec.body_type.as_str();
    let mut has_content_type = false;
    for h in &spec.headers {
        if h.enabled == 0 || h.k.is_empty() {
            continue;
        }
        let k = apply_vars(&h.k, env);
        let v = apply_vars(&h.v, env);
        if k.eq_ignore_ascii_case("content-type") {
            has_content_type = true;
        }
        match (HeaderName::from_bytes(k.as_bytes()), HeaderValue::from_str(&v)) {
            (Ok(name), Ok(value)) => req = req.header(name, value),
            _ => {}
        }
    }

    // Bearer Token
    if spec.auth_type == "bearer" && !spec.auth_value.trim().is_empty() {
        let token = apply_vars(spec.auth_value.trim(), env);
        if let Ok(v) = HeaderValue::from_str(&format!("Bearer {token}")) {
            req = req.header(reqwest::header::AUTHORIZATION, v);
        }
    }

    // 请求体
    let body_text = apply_vars(&spec.body, env);
    match body_type {
        "json" | "raw" => {
            if !has_content_type {
                let ct = if body_type == "json" {
                    "application/json"
                } else {
                    "text/plain; charset=utf-8"
                };
                req = req.header(reqwest::header::CONTENT_TYPE, ct);
            }
            req = req.body(body_text);
        }
        "form" => {
            if !has_content_type {
                req = req.header(
                    reqwest::header::CONTENT_TYPE,
                    "application/x-www-form-urlencoded",
                );
            }
            let form = body_text
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(|l| {
                    let (k, v) = l.split_once('=').unwrap_or((l, ""));
                    format!("{}={}", percent_encode(k.trim()), percent_encode(v.trim()))
                })
                .collect::<Vec<_>>()
                .join("&");
            req = req.body(form);
        }
        _ => {}
    }

    match req.send().await {
        Ok(resp) => {
            let status_code = resp.status().as_u16() as i32;
            let status_text = resp.status().canonical_reason().unwrap_or("").to_string();
            let mut headers = String::new();
            for (k, v) in resp.headers().iter() {
                headers.push_str(&format!("{}: {}\n", k.as_str(), v.to_str().unwrap_or("?")));
            }
            let is_json = resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|s| s.to_ascii_lowercase().contains("json"));
            let bytes = resp.bytes().await.unwrap_or_default();
            let size_bytes = bytes.len() as i64;
            let raw_body = String::from_utf8_lossy(&bytes).to_string();
            let body = if is_json || raw_body.trim_start().starts_with('{') || raw_body.trim_start().starts_with('[') {
                serde_json::from_str::<serde_json::Value>(&raw_body)
                    .ok()
                    .and_then(|v| serde_json::to_string_pretty(&v).ok())
                    .unwrap_or_else(|| raw_body.clone())
            } else {
                raw_body.clone()
            };
            ResponseData {
                status_code,
                status_text,
                duration_ms: started.elapsed().as_millis() as i64,
                size_bytes,
                headers,
                body,
                raw_body,
                error: String::new(),
            }
        }
        Err(e) => error_response(started, format!("请求失败: {e}")),
    }
}

fn error_response(started: Instant, error: String) -> ResponseData {
    ResponseData {
        status_code: 0,
        status_text: String::new(),
        duration_ms: started.elapsed().as_millis() as i64,
        size_bytes: 0,
        headers: String::new(),
        body: String::new(),
        raw_body: String::new(),
        error,
    }
}

fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
