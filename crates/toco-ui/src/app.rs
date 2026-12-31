//! Interactive state machine for the native Toco Client interface.

use crate::i18n::Locale;
use crate::model::{
    AccountUiState, AssetSyncUiState, ControlId, HitRegion, ModCategory, ModFilter, ModItem,
    ModKit, ProfileItem, Screen, ServerRestriction, ServerShortcut, UiAction, UiSettings,
};

/// Root interactive state driving all native Toco screens.
#[derive(Debug, Clone)]
pub struct TocoAppState {
    pub locale: Locale,
    pub screen: Screen,
    pub account: AccountUiState,
    pub assets_status: AssetSyncUiState,
    pub settings: UiSettings,
    pub mods: Vec<ModItem>,
    pub mod_filter: ModFilter,
    pub mod_search: String,
    pub search_focused: bool,
    pub selected_mod_idx: Option<usize>,
    pub profiles: Vec<ProfileItem>,
    pub active_profile_idx: usize,
    pub pending_delete_profile: Option<usize>,
    pub recent_servers: Vec<ServerShortcut>,
    pub selected_kit: ModKit,
    pub status_banner: Option<String>,
    pub preview_stats: String,
    pub pointer_x: f32,
    pub pointer_y: f32,
    pub hovered: Option<ControlId>,
    pub focused: Option<ControlId>,
    pub hit_regions: Vec<HitRegion>,
    pub mods_scroll_y: f32,
}

impl TocoAppState {
    /// Creates the default initial UI state populated with the provided mod catalog.
    pub fn new(mods: Vec<ModItem>) -> Self {
        let pvp_ids: Vec<String> = mods
            .iter()
            .filter(|m| m.enabled)
            .map(|m| m.id.clone())
            .collect();
        let light_ids = vec![
            "fps".to_string(),
            "ping".to_string(),
            "toggle_sprint".to_string(),
        ];
        let full_ids: Vec<String> = mods
            .iter()
            .filter(|m| m.restriction == ServerRestriction::AlwaysAllowed)
            .map(|m| m.id.clone())
            .collect();

        let profiles = vec![
            ProfileItem {
                id: "pvp".to_string(),
                name: "PvP".to_string(),
                enabled_mod_ids: pvp_ids,
                last_used_pt: "Agora".to_string(),
                last_used_en: "Just now".to_string(),
            },
            ProfileItem {
                id: "light".to_string(),
                name: "Leve".to_string(),
                enabled_mod_ids: light_ids,
                last_used_pt: "Ontem".to_string(),
                last_used_en: "Yesterday".to_string(),
            },
            ProfileItem {
                id: "full".to_string(),
                name: "Completo".to_string(),
                enabled_mod_ids: full_ids,
                last_used_pt: "Há 3 dias".to_string(),
                last_used_en: "3 days ago".to_string(),
            },
        ];

        let selected_mod_idx = if mods.is_empty() { None } else { Some(0) };

        Self {
            locale: Locale::PtBr,
            screen: Screen::Home,
            account: AccountUiState::SignedOut,
            assets_status: AssetSyncUiState::Checking,
            settings: UiSettings::default(),
            mods,
            mod_filter: ModFilter::All,
            mod_search: String::new(),
            search_focused: false,
            selected_mod_idx,
            profiles,
            active_profile_idx: 0,
            pending_delete_profile: None,
            recent_servers: vec![
                ServerShortcut {
                    name: "Servidor Local (Teste)".to_string(),
                    address: "127.0.0.1:25565".to_string(),
                    ping_ms: None,
                    players: None,
                },
                ServerShortcut {
                    name: "Arena PvP 1.8.9".to_string(),
                    address: "play.example.net".to_string(),
                    ping_ms: None,
                    players: None,
                },
            ],
            selected_kit: ModKit::Pvp,
            status_banner: None,
            preview_stats: String::new(),
            pointer_x: -1.0,
            pointer_y: -1.0,
            hovered: None,
            focused: None,
            hit_regions: Vec::new(),
            mods_scroll_y: 0.0,
        }
    }

    /// Number of currently enabled mods in the active profile.
    pub fn enabled_mod_count(&self) -> usize {
        self.mods.iter().filter(|m| m.enabled).count()
    }

    /// Name of the active profile.
    pub fn active_profile_name(&self) -> &str {
        self.profiles
            .get(self.active_profile_idx)
            .map(|p| p.name.as_str())
            .unwrap_or("PvP")
    }

