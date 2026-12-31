//! 进程内全功能点测（仅 `clicktest` feature 启用）。
//!
//! 通过框架公开的 `global_api::trigger_widget_event_by_id` / `WidgetFactory::dispatch_event`
//! 驱动 `.ui` 中已接线的全部回调，并对模型与 SQLite 状态做断言。
//! 沙箱桌面禁用 `SetCursorPos`/`SendInput` 时，这是与真实点击共用同一回调派发链的验收口径。

use std::sync::Arc;
use std::time::Duration;

use huiyu_gui::core::common::global_api;
use huiyu_gui::core::event::{Event, EventType};
use huiyu_gui::core::ui::WidgetFactory;
use huiyu_gui::huiyu_gui_ui::tree::tokenizer::{AttrValue, Component};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::Mutex;

use super::main_view::MainView;
use crate::model::TreeNode;
use crate::db::repository;
use crate::transfer;

type Steps = Arc<Mutex<Vec<Step>>>;

#[derive(serde::Serialize, Clone)]
struct Step {
    name: String,
    ok: bool,
    detail: String,
}

pub fn spawn() {
    // desktop_setup 在 UI 线程、尚未进入 Tokio runtime，故用独立线程 + runtime 驱动注入；
    // 回调本身由框架的 UiTaskOps 回投到 UI runtime，与真实点击共用同一派发链。
    std::thread::spawn(|| {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("clicktest runtime");
        rt.block_on(async {
            if let Err(e) = run().await {
                tracing::error!("[ClickTest] 异常: {e}");
            }
        });
    });
}

