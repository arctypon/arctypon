// SPDX-License-Identifier: MIT OR Apache-2.0
// Ring 3 pure .rgrn driver control policy for CDBUS sans-IO controller (no_float, integer-only).

let tick = current_tick();
let slot_ready = (tick % 2) == 0;

if slot_ready {
    // Emit deterministic intent requesting mediated MMIO poll cycle
    emit_move(1, 0);
} else {
    emit_harvest();
}