    /// Returns indices into `self.mods` matching the current category filter and search query.
    pub fn filtered_mod_indices(&self) -> Vec<usize> {
        let query = self.mod_search.trim().to_lowercase();
        self.mods
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                let cat_ok = match self.mod_filter {
                    ModFilter::All => true,
                    ModFilter::Category(c) => m.category == c,
                };
                if !cat_ok {
                    return false;
                }
                if query.is_empty() {
                    return true;
                }
                m.name_pt.to_lowercase().contains(&query)
                    || m.name_en.to_lowercase().contains(&query)
                    || m.desc_pt.to_lowercase().contains(&query)
                    || m.desc_en.to_lowercase().contains(&query)
                    || m.id.to_lowercase().contains(&query)
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Updates pointer coordinates and resolves the topmost hovered control.
    pub fn on_pointer_move(&mut self, x: f32, y: f32) -> bool {
        self.pointer_x = x;
        self.pointer_y = y;
        let next_hover = self
            .hit_regions
            .iter()
            .rev()
            .find(|r| r.rect.contains(x, y))
            .map(|r| r.id.clone());
        let changed = next_hover != self.hovered;
        self.hovered = next_hover;
        changed
    }

    /// Handles vertical mouse wheel scroll on scrollable screens.
    pub fn on_scroll(&mut self, delta_y: f32) -> bool {
        if self.screen == Screen::Mods {
            let next = (self.mods_scroll_y - delta_y * 36.0).clamp(0.0, 900.0);
            if (next - self.mods_scroll_y).abs() > 0.1 {
                self.mods_scroll_y = next;
                return true;
            }
        }
        false
    }

    /// Handles primary mouse button click at the current pointer position.
    pub fn on_click(&mut self) -> UiAction {
        let clicked = self
            .hit_regions
            .iter()
            .rev()
            .find(|r| r.rect.contains(self.pointer_x, self.pointer_y))
            .map(|r| r.id.clone());

        self.search_focused = matches!(clicked, Some(ControlId::ModSearchBox));
        if let Some(id) = clicked {
            self.focused = Some(id.clone());
            self.activate_control(&id)
        } else {
            self.focused = None;
            UiAction::None
        }
    }

    /// Handles keyboard Tab / Shift+Tab cycling across registered controls.
    pub fn focus_next(&mut self, backwards: bool) {
        if self.hit_regions.is_empty() {
            return;
        }
        let len = self.hit_regions.len();
        let current_idx = self
            .focused
            .as_ref()
            .and_then(|f| self.hit_regions.iter().position(|r| &r.id == f));

        let next_idx = match (current_idx, backwards) {
            (None, false) => 0,
            (None, true) => len - 1,
            (Some(i), false) => (i + 1) % len,
            (Some(i), true) => (i + len - 1) % len,
        };

        let next_id = self.hit_regions[next_idx].id.clone();
        self.search_focused = next_id == ControlId::ModSearchBox;
        self.focused = Some(next_id);
    }

    /// Activates the currently focused control (Enter / Space).
    pub fn activate_focused(&mut self) -> UiAction {
        if let Some(id) = self.focused.clone() {
            self.activate_control(&id)
        } else {
            UiAction::None
        }
    }

    /// Handles Escape key (clears search, cancels delete confirmation, or returns to Home).
    pub fn on_escape(&mut self) {
        if self.pending_delete_profile.is_some() {
            self.pending_delete_profile = None;
        } else if self.search_focused && !self.mod_search.is_empty() {
            self.mod_search.clear();
            self.mods_scroll_y = 0.0;
        } else if self.screen != Screen::Home && self.screen != Screen::Login {
            self.screen = Screen::Home;
        }
    }

    /// Appends printable text to the active Mods search field (bounded to 48 chars).
    pub fn on_text_input(&mut self, ch: char) -> bool {
        if self.screen == Screen::Mods
            && (self.search_focused || self.focused == Some(ControlId::ModSearchBox))
            && !ch.is_control()
            && self.mod_search.chars().count() < 48
        {
            self.mod_search.push(ch);
            self.mods_scroll_y = 0.0;
            return true;
        }
        false
    }

    /// Handles Backspace in the active Mods search field.
    pub fn on_backspace(&mut self) -> bool {
        if self.screen == Screen::Mods
            && (self.search_focused || self.focused == Some(ControlId::ModSearchBox))
        {
            let popped = self.mod_search.pop().is_some();
            if popped {
                self.mods_scroll_y = 0.0;
            }
            return popped;
        }
        false
    }

    /// Applies a preset mod kit during first-time setup or profile switching.
    pub fn apply_kit(&mut self, kit: ModKit) {
        self.selected_kit = kit;
        for m in &mut self.mods {
            m.enabled = match kit {
                ModKit::Light => matches!(m.id.as_str(), "fps" | "ping" | "toggle_sprint"),
                ModKit::Pvp => matches!(
                    m.id.as_str(),
                    "fps"
                        | "cps"
                        | "keystrokes"
                        | "ping"
                        | "armor"
                        | "potions"
                        | "toggle_sprint"
                        | "animations_1_7"
                ),
                ModKit::Full => m.restriction == ServerRestriction::AlwaysAllowed,
            };
        }
        self.sync_active_profile_mods();
    }

    fn sync_active_profile_mods(&mut self) {
        let enabled: Vec<String> = self
            .mods
            .iter()
            .filter(|m| m.enabled)
            .map(|m| m.id.clone())
            .collect();
        if let Some(profile) = self.profiles.get_mut(self.active_profile_idx) {
            profile.enabled_mod_ids = enabled;
        }
    }

    fn load_profile(&mut self, index: usize) {
        if let Some(profile) = self.profiles.get(index) {
            let ids = profile.enabled_mod_ids.clone();
            for m in &mut self.mods {
                m.enabled = ids.iter().any(|id| id == &m.id);
            }
            self.active_profile_idx = index;
            self.pending_delete_profile = None;
        }
    }

    fn activate_control(&mut self, id: &ControlId) -> UiAction {
        match id {
            ControlId::Nav(target) => {
                self.screen = *target;
                self.pending_delete_profile = None;
                self.status_banner = None;
                UiAction::None
            }
            ControlId::AccountBadge | ControlId::SettingGoLogin => {
                self.screen = Screen::Login;
                UiAction::None
            }
            ControlId::LoginMicrosoft => {
                self.account = AccountUiState::WaitingBrowser;
                UiAction::BeginMicrosoftLogin
            }
            ControlId::LoginExplore => {
                self.screen = Screen::Home;
                UiAction::None
            }
            ControlId::LoginOpenOnboarding => {
                self.screen = Screen::Onboarding { step: 0 };
                UiAction::None
            }
            ControlId::OnboardingKit(kit) => {
                self.apply_kit(*kit);
                UiAction::None
            }
            ControlId::OnboardingNext => {
                if let Screen::Onboarding { step } = self.screen {
                    if step < 2 {
                        self.screen = Screen::Onboarding { step: step + 1 };
                    } else {
                        self.screen = Screen::Home;
                    }
                }
                UiAction::None
            }
            ControlId::OnboardingSkip => {
                self.screen = Screen::Home;
                UiAction::None
            }
            ControlId::HomePlay => {
                if self.account.can_play() {
                    UiAction::RequestPlay
                } else {
                    self.screen = Screen::Login;
                    self.status_banner = None;
                    UiAction::None
                }
            }
            ControlId::HomeDownloadAssets => {
                if !matches!(self.assets_status, AssetSyncUiState::Downloading { .. }) {
                    self.assets_status = AssetSyncUiState::Downloading {
                        percent: 0,
                        completed_files: 0,
                        total_files: 0,
                    };
                    UiAction::DownloadGameAssets
                } else {
                    UiAction::None
                }
            }
            ControlId::HomeOpenChunkPreview => {
                self.screen = Screen::ChunkPreview;
                UiAction::None
            }
            ControlId::ChunkPreviewBack => {
                let was_in_world = self.screen == Screen::InWorld;
                self.screen = Screen::Home;
                if was_in_world {
                    UiAction::DisconnectServer
                } else {
                    UiAction::None
                }
            }
            ControlId::HomeJoinServer(idx) => {
                if !self.account.can_play() {
                    self.screen = Screen::Login;
                    return UiAction::None;
                }
                if let Some(srv) = self.recent_servers.get(*idx) {
                    UiAction::RequestJoinServer(srv.address.clone())
                } else {
                    UiAction::None
                }
            }
            ControlId::ModSearchBox => {
                self.search_focused = true;
                UiAction::None
            }
            ControlId::ModFilter(idx) => {
                self.mod_filter = match *idx {
                    0 => ModFilter::All,
                    1 => ModFilter::Category(ModCategory::Hud),
                    2 => ModFilter::Category(ModCategory::Combat),
                    3 => ModFilter::Category(ModCategory::Visual),
                    _ => ModFilter::Category(ModCategory::Performance),
                };
                self.mods_scroll_y = 0.0;
                UiAction::None
            }
            ControlId::ModCard(mod_idx) => {
                if *mod_idx < self.mods.len() {
                    self.selected_mod_idx = Some(*mod_idx);
                }
                UiAction::None
            }
            ControlId::ModToggle(mod_idx) => {
                if let Some(item) = self.mods.get_mut(*mod_idx) {
                    item.enabled = !item.enabled;
                    self.selected_mod_idx = Some(*mod_idx);
                    self.sync_active_profile_mods();
                }
                UiAction::None
            }
            ControlId::ModScaleDown => {
                if let Some(idx) = self.selected_mod_idx
                    && let Some(item) = self.mods.get_mut(idx)
                {
                    item.scale_percent = item.scale_percent.saturating_sub(10).max(50);
                }
                UiAction::None
            }
            ControlId::ModScaleUp => {
                if let Some(idx) = self.selected_mod_idx
                    && let Some(item) = self.mods.get_mut(idx)
                {
                    item.scale_percent = (item.scale_percent + 10).min(200);
                }
                UiAction::None
            }
            ControlId::ModToggleBg => {
                if let Some(idx) = self.selected_mod_idx
                    && let Some(item) = self.mods.get_mut(idx)
                {
                    item.show_background = !item.show_background;
                }
                UiAction::None
            }
            ControlId::ModToggleShadow => {
                if let Some(idx) = self.selected_mod_idx
                    && let Some(item) = self.mods.get_mut(idx)
                {
                    item.text_shadow = !item.text_shadow;
                }
                UiAction::None
            }
            ControlId::ModResetDefault => {
                if let Some(idx) = self.selected_mod_idx
                    && let Some(item) = self.mods.get_mut(idx)
                {
                    item.reset_defaults();
                }
                UiAction::None
            }
            ControlId::ProfileSelect(idx) => {
                self.load_profile(*idx);
                UiAction::None
            }
            ControlId::ProfileDuplicate(idx) => {
                if let Some(src) = self.profiles.get(*idx).cloned() {
                    let count = self.profiles.len() + 1;
                    self.profiles.push(ProfileItem {
                        id: format!("{}-copy-{count}", src.id),
                        name: format!("{} ({count})", src.name),
                        enabled_mod_ids: src.enabled_mod_ids,
                        last_used_pt: "Novo".to_string(),
                        last_used_en: "New".to_string(),
                    });
                }
                UiAction::None
            }
            ControlId::ProfileDelete(idx) => {
                if self.profiles.len() > 1 && *idx < self.profiles.len() {
                    self.pending_delete_profile = Some(*idx);
                }
                UiAction::None
            }
            ControlId::ProfileConfirmDelete(idx) => {
                if self.profiles.len() > 1 && *idx < self.profiles.len() {
                    self.profiles.remove(*idx);
                    if self.active_profile_idx >= self.profiles.len() {
                        self.active_profile_idx = self.profiles.len() - 1;
                    }
                    self.load_profile(self.active_profile_idx);
                }
                self.pending_delete_profile = None;
                UiAction::None
            }
            ControlId::ProfileCancelDelete => {
                self.pending_delete_profile = None;
                UiAction::None
            }
            ControlId::SettingFrameLimit => {
                self.settings.frame_limit = self.settings.frame_limit.next();
                UiAction::None
            }
            ControlId::SettingLanguage => {
                self.locale = self.locale.toggle();
                UiAction::None
            }
            ControlId::SettingReduceMotion => {
                self.settings.reduce_motion = !self.settings.reduce_motion;
                UiAction::None
            }
            ControlId::SettingDiscordActivity => {
                self.settings.discord_enabled = !self.settings.discord_enabled;
                UiAction::None
            }
            ControlId::SettingDiscordMusic => {
                self.settings.discord_show_music = !self.settings.discord_show_music;
                UiAction::None
            }
            ControlId::SettingDiscordServer => {
                self.settings.discord_show_server = !self.settings.discord_show_server;
                UiAction::None
            }
            ControlId::SettingTelemetry => {
                self.settings.telemetry_enabled = !self.settings.telemetry_enabled;
                UiAction::None
            }
        }
    }
}
