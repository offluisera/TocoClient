//! Deterministic 20 TPS Minecraft 1.8.9 client simulation: player physics, collisions,
//! scenario comparator, and packet emission.
//!
//! Strictly headless: never depends on GPU, windowing, or networking.
//! Mods receive only a read-only [`SimView`] and can never mutate physics, aim, clicks, or packets.

pub mod physics;
pub mod scenarios;

use thiserror::Error;
use toco_world::target_protocol;

pub use physics::{
    EYE_HEIGHT_SNEAKING, EYE_HEIGHT_STANDING, GRAVITY_PER_TICK, JUMP_VELOCITY, PlayerSim,
    STEP_HEIGHT, TickInput, VELOCITY_EPSILON_1_8_9, VERTICAL_DRAG,
};
pub use scenarios::{
    ComparisonReport, MAX_ALLOWED_ERROR_BLOCKS, PhysicsTraceFile, STANDARD_SCENARIO_TICKS,
    ScenarioBlock, TickSample, VelocityImpulse, build_all_standard_scenarios,
};

/// Fixed simulation tick rate (20 ticks per second).
pub const TICKS_PER_SECOND: u32 = 20;

/// Duration of one simulation tick in milliseconds.
pub const TICK_DURATION_MS: u64 = 50;

/// Errors raised by simulation validation.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum SimError {
    /// A coordinate contained NaN or infinity.
    #[error("non-finite player position")]
    NonFinitePosition,
}

/// Read-only snapshot of simulation state exposed to HUD mods.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SimView {
    pub tick: u64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub fps: u32,
    pub ping_ms: u32,
    pub protocol_version: i32,
}

impl Default for SimView {
    fn default() -> Self {
        Self {
            tick: 0,
            x: 0.0,
            y: 64.0,
            z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            fps: 0,
            ping_ms: 0,
            protocol_version: target_protocol(),
        }
    }
}

impl SimView {
    pub fn from_player(sim: &PlayerSim, fps: u32, ping_ms: u32) -> Self {
        Self {
            tick: sim.tick,
            x: sim.x,
            y: sim.y,
            z: sim.z,
            yaw: sim.yaw,
            pitch: sim.pitch,
            fps,
            ping_ms,
            protocol_version: target_protocol(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_sim_view_targets_1_8_9() {
        let view = SimView::default();
        assert_eq!(view.protocol_version, 47);
        assert_eq!(TICKS_PER_SECOND, 20);
    }
}