async fn run() -> Result<(), String> {
    let steps: Steps = Arc::new(Mutex::new(Vec::new()));
    if std::env::var("HUIYU_E2E_REAL").is_ok() {
        return run_real_backend(steps).await;
    }
    let port = spawn_http_stub().await?;

    // 等视图注册 + on_create 落盘完成
    let mut view_id = None;
    for _ in 0..100 {
        if let Some(id) = global_api::view_id_by_ui_name("ui/main") {
            let ready = view_field(id, |v| count_tree(&v.tree) > 10 && v.open_tabs.len() == 1 && !v.tree_stats.is_empty())
                .await.unwrap_or(false);
            if ready {
                view_id = Some(id);
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let view_id = view_id.ok_or_else(|| "ui/main 视图未就绪".to_string())?;
    let steps_c = steps.clone();

    let result = async {
        let (tabs, tree_len, skin, url) = snapshot(view_id).await?;
        check(&steps_c, "初始状态：首个请求标签与树就绪", tabs == 1 && tree_len > 10 && !url.is_empty(),
              format!("tabs={tabs}, tree={tree_len}, skin={skin}, url={url}")).await;

        // ---- 双击内联重命名：树节点 / 顶部 Tab（含 Esc 取消）----
        let rename_key = view_field(view_id, |v| {
            v.node_map.iter()
                .find(|(_, n)| n.name.as_deref() == Some("用户中心"))
                .map(|(k, _)| k.clone())
        }).await?.unwrap_or_default();
        let rename_old = view_field(view_id, |v| {
            v.node_map.get(&rename_key).and_then(|n| n.name.clone())
        }).await?.unwrap_or_default();
        let rename_new = format!("{rename_old}_CT");

        let tree_rect = (210.0_f32, 185.0_f32, 160.0_f32, 30.0_f32);
        let tree_dbl = dispatch(view_id, "collection_tree", EventType::DoubleClick, |e| e
            .with_pointer_pos(100.0, 200.0)
            .with_target_node(rename_key.clone(), Box::new(()))
            .with_inline_edit_rect(Some(tree_rect))).await;
        let tree_opened = wait_field(view_id, |v| {
            (v.rename_visible, v.inline_rename_id.clone(), v.rename_x, v.rename_y, v.rename_width, v.rename_height)
        }, |(vis, id, x, y, w, h)| {
            *vis && id == &rename_key
                && (*x, *y, *w, *h) == (210, 185, 160, 30)
        }).await;
        let esc = dispatch(view_id, "ctl_inline_rename_input", EventType::KeyDown,
            |e| e.with_value("Escape")).await;
        let cancelled = wait_field(view_id, |v| v.rename_visible, |vis| !*vis).await;
        let esc_unchanged = repository::load_nodes().await.map_err(|e| e.to_string())?
            .iter().any(|n| n.id.as_deref() == Some(rename_key.as_str()) && n.name.as_deref() == Some(rename_old.as_str()));
        check(&steps_c, "树节点双击内联编辑与 Esc 取消",
              tree_dbl && tree_opened.is_ok() && esc && cancelled.is_ok() && esc_unchanged,
              format!("dbl={tree_dbl}, opened={:?}, esc={esc}, unchanged={esc_unchanged}", tree_opened.is_ok())).await;

        let tree_dbl2 = dispatch(view_id, "collection_tree", EventType::DoubleClick, |e| e
            .with_pointer_pos(100.0, 200.0)
            .with_target_node(rename_key.clone(), Box::new(()))
            .with_inline_edit_rect(Some(tree_rect))).await;
        let reopened = wait_field(view_id, |v| (v.rename_visible, v.rename_focused),
            |(vis, foc)| *vis && *foc).await;
        let edit_input = dispatch(view_id, "ctl_inline_rename_input", EventType::Input,
            |e| e.with_value(rename_new.clone())).await;
        let input_state = wait_field(view_id, |v| (v.rename_value.clone(), v.inline_rename_id.clone()),
            |(val, id)| val == &rename_new && id == &rename_key).await;
        let edit_confirm = dispatch(view_id, "ctl_inline_rename_input", EventType::Confirm,
            |e| e.with_value(rename_new.clone())).await;
        let tree_renamed = wait_field(view_id, |v| {
            v.node_map.get(&rename_key).and_then(|n| n.name.clone())
        }, |name| name.as_deref() == Some(&rename_new)).await;
        let tree_db = repository::load_nodes().await.map_err(|e| e.to_string())?
            .iter().any(|n| n.id.as_deref() == Some(rename_key.as_str()) && n.name.as_deref() == Some(rename_new.as_str()));
        check(&steps_c, "树节点双击改名并落库",
              tree_dbl2 && reopened.is_ok() && edit_input && edit_confirm && tree_renamed.is_ok() && tree_db,
              format!("{rename_old} → {rename_new}, dbl={tree_dbl2}, reopened={:?}, input={edit_input}, state={:?}, confirm={edit_confirm}, renamed={:?}, db={tree_db}",
                      reopened.is_ok(), input_state.is_ok(), tree_renamed.is_ok())).await;
        let _ = repository::rename_node(&rename_key, &rename_old).await;

        // 双击改名后点击别处（@blur）：失焦并立即落库
        let blur_name = format!("{rename_old}_BLUR");
        let blur_dbl = dispatch(view_id, "collection_tree", EventType::DoubleClick, |e| e
            .with_pointer_pos(100.0, 200.0)
            .with_target_node(rename_key.clone(), Box::new(()))
            .with_inline_edit_rect(Some(tree_rect))).await;
        let blur_opened = wait_field(view_id, |v| (v.rename_visible, v.inline_rename_id.clone()),
            |(vis, id)| *vis && id == &rename_key).await;
        let blur_input = dispatch(view_id, "ctl_inline_rename_input", EventType::Input,
            |e| e.with_value(blur_name.clone())).await;
        let blur_evt = dispatch(view_id, "ctl_inline_rename_input", EventType::Blur,
            |e| e.with_value(blur_name.clone())).await;
        let blur_closed = wait_field(view_id, |v| (v.rename_visible, v.rename_focused, v.inline_rename_id.clone()),
            |(vis, foc, id)| !*vis && !*foc && id.is_empty()).await;
        let blur_db = repository::load_nodes().await.map_err(|e| e.to_string())?
            .iter().any(|n| n.id.as_deref() == Some(rename_key.as_str()) && n.name.as_deref() == Some(blur_name.as_str()));
        check(&steps_c, "树节点双击改名后失焦保存",
              blur_dbl && blur_opened.is_ok() && blur_input && blur_evt && blur_closed.is_ok() && blur_db,
              format!("dbl={blur_dbl}, opened={:?}, input={blur_input}, blur={blur_evt}, closed={:?}, db={blur_db}",
                      blur_opened.is_ok(), blur_closed.is_ok())).await;
        let _ = repository::rename_node(&rename_key, &rename_old).await;

        let tab_key = view_field(view_id, |v| v.open_tabs.first().map(|t| t.key.clone()))
            .await?.unwrap_or_default();
        let tab_old = view_field(view_id, |v| {
            v.node_map.get(&tab_key).and_then(|n| n.name.clone())
        }).await?.unwrap_or_default();
        let tab_new = format!("{tab_old}_CT");
        let tab_rect = (360.0_f32, 50.0_f32, 140.0_f32, 38.0_f32);
        let tab_dbl = dispatch(view_id, "req_tab_strip", EventType::DoubleClick, |e| e
            .with_pointer_pos(360.0, 75.0)
            .with_item(0, String::new())
            .with_inline_edit_rect(Some(tab_rect))).await;
        let tab_opened = wait_field(view_id, |v| {
            (v.rename_visible, v.inline_rename_id.clone(), v.rename_focused,
             v.rename_x, v.rename_y, v.rename_width, v.rename_height)
        }, |(vis, id, foc, x, y, w, h)| {
            *vis && id == &tab_key && *foc
                && (*x, *y, *w, *h) == (360, 50, 140, 38)
        }).await;
        let tab_input = dispatch(view_id, "ctl_inline_rename_input", EventType::Input,
            |e| e.with_value(tab_new.clone())).await;
        let tab_input_state = wait_field(view_id, |v| (v.rename_value.clone(), v.inline_rename_id.clone()),
            |(val, id)| val == &tab_new && id == &tab_key).await;
        let tab_confirm = dispatch(view_id, "ctl_inline_rename_input", EventType::Confirm,
            |e| e.with_value(tab_new.clone())).await;
        let tab_renamed = wait_field(view_id, |v| v.open_tabs.first().map(|t| t.title.clone()),
            |title| title.as_deref() == Some(&tab_new)).await;
        let tab_db_node = repository::load_nodes().await.map_err(|e| e.to_string())?
            .iter().any(|n| n.id.as_deref() == Some(tab_key.as_str()) && n.name.as_deref() == Some(tab_new.as_str()));
        let tab_db_req = repository::load_requests().await.map_err(|e| e.to_string())?
            .iter().any(|r| r.id.as_deref() == Some(tab_key.as_str()) && r.name.as_deref() == Some(tab_new.as_str()));
        check(&steps_c, "顶部请求 Tab 双击改名并同步落库",
              tab_dbl && tab_opened.is_ok() && tab_input && tab_input_state.is_ok() && tab_confirm
                  && tab_renamed.is_ok() && tab_db_node && tab_db_req,
              format!("{tab_old} → {tab_new}, dbl={tab_dbl}, opened={:?}, input={tab_input}, state={:?}, confirm={tab_confirm}, renamed={:?}, node={tab_db_node}, req={tab_db_req}",
                      tab_opened.is_ok(), tab_input_state.is_ok(), tab_renamed.is_ok())).await;
        let _ = repository::rename_node(&tab_key, &tab_old).await;

        // 顶部 Tab 改名后点击别处（@blur）：失焦并同步落库
        let tab_blur = format!("{tab_old}_BLUR");
        let tab_blur_dbl = dispatch(view_id, "req_tab_strip", EventType::DoubleClick, |e| e
            .with_pointer_pos(360.0, 75.0)
            .with_item(0, String::new())
            .with_inline_edit_rect(Some(tab_rect))).await;
        let tab_blur_opened = wait_field(view_id, |v| (v.rename_visible, v.inline_rename_id.clone()),
            |(vis, id)| *vis && id == &tab_key).await;
        let tab_blur_input = dispatch(view_id, "ctl_inline_rename_input", EventType::Input,
            |e| e.with_value(tab_blur.clone())).await;
        let tab_blur_evt = dispatch(view_id, "ctl_inline_rename_input", EventType::Blur,
            |e| e.with_value(tab_blur.clone())).await;
        let tab_blur_closed = wait_field(view_id, |v| (v.rename_visible, v.rename_focused),
            |(vis, foc)| !*vis && !*foc).await;
        let tab_blur_title = view_field(view_id, |v| v.open_tabs.first().map(|t| t.title.clone()))
            .await?.unwrap_or_default();
        let tab_blur_db = repository::load_requests().await.map_err(|e| e.to_string())?
            .iter().any(|r| r.id.as_deref() == Some(tab_key.as_str()) && r.name.as_deref() == Some(tab_blur.as_str()));
        check(&steps_c, "顶部请求 Tab 双击改名后失焦保存",
              tab_blur_dbl && tab_blur_opened.is_ok() && tab_blur_input && tab_blur_evt
                  && tab_blur_closed.is_ok() && tab_blur_title == tab_blur && tab_blur_db,
              format!("dbl={tab_blur_dbl}, opened={:?}, input={tab_blur_input}, blur={tab_blur_evt}, closed={:?}, title={tab_blur_title}, db={tab_blur_db}",
                      tab_blur_opened.is_ok(), tab_blur_closed.is_ok())).await;
        let _ = repository::rename_node(&tab_key, &tab_old).await;

        // ---- 换肤 ----
        for (key, label) in [("green", "护眼绿"), ("purple", "典雅紫"), ("dark", "暗夜黑"), ("blue", "默认蓝")] {
            let accepted = dispatch(view_id, "ctl_skin_click", EventType::Click, |e| e
                .with_value("on_skin_click")
                .with_repeater_item(Some(key.into()), 0, Box::new(()))).await;
            let cur = wait_field(view_id, |v| v.skin_name.clone(), |s| s == label).await.unwrap_or_default();
            check(&steps_c, &format!("换肤 → {label}"), accepted && cur == label,
                  format!("accepted={accepted}, skin={cur}")).await;
        }

        // ---- 帮助弹窗 ----
        let help = emit(view_id, "ctl_show_help", EventType::Click).await;
        let help_close = emit(view_id, "help_dialog", EventType::Confirm).await;
        check(&steps_c, "帮助弹窗打开与关闭", help && help_close,
              format!("open={help}, confirm={help_close}")).await;

        // ---- 树过滤与清除 ----
        let filter = dispatch(view_id, "tree_search", EventType::Input, |e| e.with_value("订单")).await;
        let filtered = wait_field(view_id, |v| count_tree(&v.tree), |n| *n < tree_len).await;
        check(&steps_c, "集合树过滤「订单」", filter && filtered.is_ok(),
              format!("accepted={filter}, tree {tree_len} → {:?}", filtered)).await;
        let clear = dispatch(view_id, "tree_search", EventType::Clear, |e| e).await;
        let restored = wait_field(view_id, |v| count_tree(&v.tree), |n| *n == tree_len).await;
        check(&steps_c, "清除过滤", clear && restored.is_ok(),
              format!("accepted={clear}, tree={:?}", restored)).await;

        // ---- 展开 / 收起 ----
        let collapse = emit(view_id, "ctl_collapse_all", EventType::Click).await;
        let kc = wait_field(view_id, |v| v.tree_expanded_keys.clone(), |s| s.contains("__collapse_")).await;
        let expand = emit(view_id, "ctl_expand_all", EventType::Click).await;
        let ke = wait_field(view_id, |v| v.tree_expanded_keys.clone(), |s| s.contains("__expand_")).await;
        check(&steps_c, "收起全部 / 展开全部", collapse && expand && kc.is_ok() && ke.is_ok(),
              format!("collapse={collapse}/{:?}, expand={expand}/{:?}", kc.is_ok(), ke.is_ok())).await;

        // ---- 方法 / URL ----
        let method = dispatch(view_id, "method_select", EventType::Change, |e| e.with_value("GET")).await;
        let url = dispatch(view_id, "url_input", EventType::Input,
            |e| e.with_value(format!("http://127.0.0.1:{port}/echo?a=1"))).await;
        let (m, u) = wait_field(view_id, |v| (v.method.clone(), v.url.clone()),
            |(m, u)| m == "GET" && u.contains("/echo")).await.unwrap_or_default();
        check(&steps_c, "方法选择与地址输入", method && url && m == "GET" && u.contains("/echo"),
              format!("{m} {u}")).await;

        // ---- Params ----
        let n_params = view_field(view_id, |v| v.params.len()).await?;
        let add_param = emit(view_id, "ctl_param_add", EventType::Click).await;
        let n_params2 = wait_field(view_id, |v| v.params.len(), |n| *n == n_params + 1).await;
        let row_id = view_field(view_id, |v| v.params.last().unwrap().id.clone()).await?;
        let pk = dispatch(view_id, "ctl_param_key_input", EventType::Input, |e| e
            .with_repeater_item(Some(row_id.clone()), n_params, Box::new(()))
            .with_value("token")).await;
        let pv = dispatch(view_id, "ctl_param_value_input", EventType::Input, |e| e
            .with_repeater_item(Some(row_id.clone()), n_params, Box::new(()))
            .with_value("abc123")).await;
        let (k, v) = wait_field(view_id, |v| {
            let last = v.params.last().unwrap();
            (last.k.clone(), last.v.clone())
        }, |(k, v)| k == "token" && v == "abc123").await.unwrap_or_default();
        check(&steps_c, "Params 增行与键值输入",
              add_param && n_params2.is_ok() && pk && pv && k == "token" && v == "abc123",
              format!("n={n_params}→{n_params2:?}, {k}={v}")).await;

        let toggle = dispatch(view_id, "ctl_param_toggle", EventType::Change, |e| e
            .with_repeater_item(Some(row_id.clone()), n_params, Box::new(()))
            .with_value(false)).await;
        let off = wait_field(view_id, |v| v.params.last().unwrap().enabled, |n| *n == 0).await;
        let toggle_back = dispatch(view_id, "ctl_param_toggle", EventType::Change, |e| e
            .with_repeater_item(Some(row_id.clone()), n_params, Box::new(()))
            .with_value(true)).await;
        let on = wait_field(view_id, |v| v.params.last().unwrap().enabled, |n| *n == 1).await;
        check(&steps_c, "Params 启用开关", toggle && toggle_back && off.is_ok() && on.is_ok(),
              format!("false→{off:?}, true→{on:?}")).await;

        let remove = dispatch(view_id, "ctl_param_remove", EventType::Click, |e| e
            .with_repeater_item(Some(row_id.clone()), n_params, Box::new(()))).await;
        let removed = wait_field(view_id, |v| v.params.len(), |n| *n == n_params).await;
        check(&steps_c, "Params 删除行", remove && removed.is_ok(),
              format!("accepted={remove}, {}→{:?}", n_params + 1, removed)).await;

        // ---- Headers ----
        let n_hdr = view_field(view_id, |v| v.headers.len()).await?;
        let hdr_add = emit(view_id, "ctl_header_add", EventType::Click).await;
        let hdr_added = wait_field(view_id, |v| v.headers.len(), |n| *n == n_hdr + 1).await;
        let hdr_id = view_field(view_id, |v| v.headers.last().unwrap().id.clone()).await?;
        let hdr_key = dispatch(view_id, "ctl_header_key_input", EventType::Input, |e| e
            .with_repeater_item(Some(hdr_id.clone()), n_hdr, Box::new(()))
            .with_value("X-Test")).await;
        let hdr_val = dispatch(view_id, "ctl_header_value_input", EventType::Input, |e| e
            .with_repeater_item(Some(hdr_id.clone()), n_hdr, Box::new(()))
            .with_value("ok")).await;
        let (hk, hv) = wait_field(view_id, |v| {
            let last = v.headers.last().unwrap();
            (last.k.clone(), last.v.clone())
        }, |(k, v)| k == "X-Test" && v == "ok").await.unwrap_or_default();
        let hdr_remove = dispatch(view_id, "ctl_header_remove", EventType::Click, |e| e
            .with_repeater_item(Some(hdr_id.clone()), n_hdr, Box::new(()))).await;
        let hdr_removed = wait_field(view_id, |v| v.headers.len(), |n| *n == n_hdr).await;
        check(&steps_c, "Headers 增/改/删", hdr_add && hdr_key && hdr_val && hdr_remove
              && hdr_added.is_ok() && hdr_removed.is_ok() && hk == "X-Test" && hv == "ok",
              format!("{hk}={hv}, n={n_hdr}→{hdr_added:?}→{hdr_removed:?}")).await;

        // ---- 保存 ----
        let save = emit(view_id, "ctl_save_request", EventType::Click).await;
        let saved_url = wait_field(view_id, |v| v.url.clone(), |u| u.contains("/echo")).await;
        check(&steps_c, "保存请求", save && saved_url.is_ok(),
              format!("accepted={save}, url={:?}", saved_url)).await;

        // ---- 发送 200 + 回显 ----
        let send = emit(view_id, "ctl_send", EventType::Click).await;
        let body = wait_field(view_id, |v| v.response_body.clone(), |b| b.contains("echo")).await;
        let (status, data_status) = view_field(view_id, |v| (v.status_label.clone(), v.data_status.clone())).await?;
        check(&steps_c, "发送真实 HTTP（200 OK）", send && body.is_ok() && status.contains("200") && data_status == "ok",
              format!("status={status}, state={data_status}, body_len={:?}", body.as_ref().map(|s| s.len()))).await;

        // ---- 原始 / 美化 ----
        let pretty = dispatch(view_id, "ctl_toggle_pretty", EventType::Click,
            |e| e.with_value("on_toggle_pretty")).await;
        let t1 = wait_field(view_id, |v| v.pretty_toggle_text.clone(), |s| s == "原始").await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        let mut pretty2 = false;
        let mut t2 = Err("等待状态超时".into());
        for _ in 0..3 {
            pretty2 = dispatch(view_id, "ctl_toggle_pretty", EventType::Click,
                |e| e.with_value("on_toggle_pretty")).await;
            t2 = wait_field(view_id, |v| v.pretty_toggle_text.clone(), |s| s == "美化").await;
            if t2.is_ok() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        let dbg = view_field(view_id, |v| {
            (v.response_pretty, v.pretty_toggle_text.clone(), v.meta_text.clone(), v.response_body.len())
        }).await?;
        check(&steps_c, "响应原始/美化切换", pretty && pretty2 && t1.is_ok() && t2.is_ok(),
              format!("accepted={pretty}/{pretty2}, {:?} / {:?}, state={dbg:?}", t1, t2)).await;

        // ---- 复制 ----
        let copy = emit(view_id, "ctl_copy_response", EventType::Click).await;
        check(&steps_c, "复制响应", copy, format!("accepted={copy}")).await;

        // ---- 404 / 500 ----
        let url404 = dispatch(view_id, "url_input", EventType::Input,
            |e| e.with_value(format!("http://127.0.0.1:{port}/notfound"))).await;
        emit(view_id, "ctl_send", EventType::Click).await;
        let s404 = wait_field(view_id, |v| v.status_label.clone(), |s| s.contains("404")).await;
        let d404 = view_field(view_id, |v| v.data_status.clone()).await?;
        check(&steps_c, "404 状态语义 err", url404 && s404.is_ok() && d404 == "err",
              format!("{:?} / {d404}", s404)).await;

        let url500 = dispatch(view_id, "url_input", EventType::Input,
            |e| e.with_value(format!("http://127.0.0.1:{port}/error"))).await;
        emit(view_id, "ctl_send", EventType::Click).await;
        let s500 = wait_field(view_id, |v| v.status_label.clone(), |s| s.contains("500")).await;
        let d500 = view_field(view_id, |v| v.data_status.clone()).await?;
        check(&steps_c, "500 状态语义 err", url500 && s500.is_ok() && d500 == "err",
              format!("{:?} / {d500}", s500)).await;

        // ---- 历史 ----
        let hist_count = view_field(view_id, |v| v.current_history.len()).await?;
        let card = dispatch(view_id, "ctl_history_card_click", EventType::Click,
            |e| e.with_repeater_item(Some("__none__".into()), 0, Box::new(()))).await;
        let cleared = emit(view_id, "ctl_clear_history", EventType::Click).await;
        let hist_after = wait_field(view_id, |v| v.current_history.len(), |n| *n == 0).await;
        check(&steps_c, "历史写入与清空", hist_count >= 3 && cleared && hist_after.is_ok(),
              format!("card={card}, before={hist_count}, after={:?}", hist_after)).await;

        // ---- 环境变量 ----
        let env_n = view_field(view_id, |v| v.env_vars.len()).await?;
        let env_add = emit(view_id, "ctl_env_add", EventType::Click).await;
        let env_added = wait_field(view_id, |v| v.env_vars.len(), |n| *n == env_n + 1).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        let env_id = view_field(view_id, |v| v.env_vars.last().unwrap().id.clone()).await?;
        let env_key = dispatch(view_id, "ctl_env_key_input", EventType::Input, |e| e
            .with_repeater_item(Some(env_id.clone()), env_n, Box::new(()))
            .with_value("baseUrl")).await;
        let env_val = dispatch(view_id, "ctl_env_value_input", EventType::Input, |e| e
            .with_repeater_item(Some(env_id.clone()), env_n, Box::new(()))
            .with_value(format!("http://127.0.0.1:{port}"))).await;
        let (ek, ev) = wait_field(view_id, |v| {
            let last = v.env_vars.last().unwrap();
            (last.k.clone(), last.v.clone())
        }, |(k, val)| k == "baseUrl" && val.contains("127.0.0.1"))
            .await.unwrap_or_default();
        let mid = view_field(view_id, |v| v.env_vars.iter().map(|x| format!("{}:{}:{}", x.id, x.k, x.v)).collect::<Vec<_>>()).await?;
        tracing::info!("[ClickTest] ENV-DIAG accepted={env_key}/{env_val} state={mid:?}");
        let env_remove = dispatch(view_id, "ctl_env_remove", EventType::Click, |e| e
            .with_repeater_item(Some(env_id.clone()), env_n, Box::new(()))).await;
        let env_removed = wait_field(view_id, |v| v.env_vars.len(), |n| *n == env_n).await;
        let dbg = view_field(view_id, |v| {
            v.env_vars.iter().map(|x| format!("{}:{}:{}", x.id, x.k, x.v)).collect::<Vec<_>>()
        }).await?;
        check(&steps_c, "环境变量增/改/删", env_add && env_key && env_val && env_remove
              && env_added.is_ok() && env_removed.is_ok() && ek == "baseUrl" && ev.contains("127.0.0.1"),
              format!("accepted={env_key}/{env_val}, want_id={env_id}, n={env_n}, state={dbg:?}")).await;

        // ---- 新建文件夹 / 请求 ----
        let nodes_before = repository::load_nodes().await?.len();
        let new_folder = emit(view_id, "ctl_new_folder", EventType::Click).await;
        let dlg_input = dispatch(view_id, "dlg_name_input", EventType::Input, |e| e.with_value("点测文件夹")).await;
        let dlg_text = wait_field(view_id, |v| v.dlg_input.clone(), |s| s == "点测文件夹").await;
        let dlg_ok = emit(view_id, "name_dialog", EventType::Confirm).await;
        let nodes_after = wait_nodes(nodes_before + 1).await;
        check(&steps_c, "新建文件夹（弹窗 + 落库）", new_folder && dlg_input && dlg_ok
              && dlg_text.is_ok() && nodes_after.is_ok(),
              format!("click={new_folder}/{dlg_input}/{dlg_ok}, dlg={dlg_text:?}, nodes {nodes_before}→{nodes_after:?}")).await;

        let new_req = emit(view_id, "ctl_new_request", EventType::Click).await;
        let dlg_input2 = dispatch(view_id, "dlg_name_input", EventType::Input, |e| e.with_value("点测请求")).await;
        let dlg_text2 = wait_field(view_id, |v| v.dlg_input.clone(), |s| s == "点测请求").await;
        let dlg_ok2 = emit(view_id, "name_dialog", EventType::Confirm).await;
        let nodes_after2 = wait_nodes(nodes_after.unwrap_or(nodes_before + 1) + 1).await;
        let tabs2 = wait_field(view_id, |v| v.open_tabs.len(), |n| *n >= 2).await;
        check(&steps_c, "新建请求（弹窗 + 打开标签）", new_req && dlg_input2 && dlg_ok2
              && dlg_text2.is_ok() && nodes_after2.is_ok() && tabs2.is_ok(),
              format!("click={new_req}/{dlg_input2}/{dlg_ok2}, nodes={nodes_after2:?}, tabs={tabs2:?}")).await;

        // ---- 标签切换 / 关闭 ----
        let tab_change = dispatch(view_id, "req_tab_strip", EventType::Change, |e| e.with_item_index(0)).await;
        let idx = wait_field(view_id, |v| v.active_tab_index, |n| *n == 0).await;
        check(&steps_c, "请求标签切换", tab_change && idx.is_ok(),
              format!("accepted={tab_change}, idx={idx:?}")).await;
        let tab_close = dispatch(view_id, "req_tab_strip", EventType::Close, |e| e.with_item_index(1)).await;
        let tabs3 = wait_field(view_id, |v| v.open_tabs.len(), |n| *n == 1).await;
        check(&steps_c, "请求标签关闭", tab_close && tabs3.is_ok(),
              format!("accepted={tab_close}, tabs={tabs3:?}")).await;

        // ---- 右键菜单 / 重命名 / 删除 ----
        let ctx = dispatch(view_id, "collection_tree", EventType::ContextMenu, |e| {
            e.with_pointer_pos(120.0, 168.0).with_target_node("__none__".into(), Box::new(()))
        }).await;
        let menu = dispatch(view_id, "ctl_tree_menu_select", EventType::Select, |e| e.with_value("重命名")).await;
        check(&steps_c, "树右键菜单与选择", ctx && menu,
              format!("ctx={ctx}, menu={menu}")).await;

        // ---- Body 类型与内容 ----
        let body_type = dispatch(view_id, "ctl_body_type_change", EventType::Change,
            |e| e.with_value("json")).await;
        let body_input = dispatch(view_id, "body_input", EventType::Input,
            |e| e.with_value("{\"ping\":1}")).await;
        let (bt, bv) = wait_field(view_id, |v| (v.body_type.clone(), v.body.clone()),
            |(t, b)| t == "json" && b.contains("ping")).await.unwrap_or_default();
        check(&steps_c, "Body 类型与内容编辑", body_type && body_input && bt == "json" && bv.contains("ping"),
              format!("accepted={body_type}/{body_input}, {bt}, {bv}")).await;

        // ---- Auth 类型与 Token ----
        let auth_type = dispatch(view_id, "ctl_auth_type_change", EventType::Change,
            |e| e.with_child_handler("on_auth_type_change").with_value("bearer")).await;
        let auth_val = dispatch(view_id, "ctl_auth_value_input", EventType::Input,
            |e| e.with_child_handler("on_auth_value_input").with_value("demo-token")).await;
        let (at, av, hint) = wait_field(view_id, |v| (v.auth_type.clone(), v.auth_value.clone(), v.auth_hint.clone()),
            |(t, val, h)| t == "bearer" && val == "demo-token" && h.contains("demo-token")).await.unwrap_or_default();
        check(&steps_c, "Auth 类型与 Token", auth_type && auth_val && at == "bearer" && av == "demo-token" && hint.contains("demo-token"),
              format!("accepted={auth_type}/{auth_val}, {at}, {av}, hint={hint}")).await;

        // ---- 新建独立请求弹窗取消 ----
        let standalone = emit(view_id, "ctl_new_standalone", EventType::Click).await;
        let cancel = emit(view_id, "name_dialog", EventType::Cancel).await;
        check(&steps_c, "新建独立请求与取消弹窗", standalone && cancel,
              format!("open={standalone}, cancel={cancel}")).await;

        // ---- 重命名 / 删除节点 ----
        let target = repository::load_nodes().await?
            .into_iter().find(|n| n.node_type.as_deref() == Some("request"))
            .and_then(|n| n.id).ok_or_else(|| "无请求节点".to_string())?;
        let ctx_rename = dispatch(view_id, "collection_tree", EventType::ContextMenu, |e| {
            e.with_pointer_pos(120.0, 168.0).with_target_node(target.clone(), Box::new(()))
        }).await;
        let pick_rename = dispatch(view_id, "ctl_tree_menu_select", EventType::Select,
            |e| e.with_value("重命名")).await;
        let rename_input = dispatch(view_id, "dlg_name_input", EventType::Input,
            |e| e.with_value("点测重命名")).await;
        let rename_ok = emit(view_id, "name_dialog", EventType::Confirm).await;
        let renamed = wait_field(view_id, |v| v.node_map.get(&target).and_then(|n| n.name.clone()).unwrap_or_default(),
            |s| s == "点测重命名").await;
        check(&steps_c, "右键重命名节点", ctx_rename && pick_rename && rename_input && rename_ok && renamed.is_ok(),
              format!("ok={ctx_rename}/{pick_rename}/{rename_input}/{rename_ok}, name={renamed:?}")).await;

        let nodes_before_del = repository::load_nodes().await?.len();
        let ctx_del = dispatch(view_id, "collection_tree", EventType::ContextMenu, |e| {
            e.with_pointer_pos(120.0, 168.0).with_target_node(target.clone(), Box::new(()))
        }).await;
        let pick_del = dispatch(view_id, "ctl_tree_menu_select", EventType::Select,
            |e| e.with_value("删除")).await;
        let deleted = wait_nodes_below(nodes_before_del).await;
        check(&steps_c, "右键删除节点（级联）", ctx_del && pick_del && deleted.is_ok(),
              format!("ok={ctx_del}/{pick_del}, nodes {nodes_before_del}→{deleted:?}")).await;

        // ---- 右键请求节点：直接在其下新建子文件夹与子请求 ----
        let nodes_now = repository::load_nodes().await?;
        let host_req = nodes_now.iter()
            .find(|n| n.node_type.as_deref() == Some("request"))
            .and_then(|n| n.id.clone()).ok_or_else(|| "无请求节点".to_string())?;
        let host_name = nodes_now.iter()
            .find(|n| n.id.as_deref() == Some(&host_req))
            .and_then(|n| n.name.clone()).unwrap_or_default();
        let ctx_child = dispatch(view_id, "collection_tree", EventType::ContextMenu, |e| {
            e.with_pointer_pos(120.0, 168.0).with_target_node(host_req.clone(), Box::new(()))
        }).await;
        let pick_folder = dispatch(view_id, "ctl_tree_menu_select", EventType::Select,
            |e| e.with_value("新建子文件夹")).await;
        let hint_ok = wait_field(view_id, |v| v.dlg_hint.clone(), |h| h.contains(&host_name)).await;
        let folder_input = dispatch(view_id, "dlg_name_input", EventType::Input,
            |e| e.with_value("请求下子文件夹")).await;
        let folder_ok = emit(view_id, "name_dialog", EventType::Confirm).await;
        let folder_id = wait_field(view_id, |v| {
            v.node_map.values().find(|n| n.name.as_deref() == Some("请求下子文件夹"))
                .and_then(|n| n.id.clone()).unwrap_or_default()
        }, |s| !s.is_empty()).await;
        let folder_parent = if let Ok(ref id) = folder_id {
            repository::load_nodes().await?.into_iter()
                .find(|n| n.id.as_deref() == Some(id))
                .and_then(|n| n.parent_id).unwrap_or_default()
        } else { String::new() };

        let ctx_child2 = dispatch(view_id, "collection_tree", EventType::ContextMenu, |e| {
            e.with_pointer_pos(120.0, 168.0).with_target_node(host_req.clone(), Box::new(()))
        }).await;
        let pick_req = dispatch(view_id, "ctl_tree_menu_select", EventType::Select,
            |e| e.with_value("新建请求")).await;
        let req_input = dispatch(view_id, "dlg_name_input", EventType::Input,
            |e| e.with_value("请求下子请求")).await;
        let req_ok = emit(view_id, "name_dialog", EventType::Confirm).await;
        let child_req_id = wait_field(view_id, |v| {
            v.node_map.values().find(|n| n.name.as_deref() == Some("请求下子请求"))
                .and_then(|n| n.id.clone()).unwrap_or_default()
        }, |s| !s.is_empty()).await;
        let child_req_parent = if let Ok(ref id) = child_req_id {
            repository::load_nodes().await?.into_iter()
                .find(|n| n.id.as_deref() == Some(id))
                .and_then(|n| n.parent_id).unwrap_or_default()
        } else { String::new() };
        check(&steps_c, "右键请求节点新建子文件夹与子请求",
              ctx_child && pick_folder && hint_ok.is_ok() && folder_input && folder_ok
                  && folder_parent == host_req
                  && ctx_child2 && pick_req && req_input && req_ok
                  && child_req_parent == host_req,
              format!("hint={hint_ok:?}, folder_parent={folder_parent:?}, req_parent={child_req_parent:?}, host={host_req}")).await;

        // 清理新建子项，恢复测试数据库与标签状态
        for temp_id in [folder_id.ok(), child_req_id.ok()].into_iter().flatten() {
            let _ = dispatch(view_id, "collection_tree", EventType::ContextMenu, |e| {
                e.with_pointer_pos(120.0, 168.0).with_target_node(temp_id.clone(), Box::new(()))
            }).await;
            let _ = dispatch(view_id, "ctl_tree_menu_select", EventType::Select,
                |e| e.with_value("删除")).await;
        }
        let _ = wait_field(view_id, |v| {
            v.node_map.values().any(|n| {
                matches!(n.name.as_deref(), Some("请求下子文件夹") | Some("请求下子请求"))
            })
        }, |b| !*b).await;

        // ---- form-data 文件上传（真实 multipart 上传到本地 stub） ----
        let upload_dir = std::env::temp_dir().join("huiyu_clicktest");
        std::fs::create_dir_all(&upload_dir).map_err(|e| e.to_string())?;
        let upload_file = upload_dir.join("hello.txt");
        std::fs::write(&upload_file, b"hello-from-file").map_err(|e| e.to_string())?;
        let upload_path = upload_file.to_string_lossy().to_string();

        let bt_form = dispatch(view_id, "ctl_body_type_change", EventType::Change,
            |e| e.with_value("form-data")).await;
        tokio::time::sleep(Duration::from_millis(600)).await;
        let n_form = view_field(view_id, |v| v.form_fields.len()).await?;
        let form_add1 = emit(view_id, "ctl_form_add", EventType::Click).await;
        let added1 = wait_field(view_id, |v| v.form_fields.len(), |n| *n == n_form + 1).await;
        let fid1 = view_field(view_id, |v| v.form_fields.last().unwrap().id.clone()).await?;
        let k1 = dispatch(view_id, "ctl_form_key_input", EventType::Input, |e| e
            .with_repeater_item(Some(fid1.clone()), n_form, Box::new(()))
            .with_value("uid")).await;
        let v1 = dispatch(view_id, "ctl_form_value_input", EventType::Input, |e| e
            .with_repeater_item(Some(fid1.clone()), n_form, Box::new(()))
            .with_value("1001")).await;
        let form_add2 = emit(view_id, "ctl_form_add", EventType::Click).await;
        let added2 = wait_field(view_id, |v| v.form_fields.len(), |n| *n == n_form + 2).await;
        let fid2 = view_field(view_id, |v| v.form_fields.last().unwrap().id.clone()).await?;
        let idx2 = n_form + 1;
        let k2 = dispatch(view_id, "ctl_form_key_input", EventType::Input, |e| e
            .with_repeater_item(Some(fid2.clone()), idx2, Box::new(()))
            .with_value("avatar")).await;
        let kind2 = dispatch(view_id, "ctl_form_kind_toggle", EventType::Click, |e| e
            .with_repeater_item(Some(fid2.clone()), idx2, Box::new(()))).await;
        let pick2 = dispatch(view_id, "ctl_form_pick_file", EventType::Click, |e| e
            .with_value("on_form_pick_file")
            .with_old_value(upload_path.clone())
            .with_repeater_item(Some(fid2.clone()), idx2, Box::new(()))).await;
        let form_state = wait_field(view_id, |v| {
            let f = v.form_fields.last().unwrap();
            (f.kind.clone(), f.file_name.clone(), f.display.clone())
        }, |(k, n, d)| k == "file" && n == "hello.txt" && d == "hello.txt").await;
        emit(view_id, "ctl_save_request", EventType::Click).await;
        let url_upload = dispatch(view_id, "url_input", EventType::Input,
            |e| e.with_value(format!("http://127.0.0.1:{port}/upload"))).await;
        emit(view_id, "ctl_send", EventType::Click).await;
        let uploaded = wait_field(view_id, |v| v.response_body.clone(), |b| {
            let compact: String = b.chars().filter(|c| !c.is_whitespace()).collect();
            compact.contains("\"has_file\":true") && compact.contains("\"has_text\":true")
        }).await;
        check(&steps_c, "form-data 文件上传（multipart）",
              bt_form && form_add1 && form_add2 && k1 && v1 && k2 && kind2 && pick2 && url_upload
              && added1.is_ok() && added2.is_ok() && form_state.is_ok() && uploaded.is_ok(),
              format!("added={added1:?}/{added2:?}, state={form_state:?}, resp={:?}", uploaded)).await;
        let _ = std::fs::remove_file(&upload_file);
        let _ = std::fs::remove_dir(&upload_dir);

        // ---- 导入 / 导出菜单与 JSON / Markdown 生成 ----
        let io_menu = emit(view_id, "ctl_io_menu", EventType::Click).await;
        let exported = repository::export_collection(None).await;
        let json = exported.as_ref().ok().and_then(|f| transfer::to_json(f).ok());
        let parsed = json.as_deref().and_then(|s| transfer::parse_collection(s).ok());
        let md = exported.as_ref().ok().map(transfer::render_markdown);
        let io_ok = io_menu
            && json.as_deref().is_some_and(|s| s.contains("\"type\": \"request\"") && s.contains("\"kind\": \"file\""))
            && parsed.as_ref().is_some_and(|f| f.stats().1 > 0)
            && md.as_deref().is_some_and(|s| s.contains("## 接口目录") && s.contains("#### form-data 表单字段") && s.contains("curl -X"));
        check(&steps_c, "导入/导出菜单与 JSON/Markdown 生成", io_ok,
              format!("menu={io_menu}, json_len={:?}, md_len={:?}", json.as_ref().map(|s| s.len()), md.as_ref().map(|s| s.len()))).await;

        // ---- 响应文件下载（二进制保真） ----
        // 切回 none，避免沿用上一步已删除临时文件的 form-data 字段导致发送前失败
        let dl_body = dispatch(view_id, "ctl_body_type_change", EventType::Change,
            |e| e.with_value("none")).await;
        let dl_url = dispatch(view_id, "url_input", EventType::Input,
            |e| e.with_value(format!("http://127.0.0.1:{port}/download"))).await;
        emit(view_id, "ctl_send", EventType::Click).await;
        let dl_state = wait_field(view_id, |v| {
            (v.is_binary_response, v.current_response.suggest_filename.clone(), v.current_response.raw_bytes.clone())
        }, |(b, name, bytes)| *b == 1 && name == "report.png" && !bytes.is_empty()).await;
        let dl_path = std::env::temp_dir().join("huiyu_clicktest_download.png");
        let dl_click = dispatch(view_id, "ctl_download_response", EventType::Click, |e| e
            .with_value("on_download_response")
            .with_old_value(dl_path.to_string_lossy().to_string())).await;
        let mut saved = Vec::new();
        for _ in 0..40 {
            if let Ok(b) = std::fs::read(&dl_path) {
                saved = b;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let dl_ok = dl_body && dl_url && dl_click && dl_state.is_ok()
            && saved == b"\x89PNG\r\n\x1a\n-MOCK-PNG-DATA";
        check(&steps_c, "响应文件下载（二进制保真）", dl_ok,
              format!("body={dl_body}, url={dl_url}, click={dl_click}, state={:?}, saved={} B",
                      dl_state.as_ref().map(|(_, n, b)| (n.clone(), b.len())), saved.len())).await;
        let _ = std::fs::remove_file(&dl_path);

        // ---- 顶部请求 Tab 右键菜单：关闭当前 / 关闭非当前 / 全部关闭 / 关闭保存 / 保存后全部关闭 ----
        let base_tabs = view_field(view_id, |v| v.open_tabs.len()).await?;
        let setup_ok = open_named_request_tab(view_id, "菜单A", base_tabs + 1).await
            && open_named_request_tab(view_id, "菜单B", base_tabs + 2).await
            && open_named_request_tab(view_id, "菜单C", base_tabs + 3).await;
        let keys0 = view_field(view_id, |v| v.open_tabs.iter().map(|t| t.key.clone()).collect::<Vec<_>>()).await?;
        let ctx0 = dispatch(view_id, "req_tab_strip", EventType::ContextMenu,
            |e| e.with_pointer_pos(360.0, 18.0).with_item_index(0)).await;
        let sel0 = dispatch(view_id, "ctl_tab_menu_select", EventType::Select,
            |e| e.with_value("关闭当前")).await;
        let after0 = wait_field(view_id, |v| v.open_tabs.len(), |n| *n == keys0.len().saturating_sub(1)).await;
        let keys1 = view_field(view_id, |v| v.open_tabs.iter().map(|t| t.key.clone()).collect::<Vec<_>>()).await?;
        check(&steps_c, "Tab 右键菜单：关闭当前",
              setup_ok && keys0.len() >= 3 && ctx0 && sel0 && after0.is_ok()
                  && !keys1.contains(&keys0[0]) && keys1.len() == keys0.len() - 1,
              format!("setup={setup_ok}, ctx={ctx0}/{sel0}, {}→{:?}, target={}", keys0.len(), keys1, keys0[0])).await;

        let ctx1 = dispatch(view_id, "req_tab_strip", EventType::ContextMenu,
            |e| e.with_pointer_pos(360.0, 18.0).with_item_index(0)).await;
        let sel1 = dispatch(view_id, "ctl_tab_menu_select", EventType::Select,
            |e| e.with_value("关闭非当前")).await;
        let after1 = wait_field(view_id, |v| v.open_tabs.len(), |n| *n == 1).await;
        let kept = view_field(view_id, |v| (v.open_tabs.first().map(|t| t.key.clone()).unwrap_or_default(),
                                           v.active_tab_key.clone())).await?;
        check(&steps_c, "Tab 右键菜单：关闭非当前",
              ctx1 && sel1 && after1.is_ok() && kept.0 == keys1[0] && kept.1 == keys1[0],
              format!("ctx={ctx1}/{sel1}, kept={kept:?}, want={}", keys1[0])).await;

        let ctx2 = dispatch(view_id, "req_tab_strip", EventType::ContextMenu,
            |e| e.with_pointer_pos(360.0, 18.0).with_item_index(0)).await;
        let sel2 = dispatch(view_id, "ctl_tab_menu_select", EventType::Select,
            |e| e.with_value("全部关闭")).await;
        let after2 = wait_field(view_id, |v| (v.open_tabs.len(), v.current_request_id.clone()),
            |(n, id)| *n == 0 && id.is_empty()).await;
        check(&steps_c, "Tab 右键菜单：全部关闭",
              ctx2 && sel2 && after2.is_ok(),
              format!("ctx={ctx2}/{sel2}, after={after2:?}")).await;

        let setup2 = open_named_request_tab(view_id, "保存关闭D", 1).await
            && open_named_request_tab(view_id, "保存关闭E", 2).await;
        let keys2 = view_field(view_id, |v| v.open_tabs.iter().map(|t| t.key.clone()).collect::<Vec<_>>()).await?;
        let focus0 = dispatch(view_id, "req_tab_strip", EventType::Change,
            |e| e.with_item_index(0)).await;
        let wait_focus0 = wait_field(view_id, |v| v.active_tab_key.clone(), |k| *k == keys2[0]).await;
        let save_url1 = format!("http://127.0.0.1:{port}/menu-save-close");
        let url1 = dispatch(view_id, "url_input", EventType::Input, |e| e.with_value(save_url1.clone())).await;
        let typed1 = wait_field(view_id, |v| v.url.clone(), |s| s == &save_url1).await;
        let ctx3 = dispatch(view_id, "req_tab_strip", EventType::ContextMenu,
            |e| e.with_pointer_pos(360.0, 18.0).with_item_index(0)).await;
        let sel3 = dispatch(view_id, "ctl_tab_menu_select", EventType::Select,
            |e| e.with_value("关闭保存")).await;
        let after3 = wait_field(view_id, |v| v.open_tabs.len(), |n| *n == keys2.len().saturating_sub(1)).await;
        let db_url1 = repository::load_request(&keys2[0]).await.ok().flatten().and_then(|r| r.url);
        check(&steps_c, "Tab 右键菜单：关闭保存",
              setup2 && keys2.len() >= 2 && focus0 && wait_focus0.is_ok() && url1 && typed1.is_ok()
                  && ctx3 && sel3 && after3.is_ok()
                  && db_url1.as_deref() == Some(save_url1.as_str()),
              format!("setup={setup2}, focus={focus0}/{:?}, url={url1}, ctx={ctx3}/{sel3}, db={db_url1:?}", wait_focus0.is_ok())).await;

        let save_url2 = format!("http://127.0.0.1:{port}/menu-save-all");
        let url2 = dispatch(view_id, "url_input", EventType::Input, |e| e.with_value(save_url2.clone())).await;
        let typed2 = wait_field(view_id, |v| v.url.clone(), |s| s == &save_url2).await;
        let ctx4 = dispatch(view_id, "req_tab_strip", EventType::ContextMenu,
            |e| e.with_pointer_pos(360.0, 18.0).with_item_index(0)).await;
        let sel4 = dispatch(view_id, "ctl_tab_menu_select", EventType::Select,
            |e| e.with_value("保存后全部关闭")).await;
        let after4 = wait_field(view_id, |v| v.open_tabs.len(), |n| *n == 0).await;
        let db_url2 = repository::load_request(&keys2[1]).await.ok().flatten().and_then(|r| r.url);
        check(&steps_c, "Tab 右键菜单：保存后全部关闭",
              url2 && typed2.is_ok() && ctx4 && sel4 && after4.is_ok()
                  && db_url2.as_deref() == Some(save_url2.as_str()),
              format!("url={url2}, ctx={ctx4}/{sel4}, tabs={after4:?}, db={db_url2:?}")).await;

        Ok::<(), String>(())
    }.await;

    let mut all = steps.lock().await;
    if let Err(e) = result {
        all.push(Step { name: "运行期异常".into(), ok: false, detail: e });
    }
    let passed = all.iter().filter(|s| s.ok).count();
    let report = serde_json::json!({ "passed": passed, "total": all.len(), "steps": &*all });
    let _ = std::fs::write(".workbuddy/clicktest_report.json", serde_json::to_string_pretty(&report).unwrap_or_default());
    tracing::info!("[ClickTest] 完成：{passed}/{} 通过 → .workbuddy/clicktest_report.json", all.len());
    Ok(())
}

/// 真机端到端验证：`HUIYU_E2E_REAL=1` 时启用，所有请求直接打到已运行的
/// `ecg-mis-backend`（http://127.0.0.1:8080），覆盖环境变量、Query、JSON、
/// multipart 文件上传、附件下载字节保真、导入导出与页面呈现。
async fn run_real_backend(steps: Steps) -> Result<(), String> {
    let base = "http://127.0.0.1:8080";
    let admin_id = "1a9f3f37-e257-49aa-8edf-f6bda4c95935";
    let case_id = "07bf6627-71ca-45dc-a9b0-60655f7bc5d8";
    let ecg_file = "E:/code/rust_workspace/ecg-mis/ecg-mis-backend/data/ecg/sample_12lead.xml";
    let upload_file = "E:/code/huiyu_workspace/huiyu-api-tool/assets/image/huiyu.png";

    let mut view_id = None;
    for _ in 0..100 {
        if let Some(id) = global_api::view_id_by_ui_name("ui/main") {
            let ready = view_field(id, |v| count_tree(&v.tree) > 10 && v.open_tabs.len() == 1 && !v.tree_stats.is_empty())
                .await.unwrap_or(false);
            if ready {
                view_id = Some(id);
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let view_id = view_id.ok_or_else(|| "ui/main 视图未就绪".to_string())?;
    let check_steps = steps.clone();

    let result = async {
        // ---- 准备：环境变量 baseUrl + Query 参数 user_id ----
        let env_n = view_field(view_id, |v| v.env_vars.len()).await?;
        let env_add = emit(view_id, "ctl_env_add", EventType::Click).await;
        let env_added = wait_field(view_id, |v| v.env_vars.len(), |n| *n == env_n + 1).await;
        tokio::time::sleep(Duration::from_millis(150)).await;
        let env_id = view_field(view_id, |v| v.env_vars[env_n].id.clone()).await?;
        let mut ek = false;
        let mut ev = false;
        let mut env_ok = Err("等待状态超时".into());
        for _ in 0..4 {
            ek |= dispatch(view_id, "ctl_env_key_input", EventType::Input, |e| e
                .with_repeater_item(Some(env_id.clone()), env_n, Box::new(()))
                .with_value("baseUrl")).await;
            tokio::time::sleep(Duration::from_millis(120)).await;
            ev |= dispatch(view_id, "ctl_env_value_input", EventType::Input, |e| e
                .with_repeater_item(Some(env_id.clone()), env_n, Box::new(()))
                .with_value(base)).await;
            env_ok = wait_field(view_id, |v| {
                v.env_vars.iter().any(|x| x.k == "baseUrl" && x.v == base)
            }, |b| *b).await;
            if env_ok.is_ok() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }

        let p_n = view_field(view_id, |v| v.params.len()).await?;
        let p_add = emit(view_id, "ctl_param_add", EventType::Click).await;
        let p_added = wait_field(view_id, |v| v.params.len(), |n| *n == p_n + 1).await;
        tokio::time::sleep(Duration::from_millis(150)).await;
        let param_id = view_field(view_id, |v| v.params[p_n].id.clone()).await?;
        let pk = dispatch(view_id, "ctl_param_key_input", EventType::Input, |e| e
            .with_repeater_item(Some(param_id.clone()), p_n, Box::new(()))
            .with_value("user_id")).await;
        let pv = dispatch(view_id, "ctl_param_value_input", EventType::Input, |e| e
            .with_repeater_item(Some(param_id.clone()), p_n, Box::new(()))
            .with_value(admin_id)).await;
        check(&check_steps, "真机准备：环境变量与 Params",
              env_add && env_added.is_ok() && ek && ev && env_ok.is_ok()
              && p_add && p_added.is_ok() && pk && pv,
              format!("env={env_ok:?}, param={pk}/{pv}")).await;

        // ---- GET 真实后端：/auth/is_admin（{{baseUrl}} + Query 参数） ----
        let m_get = dispatch(view_id, "method_select", EventType::Change, |e| e.with_value("GET")).await;
        let url_get = dispatch(view_id, "url_input", EventType::Input,
            |e| e.with_value("{{baseUrl}}/auth/is_admin")).await;
        emit(view_id, "ctl_send", EventType::Click).await;
        let r_get = wait_field(view_id, |v| {
            let b: String = v.response_body.chars().filter(|c| !c.is_whitespace()).collect();
            (v.status_label.clone(), b, v.current_response.error.clone())
        }, |(s, b, err)| s.contains("200") && b.contains("\"account\":\"admin\"") && b.contains("\"is_admin\":true") && err.is_empty()).await;
        check(&check_steps, "真机 GET：/auth/is_admin（变量+Params+JSON）",
              m_get && url_get && r_get.is_ok(),
              format!("method={m_get}, url={url_get}, resp={:?}", r_get.as_ref().map(|(s, b, _)| (s.clone(), b.len())))).await;
        let param_off = dispatch(view_id, "ctl_param_toggle", EventType::Change, |e| e
            .with_repeater_item(Some(param_id.clone()), p_n, Box::new(()))
            .with_value(false)).await;

        // ---- POST 真实后端：/device/page（JSON Body + 美化展示） ----
        let m_post = dispatch(view_id, "method_select", EventType::Change, |e| e.with_value("POST")).await;
        let url_post = dispatch(view_id, "url_input", EventType::Input,
            |e| e.with_value("{{baseUrl}}/device/page")).await;
        let bt_json = dispatch(view_id, "ctl_body_type_change", EventType::Change,
            |e| e.with_value("json")).await;
        let body_json = dispatch(view_id, "body_input", EventType::Input,
            |e| e.with_value("{\"cur\":1,\"size\":2}")).await;
        emit(view_id, "ctl_send", EventType::Click).await;
        let r_post = wait_field(view_id, |v| {
            let b: String = v.response_body.chars().filter(|c| !c.is_whitespace()).collect();
            (v.status_label.clone(), b, v.current_response.error.clone())
        }, |(s, b, err)| s.contains("200") && b.contains("\"total_size\":18") && b.contains("\"records\":[") && err.is_empty()).await;
        check(&check_steps, "真机 POST：/device/page（JSON Body+200）",
              m_post && url_post && bt_json && body_json && param_off && r_post.is_ok(),
              format!("resp={:?}", r_post.as_ref().map(|(s, b, _)| (s.clone(), b.len())))).await;

        // ---- multipart 文件上传：/case/audit（真实后端完整解析文本域+文件域） ----
        let url_up = dispatch(view_id, "url_input", EventType::Input,
            |e| e.with_value("{{baseUrl}}/case/audit")).await;
        let bt_form = dispatch(view_id, "ctl_body_type_change", EventType::Change,
            |e| e.with_value("form-data")).await;
        tokio::time::sleep(Duration::from_millis(400)).await;
        let base_n = view_field(view_id, |v| v.form_fields.len()).await?;
        let fields = [
            ("id", "nonexistent-probe-id", false),
            ("action", "submit", false),
            ("diagnosis", "真机multipart验证", false),
            ("report_png", upload_file, true),
        ];
        let mut ops_ok = true;
        for (i, (k, v, is_file)) in fields.iter().enumerate() {
            let idx = base_n + i;
            ops_ok &= emit(view_id, "ctl_form_add", EventType::Click).await;
            let added = wait_field(view_id, |v| v.form_fields.len(), |n| *n == idx + 1).await;
            ops_ok &= added.is_ok();
            let fid = view_field(view_id, |v| v.form_fields[idx].id.clone()).await?;
            ops_ok &= dispatch(view_id, "ctl_form_key_input", EventType::Input, |e| e
                .with_repeater_item(Some(fid.clone()), idx, Box::new(()))
                .with_value(*k)).await;
            if *is_file {
                ops_ok &= dispatch(view_id, "ctl_form_kind_toggle", EventType::Click, |e| e
                    .with_repeater_item(Some(fid.clone()), idx, Box::new(()))).await;
                ops_ok &= dispatch(view_id, "ctl_form_pick_file", EventType::Click, |e| e
                    .with_value("on_form_pick_file")
                    .with_old_value((*v).to_string())
                    .with_repeater_item(Some(fid.clone()), idx, Box::new(()))).await;
                let picked = wait_field(view_id, |v| {
                    let f = &v.form_fields[idx];
                    (f.kind.clone(), f.file_name.clone())
                }, |(kind, name)| kind == "file" && name == "huiyu.png").await;
                ops_ok &= picked.is_ok();
            } else {
                ops_ok &= dispatch(view_id, "ctl_form_value_input", EventType::Input, |e| e
                    .with_repeater_item(Some(fid.clone()), idx, Box::new(()))
                    .with_value(*v)).await;
            }
        }
        let save_form = emit(view_id, "ctl_save_request", EventType::Click).await;
        emit(view_id, "ctl_send", EventType::Click).await;
        let r_up = wait_field(view_id, |v| {
            (v.status_label.clone(), v.response_body.clone(), v.current_response.error.clone())
        }, |(s, b, err)| s.contains("200") && b.contains("病例不存在") && err.is_empty()).await;
        check(&check_steps, "真机上传：/case/audit multipart（PNG 106KB + 3 文本域）",
              url_up && bt_form && ops_ok && save_form && r_up.is_ok(),
              format!("up={url_up}/{bt_form}, ops={ops_ok}, resp={:?}",
                      r_up.as_ref().map(|(s, b, err)| (s.clone(), b.chars().take(100).collect::<String>(), err.clone())))).await;

        // ---- 附件下载 1：/device/template（RFC5987 中文文件名 + BOM CSV 字节保真） ----
        let dl1_method = dispatch(view_id, "method_select", EventType::Change,
            |e| e.with_value("GET")).await;
        let dl1_body = dispatch(view_id, "ctl_body_type_change", EventType::Change,
            |e| e.with_value("none")).await;
        let dl1_url = dispatch(view_id, "url_input", EventType::Input,
            |e| e.with_value("{{baseUrl}}/device/template")).await;
        emit(view_id, "ctl_send", EventType::Click).await;
        let dl1_state = wait_field(view_id, |v| {
            (v.current_response.suggest_filename.clone(), v.current_response.raw_bytes.clone())
        }, |(name, bytes)| name == "设备导入模板.csv" && bytes.len() == 127).await;
        let dl1_path = std::env::temp_dir().join("huiyu_real_template.csv");
        let dl1_click = dispatch(view_id, "ctl_download_response", EventType::Click, |e| e
            .with_value("on_download_response")
            .with_old_value(dl1_path.to_string_lossy().to_string())).await;
        let mut saved1 = Vec::new();
        for _ in 0..80 {
            if let Ok(b) = std::fs::read(&dl1_path) {
                saved1 = b;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let dl1_ok = dl1_method && dl1_body && dl1_url && dl1_click && dl1_state.is_ok()
            && saved1.starts_with(b"\xEF\xBB\xBF\xE5\xBA\x8F\xE5\x8F\xB7")
            && String::from_utf8_lossy(&saved1).contains("序号,院区");
        check(&check_steps, "真机下载：/device/template（RFC5987 文件名+字节保真）", dl1_ok,
              format!("state={:?}, saved={} B",
                      dl1_state.as_ref().map(|(n, b)| (n.clone(), b.len())), saved1.len())).await;
        let _ = std::fs::remove_file(&dl1_path);

        // ---- 附件下载 2：/case/{id}/ecg_file（238KB 真实 XML，与源文件逐字节比对） ----
        let dl2_url = dispatch(view_id, "url_input", EventType::Input, |e| e
            .with_value(format!("{base}/case/{case_id}/ecg_file?user_id={admin_id}"))).await;
        emit(view_id, "ctl_send", EventType::Click).await;
        let dl2_state = wait_field(view_id, |v| {
            (v.status_label.clone(), v.current_response.suggest_filename.clone(), v.current_response.raw_bytes.clone())
        }, |(s, name, bytes)| s.contains("200") && name == "sample_12lead.xml" && bytes.len() > 200_000).await;
        let dl2_path = std::env::temp_dir().join("huiyu_real_ecg.xml");
        let dl2_click = dispatch(view_id, "ctl_download_response", EventType::Click, |e| e
            .with_value("on_download_response")
            .with_old_value(dl2_path.to_string_lossy().to_string())).await;
        let mut saved2 = Vec::new();
        for _ in 0..80 {
            if let Ok(b) = std::fs::read(&dl2_path) {
                saved2 = b;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let expected = std::fs::read(ecg_file).unwrap_or_default();
        let dl2_ok = dl2_url && dl2_click && dl2_state.is_ok()
            && !expected.is_empty() && saved2 == expected;
        check(&check_steps, "真机下载：/case/{id}/ecg_file（238KB 逐字节一致）", dl2_ok,
              format!("state={:?}, saved={} B, expected={} B",
                      dl2_state.as_ref().map(|(s, n, b)| (s.clone(), n.clone(), b.len())),
                      saved2.len(), expected.len())).await;
        let _ = std::fs::remove_file(&dl2_path);

        // ---- 导入/导出：真机请求集合生成 JSON 与 Markdown 手册 ----
        let exported = repository::export_collection(None).await;
        let json = exported.as_ref().ok().and_then(|f| transfer::to_json(f).ok());
        let md = exported.as_ref().ok().map(transfer::render_markdown);
        let io_ok = json.as_deref().is_some_and(|s| s.contains("/case/audit") && s.contains("\"kind\": \"file\""))
            && md.as_deref().is_some_and(|s| s.contains("## 接口目录") && s.contains("#### form-data 表单字段") && s.contains("curl -X"));
        check(&check_steps, "真机导入导出：JSON 集合与 Markdown 手册", io_ok,
              format!("json_len={:?}, md_len={:?}", json.as_ref().map(|s| s.len()), md.as_ref().map(|s| s.len()))).await;

        // ---- 停留在真实后端 JSON 响应，便于真机窗口视觉复核 ----
        let final_method = dispatch(view_id, "method_select", EventType::Change,
            |e| e.with_value("POST")).await;
        let final_body = dispatch(view_id, "ctl_body_type_change", EventType::Change,
            |e| e.with_value("json")).await;
        let final_input = dispatch(view_id, "body_input", EventType::Input,
            |e| e.with_value("{\"cur\":1,\"size\":2}")).await;
        let final_url = dispatch(view_id, "url_input", EventType::Input,
            |e| e.with_value("{{baseUrl}}/device/page")).await;
        emit(view_id, "ctl_send", EventType::Click).await;
        let final_ok = wait_field(view_id, |v| {
            let b: String = v.response_body.chars().filter(|c| !c.is_whitespace()).collect();
            (v.status_label.clone(), b)
        }, |(s, b)| s.contains("200") && b.contains("\"total_size\":18")).await;
        check(&check_steps, "真机收尾：窗口呈现真实后端响应",
              final_method && final_body && final_input && final_url && final_ok.is_ok(),
              format!("url={final_url}, resp={:?}", final_ok.as_ref().map(|(s, b)| (s.clone(), b.len())))).await;

        Ok::<(), String>(())
    }.await;

    let mut all = steps.lock().await;
    if let Err(e) = result {
        all.push(Step { name: "真机运行期异常".into(), ok: false, detail: e });
    }
    let passed = all.iter().filter(|s| s.ok).count();
    let report = serde_json::json!({ "passed": passed, "total": all.len(), "steps": &*all });
    let _ = std::fs::write(".workbuddy/real_e2e_report.json", serde_json::to_string_pretty(&report).unwrap_or_default());
    tracing::info!("[RealE2E] 完成：{passed}/{} 通过 → .workbuddy/real_e2e_report.json", all.len());
    if std::env::var("HUIYU_E2E_KEEP").is_ok() {
        loop { tokio::time::sleep(Duration::from_secs(1)).await; }
    }
    Ok(())
}

async fn check(steps: &Steps, name: &str, ok: bool, detail: String) {
    tracing::info!("[ClickTest] {} {} — {}", if ok { "PASS" } else { "FAIL" }, name, detail);
    steps.lock().await.push(Step { name: name.into(), ok, detail });
}

async fn snapshot(view_id: u64) -> Result<(usize, usize, String, String), String> {
    view_field(view_id, |v| {
        (v.open_tabs.len(), count_tree(&v.tree), v.skin_name.clone(), v.url.clone())
    }).await
}

async fn view_field<T, F>(view_id: u64, f: F) -> Result<T, String>
where
    T: Send,
    F: FnOnce(&MainView) -> T + Send,
{
    global_api::with_view::<MainView, _, _>(view_id, f)
        .await
        .map_err(|e| format!("with_view: {e:?}"))
}

async fn wait_field<T, P, F>(view_id: u64, f: F, pred: P) -> Result<T, String>
where
    T: Send,
    P: Fn(&T) -> bool + Send + Sync,
    F: Fn(&MainView) -> T + Send + Sync,
{
    for _ in 0..80 {
        let value = view_field(view_id, &f).await?;
        if pred(&value) {
            return Ok(value);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err("等待状态超时".into())
}

async fn wait_nodes(target: usize) -> Result<usize, String> {
    for _ in 0..80 {
        let n = repository::load_nodes().await.map_err(|e| e.to_string())?.len();
        if n == target {
            return Ok(n);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err("等待节点落库超时".into())
}

/// 等待节点数降到 `max` 以下（删除可能级联带走挂在被删节点下的子项）。
async fn wait_nodes_below(max: usize) -> Result<usize, String> {
    for _ in 0..80 {
        let n = repository::load_nodes().await.map_err(|e| e.to_string())?.len();
        if n < max {
            return Ok(n);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err("等待级联删除落库超时".into())
}

async fn emit(view_id: u64, id: &str, event_type: EventType) -> bool {
    global_api::trigger_widget_event_by_id(view_id, id, event_type).await
}

async fn dispatch<F>(view_id: u64, id: &str, event_type: EventType, fill: F) -> bool
where
    F: FnOnce(Event) -> Event,
{
    let Some(wid) = resolve_widget_id(view_id, id) else {
        tracing::warn!("[ClickTest] DSL id `{id}` 未找到 widget_id");
        return false;
    };
    WidgetFactory::dispatch_event(view_id, fill(Event::new(event_type, wid))).await
}

/// 主注册表优先；Repeater 模板内子件不进 dsl_index，回退到组件树快照的 Component.id
/// （其 @event 回调仍按同一 id 登记，补上 repeater_item 上下文即可与真实点击同链）。
/// 通过「新建请求」弹窗打开一个命名请求标签，并等待 `open_tabs` 真正增长到 `expect_tabs`。
async fn open_named_request_tab(view_id: u64, name: &str, expect_tabs: usize) -> bool {
    let open = emit(view_id, "ctl_new_request", EventType::Click).await;
    let title = wait_field(view_id, |v| v.dlg_title.clone(), |t| t == "新建请求").await.is_ok();
    let input = dispatch(view_id, "dlg_name_input", EventType::Input, |e| e.with_value(name)).await;
    let typed = wait_field(view_id, |v| v.dlg_input.clone(), |s| s == name).await.is_ok();
    let confirm = emit(view_id, "name_dialog", EventType::Confirm).await;
    let opened = wait_field(view_id, |v| v.open_tabs.len(), |n| *n == expect_tabs).await.is_ok();
    open && title && input && typed && confirm && opened
}

fn resolve_widget_id(view_id: u64, id: &str) -> Option<u64> {
    if let Some(wid) = global_api::widget_id_by_dsl_id(view_id, id) {
        return Some(wid);
    }
    let comps = global_api::get_view_components(view_id)?;
    find_component_id(&comps, id)
}

fn find_component_id(comps: &[Component], dsl_id: &str) -> Option<u64> {
    for c in comps {
        if matches!(c.attributes.get("id"), Some(AttrValue::String(s)) if s == dsl_id) {
            return Some(c.id);
        }
        if let Some(id) = find_component_id(&c.children, dsl_id) {
            return Some(id);
        }
    }
    None
}

async fn spawn_http_stub() -> Result<u16, String> {
    let listener = TcpListener::bind("127.0.0.1:0").await.map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let listener = Arc::new(listener);
    let l = listener.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = l.accept().await else { break };
            tokio::spawn(async move {
                let mut raw = Vec::new();
                let mut buf = [0u8; 8192];
                loop {
                    let n = stream.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&raw);
                    if let Some(pos) = text.find("\r\n\r\n") {
                        let declared: usize = text[..pos]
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
                        if raw.len() - (pos + 4) >= declared {
                            break;
                        }
                    }
                    if raw.len() > 2 * 1024 * 1024 {
                        break;
                    }
                }
                let req = String::from_utf8_lossy(&raw).to_string();
                let first = req.lines().next().unwrap_or("").to_string();
                let (code, reason, body, extra, ctype): (i32, &str, Vec<u8>, &str, &str) =
                    if first.contains("/download") {
                        (
                            200,
                            "OK",
                            b"\x89PNG\r\n\x1a\n-MOCK-PNG-DATA".to_vec(),
                            "Content-Disposition: attachment; filename=\"report.png\"\r\n",
                            "image/png",
                        )
                    } else if first.contains("/notfound") {
                        (404, "Not Found", br#"{"error":"not found"}"#.to_vec(), "", "application/json; charset=utf-8")
                    } else if first.contains("/error") {
                        (500, "Internal Server Error", br#"{"error":"server error"}"#.to_vec(), "", "application/json; charset=utf-8")
                    } else if first.contains("/upload") {
                        let has_file = req.contains("multipart/form-data; boundary=")
                            && req.contains("name=\"avatar\"; filename=\"hello.txt\"")
                            && req.contains("hello-from-file");
                        let has_text = req.contains("name=\"uid\"") && req.contains("1001");
                        (200, "OK", format!(r#"{{"ok":true,"has_file":{has_file},"has_text":{has_text}}}"#).into_bytes(), "", "application/json; charset=utf-8")
                    } else {
                        let escaped = first.replace('\\', "\\\\").replace('"', "\\\"");
                        (200, "OK", format!(r#"{{"ok":true,"request":"{escaped}"}}"#).into_bytes(), "", "application/json; charset=utf-8")
                    };
                let mut resp = format!(
                    "HTTP/1.1 {code} {reason}\r\nContent-Type: {ctype}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                ).into_bytes();
                resp.extend_from_slice(&body);
                let _ = stream.write_all(&resp).await;
                let _ = stream.flush().await;
            });
        }
    });
    Ok(port)
}

fn count_tree(nodes: &[TreeNode]) -> usize {
    nodes.iter().map(|n| 1 + count_tree(&n.children)).sum()
}
