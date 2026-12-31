//! Native Toco Client executable (`toco.exe`).
//!
//! Launches a single native `winit` + `wgpu` window hosting the integrated Toco interface
//! (Login, Onboarding, Home, Mods, Profiles, Settings) and the Phase 1 3D chunk viewer
//! without Java, Tauri, or an embedded browser.
//! All network and disk operations run strictly on the dedicated background services runtime.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use thiserror::Error;
use toco_account::AuthState;
use toco_assets::{
    BlockTextureArray, DownloadConfig, TARGET_MINECRAFT_VERSION, check_local_1_8_9_integrity,
    decode_brand_icon, default_game_dir, ensure_1_8_9_assets, load_block_texture_array,
};
use toco_audio::AudioConfig;
use toco_mods::default_mod_catalog;
use toco_net::{DEFAULT_MINECRAFT_PORT, ping_server};
use toco_render::{FreeCamera, RenderError, UiDrawList, UiRenderer};
use toco_sim::TICKS_PER_SECOND;
use toco_social::{DISCORD_APP_NAME, MockProvider, MusicProvider};
use toco_ui::theme::{
    DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH,
};
use toco_ui::{AssetSyncUiState, FrameLimitMode, Screen, TocoAppState, UiAction, build_frame};
use toco_update::SemVer;
use toco_world::target_protocol;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey};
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

enum UserEvent {
    AssetsStatus(AssetSyncUiState),
    WorldTexturesLoaded(Box<BlockTextureArray>),
    ServerPingUpdated {
        index: usize,
        ping_ms: Option<u32>,
        players: Option<(i32, i32)>,
    },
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
    camera: FreeCamera,
    held_keys: HashSet<KeyCode>,
    mouse_dragging: bool,
    last_drag_pos: Option<(f32, f32)>,
    last_frame_time: Instant,
    fps_counter: u32,
    fps_display: u32,
    fps_timer: Instant,
}

