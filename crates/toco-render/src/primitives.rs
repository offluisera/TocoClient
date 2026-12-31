//! Renderer-independent 2D UI draw list primitives shared between `toco-ui` and `toco-render`.

pub use toco_assets::MascotPose;

/// RGBA color in linear-friendly `0.0..=1.0` floating-point components (stored as sRGB bytes converted cleanly).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    /// Constructs a [`Color`] from 8-bit sRGB channels and alpha.
    pub const fn from_rgba8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    /// Constructs an opaque [`Color`] from a 24-bit `0xRRGGBB` hex literal.
    pub const fn from_hex(hex: u32) -> Self {
        let r = ((hex >> 16) & 0xFF) as u8;
        let g = ((hex >> 8) & 0xFF) as u8;
        let b = (hex & 0xFF) as u8;
        Self::from_rgba8(r, g, b, 255)
    }

    /// Returns a copy of this color with a new alpha channel (`0.0..=1.0`).
    pub const fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }

    /// Converts sRGB channels to 8-bit `[r, g, b, a]` for text rasterization and GPU uniforms.
    pub fn to_rgba8(self) -> [u8; 4] {
        [
            (self.r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.b.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.a.clamp(0.0, 1.0) * 255.0).round() as u8,
        ]
    }

    /// Converts sRGB color components to linear RGB for `wgpu` sRGB framebuffers.
    pub fn to_linear_array(self) -> [f32; 4] {
        [
            srgb_to_linear(self.r),
            srgb_to_linear(self.g),
            srgb_to_linear(self.b),
            self.a.clamp(0.0, 1.0),
        ]
    }
}

fn srgb_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Axis-aligned rectangle in logical pixels (`(0, 0)` at top-left).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }

    pub const fn inset(self, amount: f32) -> Self {
        Self {
            x: self.x + amount,
            y: self.y + amount,
            w: (self.w - amount * 2.0).max(0.0),
            h: (self.h - amount * 2.0).max(0.0),
        }
    }
}

/// Font family role matching `briefing-design-toco.md` (Sora, Inter, JetBrains Mono).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontRole {
    Heading,
    Ui,
    Mono,
}

/// Font weight used for typographic hierarchy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontWeight {
    Regular,
    Medium,
    SemiBold,
}

/// Horizontal text alignment within a target rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

/// Embedded raster sprites that `toco-render` can draw in UI commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpriteId {
    BrandIcon,
    Mascot(MascotPose),
}

/// Single 2D UI draw instruction in painter's order.
#[derive(Debug, Clone, PartialEq)]
pub enum UiCommand {
    RoundedRect {
        rect: Rect,
        radius: f32,
        fill: Color,
        border_width: f32,
        border_color: Color,
    },
    Text {
        rect: Rect,
        text: String,
        size: f32,
        color: Color,
        role: FontRole,
        weight: FontWeight,
        align: TextAlign,
    },
    Sprite {
        rect: Rect,
        sprite: SpriteId,
        opacity: f32,
    },
}

/// Ordered list of 2D commands emitted by `toco-ui` each frame.
#[derive(Debug, Default, Clone)]
pub struct UiDrawList {
    pub commands: Vec<UiCommand>,
}

impl UiDrawList {
    pub fn clear(&mut self) {
        self.commands.clear();
    }

    pub fn push_rect(&mut self, rect: Rect, radius: f32, fill: Color) {
        self.commands.push(UiCommand::RoundedRect {
            rect,
            radius,
            fill,
            border_width: 0.0,
            border_color: Color::from_rgba8(0, 0, 0, 0),
        });
    }

    pub fn push_bordered_rect(
        &mut self,
        rect: Rect,
        radius: f32,
        fill: Color,
        border_width: f32,
        border_color: Color,
    ) {
        self.commands.push(UiCommand::RoundedRect {
            rect,
            radius,
            fill,
            border_width,
            border_color,
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push_text(
        &mut self,
        rect: Rect,
        text: impl Into<String>,
        size: f32,
        color: Color,
        role: FontRole,
        weight: FontWeight,
        align: TextAlign,
    ) {
        self.commands.push(UiCommand::Text {
            rect,
            text: text.into(),
            size,
            color,
            role,
            weight,
            align,
        });
    }

    pub fn push_sprite(&mut self, rect: Rect, sprite: SpriteId, opacity: f32) {
        self.commands.push(UiCommand::Sprite {
            rect,
            sprite,
            opacity,
        });
    }
}
