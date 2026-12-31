//! Fair-play HUD & client mod architecture.
//!
//! Mods receive only a read-only [`SimView`] and cannot mutate physics, aim, clicks, or packets.
//! Disabled mods are excluded from execution (zero frame cost).

use thiserror::Error;
use toco_sim::SimView;
use toco_ui::{ModCategory, ModItem, ServerRestriction};

/// Context passed when enabling or disabling a mod.
#[derive(Debug, Default)]
pub struct ModContext {
    pub active_profile: String,
}

/// Draw surface passed to HUD mods when rendering overlays.
#[derive(Debug, Default)]
pub struct HudPainter {
    pub submitted_labels: Vec<String>,
}

impl HudPainter {
    pub fn draw_badge(&mut self, label: impl Into<String>) {
        self.submitted_labels.push(label.into());
    }
}

/// Core mod contract defined in section 9.1 of `docs/PLANO_TOCO_NATIVO.md`.
pub trait ClientMod {
    fn id(&self) -> &'static str;
    fn category(&self) -> ModCategory;
    fn restriction(&self) -> ServerRestriction;
    fn on_enable(&mut self, _ctx: &mut ModContext) {}
    fn on_disable(&mut self, _ctx: &mut ModContext) {}
    fn on_tick(&mut self, _view: &SimView) {}
    fn draw_hud(&self, _view: &SimView, _hud: &mut HudPainter) {}
}

/// Errors emitted when loading or validating mod profiles.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ModError {
    /// Attempted to register a mod with an empty identifier.
    #[error("mod id cannot be empty")]
    EmptyId,
}

/// Built-in FPS HUD mod demonstrating the read-only `SimView` contract.
#[derive(Debug, Default)]
pub struct FpsMod;

impl ClientMod for FpsMod {
    fn id(&self) -> &'static str {
        "fps"
    }

    fn category(&self) -> ModCategory {
        ModCategory::Hud
    }

    fn restriction(&self) -> ServerRestriction {
        ServerRestriction::AlwaysAllowed
    }

    fn draw_hud(&self, view: &SimView, hud: &mut HudPainter) {
        hud.draw_badge(format!("{} FPS", view.fps));
    }
}

