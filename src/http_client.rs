//! HTTP 请求执行器（reqwest 异步，不阻塞 GUI 消息循环）。

use std::path::Path;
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

    let mut req = client.request(method, url.clone());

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
            // multipart 必须由 reqwest 生成带 boundary 的 Content-Type，避免手工头破坏上传
            if body_type == "form-data" {
                continue;
            }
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
        "form-data" => {
            let mut form = reqwest::multipart::Form::new();
            for f in &spec.form_fields {
                if f.enabled == 0 || f.k.trim().is_empty() {
                    continue;
                }
                let key = apply_vars(&f.k, env);
                if f.kind == "file" {
                    let path = apply_vars(&f.v, env);
                    if path.trim().is_empty() {
                        continue;
                    }
                    let bytes = match tokio::fs::read(path.trim()).await {
                        Ok(b) => b,
                        Err(e) => {
                            return error_response(
                                started,
                                format!("读取上传文件失败（{}）：{e}", path.trim()),
                            );
                        }
                    };
                    let filename = if !f.file_name.trim().is_empty() {
                        f.file_name.trim().to_string()
                    } else {
                        std::path::Path::new(path.trim())
                            .file_name()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| "upload".into())
                    };
                    let mime = mime_guess::from_path(&filename).first_or_octet_stream();
                    let part = match reqwest::multipart::Part::bytes(bytes)
                        .file_name(filename)
                        .mime_str(mime.as_ref())
                    {
                        Ok(p) => p,
                        Err(e) => return error_response(started, format!("构造文件表单字段失败：{e}")),
                    };
                    form = form.part(key, part);
                } else {
                    form = form.text(key, apply_vars(&f.v, env));
                }
            }
            req = req.multipart(form);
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
            let content_type = resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let is_json = content_type.contains("json");
            let disposition = resp
                .headers()
                .get(reqwest::header::CONTENT_DISPOSITION)
                .map(|v| String::from_utf8_lossy(v.as_bytes()).to_string())
                .unwrap_or_default();
            let bytes = resp.bytes().await.unwrap_or_default();
            let size_bytes = bytes.len() as i64;
            let suggest_filename = suggest_filename(&disposition, &url, &content_type);
            let is_binary = is_binary_content(&content_type, &bytes);
            let (body, raw_body) = if is_binary {
                let hint = format!(
                    "[二进制响应 · {}] {} 字节\n点击右上角「下载」保存为 {}",
                    if content_type.is_empty() { "application/octet-stream" } else { &content_type },
                    size_bytes,
                    suggest_filename,
                );
                (hint.clone(), hint)
            } else {
                let raw_body = String::from_utf8_lossy(&bytes).to_string();
                let body = if is_json || raw_body.trim_start().starts_with('{') || raw_body.trim_start().starts_with('[') {
                    serde_json::from_str::<serde_json::Value>(&raw_body)
                        .ok()
                        .and_then(|v| serde_json::to_string_pretty(&v).ok())
                        .unwrap_or_else(|| raw_body.clone())
                } else {
                    raw_body.clone()
                };
                (body, raw_body)
            };
            ResponseData {
                status_code,
                status_text,
                duration_ms: started.elapsed().as_millis() as i64,
                size_bytes,
                headers,
                body,
                raw_body,
                raw_bytes: bytes.to_vec(),
                suggest_filename,
                content_type,
                is_binary,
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
        raw_bytes: Vec::new(),
        suggest_filename: String::new(),
        content_type: String::new(),
        is_binary: false,
        error,
    }
}

/// 判断响应是否为二进制文件：二进制 MIME 或原始数据含 NUL / 非法 UTF-8 均按文件处理。
fn is_binary_content(content_type: &str, bytes: &[u8]) -> bool {
    if bytes.contains(&0) {
        return true;
    }
    let text_like = content_type.is_empty()
        || content_type.starts_with("text/")
        || matches!(
            content_type,
            "application/json"
                | "application/xml"
                | "application/javascript"
                | "application/x-www-form-urlencoded"
                | "image/svg+xml"
        )
        || content_type.ends_with("+json")
        || content_type.ends_with("+xml");
    if text_like {
        std::str::from_utf8(bytes).is_err()
    } else {
        true
    }
}

/// 推断下载文件名：Content-Disposition（含 RFC 5987）> URL 末段 > MIME 扩展名。
fn suggest_filename(disposition: &str, url: &reqwest::Url, content_type: &str) -> String {
    let from_disposition = parse_disposition_filename(disposition)
        .as_deref()
        .map(sanitize_name)
        .filter(|s| !s.is_empty());
    let from_url = url
        .path_segments()
        .and_then(|mut segs| segs.next_back())
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .map(|s| sanitize_name(&percent_decode(s)))
        .filter(|s| !s.is_empty());
    let mut name = from_disposition.or(from_url).unwrap_or_default();
    if Path::new(&name).extension().is_none() {
        if let Some(ext) = mime_guess::get_mime_extensions_str(content_type).and_then(|e| e.first().copied()) {
            name = format!("{name}.{ext}");
        }
    }
    if name.is_empty() || name == "." || name == ".." {
        let ext = mime_guess::get_mime_extensions_str(content_type)
            .and_then(|e| e.first().copied())
            .unwrap_or("bin");
        name = format!("response.{ext}");
    }
    name
}

fn parse_disposition_filename(disposition: &str) -> Option<String> {
    let starred = disposition.split(';').find_map(|part| {
        let (k, v) = part.trim().split_once('=')?;
        if !k.trim().eq_ignore_ascii_case("filename*") {
            return None;
        }
        let v = v.trim().trim_matches('"');
        let v = v.split_once("''").map(|(_, rest)| rest).unwrap_or(v);
        Some(percent_decode(v))
    });
    if starred.is_some() {
        return starred;
    }
    disposition.split(';').find_map(|part| {
        let (k, v) = part.trim().split_once('=')?;
        if k.trim().eq_ignore_ascii_case("filename") {
            Some(v.trim().trim_matches('"').to_string())
        } else {
            None
        }
    })
}

fn sanitize_name(raw: &str) -> String {
    let base = raw.rsplit(['\\', '/']).next().unwrap_or(raw);
    base.chars()
        .filter(|c| !c.is_control() && !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect::<String>()
        .trim()
        .trim_matches('.')
        .chars()
        .take(80)
        .collect()
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((h << 4) | l);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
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
