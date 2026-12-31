//! Native Toco Client executable (`toco.exe`).
//!
//! Launches a single native `winit` + `wgpu` window hosting the integrated Toco interface
//! (Login, Onboarding, Home, Mods, Profiles, Settings) without Java, Tauri, or an embedded browser.
//! All network and disk operations (such as Mojang 1.8.9 asset downloads) run strictly on the
//! dedicated background services runtime and communicate back via `EventLoopProxy`.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use thiserror::Error;
use toco_account::AuthState;
use toco_assets::{
    DownloadConfig, check_local_1_8_9_integrity, decode_brand_icon, default_game_dir,
    ensure_1_8_9_assets,
};
use toco_audio::AudioConfig;
use toco_mods::default_mod_catalog;
use toco_net::DEFAULT_MINECRAFT_PORT;
use toco_render::{RenderError, UiDrawList, UiRenderer};
use toco_sim::TICKS_PER_SECOND;
use toco_social::{DISCORD_APP_NAME, MockProvider, MusicProvider};
use toco_ui::theme::{
    DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH,
};
use toco_ui::{AssetSyncUiState, FrameLimitMode, TocoAppState, UiAction, build_frame};
use toco_update::SemVer;
use toco_world::target_protocol;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Icon, Window, WindowAttributes, WindowId};

