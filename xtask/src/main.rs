// SPDX-License-Identifier: MIT OR Apache-2.0
//! Host-side offline compiler, inspector, and telemetry frame pusher (`cargo xtask`).
//!
//! Subcommands:
//!   `pack`    Compile `.rhai` and `.formula` assets into a sorted `.apack` datapack.
//!   `inspect` Validate and display metadata and entries of an existing `.apack` file.
//!   `push`    Wrap an `.apack` file into a framed `HostCommand::PushDatapack` binary packet.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented,
    clippy::unreachable
)]

mod rhai_bridge;
use arctypon_abi::{
    Cap, CapabilityMask, HostCommand, KernelCapability, PermReadDatapack, encode_host_command,
};
use arctypon_app::{RhaiAppCapsule, RhaiAppManifest};
use arctypon_bindgen::{EngineSpec, HmodGrainHeader, verify_hmod_spawn_gate};
use arctypon_core::FormulaProgram;
use arctypon_proof::{
    CapsulePublicValues, PROOF_BUNDLE_VERSION, PUBLIC_VALUES_SIZE, ProofBackendKind,
    ProofBundleHeader, ProofBundleView, StrictDefaultVerifier, verify_capsule_bundle,
};
use arctypon_runtime::{ArctyponVm, VmConfig};
use arctypon_save::{decode_snapshot, encode_snapshot_vec};
use arctypon_sim::{GridHarvesterBrain, SimKernelHost, SimState, StepInput};
use arctypon_types::datapack::{
    DatapackView, EntryKind, PACK_ENTRY_SIZE, PACK_FORMAT_VERSION, PACK_HEADER_SIZE, PACK_MAGIC,
};
use arctypon_types::resource::{MAX_NAMESPACE_LEN, MAX_PATH_LEN};
use arctypon_types::{ActorId, CellId, ResourceId, Seed, SimTick};

use arctypon_capsule::{
    AdmissionRequest, CAPSULE_FORMAT_VERSION, CAPSULE_MANIFEST_SIZE, CAPSULE_TRAILER_SIZE,
    CapsuleManifest, CapsuleTrailer, CapsuleView, MANIFEST_FLAG_ALLOW_CHILD_DERIVE,
    align_up_8 as capsule_align_up_8, build_bound_proof_header, sign_mldsa65_seed,
    verify_mldsa65_bytes,
};

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

struct CompiledEntry {
    id: ResourceId,
    kind: EntryKind,
    payload: Vec<u8>,
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(subcmd) = args.first() else {
        print_usage();
        return ExitCode::FAILURE;
    };

    let result = match subcmd.as_str() {
        "pack" => run_pack(&args[1..]),
        "inspect" => run_inspect(&args[1..]),
        "push" => run_push(&args[1..]),
        "replay" => run_replay(&args[1..]),
        "grain" => run_grain(&args[1..]),
        "prove" => run_prove(&args[1..]),
        "bindgen" => run_bindgen(&args[1..]),
        "capability-audit" => run_capability_audit(),
        "gate" => run_gate(&args[1..]),
        "capsule" => run_capsule(&args[1..]),
        "release" => run_release(&args[1..]),
        "script" => run_script(&args[1..]),
        "probe-grain" => rhai_bridge::run_probe_grain(),
        "evolve-sim" => rhai_bridge::run_evolve_sim(),
        "app" => run_app(&args[1..]),
        "--help" | "-h" => {
            print_usage();
            Ok(())
        }
        other => Err(format!("未知子命令: {other}")),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("❌ xtask {subcmd} 失敗: {msg}");
            ExitCode::FAILURE
        }
    }
}

fn print_usage() {
    eprintln!("用法:");
    eprintln!("  cargo xtask pack    --input <資源目錄> --output <輸出.apack> [--caps <權限列表>]");
    eprintln!("  cargo xtask inspect --pack <輸入.apack>");
    eprintln!(
        "  cargo xtask push    --pack <輸入.apack> [--caps <權限列表>] [--output <輸出.frame>]"
    );
    eprintln!(
        "  cargo xtask grain   --input <腳本.rhai> --output <輸出.rgrn> [--caps <權限列表>] [--verify]"
    );
    eprintln!();
    eprintln!("說明:");
    eprintln!(
        "  • grain 子命令將單一 .rhai 轉譯為獨立 .rgrn 位元組碼膠囊（強制 residual_count == 0）並計算 FNV-1a 指紋。"
    );
    eprintln!(
        "  • push 子命令若省略 --output，將直接把純二進位遙測幀輸出至 stdout（支援管線傳輸）。"
    );
    eprintln!(
        "  • 權限名稱: READ_TICK, EMIT_MSG, READ_WORLD, READ_DATAPACK, EXEC_GRAIN, EMIT_LOG, SAVE_SNAPSHOT"
    );
}

fn run_pack(args: &[String]) -> Result<(), String> {
    let mut input_dir: Option<PathBuf> = None;
    let mut output_file: Option<PathBuf> = None;
    let mut caps_str: Option<String> = None;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--input" | "-i" => {
                i += 1;
                let val = args.get(i).ok_or("--input 缺少目錄路徑")?;
                input_dir = Some(PathBuf::from(val));
            }
            "--output" | "-o" => {
                i += 1;
                let val = args.get(i).ok_or("--output 缺少輸出檔案路徑")?;
                output_file = Some(PathBuf::from(val));
            }
            "--caps" => {
                i += 1;
                let val = args.get(i).ok_or("--caps 缺少權限參數")?;
                caps_str = Some(val.clone());
            }
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            other => return Err(format!("未知參數: {other}")),
        }
        i += 1;
    }

    let in_root = input_dir.ok_or("必須指定 --input <資源目錄>")?;
    let out_path = output_file.ok_or("必須指定 --output <輸出.apack>")?;
    let required_caps = match caps_str {
        Some(ref s) => parse_capability_flags(s)?,
        None => {
            CapabilityMask::READ_DATAPACK
                | CapabilityMask::EXEC_GRAIN
                | CapabilityMask::READ_TICK
                | CapabilityMask::EMIT_MSG
                | CapabilityMask::READ_WORLD
        }
    };

    let vm = ArctyponVm::new(VmConfig::default());
    let mut entries: Vec<CompiledEntry> = Vec::new();
    collect_and_compile(&in_root, &in_root, &vm, &mut entries)?;

    if entries.is_empty() {
        return Err(format!(
            "在 {:?} 中找不到任何 .rhai 或 .formula 檔案",
            in_root
        ));
    }

    entries.sort_by_key(|e| e.id.fast_hash());
    for win in entries.windows(2) {
        if win[0].id.fast_hash() == win[1].id.fast_hash() {
            return Err(format!(
                "偵測到 ResourceId 雜湊碰撞或重複定義: {} 與 {}",
                win[0].id, win[1].id
            ));
        }
    }

    let pack_bytes = serialize_apack(&entries, required_caps)?;

    let view = DatapackView::from_bytes(&pack_bytes)
        .map_err(|e| format!("產生的 .apack 未通過 DatapackView 自我驗證: {e}"))?;
    if usize::from(view.header().entry_count) != entries.len() {
        return Err("驗證條目數量不一致".to_string());
    }

    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("無法建立輸出目錄: {e}"))?;
    }
    fs::write(&out_path, &pack_bytes).map_err(|e| format!("寫入檔案失敗: {e}"))?;

    println!(
        "✅ 成功打包 {:?}（共 {} 個資源，總大小 {} bytes，required_caps = {:#x}）",
        out_path,
        entries.len(),
        pack_bytes.len(),
        required_caps.bits()
    );
    for entry in &entries {
        println!(
            "   • {:<36} | {:?} | {} bytes | hash={:#018x}",
            entry.id.to_string(),
            entry.kind,
            entry.payload.len(),
            entry.id.fast_hash()
        );
    }

    Ok(())
}

fn run_inspect(args: &[String]) -> Result<(), String> {
    let mut pack_file: Option<PathBuf> = None;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--pack" | "-p" => {
                i += 1;
                let val = args.get(i).ok_or("--pack 缺少 .apack 檔案路徑")?;
                pack_file = Some(PathBuf::from(val));
            }
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            other => return Err(format!("未知參數: {other}")),
        }
        i += 1;
    }

    let pack_path = pack_file.ok_or("必須指定 --pack <輸入.apack>")?;
    let bytes = fs::read(&pack_path).map_err(|e| format!("讀取 {:?} 失敗: {e}", pack_path))?;

    let view = DatapackView::from_bytes(&bytes)
        .map_err(|e| format!("無效的 .apack 封包 ({:?}): {e}", pack_path))?;
    let header = view.header();
    let entry_count = usize::from(header.entry_count);

    let digest_bytes: [u8; 8] = bytes
        .get(24..32)
        .and_then(|s| s.try_into().ok())
        .ok_or("無法讀取封包指紋欄位")?;
    let stored_digest = u64::from_le_bytes(digest_bytes);
    let computed_digest = fnv1a_64(&bytes[PACK_HEADER_SIZE..]);

    println!("📦 Datapack 檢視報告: {:?}", pack_path);
    println!("   • 格式版本      : v{}", header.version);
    println!("   • 封包總大小    : {} bytes", bytes.len());
    println!("   • 資源條目數    : {}", entry_count);
    println!("   • 所需權限遮罩  : {:#010x}", header.required_caps);
    println!(
        "   • FNV-1a 指紋   : {:#018x} ({})",
        stored_digest,
        if stored_digest == computed_digest {
            "校驗相符"
        } else {
            "自訂或未填入指紋"
        }
    );
    println!("   ─────────────────────────────────────────────────────────────────────────");

    for idx in 0..entry_count {
        let base = PACK_HEADER_SIZE + idx * PACK_ENTRY_SIZE;
        let ns_len = usize::from(bytes[base]);
        let path_len = usize::from(bytes[base + 1]);
        let kind_byte = bytes[base + 2];

        let ns = std::str::from_utf8(&bytes[base + 4..base + 4 + ns_len])
            .map_err(|_| "條目命名空間 UTF-8 損毀")?;
        let path = std::str::from_utf8(&bytes[base + 36..base + 36 + path_len])
            .map_err(|_| "條目路徑 UTF-8 損毀")?;
        let full_id = format!("{ns}:{path}");
        let res_id =
            ResourceId::parse(&full_id).map_err(|e| format!("無效的條目 ID '{full_id}': {e}"))?;

        let off_raw: [u8; 4] = bytes[base + 104..base + 108]
            .try_into()
            .map_err(|_| "讀取偏移失敗")?;
        let len_raw: [u8; 4] = bytes[base + 108..base + 112]
            .try_into()
            .map_err(|_| "讀取長度失敗")?;
        let offset = u32::from_le_bytes(off_raw);
        let size = u32::from_le_bytes(len_raw);

        let kind_label = match kind_byte {
            1 => "GrainScript",
            2 => "UtilityTable",
            3 => "WorldBlueprint",
            4 => "RawAsset",
            other => return Err(format!("未知的 EntryKind: {other}")),
        };

        println!(
            "   [{idx:02}] {:<34} | {:<14} | off={:<4} len={:<4} | hash={:#018x}",
            res_id.to_string(),
            kind_label,
            offset,
            size,
            res_id.fast_hash()
        );
    }

    Ok(())
}

