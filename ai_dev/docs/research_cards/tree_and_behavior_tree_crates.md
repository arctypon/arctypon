# Research Card：樹結構與行為樹三 crate（tree-ds / ego-tree / behaviortree）

- 日期：2026-11-21
- 狀態：research（比較 + 決策卡）
- 來源：crates.io API（tree-ds/ego-tree/behaviortree 0.10.0）；docs.rs（ego-tree 0.11.1/tree-ds 0.2.0/behaviortree 0.10.0）；
  codeberg.org/dibbots/behaviortree（仓库 + LICENSE 全文核實；已自 GitHub 遷移）
- 標籤：arena-tree, node-id, behavior-tree, no_std, determinism, mleague, ngmc-license, capability-tree
- 授權註記：tree-ds **MIT**；ego-tree **ISC**（皆寬鬆可用）；
  behaviortree **NGMC（禁政府/軍事/商業 + 禁 AI 訓練 + 僅私人教育）→ 與 arctypon 完全不相容，禁止代碼使用**。
- 關聯卡：minecraft_namespaced_id（命名樹）、typed_path（路徑）、envfs（解析凍結）、ostd_soundness（typed frame/POD）、
  pony（systematic testing）、arctypon_lang_question（Rhai/BT 組合）、rule cards（determinism/exhaustive/extension/MLeak）。

## 0. 直接結論
- **樹結構首選 ego-tree**（靜態註冊表/命名樹/capability 前綴樹/Manifest 結構）；tree-ds 備選（自訂 ID 型別）。
- **behaviortree 僅設計靈感，禁止代碼使用**（NGMC）；BT 模式取自 MIT BehaviorTree.CPP → 自實作或評估寬鬆替代。
- **ego-tree detach-but-not-remove → 僅适用靜態/凍結場景**（動態 churn 觸發 MLeak 門禁）。

## 1. ⚠️⚠️ NGMC 授權全文關鍵條款（behaviortree，IP 紅牌）
> The NGMC-License (**No Governmental, Military or Commercial use**)
> Permission is **denied** for governmental, military or commercial purpose ... to copy, modify,
> publish, use, compile, sell, or distribute this software, either in source code form or as a compiled binary.
> Permission is **denied to use anything of this repository for the training of neural nets as used in AI products**.
> For the above cases you need a dedicated license agreement.
> Permission is hereby granted ... for **private and educational purpose only** ...
- Copyright © 2025 Stephan Kunz；AS IS 無擔保。
- **與 arctypon 衝突**：開源發布（publish/distribute）+ AI-agent 開發（反 AI 訓練條款）+ 潛在商業 → 三重不相容。
- 比 envfs（無授權=保留一切權利）更嚴（明文反 AI/反商業）；比 MoonBit relaxed SSPL 更嚴（後者至少允許產物任意授權）。
- **對策**：BT *模式*（tick/Status/ports/blackboard/XML）不受版權保護；原版 **BehaviorTree.CPP 為 MIT** →
  自實作 BT core 或評估寬鬆授權 Rust 替代（bonsai-bt 等，待查）。**不引入 behaviortree crate、不抄其源碼、不餵 AI。**

## 2. 三 crate 事實

### 2.1 ego-tree（ISC，0.11.1 @ 2026-10-21，rust-scraper/ego-tree）
- "Vec-backed ID-tree"；**1349 行/5 檔，100% 文件**；37.4M 總下載/11.3M 近期（scraper HTML DOM）。
- API：`Tree::new(root)`、`root_mut()`、`append/prepend`、`NodeId`、`NodeRef/NodeMut`、`tree!` macro。
- Behavior：≥1 root；**ordered children**；≤1 parent；**detach（orphan）but NOT remove**；
  parent/next_sibling/prev_sibling/first_child/last_child **O(1)**；all methods O(1)；iterators O(n)。
- no_std + alloc（crates.io no-std 分類；Vec-backed）；edition 2024（≥1.85）；serde_core optional。
- **確定性 ✓**：Vec 插入序、穩定 index NodeId、無 Rc/RefCell/HashMap。
- **⚠️ MLeak**：detach-not-remove → arena 單調增長、slot 永不回收 → 動態 churn 洩漏；
  **僅适用 boot-time 靜態/凍結註冊表**（route-fixed，接 envfs 解析凍結/OSTD typed frame）。
