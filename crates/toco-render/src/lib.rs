//! Native `wgpu` rendering backend for Toco Client: 2D SDF UI, `cosmic-text` atlas, mascot sprites,
//! and 3D voxel chunk rendering with smooth AO and bleeding-free `Texture2DArray` mipmaps.

pub mod camera;
pub mod primitives;
pub mod renderer;
pub mod text_atlas;
pub mod world_pass;

pub use camera::FreeCamera;
pub use primitives::{
    Color, FontRole, FontWeight, MascotPose, Rect, SpriteId, TextAlign, UiCommand, UiDrawList,
};
pub use renderer::{RenderError, UiRenderer};

/// Re-exported world protocol version check to verify crate wiring.
pub const fn render_target_protocol() -> i32 {
    toco_world::target_protocol()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draw_list_records_commands_in_order() {
        let mut draw = UiDrawList::default();
        draw.push_rect(
            Rect::new(0.0, 0.0, 100.0, 40.0),
            6.0,
            Color::from_hex(0xFF8A1F),
        );
        draw.push_text(
            Rect::new(0.0, 0.0, 100.0, 40.0),
            "JOGAR",
            16.0,
            Color::from_hex(0x0E1116),
            FontRole::Heading,
            FontWeight::SemiBold,
            TextAlign::Center,
        );
        assert_eq!(draw.commands.len(), 2);
        assert_eq!(render_target_protocol(), 47);
    }
}
