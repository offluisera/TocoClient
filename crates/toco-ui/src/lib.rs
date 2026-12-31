//! Native Toco Client UI system: semantic theme, `pt_br`/`en_us` localization, keyboard navigation,
//! and integrated Login, Onboarding, Home, Mods, Profiles, and Settings screens.

pub mod app;
pub mod i18n;
pub mod layout;
pub mod model;
pub mod theme;

pub use app::TocoAppState;
pub use i18n::{Locale, OFFICIAL_DISCLAIMER};
pub use layout::build_frame;
pub use model::{
    AccountUiState, AssetSyncUiState, AuthFailReason, ControlId, FrameLimitMode, ModCategory,
    ModFilter, ModItem, ModKit, ProfileItem, Screen, ServerRestriction, ServerShortcut, UiAction,
    UiSettings,
};

#[cfg(test)]
mod tests {
    use super::*;
    use toco_render::primitives::UiDrawList;

    fn sample_mods() -> Vec<ModItem> {
        vec![
            ModItem {
                id: "fps".to_string(),
                name_pt: "FPS".to_string(),
                name_en: "FPS".to_string(),
                desc_pt: "Mostra quadros por segundo".to_string(),
                desc_en: "Displays frames per second".to_string(),
                preview_sample: "240 FPS".to_string(),
                category: ModCategory::Hud,
                restriction: ServerRestriction::AlwaysAllowed,
                enabled: true,
                scale_percent: 100,
                show_background: true,
                text_shadow: true,
            },
            ModItem {
                id: "freelook".to_string(),
                name_pt: "Freelook".to_string(),
                name_en: "Freelook".to_string(),
                desc_pt: "Olhe ao redor sem girar o corpo".to_string(),
                desc_en: "Look around without rotating player".to_string(),
                preview_sample: "FREELOOK".to_string(),
                category: ModCategory::Visual,
                restriction: ServerRestriction::CheckServerRules,
                enabled: false,
                scale_percent: 100,
                show_background: true,
                text_shadow: true,
            },
        ]
    }

    #[test]
    fn play_button_blocks_unauthenticated_users_and_opens_login() {
        let mut state = TocoAppState::new(sample_mods());
        let mut draw = UiDrawList::default();
        build_frame(&mut state, 1120.0, 700.0, &mut draw);
        assert!(!draw.commands.is_empty());

        state.focused = Some(ControlId::HomePlay);
        let action = state.activate_focused();
        assert_eq!(action, UiAction::None);
        assert_eq!(state.screen, Screen::Login);
    }

    #[test]
    fn all_screens_render_without_panics_in_both_locales_and_compact_width() {
        let mut state = TocoAppState::new(sample_mods());
        let mut draw = UiDrawList::default();
        let screens = [
            Screen::Login,
            Screen::Onboarding { step: 0 },
            Screen::Onboarding { step: 1 },
            Screen::Onboarding { step: 2 },
            Screen::Home,
            Screen::Mods,
            Screen::Profiles,
            Screen::Settings,
            Screen::ChunkPreview,
            Screen::InWorld,
        ];

        for locale in [Locale::PtBr, Locale::EnUs] {
            state.locale = locale;
            for screen in screens {
                state.screen = screen;
                build_frame(&mut state, 980.0, 620.0, &mut draw);
                assert!(!draw.commands.is_empty());
                assert!(!state.hit_regions.is_empty());
            }
        }
    }

    #[test]
    fn privacy_defaults_disable_telemetry_and_hide_discord_server() {
        let settings = UiSettings::default();
        assert!(!settings.telemetry_enabled);
        assert!(!settings.discord_show_server);
        assert!(settings.discord_enabled);
    }

    #[test]
    fn asset_sync_states_render_and_trigger_download_action() {
        let mut state = TocoAppState::new(sample_mods());
        let mut draw = UiDrawList::default();
        for status in [
            AssetSyncUiState::Checking,
            AssetSyncUiState::NotDownloaded,
            AssetSyncUiState::Downloading {
                percent: 42,
                completed_files: 500,
                total_files: 1200,
            },
            AssetSyncUiState::Ready,
            AssetSyncUiState::Failed,
        ] {
            state.assets_status = status;
            build_frame(&mut state, 1120.0, 700.0, &mut draw);
            assert!(!draw.commands.is_empty());
        }

        state.assets_status = AssetSyncUiState::NotDownloaded;
        state.focused = Some(ControlId::HomeDownloadAssets);
        assert_eq!(state.activate_focused(), UiAction::DownloadGameAssets);
        assert!(matches!(
            state.assets_status,
            AssetSyncUiState::Downloading { percent: 0, .. }
        ));
    }
}
