#!/usr/bin/env bash
set -euo pipefail

echo "=== 🚪 Arctypon 門禁檢查 (v5) ==="

# 納入所有核心層與宿主端工具鏈 Crates
CRATES=(
  -p arctypon-types
  -p arctypon-abi
  -p arctypon-core
  -p arctypon-runtime
  -p arctypon-save
  -p arctypon-sim
  -p arctypon-hud
  -p xtask
)

# 1. 供應鏈與 no_std 純淨度檢查（確保標準庫 std 絕不滲入核心執行期）
echo "--- 🔍 檢查 no_std 依賴純淨度 ---"
if cargo tree -p arctypon-runtime --edges normal | grep -qE "[├└─ ]+std v"; then
  echo "❌ 錯誤：偵測到標準庫 std 滲入 arctypon-runtime！"
  exit 1
fi

# 2. 基礎門禁 (必過，零警告)
echo "--- 🧪 執行格式、Clippy 與單元測試 ---"
cargo fmt --check
cargo clippy "${CRATES[@]}" --all-targets -- -D warnings
cargo test "${CRATES[@]}"

# 3. 宿主端離線編譯與遙測推送幀產出（供 kernel 透過 include_bytes! 零拷貝驗證）
if [ -d assets ]; then
  echo "--- 📦 離線編譯並打包 assets -> target/arctypon_base.apack & target/push_base.frame ---"
  cargo xtask pack --input assets --output target/arctypon_base.apack
  cargo xtask push --pack target/arctypon_base.apack --output target/push_base.frame
fi

# 4. Kernel 門禁 (透過 PATH 注入 OSTD 0.19.0 專屬的 nightly-2026-11-16 工具鏈)
if [ -f kernel/Cargo.toml ]; then
  echo "--- ⚙️ 檢查 Kernel (OSTD) ---"
  NIGHTLY_BIN_DIR="$(dirname "$(rustup which --toolchain nightly-2026-11-16 cargo)")"
  (cd kernel && PATH="${NIGHTLY_BIN_DIR}:${PATH}" cargo osdk test)
fi

# 5. RAPx 深度驗證 (排除依賴 OSDK 裸機目標的 kernel，掃描全數 Crates)
if [[ "${1:-}" == "--rapx" ]]; then
  echo "--- 🛡️ RAPx (v0.8.81) 深度安全與 AI 代碼品質驗證 ---"
  cargo +nightly rapx audit -- --workspace --exclude arctypon
  cargo +nightly rapx check -- --workspace --exclude arctypon
  cargo +nightly rapx deslopify -- --workspace --exclude arctypon
fi

echo "=== ✅ 門禁全數通過 ==="
