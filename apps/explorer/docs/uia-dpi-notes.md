# Explorer UI Automation and DPI handoff

Only module declarations are wired. No visible layout or accessibility tree changes yet.

## Window integration

In wndproc (4224), insert this arm before WM_DESTROY once a window root exists.
The placeholder acquire_root_simple must obtain an owned Simple reference from
a previously published root, without waiting. Return directly to skip edit flushing.

```rust
WM_GETOBJECT if lp as i32 == UIA_ROOT_OBJECT_ID => {
    let root = acquire_root_simple(hwnd);
    if root.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    return uia::return_provider(hwnd, wp, lp, root);
}
```

Leave other object IDs to DefWindowProcW. Do not publish a row as the HWND root.
Implement Simple and FragmentRoot on the window provider, including host lookup
via UiaHostProviderFromHwnd, point and focus lookup, and child navigation.
Release the window-owned reference at teardown. The wrapper releases only
the reference supplied to it after UiaReturnRawElementProvider returns.

After painting, snapshot visible hits from the same layout generation. For
Action::Row(p, i) in App.hits (2750, 2950), use app.tab().panes.get(p)
and pane.entries.get(i) to clone entry.name with hit.rect. Skip stale indices.
Use try_lock or an already held guard only for copying state. Release it before
ClientToScreen on both corners, COM calls, allocations of providers or event dispatch.
Pass physical screen bounds to uia::item_provider(name, UIA_LIST_ITEM_CONTROL_TYPE_ID, rect).
Use empty bounds for fully clipped rows. Publish snapshots after scrolling,
navigation, resize, DPI changes and moves. Give each child a stable runtime ID
and parent/sibling links without creating ownership cycles.

The detached item supports COM identity and lifetime, four properties and
fragment bounds. Navigation, root, runtime ID, patterns, embedded roots and
host currently return null. Focus is unsupported. Add focus and selection
patterns and events before claiming screen-reader support. The COM path
was not exercised. Direct ABI tests are possible, but end-to-end verification
requires a running UIA client. Check with Accessibility Insights and Narrator,
including scrolling, monitor changes and retained references after close.

## DPI migration

Line numbers include both new module declarations. Use metrics_for once per
layout and share it with drawing and hit testing. Recompute on WM_DPICHANGED.
The seven existing base dimensions use dscale_at. bar_h adds separately rounded
nav_h and cmd_h. New fields describe proposed scaling of currently fixed pixels.

| Fields | main.rs locations |
|---|---|
| gap | 671–679, 2413, 2707–2712 |
| pad_small, pad_medium, pad_large | 2252, 2461, 2577 |
| command_icon, small_icon | 2461, 2517, 2920, 3177, 3218 |
| tile_w, tile_h | 2699–2700 |
| large_icon, tile_icon_top | 1067, 2722 |
| row_icon_top, row_text_offset | 2920, 2928 |
| sidebar_row_h, sidebar_icon_top | 3206, 3218 |
| preview_pad, preview_tile | 3259, 3285 |

## Literal audit

The index below groups literal magnitudes by source line in pane layout,
GDI primitives, icon artwork, columns, relayout and drawing. It includes
stroke widths and offsets inside vector paths. Scale path coordinates and
strokes together. Review single-pixel dividers separately for crisp rendering.
For completeness this conservative index also includes non-pixel operands
such as divisors, indices, counts and color factors. Leave those unchanged.
Zero origins and direct dscale calls are excluded. Fonts already use dscale.

### Lines 670-693

| Value | Lines |
|---|---|
| 2 | 670, 681 |
| 8 | 671, 673, 674, 679 |
| 16 | 675, 676 |

### Lines 824-937

| Value | Lines |
|---|---|
| 1 | 844, 856, 884, 899, 926 |
| 3 | 877 |

### Lines 1048-1304

