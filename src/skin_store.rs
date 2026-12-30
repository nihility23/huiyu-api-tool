//! 换肤：语义色板 + 命名 Theme + 运行期 Style token，切换不重建组件树。
//!
//! 色板持久化在 SQLite `app_setting(skin)`，与集合/历史同库，无需额外配置文件。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};

use huiyu_gui::core::theme::{self, Color, Theme};
use huiyu_gui::core::ui::style_sheet;

use crate::db::repository;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skin {
    Blue,
    Green,
    Purple,
    Dark,
}

pub const ALL: [Skin; 4] = [Skin::Blue, Skin::Green, Skin::Purple, Skin::Dark];

#[derive(Debug, Clone, Copy)]
pub struct SkinPalette {
    pub page: &'static str,
    pub bar_bg: &'static str,
    pub bar_gradient: &'static str,
    pub header_bg: &'static str,
    pub header_gradient: &'static str,
    pub surface: &'static str,
    pub surface_alt: &'static str,
    pub border: &'static str,
    pub text: &'static str,
    pub text_muted: &'static str,
    pub scrollbar: &'static str,
    pub sidebar_bg: &'static str,
    pub sidebar_hover: &'static str,
    pub tile_bg: &'static str,
    pub tile_border: &'static str,
    pub side_muted: &'static str,
    pub side_text: &'static str,
    pub title_strong: &'static str,
    pub tile_text: &'static str,
    pub toast_bg: &'static str,
    pub primary: &'static str,
    pub primary_hover: &'static str,
    pub primary_pressed: &'static str,
    pub primary_light: &'static str,
    pub primary_border: &'static str,
    pub on_primary: &'static str,
    pub success: &'static str,
    pub success_light: &'static str,
    pub warning: &'static str,
    pub warning_light: &'static str,
    pub danger: &'static str,
    pub danger_light: &'static str,
    pub chart_primary: &'static str,
    pub panel_bg: &'static str,
    pub panel_card: &'static str,
    pub panel_border: &'static str,
    pub panel_text: &'static str,
    pub m_get: &'static str,
    pub m_get_bg: &'static str,
    pub m_post: &'static str,
    pub m_post_bg: &'static str,
    pub m_put: &'static str,
    pub m_put_bg: &'static str,
    pub m_patch: &'static str,
    pub m_patch_bg: &'static str,
    pub m_delete: &'static str,
    pub m_delete_bg: &'static str,
}

impl SkinPalette {
    pub fn tokens(self) -> HashMap<String, String> {
        HashMap::from([
            ("page", self.page),
            ("bar-bg", self.bar_bg),
            ("bar-gradient", self.bar_gradient),
            ("header-bg", self.header_bg),
            ("header-gradient", self.header_gradient),
            ("surface", self.surface),
            ("surface-alt", self.surface_alt),
            ("border", self.border),
            ("text", self.text),
            ("text-muted", self.text_muted),
            ("scrollbar", self.scrollbar),
            ("sidebar-bg", self.sidebar_bg),
            ("sidebar-hover", self.sidebar_hover),
            ("tile-bg", self.tile_bg),
            ("tile-border", self.tile_border),
            ("side-muted", self.side_muted),
            ("side-text", self.side_text),
            ("title-strong", self.title_strong),
            ("tile-text", self.tile_text),
            ("toast-bg", self.toast_bg),
            ("primary", self.primary),
            ("primary-hover", self.primary_hover),
            ("primary-pressed", self.primary_pressed),
            ("primary-light", self.primary_light),
            ("primary-border", self.primary_border),
            ("on-primary", self.on_primary),
            ("success", self.success),
            ("success-light", self.success_light),
            ("warning", self.warning),
            ("warning-light", self.warning_light),
            ("danger", self.danger),
            ("danger-light", self.danger_light),
            ("chart-primary", self.chart_primary),
            ("panel-bg", self.panel_bg),
            ("panel-card", self.panel_card),
            ("panel-border", self.panel_border),
            ("panel-text", self.panel_text),
            ("m-get", self.m_get),
            ("m-get-bg", self.m_get_bg),
            ("m-post", self.m_post),
            ("m-post-bg", self.m_post_bg),
            ("m-put", self.m_put),
            ("m-put-bg", self.m_put_bg),
            ("m-patch", self.m_patch),
            ("m-patch-bg", self.m_patch_bg),
            ("m-delete", self.m_delete),
            ("m-delete-bg", self.m_delete_bg),
        ])
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
    }
}

fn hex_color(hex: &str) -> Color {
    let h = hex.trim_start_matches('#');
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0);
    Color::rgb(c(0), c(2), c(4))
}

