//! Native Toco Client executable (`toco.exe`).
//!
//! Launches a single native `winit` + `wgpu` window hosting the integrated Toco interface
//! (Login, Onboarding, Home, Mods, Profiles, Settings), the Phase 1 3D chunk viewer,
//! and the Phase 3 online-mode 1.8.9 world renderer with a 20 TPS deterministic simulation loop.
//! All network, auth, keyring, and disk operations run strictly on the dedicated background runtime.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use thiserror::Error;
use toco_account::{
    ActiveSession, AuthError, AuthState, MicrosoftAuthConfig, MicrosoftAuthenticator,
    OsKeyringVault, open_system_browser,
};
use toco_assets::{
    BlockTextureArray, DownloadConfig, TARGET_MINECRAFT_VERSION, check_local_1_8_9_integrity,
    decode_brand_icon, default_game_dir, ensure_1_8_9_assets, load_block_texture_array,
};
use toco_audio::AudioConfig;
use toco_mods::default_mod_catalog;
use toco_net::{
    DEFAULT_MINECRAFT_PORT, OnlineCredentials, PlaySession, SessionEvent, SessionInfo, ping_server,
};
use toco_protocol::PlayServerbound;
use toco_render::{FreeCamera, RenderError, UiDrawList, UiRenderer};
use toco_sim::{PlayerSim, TICK_DURATION_MS, TICKS_PER_SECOND, TickInput};
use toco_social::{DISCORD_APP_NAME, MockProvider, MusicProvider};
use toco_ui::theme::{
    DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH,
};
use toco_ui::{
    AccountUiState, AssetSyncUiState, AuthFailReason, FrameLimitMode, Screen, TocoAppState,
    UiAction, build_frame,
};
use toco_update::SemVer;
use toco_world::{BlockState, WorldMap, target_protocol};
use tokio::sync::mpsc;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey};
use winit::window::{Icon, Window, WindowAttributes, WindowId};

/// Maximum simulation ticks processed in a single frame to avoid spiral of death (section 3.4).
const MAX_TICKS_PER_FRAME: u32 = 10;
/// Maximum dirty 16x16x16 chunk sections meshed and uploaded per frame (section 6.2).
const MAX_SECTIONS_PER_FRAME: usize = 8;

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
    AuthCompleted(Result<Box<ActiveSession>, AuthError>),
    AuthRestored(Option<Box<ActiveSession>>),
    NetConnected {
        info: Box<SessionInfo>,
        tx: mpsc::Sender<PlayServerbound>,
    },
    NetEvent(Box<SessionEvent>),
    NetDisconnected(String),
}

struct LiveWorldState {
    info: SessionInfo,
    world: WorldMap,
    player: PlayerSim,
    tx: mpsc::Sender<PlayServerbound>,
    tick_accumulator: Duration,
    look_yaw: f32,
    look_pitch: f32,
    has_spawn_pos: bool,
}

struct TocoApplication {
    window: Option<Arc<Window>>,
    renderer: Option<UiRenderer>,
    ui_state: TocoAppState,
    draw_list: UiDrawList,
    modifiers: ModifiersState,
    auth: AuthState,
    active_session: Option<ActiveSession>,
    live_world: Option<LiveWorldState>,
    net_task: Option<tokio::task::JoinHandle<()>>,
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
            active_session: None,
            live_world: None,
            net_task: None,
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

    fn start_vault_restore(&self) {
        let proxy = self.event_proxy.clone();
        self.services_rt.spawn(async move {
            let cfg = MicrosoftAuthConfig::from_env();
            if cfg.client_id.is_empty() {
                return;
            }
            let Ok(auth) = MicrosoftAuthenticator::new(cfg) else {
                return;
            };
            let vault = OsKeyringVault::new();
            match auth.restore_from_vault(&vault).await {
                Ok(Some(session)) => {
                    let _ = proxy.send_event(UserEvent::AuthRestored(Some(Box::new(session))));
                }
                Ok(None) => {}
                Err(err) => {
                    tracing::info!(%err, "stored refresh token could not be silently renewed");
                }
            }
        });
    }