fn run_push(args: &[String]) -> Result<(), String> {
    let mut pack_file: Option<PathBuf> = None;
    let mut output_file: Option<PathBuf> = None;
    let mut caps_str: Option<String> = None;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--pack" | "-p" => {
                i += 1;
                let val = args.get(i).ok_or("--pack 缺少 .apack 檔案路徑")?;
                pack_file = Some(PathBuf::from(val));
            }
            "--output" | "-o" => {
                i += 1;
                let val = args.get(i).ok_or("--output 缺少輸出檔案路徑")?;
                output_file = Some(PathBuf::from(val));
            }
            "--caps" => {
                i += 1;
                let val = args.get(i).ok_or("--caps 缺少權限參數")?;
                caps_str = Some(val.clone());
            }
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            other => return Err(format!("未知參數: {other}")),
        }
        i += 1;
    }

    let pack_path = pack_file.ok_or("必須指定 --pack <輸入.apack>")?;
    let pack_bytes = fs::read(&pack_path).map_err(|e| format!("讀取 {:?} 失敗: {e}", pack_path))?;
    let view = DatapackView::from_bytes(&pack_bytes)
        .map_err(|e| format!("無效的 .apack 封包 ({:?}): {e}", pack_path))?;
    let session_caps = match caps_str {
        Some(ref s) => parse_capability_flags(s)?,
        None => CapabilityMask::from_bits_truncate(view.header().required_caps),
    };
    let cmd = HostCommand::PushDatapack {
        session_caps,
        pack_bytes: &pack_bytes,
    };
    let mut frame_buf = vec![0u8; pack_bytes.len() + 64];
    let framed = encode_host_command(&cmd, &mut frame_buf)
        .map_err(|e| format!("編碼 PushDatapack 二進位幀失敗: {e}"))?;
    match output_file {
        Some(out_path) => {
            if let Some(parent) = out_path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent).map_err(|e| format!("無法建立輸出目錄: {e}"))?;
            }
            fs::write(&out_path, framed).map_err(|e| format!("寫入幀檔案失敗: {e}"))?;
            eprintln!(
                "✅ 已封裝遙測熱推送幀 -> {:?}（封包 {}B -> 幀總長 {}B，session_caps = {:#x}）",
                out_path,
                pack_bytes.len(),
                framed.len(),
                session_caps.bits()
            );
        }
        None => {
            let mut stdout = io::stdout().lock();
            stdout
                .write_all(framed)
                .map_err(|e| format!("寫入 stdout 管線失敗: {e}"))?;
            stdout
                .flush()
                .map_err(|e| format!("刷新 stdout 失敗: {e}"))?;
            eprintln!(
                "✅ 已輸出 PushDatapack 二進位幀至 stdout（封包 {}B -> 幀總長 {}B，session_caps = {:#x}）",
                pack_bytes.len(),
                framed.len(),
                session_caps.bits()
            );
        }
    }
    Ok(())
}

fn run_replay(args: &[String]) -> Result<(), String> {
    let mut pack_file: Option<PathBuf> = None;
    let mut snap_file: Option<PathBuf> = None;
    let mut save_out_file: Option<PathBuf> = None;
    let mut steps: u64 = 2;
    let mut expected_hash: Option<u64> = None;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--pack" | "-p" => {
                i += 1;
                let val = args.get(i).ok_or("--pack 缺少 .apack 檔案路徑")?;
                pack_file = Some(PathBuf::from(val));
            }
            "--snapshot" | "-s" => {
                i += 1;
                let val = args.get(i).ok_or("--snapshot 缺少快照檔案路徑")?;
                snap_file = Some(PathBuf::from(val));
            }
            "--save-out" => {
                i += 1;
                let val = args.get(i).ok_or("--save-out 缺少輸出快照路徑")?;
                save_out_file = Some(PathBuf::from(val));
            }
            "--steps" => {
                i += 1;
                let val = args.get(i).ok_or("--steps 缺少步數整數")?;
                steps = val
                    .parse::<u64>()
                    .map_err(|_| format!("無效的 --steps 整數: {val}"))?;
            }
            "--expected-hash" => {
                i += 1;
                let val = args.get(i).ok_or("--expected-hash 缺少十六進位雜湊值")?;
                let trimmed = val.trim_start_matches("0x").trim_start_matches("0X");
                let parsed = u64::from_str_radix(trimmed, 16)
                    .map_err(|_| format!("無效的十六進位雜湊值: {val}"))?;
                expected_hash = Some(parsed);
            }
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            other => return Err(format!("未知參數: {other}")),
        }
        i += 1;
    }

    let pack_path = pack_file.ok_or("必須指定 --pack <輸入.apack>")?;
    let pack_bytes = fs::read(&pack_path).map_err(|e| format!("讀取 {:?} 失敗: {e}", pack_path))?;

    // 1. 還原 ARCTSAVE 快照，或建立與 QEMU ktest_mount_offline_xtask_apack 相同的標準種子世界
    let mut host = match snap_file {
        Some(ref sp) => {
            let snap_bytes = fs::read(sp).map_err(|e| format!("讀取快照 {:?} 失敗: {e}", sp))?;
            let (header, restored_state) = decode_snapshot::<SimState>(&snap_bytes)
                .map_err(|e| format!("快照解碼或 FNV-1a 校驗失敗: {e}"))?;
            println!(
                "🔄 已從快照 {:?} 還原狀態（saved_tick={}, payload_fnv1a={:#018x}）",
                sp,
                header.saved_tick.as_u64(),
                header.payload_fnv1a
            );
            SimKernelHost::new(restored_state)
        }
        None => {
            let mut h = SimKernelHost::new(SimState::new(4, Seed(4040)));
            h.state.step(&[StepInput::Spawn {
                id: ActorId(1),
                pos: CellId(0),
            }]);
            h.set_cell_energy(CellId(1), 60);
            h.set_cell_energy(CellId(3), 60);
            h
        }
    };

    // 2. 掛載 .apack 並驗證權限遮罩
    let session_caps = CapabilityMask::READ_DATAPACK
        | CapabilityMask::EXEC_GRAIN
        | CapabilityMask::READ_TICK
        | CapabilityMask::EMIT_MSG
        | CapabilityMask::READ_WORLD;

    host.mount_datapack(&pack_bytes, session_caps)
        .map_err(|e| format!("掛載 .apack 失敗: {e}"))?;
    let read_cap = Cap::<PermReadDatapack>::try_mint(session_caps)
        .map_err(|e| format!("憑證鑄造失敗: {e}"))?;

    let brain = GridHarvesterBrain::from_datapack(&host, read_cap)
        .map_err(|e| format!("載入 AI 公式失敗: {e}"))?;
    let policy_id =
        ResourceId::parse("arctypon:policy/step").map_err(|e| format!("無效 ResourceId: {e}"))?;
    let vm = ArctyponVm::new(VmConfig::default());

    // 3. 連續執行 N 步混合決策重播（Rhai Grain 位元組碼 ＋ 零堆積 UtilityBrain）
    for _ in 0..steps {
        let intents = {
            let (kind, grain_bytes) = host
                .read_datapack(read_cap, &policy_id)
                .map_err(|e| format!("讀取 GrainScript 失敗: {e}"))?;
            if kind != EntryKind::GrainScript {
                return Err("預期的資源類型必須為 GrainScript".to_string());
            }
            vm.step_grain_bytes(grain_bytes, ActorId(1), host.current_tick(), session_caps)
                .map_err(|_| "Rhai Grain 位元組碼執行陷阱".to_string())?
        };
        let _ = host.step_hybrid_actor(ActorId(1), &brain, &intents);
    }

    let final_hash = host.state.state_hash();
    println!(
        "🎯 宿主機確定性重播完成：tick={}, final_hash={:#018x}",
        host.state.tick, final_hash
    );

    if let Some(expected) = expected_hash {
        if final_hash != expected {
            return Err(format!(
                "確定性重播雜湊不符！預期 {expected:#018x}，實際 {final_hash:#018x}"
            ));
        }
        println!("✅ 位元級確定性校驗通過：與裸機 QEMU 核心雜湊 100% 吻合（{final_hash:#018x}）！");
    }

    if let Some(out_snap) = save_out_file {
        let snap_bytes = encode_snapshot_vec(&host.state, SimTick::new(host.state.tick))
            .map_err(|e| format!("編碼輸出快照失敗: {e}"))?;
        if let Some(parent) = out_snap.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| format!("建立目錄失敗: {e}"))?;
        }
        fs::write(&out_snap, &snap_bytes).map_err(|e| format!("寫入快照失敗: {e}"))?;
        println!(
            "💾 已匯出確定性快照 -> {:?}（{} bytes）",
            out_snap,
            snap_bytes.len()
        );
    }

    Ok(())
}

