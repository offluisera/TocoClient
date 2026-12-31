//! Presentation models and interactive element identifiers for `toco-ui`.

use serde::{Deserialize, Serialize};
use toco_render::primitives::Rect;

/// Active top-level screen inside the single native Toco window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Screen {
    Login,
    Onboarding { step: u8 },
    Home,
    Mods,
    Profiles,
    Settings,
    ChunkPreview,
    InWorld,
}

/// Login banner status mapped from `toco-account`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountUiState {
    SignedOut,
    WaitingBrowser,
    SignedIn {
        username: String,
        owns_minecraft_java: bool,
    },
    Error(AuthFailReason),
}

impl AccountUiState {
    /// Play is strictly gated on verified Minecraft Java ownership.
    pub fn can_play(&self) -> bool {
        matches!(
            self,
            Self::SignedIn {
                owns_minecraft_java: true,
                ..
            }
        )
    }

    pub fn display_name(&self) -> Option<&str> {
        match self {
            Self::SignedIn { username, .. } => Some(username.as_str()),
            _ => None,
        }
    }
}

/// Localized login failure reasons matching section 10.1 of the specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthFailReason {
    MissingEntitlement,
    MissingXboxProfile,
    ChildAccountNoFamily,
    Offline,
    AppApprovalPending,
    ClientIdNotConfigured,
    Cancelled,
    TimedOut,
    ServiceError,
}

/// Mod categories displayed in the filter strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModCategory {
    Hud,
    Combat,
    Visual,
    Performance,
}

/// Category filter option on the Mods screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModFilter {
    All,
    Category(ModCategory),
}

/// Server policy advisory displayed with icon + text (never color alone).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServerRestriction {
    AlwaysAllowed,
    CheckServerRules,
}

/// Editable display model for a single client mod card and its inspector drawer.
#[derive(Debug, Clone, PartialEq)]
pub struct ModItem {
    pub id: String,
    pub name_pt: String,
    pub name_en: String,
    pub desc_pt: String,
    pub desc_en: String,
    pub preview_sample: String,
    pub category: ModCategory,
    pub restriction: ServerRestriction,
    pub enabled: bool,
    pub scale_percent: u16,
    pub show_background: bool,
    pub text_shadow: bool,
}

impl ModItem {
    pub fn reset_defaults(&mut self) {
        self.scale_percent = 100;
        self.show_background = true;
        self.text_shadow = true;
    }
}

/// Named profile storing a snapshot of enabled mod IDs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileItem {
    pub id: String,
    pub name: String,
    pub enabled_mod_ids: Vec<String>,
    pub last_used_pt: String,
    pub last_used_en: String,
}

/// Frame pacing strategy for the native `wgpu` renderer (no Java RAM setting).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameLimitMode {
    Unlimited,
    Capped240,
    Vsync,
}

impl FrameLimitMode {
    pub const fn next(self) -> Self {
        match self {
            Self::Unlimited => Self::Capped240,
            Self::Capped240 => Self::Vsync,
            Self::Vsync => Self::Unlimited,
        }
    }
}

/// User-facing settings state (all privacy-sensitive options default to off).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiSettings {
    pub frame_limit: FrameLimitMode,
    pub reduce_motion: bool,
    pub discord_enabled: bool,
    pub discord_show_music: bool,
    pub discord_show_server: bool,
    pub telemetry_enabled: bool,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            frame_limit: FrameLimitMode::Unlimited,
            reduce_motion: false,
            discord_enabled: true,
            discord_show_music: true,
            discord_show_server: false,
            telemetry_enabled: false,
        }
    }
}

/// Recent 1.8.9 server shortcut shown on Home (at most 3 items).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerShortcut {
    pub name: String,
    pub address: String,
    pub ping_ms: Option<u32>,
    pub players: Option<(i32, i32)>,
}

/// Preset kits offered during first-time onboarding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModKit {
    Light,
    Pvp,
    Full,
}

/// Live state of the local Minecraft 1.8.9 Mojang asset cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AssetSyncUiState {
    #[default]
    Checking,
    NotDownloaded,
    Downloading {
        percent: u8,
        completed_files: u64,
        total_files: u64,
    },
    Ready,
    Failed,
}

/// Stable identifier for interactive controls (mouse hit-testing & keyboard focus).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ControlId {
    Nav(Screen),
    AccountBadge,
    LoginMicrosoft,
    LoginExplore,
    LoginOpenOnboarding,
    OnboardingNext,
    OnboardingSkip,
    OnboardingKit(ModKit),
    HomePlay,
    HomeDownloadAssets,
    HomeOpenChunkPreview,
    ChunkPreviewBack,
    HomeJoinServer(usize),
    ModSearchBox,
    ModFilter(usize),
    ModCard(usize),
    ModToggle(usize),
    ModScaleDown,
    ModScaleUp,
    ModToggleBg,
    ModToggleShadow,
    ModResetDefault,
    ProfileSelect(usize),
    ProfileDuplicate(usize),
    ProfileDelete(usize),
    ProfileConfirmDelete(usize),
    ProfileCancelDelete,
    SettingFrameLimit,
    SettingLanguage,
    SettingReduceMotion,
    SettingDiscordActivity,
    SettingDiscordMusic,
    SettingDiscordServer,
    SettingTelemetry,
    SettingGoLogin,
}

/// Hit region registered during layout so clicks and keyboard navigation stay exact.
#[derive(Debug, Clone)]
pub struct HitRegion {
    pub id: ControlId,
    pub rect: Rect,
}

/// High-level actions emitted by `TocoAppState` back to `toco-client`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiAction {
    None,
    BeginMicrosoftLogin,
    RequestPlay,
    RequestJoinServer(String),
    DisconnectServer,
    DownloadGameAssets,
}