| Value | Lines |
|---|---|
| 1 | 1049, 1051, 1052, 1054, 1057, 1058, 1060, 1062, 1097, 1102, 1103, 1133, 1134, 1137, 1142, 1143, 1151, 1152, 1158, 1159, 1160, 1161, 1166, 1167, 1175, 1176, 1193, 1212, 1235, 1238, 1239, 1240, 1246, 1247, 1248, 1249, 1257, 1258, 1259, 1260, 1261, 1267, 1269, 1275 |
| 2 | 1069, 1070, 1074, 1077, 1078, 1081, 1082, 1085, 1086, 1089, 1091, 1097, 1098, 1107, 1108, 1111, 1114, 1115, 1118, 1119, 1122, 1123, 1134, 1145, 1160, 1161, 1165, 1166, 1167, 1173, 1174, 1182, 1183, 1184, 1185, 1187, 1197, 1198, 1212, 1236, 1239, 1240, 1248, 1249, 1257, 1261, 1276, 1279, 1280, 1283, 1284 |
| 3 | 1077, 1078, 1081, 1082, 1085, 1086, 1098, 1150, 1151, 1152, 1158, 1159, 1165, 1167, 1170, 1175, 1193, 1198, 1201, 1225, 1275, 1294, 1296 |
| 4 | 1089, 1091, 1114, 1115, 1126, 1127, 1128, 1129, 1133, 1134, 1138, 1160, 1161, 1165, 1176, 1182, 1184, 1185, 1192, 1235, 1236, 1258, 1259, 1267, 1268, 1269, 1279, 1280, 1283, 1284, 1297 |
| 5 | 1077, 1078, 1081, 1082, 1085, 1086, 1096, 1104, 1118, 1119, 1122, 1126, 1127, 1138, 1158, 1159, 1164, 1170, 1173, 1174, 1185, 1187, 1197, 1207, 1208, 1209, 1210, 1276 |
| 6 | 1089, 1103, 1104, 1122, 1141, 1143, 1144, 1158, 1159, 1160, 1182, 1183, 1184, 1187, 1198, 1201 |
| 7 | 1091, 1097, 1098, 1107, 1108, 1114, 1123, 1128, 1129, 1165, 1203, 1204, 1205, 1206, 1217, 1237, 1238 |
| 8 | 1102, 1104, 1108, 1114, 1187, 1197, 1276 |
| 9 | 1137, 1138, 1246, 1247, 1276 |
| 10 | 1103, 1104, 1164, 1275 |
| 11 | 1137, 1138 |
| 12 | 1102, 1107, 1108, 1111, 1142, 1143, 1164, 1218, 1219, 1222, 1223 |
| 14 | 1114, 1275 |
| 32 | 1067 |
| 35 | 1232 |
| 55 | 1271 |

### Lines 2222-2374

| Value | Lines |
|---|---|
| 4 | 2247, 2248, 2252, 2262 |
| 6 | 2232 |
| 8 | 2258, 2259 |
| 10 | 2231, 2250, 2263, 2298, 2335 |
| 12 | 2259 |
| 16 | 2250 |
| 24 | 2258, 2259 |
| 28 | 2249, 2252 |
| 50 | 2277 |
| 54 | 2282, 2291 |
| 58 | 2278, 2279 |
| 60 | 2276, 2295 |
| 64 | 2281 |
| 68 | 2294 |
| 70 | 2280 |
| 120 | 2250 |
| 160 | 2248 |
| 260 | 2248 |
| 560 | 2224 |
| 900 | 2223 |

### Lines 2375-2613

| Value | Lines |
|---|---|
| 1 | 2376, 2377, 2440, 2444, 2522, 2530, 2551, 2569, 2603 |
| 2 | 2496, 2532, 2551, 2577 |
| 3 | 2410, 2497 |
| 4 | 2496 |
| 5 | 2461, 2517 |
| 6 | 2461, 2524 |
| 7 | 2445 |
| 8 | 2413, 2559, 2560, 2569 |
| 12 | 2577, 2606 |
| 14 | 2494 |
| 16 | 2517, 2562 |
| 18 | 2461 |
| 20 | 2499 |
| 23 | 2529 |
| 24 | 2531 |
| 25 | 2465 |
| 26 | 2538 |
| 28 | 2465 |
| 30 | 2540 |
| 45 | 2404, 2449 |
| 55 | 2512, 2513 |
| 88 | 2441 |
| 92 | 2501 |

### Lines 2614-2690