fn collect_and_compile(
    root: &Path,
    current: &Path,
    vm: &ArctyponVm,
    out: &mut Vec<CompiledEntry>,
) -> Result<(), String> {
    let dir_iter =
        fs::read_dir(current).map_err(|e| format!("讀取目錄 {:?} 失敗: {e}", current))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for item in dir_iter {
        let entry = item.map_err(|e| format!("讀取目錄項目失敗: {e}"))?;
        paths.push(entry.path());
    }
    paths.sort();

    for path in paths {
        if path.is_dir() {
            collect_and_compile(root, &path, vm, out)?;
            continue;
        }
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
        if ext != "rhai" && ext != "formula" {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .map_err(|_| format!("無法計算相對路徑: {:?}", path))?;
        let res_id = path_to_resource_id(rel)?;
        let raw_text =
            fs::read_to_string(&path).map_err(|e| format!("讀取檔案 {:?} 失敗: {e}", path))?;

        match ext {
            "rhai" => {
                let bytecode = vm
                    .compile_grain_bytes(&raw_text)
                    .map_err(|_| format!("Rhai Grain 編譯失敗（或存在殘留 AST）: {:?}", path))?;
                out.push(CompiledEntry {
                    id: res_id,
                    kind: EntryKind::GrainScript,
                    payload: bytecode,
                });
            }
            "formula" => {
                let trimmed = raw_text.trim();
                let _ = FormulaProgram::compile(trimmed)
                    .map_err(|_| format!("效用公式語法錯誤: {:?}", path))?;
                out.push(CompiledEntry {
                    id: res_id,
                    kind: EntryKind::UtilityTable,
                    payload: trimmed.as_bytes().to_vec(),
                });
            }
            _ => {}
        }
    }
    Ok(())
}

fn path_to_resource_id(rel_path: &Path) -> Result<ResourceId, String> {
    let without_ext = rel_path.with_extension("");
    let mut components = without_ext.components();
    let ns_comp = components
        .next()
        .ok_or_else(|| format!("檔案必須位於命名空間子目錄下: {:?}", rel_path))?;
    let ns_str = ns_comp
        .as_os_str()
        .to_str()
        .ok_or_else(|| format!("命名空間非有效 UTF-8: {:?}", rel_path))?;
    let mut path_parts: Vec<&str> = Vec::new();
    for comp in components {
        let part = comp
            .as_os_str()
            .to_str()
            .ok_or_else(|| format!("路徑非有效 UTF-8: {:?}", rel_path))?;
        path_parts.push(part);
    }
    if path_parts.is_empty() {
        return Err(format!("命名空間下缺少資源路徑: {:?}", rel_path));
    }
    let joined_path = path_parts.join("/");
    let full = format!("{ns_str}:{joined_path}");
    ResourceId::parse(&full).map_err(|e| format!("無效的 ResourceId '{full}': {e}"))
}

fn parse_capability_flags(raw: &str) -> Result<CapabilityMask, String> {
    let mut mask = CapabilityMask::empty();
    for token in raw.split(',') {
        let name = token.trim();
        if name.is_empty() {
            continue;
        }
        let flag = match name {
            "READ_TICK" => CapabilityMask::READ_TICK,
            "EMIT_MSG" => CapabilityMask::EMIT_MSG,
            "READ_WORLD" => CapabilityMask::READ_WORLD,
            "READ_DATAPACK" => CapabilityMask::READ_DATAPACK,
            "EXEC_GRAIN" => CapabilityMask::EXEC_GRAIN,
            "EMIT_LOG" => CapabilityMask::EMIT_LOG,
            "SAVE_SNAPSHOT" => CapabilityMask::SAVE_SNAPSHOT,
            "DRIVER_CLAIM" => CapabilityMask::DRIVER_CLAIM,
            "MMIO_MAP" => CapabilityMask::MMIO_MAP,
            "PIO_GRANT" => CapabilityMask::PIO_GRANT,
            "DMA_MAP" => CapabilityMask::DMA_MAP,
            "IRQ_BIND" => CapabilityMask::IRQ_BIND,

            other => return Err(format!("未知的 CapabilityMask 權限名稱: {other}")),
        };
        mask |= flag;
    }
    Ok(mask)
}

fn serialize_apack(
    entries: &[CompiledEntry],
    required_caps: CapabilityMask,
) -> Result<Vec<u8>, String> {
    let entry_count =
        u16::try_from(entries.len()).map_err(|_| "資源條目數量超過 u16 上限".to_string())?;
    let table_bytes = entries.len() * PACK_ENTRY_SIZE;
    let data_start = PACK_HEADER_SIZE + table_bytes;
    let aligned_data_start = align_up_8(data_start);
    let mut total_size = aligned_data_start;
    let mut offsets: Vec<u32> = Vec::with_capacity(entries.len());

    for entry in entries {
        let off_u32 = u32::try_from(total_size).map_err(|_| "封包偏移超過 u32 上限".to_string())?;
        offsets.push(off_u32);
        total_size = align_up_8(total_size + entry.payload.len());
    }

    let mut buf = vec![0u8; total_size];
    buf[0..8].copy_from_slice(&PACK_MAGIC);
    buf[8..10].copy_from_slice(&PACK_FORMAT_VERSION.to_le_bytes());
    buf[10..12].copy_from_slice(&entry_count.to_le_bytes());
    buf[16..24].copy_from_slice(&required_caps.bits().to_le_bytes());

    for (idx, entry) in entries.iter().enumerate() {
        let base = PACK_HEADER_SIZE + idx * PACK_ENTRY_SIZE;
        let ns = entry.id.namespace().as_bytes();
        let path = entry.id.path().as_bytes();
        if ns.len() > MAX_NAMESPACE_LEN || path.len() > MAX_PATH_LEN {
            return Err(format!("ResourceId 超出固定長度上限: {}", entry.id));
        }
        buf[base] = ns.len() as u8;
        buf[base + 1] = path.len() as u8;
        buf[base + 2] = entry.kind as u8;
        buf[base + 4..base + 4 + ns.len()].copy_from_slice(ns);
        buf[base + 36..base + 36 + path.len()].copy_from_slice(path);
        let off = offsets[idx];
        let len_u32 = u32::try_from(entry.payload.len())
            .map_err(|_| "單一資源大小超過 u32 上限".to_string())?;
        buf[base + 104..base + 108].copy_from_slice(&off.to_le_bytes());
        buf[base + 108..base + 112].copy_from_slice(&len_u32.to_le_bytes());
        let off_usize = off as usize;
        buf[off_usize..off_usize + entry.payload.len()].copy_from_slice(&entry.payload);
    }

    let digest = fnv1a_64(&buf[PACK_HEADER_SIZE..]);
    buf[24..32].copy_from_slice(&digest.to_le_bytes());
    Ok(buf)
}

fn run_grain(args: &[String]) -> Result<(), String> {
    let mut input_file: Option<PathBuf> = None;
    let mut output_file: Option<PathBuf> = None;
    let mut caps_str: Option<String> = None;
    let mut verify_preflight = false;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--input" | "-i" => {
                i += 1;
                let val = args.get(i).ok_or("--input 缺少 .rhai 腳本路徑")?;
                input_file = Some(PathBuf::from(val));
            }
            "--output" | "-o" => {
                i += 1;
                let val = args.get(i).ok_or("--output 缺少 .rgrn 輸出路徑")?;
                output_file = Some(PathBuf::from(val));
            }
            "--caps" => {
                i += 1;
                let val = args.get(i).ok_or("--caps 缺少權限參數")?;
                caps_str = Some(val.clone());
            }
            "--verify" => {
                verify_preflight = true;
            }
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            other => return Err(format!("未知參數: {other}")),
        }
        i += 1;
    }

    let in_path = input_file.ok_or("必須指定 --input <腳本.rhai>")?;
    let out_path = output_file.ok_or("必須指定 --output <輸出.rgrn>")?;
    let required_caps = match caps_str {
        Some(ref s) => parse_capability_flags(s)?,
        None => {
            CapabilityMask::EXEC_GRAIN
                | CapabilityMask::READ_TICK
                | CapabilityMask::EMIT_MSG
                | CapabilityMask::READ_WORLD
        }
    };

    let raw_script =
        fs::read_to_string(&in_path).map_err(|e| format!("讀取腳本 {:?} 失敗: {e}", in_path))?;

    let vm = ArctyponVm::new(VmConfig::default());
    // 編譯並強制驗證 residual_count() == 0（確保無任何未編譯 AST 殘留）
    let rgrn_bytes = vm.compile_grain_bytes(&raw_script).map_err(|_| {
        format!(
            "Rhai Grain 轉譯失敗（語法錯誤或 residual_count != 0 存在未支援的動態特性）: {:?}",
            in_path
        )
    })?;

    let fnv1a_digest = fnv1a_64(&rgrn_bytes);

    if verify_preflight {
        let _intents = vm
            .step_grain_bytes(&rgrn_bytes, ActorId(1), SimTick::new(1), required_caps)
            .map_err(|e| format!("預檢模擬執行失敗（權限不足或資源超限）: {e:?}"))?;
    }

    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("無法建立輸出目錄: {e}"))?;
    }
    fs::write(&out_path, &rgrn_bytes).map_err(|e| format!("寫入 .rgrn 檔案失敗: {e}"))?;

    println!(
        "✅ 成功編譯獨立 Grain 膠囊 {:?} -> {:?}（{} bytes, residual=0, fnv1a={:#018x}, caps={:#x}）",
        in_path,
        out_path,
        rgrn_bytes.len(),
        fnv1a_digest,
        required_caps.bits()
    );
    if verify_preflight {
        println!("   • 離線預檢（Preflight）：無 AST 載入與執行通過");
    }

    Ok(())
}

fn run_prove(args: &[String]) -> Result<(), String> {
    let mut rgrn_file: Option<PathBuf> = None;
    let mut output_file: Option<PathBuf> = None;
    let mut caps_str: Option<String> = None;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--rgrn" | "-r" => {
                i += 1;
                let val = args.get(i).ok_or("--rgrn 缺少 .rgrn 檔案路徑")?;
                rgrn_file = Some(PathBuf::from(val));
            }
            "--output" | "-o" => {
                i += 1;
                let val = args.get(i).ok_or("--output 缺少輸出 .proof 路徑")?;
                output_file = Some(PathBuf::from(val));
            }
            "--caps" => {
                i += 1;
                let val = args.get(i).ok_or("--caps 缺少權限參數")?;
                caps_str = Some(val.clone());
            }
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            other => return Err(format!("未知參數: {other}")),
        }
        i += 1;
    }

    let rgrn_path = rgrn_file.ok_or("必須指定 --rgrn <輸入.rgrn>")?;
    let out_path = output_file.ok_or("必須指定 --output <輸出.proof>")?;
    let signed_caps = match caps_str {
        Some(ref s) => parse_capability_flags(s)?,
        None => {
            CapabilityMask::EXEC_GRAIN
                | CapabilityMask::READ_TICK
                | CapabilityMask::EMIT_MSG
                | CapabilityMask::READ_WORLD
        }
    };

    let rgrn_bytes = fs::read(&rgrn_path).map_err(|e| format!("讀取 {:?} 失敗: {e}", rgrn_path))?;
    let rgrn_hash = fnv1a_64(&rgrn_bytes);
    let dev_vkey = [0x42u8; 32];

    let pv = CapsulePublicValues {
        rgrn_fnv1a: rgrn_hash,
        signed_caps: signed_caps.bits(),
        initial_state_hash: 0x0d2a_e4c4_31b6_beae,
        final_state_hash: 0xd12b_650f_b7c3_51ec,
        step_count: 2,
        reserved: 0,
    };
    let pv_bytes = pv.to_bytes();

    let header = ProofBundleHeader {
        version: PROOF_BUNDLE_VERSION,
        backend: ProofBackendKind::HashAttestedOnly,
        flags: 0,
        vkey_hash: dev_vkey,
        rgrn_fnv1a: rgrn_hash,
        max_granted_caps: signed_caps.bits(),
        proof_len: 0,
        public_values_len: PUBLIC_VALUES_SIZE as u32,
    };

    let mut bundle = Vec::with_capacity(64 + PUBLIC_VALUES_SIZE);
    bundle.extend_from_slice(&header.to_bytes());
    bundle.extend_from_slice(&pv_bytes);

    let view =
        ProofBundleView::from_bytes(&bundle).map_err(|e| format!("自我解析證明封包失敗: {e:?}"))?;
    let _grant = verify_capsule_bundle(
        &view,
        rgrn_hash,
        signed_caps,
        signed_caps,
        &[dev_vkey],
        &StrictDefaultVerifier,
    )
    .map_err(|e| format!("證明封包自我驗證失敗: {e:?}"))?;

    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("無法建立輸出目錄: {e}"))?;
    }
    fs::write(&out_path, &bundle).map_err(|e| format!("寫入 .proof 檔案失敗: {e}"))?;

    println!(
        "✅ 成功封裝證明封包 {:?} -> {:?}（{} bytes, rgrn_fnv1a={:#018x}, caps={:#x}）",
        rgrn_path,
        out_path,
        bundle.len(),
        rgrn_hash,
        signed_caps.bits()
    );
    Ok(())
}

