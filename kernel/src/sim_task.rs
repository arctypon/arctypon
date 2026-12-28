//! Integration test task for SimState + Actor Mailbox.

use alloc::vec::Vec;
use arctypon_core::Mailbox;
use arctypon_sim::{SimState, StepInput};
use arctypon_types::{ActorId, CellId, Seed};
use ostd::prelude::*; // 引入 println!

/// Run the integration test: serialize a StepInput, send it via Mailbox,
/// receive and deserialize it, and step the SimState.
pub fn run_sim_integration_test() {
    // 1. 初始化狀態機與 Mailbox
    let seed = Seed(42);
    let mut state = SimState::new(5, seed);

    // Mailbox 容量為 8，使用 Global Allocator
    let mut mailbox: Mailbox<Vec<u8>, alloc::alloc::Global> =
        Mailbox::new_in(8, alloc::alloc::Global);

    // 2. 建立訊息並序列化
    let msg = StepInput::Spawn {
        id: ActorId(100),
        pos: CellId(2),
    };

    // 使用 arctypon_core 提供的 zero-alloc 序列化
    let mut buf = [0u8; arctypon_core::MAX_PAYLOAD_SIZE];
    if let Ok(encoded) = arctypon_core::try_serialize(&msg, &mut buf) {
        // 發送至 Mailbox
        let _ = mailbox.try_send(encoded.to_vec());
    }

    // 3. 從 Mailbox 接收並反序列化 (注意：try_recv 回傳 Option)
    if let Some(received) = mailbox.try_recv()
        && let Ok(decoded_msg) = postcard::from_bytes::<StepInput>(&received)
    {
        // 4. 推進狀態機
        state.step(&[decoded_msg]);

        // 5. 驗證結果
        if let Some(actor) = state.actors.get(&ActorId(100)) {
            println!(
                "arctypon: sim_task integration success! Actor at cell {:?}",
                actor.pos
            );
        } else {
            println!("arctypon: sim_task error! Actor not found after step.");
        }
    }
}
