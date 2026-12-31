//! Deterministic 20 TPS Minecraft Java 1.8.9 player movement physics and packet emission.
//!
//! Uses exact 1.8.9 precision semantics: `f64` for position/velocity/AABB collision math and
//! `f32` for `yaw`/`pitch`, input scaling, friction, and trigonometry.
//! Written clean-room from public Minecraft 1.8.9 movement physics specifications.

use serde::{Deserialize, Serialize};
use toco_protocol::{EntityActionKind, PlayServerbound};
use toco_world::{Aabb, BlockState, WorldMap};

/// Standing player eye height in blocks (1.8.9).
pub const EYE_HEIGHT_STANDING: f64 = 1.62;
/// Sneaking player eye height in blocks (1.8.9).
pub const EYE_HEIGHT_SNEAKING: f64 = 1.54;
/// Maximum automatic step-up height in blocks (1.8.9).
pub const STEP_HEIGHT: f64 = 0.6;
/// Downward gravity acceleration per tick in dry air.
pub const GRAVITY_PER_TICK: f64 = 0.08;
/// Vertical air drag multiplier per tick.
pub const VERTICAL_DRAG: f64 = 0.98;
/// Initial upward jump velocity on solid ground.
pub const JUMP_VELOCITY: f64 = 0.42;
/// Velocity component zero-clamp threshold in 1.8.9 (changed to 0.003 in 1.9).
pub const VELOCITY_EPSILON_1_8_9: f64 = 0.005;

/// Player keyboard and camera inputs sampled for a single 50 ms simulation tick.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct TickInput {
    pub forward: bool,
    pub backward: bool,
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub sneak: bool,
    pub sprint: bool,
    /// Horizontal look yaw in Minecraft degrees (`0` = +Z south, `-90` = +X east).
    pub yaw: f32,
    /// Vertical look pitch in degrees (`-90` = straight up, `+90` = straight down).
    pub pitch: f32,
}

/// Complete deterministic state of the local player simulated at 20 TPS.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerSim {
    pub entity_id: i32,
    pub tick: u64,
    pub prev_x: f64,
    pub prev_y: f64,
    pub prev_z: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub collided_horizontally: bool,
    pub collided_vertically: bool,
    pub sprinting: bool,
    pub sneaking: bool,
    pub in_water: bool,
    pub in_lava: bool,
    pub in_web: bool,
    pub on_ladder: bool,
    pub jump_ticks: u8,
    // Last values acknowledged to the server for delta packet selection
    last_sent_x: f64,
    last_sent_y: f64,
    last_sent_z: f64,
    last_sent_yaw: f32,
    last_sent_pitch: f32,
    last_sent_ground: bool,
    last_sent_sprinting: bool,
    last_sent_sneaking: bool,
    position_update_ticks: u32,
}

impl PlayerSim {
    pub fn spawn(entity_id: i32, x: f64, y: f64, z: f64, yaw: f32, pitch: f32) -> Self {
        Self {
            entity_id,
            tick: 0,
            prev_x: x,
            prev_y: y,
            prev_z: z,
            x,
            y,
            z,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            yaw,
            pitch: pitch.clamp(-90.0, 90.0),
            on_ground: false,
            collided_horizontally: false,
            collided_vertically: false,
            sprinting: false,
            sneaking: false,
            in_water: false,
            in_lava: false,
            in_web: false,
            on_ladder: false,
            jump_ticks: 0,
            last_sent_x: x,
            last_sent_y: y,
            last_sent_z: z,
            last_sent_yaw: yaw,
            last_sent_pitch: pitch,
            last_sent_ground: false,
            last_sent_sprinting: false,
            last_sent_sneaking: false,
            position_update_ticks: 0,
        }
    }

    /// Teleports the player to an authoritative server position (`0x08 PlayerPositionAndLook`).
    pub fn apply_server_teleport(&mut self, x: f64, y: f64, z: f64, yaw: f32, pitch: f32) {
        self.prev_x = x;
        self.prev_y = y;
        self.prev_z = z;
        self.x = x;
        self.y = y;
        self.z = z;
        self.vx = 0.0;
        self.vy = 0.0;
        self.vz = 0.0;
        self.yaw = yaw;
        self.pitch = pitch.clamp(-90.0, 90.0);
        self.on_ground = false;
        self.last_sent_x = x;
        self.last_sent_y = y;
        self.last_sent_z = z;
        self.last_sent_yaw = yaw;
        self.last_sent_pitch = self.pitch;
        self.position_update_ticks = 0;
    }

