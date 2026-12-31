//! Complete `pt_br` and `en_us` string tables — no user-facing text is hardcoded in UI views.

use serde::{Deserialize, Serialize};

/// Supported UI languages required by `docs/PLANO_TOCO_NATIVO.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Locale {
    #[default]
    PtBr,
    EnUs,
}

impl Locale {
    pub const fn code(self) -> &'static str {
        match self {
            Self::PtBr => "pt_br",
            Self::EnUs => "en_us",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::PtBr => "Português (BR)",
            Self::EnUs => "English (US)",
        }
    }

    pub const fn toggle(self) -> Self {
        match self {
            Self::PtBr => Self::EnUs,
            Self::EnUs => Self::PtBr,
        }
    }
}

/// Mandatory Mojang/Microsoft disclaimer shown verbatim on Login, About, and Installer.
pub const OFFICIAL_DISCLAIMER: &str =
    "NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.";

/// Typed localization keys for all Toco UI screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextKey {
    AppTitle,
    EditionBadge,
    NavHome,
    NavMods,
    NavProfiles,
    NavSettings,
    NavAccount,
    LoginHeading,
    LoginSubtitle,
    LoginMicrosoftCta,
    LoginExploreCta,
    LoginWaitingBrowser,
    LoginErrMissingGame,
    LoginErrNoXbox,
    LoginErrChildAccount,
    LoginErrOffline,
    LoginErrApprovalPending,
    LoginDemoNotice,
    OnboardingTitle,
    OnboardingStepAccount,
    OnboardingStepKit,
    OnboardingStepSocial,
    OnboardingSkip,
    OnboardingContinue,
    OnboardingFinish,
    OnboardingReadyMessage,
    KitLightTitle,
    KitLightDesc,
    KitPvpTitle,
    KitPvpDesc,
    KitFullTitle,
    KitFullDesc,
    HomeGreetingPrefix,
    HomeGuestName,
    HomePlayCta,
    HomePlayLockedCta,
    HomePlayRequiresLogin,
    HomeDownloading,
    HomeReadyStatus,
    HomeActiveModsSuffix,
    HomeRecentServers,
    HomeNoServers,
    HomeNewsTitle,
    HomeNewsItem1Title,
    HomeNewsItem1Meta,
    HomeNewsItem2Title,
    HomeNewsItem2Meta,
    HomeJoinServer,
    ModsSearchPlaceholder,
    ModsCatAll,
    ModsCatHud,
    ModsCatCombat,
    ModsCatVisual,
    ModsCatPerformance,
    ModsOn,
    ModsOff,
    ModsAdjust,
    ModsCheckServerBadge,
    ModsLivePreview,
    ModsScaleLabel,
    ModsBgOpacityLabel,
    ModsShadowLabel,
    ModsResetDefault,
    ModsEmptyTitle,
    ModsEmptyDesc,
    ModsSelectPrompt,
    ProfilesHeading,
    ProfilesSubtitle,
    ProfilesActiveTag,
    ProfilesSelect,
    ProfilesDuplicate,
    ProfilesDelete,
    ProfilesConfirmDelete,
    ProfilesCancel,
    ProfilesModsCountSuffix,
    ProfilesLastUsed,
    SettingsHeading,
    SettingsGameGroup,
    SettingsFrameLimit,
    SettingsFrameUnlimited,
    SettingsFrameCapped,
    SettingsFrameVsync,
    SettingsDataFolder,
    SettingsInterfaceGroup,
    SettingsLanguage,
    SettingsReduceMotion,
    SettingsDiscordGroup,
    SettingsDiscordActivity,
    SettingsDiscordMusic,
    SettingsDiscordServer,
    SettingsPrivacyGroup,
    SettingsTelemetry,
    SettingsAccountGroup,
    SettingsAccountSignedOut,
    SettingsSignInNow,
    SettingsAboutGroup,
    SettingsVersionLabel,
    SettingsFreeNotice,
    StateLoading,
    StateErrorRetry,
    HomeAssetsChecking,
    HomeAssetsMissing,
    HomeAssetsDownloadBtn,
    HomeAssetsDownloading,
    HomeAssetsReady,
    HomeAssetsFailed,
    HomeChunkPreviewBtn,
    ChunkPreviewTitle,
    ChunkPreviewControls,
    ChunkPreviewBackBtn,
    InWorldTitle,
    InWorldControls,
    InWorldDisconnectBtn,
    LoginErrClientIdMissing,
    LoginErrCancelled,
    LoginErrTimedOut,
    LoginErrService,
}