#[derive(Debug, Error)]
enum AppError {
    #[error("failed to initialize event loop: {0}")]
    EventLoop(#[from] winit::error::EventLoopError),
    #[error("failed to initialize background services runtime: {0}")]
    ServicesRuntime(#[from] std::io::Error),
    #[error("renderer error: {0}")]
    Render(#[from] RenderError),
}

#[derive(Debug, Clone, Copy)]
enum UserEvent {
    AssetsStatus(AssetSyncUiState),
}

struct TocoApplication {
    window: Option<Arc<Window>>,
    renderer: Option<UiRenderer>,
    ui_state: TocoAppState,
    draw_list: UiDrawList,
    modifiers: ModifiersState,
    auth: AuthState,
    music: MockProvider,
    audio: AudioConfig,
    services_rt: tokio::runtime::Runtime,
    event_proxy: EventLoopProxy<UserEvent>,
    initial_check_started: bool,
}

impl TocoApplication {
    fn new(services_rt: tokio::runtime::Runtime, event_proxy: EventLoopProxy<UserEvent>) -> Self {
        let catalog = default_mod_catalog();
        Self {
            window: None,
            renderer: None,
            ui_state: TocoAppState::new(catalog),
            draw_list: UiDrawList::default(),
            modifiers: ModifiersState::empty(),
            auth: AuthState::SignedOut,
            music: MockProvider,
            audio: AudioConfig::default(),
            services_rt,
            event_proxy,
            initial_check_started: false,
        }
    }

    fn request_redraw(&self) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn start_local_assets_check(&mut self) {
        if self.initial_check_started {
            return;
        }
        self.initial_check_started = true;
        let proxy = self.event_proxy.clone();
        self.services_rt.spawn_blocking(move || {
            let status = match check_local_1_8_9_integrity(&default_game_dir()) {
                Ok(true) => AssetSyncUiState::Ready,
                Ok(false) => AssetSyncUiState::NotDownloaded,
                Err(err) => {
                    tracing::warn!(%err, "local 1.8.9 asset check failed");
                    AssetSyncUiState::NotDownloaded
                }
            };
            let _ = proxy.send_event(UserEvent::AssetsStatus(status));
        });
    }

    fn start_assets_download(&self) {
        let proxy = self.event_proxy.clone();
        self.services_rt.spawn(async move {
            let config = DownloadConfig::default();
            let last_pct = Arc::new(AtomicU8::new(u8::MAX));
            let progress_proxy = proxy.clone();

            let result = ensure_1_8_9_assets(&config, move |progress| {
                let pct = progress.percent();
                let prev = last_pct.swap(pct, Ordering::Relaxed);
                if prev != pct || progress.completed_files == progress.total_files {
                    let _ = progress_proxy.send_event(UserEvent::AssetsStatus(
                        AssetSyncUiState::Downloading {
                            percent: pct,
                            completed_files: progress.completed_files,
                            total_files: progress.total_files,
                        },
                    ));
                }
            })
            .await;

            match result {
                Ok(installed) => {
                    tracing::info!(
                        total_objects = installed.total_objects,
                        downloaded_objects = installed.downloaded_objects,
                        "Minecraft 1.8.9 assets verified and ready"
                    );
                    let _ = proxy.send_event(UserEvent::AssetsStatus(AssetSyncUiState::Ready));
                }
                Err(err) => {
                    tracing::warn!(%err, "Minecraft 1.8.9 asset download failed");
                    let _ = proxy.send_event(UserEvent::AssetsStatus(AssetSyncUiState::Failed));
                }
            }
        });
    }

    fn handle_action(&mut self, action: UiAction) {
        match action {
            UiAction::None => {}
            UiAction::BeginMicrosoftLogin => {
                tracing::info!(
                    can_play = self.auth.can_play(),
                    "Microsoft OAuth login requested (awaiting Phase 3 Azure app approval)"
                );
            }
            UiAction::RequestPlay => {
                if self.auth.can_play() {
                    tracing::info!("launching verified 1.8.9 session");
                }
            }
            UiAction::RequestJoinServer(addr) => {
                if self.auth.can_play() {
                    tracing::info!(server = %addr, "joining server requested");
                }
            }
            UiAction::DownloadGameAssets => {
                self.start_assets_download();
            }
        }

        if let Some(renderer) = &mut self.renderer {
            renderer.set_vsync(self.ui_state.settings.frame_limit == FrameLimitMode::Vsync);
        }
    }
}

impl ApplicationHandler<UserEvent> for TocoApplication {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let mut attrs = WindowAttributes::default()
            .with_title("Toco Client · Minecraft 1.8.9")
            .with_inner_size(LogicalSize::new(
                f64::from(DEFAULT_WINDOW_WIDTH),
                f64::from(DEFAULT_WINDOW_HEIGHT),
            ))
            .with_min_inner_size(LogicalSize::new(
                f64::from(MIN_WINDOW_WIDTH),
                f64::from(MIN_WINDOW_HEIGHT),
            ));

        if let Ok(icon_img) = decode_brand_icon()
            && let Ok(icon) = Icon::from_rgba(icon_img.rgba, icon_img.width, icon_img.height)
        {
            attrs = attrs.with_window_icon(Some(icon));
        }

        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(err) => {
                tracing::error!(%err, "failed to create native window");
                event_loop.exit();
                return;
            }
        };

        let renderer = match UiRenderer::new(Arc::clone(&window)) {
            Ok(r) => r,
            Err(err) => {
                tracing::error!(%err, "failed to initialize wgpu renderer");
                event_loop.exit();
                return;
            }
        };

        tracing::info!(
            protocol = target_protocol(),
            tps = TICKS_PER_SECOND,
            default_port = DEFAULT_MINECRAFT_PORT,
            discord_app = DISCORD_APP_NAME,
            music_connected = self.music.is_connected(),
            master_volume = self.audio.master_volume,
            "Toco Client native window ready"
        );

        window.request_redraw();
        self.window = Some(window);
        self.renderer = Some(renderer);
        self.start_local_assets_check();
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::AssetsStatus(status) => {
                self.ui_state.assets_status = status;
                self.request_redraw();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(new_size) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.resize(new_size.width, new_size.height);
                }
                self.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                self.request_redraw();
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods.state();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let scale = self
                    .window
                    .as_ref()
                    .map(|w| w.scale_factor())
                    .unwrap_or(1.0);
                let lx = (position.x / scale) as f32;
                let ly = (position.y / scale) as f32;
                if self.ui_state.on_pointer_move(lx, ly) {
                    self.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let action = self.ui_state.on_click();
                self.handle_action(action);
                self.request_redraw();
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(pos) => (pos.y / 24.0) as f32,
                };
                if self.ui_state.on_scroll(dy) {
                    self.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let mut dirty = false;
                match &event.logical_key {
                    Key::Named(NamedKey::Tab) => {
                        self.ui_state.focus_next(self.modifiers.shift_key());
                        dirty = true;
                    }
                    Key::Named(NamedKey::Enter) => {
                        let action = self.ui_state.activate_focused();
                        self.handle_action(action);
                        dirty = true;
                    }
                    Key::Named(NamedKey::Space) if !self.ui_state.search_focused => {
                        let action = self.ui_state.activate_focused();
                        self.handle_action(action);
                        dirty = true;
                    }
                    Key::Named(NamedKey::Escape) => {
                        self.ui_state.on_escape();
                        dirty = true;
                    }
                    Key::Named(NamedKey::Backspace) => {
                        dirty = self.ui_state.on_backspace();
                    }
                    _ => {
                        if let Some(text) = &event.text {
                            for ch in text.chars() {
                                if self.ui_state.on_text_input(ch) {
                                    dirty = true;
                                }
                            }
                        }
                    }
                }
                if dirty {
                    self.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                let (Some(window), Some(renderer)) = (&self.window, &mut self.renderer) else {
                    return;
                };
                let scale = window.scale_factor() as f32;
                let phys = window.inner_size();
                let logical_w = phys.width as f32 / scale.max(1.0);
                let logical_h = phys.height as f32 / scale.max(1.0);

                build_frame(
                    &mut self.ui_state,
                    logical_w,
                    logical_h,
                    &mut self.draw_list,
                );
                if let Err(err) = renderer.render(&self.draw_list, logical_w, logical_h, scale) {
                    tracing::warn!(%err, "frame render failed");
                }
            }
            _ => {}
        }
    }
}

fn current_client_version() -> SemVer {
    SemVer {
        major: 0,
        minor: 1,
        patch: 0,
    }
}

fn run() -> Result<(), AppError> {
    let ver = current_client_version();
    tracing::info!(
        version = format!("{}.{}.{}", ver.major, ver.minor, ver.patch),
        "starting Toco Client"
    );
    let services_rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("toco-services")
        .enable_all()
        .build()?;
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    let proxy = event_loop.create_proxy();
    let mut app = TocoApplication::new(services_rt, proxy);
    event_loop.run_app(&mut app)?;
    Ok(())
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    if let Err(err) = run() {
        tracing::error!(%err, "Toco Client exited with error");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_version_and_account_gating_defaults() {
        let auth = AuthState::SignedOut;
        let ui = TocoAppState::new(default_mod_catalog());
        assert!(!auth.can_play());
        assert!(!ui.account.can_play());
        assert_eq!(ui.assets_status, AssetSyncUiState::Checking);
        assert_eq!(current_client_version().minor, 1);
    }
}