    /// Applies an authoritative server knockback velocity (`0x12 EntityVelocity`).
    pub fn apply_velocity(&mut self, vx: f64, vy: f64, vz: f64) {
        self.vx = vx;
        self.vy = vy;
        self.vz = vz;
    }

    /// Current player AABB (`0.6 x 1.8`).
    pub fn aabb(&self) -> Aabb {
        Aabb::player_at(self.x, self.y, self.z)
    }

    /// Eye height above feet (`1.62` standing, `1.54` sneaking).
    pub fn eye_height(&self) -> f64 {
        if self.sneaking {
            EYE_HEIGHT_SNEAKING
        } else {
            EYE_HEIGHT_STANDING
        }
    }

    /// Linearly interpolated render eye position for fractional tick `alpha in [0, 1]`.
    pub fn interpolated_eye_pos(&self, alpha: f64) -> [f64; 3] {
        let t = alpha.clamp(0.0, 1.0);
        [
            self.prev_x + (self.x - self.prev_x) * t,
            self.prev_y + (self.y - self.prev_y) * t + self.eye_height(),
            self.prev_z + (self.z - self.prev_z) * t,
        ]
    }

    /// Advances the player simulation by exactly one 1.8.9 tick (50 ms) against `world`.
    pub fn step_tick(&mut self, world: &WorldMap, input: TickInput) {
        self.prev_x = self.x;
        self.prev_y = self.y;
        self.prev_z = self.z;
        self.tick += 1;
        self.yaw = input.yaw;
        self.pitch = input.pitch.clamp(-90.0, 90.0);

        // 1. Sample movement axes (f32 precision, matching 1.8.9 MovementInputFromOptions)
        let mut forward: f32 = 0.0;
        let mut strafe: f32 = 0.0;
        if input.forward {
            forward += 1.0;
        }
        if input.backward {
            forward -= 1.0;
        }
        if input.left {
            strafe += 1.0;
        }
        if input.right {
            strafe -= 1.0;
        }

        self.sneaking = input.sneak;
        if self.sneaking {
            forward *= 0.3_f32;
            strafe *= 0.3_f32;
        }

        // Sprint rules: requires forward movement >= 0.8 and not sneaking or horizontally blocked
        if input.sprint && forward >= 0.8 && !self.sneaking && !self.collided_horizontally {
            self.sprinting = true;
        } else if !input.sprint || forward < 0.8 || self.sneaking || self.collided_horizontally {
            self.sprinting = false;
        }

        // 2. Detect medium flags (water, lava, cobweb, ladder/vine)
        let body = self.aabb();
        self.in_water =
            world.any_block_in_aabb(body.expand(-0.001, -0.401, -0.001), BlockState::is_water);
        self.in_lava = world.any_block_in_aabb(body.expand(-0.1, -0.4, -0.1), BlockState::is_lava);
        self.in_web =
            world.any_block_in_aabb(body.expand(-0.001, -0.001, -0.001), BlockState::is_cobweb);
        self.on_ladder = self.check_on_ladder(world);

        // 3. Apply 1.8.9 small-velocity zero clamp (0.005)
        if self.vx.abs() < VELOCITY_EPSILON_1_8_9 {
            self.vx = 0.0;
        }
        if self.vy.abs() < VELOCITY_EPSILON_1_8_9 {
            self.vy = 0.0;
        }
        if self.vz.abs() < VELOCITY_EPSILON_1_8_9 {
            self.vz = 0.0;
        }

        // 4. Handle jump cooldown & jump impulse
        if self.jump_ticks > 0 {
            self.jump_ticks -= 1;
        }
        if input.jump {
            if self.in_water || self.in_lava {
                self.vy += 0.04;
            } else if self.on_ground && self.jump_ticks == 0 {
                self.vy = JUMP_VELOCITY;
                if self.sprinting {
                    let yaw_rad = self.yaw * (std::f32::consts::PI / 180.0);
                    self.vx -= f64::from(yaw_rad.sin() * 0.2_f32);
                    self.vz += f64::from(yaw_rad.cos() * 0.2_f32);
                }
                self.jump_ticks = 10;
            }
        } else {
            self.jump_ticks = 0;
        }

        // 5. Apply 0.98 input scale and execute 1.8.9 moveEntityWithHeading
        let move_strafe = strafe * 0.98_f32;
        let move_forward = forward * 0.98_f32;

        if self.in_water {
            let old_y = self.y;
            self.move_flying(move_strafe, move_forward, 0.02_f32);
            self.move_entity_with_collisions(world);
            self.vx *= 0.8;
            self.vy *= 0.8;
            self.vz *= 0.8;
            self.vy -= 0.02;
            if self.collided_horizontally
                && self.is_offset_free_of_liquid_and_solids(
                    world,
                    self.vx,
                    self.vy + 0.6 - self.y + old_y,
                    self.vz,
                )
            {
                self.vy = 0.3;
            }
        } else if self.in_lava {
            let old_y = self.y;
            self.move_flying(move_strafe, move_forward, 0.02_f32);
            self.move_entity_with_collisions(world);
            self.vx *= 0.5;
            self.vy *= 0.5;
            self.vz *= 0.5;
            self.vy -= 0.02;
            if self.collided_horizontally
                && self.is_offset_free_of_liquid_and_solids(
                    world,
                    self.vx,
                    self.vy + 0.6 - self.y + old_y,
                    self.vz,
                )
            {
                self.vy = 0.3;
            }
        } else {
            let mut drag: f32 = 0.91;
            if self.on_ground {
                let under = world.get_block(
                    self.x.floor() as i32,
                    (self.y.floor() as i32) - 1,
                    self.z.floor() as i32,
                );
                drag = under.slipperiness() * 0.91_f32;
            }

            let speed_factor: f32 = 0.16277136_f32 / (drag * drag * drag);
            let land_speed: f32 = if self.sprinting { 0.13_f32 } else { 0.1_f32 };
            let accel: f32 = if self.on_ground {
                land_speed * speed_factor
            } else if self.sprinting {
                0.02_f32 + 0.02_f32 * 0.3_f32
            } else {
                0.02_f32
            };

            self.move_flying(move_strafe, move_forward, accel);

            // Recalculate drag after horizontal acceleration (same as 1.8.9)
            let mut post_drag: f32 = 0.91;
            if self.on_ground {
                let under = world.get_block(
                    self.x.floor() as i32,
                    (self.y.floor() as i32) - 1,
                    self.z.floor() as i32,
                );
                post_drag = under.slipperiness() * 0.91_f32;
            }

            if self.on_ladder {
                self.vx = self.vx.clamp(-0.15, 0.15);
                self.vz = self.vz.clamp(-0.15, 0.15);
                if self.vy < -0.15 {
                    self.vy = -0.15;
                }
                if self.sneaking && self.vy < 0.0 {
                    self.vy = 0.0;
                }
            }

            // Soul sand slows horizontal velocity by 0.4
            let feet_block = world.get_block(
                self.x.floor() as i32,
                self.y.floor() as i32,
                self.z.floor() as i32,
            );
            if feet_block.is_soul_sand() {
                self.vx *= 0.4;
                self.vz *= 0.4;
            }

            self.move_entity_with_collisions(world);

            if self.on_ladder && (self.collided_horizontally || input.jump) {
                self.vy = 0.2;
            }

            self.vy -= GRAVITY_PER_TICK;
            self.vy *= VERTICAL_DRAG;
            self.vx *= f64::from(post_drag);
            self.vz *= f64::from(post_drag);
        }
    }