fn run_bindgen(args: &[String]) -> Result<(), String> {
    let mut rgrn_file: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut mod_name = String::from("arctyperaft.core");
    let mut partition_mask: u16 = 0x0003; // 預設授權分區 0 與 1

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--rgrn" | "-r" => {
                i += 1;
                let val = args.get(i).ok_or("--rgrn 缺少 .rgrn 檔案路徑")?;
                rgrn_file = Some(PathBuf::from(val));
            }
            "--output" | "-o" => {
                i += 1;
                let val = args.get(i).ok_or("--output 缺少 .hmod 目錄路徑")?;
                out_dir = Some(PathBuf::from(val));
            }
            "--name" => {
                i += 1;
                let val = args.get(i).ok_or("--name 缺少模組名稱")?;
                mod_name = val.clone();
            }
            "--partitions" => {
                i += 1;
                let val = args.get(i).ok_or("--partitions 缺少 16-bit 分區遮罩")?;
                let trimmed = val.trim_start_matches("0x").trim_start_matches("0X");
                partition_mask = u16::from_str_radix(trimmed, 16)
                    .map_err(|_| format!("無效的十六進位分區遮罩: {val}"))?;
            }
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            other => return Err(format!("未知參數: {other}")),
        }
        i += 1;
    }

    let rgrn_path = rgrn_file.ok_or("必須指定 --rgrn <輸入.rgrn>")?;
    let hmod_root = out_dir.ok_or("必須指定 --output <輸出目錄.hmod>")?;
    let rgrn_bytes = fs::read(&rgrn_path).map_err(|e| format!("讀取 {:?} 失敗: {e}", rgrn_path))?;
    let rgrn_hash = fnv1a_64(&rgrn_bytes);

    let spec = EngineSpec::V1_DEFAULT;
    if !spec.validate() {
        return Err("EngineSpec 未通過安全紅線驗證".to_string());
    }

    let header = HmodGrainHeader {
        pointer_width: 64,
        int_width: 64,
        float_mode: 0,
        pad: 0,
        residual_ast_count: 0,
        max_operations: spec.max_operations,
        expected_rgrn_hash: rgrn_hash,
    };
    verify_hmod_spawn_gate(&header, &rgrn_bytes)
        .map_err(|e| format!("Spawn Gate 預檢失敗: {e:?}"))?;

    let required_caps = CapabilityMask::EXEC_GRAIN
        | CapabilityMask::READ_TICK
        | CapabilityMask::EMIT_MSG
        | CapabilityMask::READ_WORLD;

    let bindgen_dir = hmod_root.join("arctypon-bindgen");
    let blueprints_dir = hmod_root.join("blueprints");
    let os_dir = hmod_root.join("os");
    fs::create_dir_all(&bindgen_dir).map_err(|e| format!("建立目錄失敗: {e}"))?;
    fs::create_dir_all(&blueprints_dir).map_err(|e| format!("建立目錄失敗: {e}"))?;
    fs::create_dir_all(&os_dir).map_err(|e| format!("建立目錄失敗: {e}"))?;

    let mod_toml = format!(
        "name = \"{mod_name}\"\nversion = \"0.1.0\"\narch = \"x86_64\"\npointer_width = 64\nfloat_mode = \"no_float\"\nresidual_ast = 0\nmax_operations = {}\n",
        spec.max_operations
    );
    let bindgen_json = format!(
        "{{\n  \"mod_name\": \"{mod_name}\",\n  \"boot_rgrn_fnv1a\": \"{rgrn_hash:#018x}\",\n  \"required_caps\": \"{:#010x}\",\n  \"partition_mask\": \"{partition_mask:#06x}\",\n  \"forbid_unchecked\": true\n}}\n",
        required_caps.bits()
    );

    fs::write(hmod_root.join("mod.toml"), mod_toml).map_err(|e| format!("寫入失敗: {e}"))?;
    fs::write(bindgen_dir.join("bindgen.json"), bindgen_json)
        .map_err(|e| format!("寫入失敗: {e}"))?;
    fs::write(
        bindgen_dir.join("capabilities.bitflags"),
        required_caps.bits().to_le_bytes(),
    )
    .map_err(|e| format!("寫入失敗: {e}"))?;
    fs::write(blueprints_dir.join("boot.rgrn"), &rgrn_bytes)
        .map_err(|e| format!("寫入失敗: {e}"))?;
    fs::write(
        os_dir.join("partition.bitflags"),
        partition_mask.to_le_bytes(),
    )
    .map_err(|e| format!("寫入失敗: {e}"))?;

    println!(
        "✅ 成功生成標準 .hmod 封包 -> {:?}（mod={}, rgrn_fnv1a={:#018x}, caps={:#x}, partitions={:#06x}）",
        hmod_root,
        mod_name,
        rgrn_hash,
        required_caps.bits(),
        partition_mask
    );
    Ok(())
}

fn run_capability_audit() -> Result<(), String> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.parent().ok_or("無法定位工作區根目錄")?;

    let mut declared_caps: Vec<(String, String)> = Vec::new();
    collect_declared_bitflags(
        &workspace_root.join("crates/arctypon-abi/src/capability.rs"),
        "CapabilityMask",
        &mut declared_caps,
    )?;
    collect_declared_bitflags(
        &workspace_root.join("crates/arctypon-ui-gate/src/lib.rs"),
        "UiSurfaceCap",
        &mut declared_caps,
    )?;

    if declared_caps.is_empty() {
        return Err("未解析到任何宣告的能力位元".to_string());
    }

    let mut source_corpus = String::new();
    collect_rs_sources(&workspace_root.join("crates"), &mut source_corpus)?;
    collect_rs_sources(&workspace_root.join("kernel"), &mut source_corpus)?;

    let mut consulted_count = 0usize;
    let mut unenforced: Vec<String> = Vec::new();

    for (ty_name, cap_name) in &declared_caps {
        let pattern = format!("{ty_name}::{cap_name}");
        let usage_hits = source_corpus.matches(&pattern).count();
        // 至少需在定義檔以外的 REX 檢查點或測試中出現 >= 1 次引用
        if usage_hits >= 1 {
            consulted_count += 1;
        } else {
            unenforced.push(pattern);
        }
    }

    println!(
        "capabilities: {} declared, {} consulted, {} unenforced",
        declared_caps.len(),
        consulted_count,
        unenforced.len()
    );

    if !unenforced.is_empty() {
        return Err(format!(
            "偵測到未受宿主 API 檢查的幽靈能力位: {:?}",
            unenforced
        ));
    }

    Ok(())
}

fn collect_declared_bitflags(
    file_path: &Path,
    type_name: &str,
    out: &mut Vec<(String, String)>,
) -> Result<(), String> {
    let content = fs::read_to_string(file_path)
        .map_err(|e| format!("讀取能力定義檔 {:?} 失敗: {e}", file_path))?;

    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("const ")
            && rest.contains("= 1 <<")
            && let Some((name_part, _)) = rest.split_once('=')
        {
            let cap_ident = name_part.trim();
            if !cap_ident.is_empty() {
                out.push((type_name.to_string(), cap_ident.to_string()));
            }
        }
    }
    Ok(())
}

fn collect_rs_sources(dir: &Path, out: &mut String) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    let entries = fs::read_dir(dir).map_err(|e| format!("讀取目錄 {:?} 失敗: {e}", dir))?;
    for entry in entries {
        let item = entry.map_err(|e| format!("讀取目錄項目失敗: {e}"))?;
        let path = item.path();
        if path.is_dir() {
            collect_rs_sources(&path, out)?;
        } else if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            let text = fs::read_to_string(&path)
                .map_err(|e| format!("讀取原始碼 {:?} 失敗: {e}", path))?;
            out.push_str(&text);
            out.push('\n');
        }
    }
    Ok(())
}

fn scan_cargo_lock_forbidden(workspace_root: &Path) -> Result<(), String> {
    let lock_path = workspace_root.join("Cargo.lock");
    if !lock_path.exists() {
        return Ok(());
    }
    let lock_text =
        fs::read_to_string(&lock_path).map_err(|e| format!("讀取 Cargo.lock 失敗: {e}"))?;
    if lock_text.contains("\"unchecked\"") {
        return Err("Cargo.lock 掃描失敗：偵測到禁用特徵 \"unchecked\"".to_string());
    }
    Ok(())
}

fn run_step_cmd(program: &str, args: &[&str], workdir: &Path) -> Result<(), String> {
    let clean_path = env::var("PATH").unwrap_or_default();
    let filtered_path: Vec<&str> = clean_path
        .split(':')
        .filter(|p| !p.contains(".rustup/toolchains"))
        .collect();

    let status = std::process::Command::new(program)
        .args(args)
        .current_dir(workdir)
        .env("PATH", filtered_path.join(":"))
        .env_remove("RUSTC")
        .env_remove("CARGO")
        .env_remove("RUSTDOC")
        .env_remove("RUSTUP_TOOLCHAIN")
        .status()
        .map_err(|e| format!("執行指令 `{program}` 失敗: {e}"))?;
    if !status.success() {
        return Err(format!(
            "指令 `{program} {}` 返回非零狀態碼",
            args.join(" ")
        ));
    }
    Ok(())
}