| Value | Lines |
|---|---|
| 1 | 2628, 2634, 2644, 2646, 2648, 2672, 2683 |
| 2 | 2623, 2683 |
| 4 | 2654 |
| 6 | 2650 |
| 12 | 2639 |
| 28 | 2619 |
| 29 | 2683 |
| 30 | 2683 |
| 85 | 2618, 2629 |
| 180 | 2642 |

### Lines 2691-2754

| Value | Lines |
|---|---|
| 1 | 2701 |
| 2 | 2722 |
| 3 | 2726 |
| 6 | 2730, 2742 |
| 8 | 2707, 2708, 2712 |
| 10 | 2722 |
| 12 | 2730, 2742 |
| 16 | 2742 |
| 20 | 2730 |
| 32 | 2722 |
| 35 | 2714 |
| 50 | 2730 |
| 68 | 2742 |
| 94 | 2700 |
| 132 | 2699 |

### Lines 2755-2990

| Value | Lines |
|---|---|
| 1 | 2877, 2909, 2979, 2985 |
| 2 | 2877 |
| 3 | 2904, 2924 |
| 4 | 2904, 2968 |
| 5 | 2920 |
| 6 | 2892 |
| 7 | 2860 |
| 8 | 2854, 2855, 2869, 2877, 2904 |
| 10 | 2833, 2854, 2957, 2967, 2969, 2973 |
| 11 | 2860, 2861, 2862 |
| 12 | 2845, 2875, 2898 |
| 13 | 2856 |
| 14 | 2856 |
| 16 | 2861, 2920 |
| 17 | 2855, 2862 |
| 19 | 2763 |
| 20 | 2869, 2875 |
| 22 | 2928 |
| 24 | 2959 |
| 35 | 2900 |
| 85 | 2878 |

### Lines 2991-3114

| Value | Lines |
|---|---|
| 1 | 3044, 3070, 3079, 3106 |
| 2 | 3049, 3050, 3056 |
| 3 | 3096, 3097 |
| 4 | 3012, 3051, 3052, 3077 |
| 5 | 3075 |
| 6 | 3073, 3083, 3093 |
| 7 | 3030 |
| 9 | 3030 |
| 11 | 3032 |
| 12 | 3083, 3093 |
| 15 | 3093 |
| 16 | 3083, 3093 |
| 20 | 3001 |
| 24 | 3010, 3076 |
| 26 | 3040 |
| 40 | 3076 |
| 44 | 3074 |
| 52 | 3032 |
| 56 | 3074 |
| 62 | 3027 |
| 68 | 3038 |
| 72 | 3072 |
| 110 | 3012 |
| 116 | 3022 |
| 140 | 3072 |

### Lines 3115-3252

| Value | Lines |
|---|---|
| 1 | 3124 |
| 3 | 3212 |
| 4 | 3160 |
| 5 | 3177 |
| 6 | 3177, 3208, 3212, 3218 |
| 8 | 3173, 3206, 3218 |
| 10 | 3122, 3135 |
| 12 | 3149, 3162 |
| 16 | 3173, 3177, 3206, 3212, 3218 |
| 18 | 3149, 3162 |
| 22 | 3155, 3168 |
| 24 | 3149, 3162 |
| 26 | 3173 |
| 28 | 3181, 3206 |
| 30 | 3203, 3237, 3251 |
| 32 | 3181 |
| 34 | 3173 |
| 35 | 3243 |
| 36 | 3237 |
| 38 | 3203 |
| 45 | 3211, 3222 |
| 85 | 3125 |

### Lines 3253-3369

| Value | Lines |
|---|---|
| 1 | 3256, 3346 |
| 4 | 3346 |
| 8 | 3257, 3270 |
| 10 | 3294, 3301 |
| 14 | 3349 |
| 16 | 3259, 3270, 3301 |
| 18 | 3261, 3330, 3337 |
| 20 | 3277 |
| 22 | 3294, 3343 |
| 30 | 3285, 3294 |
| 35 | 3273 |
| 38 | 3285 |
| 44 | 3270 |
| 48 | 3294, 3301 |
| 50 | 3301 |
| 55 | 3286 |
| 64 | 3330 |
| 68 | 3337 |
| 82 | 3307 |
| 85 | 3347 |
| 90 | 3270 |
| 150 | 3277 |