impl Skin {
    pub fn name(self) -> &'static str {
        match self {
            Skin::Blue => "blue",
            Skin::Green => "green",
            Skin::Purple => "purple",
            Skin::Dark => "dark",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Skin::Blue => "默认蓝",
            Skin::Green => "护眼绿",
            Skin::Purple => "典雅紫",
            Skin::Dark => "暗夜黑",
        }
    }

    pub fn chip_color(self) -> &'static str {
        match self {
            Skin::Blue => "#2f6fed",
            Skin::Green => "#0f9d6e",
            Skin::Purple => "#7a4fe8",
            Skin::Dark => "#2b3445",
        }
    }

    /// 方法标签的语义 token 名（前景/底色）；颜色真源在 `SkinPalette::tokens()`，
    /// 换肤时由框架重放 `var(--token)`，无需按皮肤拼接十六进制。
    pub fn method_tokens(method: &str) -> (&'static str, &'static str) {
        match method {
            "GET" => ("var(--m-get)", "var(--m-get-bg)"),
            "POST" => ("var(--m-post)", "var(--m-post-bg)"),
            "PUT" => ("var(--m-put)", "var(--m-put-bg)"),
            "PATCH" => ("var(--m-patch)", "var(--m-patch-bg)"),
            "DELETE" => ("var(--m-delete)", "var(--m-delete-bg)"),
            _ => ("var(--m-patch)", "var(--m-patch-bg)"),
        }
    }

    pub fn from_name(name: &str) -> Self {
        ALL.iter().copied().find(|s| s.name() == name).unwrap_or(Skin::Blue)
    }

    pub fn palette(self) -> SkinPalette {
        match self {
            Skin::Blue => SkinPalette {
                page: "#edf2f9",
                bar_bg: "#1e5eb8",
                bar_gradient: "linear-gradient(135deg, #eaf2fb 0%, #f3f0fb 60%, #eaf6f6 100%)",
                header_bg: "#ffffff",
                header_gradient: "linear-gradient(100deg, #e9f1ff, #f2f7ff)",
                surface: "#fbfcfe", surface_alt: "#f3f7fd", border: "#dfe6f0",
                text: "#303133", text_muted: "#7d8899", scrollbar: "#a9c4f2",
                sidebar_bg: "#f7f9fd", sidebar_hover: "#e8f0fb",
                tile_bg: "#ffffff", tile_border: "#e2e9f3",
                side_muted: "#98a4b7", side_text: "#5b677b",
                title_strong: "#152238", tile_text: "#3c4a61", toast_bg: "#1e293b",
                primary: "#2f6fed", primary_hover: "#4a8df5", primary_pressed: "#1d56d0",
                primary_light: "#eef5ff", primary_border: "#cfe0ff", on_primary: "#ffffff",
                success: "#17a673", success_light: "#e8f6ee",
                warning: "#e6a23c", warning_light: "#fdf6ec",
                danger: "#f56c6c", danger_light: "#fef0f0",
                chart_primary: "#3d7ff9",
                panel_bg: "#0e2b4e", panel_card: "#16375f", panel_border: "#2c517d", panel_text: "#9db8d6",
                m_get: "#0f9d6e", m_get_bg: "#0f9d6e1f",
                m_post: "#e68820", m_post_bg: "#e6882021",
                m_put: "#7a4fe8", m_put_bg: "#7a4fe81f",
                m_patch: "#2f6fed", m_patch_bg: "#2f6fed1f",
                m_delete: "#f05656", m_delete_bg: "#f056561f",
            },
            Skin::Green => SkinPalette {
                page: "#eaf4ef",
                bar_bg: "#1b7a4b",
                bar_gradient: "linear-gradient(135deg, #eaf7f0 0%, #f2f8f5 60%, #eaf6f6 100%)",
                header_bg: "#ffffff",
                header_gradient: "linear-gradient(100deg, #e6f7ef, #f1fbf6)",
                surface: "#fafdfb", surface_alt: "#f0f8f3", border: "#d9e9df",
                text: "#303133", text_muted: "#7b9085", scrollbar: "#9fd5b9",
                sidebar_bg: "#f5faf7", sidebar_hover: "#e4f5eb",
                tile_bg: "#ffffff", tile_border: "#dcebe2",
                side_muted: "#92a89b", side_text: "#50695a",
                title_strong: "#143026", tile_text: "#3a5848", toast_bg: "#1e293b",
                primary: "#0f9d6e", primary_hover: "#22b884", primary_pressed: "#0a7f56",
                primary_light: "#eaf9f2", primary_border: "#c2ebd8", on_primary: "#ffffff",
                success: "#17a673", success_light: "#e8f6ee",
                warning: "#e6a23c", warning_light: "#fdf6ec",
                danger: "#d9534f", danger_light: "#fdf0ef",
                chart_primary: "#18a058",
                panel_bg: "#0e3324", panel_card: "#164431", panel_border: "#2c6b4e", panel_text: "#a0d8bc",
                m_get: "#0f9d6e", m_get_bg: "#0f9d6e1f",
                m_post: "#e68820", m_post_bg: "#e6882021",
                m_put: "#7a4fe8", m_put_bg: "#7a4fe81f",
                m_patch: "#2f6fed", m_patch_bg: "#2f6fed1f",
                m_delete: "#f05656", m_delete_bg: "#f056561f",
            },
            Skin::Purple => SkinPalette {
                page: "#f1eef9",
                bar_bg: "#5b42aa",
                bar_gradient: "linear-gradient(135deg, #f1edff 0%, #f7f3fd 60%, #f5f0fb 100%)",
                header_bg: "#ffffff",
                header_gradient: "linear-gradient(100deg, #f0ebff, #f8f5ff)",
                surface: "#fcfbfe", surface_alt: "#f5f1fd", border: "#e3dcf2",
                text: "#303133", text_muted: "#8a82a0", scrollbar: "#bba9ee",
                sidebar_bg: "#f8f6fc", sidebar_hover: "#eee8fb",
                tile_bg: "#ffffff", tile_border: "#e6dff5",
                side_muted: "#9e94b6", side_text: "#5f5678",
                title_strong: "#241847", tile_text: "#4b3f68", toast_bg: "#1e293b",
                primary: "#7a4fe8", primary_hover: "#9169f0", primary_pressed: "#6336d1",
                primary_light: "#f3efff", primary_border: "#ddd2fc", on_primary: "#ffffff",
                success: "#17a673", success_light: "#e8f6ee",
                warning: "#e6a23c", warning_light: "#fdf6ec",
                danger: "#e0528c", danger_light: "#fdf0f6",
                chart_primary: "#7c5ce0",
                panel_bg: "#241a4a", panel_card: "#33255e", panel_border: "#4d3c86", panel_text: "#c4b5ee",
                m_get: "#0f9d6e", m_get_bg: "#0f9d6e1f",
                m_post: "#e68820", m_post_bg: "#e6882021",
                m_put: "#7a4fe8", m_put_bg: "#7a4fe81f",
                m_patch: "#2f6fed", m_patch_bg: "#2f6fed1f",
                m_delete: "#f05656", m_delete_bg: "#f056561f",
            },
            Skin::Dark => SkinPalette {
                page: "#12161f",
                bar_bg: "#0d1118",
                bar_gradient: "linear-gradient(135deg, #141a26 0%, #171c2a 100%)",
                header_bg: "#1a2130",
                header_gradient: "linear-gradient(100deg, #1b2434, #1a2130)",
                surface: "#1b2230", surface_alt: "#161c28", border: "#303b4d",
                text: "#e4e9f2", text_muted: "#94a3b8", scrollbar: "#45536b",
                sidebar_bg: "#151b26", sidebar_hover: "#243046",
                tile_bg: "#1e2635", tile_border: "#303b4d",
                side_muted: "#6f7f96", side_text: "#b6c2d4",
                title_strong: "#f1f5fb", tile_text: "#d8e0ec", toast_bg: "#0d1118",
                primary: "#4f8cff", primary_hover: "#6ba0ff", primary_pressed: "#3b74e6",
                primary_light: "#203152", primary_border: "#33518a", on_primary: "#ffffff",
                success: "#34c38f", success_light: "#17382f",
                warning: "#e6a23c", warning_light: "#3a2f1c",
                danger: "#f26d6d", danger_light: "#3d2227",
                chart_primary: "#4f8cff",
                panel_bg: "#0c1018", panel_card: "#141b27", panel_border: "#2a3649", panel_text: "#90a4c2",
                m_get: "#34c38f", m_get_bg: "#34c38f1f",
                m_post: "#f5b455", m_post_bg: "#f5b4551f",
                m_put: "#b395ff", m_put_bg: "#b395ff1f",
                m_patch: "#4f8cff", m_patch_bg: "#4f8cff1f",
                m_delete: "#f26d6d", m_delete_bg: "#f26d6d1f",
            },
        }
    }
}

