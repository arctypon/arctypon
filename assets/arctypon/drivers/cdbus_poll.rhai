// SPDX-License-Identifier: MIT OR Apache-2.0
// Ring 3 pure .rgrn driver control policy for CDBUS sans-IO controller (no_float, integer-only).

let now = ctx.tick();
if (now % 2) == 0 {
    ctx.emit(10, "arctypon:driver/cdbus_tx_flush", now);
} else {
    ctx.emit(10, "arctypon:driver/cdbus_rx_poll", now);
}