/// Returns the Phase 5 & Phase 6 catalog of fair-play mods for the native UI.
pub fn default_mod_catalog() -> Vec<ModItem> {
    vec![
        mod_entry(
            "fps",
            "FPS",
            "FPS",
            "Mostra a taxa de quadros em tempo real.",
            "Displays live frames per second.",
            "240 FPS",
            ModCategory::Hud,
            ServerRestriction::AlwaysAllowed,
            true,
        ),
        mod_entry(
            "cps",
            "CPS",
            "CPS",
            "Conta cliques por segundo esquerdo e direito.",
            "Counts left and right clicks per second.",
            "11 | 9 CPS",
            ModCategory::Combat,
            ServerRestriction::AlwaysAllowed,
            true,
        ),
        mod_entry(
            "keystrokes",
            "Teclas",
            "Keystrokes",
            "Mostra W A S D, espaço e cliques com destaque laranja.",
            "Shows W A S D, space, and clicks with orange active state.",
            "W  A  S  D",
            ModCategory::Hud,
            ServerRestriction::AlwaysAllowed,
            true,
        ),
        mod_entry(
            "ping",
            "Ping",
            "Ping",
            "Exibe a latência atual até o servidor.",
            "Shows current latency to the server.",
            "24 ms",
            ModCategory::Hud,
            ServerRestriction::AlwaysAllowed,
            true,
        ),
        mod_entry(
            "coords",
            "Coordenadas",
            "Coordinates",
            "Posição X, Y, Z e direção cardeal.",
            "X, Y, Z coordinates and cardinal direction.",
            "X: 128  Y: 64  Z: -42",
            ModCategory::Hud,
            ServerRestriction::AlwaysAllowed,
            false,
        ),
        mod_entry(
            "armor",
            "Armadura",
            "Armor Status",
            "Durabilidade da armadura equipada sem abrir o inventário.",
            "Equipped armor durability without opening inventory.",
            "98% · 94% · 100%",
            ModCategory::Combat,
            ServerRestriction::AlwaysAllowed,
            true,
        ),
        mod_entry(
            "potions",
            "Poções",
            "Potion Effects",
            "Tempo restante dos efeitos ativos em combate.",
            "Remaining duration of active potion effects.",
            "Speed II  01:24",
            ModCategory::Combat,
            ServerRestriction::AlwaysAllowed,
            true,
        ),
        mod_entry(
            "held_item",
            "Item na mão",
            "Held Item",
            "Nome, encantamentos e durabilidade do item atual.",
            "Active item name, enchantments, and durability.",
            "Iron Sword · 212",
            ModCategory::Hud,
            ServerRestriction::AlwaysAllowed,
            false,
        ),
        mod_entry(
            "toggle_sprint",
            "Toggle Sprint",
            "Toggle Sprint",
            "Mantém a corrida ligada com um toque.",
            "Keeps sprint toggled with a single key press.",
            "[Sprint: ON]",
            ModCategory::Combat,
            ServerRestriction::AlwaysAllowed,
            true,
        ),
        mod_entry(
            "crosshair",
            "Mira personalizada",
            "Custom Crosshair",
            "Ajuste forma, espessura e cor da mira central.",
            "Customize crosshair shape, thickness, and color.",
            "  +  ",
            ModCategory::Visual,
            ServerRestriction::AlwaysAllowed,
            false,
        ),
        mod_entry(
            "animations_1_7",
            "Animações 1.7",
            "1.7 Animations",
            "Estilo clássico de bloqueio, arco e dano da 1.7.",
            "Classic 1.7 block-hit, bow, and damage visuals.",
            "1.7 Visual",
            ModCategory::Visual,
            ServerRestriction::AlwaysAllowed,
            true,
        ),
        mod_entry(
            "zoom",
            "Zoom",
            "Zoom",
            "Aproxima a câmera segurando a tecla de zoom.",
            "Smooth camera zoom while holding the keybind.",
            "Zoom 4.0x",
            ModCategory::Visual,
            ServerRestriction::AlwaysAllowed,
            false,
        ),
        mod_entry(
            "chunk_cache",
            "Malha assíncrona",
            "Async Chunk Meshing",
            "Prioriza chunks próximos sem engasgar o quadro.",
            "Prioritizes nearby chunks with zero main-thread stalls.",
            "0.4 ms/frame",
            ModCategory::Performance,
            ServerRestriction::AlwaysAllowed,
            true,
        ),
        mod_entry(
            "freelook",
            "Freelook",
            "Freelook",
            "Gira a câmera livremente em terceira pessoa.",
            "Rotate camera freely in third person.",
            "Freelook",
            ModCategory::Visual,
            ServerRestriction::CheckServerRules,
            false,
        ),
        mod_entry(
            "hitbox",
            "Hitbox",
            "Hitboxes",
            "Contorno visual das caixas de colisão (F3+B).",
            "Visual outline of entity collision boxes (F3+B).",
            "Hitbox 0.6x1.8",
            ModCategory::Combat,
            ServerRestriction::CheckServerRules,
            false,
        ),
        mod_entry(
            "fullbright",
            "Brilho máximo",
            "Fullbright",
            "Ilumina cavernas escuras no lado visual.",
            "Brightens dark caves purely on the client.",
            "Gamma 100%",
            ModCategory::Visual,
            ServerRestriction::CheckServerRules,
            false,
        ),
    ]
}

#[allow(clippy::too_many_arguments)]
fn mod_entry(
    id: &str,
    name_pt: &str,
    name_en: &str,
    desc_pt: &str,
    desc_en: &str,
    preview_sample: &str,
    category: ModCategory,
    restriction: ServerRestriction,
    enabled: bool,
) -> ModItem {
    ModItem {
        id: id.to_string(),
        name_pt: name_pt.to_string(),
        name_en: name_en.to_string(),
        desc_pt: desc_pt.to_string(),
        desc_en: desc_en.to_string(),
        preview_sample: preview_sample.to_string(),
        category,
        restriction,
        enabled,
        scale_percent: 100,
        show_background: true,
        text_shadow: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fps_mod_reads_sim_view_without_mutation() {
        let fps = FpsMod;
        let view = SimView {
            fps: 240,
            ..SimView::default()
        };
        let mut painter = HudPainter::default();
        fps.draw_hud(&view, &mut painter);
        assert_eq!(painter.submitted_labels, vec!["240 FPS".to_string()]);
    }

    #[test]
    fn restricted_mods_start_disabled_and_marked() {
        let catalog = default_mod_catalog();
        assert!(catalog.len() >= 12);
        for item in catalog {
            if item.restriction == ServerRestriction::CheckServerRules {
                assert!(
                    !item.enabled,
                    "restricted mod {} must default to disabled",
                    item.id
                );
            }
        }
    }
}