fn theme_for(skin: Skin) -> Theme {
    let p = skin.palette();
    let base_name = if skin == Skin::Dark { "dark_gray" } else { "light" };
    let mut t = theme::get_registered_theme(base_name).unwrap_or_else(theme::light_theme);
    let primary = hex_color(p.primary);
    t.primary_color = primary;
    t.on_primary_color = hex_color(p.on_primary);
    t.surface_color = hex_color(p.surface);
    // 窗口铺底（clear color）与根页面 `var(--page)` 同源：避免最大化/过渡帧
    // 及未绘制区域露出与整页底色不同的 `surface_alt` 色带，切肤时两者同步切换。
    t.background_color = hex_color(p.page);
    t.on_surface_color = hex_color(p.text);
    t.on_background_color = hex_color(p.text);
    t.label_text_color = hex_color(p.text);
    t.border_color = hex_color(p.border);
    t.border_focused_color = primary;
    t.focus_ring_color = primary;
    t.button_bg_hover = hex_color(p.primary_hover);
    t.button_bg_pressed = hex_color(p.primary_pressed);
    t.button_border_hover = hex_color(p.primary_border);
    t.button_border_pressed = hex_color(p.primary_pressed);
    t.button_text_color = hex_color(p.primary);
    t.input_fg_color = hex_color(p.text);
    t.input_bg_normal = hex_color(p.surface);
    t.input_border_normal = hex_color(p.border);
    t.input_cursor_color = primary;
    t.input_border_hover = hex_color(p.primary_border);
    t.input_border_focused = primary;
    t.select_dropdown_bg = hex_color(p.surface);
    t.select_option_bg_hover = hex_color(p.primary_light);
    t.select_option_text_color = hex_color(p.text);
    t.list_scrollbar_color = hex_color(p.scrollbar);
    t.list_item_bg_hover = hex_color(p.sidebar_hover);
    t.list_item_bg_selected = hex_color(p.primary_light);
    t.list_item_text_color = hex_color(p.text);
    t.list_button_bg_hover = hex_color(p.primary_light);
    t.list_button_text_hover = hex_color(p.primary);
    t.checkbox_checked_bg = primary;
    t.checkbox_hover_bg = hex_color(p.primary_light);
    t.checkbox_border_hover = primary;
    t.checkbox_text_color = hex_color(p.text);
    t.radio_selected_dot = primary;
    t.radio_border_focused = primary;
    t.radio_text_color = hex_color(p.text);
    t.dialog_bg_color = hex_color(p.surface);
    t.dialog_title_bg_color = hex_color(p.header_bg);
    t.dialog_mask_color = Color::rgba(0, 0, 0, 150);
    t
}