- NodeId = runtime handle（不持久化）；value T = (NameId, actor data) → 雙層（Minecraft 穩定名 ↔ 運行期 handle）。

### 2.2 tree-ds（MIT，0.2.0 @ 2025-07-17，clementwanjau/tree-ds）
- 2679 行/8 檔；37.7K 總下載/13.4K 近期；MSRV 1.71，edition 2021。
- API：`Tree<T,Q>`（T=value，Q=NodeId 型別，任何 Eq+Clone）、`Node::new(id,value)`、
  `add_node(node,parent)→Result<NodeId>`、`get_node_by_id→Option<&Node>`、`get_subtree`、
  `traverse(TraversalStrategy::{PreOrder,PostOrder,InOrder})`。
- **Q 可自訂 → 可直接用 NameId 作為 node ID**（語義 ID，非 index）。
- features：`no_std`（alloc）✓、`serde`/`compact_serde`、`async`、`auto_id`、`print_node_id`。
- **⚠️ auto_id = sequential_gen + lazy_static/spin 全域計數器** → 確定性紅線疑慮（全域可變狀態）；
  **用手動 ID（默认）避開**。依賴：lazy_static/sequential_gen/serde/spin/thiserror（較 ego-tree 重）。
- Result/Option 返回 ✓（穷尽）；node removal 支援待查（MLeak 對比 ego-tree）。

### 2.3 behaviortree（NGMC ⚠️，0.10.0 @ 2026-11-17，codeberg dibbots/behaviortree，homepage dibbots.com）
- "A #![no_std] compatible behavior tree library similar to BehaviorTree.CPP"；MSRV **1.95.0**，edition 2024。
- 0.10.0 為薄 re-export（150 行）；實作在 sub-crates：
  behaviortree-core/-factory/-behaviors/-derive、databoard（blackboard）、dataport（ports）、tinyscript（scripting）、woxml（XML）。
- **BehaviorState{Success,Failure,Running,Skipped}**（4 變體 enum，穷尽 ✓）；BehaviorKind{Action,Condition,Control,Decorator}。
- **typed ports**（PortArray/PortMap/PortVec，In/Out/InOut，PortHandle type-checked locked ref）= 窄 ABI。
- **Blackboard（Databoard）**：階層式 thread-safe name/value store；name=Arc<str>；value=AnyPortValue(Any+Send+Sync+Debug+Clone)；
  subtree remapping（`{=}`/`_autoremap`/`@root`）；backup/restore。**locks（Mutex/RwLock async/BlockingMutex）→ 並發 tick 不確定性風險**。
- **XML = BehaviorTree.CPP v4 格式**，Groot2 編輯/監控；woxml/roxmltree 解析（embedded 深度受限）。
- Scripting = **tinyscript**（Script/ScriptCondition 讀寫 blackboard）；pre/post-conditions（_failureIf/_successIf/_skipIf/_while/_onSuccess/_onFailure/_post/_onHalted）。
- core controls（Fallback/Sequence/Parallel/SubTree）恆可用；additional behaviors per-feature。
- **std feature = files/plugins/std time/tokio**；timed behaviors（Sleep/Delay/Timeout）embedded 用 **embassy-time**（app 提供 driver，Ariel OS/Embassy）→ ambient time ✗。
- default = std+factory+groot+observer+all_behaviors；**default-features=false 可縮至 no_std core**。
- embedded 範例：Ariel OS、Embassy；BehaviorTree 上限 65536 elements（u16 index）；Arc 用 portable-atomic。
- **red-line 衝突**：std 拉 rand/tokio/uuid/sleep/timeout（確定性 ✗）；tinyscript 與 Rhai 決策重疊；NGMC（IP ✗）。
- 仓库遷移 GitHub→Codeberg；Codeberg 新 ToU 限制 LLM 生成內容（平台政策_note）。

## 3. 紅線交叉檢查
| 紅線 | ego-tree | tree-ds | behaviortree |
|---|---|---|---|
| 確定性 | ✓ Vec 插入序/穩定 index/無 HashMap | ⚠️ auto_id 全域計數器（手動 ID 避開） | ✗ std rand/tokio/uuid/embassy-time；no_std core + 排除 timed/parallel/async + 單執行緒 sync tick 才可能 ✓ |
| 穷尽解构 | ✓ Result/Option | ✓ Result/Option | ✓ BehaviorState 4-variant enum |
| 擴展安全 | — | — | ✓ typed ports=窄 ABI；blackboard remapping=capability-scoped views；pre-conditions=准入守衛 |
| MLeak（RAPx） | ⚠️ detach-not-remove → 靜態 OK/動態洩漏 | 待查 removal | NGMC 不能用 |
| 授權/IP | ✓ ISC | ✓ MIT | ✗✗ NGMC 禁商業+禁 AI 訓練+禁散布 |
| no_std | ✓ +alloc | ✓ feature | ✓ +alloc（core） |

