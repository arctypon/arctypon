//! Tests for the SimState module.

#![allow(clippy::unwrap_used, clippy::expect_used)]
use super::*;
use arctypon_types::{ActorId, CellId, Fixed, Seed};

#[test]
fn deterministic_replay_with_actors() {
    let seed = Seed(42);
    let mut state_a = SimState::new(3, seed);
    let mut state_b = SimState::new(3, seed);

    let inputs = [
        StepInput::Spawn {
            id: ActorId(1),
            pos: CellId(0),
        },
        StepInput::Spawn {
            id: ActorId(2),
            pos: CellId(2),
        },
        StepInput::EnergyDelta {
            cell_id: CellId(0),
            delta_energy: Fixed::from_num(100),
        },
    ];

    state_a.step(&inputs);
    state_b.step(&inputs);

    assert_eq!(state_a, state_b);
    assert_eq!(state_a.actors.len(), 2);
}

#[test]
fn collision_prevents_overlap() {
    let seed = Seed(42);
    let mut state = SimState::new(3, seed);

    // 生成兩個相鄰的 Actor
    let inputs = [
        StepInput::Spawn {
            id: ActorId(1),
            pos: CellId(1),
        },
        StepInput::Spawn {
            id: ActorId(2),
            pos: CellId(2),
        },
    ];
    state.step(&inputs);

    // Actor 1 向前移動，撞向 Actor 2，應該被阻擋
    let move_input = [StepInput::Move {
        id: ActorId(1),
        dir: actor::Direction::Forward,
    }];
    state.step(&move_input);

    let actor1 = state.actors.get(&ActorId(1)).unwrap();
    assert_eq!(actor1.pos, CellId(1)); // 位置未變
}

#[test]
fn deterministic_hash_replay() {
    let seed = Seed(42);
    let mut state_a = SimState::new(3, seed);
    let mut state_b = SimState::new(3, seed);

    let inputs = [StepInput::Spawn {
        id: ActorId(99),
        pos: CellId(1),
    }];

    state_a.step(&inputs);
    state_b.step(&inputs);

    assert_eq!(state_a.state_hash(), state_b.state_hash());
}