    /// Generates the exact 1.8.9 serverbound packets for this tick (EntityAction + Position/Look).
    pub fn build_tick_packets(&mut self) -> Vec<PlayServerbound> {
        let mut out = Vec::with_capacity(3);

        if self.sprinting != self.last_sent_sprinting {
            out.push(PlayServerbound::EntityAction {
                entity_id: self.entity_id,
                action: if self.sprinting {
                    EntityActionKind::StartSprint
                } else {
                    EntityActionKind::StopSprint
                },
                jump_boost: 0,
            });
            self.last_sent_sprinting = self.sprinting;
        }

        if self.sneaking != self.last_sent_sneaking {
            out.push(PlayServerbound::EntityAction {
                entity_id: self.entity_id,
                action: if self.sneaking {
                    EntityActionKind::StartSneak
                } else {
                    EntityActionKind::StopSneak
                },
                jump_boost: 0,
            });
            self.last_sent_sneaking = self.sneaking;
        }

        self.position_update_ticks += 1;
        let dx = self.x - self.last_sent_x;
        let dy = self.y - self.last_sent_y;
        let dz = self.z - self.last_sent_z;
        let dyaw = self.yaw - self.last_sent_yaw;
        let dpitch = self.pitch - self.last_sent_pitch;

        let moved = (dx * dx + dy * dy + dz * dz) > 9.0e-4 || self.position_update_ticks >= 20;
        let rotated = dyaw != 0.0 || dpitch != 0.0;

        let pkt = if moved && rotated {
            PlayServerbound::PlayerPositionAndLook {
                x: self.x,
                y: self.y,
                z: self.z,
                yaw: self.yaw,
                pitch: self.pitch,
                on_ground: self.on_ground,
            }
        } else if moved {
            PlayServerbound::PlayerPosition {
                x: self.x,
                y: self.y,
                z: self.z,
                on_ground: self.on_ground,
            }
        } else if rotated {
            PlayServerbound::PlayerLook {
                yaw: self.yaw,
                pitch: self.pitch,
                on_ground: self.on_ground,
            }
        } else {
            PlayServerbound::Player {
                on_ground: self.on_ground,
            }
        };

        if moved {
            self.last_sent_x = self.x;
            self.last_sent_y = self.y;
            self.last_sent_z = self.z;
            self.position_update_ticks = 0;
        }
        if rotated {
            self.last_sent_yaw = self.yaw;
            self.last_sent_pitch = self.pitch;
        }
        self.last_sent_ground = self.on_ground;

        out.push(pkt);
        out
    }

