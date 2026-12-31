//! Free-fly 3D perspective camera for the Phase 1 chunk viewer and future world rendering.

use glam::{Mat4, Vec3};

/// Free-flying perspective camera using right-handed Y-up coordinates matching Minecraft.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FreeCamera {
    pub position: Vec3,
    /// Yaw angle in radians (`0` looks along `-Z`, positive rotates right).
    pub yaw: f32,
    /// Pitch angle in radians (clamped to `±89°`).
    pub pitch: f32,
    /// Vertical field of view in radians.
    pub fov_y_rad: f32,
}

impl Default for FreeCamera {
    fn default() -> Self {
        Self::looking_at(Vec3::new(20.5, 13.0, 21.5), Vec3::new(7.5, 6.0, 7.5))
    }
}

impl FreeCamera {
    /// Constructs a camera at `eye` aimed at `target`.
    pub fn looking_at(eye: Vec3, target: Vec3) -> Self {
        let dir = (target - eye).normalize_or_zero();
        let pitch = dir.y.clamp(-0.999, 0.999).asin();
        let yaw = dir.x.atan2(-dir.z);
        Self {
            position: eye,
            yaw,
            pitch,
            fov_y_rad: 70.0_f32.to_radians(),
        }
    }

    /// Unit forward look direction vector.
    pub fn forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(sy * cp, sp, -cy * cp).normalize_or_zero()
    }

    /// Horizontal forward vector on the XZ plane for smooth WASD flight.
    pub fn forward_xz(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        Vec3::new(sy, 0.0, -cy).normalize_or_zero()
    }

    /// Horizontal right vector perpendicular to [`Self::forward_xz`].
    pub fn right_xz(&self) -> Vec3 {
        self.forward_xz().cross(Vec3::Y).normalize_or_zero()
    }

    /// Translates the camera relative to its facing direction.
    pub fn move_local(&mut self, forward: f32, right: f32, up: f32, speed_dt: f32) {
        let mut delta = self.forward_xz() * forward + self.right_xz() * right + Vec3::Y * up;
        if delta.length_squared() > 1.0 {
            delta = delta.normalize();
        }
        self.position += delta * speed_dt;
    }

    /// Rotates camera yaw and pitch (clamping pitch safely away from the poles).
    pub fn rotate(&mut self, delta_yaw: f32, delta_pitch: f32) {
        const MAX_PITCH: f32 = 1.55; // ~88.8 degrees
        self.yaw = (self.yaw + delta_yaw).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch + delta_pitch).clamp(-MAX_PITCH, MAX_PITCH);
    }

    /// Synchronizes camera position and orientation from Minecraft 1.8.9 eye coordinates & degrees.
    /// (`mc_yaw = 0` faces `+Z` south; `mc_yaw = 90` faces `-X` west; positive `mc_pitch` looks down.)
    pub fn set_from_minecraft_pose(
        &mut self,
        eye_x: f64,
        eye_y: f64,
        eye_z: f64,
        mc_yaw_deg: f32,
        mc_pitch_deg: f32,
    ) {
        self.position = Vec3::new(eye_x as f32, eye_y as f32, eye_z as f32);
        self.yaw = (mc_yaw_deg + 180.0)
            .to_radians()
            .rem_euclid(std::f32::consts::TAU);
        self.pitch = (-mc_pitch_deg).clamp(-88.8, 88.8).to_radians();
    }

    /// Computes combined `Projection * View` matrix for `wgpu` (`0..1` NDC depth, Y-up).
    pub fn view_projection(&self, aspect: f32) -> Mat4 {
        let view = glam::camera::rh::view::look_to_mat4(self.position, self.forward(), Vec3::Y);
        let proj = glam::camera::rh::proj::directx::perspective(
            self.fov_y_rad,
            aspect.max(0.1),
            0.1,
            256.0,
        );
        proj * view
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_clamps_pitch_and_produces_finite_projection() {
        let mut cam = FreeCamera::default();
        cam.rotate(0.5, 10.0);
        assert!(cam.pitch <= 1.55 + 1e-5);
        cam.rotate(-0.5, -20.0);
        assert!(cam.pitch >= -1.55 - 1e-5);
        let vp = cam.view_projection(16.0 / 9.0);
        assert!(vp.is_finite());
    }
}
