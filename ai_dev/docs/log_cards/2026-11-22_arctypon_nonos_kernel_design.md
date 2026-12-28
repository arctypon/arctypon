# Log Card：2026-11-22 arctypon_nonos_kernel_design.md 收錄

## 事件
撰寫 dev card：arctypon NØNOS-Like Kernel 設計規格

## 來源
綜合 6 張 research cards：
- nonos_microkernel.md
- nonos_ring_separation.md
- asterinas_user_mode.md
- asterinas_osdk.md
- zk_ecosystem.md
- zk_vm_miden_risc0.md

## 關鍵決策
1. 五大支柱：capability microkernel + 三環確定性 + OSTD 分層 + STARK attestation + formal verification
2. Capability token 64 bits（NØNOS 44 bits + 32 bits user-defined）
3. Grant envelope 模式（參考 NØNOS 漏洞修復）
4. Surface registry（actor 間安全共享 memory）
5. Lean 4 + Charon + Aeneas 形式化驗證路線圖
6. cargo-arctypon 工具鏈（參考 OSDK）

## 踩坑
- NØNOS 的 AGPL-3.0 授權限制代碼複製，但設計理念可自由參考
- arctypon 的三環確定性是結構性優勢（NØNOS 無此特性），應在 target_cards 中明確引用

## 下一步
- 拆分 12 個 target_cards（短期 5 個、中期 4 個、長期 3 個）
- 優先實作：capability token + grant envelope（最高優先）