    fn move_flying(&mut self, strafe: f32, forward: f32, accel: f32) {
        let dist_sq = strafe * strafe + forward * forward;
        if dist_sq < 1.0e-4_f32 {
            return;
        }
        let mut dist = dist_sq.sqrt();
        if dist < 1.0_f32 {
            dist = 1.0_f32;
        }
        let factor = accel / dist;
        let s = strafe * factor;
        let f = forward * factor;
        let yaw_rad = self.yaw * (std::f32::consts::PI / 180.0);
        let sin_y = yaw_rad.sin();
        let cos_y = yaw_rad.cos();
        self.vx += f64::from(s * cos_y - f * sin_y);
        self.vz += f64::from(f * cos_y + s * sin_y);
    }

    fn check_on_ladder(&self, world: &WorldMap) -> bool {
        let bx = self.x.floor() as i32;
        let by = self.y.floor() as i32;
        let bz = self.z.floor() as i32;
        world.get_block(bx, by, bz).is_climbable()
    }

    fn is_offset_free_of_liquid_and_solids(
        &self,
        world: &WorldMap,
        dx: f64,
        dy: f64,
        dz: f64,
    ) -> bool {
        let shifted = self.aabb().offset(dx, dy, dz);
        let mut boxes = Vec::new();
        world.collect_collision_boxes(shifted, &mut boxes);
        if !boxes.is_empty() {
            return false;
        }
        !world.any_block_in_aabb(shifted, |b| b.is_water() || b.is_lava())
    }