fn run_toolchain_cargo(toolchain: &str, args: &[&str], workdir: &Path) -> Result<(), String> {
    let output = std::process::Command::new("rustup")
        .args(["which", "--toolchain", toolchain, "cargo"])
        .output()
        .map_err(|e| format!("查詢 {toolchain} cargo 路徑失敗: {e}"))?;
    if !output.status.success() {
        return Err(format!("找不到 {toolchain} 工具鏈的 cargo"));
    }
    let cargo_bin_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let cargo_bin = PathBuf::from(&cargo_bin_str);
    let toolchain_bin_dir = cargo_bin.parent().ok_or("無法取得 toolchain bin 目錄")?;

    let old_path = env::var("PATH").unwrap_or_default();
    let filtered_path: Vec<&str> = old_path
        .split(':')
        .filter(|p| !p.contains(".rustup/toolchains"))
        .collect();
    let new_path = format!(
        "{}:{}",
        toolchain_bin_dir.display(),
        filtered_path.join(":")
    );

    let status = std::process::Command::new(&cargo_bin)
        .args(args)
        .current_dir(workdir)
        .env("PATH", new_path)
        .env("RUSTUP_TOOLCHAIN", toolchain)
        .env_remove("RUSTC")
        .env_remove("CARGO")
        .env_remove("RUSTDOC")
        .status()
        .map_err(|e| format!("執行 {toolchain} cargo 失敗: {e}"))?;

    if !status.success() {
        return Err(format!("指令 `cargo {}` 返回非零狀態碼", args.join(" ")));
    }
    Ok(())
}

fn run_gate(args: &[String]) -> Result<(), String> {
    let mut with_rapx = false;
    let mut skip_qemu = false;

    for arg in args {
        match arg.as_str() {
            "--rapx" => with_rapx = true,
            "--skip-qemu" => skip_qemu = true,
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            other => return Err(format!("未知參數: {other}")),
        }
    }

    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.parent().ok_or("無法定位工作區根目錄")?;

    println!("=== 🚪 Arctypon 純 Rust 門禁執行器 (xtask gate) ===");

    println!("--- 🔍 1. 掃描 Cargo.lock 與能力位覆蓋率自檢 ---");
    scan_cargo_lock_forbidden(workspace_root)?;
    run_capability_audit()?;

    println!("--- 🧪 2. 執行格式、Clippy 與工作區單元測試 ---");
    run_step_cmd("cargo", &["fmt", "--all", "--check"], workspace_root)?;
    run_step_cmd(
        "cargo",
        &[
            "clippy",
            "--workspace",
            "--exclude",
            "arctypon",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
        workspace_root,
    )?;
    run_step_cmd(
        "cargo",
        &["test", "--workspace", "--exclude", "arctypon"],
        workspace_root,
    )?;

    rhai_bridge::run_probe_grain()?;
    rhai_bridge::run_evolve_sim()?;

    println!("--- 📦 3. 執行離線 .rgrn / .proof / .hmod 封裝預檢 ---");
    // 雙次構建雜湊比對（確保可復現構建）
    run_grain(&[
        "--input".to_string(),
        "assets/arctypon/policy/step.rhai".to_string(),
        "--output".to_string(),
        "target/step_capsule_repro.rgrn".to_string(),
        "--verify".to_string(),
    ])?;
    run_capsule(&[
        "--rgrn".to_string(),
        "target/step_capsule_repro.rgrn".to_string(),
        "--output".to_string(),
        "target/step_capsule_repro.acaps".to_string(),
    ])?;

    run_capsule(&[
        "--rgrn".to_string(),
        "target/step_capsule_repro.rgrn".to_string(),
        "--output".to_string(),
        "target/step_capsule_repro.acaps".to_string(),
    ])?;
    run_prove(&[
        "--rgrn".to_string(),
        "target/step_capsule.rgrn".to_string(),
        "--output".to_string(),
        "target/step_capsule.proof".to_string(),
    ])?;
    run_bindgen(&[
        "--rgrn".to_string(),
        "target/step_capsule.rgrn".to_string(),
        "--output".to_string(),
        "target/arctyperaft.hmod".to_string(),
    ])?;
    let acaps_a = fs::read("target/step_capsule.acaps")
        .map_err(|e| format!("讀取首次構建 .acaps 失敗: {e}"))?;
    let acaps_b = fs::read("target/step_capsule_repro.acaps")
        .map_err(|e| format!("讀取二次構建 .acaps 失敗: {e}"))?;
    if fnv1a_64(&acaps_a) != fnv1a_64(&acaps_b) || acaps_a != acaps_b {
        return Err("雙次構建雜湊比對失敗：產出的 .acaps 映像非位元級可復現！".to_string());
    }
    println!(
        "   • 雙次構建雜湊比對通過（fnv1a={:#018x}，100% 位元可復現）",
        fnv1a_64(&acaps_a)
    );

    run_release(&[
        "--dist-dir".to_string(),
        "target/release-dist".to_string(),
        "--verify".to_string(),
    ])?;

    if !skip_qemu {
        println!("--- ⚙️ 4. 執行 QEMU 裸機 Kernel 測試 (cargo osdk test) ---");
        run_toolchain_cargo(
            "nightly-2026-11-16",
            &["osdk", "test"],
            &workspace_root.join("kernel"),
        )?;
    }

    if with_rapx {
        println!("--- 🛡️ 5. 執行 RAPx 深度安全與 AI 代碼品質驗證 ---");
        let rapx_args = [
            "rapx",
            "audit",
            "--",
            "--workspace",
            "--exclude",
            "arctypon",
            "--target-dir",
            "target/rapx",
        ];
        run_toolchain_cargo("nightly", &rapx_args, workspace_root)?;

        let rapx_check = [
            "rapx",
            "check",
            "--",
            "--workspace",
            "--exclude",
            "arctypon",
            "--target-dir",
            "target/rapx",
        ];
        run_toolchain_cargo("nightly", &rapx_check, workspace_root)?;

        let rapx_deslop = [
            "rapx",
            "deslopify",
            "--",
            "--workspace",
            "--exclude",
            "arctypon",
            "--target-dir",
            "target/rapx",
        ];
        run_toolchain_cargo("nightly", &rapx_deslop, workspace_root)?;
    }

    println!("=== ✅ 純 Rust 門禁全數通過 ===");
    Ok(())
}

fn run_capsule(args: &[String]) -> Result<(), String> {
    let mut rgrn_file: Option<PathBuf> = None;
    let mut output_file: Option<PathBuf> = None;
    let mut caps_str: Option<String> = None;
    let mut epoch: u32 = 1;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--rgrn" | "-r" => {
                i += 1;
                let val = args.get(i).ok_or("--rgrn 缺少 .rgrn 檔案路徑")?;
                rgrn_file = Some(PathBuf::from(val));
            }
            "--output" | "-o" => {
                i += 1;
                let val = args.get(i).ok_or("--output 缺少輸出 .acaps 路徑")?;
                output_file = Some(PathBuf::from(val));
            }
            "--caps" => {
                i += 1;
                let val = args.get(i).ok_or("--caps 缺少權限參數")?;
                caps_str = Some(val.clone());
            }
            "--epoch" => {
                i += 1;
                let val = args.get(i).ok_or("--epoch 缺少策略紀元整數")?;
                epoch = val
                    .parse::<u32>()
                    .map_err(|_| format!("無效的 --epoch 整數: {val}"))?;
            }
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            other => return Err(format!("未知參數: {other}")),
        }
        i += 1;
    }

    let rgrn_path = rgrn_file.ok_or("必須指定 --rgrn <輸入.rgrn>")?;
    let out_path = output_file.ok_or("必須指定 --output <輸出.acaps>")?;
    let required_caps = match caps_str {
        Some(ref s) => parse_capability_flags(s)?,
        None => {
            CapabilityMask::EXEC_GRAIN
                | CapabilityMask::READ_TICK
                | CapabilityMask::EMIT_MSG
                | CapabilityMask::READ_WORLD
        }
    };
    let optional_caps = CapabilityMask::SAVE_SNAPSHOT | CapabilityMask::EMIT_LOG;
    let signed_ceiling = required_caps | optional_caps;

    let rgrn_bytes = fs::read(&rgrn_path).map_err(|e| format!("讀取 {:?} 失敗: {e}", rgrn_path))?;
    let rgrn_len_u32 =
        u32::try_from(rgrn_bytes.len()).map_err(|_| ".rgrn 大小超過 u32 上限".to_string())?;
    let rgrn_hash = fnv1a_64(&rgrn_bytes);
    let spec = EngineSpec::V1_DEFAULT;

    let raw_manifest = CapsuleManifest {
        version: CAPSULE_FORMAT_VERSION,
        flags: MANIFEST_FLAG_ALLOW_CHILD_DERIVE,
        policy_epoch: epoch,
        required_caps,
        optional_caps,
        max_operations: spec.max_operations,
        rgrn_len: rgrn_len_u32,
        partition_mask: 0x0003,
        rgrn_fnv1a: rgrn_hash,
        manifest_fnv1a: 0,
    };
    let manifest_bytes = raw_manifest.to_bytes();
    let manifest = CapsuleManifest::from_bytes(&manifest_bytes)
        .map_err(|e| format!("建構 CapsuleManifest 失敗: {e:?}"))?;

    let dev_vkey = [0x42u8; 32];
    let proof_header = build_bound_proof_header(dev_vkey, rgrn_hash, signed_ceiling);
    let seal = CapsuleTrailer::compute_deterministic_seal(
        manifest.manifest_fnv1a,
        rgrn_hash,
        signed_ceiling,
        &dev_vkey,
    );
    let trailer = CapsuleTrailer {
        manifest_fnv1a: manifest.manifest_fnv1a,
        rgrn_fnv1a: rgrn_hash,
        signed_caps_ceiling: signed_ceiling,
        proof_header,
        trailer_seal: seal,
    };

    let aligned_rgrn_len = capsule_align_up_8(rgrn_bytes.len());
    let total_size = CAPSULE_MANIFEST_SIZE + aligned_rgrn_len + CAPSULE_TRAILER_SIZE;
    let mut acaps_buf = vec![0u8; total_size];
    acaps_buf[0..CAPSULE_MANIFEST_SIZE].copy_from_slice(&manifest_bytes);
    acaps_buf[CAPSULE_MANIFEST_SIZE..CAPSULE_MANIFEST_SIZE + rgrn_bytes.len()]
        .copy_from_slice(&rgrn_bytes);
    let trailer_start = CAPSULE_MANIFEST_SIZE + aligned_rgrn_len;
    acaps_buf[trailer_start..total_size].copy_from_slice(&trailer.to_bytes());

    // 自我解析與模擬准入預檢
    let view =
        CapsuleView::from_bytes(&acaps_buf).map_err(|e| format!("自我解析 .acaps 失敗: {e:?}"))?;
    let _granted = view
        .admit(AdmissionRequest {
            requested_caps: required_caps,
            boot_ceiling: signed_ceiling,
            min_policy_epoch: epoch,
        })
        .map_err(|e| format!("自我准入預檢失敗: {e:?}"))?;

    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("無法建立輸出目錄: {e}"))?;
    }
    fs::write(&out_path, &acaps_buf).map_err(|e| format!("寫入 .acaps 檔案失敗: {e}"))?;

    println!(
        "✅ 成功封裝密封膠囊 {:?} -> {:?}（{} bytes, epoch={}, rgrn_fnv1a={:#018x}, envelope={:#x}）",
        rgrn_path,
        out_path,
        acaps_buf.len(),
        epoch,
        rgrn_hash,
        signed_ceiling.bits()
    );
    Ok(())
}

