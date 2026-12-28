#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "${ROOT_DIR}"

# 0. 清理任何殘留的 QEMU 行程，確保 127.0.0.1:4444 可用
fuser -k 4444/tcp 2>/dev/null || true

# 1. 確保最新離線資產包與遙測幀存在
cargo run -p xtask -- pack --input assets --output target/arctypon_base.apack
cargo run -p xtask -- push --pack target/arctypon_base.apack --output target/push_base.frame

# 2. 注入 OSTD 0.19.0 專屬的 nightly-2026-11-16 工具鏈路徑
NIGHTLY_BIN_DIR="$(dirname "$(rustup which --toolchain nightly-2026-11-16 cargo)")"
export PATH="${NIGHTLY_BIN_DIR}:${PATH}"

# 3. 使用 OSDK 建置 GUI scheme 的開機 ISO
(
  cd "${ROOT_DIR}/kernel"
  cargo osdk build --scheme gui
)

ISO_SRC="${ROOT_DIR}/target/osdk/arctypon-osdk-bin.iso"
ISO_GUI="${ROOT_DIR}/target/osdk/arctypon-gui.iso"
GRUB_CFG="/tmp/arctypon_gui_grub.cfg"

# 4. 產生啟用 UEFI GOP Linear Framebuffer 的 grub.cfg 並注入專屬 GUI ISO
cat > "${GRUB_CFG}" << 'EOF'
set timeout_style=hidden
set timeout=0

insmod all_video
insmod efi_gop
insmod gfxterm
set gfxmode=800x600x32,auto
terminal_output gfxterm
set gfxpayload=keep

menuentry 'arctypon-gui' {
    multiboot2 /boot/arctypon-osdk-bin --
    boot
}
EOF

cp -f "${ISO_SRC}" "${ISO_GUI}"
xorriso -dev "${ISO_GUI}" -boot_image any keep -map "${GRUB_CFG}" /boot/grub/grub.cfg

# 5. 以與 OSDK.toml [scheme.gui.qemu] 相同的參數啟動 QEMU 圖形視窗 + 雙序列埠
exec qemu-system-x86_64 \
  -machine q35,kernel-irqchip=split \
  -cpu Icelake-Server,+x2apic \
  --no-reboot \
  -m 8G \
  -smp 1 \
  -vga std \
  -display gtk \
  -serial chardev:mux \
  -serial tcp:127.0.0.1:4444,server,nowait \
  -monitor chardev:mux \
  -chardev stdio,id=mux,mux=on,signal=off \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -drive if=pflash,format=raw,unit=0,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd \
  -drive if=pflash,format=raw,unit=1,file=/home/luna/.cache/arctypon/OVMF_VARS.fd \
  -cdrom "${ISO_GUI}"