    fn start_microsoft_login(&mut self) {
        self.auth = AuthState::WaitingBrowser;
        let proxy = self.event_proxy.clone();
        self.services_rt.spawn(async move {
            let cfg = MicrosoftAuthConfig::from_env();
            let auth = match MicrosoftAuthenticator::new(cfg) {
                Ok(a) => a,
                Err(err) => {
                    let _ = proxy.send_event(UserEvent::AuthCompleted(Err(err)));
                    return;
                }
            };
            let pending = match auth.begin_browser_pkce().await {
                Ok(p) => p,
                Err(err) => {
                    let _ = proxy.send_event(UserEvent::AuthCompleted(Err(err)));
                    return;
                }
            };
            if let Err(err) = open_system_browser(&pending.authorize_url) {
                let _ = proxy.send_event(UserEvent::AuthCompleted(Err(err)));
                return;
            }
            let vault = OsKeyringVault::new();
            let result = auth
                .finish_browser_pkce(pending, &vault, Duration::from_secs(180))
                .await
                .map(Box::new);
            let _ = proxy.send_event(UserEvent::AuthCompleted(result));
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

    /// Starts a verified online-mode 1.8.9 connection on the dedicated background runtime.
    fn connect_verified_server(&mut self, address: String) {
        let creds = {
            let Some(session) = &self.active_session else {
                self.ui_state.screen = Screen::Login;
                return;
            };
            if !session.account.owns_minecraft_java {
                self.ui_state.screen = Screen::Login;
                return;
            }
            OnlineCredentials::new(
                session.account.username.clone(),
                session.undashed_uuid(),
                session.access_token().expose_secret().to_string(),
            )
        };
        self.disconnect_server();
        let proxy = self.event_proxy.clone();
        self.ui_state.status_banner = Some(format!("Conectando a {address}..."));

        let handle = self.services_rt.spawn(async move {
            let mut play = match PlaySession::connect_online(
                &address,
                &creds,
                Duration::from_secs(10),
            )
            .await
            {
                Ok(p) => p,
                Err(err) => {
                    let _ = proxy.send_event(UserEvent::NetDisconnected(err.to_string()));
                    return;
                }
            };

            let (tx, mut rx) = mpsc::channel::<PlayServerbound>(256);
            let _ = proxy.send_event(UserEvent::NetConnected {
                info: Box::new(play.info().clone()),
                tx,
            });

            loop {
                tokio::select! {
                    maybe_out = rx.recv() => {
                        let Some(pkt) = maybe_out else {
                            break;
                        };
                        if let Err(err) = play.send_packet(&pkt).await {
                            let _ = proxy.send_event(UserEvent::NetDisconnected(err.to_string()));
                            break;
                        }
                    }
                    incoming = play.poll_next(Duration::from_secs(30)) => {
                        match incoming {
                            Ok(SessionEvent::Disconnected(reason)) => {
                                let _ = proxy.send_event(UserEvent::NetDisconnected(reason.to_plain_text()));
                                break;
                            }
                            Ok(ev) => {
                                if proxy.send_event(UserEvent::NetEvent(Box::new(ev))).is_err() {
                                    break;
                                }
                            }
                            Err(err) => {
                                let _ = proxy.send_event(UserEvent::NetDisconnected(err.to_string()));
                                break;
                            }
                        }
                    }
                }
            }
        });
        self.net_task = Some(handle);
    }

    fn disconnect_server(&mut self) {
        if let Some(handle) = self.net_task.take() {
            handle.abort();
        }
        self.live_world = None;
        self.held_keys.clear();
        self.mouse_dragging = false;
        self.last_drag_pos = None;
        if let Some(renderer) = &mut self.renderer {
            renderer.restore_preview_chunk();
        }
        if self.ui_state.screen == Screen::InWorld {
            self.ui_state.screen = Screen::Home;
        }
    }

    fn handle_action(&mut self, action: UiAction) {
        match action {
            UiAction::None => {}
            UiAction::BeginMicrosoftLogin => {
                self.start_microsoft_login();
            }
            UiAction::RequestPlay => {
                if self.auth.can_play()
                    && let Some(first) = self.ui_state.recent_servers.first()
                {
                    let addr = first.address.clone();
                    self.connect_verified_server(addr);
                }
            }
            UiAction::RequestJoinServer(addr) => {
                if self.auth.can_play() {
                    self.connect_verified_server(addr);
                }
            }
            UiAction::DisconnectServer => {
                self.disconnect_server();
            }
            UiAction::DownloadGameAssets => {
                self.start_assets_download();
            }
        }

        if let Some(renderer) = &mut self.renderer {
            renderer.set_vsync(self.ui_state.settings.frame_limit == FrameLimitMode::Vsync);
        }
        if self.ui_state.screen == Screen::ChunkPreview
            && let Some(renderer) = &mut self.renderer
        {
            if renderer.world_section_count() == 0 {
                renderer.restore_preview_chunk();
            }
            if self.ui_state.assets_status == AssetSyncUiState::Ready
                && !renderer.world_loaded_from_jar()
            {
                self.spawn_jar_texture_load();
            }
        }
    }

    fn apply_net_event(&mut self, ev: SessionEvent) {
        let Some(live) = &mut self.live_world else {
            return;
        };
        let has_sky = live.info.dimension == 0;
        match ev {
            SessionEvent::PositionConfirmed(pos) => {
                live.player
                    .apply_server_teleport(pos.x, pos.y, pos.z, pos.yaw, pos.pitch);
                live.look_yaw = pos.yaw;
                live.look_pitch = pos.pitch;
                live.has_spawn_pos = true;
            }
            SessionEvent::EntityVelocity {
                entity_id,
                vx,
                vy,
                vz,
            } if entity_id == live.info.entity_id => {
                live.player.apply_velocity(vx, vy, vz);
            }
            SessionEvent::ChunkData {
                chunk_x,
                chunk_z,
                ground_up_continuous,
                primary_bit_mask,
                data,
            } => {
                let _ = live.world.apply_chunk_data(
                    chunk_x,
                    chunk_z,
                    ground_up_continuous,
                    primary_bit_mask,
                    has_sky,
                    &data,
                );
            }
            SessionEvent::MapChunkBulk {
                sky_light_sent,
                columns,
            } => {
                let _ = live.world.apply_map_chunk_bulk(sky_light_sent, &columns);
            }
            SessionEvent::BlockChange {
                location,
                block_state,
            } => {
                live.world.set_block(
                    location.x,
                    location.y,
                    location.z,
                    BlockState(block_state as u16),
                );
            }
            SessionEvent::MultiBlockChange {
                chunk_x,
                chunk_z,
                records,
            } => {
                live.world
                    .apply_multi_block_change(chunk_x, chunk_z, &records);
            }
            _ => {}
        }
    }

    fn step_in_world_frame(&mut self) {
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_frame_time)
            .min(Duration::from_millis(250));
        self.last_frame_time = now;

        // Keyboard turn fallback when not dragging mouse
        let turn_deg = 120.0 * dt.as_secs_f32();
        if let Some(live) = &mut self.live_world {
            if self.held_keys.contains(&KeyCode::ArrowLeft) {
                live.look_yaw -= turn_deg;
            }
            if self.held_keys.contains(&KeyCode::ArrowRight) {
                live.look_yaw += turn_deg;
            }
            if self.held_keys.contains(&KeyCode::ArrowUp) {
                live.look_pitch = (live.look_pitch - turn_deg).clamp(-89.0, 89.0);
            }
            if self.held_keys.contains(&KeyCode::ArrowDown) {
                live.look_pitch = (live.look_pitch + turn_deg).clamp(-89.0, 89.0);
            }

            // Section 3.4 fixed 20 TPS simulation accumulator (capped at 10 ticks/frame)
            if live.has_spawn_pos {
                live.tick_accumulator += dt;
                let tick_step = Duration::from_millis(TICK_DURATION_MS);
                let mut ticks_run = 0;

                while live.tick_accumulator >= tick_step && ticks_run < MAX_TICKS_PER_FRAME {
                    let input = TickInput {
                        forward: self.held_keys.contains(&KeyCode::KeyW),
                        backward: self.held_keys.contains(&KeyCode::KeyS),
                        left: self.held_keys.contains(&KeyCode::KeyA),
                        right: self.held_keys.contains(&KeyCode::KeyD),
                        jump: self.held_keys.contains(&KeyCode::Space),
                        sneak: self.held_keys.contains(&KeyCode::ShiftLeft)
                            || self.held_keys.contains(&KeyCode::ShiftRight),
                        sprint: self.held_keys.contains(&KeyCode::ControlLeft)
                            || self.held_keys.contains(&KeyCode::ControlRight),
                        yaw: live.look_yaw,
                        pitch: live.look_pitch,
                    };
                    live.player.step_tick(&live.world, input);
                    for pkt in live.player.build_tick_packets() {
                        let _ = live.tx.try_send(pkt);
                    }
                    live.tick_accumulator -= tick_step;
                    ticks_run += 1;
                }
                if ticks_run == MAX_TICKS_PER_FRAME {
                    live.tick_accumulator = Duration::ZERO;
                }

                let alpha =
                    live.tick_accumulator.as_secs_f64() / (TICK_DURATION_MS as f64 / 1000.0);
                let eye = live.player.interpolated_eye_pos(alpha);
                self.camera.set_from_minecraft_pose(
                    eye[0],
                    eye[1],
                    eye[2],
                    live.look_yaw,
                    live.look_pitch,
                );
            }

            // Bounded per-frame dirty chunk meshing & GPU upload (zero frame spikes)
            if let Some(renderer) = &mut self.renderer {
                let dirty = live.world.take_dirty_sections(MAX_SECTIONS_PER_FRAME);
                for sec_pos in dirty {
                    let mesh = live.world.mesh_section_world(sec_pos);
                    renderer.upload_world_section(sec_pos, &mesh);
                }
            }
        }

        self.update_fps_counter(now);
        if let (Some(renderer), Some(live)) = (&self.renderer, &self.live_world) {
            self.ui_state.preview_stats = format!(
                "{} FPS · {} chunks ({} sec) · {} faces · ({:.2}, {:.2}, {:.2})",
                self.fps_display,
                live.world.chunk_count(),
                renderer.world_section_count(),
                renderer.world_face_count(),
                live.player.x,
                live.player.y,
                live.player.z
            );
        }
    }

    fn update_fps_counter(&mut self, now: Instant) {
        self.fps_counter += 1;
        if now.duration_since(self.fps_timer).as_secs_f32() >= 0.5 {
            let secs = now.duration_since(self.fps_timer).as_secs_f32().max(0.001);
            self.fps_display = (self.fps_counter as f32 / secs).round() as u32;
            self.fps_counter = 0;
            self.fps_timer = now;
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

        self.update_fps_counter(now);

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

fn map_auth_error(err: &AuthError) -> AuthFailReason {
    match err {
        AuthError::MissingEntitlement => AuthFailReason::MissingEntitlement,
        AuthError::MissingXboxProfile => AuthFailReason::MissingXboxProfile,
        AuthError::ChildAccountNoFamily => AuthFailReason::ChildAccountNoFamily,
        AuthError::Offline => AuthFailReason::Offline,
        AuthError::AppApprovalPending => AuthFailReason::AppApprovalPending,
        AuthError::ClientIdNotConfigured => AuthFailReason::ClientIdNotConfigured,
        AuthError::Cancelled => AuthFailReason::Cancelled,
        AuthError::TimedOut => AuthFailReason::TimedOut,
        AuthError::LocalCallbackFailed(_)
        | AuthError::VaultFailed(_)
        | AuthError::Crypto(_)
        | AuthError::Protocol(_) => AuthFailReason::ServiceError,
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
        self.start_vault_restore();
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
            UserEvent::AuthCompleted(Ok(session)) | UserEvent::AuthRestored(Some(session)) => {
                let acc = session.account.clone();
                tracing::info!(username = %acc.username, "verified Microsoft/Minecraft account signed in");
                self.ui_state.account = AccountUiState::SignedIn {
                    username: acc.username.clone(),
                    owns_minecraft_java: acc.owns_minecraft_java,
                };
                self.auth = AuthState::SignedIn(acc);
                self.active_session = Some(*session);
                if self.ui_state.screen == Screen::Login {
                    self.ui_state.screen = Screen::Home;
                }
                self.request_redraw();
            }
            UserEvent::AuthRestored(None) => {}
            UserEvent::AuthCompleted(Err(err)) => {
                tracing::warn!(%err, "Microsoft sign-in did not complete");
                let reason = map_auth_error(&err);
                self.auth = AuthState::Failed(err);
                self.ui_state.account = AccountUiState::Error(reason);
                self.request_redraw();
            }
            UserEvent::NetConnected { info, tx } => {
                tracing::info!(
                    entity_id = info.entity_id,
                    dimension = info.dimension,
                    "connected to verified 1.8.9 server"
                );
                if let Some(renderer) = &mut self.renderer {
                    renderer.clear_world_sections();
                    if self.ui_state.assets_status == AssetSyncUiState::Ready
                        && !renderer.world_loaded_from_jar()
                    {
                        self.spawn_jar_texture_load();
                    }
                }
                let entity_id = info.entity_id;
                self.live_world = Some(LiveWorldState {
                    info: *info,
                    world: WorldMap::new(),
                    player: PlayerSim::spawn(entity_id, 0.5, 64.0, 0.5, 0.0, 0.0),
                    tx,
                    tick_accumulator: Duration::ZERO,
                    look_yaw: 0.0,
                    look_pitch: 0.0,
                    has_spawn_pos: false,
                });
                self.ui_state.status_banner = None;
                self.ui_state.screen = Screen::InWorld;
                self.last_frame_time = Instant::now();
                self.request_redraw();
            }
            UserEvent::NetEvent(ev) => {
                self.apply_net_event(*ev);
                self.request_redraw();
            }
            UserEvent::NetDisconnected(reason) => {
                tracing::info!(%reason, "disconnected from server");
                self.disconnect_server();
                self.ui_state.status_banner = Some(reason);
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
        let in_3d = matches!(self.ui_state.screen, Screen::ChunkPreview | Screen::InWorld);
        match event {
            WindowEvent::CloseRequested => {
                self.disconnect_server();
                event_loop.exit();
            }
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

                if in_3d && self.mouse_dragging {
                    if let Some((px, py)) = self.last_drag_pos {
                        let dx = lx - px;
                        let dy = ly - py;
                        if self.ui_state.screen == Screen::InWorld {
                            if let Some(live) = &mut self.live_world {
                                live.look_yaw += dx * 0.22;
                                live.look_pitch = (live.look_pitch + dy * 0.22).clamp(-89.0, 89.0);
                            }
                        } else {
                            self.camera.rotate(dx * 0.0055, -dy * 0.0055);
                        }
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
                if in_3d && matches!(button, MouseButton::Left | MouseButton::Right) {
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
                        Key::Named(NamedKey::Tab) if !in_3d => {
                            self.ui_state.focus_next(self.modifiers.shift_key());
                            dirty = true;
                        }
                        Key::Named(NamedKey::Enter) if !in_3d => {
                            let action = self.ui_state.activate_focused();
                            self.handle_action(action);
                            dirty = true;
                        }
                        Key::Named(NamedKey::Space) if !in_3d && !self.ui_state.search_focused => {
                            let action = self.ui_state.activate_focused();
                            self.handle_action(action);
                            dirty = true;
                        }
                        Key::Named(NamedKey::Escape) => {
                            if self.ui_state.screen == Screen::InWorld {
                                self.disconnect_server();
                            } else {
                                self.ui_state.on_escape();
                            }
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
                    if dirty || in_3d {
                        self.request_redraw();
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                match self.ui_state.screen {
                    Screen::ChunkPreview => self.update_camera_and_stats(),
                    Screen::InWorld => self.step_in_world_frame(),
                    _ => {}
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
                let camera_ref = in_3d.then_some(&self.camera);
                if let Err(err) = renderer.render_with_world(
                    &self.draw_list,
                    logical_w,
                    logical_h,
                    scale,
                    camera_ref,
                ) {
                    tracing::warn!(%err, "frame render failed");
                }

                if in_3d {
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