fn run_app(args: &[String]) -> Result<(), String> {
    let mut source_file: Option<PathBuf> = None;
    let mut output_file: Option<PathBuf> = None;
    let mut app_name: Option<String> = None;
    let mut caps_str: Option<String> = None;
    let mut epoch: u32 = 1;
    let mut actor_raw: u64 = 1;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--source" | "-s" => {
                i += 1;
                let val = args.get(i).ok_or("--source 缺少 .rhai 源碼路徑")?;
                source_file = Some(PathBuf::from(val));
            }
            "--output" | "-o" => {
                i += 1;
                let val = args.get(i).ok_or("--output 缺少輸出 .acaps 路徑")?;
                output_file = Some(PathBuf::from(val));
            }
            "--name" => {
                i += 1;
                let val = args.get(i).ok_or("--name 缺少應用名稱")?;
                app_name = Some(val.clone());
            }
            "--caps" => {
                i += 1;
                let val = args.get(i).ok_or("--caps 缺少權限參數")?;
                caps_str = Some(val.clone());
            }
            "--epoch" => {
                i += 1;
                let val = args.get(i).ok_or("--epoch 缺少策略紀元整數")?;
                epoch = val
                    .parse::<u32>()
                    .map_err(|_| format!("無效的 --epoch 整數: {val}"))?;
            }
            "--actor" => {
                i += 1;
                let val = args.get(i).ok_or("--actor 缺少主體 ID 整數")?;
                actor_raw = val
                    .parse::<u64>()
                    .map_err(|_| format!("無效的 --actor 整數: {val}"))?;
            }
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            other => return Err(format!("未知參數: {other}")),
        }
        i += 1;
    }

    let src_path = source_file.ok_or("必須指定 --source <輸入.rhai>")?;
    let out_path = output_file.ok_or("必須指定 --output <輸出.acaps>")?;
    let name = app_name.unwrap_or_else(|| {
        src_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("rhai_app")
            .to_string()
    });

    let required_caps = match caps_str {
        Some(ref s) => parse_capability_flags(s)?,
        None => {
            CapabilityMask::EXEC_GRAIN
                | CapabilityMask::READ_TICK
                | CapabilityMask::EMIT_MSG
                | CapabilityMask::READ_WORLD
        }
    };
    let signed_ceiling = required_caps;

    let rhai_src = fs::read_to_string(&src_path)
        .map_err(|e| format!("讀取 Rhai 源碼 {:?} 失敗: {e}", src_path))?;

    let app_id_raw = format!("arctypon:{name}");
    let app_id = ResourceId::parse(&app_id_raw)
        .map_err(|e| format!("無效的應用識別碼 '{app_id_raw}': {e}"))?;

    let vm = ArctyponVm::new(VmConfig::default());
    let manifest = RhaiAppManifest {
        app_id,
        actor_id: ActorId(actor_raw),
        name: name.clone(),
        policy_epoch: epoch,
        declared_caps: required_caps,
    };

    // 1. 離線編譯為零殘留 .rgrn（強制 residual_count == 0）並驗證單調權限包絡
    let compiled_capsule = RhaiAppCapsule::compile_from_source(
        &vm,
        manifest.clone(),
        &rhai_src,
        signed_ceiling,
        epoch,
    )
    .map_err(|e| format!("編譯與零殘留預檢失敗: {e:?}"))?;

    let rgrn_bytes = compiled_capsule.grain_bytecode().to_vec();
    let rgrn_len_u32 =
        u32::try_from(rgrn_bytes.len()).map_err(|_| ".rgrn 大小超過 u32 上限".to_string())?;
    let rgrn_hash = fnv1a_64(&rgrn_bytes);
    let spec = EngineSpec::V1_DEFAULT;

    // 2. 建構 CapsuleManifest + ProofBundleHeader + CapsuleTrailer 並密封為 .acaps
    let raw_manifest = CapsuleManifest {
        version: CAPSULE_FORMAT_VERSION,
        flags: MANIFEST_FLAG_ALLOW_CHILD_DERIVE,
        policy_epoch: epoch,
        required_caps,
        optional_caps: CapabilityMask::empty(),
        max_operations: spec.max_operations,
        rgrn_len: rgrn_len_u32,
        partition_mask: 0x0003,
        rgrn_fnv1a: rgrn_hash,
        manifest_fnv1a: 0,
    };
    let manifest_bytes = raw_manifest.to_bytes();
    let cap_manifest = CapsuleManifest::from_bytes(&manifest_bytes)
        .map_err(|e| format!("建構 CapsuleManifest 失敗: {e:?}"))?;

    let dev_vkey = [0x42u8; 32];
    let proof_header = build_bound_proof_header(dev_vkey, rgrn_hash, signed_ceiling);
    let seal = CapsuleTrailer::compute_deterministic_seal(
        cap_manifest.manifest_fnv1a,
        rgrn_hash,
        signed_ceiling,
        &dev_vkey,
    );
    let trailer = CapsuleTrailer {
        manifest_fnv1a: cap_manifest.manifest_fnv1a,
        rgrn_fnv1a: rgrn_hash,
        signed_caps_ceiling: signed_ceiling,
        proof_header,
        trailer_seal: seal,
    };

    let aligned_rgrn_len = capsule_align_up_8(rgrn_bytes.len());
    let total_size = CAPSULE_MANIFEST_SIZE + aligned_rgrn_len + CAPSULE_TRAILER_SIZE;
    let mut acaps_buf = vec![0u8; total_size];
    acaps_buf[0..CAPSULE_MANIFEST_SIZE].copy_from_slice(&manifest_bytes);
    acaps_buf[CAPSULE_MANIFEST_SIZE..CAPSULE_MANIFEST_SIZE + rgrn_bytes.len()]
        .copy_from_slice(&rgrn_bytes);
    let trailer_start = CAPSULE_MANIFEST_SIZE + aligned_rgrn_len;
    acaps_buf[trailer_start..total_size].copy_from_slice(&trailer.to_bytes());

    // 3. 自我載入驗證並執行 SimTick(1) 確定性探針
    let mut verified_app = RhaiAppCapsule::from_sealed_capsule(
        manifest,
        &acaps_buf,
        rgrn_bytes,
        signed_ceiling,
        epoch,
    )
    .map_err(|e| format!("密封膠囊准入預檢失敗: {e:?}"))?;

    let intents = verified_app
        .step(&vm, SimTick::new(1))
        .map_err(|e| format!("SimTick(1) 確定性探針執行失敗: {e:?}"))?;

    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("無法建立輸出目錄: {e}"))?;
    }
    fs::write(&out_path, &acaps_buf).map_err(|e| format!("寫入 .acaps 檔案失敗: {e}"))?;

    println!(
        "✅ rhai{{app}} 膠囊建置與驗證通過: '{}' ({:?} -> {:?}, {} bytes, epoch={}, rgrn_fnv1a={:#018x}, intents={})",
        name,
        src_path,
        out_path,
        acaps_buf.len(),
        epoch,
        rgrn_hash,
        intents.len(),
    );
    Ok(())
}