## 4. 對 arctypon 的提煉
1. **命名/註冊表樹**（Minecraft ns:path 階層 + typed-path + envfs 解析凍結）→ **ego-tree arena**：
   NodeId=runtime handle（不持久化），value=(NameId, actor data)；boot 建樹凍結（route-fixed）；
   detach-not-remove 在靜態場景無害（無 churn）。
2. **capability 前綴樹**（acme:drv/*）→ ego-tree ordered children + O(1) navigation 做前綴匹配；
   或專用 trie（tree-ds 無 trie，另找）。
3. **Manifest 結構樹** → ego-tree + serde_core（ISC，內容定址序列化）。
4. **行為組合（arctypon-lang）** → **BT 模式作為 Rhai/WASM leaf actions 之上的組合骨架**：
   - **自實作 BT core**（MIT BehaviorTree.CPP 靈感）或評估寬鬆替代；**不用 behaviortree crate（NGMC）、不用 tinyscript（用 Rhai，接前卡）**。
   - host 解析 BT XML → 凍結樹 → Manifest 內容定址攜帶（同 Rhai grain-compile 模式，kernel 無 XML parser）。
   - tick 由 sim scheduler 驅動（Pony systematic testing，seed-replayed）；**排除 timed/parallel/async behaviors**；
     單執行緒 sync Sequence/Fallback → blackboard locks 無競爭 → 確定性。
   - BT typed ports = capability_token 窄 ABI；blackboard remapping = capability-scoped views（Pony/envfs 共鳴）；
     pre-conditions = capability 准入檢查（Kgent 式守衛）。
   - BehaviorState 4-variant → ABI 錯誤映射穷尽；Running → 下個 tick（事件驅動，eBPF sketch 共鳴）。

## 5. 候選 target_cards
1. `ego_tree_registry`：靜態命名/註冊表樹（boot 凍結，NodeId↔NameId 雙層，ego-tree ISC）。
2. `bt_composition_layer`：自實作 BT core（MIT BehaviorTree.CPP 靈感，Rhai/WASM actions，確定性 tick，排除 NGMC crate/tinyscript）。
3. `capability_prefix_tree`：前綴匹配授權（ego-tree 或 trie）。
4. （低優先）`permissive_bt_alternatives`：bonsai-bt 等寬鬆 BT crate 授權/no_std/確定性查核；`tree_ds_removal_audit`。

## 6. 開放問題
- ego-tree `#![no_std]`+alloc 源碼確認；detach-not-remove 的 arena 回收（靜態 OK；動態需 slab/compaction 或换 crate）。
- tree-ds node removal 支援（MLeak 對比）；auto_id sequential_gen 在 no_std 的全域狀態行為。
- 寬鬆 BT 替代（bonsai-bt/behavior_tree/bt）授權/no_std/確定性/BehaviorState 變體查核。
- **BehaviorTree.CPP 原版 MIT 確認**（自實作依據）；BT 模式哪些元素可安全借鑑（概念非表達）。
- BT blackboard 單執行緒 sync tick 完全確定性驗證；Parallel/Async 排除清單。
- ego-tree edition 2024 vs kernel nightly-2026-07-21（≥1.85 ✓）；behaviortree MSRV 1.95（NGMC 已排除，僅記錄）。
- NGMC「AI 訓練」條款邊界：即使作為 AI 參考素材是否構成「use for training」？保守起見全面回避。

## 7. 參考
- crates.io API（tree-ds 0.2.0/ego-tree 0.11.1/behaviortree 0.10.0）；docs.rs（三者）；
  codeberg.org/dibbots/behaviortree（LICENSE NGMC 全文，2026-11-21 核實）。
- 關聯卡：minecraft_namespaced_id／typed_path／envfs／ostd_soundness／pony／arctypon_lang_question／rule cards。
- BehaviorTree.CPP（MIT，待核實）；Groot2（BT XML v4 編輯器）。