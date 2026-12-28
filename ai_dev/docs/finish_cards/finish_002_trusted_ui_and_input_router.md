# TARGET-002: 可信桌面、SurfaceRegistry 與單一輸入路由

- **狀態**: Target (宏觀目標)
- **對應架構規範**: `SYS-ARCH-ARCTYPON-V1-FINAL` 桌面與輸入路由契約
- **核心公理**: UI 也是攻擊面；表面、焦點、剪貼簿、可信帶與輸入事件全部收斂至能力位與唯一路由之下，防偽造、防偷窺、防搶焦點。

## 一、 目標定義
建立 `#![no_std]` 的 UI 與輸入治理契約，為 Bevy 3D（Ectypon）與 Mirui/Ratatui 控制台提供防欺騙安全邊界：
1. **UI 能力位擴充**：新增 `UI_SURFACE_CREATE`、`UI_SURFACE_SHARE`、`UI_SURFACE_MAP`、`UI_TRUSTED_BAND_SUBMIT`、`INPUT_RAW_DRAIN`、`INPUT_FOCUS_GRANT`、`INPUT_RESERVED_CHORD`、`CLIPBOARD_READ/WRITE/CLEAR`、`UI_SPAWN_WINDOW`、`TOOL_RUN`、`SCREEN_CAPTURE`（預設關閉）。
2. **SurfaceRegistry 與防探測**：僅 owner 或最多 4 個白名單 receiver 可附加表面；任何無權或不存在的 Handle 查詢統一回傳 `ACCESS_DENIED`，不洩漏 Handle 存在性。
3. **可信帶（Trusted Band）**：`z >= 0x4000_0000` 保留給 `arctypane` 系統殼層（顯示 `arctypulse`、`REX` 警報與熔斷提示），拒絕任何 `.hmod` 提交，截圖預設排除該帶。
4. **InputRouter 與 FocusManager**：唯一排空底層輸入環；保留和弦（緊急停機 / 系統中斷）直通系統殼層；焦點轉移僅允許點擊、系統授權或 `arctypulse` 5 秒 spawn 窗口。

## 二、 驗收標準
- 建立表面與輸入路由契約庫（零 `unsafe`、零浮點、完整列舉解構）。
- 通過確定性狀態機單元測試（驗證 Handle 防探測、5 秒焦點過期、保留和弦不可攔截、ToolRunner 子集降權 `[CAP-DENY]`）。