pub fn register_themes() {
    for skin in ALL {
        theme::register_theme(skin.name(), theme_for(skin));
    }
}

fn install(skin: Skin) {
    register_themes();
    theme::set_theme_by_name(skin.name());
    style_sheet::set_style_tokens(skin.palette().tokens());
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn current() -> Skin {
    ALL.get(CURRENT.load(Ordering::Relaxed) as usize)
        .copied()
        .unwrap_or(Skin::Blue)
}

/// 应用并持久化皮肤（不重建 widget，输入/滚动/树展开状态保留）。
pub async fn apply(skin: Skin) {
    install(skin);
    let idx = ALL.iter().position(|s| *s == skin).unwrap_or(0) as u8;
    CURRENT.store(idx, Ordering::Relaxed);
    if let Err(e) = repository::set_setting("skin", skin.name()).await {
        tracing::warn!("[Skin] 保存皮肤失败: {e}");
    }
    tracing::info!("[Skin] applied {}", skin.label());
}

/// 启动时从 SQLite 恢复上次皮肤（应在建表之后调用）。
pub async fn init() -> Skin {
    let skin = Skin::from_name(&repository::get_setting("skin").await.unwrap_or_default());
    install(skin);
    let idx = ALL.iter().position(|s| *s == skin).unwrap_or(0) as u8;
    CURRENT.store(idx, Ordering::Relaxed);
    skin
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_background_follows_page_token_on_skin_switch() {
        register_themes();
        let prev = theme::current_theme_name();
        let mut seen = std::collections::HashSet::new();
        for skin in ALL {
            let palette = skin.palette();
            let page = hex_color(palette.page);
            assert_eq!(theme_for(skin).background_color, page, "{} 主题底色应与整页背景一致", skin.label());
            assert_eq!(palette.tokens().get("page").map(String::as_str), Some(palette.page));
            assert!(seen.insert(page), "{} 的页面底色与其它皮肤重复", skin.label());

            assert!(theme::set_theme_by_name(skin.name()));
            assert_eq!(theme::get_theme().background_color, page, "切到 {} 后窗口铺底色应同步", skin.label());
        }
        theme::set_theme_by_name(&prev);
    }
}