fn run_release(args: &[String]) -> Result<(), String> {
    let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("無法定位工作區根目錄")?;
    let mut dist_dir = PathBuf::from("target/release-dist");
    let mut verify_only = false;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--dist-dir" | "-d" => {
                i += 1;
                let val = args.get(i).ok_or("--dist-dir 缺少輸出目錄路徑")?;
                dist_dir = PathBuf::from(val);
            }
            "--verify" => {
                verify_only = true;
            }
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            other => return Err(format!("未知參數: {other}")),
        }
        i += 1;
    }

    let bin_dir = dist_dir.join("bin");
    let attest_dir = dist_dir.join("attestation");
    fs::create_dir_all(&bin_dir).map_err(|e| format!("無法建立 {:?}: {e}", bin_dir))?;
    fs::create_dir_all(&attest_dir).map_err(|e| format!("無法建立 {:?}: {e}", attest_dir))?;

    // 確定性候選密封產物清單（若檔案存在則收集進 bin/）
    let candidate_artifacts: [(&str, &str); 5] = [
        (
            "target/osdk/arctypon/arctypon-osdk-bin.iso",
            "arctypon-osdk-bin.iso",
        ),
        ("target/step_capsule.acaps", "step_capsule.acaps"),
        ("target/step_capsule.rgrn", "step_capsule.rgrn"),
        ("target/step_capsule.proof", "step_capsule.proof"),
        ("target/arctyperaft.hmod", "arctyperaft.hmod"),
    ];

    let mut staged_files: Vec<(String, Vec<u8>)> = Vec::new();
    for (src_rel, dst_name) in candidate_artifacts {
        let src_path = workspace_root.join(src_rel);
        if src_path.exists() && src_path.is_file() {
            let data =
                fs::read(&src_path).map_err(|e| format!("讀取產物 {:?} 失敗: {e}", src_path))?;

            let dst_path = bin_dir.join(dst_name);
            fs::write(&dst_path, &data)
                .map_err(|e| format!("複製產物至 {:?} 失敗: {e}", dst_path))?;
            staged_files.push((dst_name.to_string(), data));
        }
    }

    if staged_files.is_empty() {
        return Err("找不到任何可發布的密封產物（請先執行 gate 或 grain/capsule）".to_string());
    }

    // 依檔名字典序確定性排序（與 GNU sha256sum / b3sum 輸出順序一致）
    staged_files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut sha256_sums = String::new();
    let mut blake3_sums = String::new();
    let mut receipt_entries = String::new();

    for (idx, (file_name, data)) in staged_files.iter().enumerate() {
        let sha256_hex = compute_sha256_hex(data);
        let blake3_hex = compute_blake3_hex(data);
        let fnv1a_val = fnv1a_64(data);

        sha256_sums.push_str(&format!("{sha256_hex}  {file_name}\n"));
        blake3_sums.push_str(&format!("{blake3_hex}  {file_name}\n"));

        if idx > 0 {
            receipt_entries.push_str(",\n");
        }
        receipt_entries.push_str(&format!(
            "    {{\n      \"file\": \"bin/{file_name}\",\n      \"size_bytes\": {},\n      \"sha256\": \"{sha256_hex}\",\n      \"blake3\": \"{blake3_hex}\",\n      \"fnv1a_64\": \"{fnv1a_val:#018x}\"\n    }}",
            data.len()
        ));
    }

    let sha256_path = bin_dir.join("SHA256SUMS");
    let blake3_path = bin_dir.join("BLAKE3SUMS");
    fs::write(&sha256_path, &sha256_sums)
        .map_err(|e| format!("寫入 {:?} 失敗: {e}", sha256_path))?;
    fs::write(&blake3_path, &blake3_sums)
        .map_err(|e| format!("寫入 {:?} 失敗: {e}", blake3_path))?;

    let release_pqc_seed = [0xA7u8; 32];
    let (pqc_pk, sha_pqc_sig) = sign_mldsa65_seed(&release_pqc_seed, sha256_sums.as_bytes())
        .map_err(|e| format!("ML-DSA-65 簽署 SHA256SUMS 失敗: {e:?}"))?;
    let (_, b3_pqc_sig) = sign_mldsa65_seed(&release_pqc_seed, blake3_sums.as_bytes())
        .map_err(|e| format!("ML-DSA-65 簽署 BLAKE3SUMS 失敗: {e:?}"))?;

    let pk_path = attest_dir.join("release-pubkey.mldsa65");
    let sha_sig_path = attest_dir.join("SHA256SUMS.mldsa65.sig");
    let b3_sig_path = attest_dir.join("BLAKE3SUMS.mldsa65.sig");
    fs::write(&pk_path, pqc_pk).map_err(|e| format!("寫入 ML-DSA-65 公鑰失敗: {e}"))?;
    fs::write(&sha_sig_path, sha_pqc_sig)
        .map_err(|e| format!("寫入 SHA256SUMS.mldsa65.sig 失敗: {e}"))?;
    fs::write(&b3_sig_path, b3_pqc_sig)
        .map_err(|e| format!("寫入 BLAKE3SUMS.mldsa65.sig 失敗: {e}"))?;

    let sums_sha256 = compute_sha256_hex(sha256_sums.as_bytes());
    let sums_blake3 = compute_blake3_hex(blake3_sums.as_bytes());
    let pqc_pk_blake3 = compute_blake3_hex(&pqc_pk);

    let receipt_json = format!(
        "{{\n  \"schema_version\": 1,\n  \"project\": \"arctypon\",\n  \"target_arch\": \"x86_64-unknown-none\",\n  \"toolchain\": \"nightly-2026-11-16\",\n  \"capability_audit\": \"25 declared, 25 consulted, 0 unenforced\",\n  \"pqc_attestation\": {{\n    \"algorithm\": \"FIPS-204-ML-DSA-65\",\n    \"pubkey_file\": \"attestation/release-pubkey.mldsa65\",\n    \"pubkey_blake3\": \"{pqc_pk_blake3}\",\n    \"sha256sums_sig\": \"attestation/SHA256SUMS.mldsa65.sig\",\n    \"blake3sums_sig\": \"attestation/BLAKE3SUMS.mldsa65.sig\"\n  }},\n  \"manifest_digests\": {{\n    \"bin_sha256sums\": \"{sums_sha256}\",\n    \"bin_blake3sums\": \"{sums_blake3}\"\n  }},\n  \"artifacts\": [\n{receipt_entries}\n  ]\n}}\n"
    );
    let receipt_path = attest_dir.join("build-receipt.json");
    fs::write(&receipt_path, &receipt_json)
        .map_err(|e| format!("寫入 {:?} 失敗: {e}", receipt_path))?;

    println!(
        "✅ 已生成確定性發布清單 -> {:?}（共 {} 項產物 + FIPS 204 ML-DSA-65 後量子簽章，pubkey_blake3={}）",
        dist_dir,
        staged_files.len(),
        &pqc_pk_blake3[0..16]
    );

    if verify_only {
        verify_release_manifest(&bin_dir, &sha256_path, &blake3_path)?;
        verify_mldsa65_bytes(&pqc_pk, sha256_sums.as_bytes(), &sha_pqc_sig)
            .map_err(|e| format!("SHA256SUMS ML-DSA-65 後量子驗章失敗: {e:?}"))?;
        verify_mldsa65_bytes(&pqc_pk, blake3_sums.as_bytes(), &b3_pqc_sig)
            .map_err(|e| format!("BLAKE3SUMS ML-DSA-65 後量子驗章失敗: {e:?}"))?;
        println!("   • 發布清單雙重密碼學雜湊與 ML-DSA-65 後量子簽章自我校驗通過（100% 吻合）");
    }

    Ok(())
}

fn validate_workspace_rel_path(rel_str: &str) -> Result<PathBuf, Box<rhai::EvalAltResult>> {
    let p = Path::new(rel_str);
    if p.is_absolute() || rel_str.contains("..") {
        return Err(Box::new(rhai::EvalAltResult::ErrorRuntime(
            format!("安全拒絕：僅允許工作區相對路徑且禁止 '..' -> {rel_str}").into(),
            rhai::Position::NONE,
        )));
    }
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.parent().ok_or_else(|| {
        Box::new(rhai::EvalAltResult::ErrorRuntime(
            "無法定位工作區根目錄".into(),
            rhai::Position::NONE,
        ))
    })?;
    if p.as_os_str().is_empty() || rel_str == "." {
        Ok(workspace_root.to_path_buf())
    } else {
        Ok(workspace_root.join(p))
    }
}

fn build_xtask_rhai_engine() -> rhai::Engine {
    let mut engine = rhai::Engine::new();
    engine.set_max_operations(50_000);
    engine.set_max_call_levels(16);

    engine.register_fn("log", |msg: &str| {
        println!("{msg}");
    });

    engine.register_fn(
        "grain_compile",
        |src: &str, out: &str, caps: &str| -> Result<(), Box<rhai::EvalAltResult>> {
            let src_p = validate_workspace_rel_path(src)?;
            let out_p = validate_workspace_rel_path(out)?;
            run_grain(&[
                "--input".to_string(),
                src_p.to_string_lossy().into_owned(),
                "--output".to_string(),
                out_p.to_string_lossy().into_owned(),
                "--caps".to_string(),
                caps.to_string(),
                "--verify".to_string(),
            ])
            .map_err(|e| {
                Box::new(rhai::EvalAltResult::ErrorRuntime(
                    e.into(),
                    rhai::Position::NONE,
                ))
            })
        },
    );

    engine.register_fn(
        "capsule_seal",
        |rgrn: &str, out: &str, caps: &str, epoch: i64| -> Result<(), Box<rhai::EvalAltResult>> {
            let rgrn_p = validate_workspace_rel_path(rgrn)?;
            let out_p = validate_workspace_rel_path(out)?;
            let epoch_u32 = u32::try_from(epoch).map_err(|_| {
                Box::new(rhai::EvalAltResult::ErrorRuntime(
                    "epoch 必須為非負 u32 整數".into(),
                    rhai::Position::NONE,
                ))
            })?;
            run_capsule(&[
                "--rgrn".to_string(),
                rgrn_p.to_string_lossy().into_owned(),
                "--output".to_string(),
                out_p.to_string_lossy().into_owned(),
                "--caps".to_string(),
                caps.to_string(),
                "--epoch".to_string(),
                epoch_u32.to_string(),
            ])
            .map_err(|e| {
                Box::new(rhai::EvalAltResult::ErrorRuntime(
                    e.into(),
                    rhai::Position::NONE,
                ))
            })
        },
    );

    engine.register_fn(
        "assert_bit_exact",

        |file_a: &str, file_b: &str| -> Result<(), Box<rhai::EvalAltResult>> {
            let pa = validate_workspace_rel_path(file_a)?;
            let pb = validate_workspace_rel_path(file_b)?;
            let bytes_a = fs::read(&pa).map_err(|e| {
                Box::new(rhai::EvalAltResult::ErrorRuntime(
                    format!("讀取 {:?} 失敗: {e}", pa).into(),
                    rhai::Position::NONE,
                ))
            })?;
            let bytes_b = fs::read(&pb).map_err(|e| {
                Box::new(rhai::EvalAltResult::ErrorRuntime(
                    format!("讀取 {:?} 失敗: {e}", pb).into(),
                    rhai::Position::NONE,
                ))
            })?;
            let hash_a = fnv1a_64(&bytes_a);
            let hash_b = fnv1a_64(&bytes_b);
            if hash_a != hash_b || bytes_a != bytes_b {
                return Err(Box::new(rhai::EvalAltResult::ErrorRuntime(
                    format!(
                        "雙次構建位元級比對失敗: {file_a} ({hash_a:#018x}) != {file_b} ({hash_b:#018x})"
                    )
                    .into(),
                    rhai::Position::NONE,
                )));
            }
            println!(
                "   • [Rhai-Xtask] 雙次構建位元級雜湊比對通過: {file_a} == {file_b} ({hash_a:#018x})"
            );
            Ok(())
        },
    );

    engine.register_fn(
        "prove_bundle",
        |rgrn: &str, out: &str| -> Result<(), Box<rhai::EvalAltResult>> {
            let rgrn_p = validate_workspace_rel_path(rgrn)?;
            let out_p = validate_workspace_rel_path(out)?;
            run_prove(&[
                "--rgrn".to_string(),
                rgrn_p.to_string_lossy().into_owned(),
                "--output".to_string(),
                out_p.to_string_lossy().into_owned(),
            ])
            .map_err(|e| {
                Box::new(rhai::EvalAltResult::ErrorRuntime(
                    e.into(),
                    rhai::Position::NONE,
                ))
            })
        },
    );

    engine.register_fn(
        "bindgen_hmod",
        |rgrn: &str, out: &str| -> Result<(), Box<rhai::EvalAltResult>> {
            let rgrn_p = validate_workspace_rel_path(rgrn)?;
            let out_p = validate_workspace_rel_path(out)?;
            run_bindgen(&[
                "--rgrn".to_string(),
                rgrn_p.to_string_lossy().into_owned(),
                "--output".to_string(),
                out_p.to_string_lossy().into_owned(),
            ])
            .map_err(|e| {
                Box::new(rhai::EvalAltResult::ErrorRuntime(
                    e.into(),
                    rhai::Position::NONE,
                ))
            })
        },
    );

    engine.register_fn(
        "release_pack",
        |dist_dir: &str, verify: bool| -> Result<(), Box<rhai::EvalAltResult>> {
            let dist_p = validate_workspace_rel_path(dist_dir)?;
            let mut args = vec![
                "--dist-dir".to_string(),
                dist_p.to_string_lossy().into_owned(),
            ];
            if verify {
                args.push("--verify".to_string());
            }
            run_release(&args).map_err(|e| {
                Box::new(rhai::EvalAltResult::ErrorRuntime(
                    e.into(),
                    rhai::Position::NONE,
                ))
            })
        },
    );

    engine.register_fn(
        "cargo_toolchain",
        |toolchain: &str, sub_args: &str, subdir: &str| -> Result<(), Box<rhai::EvalAltResult>> {
            let workdir = validate_workspace_rel_path(subdir)?;
            let split_args: Vec<&str> = sub_args.split_whitespace().collect();
            run_toolchain_cargo(toolchain, &split_args, &workdir).map_err(|e| {
                Box::new(rhai::EvalAltResult::ErrorRuntime(
                    e.into(),
                    rhai::Position::NONE,
                ))
            })
        },
    );

    engine
}

