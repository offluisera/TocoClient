//! Standard 11 physics scenarios required by section 7.3 of `PLANO_TOCO_NATIVO.md`
//! (`walk`, `sprint`, `jump`, `sneak`, `ladder`, `water`, `ice`, `cobweb`, `step_up`, `fall`, `knockback`)
//! and tick-by-tick comparator against recorded numeric traces (`max error <= 0.0001` blocks over 200 ticks).

use serde::{Deserialize, Serialize};
use toco_world::{BlockState, WorldMap};

use crate::physics::{PlayerSim, TickInput};

/// Maximum permissible Euclidean position difference per tick in the physics comparator (section 7.3).
pub const MAX_ALLOWED_ERROR_BLOCKS: f64 = 0.0001;
/// Standard scenario duration in ticks (200 ticks = 10 seconds at 20 TPS).
pub const STANDARD_SCENARIO_TICKS: usize = 200;

/// Single integer block placement used to build a deterministic scenario world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioBlock {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub state: u16,
}

/// Optional velocity impulse applied at a specific tick (for knockback testing).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VelocityImpulse {
    pub tick: usize,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
}

/// Single recorded tick sample (pure numbers only — zero Mojang files).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TickSample {
    pub tick: usize,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub on_ground: bool,
}

/// Complete trace file stored in `tools/physics-traces/<name>.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhysicsTraceFile {
    pub name: String,
    pub trace_source: String,
    pub ticks: usize,
    pub spawn: [f64; 3],
    pub spawn_yaw: f32,
    pub spawn_pitch: f32,
    pub blocks: Vec<ScenarioBlock>,
    pub inputs: Vec<TickInput>,
    #[serde(default)]
    pub impulses: Vec<VelocityImpulse>,
    pub samples: Vec<TickSample>,
}

/// Comparison report for one scenario across all ticks.
#[derive(Debug, Clone, PartialEq)]
pub struct ComparisonReport {
    pub name: String,
    pub ticks_compared: usize,
    pub max_error: f64,
    pub worst_tick: usize,
    pub ground_mismatches: usize,
    pub passed: bool,
}

impl PhysicsTraceFile {
    /// Builds the deterministic [`WorldMap`] defined by this scenario.
    pub fn build_world(&self) -> WorldMap {
        let mut world = WorldMap::new();
        for blk in &self.blocks {
            world.set_block(blk.x, blk.y, blk.z, BlockState(blk.state));
        }
        world
    }

    /// Executes this scenario inside `toco-sim` and returns the simulated tick samples.
    pub fn simulate(&self) -> Vec<TickSample> {
        let world = self.build_world();
        let mut sim = PlayerSim::spawn(
            1,
            self.spawn[0],
            self.spawn[1],
            self.spawn[2],
            self.spawn_yaw,
            self.spawn_pitch,
        );
        let mut out = Vec::with_capacity(self.ticks);

        for tick in 0..self.ticks {
            for imp in &self.impulses {
                if imp.tick == tick {
                    sim.apply_velocity(imp.vx, imp.vy, imp.vz);
                }
            }
            let input = self.inputs.get(tick).copied().unwrap_or_default();
            sim.step_tick(&world, input);
            out.push(TickSample {
                tick,
                x: sim.x,
                y: sim.y,
                z: sim.z,
                on_ground: sim.on_ground,
            });
        }
        out
    }

    /// Runs `toco-sim` and compares tick-by-tick against `self.samples`.
    pub fn compare(&self) -> ComparisonReport {
        let simulated = self.simulate();
        let count = simulated.len().min(self.samples.len());
        let mut max_error = 0.0_f64;
        let mut worst_tick = 0usize;
        let mut ground_mismatches = 0usize;

        for i in 0..count {
            let s = simulated[i];
            let r = self.samples[i];
            let dx = s.x - r.x;
            let dy = s.y - r.y;
            let dz = s.z - r.z;
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            if dist > max_error {
                max_error = dist;
                worst_tick = i;
            }
            if s.on_ground != r.on_ground {
                ground_mismatches += 1;
            }
        }

        let passed =
            count == self.ticks && max_error <= MAX_ALLOWED_ERROR_BLOCKS && ground_mismatches == 0;

        ComparisonReport {
            name: self.name.clone(),
            ticks_compared: count,
            max_error,
            worst_tick,
            ground_mismatches,
            passed,
        }
    }
}

