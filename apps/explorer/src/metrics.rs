//! Physical pixels for one window DPI snapshot.
#![allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct DpiMetrics {
    pub row_h: i32,
    pub tab_h: i32,
    pub nav_h: i32,
    pub cmd_h: i32,
    pub status_h: i32,
    pub preview_w: i32,
    pub sidebar_w: i32,
    pub command_icon: i32,
    pub preview_tile: i32,
    pub preview_pad: i32,
    pub gap: i32,
    pub tile_w: i32,
    pub tile_h: i32,
    pub large_icon: i32,
    pub small_icon: i32,
    pub tile_icon_top: i32,
    pub row_icon_top: i32,
    pub row_text_offset: i32,
    pub sidebar_icon_top: i32,
    pub sidebar_row_h: i32,
    pub pad_small: i32,
    pub pad_medium: i32,
    pub pad_large: i32,
    pub bar_h: i32,
}
pub fn metrics_for(dpi: i32) -> DpiMetrics {
    let scale = |v: i32| super::dscale_at(v, dpi);
    DpiMetrics {
        row_h: scale(super::ROW_H_BASE),
        tab_h: scale(super::TAB_H_BASE),
        nav_h: scale(super::NAV_H_BASE),
        cmd_h: scale(super::CMD_H_BASE),
        status_h: scale(super::STATUS_H_BASE),
        preview_w: scale(super::PREVIEW_W_BASE),
        sidebar_w: scale(super::SIDEBAR_W_BASE),
        command_icon: scale(18),
        preview_tile: scale(38),
        preview_pad: scale(16),
        gap: scale(8),
        tile_w: scale(132),
        tile_h: scale(94),
        large_icon: scale(32),
        small_icon: scale(16),
        tile_icon_top: scale(10),
        row_icon_top: scale(5),
        row_text_offset: scale(22),
        sidebar_icon_top: scale(6),
        sidebar_row_h: scale(28),
        pad_small: scale(4),
        pad_medium: scale(6),
        pad_large: scale(12),
        bar_h: scale(super::NAV_H_BASE) + scale(super::CMD_H_BASE),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn values(m: DpiMetrics) -> [i32; 24] {
        [
            m.row_h,
            m.tab_h,
            m.nav_h,
            m.cmd_h,
            m.status_h,
            m.preview_w,
            m.sidebar_w,
            m.command_icon,
            m.preview_tile,
            m.preview_pad,
            m.gap,
            m.tile_w,
            m.tile_h,
            m.large_icon,
            m.small_icon,
            m.tile_icon_top,
            m.row_icon_top,
            m.row_text_offset,
            m.sidebar_icon_top,
            m.sidebar_row_h,
            m.pad_small,
            m.pad_medium,
            m.pad_large,
            m.bar_h,
        ]
    }
    #[test]
    fn reference_scaling() {
        for dpi in [96, 120, 144, 192, 101, 103] {
            let s = |v: i32| (v * dpi + 48) / 96;
            assert_eq!(
                values(metrics_for(dpi)),
                [
                    s(26),
                    s(34),
                    s(40),
                    s(36),
                    s(28),
                    s(330),
                    s(200),
                    s(18),
                    s(38),
                    s(16),
                    s(8),
                    s(132),
                    s(94),
                    s(32),
                    s(16),
                    s(10),
                    s(5),
                    s(22),
                    s(6),
                    s(28),
                    s(4),
                    s(6),
                    s(12),
                    s(40) + s(36)
                ]
            );
        }
    }
    #[test]
    fn monotonic() {
        for dpi in 1..960 {
            for (a, b) in values(metrics_for(dpi))
                .into_iter()
                .zip(values(metrics_for(dpi + 1)))
            {
                assert!(a <= b, "at {dpi} DPI");
            }
        }
    }
}