impl TocoApplication {
    fn new(services_rt: tokio::runtime::Runtime, event_proxy: EventLoopProxy<UserEvent>) -> Self {
        let catalog = default_mod_catalog();
        let now = Instant::now();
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
            camera: FreeCamera::default(),
            held_keys: HashSet::new(),
            mouse_dragging: false,
            last_drag_pos: None,
            last_frame_time: now,
            fps_counter: 0,
            fps_display: 0,
            fps_timer: now,
        }
    }

    fn request_redraw(&self) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn spawn_jar_texture_load(&self) {
        let proxy = self.event_proxy.clone();
        self.services_rt.spawn_blocking(move || {
            let jar_path = default_game_dir()
                .join("versions")
                .join(TARGET_MINECRAFT_VERSION)
                .join("client.jar");
            if jar_path.is_file() {
                let array = load_block_texture_array(Some(&jar_path));
                if array.loaded_from_jar {
                    let _ = proxy.send_event(UserEvent::WorldTexturesLoaded(Box::new(array)));
                }
            }
        });
    }

    fn start_local_assets_check(&mut self) {
        if self.initial_check_started {
            return;
        }
        self.initial_check_started = true;
        let proxy = self.event_proxy.clone();
        self.services_rt.spawn_blocking(move || {
            let game_dir = default_game_dir();
            let status = match check_local_1_8_9_integrity(&game_dir) {
                Ok(true) => AssetSyncUiState::Ready,
                Ok(false) => AssetSyncUiState::NotDownloaded,
                Err(err) => {
                    tracing::warn!(%err, "local 1.8.9 asset check failed");
                    AssetSyncUiState::NotDownloaded
                }
            };
            let _ = proxy.send_event(UserEvent::AssetsStatus(status));

            if status == AssetSyncUiState::Ready {
                let jar_path = game_dir
                    .join("versions")
                    .join(TARGET_MINECRAFT_VERSION)
                    .join("client.jar");
                let array = load_block_texture_array(Some(&jar_path));
                if array.loaded_from_jar {
                    let _ = proxy.send_event(UserEvent::WorldTexturesLoaded(Box::new(array)));
                }
            }
        });
    }

    fn start_recent_server_pings(&self) {
        for (index, srv) in self.ui_state.recent_servers.iter().enumerate() {
            let address = srv.address.clone();
            let proxy = self.event_proxy.clone();
            self.services_rt.spawn(async move {
                let (ping_ms, players) = match ping_server(&address, Duration::from_secs(3)).await {
                    Ok(report) => (
                        Some(report.latency_ms),
                        Some((report.status.players_online, report.status.players_max)),
                    ),
                    Err(_) => (None, None),
                };
                let _ = proxy.send_event(UserEvent::ServerPingUpdated {
                    index,
                    ping_ms,
                    players,
                });
            });
        }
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
                    let jar_path = installed.client_jar_path;
                    let array = load_block_texture_array(Some(&jar_path));
                    if array.loaded_from_jar {
                        let _ = proxy.send_event(UserEvent::WorldTexturesLoaded(Box::new(array)));
                    }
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
        if self.ui_state.screen == Screen::ChunkPreview
            && self.ui_state.assets_status == AssetSyncUiState::Ready
            && self
                .renderer
                .as_ref()
                .is_some_and(|r| !r.world_loaded_from_jar())
        {
            self.spawn_jar_texture_load();
        }
    }

    fn update_camera_and_stats(&mut self) {
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_frame_time)
            .as_secs_f32()
            .min(0.05);
        self.last_frame_time = now;

        let mut fwd = 0.0f32;
        let mut right = 0.0f32;
        let mut up = 0.0f32;
        if self.held_keys.contains(&KeyCode::KeyW) {
            fwd += 1.0;
        }
        if self.held_keys.contains(&KeyCode::KeyS) {
            fwd -= 1.0;
        }
        if self.held_keys.contains(&KeyCode::KeyD) {
            right += 1.0;
        }
        if self.held_keys.contains(&KeyCode::KeyA) {
            right -= 1.0;
        }
        if self.held_keys.contains(&KeyCode::Space) {
            up += 1.0;
        }
        if self.held_keys.contains(&KeyCode::ShiftLeft)
            || self.held_keys.contains(&KeyCode::ShiftRight)
        {
            up -= 1.0;
        }

        let speed = 8.5 * dt;
        self.camera.move_local(fwd, right, up, speed);

        let turn = 1.8 * dt;
        if self.held_keys.contains(&KeyCode::ArrowLeft) {
            self.camera.rotate(-turn, 0.0);
        }
        if self.held_keys.contains(&KeyCode::ArrowRight) {
            self.camera.rotate(turn, 0.0);
        }
        if self.held_keys.contains(&KeyCode::ArrowUp) {
            self.camera.rotate(0.0, turn);
        }
        if self.held_keys.contains(&KeyCode::ArrowDown) {
            self.camera.rotate(0.0, -turn);
        }

        self.fps_counter += 1;
        if now.duration_since(self.fps_timer).as_secs_f32() >= 0.5 {
            let secs = now.duration_since(self.fps_timer).as_secs_f32().max(0.001);
            self.fps_display = (self.fps_counter as f32 / secs).round() as u32;
            self.fps_counter = 0;
            self.fps_timer = now;
        }

        if let Some(renderer) = &self.renderer {
            let tex_src = if renderer.world_loaded_from_jar() {
                "1.8.9 JAR"
            } else {
                "Procedural"
            };
            self.ui_state.preview_stats = format!(
                "{} FPS · {} faces · 16 B/v · {} · ({:.1}, {:.1}, {:.1})",
                self.fps_display,
                renderer.world_face_count(),
                tex_src,
                self.camera.position.x,
                self.camera.position.y,
                self.camera.position.z
            );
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
        self.start_recent_server_pings();
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::AssetsStatus(status) => {
                self.ui_state.assets_status = status;
                self.request_redraw();
            }
            UserEvent::WorldTexturesLoaded(textures) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.reload_world_textures(&textures);
                    tracing::info!("uploaded official 1.8.9 block Texture2DArray mipmaps");
                }
                self.request_redraw();
            }
            UserEvent::ServerPingUpdated {
                index,
                ping_ms,
                players,
            } => {
                if let Some(srv) = self.ui_state.recent_servers.get_mut(index) {
                    srv.ping_ms = ping_ms;
                    srv.players = players;
                    self.request_redraw();
                }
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
            WindowEvent::Focused(false) => {
                self.held_keys.clear();
                self.mouse_dragging = false;
                self.last_drag_pos = None;
            }
            WindowEvent::Resized(new_size) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.resize(new_size.width, new_size.height);
                }
                self.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                if let (Some(window), Some(renderer)) = (&self.window, &mut self.renderer) {
                    let phys = window.inner_size();
                    renderer.resize(phys.width, phys.height);
                }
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

                if self.ui_state.screen == Screen::ChunkPreview && self.mouse_dragging {
                    if let Some((px, py)) = self.last_drag_pos {
                        let dx = lx - px;
                        let dy = ly - py;
                        self.camera.rotate(dx * 0.0055, -dy * 0.0055);
                    }
                    self.last_drag_pos = Some((lx, ly));
                    self.request_redraw();
                }

                if self.ui_state.on_pointer_move(lx, ly) {
                    self.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                state: btn_state,
                button,
                ..
            } => {
                if self.ui_state.screen == Screen::ChunkPreview
                    && matches!(button, MouseButton::Left | MouseButton::Right)
                {
                    match btn_state {
                        ElementState::Pressed => {
                            if button == MouseButton::Left && self.ui_state.hovered.is_some() {
                                let action = self.ui_state.on_click();
                                self.handle_action(action);
                            } else {
                                self.mouse_dragging = true;
                                self.last_drag_pos =
                                    Some((self.ui_state.pointer_x, self.ui_state.pointer_y));
                            }
                        }
                        ElementState::Released => {
                            self.mouse_dragging = false;
                            self.last_drag_pos = None;
                        }
                    }
                    self.request_redraw();
                } else if btn_state == ElementState::Pressed && button == MouseButton::Left {
                    let action = self.ui_state.on_click();
                    self.handle_action(action);
                    self.request_redraw();
                }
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
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    match event.state {
                        ElementState::Pressed => {
                            self.held_keys.insert(code);
                        }
                        ElementState::Released => {
                            self.held_keys.remove(&code);
                        }
                    }
                }

                if event.state == ElementState::Pressed {
                    let mut dirty = false;
                    match &event.logical_key {
                        Key::Named(NamedKey::Tab)
                            if self.ui_state.screen != Screen::ChunkPreview =>
                        {
                            self.ui_state.focus_next(self.modifiers.shift_key());
                            dirty = true;
                        }
                        Key::Named(NamedKey::Enter)
                            if self.ui_state.screen != Screen::ChunkPreview =>
                        {
                            let action = self.ui_state.activate_focused();
                            self.handle_action(action);
                            dirty = true;
                        }
                        Key::Named(NamedKey::Space)
                            if self.ui_state.screen != Screen::ChunkPreview
                                && !self.ui_state.search_focused =>
                        {
                            let action = self.ui_state.activate_focused();
                            self.handle_action(action);
                            dirty = true;
                        }
                        Key::Named(NamedKey::Escape) => {
                            self.ui_state.on_escape();
                            self.held_keys.clear();
                            self.mouse_dragging = false;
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
                    if dirty || self.ui_state.screen == Screen::ChunkPreview {
                        self.request_redraw();
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let in_preview = self.ui_state.screen == Screen::ChunkPreview;
                if in_preview {
                    self.update_camera_and_stats();
                }

                let (Some(window), Some(renderer)) = (&self.window, &mut self.renderer) else {
                    return;
                };
                let scale = window.scale_factor() as f32;
                let phys = window.inner_size();
                if phys.width == 0 || phys.height == 0 {
                    return;
                }
                let logical_w = phys.width as f32 / scale.max(1.0);
                let logical_h = phys.height as f32 / scale.max(1.0);

                build_frame(
                    &mut self.ui_state,
                    logical_w,
                    logical_h,
                    &mut self.draw_list,
                );
                let camera_ref = in_preview.then_some(&self.camera);
                if let Err(err) = renderer.render_with_world(
                    &self.draw_list,
                    logical_w,
                    logical_h,
                    scale,
                    camera_ref,
                ) {
                    tracing::warn!(%err, "frame render failed");
                }

                if in_preview {
                    window.request_redraw();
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