    fn move_entity_with_collisions(&mut self, world: &WorldMap) {
        let mut dx = self.vx;
        let mut dy = self.vy;
        let mut dz = self.vz;

        if self.in_web {
            dx *= 0.25;
            dy *= 0.05;
            dz *= 0.25;
            self.vx = 0.0;
            self.vy = 0.0;
            self.vz = 0.0;
        }

        let mut boxes = Vec::with_capacity(32);

        // 1.8.9 Sneak edge protection while grounded
        if self.on_ground && self.sneaking {
            const STEP: f64 = 0.05;
            while dx != 0.0 && is_unsupported(world, self.aabb().offset(dx, -1.0, 0.0), &mut boxes)
            {
                if (-STEP..STEP).contains(&dx) {
                    dx = 0.0;
                } else if dx > 0.0 {
                    dx -= STEP;
                } else {
                    dx += STEP;
                }
            }
            while dz != 0.0 && is_unsupported(world, self.aabb().offset(0.0, -1.0, dz), &mut boxes)
            {
                if (-STEP..STEP).contains(&dz) {
                    dz = 0.0;
                } else if dz > 0.0 {
                    dz -= STEP;
                } else {
                    dz += STEP;
                }
            }
            while dx != 0.0
                && dz != 0.0
                && is_unsupported(world, self.aabb().offset(dx, -1.0, dz), &mut boxes)
            {
                if (-STEP..STEP).contains(&dx) {
                    dx = 0.0;
                } else if dx > 0.0 {
                    dx -= STEP;
                } else {
                    dx += STEP;
                }
                if (-STEP..STEP).contains(&dz) {
                    dz = 0.0;
                } else if dz > 0.0 {
                    dz -= STEP;
                } else {
                    dz += STEP;
                }
            }
        }

        let orig_dx = dx;
        let orig_dy = dy;
        let orig_dz = dz;
        let start_aabb = self.aabb();

        world.collect_collision_boxes(start_aabb.add_coord(dx, dy, dz), &mut boxes);

        let mut cur = start_aabb;
        for b in &boxes {
            dy = b.calculate_y_offset(cur, dy);
        }
        cur = cur.offset(0.0, dy, 0.0);

        for b in &boxes {
            dx = b.calculate_x_offset(cur, dx);
        }
        cur = cur.offset(dx, 0.0, 0.0);

        for b in &boxes {
            dz = b.calculate_z_offset(cur, dz);
        }
        cur = cur.offset(0.0, 0.0, dz);

        let was_grounded_or_landed = self.on_ground || (orig_dy != dy && orig_dy < 0.0);

        // Automatic step-up up to STEP_HEIGHT (0.6 blocks)
        if was_grounded_or_landed && (orig_dx != dx || orig_dz != dz) {
            let saved_dx = dx;
            let saved_dy = dy;
            let saved_dz = dz;
            let saved_aabb = cur;

            let mut step_aabb = start_aabb;
            let mut step_dy = STEP_HEIGHT;
            world.collect_collision_boxes(
                start_aabb.add_coord(orig_dx, step_dy, orig_dz),
                &mut boxes,
            );

            for b in &boxes {
                step_dy = b.calculate_y_offset(step_aabb, step_dy);
            }
            step_aabb = step_aabb.offset(0.0, step_dy, 0.0);

            let mut step_dx = orig_dx;
            for b in &boxes {
                step_dx = b.calculate_x_offset(step_aabb, step_dx);
            }
            step_aabb = step_aabb.offset(step_dx, 0.0, 0.0);

            let mut step_dz = orig_dz;
            for b in &boxes {
                step_dz = b.calculate_z_offset(step_aabb, step_dz);
            }
            step_aabb = step_aabb.offset(0.0, 0.0, step_dz);

            // Drop back down onto the stepped surface
            let mut drop_dy = -step_dy;
            for b in &boxes {
                drop_dy = b.calculate_y_offset(step_aabb, drop_dy);
            }
            step_aabb = step_aabb.offset(0.0, drop_dy, 0.0);

            if step_dx * step_dx + step_dz * step_dz > saved_dx * saved_dx + saved_dz * saved_dz {
                cur = step_aabb;
                dx = step_dx;
                dy = step_dy + drop_dy;
                dz = step_dz;
            } else {
                cur = saved_aabb;
                dx = saved_dx;
                dy = saved_dy;
                dz = saved_dz;
            }
        }

        self.x = (cur.min_x + cur.max_x) * 0.5;
        self.y = cur.min_y;
        self.z = (cur.min_z + cur.max_z) * 0.5;

        self.collided_horizontally = orig_dx != dx || orig_dz != dz;
        self.collided_vertically = orig_dy != dy;
        self.on_ground = self.collided_vertically && orig_dy < 0.0;

        if orig_dx != dx {
            self.vx = 0.0;
        }
        if orig_dy != dy {
            self.vy = 0.0;
        }
        if orig_dz != dz {
            self.vz = 0.0;
        }
    }
}

fn is_unsupported(world: &WorldMap, probe: Aabb, scratch: &mut Vec<Aabb>) -> bool {
    world.collect_collision_boxes(probe, scratch);
    scratch.is_empty()
}
