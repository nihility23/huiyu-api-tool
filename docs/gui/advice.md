# huiyu-gui 框架缺陷清单

> `advice.md` 累计 62 条已修复条目（1–33 归 `0.1.12`；34–47、49–57 归 `0.1.13`；59–62、63 归 `0.1.14`；64 归 `0.1.15`；#48 为预留空号，#58 为截图误报已撤销）已全部在框架侧修复并归档至 [`advice-finished.md`](advice-finished.md)。
>
> 框架侧修复说明与验收口径见 `huiyu-gui/docs/release/发布总结-0.1.12.md`、`发布总结-0.1.13.md`、`发布总结-0.1.14.md` 与 `发布总结-0.1.15.md`。

### 64. 圆角矩形描边居中于边界导致贴视口一侧边框变细（0.1.15）
- **现象**：Params 页贴近 `ScrollView` 视口左缘的圆角控件左侧边框被裁掉半线宽：「+ 添加参数」按钮（`border-width: 2px`、`border-radius: 6px`）左 1px、其余 2px（200% DPI 下 2px vs 4px 物理像素）；参数表容器 `skin-kv-table`（`border-width: 1px`、`border-radius: 8px`）左边框 1px、上/下边框 2px 物理像素，左右及上下粗细不一致。
- **根因**：`Button::render` 对圆角矩形走 `Rectangle::new_with_radius` + 居中 stroke，描边有一半落在控件矩形之外；而方角按钮走 `draw_square_border` 把四边完整画在矩形内。当按钮左缘与 `ScrollView` 内容视口左缘重合时，外半圈描边被视口裁掉；`ScrollView` 脏子件增量重绘还用子件紧包围盒做裁剪，进一步截掉外描边。
- **框架修复**：
  - `huiyu-gui-render-tiny-skia/src/render/tiny_skia_render.rs::draw_rectangle` / `inset_rect_for_stroke`：带描边矩形路径内缩 `stroke_width / 2`（圆角半径同步内缩，保留 f32 半像素精度），使居中描边外缘恰好落在原矩形边界，四边完整且左右/上下对称，与方角 `draw_square_border` 同口径。
  - `huiyu-gui-core/src/component/widget/scrollview.rs::dirty_child_clip_rect`：脏子件增量重绘裁剪框四周预留 4px 描边余量后再夹到视口，避免紧包围盒裁掉外描边；同时保持越界子件不污染相邻组件。
- **业务回退**：无需回退；不改按钮 `border-width`，不改 `ScrollView` 裁剪语义。
- **验收单测**：`tiny_skia_render::tests::stroked_round_rect_insets_path_by_half_stroke_width`、`scrollview::scrollbar_theme_tests::dirty_child_clip_rect_keeps_stroke_room_and_clamps_to_viewport`。