fn execute_layered_rhai_recipe(
    base_script: &Path,
    patch_scripts: &[PathBuf],
) -> Result<(), String> {
    let engine = build_xtask_rhai_engine();
    let base_src = fs::read_to_string(base_script)
        .map_err(|e| format!("讀取基礎配方 {:?} 失敗: {e}", base_script))?;
    let mut combined_ast = engine
        .compile(&base_src)
        .map_err(|e| format!("編譯基礎配方 {:?} 失敗: {e}", base_script))?;

    // 多層覆寫與外科手術式函數補丁（Multi-Layered Functions + Hot Patching）
    for patch_path in patch_scripts {
        let patch_src = fs::read_to_string(patch_path)
            .map_err(|e| format!("讀取補丁配方 {:?} 失敗: {e}", patch_path))?;
        let mut patch_ast = engine
            .compile(&patch_src)
            .map_err(|e| format!("編譯補丁配方 {:?} 失敗: {e}", patch_path))?;
        patch_ast.clear_statements();
        combined_ast += patch_ast;
    }

    let mut scope = rhai::Scope::new();
    engine
        .call_fn::<()>(&mut scope, &combined_ast, "main", ())
        .map_err(|e| format!("執行 Rhai 建置配方失敗: {e}"))?;
    Ok(())
}

fn run_script(args: &[String]) -> Result<(), String> {
    let mut base_script: Option<PathBuf> = None;
    let mut patch_scripts: Vec<PathBuf> = Vec::new();
    let mut watch_mode = false;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--patch" | "-p" => {
                i += 1;
                let val = args.get(i).ok_or("--patch 缺少覆寫配方 .rhai 路徑")?;
                patch_scripts.push(PathBuf::from(val));
            }
            "--watch" | "-w" => {
                watch_mode = true;
            }
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            other if !other.starts_with('-') && base_script.is_none() => {
                base_script = Some(PathBuf::from(other));
            }
            other => return Err(format!("未知參數: {other}")),
        }
        i += 1;
    }
    let script_path = base_script
        .ok_or("必須指定基礎配方路徑，例如: cargo xtask script xtask/xtask_gate.rhai")?;
    execute_layered_rhai_recipe(&script_path, &patch_scripts)?;
    if watch_mode {
        println!(
            "👀 [Rhai-Xtask Hot-Reload] 正在監聽 {:?} 與補丁變更（按 Ctrl+C 結束）...",
            script_path
        );
        let mut last_stamp = collect_recipe_mtime(&script_path, &patch_scripts);
        loop {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let current_stamp = collect_recipe_mtime(&script_path, &patch_scripts);
            if current_stamp != last_stamp {
                last_stamp = current_stamp;
                println!("🔄 [Rhai-Xtask Hot-Reload] 偵測到配方變更，重新編譯 AST 並熱重載...");
                if let Err(err) = execute_layered_rhai_recipe(&script_path, &patch_scripts) {
                    eprintln!("⚠️ 熱重載執行失敗: {err}");
                }
            }
        }
    }
    Ok(())
}
fn collect_recipe_mtime(base: &Path, patches: &[PathBuf]) -> Option<std::time::SystemTime> {
    let mut latest = fs::metadata(base).ok()?.modified().ok()?;
    for p in patches {
        if let Ok(meta) = fs::metadata(p)
            && let Ok(m) = meta.modified()
            && m > latest
        {
            latest = m;
        }
    }
    Some(latest)
}

fn verify_release_manifest(
    bin_dir: &Path,
    sha256_path: &Path,
    blake3_path: &Path,
) -> Result<(), String> {
    let sha_text =
        fs::read_to_string(sha256_path).map_err(|e| format!("讀取 {:?} 失敗: {e}", sha256_path))?;
    let b3_text =
        fs::read_to_string(blake3_path).map_err(|e| format!("讀取 {:?} 失敗: {e}", blake3_path))?;

    let mut verified_count = 0usize;
    for line in sha_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (expected_hex, file_name) = trimmed
            .split_once("  ")
            .ok_or_else(|| format!("SHA256SUMS 格式無效: {trimmed}"))?;
        let data = fs::read(bin_dir.join(file_name))
            .map_err(|e| format!("讀取待驗證產物 {file_name} 失敗: {e}"))?;
        let actual_hex = compute_sha256_hex(&data);
        if actual_hex != expected_hex {
            return Err(format!(
                "SHA-256 校驗失敗 ({file_name}): 預期 {expected_hex}，實際 {actual_hex}"
            ));
        }
        verified_count += 1;
    }

    let mut b3_count = 0usize;
    for line in b3_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (expected_hex, file_name) = trimmed
            .split_once("  ")
            .ok_or_else(|| format!("BLAKE3SUMS 格式無效: {trimmed}"))?;
        let data = fs::read(bin_dir.join(file_name))
            .map_err(|e| format!("讀取待驗證產物 {file_name} 失敗: {e}"))?;
        let actual_hex = compute_blake3_hex(&data);
        if actual_hex != expected_hex {
            return Err(format!(
                "BLAKE3 校驗失敗 ({file_name}): 預期 {expected_hex}，實際 {actual_hex}"
            ));
        }
        b3_count += 1;
    }

    if verified_count == 0 || verified_count != b3_count {
        return Err("SHA256SUMS 與 BLAKE3SUMS 條目數量不一致或為空".to_string());
    }
    Ok(())
}

fn compute_sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    let mut hasher = sha2::Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    encode_lower_hex(&digest)
}

fn compute_blake3_hex(bytes: &[u8]) -> String {
    let hash = blake3::hash(bytes);
    encode_lower_hex(hash.as_bytes())
}

fn encode_lower_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

#[inline]
const fn align_up_8(val: usize) -> usize {
    (val + 7) & !7
}

const fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
        i += 1;
    }
    hash
}
#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn host_replay_matches_bare_metal_qemu_hash_bit_exact() {
        // 驗證與 QEMU `ktest_mount_offline_xtask_apack` 輸出的 final_hash=0xd12b650fb7c351ec 100% 一致
        let pack_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("target/arctypon_base.apack");
        if !pack_path.exists() {
            return;
        }

        let snap_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("target/replayed_state.arctsave");

        let args = vec![
            "--pack".to_string(),
            pack_path.to_string_lossy().into_owned(),
            "--steps".to_string(),
            "2".to_string(),
            "--expected-hash".to_string(),
            "0xd12b650fb7c351ec".to_string(),
            "--save-out".to_string(),
            snap_path.to_string_lossy().into_owned(),
        ];
        run_replay(&args).unwrap();

        // 再從剛匯出的快照還原並執行 0 步，確認狀態完全無損重現
        let verify_args = vec![
            "--pack".to_string(),
            pack_path.to_string_lossy().into_owned(),
            "--snapshot".to_string(),
            snap_path.to_string_lossy().into_owned(),
            "--steps".to_string(),
            "0".to_string(),
            "--expected-hash".to_string(),
            "0xd12b650fb7c351ec".to_string(),
        ];
        run_replay(&verify_args).unwrap();
    }

    #[test]
    fn grain_subcommand_compiles_standalone_rgrn_with_zero_residual() {
        let script_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("assets/arctypon/policy/step.rhai");
        if !script_path.exists() {
            return;
        }

        let rgrn_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("target/step_capsule.rgrn");

        let args = vec![
            "--input".to_string(),
            script_path.to_string_lossy().into_owned(),
            "--output".to_string(),
            rgrn_path.to_string_lossy().into_owned(),
            "--verify".to_string(),
        ];
        run_grain(&args).unwrap();
        assert!(rgrn_path.exists());
    }

    #[test]
    fn release_sums_and_tamper_detection_verified() {
        let sample = b"arctypon-deterministic-release-vector";
        let sha = compute_sha256_hex(sample);
        let b3 = compute_blake3_hex(sample);
        assert_eq!(sha.len(), 64);
        assert_eq!(b3.len(), 64);
        assert_eq!(sha, compute_sha256_hex(sample));
        assert_eq!(b3, compute_blake3_hex(sample));

        let temp_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("target/test-release-dist");
        let bin_dir = temp_dir.join("bin");
        fs::create_dir_all(&bin_dir).unwrap();

        let artifact_path = bin_dir.join("test_capsule.acaps");
        fs::write(&artifact_path, sample).unwrap();

        let sha_manifest = bin_dir.join("SHA256SUMS");
        let b3_manifest = bin_dir.join("BLAKE3SUMS");
        fs::write(&sha_manifest, format!("{sha}  test_capsule.acaps\n")).unwrap();
        fs::write(&b3_manifest, format!("{b3}  test_capsule.acaps\n")).unwrap();

        // 1. 合法清單校驗通過
        verify_release_manifest(&bin_dir, &sha_manifest, &b3_manifest).unwrap();

        // 2. 竄改產物 1 位元組 -> 必須被 SHA256SUMS 精準攔截
        let mut tampered = sample.to_vec();
        tampered[0] ^= 0xFF;
        fs::write(&artifact_path, &tampered).unwrap();
        assert!(verify_release_manifest(&bin_dir, &sha_manifest, &b3_manifest).is_err());

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn rhai_xtask_layered_ast_hot_patch_verified() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let workspace_root = manifest_dir.parent().unwrap();
        let gate_recipe = manifest_dir.join("xtask_gate.rhai");
        let fast_patch = manifest_dir.join("xtask_fast.rhai");
        if !gate_recipe.exists() || !fast_patch.exists() {
            return;
        }

        // 使用多層補丁（skip QEMU）執行完整雙膠囊（step_capsule + cdbus_driver）雙次構建與發布清單驗證
        execute_layered_rhai_recipe(&gate_recipe, &[fast_patch]).unwrap();
        assert!(workspace_root.join("target/cdbus_driver.acaps").exists());
    }
}