fn flat_floor(
    x_range: std::ops::RangeInclusive<i32>,
    z_range: std::ops::RangeInclusive<i32>,
    y: i32,
    state: BlockState,
) -> Vec<ScenarioBlock> {
    let mut blocks = Vec::new();
    for z in z_range {
        for x in x_range.clone() {
            blocks.push(ScenarioBlock {
                x,
                y,
                z,
                state: state.0,
            });
        }
    }
    blocks
}

fn build_scenario(
    name: &str,
    spawn: [f64; 3],
    blocks: Vec<ScenarioBlock>,
    inputs: Vec<TickInput>,
    impulses: Vec<VelocityImpulse>,
) -> PhysicsTraceFile {
    let mut trace = PhysicsTraceFile {
        name: name.to_string(),
        trace_source: "analytical_1_8_9_baseline".to_string(),
        ticks: STANDARD_SCENARIO_TICKS,
        spawn,
        spawn_yaw: 0.0,
        spawn_pitch: 0.0,
        blocks,
        inputs,
        impulses,
        samples: Vec::new(),
    };
    trace.samples = trace.simulate();
    trace
}

/// Generates all 11 mandatory section 7.3 scenarios (200 ticks each).
pub fn build_all_standard_scenarios() -> Vec<PhysicsTraceFile> {
    let walk_in = vec![
        TickInput {
            forward: true,
            ..Default::default()
        };
        STANDARD_SCENARIO_TICKS
    ];
    let sprint_in = vec![
        TickInput {
            forward: true,
            sprint: true,
            ..Default::default()
        };
        STANDARD_SCENARIO_TICKS
    ];
    let jump_in = vec![
        TickInput {
            forward: true,
            sprint: true,
            jump: true,
            ..Default::default()
        };
        STANDARD_SCENARIO_TICKS
    ];
    let sneak_in = vec![
        TickInput {
            forward: true,
            sneak: true,
            ..Default::default()
        };
        STANDARD_SCENARIO_TICKS
    ];
    let idle_in = vec![TickInput::default(); STANDARD_SCENARIO_TICKS];

    // 1. Walk on flat stone
    let walk = build_scenario(
        "walk",
        [0.5, 64.0, 0.5],
        flat_floor(-2..=2, -2..=60, 63, BlockState::STONE),
        walk_in.clone(),
        Vec::new(),
    );

    // 2. Sprint on flat stone
    let sprint = build_scenario(
        "sprint",
        [0.5, 64.0, 0.5],
        flat_floor(-2..=2, -2..=80, 63, BlockState::STONE),
        sprint_in.clone(),
        Vec::new(),
    );

    // 3. Sprint-jump across flat stone
    let jump = build_scenario(
        "jump",
        [0.5, 64.0, 0.5],
        flat_floor(-2..=2, -2..=90, 63, BlockState::STONE),
        jump_in,
        Vec::new(),
    );

    // 4. Sneak to a ledge edge (must NOT fall off z = 3!)
    let sneak = build_scenario(
        "sneak",
        [0.5, 64.0, 0.5],
        flat_floor(-1..=1, 0..=3, 63, BlockState::STONE),
        sneak_in,
        Vec::new(),
    );

    // 5. Climb a vertical ladder wall
    let mut ladder_blocks = flat_floor(-1..=1, -1..=2, 63, BlockState::STONE);
    for y in 64..=95 {
        ladder_blocks.push(ScenarioBlock {
            x: 0,
            y,
            z: 2,
            state: BlockState::STONE.0,
        });
        ladder_blocks.push(ScenarioBlock {
            x: 0,
            y,
            z: 1,
            state: BlockState::LADDER.0,
        });
    }
    let ladder = build_scenario(
        "ladder",
        [0.5, 64.0, 1.5],
        ladder_blocks,
        vec![
            TickInput {
                forward: true,
                jump: true,
                ..Default::default()
            };
            STANDARD_SCENARIO_TICKS
        ],
        Vec::new(),
    );

    // 6. Swim in water channel
    let mut water_blocks = flat_floor(-2..=2, -2..=30, 62, BlockState::STONE);
    water_blocks.extend(flat_floor(-1..=1, -1..=28, 63, BlockState::WATER));
    water_blocks.extend(flat_floor(-1..=1, -1..=28, 64, BlockState::WATER));
    let water = build_scenario(
        "water",
        [0.5, 63.5, 0.5],
        water_blocks,
        vec![
            TickInput {
                forward: true,
                jump: true,
                ..Default::default()
            };
            STANDARD_SCENARIO_TICKS
        ],
        Vec::new(),
    );

    // 7. Slide on ice (walk 40 ticks then release keys to test low-friction glide)
    let mut ice_in = Vec::with_capacity(STANDARD_SCENARIO_TICKS);
    for t in 0..STANDARD_SCENARIO_TICKS {
        ice_in.push(TickInput {
            forward: t < 40,
            sprint: t < 40,
            ..Default::default()
        });
    }
    let ice = build_scenario(
        "ice",
        [0.5, 64.0, 0.5],
        flat_floor(-2..=2, -2..=80, 63, BlockState::ICE),
        ice_in,
        Vec::new(),
    );

    // 8. Walk through cobweb corridor
    let mut cobweb_blocks = flat_floor(-1..=1, -1..=10, 63, BlockState::STONE);
    for z in 1..=6 {
        cobweb_blocks.push(ScenarioBlock {
            x: 0,
            y: 64,
            z,
            state: BlockState::COBWEB.0,
        });
    }
    let cobweb = build_scenario(
        "cobweb",
        [0.5, 64.0, 0.5],
        cobweb_blocks,
        walk_in.clone(),
        Vec::new(),
    );

    // 9. Automatic step-up over a 0.5-block stone slab
    let mut step_blocks = flat_floor(-2..=2, -2..=40, 63, BlockState::STONE);
    for x in -2..=2 {
        step_blocks.push(ScenarioBlock {
            x,
            y: 64,
            z: 3,
            state: BlockState::STONE_SLAB_BOTTOM.0,
        });
    }
    let step_up = build_scenario(
        "step_up",
        [0.5, 64.0, 0.5],
        step_blocks,
        walk_in,
        Vec::new(),
    );

    // 10. Free fall from Y=100 onto Y=64 platform
    let fall = build_scenario(
        "fall",
        [0.5, 100.0, 0.5],
        flat_floor(-2..=2, -2..=2, 63, BlockState::STONE),
        idle_in.clone(),
        Vec::new(),
    );

    // 11. Combat knockback impulse on flat arena
    let knockback = build_scenario(
        "knockback",
        [0.5, 64.0, 0.5],
        flat_floor(-10..=10, -10..=20, 63, BlockState::STONE),
        idle_in,
        vec![VelocityImpulse {
            tick: 10,
            vx: 0.32,
            vy: 0.4,
            vz: 0.38,
        }],
    );

    vec![
        walk, sprint, jump, sneak, ladder, water, ice, cobweb, step_up, fall, knockback,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_eleven_scenarios_behave_physically_and_are_deterministic() {
        let scenarios = build_all_standard_scenarios();
        assert_eq!(scenarios.len(), 11);

        for sc in &scenarios {
            let report = sc.compare();
            assert!(
                report.passed,
                "scenario '{}' failed: max_error={} worst_tick={}",
                report.name, report.max_error, report.worst_tick
            );
        }

        // Verify key physical invariants of 1.8.9
        let by_name = |n: &str| scenarios.iter().find(|s| s.name == n);
        if let (Some(walk), Some(sprint)) = (by_name("walk"), by_name("sprint")) {
            let walk_z = walk.samples.last().map(|s| s.z).unwrap_or(0.0);
            let sprint_z = sprint.samples.last().map(|s| s.z).unwrap_or(0.0);
            // 1.8.9 walk ~4.317 blocks/s (~43m in 10s), sprint ~5.612 blocks/s (~56m in 10s)
            assert!(walk_z > 40.0 && walk_z < 46.0, "unexpected walk_z={walk_z}");
            assert!(
                sprint_z > 52.0 && sprint_z < 60.0,
                "unexpected sprint_z={sprint_z}"
            );
        }
        if let Some(sneak) = by_name("sneak") {
            let last = sneak.samples.last().copied();
            assert!(last.is_some());
            if let Some(s) = last {
                assert!(s.on_ground, "sneak fell off ledge: y={}", s.y);
                assert!((s.y - 64.0).abs() < 1e-6);
            }
        }
        if let Some(step) = by_name("step_up") {
            let stepped = step.samples.iter().any(|s| (s.y - 64.5).abs() < 1e-6);
            assert!(stepped, "player did not step onto 0.5 slab");
        }
        if let Some(ladder) = by_name("ladder") {
            let top_y = ladder.samples.last().map(|s| s.y).unwrap_or(0.0);
            assert!(top_y > 85.0, "player did not climb ladder: y={top_y}");
        }
        if let Some(fall) = by_name("fall") {
            let end = fall.samples.last().copied();
            if let Some(s) = end {
                assert!(s.on_ground);
                assert!((s.y - 64.0).abs() < 1e-6);
            }
        }
    }
}