/// Resolves a [`TextKey`] into localized text for the active [`Locale`].
pub const fn t(locale: Locale, key: TextKey) -> &'static str {
    match (locale, key) {
        (_, TextKey::AppTitle) => "Toco Client",
        (Locale::PtBr, TextKey::EditionBadge) => "Minecraft 1.8.9 · Nativo Rust",
        (Locale::EnUs, TextKey::EditionBadge) => "Minecraft 1.8.9 · Native Rust",

        (Locale::PtBr, TextKey::NavHome) => "Início",
        (Locale::EnUs, TextKey::NavHome) => "Home",
        (_, TextKey::NavMods) => "Mods",
        (Locale::PtBr, TextKey::NavProfiles) => "Perfis",
        (Locale::EnUs, TextKey::NavProfiles) => "Profiles",
        (Locale::PtBr, TextKey::NavSettings) => "Ajustes",
        (Locale::EnUs, TextKey::NavSettings) => "Settings",
        (Locale::PtBr, TextKey::NavAccount) => "Conta",
        (Locale::EnUs, TextKey::NavAccount) => "Account",

        (Locale::PtBr, TextKey::LoginHeading) => "Bora jogar",
        (Locale::EnUs, TextKey::LoginHeading) => "Let's play",
        (Locale::PtBr, TextKey::LoginSubtitle) => {
            "Entre com a conta Microsoft que tem o Minecraft Java."
        }
        (Locale::EnUs, TextKey::LoginSubtitle) => {
            "Sign in with the Microsoft account that owns Minecraft Java."
        }
        (Locale::PtBr, TextKey::LoginMicrosoftCta) => "Entrar com a Microsoft",
        (Locale::EnUs, TextKey::LoginMicrosoftCta) => "Sign in with Microsoft",
        (Locale::PtBr, TextKey::LoginExploreCta) => "Configurar mods e ajustes antes",
        (Locale::EnUs, TextKey::LoginExploreCta) => "Configure mods and settings first",
        (Locale::PtBr, TextKey::LoginWaitingBrowser) => "Aguardando confirmação no navegador...",
        (Locale::EnUs, TextKey::LoginWaitingBrowser) => {
            "Waiting for confirmation in your browser..."
        }
        (Locale::PtBr, TextKey::LoginErrMissingGame) => {
            "Esta conta não tem o Minecraft Java. Entre com outra ou compre o jogo no site oficial."
        }
        (Locale::EnUs, TextKey::LoginErrMissingGame) => {
            "This account does not own Minecraft Java. Use another account or buy the game on minecraft.net."
        }
        (Locale::PtBr, TextKey::LoginErrNoXbox) => {
            "Esta conta Microsoft ainda não tem um perfil Xbox ativo."
        }
        (Locale::EnUs, TextKey::LoginErrNoXbox) => {
            "This Microsoft account does not have an active Xbox profile yet."
        }
        (Locale::PtBr, TextKey::LoginErrChildAccount) => {
            "Conta infantil precisa estar em um grupo da Família Microsoft para entrar."
        }
        (Locale::EnUs, TextKey::LoginErrChildAccount) => {
            "Child accounts must belong to a Microsoft Family group to sign in."
        }
        (Locale::PtBr, TextKey::LoginErrOffline) => {
            "Sem conexão. Confira sua internet e tente de novo."
        }
        (Locale::EnUs, TextKey::LoginErrOffline) => {
            "No connection. Check your internet and try again."
        }
        (Locale::PtBr, TextKey::LoginErrApprovalPending) => {
            "O login Microsoft aguarda a aprovação do app no Azure (Fase 3). Você já pode ajustar seus mods e perfis."
        }
        (Locale::EnUs, TextKey::LoginErrApprovalPending) => {
            "Microsoft sign-in awaits Azure app approval (Phase 3). You can already configure mods and profiles."
        }
        (Locale::PtBr, TextKey::LoginDemoNotice) => {
            "Somente contas originais liberam o botão Jogar. Modo offline não existe."
        }
        (Locale::EnUs, TextKey::LoginDemoNotice) => {
            "Only verified original accounts unlock Play. There is no offline mode."
        }

        (Locale::PtBr, TextKey::OnboardingTitle) => "Primeira abertura",
        (Locale::EnUs, TextKey::OnboardingTitle) => "First-time setup",
        (Locale::PtBr, TextKey::OnboardingStepAccount) => "1. Conta Microsoft",
        (Locale::EnUs, TextKey::OnboardingStepAccount) => "1. Microsoft Account",
        (Locale::PtBr, TextKey::OnboardingStepKit) => "2. Escolha seu kit de mods",
        (Locale::EnUs, TextKey::OnboardingStepKit) => "2. Pick your mod kit",
        (Locale::PtBr, TextKey::OnboardingStepSocial) => "3. Discord e Synthonize",
        (Locale::EnUs, TextKey::OnboardingStepSocial) => "3. Discord & Synthonize",
        (Locale::PtBr, TextKey::OnboardingSkip) => "Pular",
        (Locale::EnUs, TextKey::OnboardingSkip) => "Skip",
        (Locale::PtBr, TextKey::OnboardingContinue) => "Continuar",
        (Locale::EnUs, TextKey::OnboardingContinue) => "Continue",
        (Locale::PtBr, TextKey::OnboardingFinish) => "Ir para o Início",
        (Locale::EnUs, TextKey::OnboardingFinish) => "Go to Home",
        (Locale::PtBr, TextKey::OnboardingReadyMessage) => "Tudo certo. Dá um toco neles.",
        (Locale::EnUs, TextKey::OnboardingReadyMessage) => "All set. Ready to roll.",

        (Locale::PtBr, TextKey::KitLightTitle) => "Leve",
        (Locale::EnUs, TextKey::KitLightTitle) => "Light",
        (Locale::PtBr, TextKey::KitLightDesc) => "Só FPS, Ping e Toggle Sprint. Máximo desempenho.",
        (Locale::EnUs, TextKey::KitLightDesc) => "Only FPS, Ping, and Toggle Sprint. Maximum FPS.",
        (_, TextKey::KitPvpTitle) => "PvP",
        (Locale::PtBr, TextKey::KitPvpDesc) => {
            "FPS, CPS, Teclas, Ping, Armadura, Poções e Animações 1.7."
        }
        (Locale::EnUs, TextKey::KitPvpDesc) => {
            "FPS, CPS, Keystrokes, Ping, Armor, Potions, and 1.7 Animations."
        }
        (Locale::PtBr, TextKey::KitFullTitle) => "Completo",
        (Locale::EnUs, TextKey::KitFullTitle) => "Complete",
        (Locale::PtBr, TextKey::KitFullDesc) => {
            "Todos os mods de HUD, combate e visual seguros ligados."
        }
        (Locale::EnUs, TextKey::KitFullDesc) => "All safe HUD, combat, and visual mods enabled.",

        (Locale::PtBr, TextKey::HomeGreetingPrefix) => "Olá,",
        (Locale::EnUs, TextKey::HomeGreetingPrefix) => "Hey,",
        (Locale::PtBr, TextKey::HomeGuestName) => "visitante",
        (Locale::EnUs, TextKey::HomeGuestName) => "guest",
        (Locale::PtBr, TextKey::HomePlayCta) => "JOGAR",
        (Locale::EnUs, TextKey::HomePlayCta) => "PLAY",
        (Locale::PtBr, TextKey::HomePlayLockedCta) => "ENTRAR PARA JOGAR",
        (Locale::EnUs, TextKey::HomePlayLockedCta) => "SIGN IN TO PLAY",
        (Locale::PtBr, TextKey::HomePlayRequiresLogin) => {
            "Entre com uma conta Microsoft com Minecraft Java para liberar o jogo."
        }
        (Locale::EnUs, TextKey::HomePlayRequiresLogin) => {
            "Sign in with a Microsoft account owning Minecraft Java to unlock Play."
        }
        (Locale::PtBr, TextKey::HomeDownloading) => "Preparando arquivos 1.8.9...",
        (Locale::EnUs, TextKey::HomeDownloading) => "Preparing 1.8.9 assets...",
        (Locale::PtBr, TextKey::HomeReadyStatus) => "Pronto · Sem Java · DX12 / Vulkan",
        (Locale::EnUs, TextKey::HomeReadyStatus) => "Ready · No Java · DX12 / Vulkan",
        (Locale::PtBr, TextKey::HomeActiveModsSuffix) => "mods ligados",
        (Locale::EnUs, TextKey::HomeActiveModsSuffix) => "mods enabled",
        (Locale::PtBr, TextKey::HomeRecentServers) => "Servidores recentes",
        (Locale::EnUs, TextKey::HomeRecentServers) => "Recent servers",
        (Locale::PtBr, TextKey::HomeNoServers) => {
            "Nenhum servidor salvo ainda. Entre em um servidor 1.8.9 para vê-lo aqui."
        }
        (Locale::EnUs, TextKey::HomeNoServers) => {
            "No recent servers yet. Join a 1.8.9 server to see it here."
        }
        (Locale::PtBr, TextKey::HomeNewsTitle) => "Novidades",
        (Locale::EnUs, TextKey::HomeNewsTitle) => "Updates",
        (Locale::PtBr, TextKey::HomeNewsItem1Title) => "Base nativa em Rust 1.8.9 iniciada",
        (Locale::EnUs, TextKey::HomeNewsItem1Title) => "Native Rust 1.8.9 foundation started",
        (Locale::PtBr, TextKey::HomeNewsItem1Meta) => "30/12/2026 · 13 crates · wgpu + winit",
        (Locale::EnUs, TextKey::HomeNewsItem1Meta) => "2026-12-30 · 13 crates · wgpu + winit",
        (Locale::PtBr, TextKey::HomeNewsItem2Title) => "Synthonize chega na Fase 8",
        (Locale::EnUs, TextKey::HomeNewsItem2Title) => "Synthonize arrives in Phase 8",
        (Locale::PtBr, TextKey::HomeNewsItem2Meta) => "Player integrado com MockProvider pronto",
        (Locale::EnUs, TextKey::HomeNewsItem2Meta) => "Integrated player ready with MockProvider",
        (Locale::PtBr, TextKey::HomeJoinServer) => "Entrar",
        (Locale::EnUs, TextKey::HomeJoinServer) => "Join",

        (Locale::PtBr, TextKey::ModsSearchPlaceholder) => "Buscar mod (digite para filtrar)...",
        (Locale::EnUs, TextKey::ModsSearchPlaceholder) => "Search mods (type to filter)...",
        (Locale::PtBr, TextKey::ModsCatAll) => "Todos",
        (Locale::EnUs, TextKey::ModsCatAll) => "All",
        (_, TextKey::ModsCatHud) => "HUD",
        (Locale::PtBr, TextKey::ModsCatCombat) => "Combate",
        (Locale::EnUs, TextKey::ModsCatCombat) => "Combat",
        (_, TextKey::ModsCatVisual) => "Visual",
        (Locale::PtBr, TextKey::ModsCatPerformance) => "Desempenho",
        (Locale::EnUs, TextKey::ModsCatPerformance) => "Performance",
        (Locale::PtBr, TextKey::ModsOn) => "Ligado",
        (Locale::EnUs, TextKey::ModsOn) => "On",
        (Locale::PtBr, TextKey::ModsOff) => "Desligado",
        (Locale::EnUs, TextKey::ModsOff) => "Off",
        (Locale::PtBr, TextKey::ModsAdjust) => "Ajustar",
        (Locale::EnUs, TextKey::ModsAdjust) => "Configure",
        (Locale::PtBr, TextKey::ModsCheckServerBadge) => "Confira o servidor",
        (Locale::EnUs, TextKey::ModsCheckServerBadge) => "Check server rules",
        (Locale::PtBr, TextKey::ModsLivePreview) => "Prévia ao vivo",
        (Locale::EnUs, TextKey::ModsLivePreview) => "Live preview",
        (Locale::PtBr, TextKey::ModsScaleLabel) => "Escala do HUD",
        (Locale::EnUs, TextKey::ModsScaleLabel) => "HUD Scale",
        (Locale::PtBr, TextKey::ModsBgOpacityLabel) => "Fundo escuro (60%)",
        (Locale::EnUs, TextKey::ModsBgOpacityLabel) => "Dark backdrop (60%)",
        (Locale::PtBr, TextKey::ModsShadowLabel) => "Sombra no texto",
        (Locale::EnUs, TextKey::ModsShadowLabel) => "Text shadow",
        (Locale::PtBr, TextKey::ModsResetDefault) => "Restaurar padrão",
        (Locale::EnUs, TextKey::ModsResetDefault) => "Reset defaults",
        (Locale::PtBr, TextKey::ModsEmptyTitle) => "Nenhum mod encontrado",
        (Locale::EnUs, TextKey::ModsEmptyTitle) => "No mods found",
        (Locale::PtBr, TextKey::ModsEmptyDesc) => {
            "Tente outro termo ou limpe o filtro de categoria."
        }
        (Locale::EnUs, TextKey::ModsEmptyDesc) => {
            "Try another search term or clear the category filter."
        }
        (Locale::PtBr, TextKey::ModsSelectPrompt) => "Clique em um mod para ajustar.",
        (Locale::EnUs, TextKey::ModsSelectPrompt) => "Select a mod to configure.",

        (Locale::PtBr, TextKey::ProfilesHeading) => "Perfis",
        (Locale::EnUs, TextKey::ProfilesHeading) => "Profiles",
        (Locale::PtBr, TextKey::ProfilesSubtitle) => {
            "Troque configurações de mods em um clique. Tudo salvo para 1.8.9."
        }
        (Locale::EnUs, TextKey::ProfilesSubtitle) => {
            "Switch mod configurations in one click. All tailored for 1.8.9."
        }
        (Locale::PtBr, TextKey::ProfilesActiveTag) => "Ativo",
        (Locale::EnUs, TextKey::ProfilesActiveTag) => "Active",
        (Locale::PtBr, TextKey::ProfilesSelect) => "Usar perfil",
        (Locale::EnUs, TextKey::ProfilesSelect) => "Use profile",
        (Locale::PtBr, TextKey::ProfilesDuplicate) => "Duplicar",
        (Locale::EnUs, TextKey::ProfilesDuplicate) => "Duplicate",
        (Locale::PtBr, TextKey::ProfilesDelete) => "Excluir",
        (Locale::EnUs, TextKey::ProfilesDelete) => "Delete",
        (Locale::PtBr, TextKey::ProfilesConfirmDelete) => "Confirmar exclusão?",
        (Locale::EnUs, TextKey::ProfilesConfirmDelete) => "Confirm delete?",
        (Locale::PtBr, TextKey::ProfilesCancel) => "Cancelar",
        (Locale::EnUs, TextKey::ProfilesCancel) => "Cancel",
        (Locale::PtBr, TextKey::ProfilesModsCountSuffix) => "mods",
        (Locale::EnUs, TextKey::ProfilesModsCountSuffix) => "mods",
        (Locale::PtBr, TextKey::ProfilesLastUsed) => "Último uso",
        (Locale::EnUs, TextKey::ProfilesLastUsed) => "Last used",

        (Locale::PtBr, TextKey::SettingsHeading) => "Ajustes",
        (Locale::EnUs, TextKey::SettingsHeading) => "Settings",
        (Locale::PtBr, TextKey::SettingsGameGroup) => "Jogo (1.8.9 Nativo)",
        (Locale::EnUs, TextKey::SettingsGameGroup) => "Game (1.8.9 Native)",
        (Locale::PtBr, TextKey::SettingsFrameLimit) => "Modo de quadros",
        (Locale::EnUs, TextKey::SettingsFrameLimit) => "Frame pacing",
        (Locale::PtBr, TextKey::SettingsFrameUnlimited) => "Sem limite",
        (Locale::EnUs, TextKey::SettingsFrameUnlimited) => "Unlimited",
        (Locale::PtBr, TextKey::SettingsFrameCapped) => "Limite 240 FPS",
        (Locale::EnUs, TextKey::SettingsFrameCapped) => "240 FPS Cap",
        (_, TextKey::SettingsFrameVsync) => "VSync",
        (Locale::PtBr, TextKey::SettingsDataFolder) => "Pasta do jogo: %LOCALAPPDATA%\\Toco\\game",
        (Locale::EnUs, TextKey::SettingsDataFolder) => "Game folder: %LOCALAPPDATA%\\Toco\\game",
        (Locale::PtBr, TextKey::SettingsInterfaceGroup) => "Interface",
        (Locale::EnUs, TextKey::SettingsInterfaceGroup) => "Interface",
        (Locale::PtBr, TextKey::SettingsLanguage) => "Idioma",
        (Locale::EnUs, TextKey::SettingsLanguage) => "Language",
        (Locale::PtBr, TextKey::SettingsReduceMotion) => "Reduzir animações",
        (Locale::EnUs, TextKey::SettingsReduceMotion) => "Reduce motion",
        (_, TextKey::SettingsDiscordGroup) => "Discord Rich Presence",
        (Locale::PtBr, TextKey::SettingsDiscordActivity) => "Mostrar atividade \"Toco Client\"",
        (Locale::EnUs, TextKey::SettingsDiscordActivity) => "Show \"Toco Client\" activity",
        (Locale::PtBr, TextKey::SettingsDiscordMusic) => "Mostrar música ouvindo",
        (Locale::EnUs, TextKey::SettingsDiscordMusic) => "Show current music",
        (Locale::PtBr, TextKey::SettingsDiscordServer) => {
            "Mostrar servidor atual (oculto por padrão)"
        }
        (Locale::EnUs, TextKey::SettingsDiscordServer) => "Show current server (hidden by default)",
        (Locale::PtBr, TextKey::SettingsPrivacyGroup) => "Privacidade",
        (Locale::EnUs, TextKey::SettingsPrivacyGroup) => "Privacy",
        (Locale::PtBr, TextKey::SettingsTelemetry) => {
            "Enviar dados anônimos de desempenho (desligado por padrão)"
        }
        (Locale::EnUs, TextKey::SettingsTelemetry) => {
            "Send anonymous performance telemetry (off by default)"
        }
        (Locale::PtBr, TextKey::SettingsAccountGroup) => "Conta",
        (Locale::EnUs, TextKey::SettingsAccountGroup) => "Account",
        (Locale::PtBr, TextKey::SettingsAccountSignedOut) => {
            "Nenhuma conta Microsoft conectada (tokens ficam apenas no cofre do sistema)."
        }
        (Locale::EnUs, TextKey::SettingsAccountSignedOut) => {
            "No Microsoft account signed in (tokens are stored only in the OS keyring)."
        }
        (Locale::PtBr, TextKey::SettingsSignInNow) => "Ir para Login",
        (Locale::EnUs, TextKey::SettingsSignInNow) => "Go to Login",
        (Locale::PtBr, TextKey::SettingsAboutGroup) => "Sobre",
        (Locale::EnUs, TextKey::SettingsAboutGroup) => "About",
        (Locale::PtBr, TextKey::SettingsVersionLabel) => {
            "Toco Client v0.1.0 · Rust 2024 · Gratuito"
        }
        (Locale::EnUs, TextKey::SettingsVersionLabel) => "Toco Client v0.1.0 · Rust 2024 · Free",
        (Locale::PtBr, TextKey::SettingsFreeNotice) => {
            "Projeto gratuito, sem loja, sem anúncios e sem modo offline."
        }
        (Locale::EnUs, TextKey::SettingsFreeNotice) => {
            "Free client, no store, no ads, and no offline mode."
        }
        (Locale::PtBr, TextKey::StateLoading) => "Carregando...",
        (Locale::EnUs, TextKey::StateLoading) => "Loading...",
        (Locale::PtBr, TextKey::StateErrorRetry) => "Tentar de novo",
        (Locale::EnUs, TextKey::StateErrorRetry) => "Try again",
        (Locale::PtBr, TextKey::HomeAssetsChecking) => "Verificando arquivos 1.8.9...",
        (Locale::EnUs, TextKey::HomeAssetsChecking) => "Checking 1.8.9 files...",
        (Locale::PtBr, TextKey::HomeAssetsMissing) => "Arquivos 1.8.9 ainda não baixados",
        (Locale::EnUs, TextKey::HomeAssetsMissing) => "1.8.9 files not downloaded yet",
        (Locale::PtBr, TextKey::HomeAssetsDownloadBtn) => "Baixar arquivos 1.8.9",
        (Locale::EnUs, TextKey::HomeAssetsDownloadBtn) => "Download 1.8.9 files",
        (Locale::PtBr, TextKey::HomeAssetsDownloading) => "Baixando 1.8.9",
        (Locale::EnUs, TextKey::HomeAssetsDownloading) => "Downloading 1.8.9",
        (Locale::PtBr, TextKey::HomeAssetsReady) => "Arquivos 1.8.9 verificados (SHA-1 OK)",
        (Locale::EnUs, TextKey::HomeAssetsReady) => "1.8.9 files verified (SHA-1 OK)",
        (Locale::PtBr, TextKey::HomeAssetsFailed) => {
            "Falha ao baixar arquivos. Confira sua internet e tente de novo."
        }
        (Locale::EnUs, TextKey::HomeAssetsFailed) => {
            "Download failed. Check your internet and try again."
        }
        (Locale::PtBr, TextKey::HomeChunkPreviewBtn) => "Preview 3D (Chunk)",
        (Locale::EnUs, TextKey::HomeChunkPreviewBtn) => "3D Chunk Preview",
        (Locale::PtBr, TextKey::ChunkPreviewTitle) => "Toco 3D · Chunk de teste 16×16×16",
        (Locale::EnUs, TextKey::ChunkPreviewTitle) => "Toco 3D · 16×16×16 Test Chunk",
        (Locale::PtBr, TextKey::ChunkPreviewControls) => {
            "WASD mover · Espaço/Shift altura · Arrastar mouse girar · Esc voltar"
        }
        (Locale::EnUs, TextKey::ChunkPreviewControls) => {
            "WASD move · Space/Shift up/down · Drag mouse look · Esc back"
        }
        (Locale::PtBr, TextKey::ChunkPreviewBackBtn) => "Voltar (Esc)",
        (Locale::EnUs, TextKey::ChunkPreviewBackBtn) => "Back (Esc)",
        (Locale::PtBr, TextKey::InWorldTitle) => "Toco Client · Em servidor 1.8.9 (20 TPS)",
        (Locale::EnUs, TextKey::InWorldTitle) => "Toco Client · Connected 1.8.9 (20 TPS)",
        (Locale::PtBr, TextKey::InWorldControls) => {
            "WASD andar · Espaço pular · Shift agachar · Ctrl correr · Esc sair"
        }
        (Locale::EnUs, TextKey::InWorldControls) => {
            "WASD move · Space jump · Shift sneak · Ctrl sprint · Esc disconnect"
        }
        (Locale::PtBr, TextKey::InWorldDisconnectBtn) => "Sair do servidor",
        (Locale::EnUs, TextKey::InWorldDisconnectBtn) => "Disconnect",
        (Locale::PtBr, TextKey::LoginErrClientIdMissing) => {
            "Defina TOCO_MSA_CLIENT_ID (Azure App) para ativar o login Microsoft."
        }
        (Locale::EnUs, TextKey::LoginErrClientIdMissing) => {
            "Set TOCO_MSA_CLIENT_ID (Azure App) to enable Microsoft sign-in."
        }
        (Locale::PtBr, TextKey::LoginErrCancelled) => "Login cancelado no navegador.",
        (Locale::EnUs, TextKey::LoginErrCancelled) => "Sign-in was cancelled in the browser.",
        (Locale::PtBr, TextKey::LoginErrTimedOut) => {
            "Tempo esgotado aguardando o navegador. Tente entrar novamente."
        }
        (Locale::EnUs, TextKey::LoginErrTimedOut) => {
            "Timed out waiting for the browser. Please try again."
        }
        (Locale::PtBr, TextKey::LoginErrService) => {
            "Erro temporário no serviço da Microsoft/Xbox. Tente de novo."
        }
        (Locale::EnUs, TextKey::LoginErrService) => {
            "Temporary Microsoft/Xbox service error. Please try again."
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_disclaimer_matches_mandatory_text() {
        assert_eq!(
            OFFICIAL_DISCLAIMER,
            "NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT."
        );
    }

    #[test]
    fn locales_toggle_and_return_non_empty_strings() {
        assert_eq!(Locale::PtBr.toggle(), Locale::EnUs);
        assert_eq!(Locale::EnUs.toggle(), Locale::PtBr);
        assert!(!t(Locale::PtBr, TextKey::LoginHeading).is_empty());
        assert!(!t(Locale::EnUs, TextKey::LoginHeading).is_empty());
    }
}
