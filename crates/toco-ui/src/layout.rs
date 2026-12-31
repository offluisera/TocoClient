//! Responsive native UI layout engine emitting `toco_render::primitives::UiDrawList`.
//!
//! Strictly implements `docs/briefing-design-toco.md` and section 8 of `docs/PLANO_TOCO_NATIVO.md`:
//! - Dark surfaces separated by color and 1px hairline borders, never neon glow
//! - Exactly one filled orange (`#FF8A1F`) primary action button per screen, with `#0E1116` text
//! - 2px blue (`#3DB8FF`) keyboard focus outlines
//! - Responsive sidebar collapsing from 200px to 64px below 1040px

use toco_render::primitives::{
    Color, FontRole, FontWeight, MascotPose, Rect, SpriteId, TextAlign, UiDrawList,
};

use crate::app::TocoAppState;
use crate::i18n::{Locale, OFFICIAL_DISCLAIMER, TextKey, t};
use crate::model::{
    AccountUiState, AssetSyncUiState, AuthFailReason, ControlId, FrameLimitMode, HitRegion,
    ModFilter, ModKit, Screen, ServerRestriction,
};
use crate::theme::{
    ACCENT, BG, BORDER, COMPACT_SIDEBAR_BREAKPOINT, DANGER, FOCUS_RING_WIDTH, ON_PRIMARY, PRIMARY,
    PRIMARY_HOVER, RADIUS_CARD, RADIUS_CONTROL, RADIUS_PANEL, SIDEBAR_COMPACT_WIDTH,
    SIDEBAR_EXPANDED_WIDTH, SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XL, SUCCESS, SURFACE,
    SURFACE_HOVER, SURFACE_SUBTLE, TEXT, TEXT_MUTED, WARNING,
};

/// Rebuilds the complete frame draw list and interactive hit regions for `(width, height)`.
pub fn build_frame(state: &mut TocoAppState, width: f32, height: f32, draw: &mut UiDrawList) {
    draw.clear();
    state.hit_regions.clear();

    let viewport = Rect::new(0.0, 0.0, width.max(320.0), height.max(320.0));
    if matches!(state.screen, Screen::ChunkPreview | Screen::InWorld) {
        build_chunk_preview_hud(state, viewport, draw);
        return;
    }

    draw.push_rect(viewport, 0.0, BG);

    match state.screen {
        Screen::Login => build_login_screen(state, viewport, draw),
        Screen::Onboarding { step } => build_onboarding_screen(state, step, viewport, draw),
        Screen::Home | Screen::Mods | Screen::Profiles | Screen::Settings => {
            build_shell(state, viewport, draw);
        }
        Screen::ChunkPreview | Screen::InWorld => {}
    }
}

fn build_chunk_preview_hud(state: &mut TocoAppState, viewport: Rect, draw: &mut UiDrawList) {
    let locale = state.locale;
    let in_world = state.screen == Screen::InWorld;
    let hud_w = (viewport.w - 220.0).clamp(320.0, 620.0);
    let hud_rect = Rect::new(16.0, 16.0, hud_w, 84.0);
    draw.push_bordered_rect(hud_rect, RADIUS_CARD, BG.with_alpha(0.76), 1.0, BORDER);

    draw.push_text(
        Rect::new(
            hud_rect.x + 14.0,
            hud_rect.y + 10.0,
            hud_rect.w - 28.0,
            22.0,
        ),
        t(
            locale,
            if in_world {
                TextKey::InWorldTitle
            } else {
                TextKey::ChunkPreviewTitle
            },
        ),
        14.0,
        TEXT,
        FontRole::Heading,
        FontWeight::SemiBold,
        TextAlign::Left,
    );
    let stats = if state.preview_stats.is_empty() {
        "16x16x16 · Smooth AO · Texture2DArray Mipmaps".to_string()
    } else {
        state.preview_stats.clone()
    };
    draw.push_text(
        Rect::new(
            hud_rect.x + 14.0,
            hud_rect.y + 34.0,
            hud_rect.w - 28.0,
            20.0,
        ),
        stats,
        12.0,
        ACCENT,
        FontRole::Mono,
        FontWeight::Medium,
        TextAlign::Left,
    );
    draw.push_text(
        Rect::new(
            hud_rect.x + 14.0,
            hud_rect.y + 56.0,
            hud_rect.w - 28.0,
            20.0,
        ),
        t(
            locale,
            if in_world {
                TextKey::InWorldControls
            } else {
                TextKey::ChunkPreviewControls
            },
        ),
        11.0,
        TEXT_MUTED,
        FontRole::Ui,
        FontWeight::Regular,
        TextAlign::Left,
    );

    draw_secondary_button(
        state,
        draw,
        ControlId::ChunkPreviewBack,
        Rect::new(viewport.w - 168.0, 16.0, 152.0, 36.0),
        t(
            locale,
            if in_world {
                TextKey::InWorldDisconnectBtn
            } else {
                TextKey::ChunkPreviewBackBtn
            },
        ),
        Some(PRIMARY),
    );

    // Subtle crisp center crosshair
    let cx = (viewport.w * 0.5).round();
    let cy = (viewport.h * 0.5).round();
    draw.push_rect(
        Rect::new(cx - 7.0, cy - 1.0, 14.0, 2.0),
        0.0,
        TEXT.with_alpha(0.85),
    );
    draw.push_rect(
        Rect::new(cx - 1.0, cy - 7.0, 2.0, 14.0),
        0.0,
        TEXT.with_alpha(0.85),
    );
}

fn register_hit(state: &mut TocoAppState, id: ControlId, rect: Rect) {
    state.hit_regions.push(HitRegion { id, rect });
}

fn is_hovered(state: &TocoAppState, id: &ControlId) -> bool {
    state.hovered.as_ref() == Some(id)
}

fn is_focused(state: &TocoAppState, id: &ControlId) -> bool {
    state.focused.as_ref() == Some(id)
}

fn draw_focus_ring(draw: &mut UiDrawList, rect: Rect, radius: f32, focused: bool) {
    if focused {
        let outer = Rect::new(rect.x - 2.0, rect.y - 2.0, rect.w + 4.0, rect.h + 4.0);
        draw.push_bordered_rect(
            outer,
            radius + 2.0,
            Color::from_rgba8(0, 0, 0, 0),
            FOCUS_RING_WIDTH,
            ACCENT,
        );
    }
}

fn draw_primary_button(
    state: &mut TocoAppState,
    draw: &mut UiDrawList,
    id: ControlId,
    rect: Rect,
    label: &str,
    font_size: f32,
) {
    let hovered = is_hovered(state, &id);
    let focused = is_focused(state, &id);
    let fill = if hovered { PRIMARY_HOVER } else { PRIMARY };
    draw.push_rect(rect, RADIUS_CONTROL, fill);
    draw_focus_ring(draw, rect, RADIUS_CONTROL, focused);
    draw.push_text(
        rect,
        label,
        font_size,
        ON_PRIMARY,
        FontRole::Heading,
        FontWeight::SemiBold,
        TextAlign::Center,
    );
    register_hit(state, id, rect);
}

fn draw_secondary_button(
    state: &mut TocoAppState,
    draw: &mut UiDrawList,
    id: ControlId,
    rect: Rect,
    label: &str,
    accent_color: Option<Color>,
) {
    let hovered = is_hovered(state, &id);
    let focused = is_focused(state, &id);
    let fill = if hovered { SURFACE_HOVER } else { SURFACE };
    let border = accent_color.unwrap_or(BORDER);
    let text_color = accent_color.unwrap_or(TEXT);
    draw.push_bordered_rect(rect, RADIUS_CONTROL, fill, 1.0, border);
    draw_focus_ring(draw, rect, RADIUS_CONTROL, focused);
    draw.push_text(
        rect,
        label,
        13.0,
        text_color,
        FontRole::Ui,
        FontWeight::Medium,
        TextAlign::Center,
    );
    register_hit(state, id, rect);
}

fn draw_toggle_switch(
    state: &mut TocoAppState,
    draw: &mut UiDrawList,
    id: ControlId,
    rect: Rect,
    enabled: bool,
) {
    let hovered = is_hovered(state, &id);
    let focused = is_focused(state, &id);
    let track_fill = if enabled {
        if hovered { PRIMARY_HOVER } else { PRIMARY }
    } else if hovered {
        SURFACE_HOVER
    } else {
        SURFACE_SUBTLE
    };
    let track_border = if enabled { PRIMARY } else { BORDER };

    draw.push_bordered_rect(rect, rect.h * 0.5, track_fill, 1.0, track_border);
    draw_focus_ring(draw, rect, rect.h * 0.5, focused);

    let knob_size = (rect.h - 6.0).max(8.0);
    let knob_x = if enabled {
        rect.x + rect.w - knob_size - 3.0
    } else {
        rect.x + 3.0
    };
    let knob_color = if enabled { ON_PRIMARY } else { TEXT_MUTED };
    draw.push_rect(
        Rect::new(knob_x, rect.y + 3.0, knob_size, knob_size),
        knob_size * 0.5,
        knob_color,
    );
    register_hit(state, id, rect);
}

fn build_login_screen(state: &mut TocoAppState, viewport: Rect, draw: &mut UiDrawList) {
    let locale = state.locale;
    let card_w = (viewport.w - 64.0).min(860.0);
    let card_h = (viewport.h - 96.0).min(480.0);
    let card = Rect::new(
        (viewport.w - card_w) * 0.5,
        (viewport.h - card_h) * 0.5 - 12.0,
        card_w,
        card_h,
    );

    draw.push_bordered_rect(card, RADIUS_PANEL, SURFACE, 1.0, BORDER);

    // Left hero column with subtle recessed panel + Toco mascot
    let left_w = (card.w * 0.42).max(260.0);
    let left_panel = Rect::new(card.x + 16.0, card.y + 16.0, left_w - 16.0, card.h - 32.0);
    draw.push_bordered_rect(left_panel, RADIUS_CARD, SURFACE_SUBTLE, 1.0, BORDER);

    // Brand mark inside left column
    draw.push_sprite(
        Rect::new(left_panel.x + 20.0, left_panel.y + 20.0, 32.0, 32.0),
        SpriteId::BrandIcon,
        1.0,
    );
    draw.push_text(
        Rect::new(left_panel.x + 62.0, left_panel.y + 24.0, 180.0, 24.0),
        t(locale, TextKey::AppTitle),
        16.0,
        TEXT,
        FontRole::Heading,
        FontWeight::SemiBold,
        TextAlign::Left,
    );

    let pose = match &state.account {
        AccountUiState::WaitingBrowser => MascotPose::Running,
        AccountUiState::Error(_) => MascotPose::Confused,
        AccountUiState::SignedIn { .. } => MascotPose::Celebrating,
        AccountUiState::SignedOut => MascotPose::Idle,
    };
    let mascot_size = 216.0_f32.min(left_panel.w - 32.0).min(left_panel.h - 110.0);
    draw.push_sprite(
        Rect::new(
            left_panel.x + (left_panel.w - mascot_size) * 0.5,
            left_panel.y + (left_panel.h - mascot_size) * 0.5 + 16.0,
            mascot_size,
            mascot_size,
        ),
        SpriteId::Mascot(pose),
        1.0,
    );

    // Right action column
    let rx = card.x + left_w + 32.0;
    let rw = (card.x + card.w - rx - 32.0).max(260.0);
    let mut y = card.y + 44.0;

    // Edition pill
    draw.push_bordered_rect(
        Rect::new(rx, y, 224.0, 28.0),
        RADIUS_CONTROL,
        SURFACE_SUBTLE,
        1.0,
        BORDER,
    );
    draw.push_text(
        Rect::new(rx + 12.0, y + 6.0, 200.0, 18.0),
        t(locale, TextKey::EditionBadge),
        12.0,
        ACCENT,
        FontRole::Mono,
        FontWeight::Medium,
        TextAlign::Left,
    );
    y += 44.0;

    draw.push_text(
        Rect::new(rx, y, rw, 38.0),
        t(locale, TextKey::LoginHeading),
        28.0,
        TEXT,
        FontRole::Heading,
        FontWeight::SemiBold,
        TextAlign::Left,
    );
    y += 44.0;

    draw.push_text(
        Rect::new(rx, y, rw, 44.0),
        t(locale, TextKey::LoginSubtitle),
        14.0,
        TEXT_MUTED,
        FontRole::Ui,
        FontWeight::Regular,
        TextAlign::Left,
    );
    y += 58.0;

    // Single orange primary button
    draw_primary_button(
        state,
        draw,
        ControlId::LoginMicrosoft,
        Rect::new(rx, y, rw, 48.0),
        t(locale, TextKey::LoginMicrosoftCta),
        15.0,
    );
    y += 60.0;

    // Secondary actions: explore settings/mods or open onboarding
    let half_w = (rw - SPACE_MD) * 0.5;
    draw_secondary_button(
        state,
        draw,
        ControlId::LoginExplore,
        Rect::new(rx, y, rw, 38.0),
        t(locale, TextKey::LoginExploreCta),
        None,
    );
    y += 48.0;

    draw_secondary_button(
        state,
        draw,
        ControlId::LoginOpenOnboarding,
        Rect::new(rx, y, half_w, 34.0),
        t(locale, TextKey::OnboardingTitle),
        Some(ACCENT),
    );
    draw_secondary_button(
        state,
        draw,
        ControlId::SettingLanguage,
        Rect::new(rx + half_w + SPACE_MD, y, half_w, 34.0),
        locale.label(),
        None,
    );
    y += 48.0;

    // Status or error banner
    let (banner_color, banner_text) = match &state.account {
        AccountUiState::WaitingBrowser => (ACCENT, t(locale, TextKey::LoginWaitingBrowser)),
        AccountUiState::Error(reason) => (
            DANGER,
            match reason {
                AuthFailReason::MissingEntitlement => t(locale, TextKey::LoginErrMissingGame),
                AuthFailReason::MissingXboxProfile => t(locale, TextKey::LoginErrNoXbox),
                AuthFailReason::ChildAccountNoFamily => t(locale, TextKey::LoginErrChildAccount),
                AuthFailReason::Offline => t(locale, TextKey::LoginErrOffline),
                AuthFailReason::AppApprovalPending => t(locale, TextKey::LoginErrApprovalPending),
                AuthFailReason::ClientIdNotConfigured => {
                    t(locale, TextKey::LoginErrClientIdMissing)
                }
                AuthFailReason::Cancelled => t(locale, TextKey::LoginErrCancelled),
                AuthFailReason::TimedOut => t(locale, TextKey::LoginErrTimedOut),
                AuthFailReason::ServiceError => t(locale, TextKey::LoginErrService),
            },
        ),
        _ => (TEXT_MUTED, t(locale, TextKey::LoginDemoNotice)),
    };

    let banner_rect = Rect::new(rx, y, rw, 60.0);
    draw.push_bordered_rect(
        banner_rect,
        RADIUS_CONTROL,
        SURFACE_SUBTLE,
        1.0,
        if matches!(state.account, AccountUiState::Error(_)) {
            DANGER
        } else {
            BORDER
        },
    );
    draw.push_text(
        banner_rect.inset(10.0),
        banner_text,
        12.0,
        banner_color,
        FontRole::Ui,
        FontWeight::Regular,
        TextAlign::Left,
    );

    // Mandatory disclaimer footer
    draw.push_text(
        Rect::new(24.0, viewport.h - 32.0, viewport.w - 48.0, 20.0),
        OFFICIAL_DISCLAIMER,
        11.0,
        TEXT_MUTED,
        FontRole::Mono,
        FontWeight::Regular,
        TextAlign::Center,
    );
}

fn build_onboarding_screen(
    state: &mut TocoAppState,
    step: u8,
    viewport: Rect,
    draw: &mut UiDrawList,
) {
    let locale = state.locale;
    let card_w = (viewport.w - 64.0).min(780.0);
    let card_h = (viewport.h - 96.0).min(460.0);
    let card = Rect::new(
        (viewport.w - card_w) * 0.5,
        (viewport.h - card_h) * 0.5,
        card_w,
        card_h,
    );
    draw.push_bordered_rect(card, RADIUS_PANEL, SURFACE, 1.0, BORDER);

    // Step indicator strip
    let steps = [
        t(locale, TextKey::OnboardingStepAccount),
        t(locale, TextKey::OnboardingStepKit),
        t(locale, TextKey::OnboardingStepSocial),
    ];
    let step_w = (card.w - 64.0 - 24.0) / 3.0;
    for (i, label) in steps.iter().enumerate() {
        let active = i as u8 == step;
        let done = (i as u8) < step;
        let rect = Rect::new(
            card.x + 32.0 + (step_w + 12.0) * i as f32,
            card.y + 24.0,
            step_w,
            32.0,
        );
        let border = if active {
            PRIMARY
        } else if done {
            SUCCESS
        } else {
            BORDER
        };
        draw.push_bordered_rect(rect, RADIUS_CONTROL, SURFACE_SUBTLE, 1.0, border);
        draw.push_text(
            rect,
            *label,
            12.0,
            if active { TEXT } else { TEXT_MUTED },
            FontRole::Ui,
            FontWeight::Medium,
            TextAlign::Center,
        );
    }

    let body = Rect::new(card.x + 32.0, card.y + 76.0, card.w - 64.0, card.h - 156.0);
    match step {
        0 => {
            draw.push_sprite(
                Rect::new(body.x + body.w - 172.0, body.y + 20.0, 160.0, 160.0),
                SpriteId::Mascot(MascotPose::Idle),
                1.0,
            );
            draw.push_text(
                Rect::new(body.x, body.y + 16.0, body.w - 190.0, 34.0),
                t(locale, TextKey::LoginHeading),
                24.0,
                TEXT,
                FontRole::Heading,
                FontWeight::SemiBold,
                TextAlign::Left,
            );
            draw.push_text(
                Rect::new(body.x, body.y + 58.0, body.w - 190.0, 44.0),
                t(locale, TextKey::LoginSubtitle),
                14.0,
                TEXT_MUTED,
                FontRole::Ui,
                FontWeight::Regular,
                TextAlign::Left,
            );
            draw_secondary_button(
                state,
                draw,
                ControlId::LoginMicrosoft,
                Rect::new(body.x, body.y + 120.0, 260.0, 42.0),
                t(locale, TextKey::LoginMicrosoftCta),
                Some(ACCENT),
            );
        }
        1 => {
            draw.push_text(
                Rect::new(body.x, body.y + 4.0, body.w, 30.0),
                t(locale, TextKey::OnboardingStepKit),
                20.0,
                TEXT,
                FontRole::Heading,
                FontWeight::SemiBold,
                TextAlign::Left,
            );
            let kits = [
                (
                    ModKit::Light,
                    t(locale, TextKey::KitLightTitle),
                    t(locale, TextKey::KitLightDesc),
                ),
                (
                    ModKit::Pvp,
                    t(locale, TextKey::KitPvpTitle),
                    t(locale, TextKey::KitPvpDesc),
                ),
                (
                    ModKit::Full,
                    t(locale, TextKey::KitFullTitle),
                    t(locale, TextKey::KitFullDesc),
                ),
            ];
            let kw = (body.w - 24.0) / 3.0;
            for (i, (kit, title, desc)) in kits.iter().enumerate() {
                let selected = state.selected_kit == *kit;
                let id = ControlId::OnboardingKit(*kit);
                let rect = Rect::new(body.x + (kw + 12.0) * i as f32, body.y + 48.0, kw, 170.0);
                let fill = if is_hovered(state, &id) {
                    SURFACE_HOVER
                } else {
                    SURFACE_SUBTLE
                };
                draw.push_bordered_rect(
                    rect,
                    RADIUS_CARD,
                    fill,
                    if selected { 2.0 } else { 1.0 },
                    if selected { PRIMARY } else { BORDER },
                );
                draw_focus_ring(draw, rect, RADIUS_CARD, is_focused(state, &id));
                draw.push_text(
                    Rect::new(rect.x + 16.0, rect.y + 20.0, rect.w - 32.0, 26.0),
                    *title,
                    18.0,
                    if selected { PRIMARY } else { TEXT },
                    FontRole::Heading,
                    FontWeight::SemiBold,
                    TextAlign::Left,
                );
                draw.push_text(
                    Rect::new(rect.x + 16.0, rect.y + 56.0, rect.w - 32.0, 92.0),
                    *desc,
                    13.0,
                    TEXT_MUTED,
                    FontRole::Ui,
                    FontWeight::Regular,
                    TextAlign::Left,
                );
                register_hit(state, id, rect);
            }
        }
        _ => {
            draw.push_sprite(
                Rect::new(body.x + body.w - 180.0, body.y + 12.0, 172.0, 172.0),
                SpriteId::Mascot(MascotPose::Celebrating),
                1.0,
            );
            draw.push_text(
                Rect::new(body.x, body.y + 20.0, body.w - 196.0, 34.0),
                t(locale, TextKey::OnboardingReadyMessage),
                24.0,
                SUCCESS,
                FontRole::Heading,
                FontWeight::SemiBold,
                TextAlign::Left,
            );
            draw.push_text(
                Rect::new(body.x, body.y + 68.0, body.w - 196.0, 40.0),
                t(locale, TextKey::SettingsDiscordActivity),
                14.0,
                TEXT,
                FontRole::Ui,
                FontWeight::Medium,
                TextAlign::Left,
            );
            draw_toggle_switch(
                state,
                draw,
                ControlId::SettingDiscordActivity,
                Rect::new(body.x + 280.0, body.y + 72.0, 46.0, 24.0),
                state.settings.discord_enabled,
            );
            draw.push_text(
                Rect::new(body.x, body.y + 118.0, body.w - 196.0, 44.0),
                t(locale, TextKey::HomeNewsItem2Meta),
                13.0,
                ACCENT,
                FontRole::Ui,
                FontWeight::Regular,
                TextAlign::Left,
            );
        }
    }

    // Bottom navigation bar
    let footer_y = card.y + card.h - 60.0;
    draw_secondary_button(
        state,
        draw,
        ControlId::OnboardingSkip,
        Rect::new(card.x + 32.0, footer_y, 120.0, 38.0),
        t(locale, TextKey::OnboardingSkip),
        None,
    );
    let next_label = if step < 2 {
        t(locale, TextKey::OnboardingContinue)
    } else {
        t(locale, TextKey::OnboardingFinish)
    };
    draw_primary_button(
        state,
        draw,
        ControlId::OnboardingNext,
        Rect::new(card.x + card.w - 212.0, footer_y, 180.0, 38.0),
        next_label,
        14.0,
    );
}

fn build_shell(state: &mut TocoAppState, viewport: Rect, draw: &mut UiDrawList) {
    let locale = state.locale;
    let compact = viewport.w < COMPACT_SIDEBAR_BREAKPOINT;
    let sidebar_w = if compact {
        SIDEBAR_COMPACT_WIDTH
    } else {
        SIDEBAR_EXPANDED_WIDTH
    };
    let topbar_h = 56.0;

    // Sidebar surface
    let sidebar = Rect::new(0.0, 0.0, sidebar_w, viewport.h);
    draw.push_rect(sidebar, 0.0, SURFACE);
    draw.push_rect(
        Rect::new(sidebar_w - 1.0, 0.0, 1.0, viewport.h),
        0.0,
        BORDER,
    );

    // Top bar
    let topbar = Rect::new(sidebar_w, 0.0, viewport.w - sidebar_w, topbar_h);
    draw.push_rect(topbar, 0.0, BG);
    draw.push_rect(
        Rect::new(sidebar_w, topbar_h - 1.0, viewport.w - sidebar_w, 1.0),
        0.0,
        BORDER,
    );

    // Brand logo in sidebar top-left
    let icon_x = if compact { 14.0 } else { 18.0 };
    draw.push_sprite(
        Rect::new(icon_x, 12.0, 34.0, 34.0),
        SpriteId::BrandIcon,
        1.0,
    );
    if !compact {
        draw.push_text(
            Rect::new(62.0, 14.0, 120.0, 20.0),
            "Toco",
            17.0,
            TEXT,
            FontRole::Heading,
            FontWeight::SemiBold,
            TextAlign::Left,
        );
        draw.push_text(
            Rect::new(62.0, 33.0, 120.0, 16.0),
            "CLIENT 1.8.9",
            10.0,
            TEXT_MUTED,
            FontRole::Mono,
            FontWeight::Medium,
            TextAlign::Left,
        );
    }

    // Sidebar navigation buttons (Music is hidden until Synthonize API exists per section 8 & 10.3)
    let nav_items = [
        (Screen::Home, "⌂", t(locale, TextKey::NavHome)),
        (Screen::Mods, "◈", t(locale, TextKey::NavMods)),
        (Screen::Profiles, "▤", t(locale, TextKey::NavProfiles)),
    ];
    for (idx, (screen, glyph, label)) in nav_items.iter().enumerate() {
        let y = 76.0 + idx as f32 * 48.0;
        draw_sidebar_item(
            state,
            draw,
            *screen,
            glyph,
            label,
            Rect::new(10.0, y, sidebar_w - 20.0, 40.0),
            compact,
        );
    }

    // Bottom Settings nav button
    draw_sidebar_item(
        state,
        draw,
        Screen::Settings,
        "⚙",
        t(locale, TextKey::NavSettings),
        Rect::new(10.0, viewport.h - 56.0, sidebar_w - 20.0, 40.0),
        compact,
    );

    // Top bar title + edition pill + account pill
    let screen_title = match state.screen {
        Screen::Home => t(locale, TextKey::NavHome),
        Screen::Mods => t(locale, TextKey::NavMods),
        Screen::Profiles => t(locale, TextKey::NavProfiles),
        Screen::Settings => t(locale, TextKey::NavSettings),
        Screen::Login | Screen::Onboarding { .. } | Screen::ChunkPreview | Screen::InWorld => {
            t(locale, TextKey::AppTitle)
        }
    };
    draw.push_text(
        Rect::new(sidebar_w + SPACE_XL, 16.0, 260.0, 26.0),
        screen_title,
        18.0,
        TEXT,
        FontRole::Heading,
        FontWeight::SemiBold,
        TextAlign::Left,
    );

    // Account button in top-right
    let acc_w = 196.0;
    let acc_rect = Rect::new(viewport.w - acc_w - SPACE_XL, 11.0, acc_w, 34.0);
    let acc_label = match &state.account {
        AccountUiState::SignedIn { username, .. } => format!("● {username}"),
        _ => format!("○ {}", t(locale, TextKey::NavAccount)),
    };
    let acc_border = if state.account.can_play() {
        SUCCESS
    } else {
        BORDER
    };
    let acc_hovered = is_hovered(state, &ControlId::AccountBadge);
    draw.push_bordered_rect(
        acc_rect,
        RADIUS_CONTROL,
        if acc_hovered { SURFACE_HOVER } else { SURFACE },
        1.0,
        acc_border,
    );
    draw_focus_ring(
        draw,
        acc_rect,
        RADIUS_CONTROL,
        is_focused(state, &ControlId::AccountBadge),
    );
    draw.push_text(
        acc_rect,
        acc_label,
        13.0,
        if state.account.can_play() {
            SUCCESS
        } else {
            TEXT_MUTED
        },
        FontRole::Ui,
        FontWeight::Medium,
        TextAlign::Center,
    );
    register_hit(state, ControlId::AccountBadge, acc_rect);

    // Main content region
    let content = Rect::new(
        sidebar_w + SPACE_XL,
        topbar_h + SPACE_XL,
        (viewport.w - sidebar_w - SPACE_XL * 2.0).max(300.0),
        (viewport.h - topbar_h - SPACE_XL * 2.0).max(200.0),
    );

    match state.screen {
        Screen::Home => build_home_content(state, content, draw),
        Screen::Mods => build_mods_content(state, content, draw),
        Screen::Profiles => build_profiles_content(state, content, draw),
        Screen::Settings => build_settings_content(state, content, draw),
        Screen::Login | Screen::Onboarding { .. } | Screen::ChunkPreview | Screen::InWorld => {}
    }
}

fn draw_sidebar_item(
    state: &mut TocoAppState,
    draw: &mut UiDrawList,
    screen: Screen,
    glyph: &str,
    label: &str,
    rect: Rect,
    compact: bool,
) {
    let id = ControlId::Nav(screen);
    let active = state.screen == screen;
    let hovered = is_hovered(state, &id);
    let focused = is_focused(state, &id);

    let fill = if active {
        SURFACE_HOVER
    } else if hovered {
        SURFACE_SUBTLE
    } else {
        Color::from_rgba8(0, 0, 0, 0)
    };
    draw.push_rect(rect, RADIUS_CONTROL, fill);
    draw_focus_ring(draw, rect, RADIUS_CONTROL, focused);

    if active {
        draw.push_rect(
            Rect::new(rect.x, rect.y + 8.0, 3.0, rect.h - 16.0),
            2.0,
            PRIMARY,
        );
    }

    let fg = if active { TEXT } else { TEXT_MUTED };
    if compact {
        draw.push_text(
            rect,
            glyph,
            16.0,
            if active { PRIMARY } else { fg },
            FontRole::Ui,
            FontWeight::SemiBold,
            TextAlign::Center,
        );
    } else {
        draw.push_text(
            Rect::new(rect.x + 12.0, rect.y, 24.0, rect.h),
            glyph,
            15.0,
            if active { PRIMARY } else { fg },
            FontRole::Ui,
            FontWeight::SemiBold,
            TextAlign::Center,
        );
        draw.push_text(
            Rect::new(rect.x + 42.0, rect.y, rect.w - 48.0, rect.h),
            label,
            14.0,
            fg,
            FontRole::Ui,
            if active {
                FontWeight::SemiBold
            } else {
                FontWeight::Medium
            },
            TextAlign::Left,
        );
    }

    register_hit(state, id, rect);
}

fn build_home_content(state: &mut TocoAppState, content: Rect, draw: &mut UiDrawList) {
    let locale = state.locale;

    // Hero card
    let hero_h = 276.0;
    let hero = Rect::new(content.x, content.y, content.w, hero_h);
    draw.push_bordered_rect(hero, RADIUS_PANEL, SURFACE, 1.0, BORDER);

    // Subtle accent bar along left of hero
    draw.push_rect(
        Rect::new(hero.x, hero.y + 24.0, 4.0, hero.h - 48.0),
        2.0,
        PRIMARY,
    );

    // Mascot reacts to live asset sync status (briefing section 3)
    let hero_pose = match state.assets_status {
        AssetSyncUiState::Downloading { .. } => MascotPose::Running,
        AssetSyncUiState::Failed => MascotPose::Confused,
        _ => MascotPose::Idle,
    };
    let mascot_size = 200.0_f32.min(hero.h - 32.0);
    draw.push_sprite(
        Rect::new(
            hero.x + hero.w - mascot_size - 28.0,
            hero.y + (hero.h - mascot_size) * 0.5,
            mascot_size,
            mascot_size,
        ),
        SpriteId::Mascot(hero_pose),
        1.0,
    );

    let text_w = (hero.w - mascot_size - 84.0).max(260.0);
    let tx = hero.x + 32.0;

    // Edition badge
    draw.push_bordered_rect(
        Rect::new(tx, hero.y + 22.0, 232.0, 26.0),
        RADIUS_CONTROL,
        SURFACE_SUBTLE,
        1.0,
        BORDER,
    );
    draw.push_text(
        Rect::new(tx + 10.0, hero.y + 26.0, 212.0, 18.0),
        t(locale, TextKey::EditionBadge),
        12.0,
        ACCENT,
        FontRole::Mono,
        FontWeight::Medium,
        TextAlign::Left,
    );

    // Greeting
    let player_name = state
        .account
        .display_name()
        .unwrap_or_else(|| t(locale, TextKey::HomeGuestName));
    let greeting = format!("{} {player_name}", t(locale, TextKey::HomeGreetingPrefix));
    draw.push_text(
        Rect::new(tx, hero.y + 56.0, text_w, 36.0),
        greeting,
        28.0,
        TEXT,
        FontRole::Heading,
        FontWeight::SemiBold,
        TextAlign::Left,
    );

    // Single 56px orange CTA button (per briefing 4.2) + secondary 3D chunk preview trigger
    let play_label = if state.account.can_play() {
        t(locale, TextKey::HomePlayCta)
    } else {
        t(locale, TextKey::HomePlayLockedCta)
    };
    let preview_w = 166.0;
    let can_fit_preview = text_w >= 410.0;
    let play_w = if can_fit_preview {
        (text_w - preview_w - SPACE_MD).min(264.0)
    } else {
        264.0_f32.min(text_w)
    };
    draw_primary_button(
        state,
        draw,
        ControlId::HomePlay,
        Rect::new(tx, hero.y + 106.0, play_w, 56.0),
        play_label,
        17.0,
    );
    if can_fit_preview {
        draw_secondary_button(
            state,
            draw,
            ControlId::HomeOpenChunkPreview,
            Rect::new(tx + play_w + SPACE_MD, hero.y + 114.0, preview_w, 40.0),
            t(locale, TextKey::HomeChunkPreviewBtn),
            Some(ACCENT),
        );
    }

    // Profile & mods summary right below CTA
    let summary = format!(
        "{} · {} {}",
        state.active_profile_name(),
        state.enabled_mod_count(),
        t(locale, TextKey::HomeActiveModsSuffix)
    );
    draw.push_text(
        Rect::new(tx, hero.y + 172.0, text_w, 20.0),
        summary,
        13.0,
        TEXT_MUTED,
        FontRole::Mono,
        FontWeight::Medium,
        TextAlign::Left,
    );

    // Original-account requirement or ready status
    let sub_status = if state.account.can_play() {
        (SUCCESS, t(locale, TextKey::HomeReadyStatus))
    } else {
        (TEXT_MUTED, t(locale, TextKey::HomePlayRequiresLogin))
    };
    draw.push_text(
        Rect::new(tx, hero.y + 195.0, text_w, 20.0),
        sub_status.1,
        12.0,
        sub_status.0,
        FontRole::Ui,
        FontWeight::Regular,
        TextAlign::Left,
    );

    // Compact 1.8.9 Mojang asset sync bar / trigger (never a second orange button)
    let strip = Rect::new(tx, hero.y + 222.0, text_w, 36.0);
    draw.push_bordered_rect(strip, RADIUS_CONTROL, SURFACE_SUBTLE, 1.0, BORDER);
    match state.assets_status {
        AssetSyncUiState::Checking => {
            draw.push_text(
                Rect::new(strip.x + 12.0, strip.y, strip.w - 24.0, strip.h),
                t(locale, TextKey::HomeAssetsChecking),
                12.0,
                TEXT_MUTED,
                FontRole::Mono,
                FontWeight::Regular,
                TextAlign::Left,
            );
        }
        AssetSyncUiState::NotDownloaded => {
            let btn_w = 172.0_f32.min(strip.w * 0.48);
            draw.push_text(
                Rect::new(strip.x + 12.0, strip.y, strip.w - btn_w - 24.0, strip.h),
                t(locale, TextKey::HomeAssetsMissing),
                12.0,
                TEXT_MUTED,
                FontRole::Ui,
                FontWeight::Regular,
                TextAlign::Left,
            );
            draw_secondary_button(
                state,
                draw,
                ControlId::HomeDownloadAssets,
                Rect::new(strip.x + strip.w - btn_w - 4.0, strip.y + 4.0, btn_w, 28.0),
                t(locale, TextKey::HomeAssetsDownloadBtn),
                Some(ACCENT),
            );
        }
        AssetSyncUiState::Downloading {
            percent,
            completed_files,
            total_files,
        } => {
            let bar_w = (strip.w - 24.0).max(40.0);
            let fill_w = bar_w * (f32::from(percent.min(100)) / 100.0);
            draw.push_rect(
                Rect::new(strip.x + 12.0, strip.y + 24.0, bar_w, 6.0),
                3.0,
                BORDER,
            );
            if fill_w > 1.0 {
                draw.push_rect(
                    Rect::new(strip.x + 12.0, strip.y + 24.0, fill_w, 6.0),
                    3.0,
                    PRIMARY,
                );
            }
            let progress_label = if total_files > 0 {
                format!(
                    "{} · {}% ({}/{})",
                    t(locale, TextKey::HomeAssetsDownloading),
                    percent,
                    completed_files,
                    total_files
                )
            } else {
                format!(
                    "{} · {}%",
                    t(locale, TextKey::HomeAssetsDownloading),
                    percent
                )
            };
            draw.push_text(
                Rect::new(strip.x + 12.0, strip.y + 4.0, bar_w, 18.0),
                progress_label,
                11.0,
                TEXT,
                FontRole::Mono,
                FontWeight::Medium,
                TextAlign::Left,
            );
        }
        AssetSyncUiState::Ready => {
            draw.push_rect(
                Rect::new(strip.x + 12.0, strip.y + 14.0, 8.0, 8.0),
                4.0,
                SUCCESS,
            );
            draw.push_text(
                Rect::new(strip.x + 28.0, strip.y, strip.w - 40.0, strip.h),
                t(locale, TextKey::HomeAssetsReady),
                12.0,
                SUCCESS,
                FontRole::Mono,
                FontWeight::Medium,
                TextAlign::Left,
            );
        }
        AssetSyncUiState::Failed => {
            let btn_w = 132.0_f32.min(strip.w * 0.42);
            draw.push_text(
                Rect::new(strip.x + 12.0, strip.y, strip.w - btn_w - 24.0, strip.h),
                t(locale, TextKey::HomeAssetsFailed),
                11.0,
                DANGER,
                FontRole::Ui,
                FontWeight::Regular,
                TextAlign::Left,
            );
            draw_secondary_button(
                state,
                draw,
                ControlId::HomeDownloadAssets,
                Rect::new(strip.x + strip.w - btn_w - 4.0, strip.y + 4.0, btn_w, 28.0),
                t(locale, TextKey::StateErrorRetry),
                Some(DANGER),
            );
        }
    }

    // Lower two-column cards: Recent Servers + Updates
    let lower_y = hero.y + hero.h + SPACE_XL;
    let lower_h = (content.y + content.h - lower_y).max(180.0);
    let col_w = (content.w - SPACE_LG) * 0.5;

    // Left card: Recent servers (max 3)
    let servers_card = Rect::new(content.x, lower_y, col_w, lower_h);
    draw.push_bordered_rect(servers_card, RADIUS_CARD, SURFACE, 1.0, BORDER);
    draw.push_text(
        Rect::new(
            servers_card.x + 20.0,
            servers_card.y + 16.0,
            col_w - 40.0,
            24.0,
        ),
        t(locale, TextKey::HomeRecentServers),
        16.0,
        TEXT,
        FontRole::Heading,
        FontWeight::SemiBold,
        TextAlign::Left,
    );

    if state.recent_servers.is_empty() {
        draw.push_text(
            Rect::new(
                servers_card.x + 20.0,
                servers_card.y + 56.0,
                col_w - 40.0,
                48.0,
            ),
            t(locale, TextKey::HomeNoServers),
            13.0,
            TEXT_MUTED,
            FontRole::Ui,
            FontWeight::Regular,
            TextAlign::Left,
        );
    } else {
        let servers = state.recent_servers.clone();
        for (i, srv) in servers.iter().take(3).enumerate() {
            let row = Rect::new(
                servers_card.x + 16.0,
                servers_card.y + 52.0 + i as f32 * 56.0,
                col_w - 32.0,
                48.0,
            );
            draw.push_bordered_rect(row, RADIUS_CONTROL, SURFACE_SUBTLE, 1.0, BORDER);
            draw.push_text(
                Rect::new(row.x + 12.0, row.y + 6.0, row.w - 150.0, 20.0),
                &srv.name,
                13.0,
                TEXT,
                FontRole::Ui,
                FontWeight::Medium,
                TextAlign::Left,
            );
            let ping_text = match (srv.ping_ms, srv.players) {
                (Some(ms), Some((online, max))) => {
                    format!("{} · {ms} ms · {online}/{max}", srv.address)
                }
                (Some(ms), None) => format!("{} · {ms} ms", srv.address),
                (None, _) => format!("{} · offline / -- ms", srv.address),
            };
            draw.push_text(
                Rect::new(row.x + 12.0, row.y + 25.0, row.w - 150.0, 16.0),
                ping_text,
                11.0,
                if srv.ping_ms.is_some() {
                    SUCCESS
                } else {
                    TEXT_MUTED
                },
                FontRole::Mono,
                FontWeight::Regular,
                TextAlign::Left,
            );
            draw_secondary_button(
                state,
                draw,
                ControlId::HomeJoinServer(i),
                Rect::new(row.x + row.w - 86.0, row.y + 9.0, 76.0, 30.0),
                t(locale, TextKey::HomeJoinServer),
                None,
            );
        }
    }

    // Right card: Updates (max 2)
    let news_card = Rect::new(content.x + col_w + SPACE_LG, lower_y, col_w, lower_h);
    draw.push_bordered_rect(news_card, RADIUS_CARD, SURFACE, 1.0, BORDER);
    draw.push_text(
        Rect::new(news_card.x + 20.0, news_card.y + 16.0, col_w - 40.0, 24.0),
        t(locale, TextKey::HomeNewsTitle),
        16.0,
        TEXT,
        FontRole::Heading,
        FontWeight::SemiBold,
        TextAlign::Left,
    );

    let news_items = [
        (
            t(locale, TextKey::HomeNewsItem1Title),
            t(locale, TextKey::HomeNewsItem1Meta),
            PRIMARY,
        ),
        (
            t(locale, TextKey::HomeNewsItem2Title),
            t(locale, TextKey::HomeNewsItem2Meta),
            ACCENT,
        ),
    ];
    for (i, (title, meta, dot_color)) in news_items.iter().enumerate() {
        let row = Rect::new(
            news_card.x + 16.0,
            news_card.y + 52.0 + i as f32 * 64.0,
            col_w - 32.0,
            54.0,
        );
        draw.push_bordered_rect(row, RADIUS_CONTROL, SURFACE_SUBTLE, 1.0, BORDER);
        draw.push_rect(
            Rect::new(row.x + 12.0, row.y + 14.0, 6.0, 6.0),
            3.0,
            *dot_color,
        );
        draw.push_text(
            Rect::new(row.x + 26.0, row.y + 8.0, row.w - 38.0, 20.0),
            *title,
            13.0,
            TEXT,
            FontRole::Ui,
            FontWeight::Medium,
            TextAlign::Left,
        );
        draw.push_text(
            Rect::new(row.x + 26.0, row.y + 29.0, row.w - 38.0, 18.0),
            *meta,
            12.0,
            TEXT_MUTED,
            FontRole::Mono,
            FontWeight::Regular,
            TextAlign::Left,
        );
    }
}

fn build_mods_content(state: &mut TocoAppState, content: Rect, draw: &mut UiDrawList) {
    let locale = state.locale;

    // Top row: Search input + active profile badge
    let search_w = (content.w - 220.0).max(240.0);
    let search_rect = Rect::new(content.x, content.y, search_w, 38.0);
    let search_active = state.search_focused || is_focused(state, &ControlId::ModSearchBox);
    draw.push_bordered_rect(
        search_rect,
        RADIUS_CONTROL,
        SURFACE,
        if search_active { 2.0 } else { 1.0 },
        if search_active { ACCENT } else { BORDER },
    );
    let search_display = if state.mod_search.is_empty() {
        t(locale, TextKey::ModsSearchPlaceholder).to_string()
    } else if state.search_focused {
        format!("{}|", state.mod_search)
    } else {
        state.mod_search.clone()
    };
    draw.push_text(
        Rect::new(
            search_rect.x + 12.0,
            search_rect.y,
            search_rect.w - 24.0,
            search_rect.h,
        ),
        search_display,
        13.0,
        if state.mod_search.is_empty() {
            TEXT_MUTED
        } else {
            TEXT
        },
        FontRole::Ui,
        FontWeight::Regular,
        TextAlign::Left,
    );
    register_hit(state, ControlId::ModSearchBox, search_rect);

    let profile_pill = Rect::new(content.x + search_w + SPACE_MD, content.y, 208.0, 38.0);
    draw.push_bordered_rect(profile_pill, RADIUS_CONTROL, SURFACE, 1.0, BORDER);
    draw.push_text(
        profile_pill,
        format!(
            "{}: {}",
            t(locale, TextKey::NavProfiles),
            state.active_profile_name()
        ),
        13.0,
        TEXT,
        FontRole::Ui,
        FontWeight::Medium,
        TextAlign::Center,
    );

    // Category filter tabs
    let filters = [
        (0usize, ModFilter::All, t(locale, TextKey::ModsCatAll)),
        (
            1,
            ModFilter::Category(crate::model::ModCategory::Hud),
            t(locale, TextKey::ModsCatHud),
        ),
        (
            2,
            ModFilter::Category(crate::model::ModCategory::Combat),
            t(locale, TextKey::ModsCatCombat),
        ),
        (
            3,
            ModFilter::Category(crate::model::ModCategory::Visual),
            t(locale, TextKey::ModsCatVisual),
        ),
        (
            4,
            ModFilter::Category(crate::model::ModCategory::Performance),
            t(locale, TextKey::ModsCatPerformance),
        ),
    ];
    let mut fx = content.x;
    let fy = content.y + 48.0;
    for (idx, filter, label) in filters {
        let active = state.mod_filter == filter;
        let id = ControlId::ModFilter(idx);
        let pill_w = (label.chars().count() as f32 * 8.2 + 28.0).max(68.0);
        let rect = Rect::new(fx, fy, pill_w, 30.0);
        let fill = if active {
            PRIMARY
        } else if is_hovered(state, &id) {
            SURFACE_HOVER
        } else {
            SURFACE
        };
        draw.push_bordered_rect(
            rect,
            RADIUS_CONTROL,
            fill,
            1.0,
            if active { PRIMARY } else { BORDER },
        );
        draw_focus_ring(draw, rect, RADIUS_CONTROL, is_focused(state, &id));
        draw.push_text(
            rect,
            label,
            12.0,
            if active { ON_PRIMARY } else { TEXT_MUTED },
            FontRole::Ui,
            FontWeight::SemiBold,
            TextAlign::Center,
        );
        register_hit(state, id, rect);
        fx += pill_w + SPACE_SM;
    }

    // Split workspace: left 2-or-3 column grid + right inspector drawer (272px)
    let body_y = fy + 44.0;
    let body_h = (content.y + content.h - body_y).max(200.0);
    let drawer_w = 276.0;
    let grid_w = (content.w - drawer_w - SPACE_LG).max(320.0);
    let filtered = state.filtered_mod_indices();

    if filtered.is_empty() {
        let empty_box = Rect::new(content.x, body_y, grid_w, body_h);
        draw.push_bordered_rect(empty_box, RADIUS_CARD, SURFACE, 1.0, BORDER);
        draw.push_sprite(
            Rect::new(
                empty_box.x + (empty_box.w - 132.0) * 0.5,
                empty_box.y + 36.0,
                132.0,
                132.0,
            ),
            SpriteId::Mascot(MascotPose::Sleeping),
            1.0,
        );
        draw.push_text(
            Rect::new(
                empty_box.x + 24.0,
                empty_box.y + 180.0,
                empty_box.w - 48.0,
                26.0,
            ),
            t(locale, TextKey::ModsEmptyTitle),
            18.0,
            TEXT,
            FontRole::Heading,
            FontWeight::SemiBold,
            TextAlign::Center,
        );
        draw.push_text(
            Rect::new(
                empty_box.x + 24.0,
                empty_box.y + 210.0,
                empty_box.w - 48.0,
                24.0,
            ),
            t(locale, TextKey::ModsEmptyDesc),
            13.0,
            TEXT_MUTED,
            FontRole::Ui,
            FontWeight::Regular,
            TextAlign::Center,
        );
    } else {
        let cols: usize = if grid_w >= 620.0 { 3 } else { 2 };
        let card_w = (grid_w - SPACE_MD * (cols as f32 - 1.0)) / cols as f32;
        let card_h = 114.0;

        for (slot, mod_idx) in filtered.iter().enumerate() {
            let col = slot % cols;
            let row = slot / cols;
            let x = content.x + col as f32 * (card_w + SPACE_MD);
            let y = body_y + row as f32 * (card_h + SPACE_MD) - state.mods_scroll_y;
            if y + card_h < body_y || y > body_y + body_h {
                continue;
            }

            let item = state.mods[*mod_idx].clone();
            let selected = state.selected_mod_idx == Some(*mod_idx);
            let card_id = ControlId::ModCard(*mod_idx);
            let card_rect = Rect::new(x, y, card_w, card_h);
            let fill = if is_hovered(state, &card_id) {
                SURFACE_HOVER
            } else {
                SURFACE
            };
            let border = if selected {
                ACCENT
            } else if item.enabled {
                PRIMARY.with_alpha(0.55)
            } else {
                BORDER
            };

            draw.push_bordered_rect(
                card_rect,
                RADIUS_CARD,
                fill,
                if selected { 1.5 } else { 1.0 },
                border,
            );
            draw_focus_ring(draw, card_rect, RADIUS_CARD, is_focused(state, &card_id));

            let name = match locale {
                Locale::PtBr => item.name_pt.as_str(),
                Locale::EnUs => item.name_en.as_str(),
            };
            let desc = match locale {
                Locale::PtBr => item.desc_pt.as_str(),
                Locale::EnUs => item.desc_en.as_str(),
            };

            draw.push_text(
                Rect::new(x + 14.0, y + 12.0, card_w - 76.0, 22.0),
                name,
                14.0,
                TEXT,
                FontRole::Heading,
                FontWeight::SemiBold,
                TextAlign::Left,
            );
            draw.push_text(
                Rect::new(x + 14.0, y + 36.0, card_w - 28.0, 34.0),
                desc,
                12.0,
                TEXT_MUTED,
                FontRole::Ui,
                FontWeight::Regular,
                TextAlign::Left,
            );

            // Status label + optional "Check server rules" badge (icon + text)
            let status_text = if item.enabled {
                t(locale, TextKey::ModsOn)
            } else {
                t(locale, TextKey::ModsOff)
            };
            draw.push_text(
                Rect::new(x + 14.0, y + card_h - 28.0, 68.0, 18.0),
                status_text,
                11.0,
                if item.enabled { PRIMARY } else { TEXT_MUTED },
                FontRole::Mono,
                FontWeight::Medium,
                TextAlign::Left,
            );

            if item.restriction == ServerRestriction::CheckServerRules {
                let badge = Rect::new(x + card_w - 134.0, y + card_h - 30.0, 122.0, 20.0);
                draw.push_bordered_rect(badge, 4.0, SURFACE_SUBTLE, 1.0, WARNING);
                draw.push_text(
                    badge,
                    format!("! {}", t(locale, TextKey::ModsCheckServerBadge)),
                    10.0,
                    WARNING,
                    FontRole::Ui,
                    FontWeight::Medium,
                    TextAlign::Center,
                );
            }

            // Register card first, then toggle switch on top so switch intercepts clicks cleanly
            register_hit(state, card_id, card_rect);
            draw_toggle_switch(
                state,
                draw,
                ControlId::ModToggle(*mod_idx),
                Rect::new(x + card_w - 56.0, y + 12.0, 42.0, 22.0),
                item.enabled,
            );
        }
    }

    // Right inspector drawer
    let drawer = Rect::new(content.x + grid_w + SPACE_LG, body_y, drawer_w, body_h);
    draw.push_bordered_rect(drawer, RADIUS_CARD, SURFACE, 1.0, BORDER);

    if let Some(item) = state
        .selected_mod_idx
        .and_then(|i| state.mods.get(i))
        .cloned()
    {
        let name = match locale {
            Locale::PtBr => item.name_pt.as_str(),
            Locale::EnUs => item.name_en.as_str(),
        };
        let mut dy = drawer.y + 18.0;
        let dx = drawer.x + 16.0;
        let dw = drawer.w - 32.0;

        draw.push_text(
            Rect::new(dx, dy, dw, 24.0),
            name,
            17.0,
            TEXT,
            FontRole::Heading,
            FontWeight::SemiBold,
            TextAlign::Left,
        );
        dy += 28.0;

        // Live HUD preview box (briefing 4.3 + 5.1)
        draw.push_text(
            Rect::new(dx, dy, dw, 18.0),
            t(locale, TextKey::ModsLivePreview),
            11.0,
            TEXT_MUTED,
            FontRole::Mono,
            FontWeight::Medium,
            TextAlign::Left,
        );
        dy += 22.0;

        let preview_box = Rect::new(dx, dy, dw, 74.0);
        draw.push_bordered_rect(preview_box, RADIUS_CONTROL, SURFACE_SUBTLE, 1.0, BORDER);
        let pill_w = (dw - 36.0) * (f32::from(item.scale_percent) / 140.0).clamp(0.55, 1.0);
        let pill = Rect::new(
            preview_box.x + (preview_box.w - pill_w) * 0.5,
            preview_box.y + 18.0,
            pill_w,
            36.0,
        );
        if item.show_background {
            draw.push_rect(pill, 4.0, BG.with_alpha(0.75));
        }
        draw.push_text(
            pill,
            item.preview_sample,
            (13.0 * (f32::from(item.scale_percent) / 100.0)).clamp(11.0, 18.0),
            if item.enabled { TEXT } else { TEXT_MUTED },
            FontRole::Mono,
            FontWeight::SemiBold,
            TextAlign::Center,
        );
        dy += 88.0;

        // Scale control
        draw.push_text(
            Rect::new(dx, dy, dw - 92.0, 28.0),
            t(locale, TextKey::ModsScaleLabel),
            13.0,
            TEXT,
            FontRole::Ui,
            FontWeight::Medium,
            TextAlign::Left,
        );
        draw_secondary_button(
            state,
            draw,
            ControlId::ModScaleDown,
            Rect::new(dx + dw - 102.0, dy, 28.0, 28.0),
            "-",
            None,
        );
        draw.push_text(
            Rect::new(dx + dw - 72.0, dy, 42.0, 28.0),
            format!("{}%", item.scale_percent),
            12.0,
            TEXT,
            FontRole::Mono,
            FontWeight::Medium,
            TextAlign::Center,
        );
        draw_secondary_button(
            state,
            draw,
            ControlId::ModScaleUp,
            Rect::new(dx + dw - 28.0, dy, 28.0, 28.0),
            "+",
            None,
        );
        dy += 42.0;

        // Background toggle
        draw.push_text(
            Rect::new(dx, dy, dw - 52.0, 24.0),
            t(locale, TextKey::ModsBgOpacityLabel),
            13.0,
            TEXT,
            FontRole::Ui,
            FontWeight::Regular,
            TextAlign::Left,
        );
        draw_toggle_switch(
            state,
            draw,
            ControlId::ModToggleBg,
            Rect::new(dx + dw - 44.0, dy, 44.0, 22.0),
            item.show_background,
        );
        dy += 36.0;

        // Text shadow toggle
        draw.push_text(
            Rect::new(dx, dy, dw - 52.0, 24.0),
            t(locale, TextKey::ModsShadowLabel),
            13.0,
            TEXT,
            FontRole::Ui,
            FontWeight::Regular,
            TextAlign::Left,
        );
        draw_toggle_switch(
            state,
            draw,
            ControlId::ModToggleShadow,
            Rect::new(dx + dw - 44.0, dy, 44.0, 22.0),
            item.text_shadow,
        );

        // Reset defaults at bottom of drawer
        draw_secondary_button(
            state,
            draw,
            ControlId::ModResetDefault,
            Rect::new(dx, drawer.y + drawer.h - 48.0, dw, 34.0),
            t(locale, TextKey::ModsResetDefault),
            None,
        );
    } else {
        draw.push_text(
            drawer.inset(20.0),
            t(locale, TextKey::ModsSelectPrompt),
            13.0,
            TEXT_MUTED,
            FontRole::Ui,
            FontWeight::Regular,
            TextAlign::Center,
        );
    }
}

fn build_profiles_content(state: &mut TocoAppState, content: Rect, draw: &mut UiDrawList) {
    let locale = state.locale;
    draw.push_text(
        Rect::new(content.x, content.y, content.w, 22.0),
        t(locale, TextKey::ProfilesSubtitle),
        14.0,
        TEXT_MUTED,
        FontRole::Ui,
        FontWeight::Regular,
        TextAlign::Left,
    );

    let profiles = state.profiles.clone();
    let mut y = content.y + 38.0;
    for (idx, profile) in profiles.iter().enumerate() {
        let active = idx == state.active_profile_idx;
        let card = Rect::new(content.x, y, content.w, 82.0);
        draw.push_bordered_rect(
            card,
            RADIUS_CARD,
            SURFACE,
            if active { 1.5 } else { 1.0 },
            if active { PRIMARY } else { BORDER },
        );

        draw.push_text(
            Rect::new(card.x + 20.0, card.y + 16.0, 260.0, 24.0),
            &profile.name,
            17.0,
            TEXT,
            FontRole::Heading,
            FontWeight::SemiBold,
            TextAlign::Left,
        );
        let last_used = match locale {
            Locale::PtBr => profile.last_used_pt.as_str(),
            Locale::EnUs => profile.last_used_en.as_str(),
        };
        let meta = format!(
            "1.8.9 · {} {} · {}: {last_used}",
            profile.enabled_mod_ids.len(),
            t(locale, TextKey::ProfilesModsCountSuffix),
            t(locale, TextKey::ProfilesLastUsed),
        );
        draw.push_text(
            Rect::new(card.x + 20.0, card.y + 44.0, 420.0, 20.0),
            meta,
            12.0,
            TEXT_MUTED,
            FontRole::Mono,
            FontWeight::Regular,
            TextAlign::Left,
        );

        if state.pending_delete_profile == Some(idx) {
            draw_secondary_button(
                state,
                draw,
                ControlId::ProfileConfirmDelete(idx),
                Rect::new(card.x + card.w - 280.0, card.y + 23.0, 152.0, 36.0),
                t(locale, TextKey::ProfilesConfirmDelete),
                Some(DANGER),
            );
            draw_secondary_button(
                state,
                draw,
                ControlId::ProfileCancelDelete,
                Rect::new(card.x + card.w - 118.0, card.y + 23.0, 98.0, 36.0),
                t(locale, TextKey::ProfilesCancel),
                None,
            );
        } else {
            let mut rx = card.x + card.w - 20.0;
            if profiles.len() > 1 {
                rx -= 84.0;
                draw_secondary_button(
                    state,
                    draw,
                    ControlId::ProfileDelete(idx),
                    Rect::new(rx, card.y + 23.0, 84.0, 36.0),
                    t(locale, TextKey::ProfilesDelete),
                    Some(DANGER),
                );
                rx -= 10.0;
            }
            rx -= 96.0;
            draw_secondary_button(
                state,
                draw,
                ControlId::ProfileDuplicate(idx),
                Rect::new(rx, card.y + 23.0, 96.0, 36.0),
                t(locale, TextKey::ProfilesDuplicate),
                None,
            );
            rx -= 10.0;

            if active {
                let tag = Rect::new(rx - 96.0, card.y + 25.0, 96.0, 32.0);
                draw.push_bordered_rect(tag, RADIUS_CONTROL, SURFACE_SUBTLE, 1.0, PRIMARY);
                draw.push_text(
                    tag,
                    t(locale, TextKey::ProfilesActiveTag),
                    12.0,
                    PRIMARY,
                    FontRole::Mono,
                    FontWeight::SemiBold,
                    TextAlign::Center,
                );
            } else {
                draw_secondary_button(
                    state,
                    draw,
                    ControlId::ProfileSelect(idx),
                    Rect::new(rx - 108.0, card.y + 23.0, 108.0, 36.0),
                    t(locale, TextKey::ProfilesSelect),
                    Some(PRIMARY),
                );
            }
        }

        y += 94.0;
    }
}

fn build_settings_content(state: &mut TocoAppState, content: Rect, draw: &mut UiDrawList) {
    let locale = state.locale;
    let col_w = (content.w - SPACE_LG) * 0.5;

    // Left column: Game + Interface + Account
    let left_x = content.x;
    let right_x = content.x + col_w + SPACE_LG;

    // Game group (no RAM option, pure Rust native!)
    let game_card = Rect::new(left_x, content.y, col_w, 140.0);
    draw.push_bordered_rect(game_card, RADIUS_CARD, SURFACE, 1.0, BORDER);
    draw.push_text(
        Rect::new(game_card.x + 18.0, game_card.y + 14.0, col_w - 36.0, 22.0),
        t(locale, TextKey::SettingsGameGroup),
        15.0,
        TEXT,
        FontRole::Heading,
        FontWeight::SemiBold,
        TextAlign::Left,
    );
    draw.push_text(
        Rect::new(game_card.x + 18.0, game_card.y + 52.0, col_w - 180.0, 26.0),
        t(locale, TextKey::SettingsFrameLimit),
        13.0,
        TEXT,
        FontRole::Ui,
        FontWeight::Regular,
        TextAlign::Left,
    );
    let frame_label = match state.settings.frame_limit {
        FrameLimitMode::Unlimited => t(locale, TextKey::SettingsFrameUnlimited),
        FrameLimitMode::Capped240 => t(locale, TextKey::SettingsFrameCapped),
        FrameLimitMode::Vsync => t(locale, TextKey::SettingsFrameVsync),
    };
    draw_secondary_button(
        state,
        draw,
        ControlId::SettingFrameLimit,
        Rect::new(game_card.x + col_w - 152.0, game_card.y + 47.0, 134.0, 32.0),
        frame_label,
        None,
    );
    draw.push_text(
        Rect::new(game_card.x + 18.0, game_card.y + 96.0, col_w - 36.0, 24.0),
        t(locale, TextKey::SettingsDataFolder),
        12.0,
        TEXT_MUTED,
        FontRole::Mono,
        FontWeight::Regular,
        TextAlign::Left,
    );

    // Interface group
    let ui_card = Rect::new(left_x, game_card.y + game_card.h + SPACE_LG, col_w, 136.0);
    draw.push_bordered_rect(ui_card, RADIUS_CARD, SURFACE, 1.0, BORDER);
    draw.push_text(
        Rect::new(ui_card.x + 18.0, ui_card.y + 14.0, col_w - 36.0, 22.0),
        t(locale, TextKey::SettingsInterfaceGroup),
        15.0,
        TEXT,
        FontRole::Heading,
        FontWeight::SemiBold,
        TextAlign::Left,
    );
    draw.push_text(
        Rect::new(ui_card.x + 18.0, ui_card.y + 50.0, col_w - 180.0, 24.0),
        t(locale, TextKey::SettingsLanguage),
        13.0,
        TEXT,
        FontRole::Ui,
        FontWeight::Regular,
        TextAlign::Left,
    );
    draw_secondary_button(
        state,
        draw,
        ControlId::SettingLanguage,
        Rect::new(ui_card.x + col_w - 152.0, ui_card.y + 45.0, 134.0, 32.0),
        locale.label(),
        Some(ACCENT),
    );
    draw.push_text(
        Rect::new(ui_card.x + 18.0, ui_card.y + 94.0, col_w - 90.0, 24.0),
        t(locale, TextKey::SettingsReduceMotion),
        13.0,
        TEXT,
        FontRole::Ui,
        FontWeight::Regular,
        TextAlign::Left,
    );
    draw_toggle_switch(
        state,
        draw,
        ControlId::SettingReduceMotion,
        Rect::new(ui_card.x + col_w - 62.0, ui_card.y + 93.0, 44.0, 22.0),
        state.settings.reduce_motion,
    );

    // Account group
    let acc_card = Rect::new(left_x, ui_card.y + ui_card.h + SPACE_LG, col_w, 126.0);
    draw.push_bordered_rect(acc_card, RADIUS_CARD, SURFACE, 1.0, BORDER);
    draw.push_text(
        Rect::new(acc_card.x + 18.0, acc_card.y + 14.0, col_w - 36.0, 22.0),
        t(locale, TextKey::SettingsAccountGroup),
        15.0,
        TEXT,
        FontRole::Heading,
        FontWeight::SemiBold,
        TextAlign::Left,
    );
    draw.push_text(
        Rect::new(acc_card.x + 18.0, acc_card.y + 44.0, col_w - 36.0, 34.0),
        t(locale, TextKey::SettingsAccountSignedOut),
        12.0,
        TEXT_MUTED,
        FontRole::Ui,
        FontWeight::Regular,
        TextAlign::Left,
    );
    draw_secondary_button(
        state,
        draw,
        ControlId::SettingGoLogin,
        Rect::new(acc_card.x + 18.0, acc_card.y + 82.0, 140.0, 32.0),
        t(locale, TextKey::SettingsSignInNow),
        Some(PRIMARY),
    );

    // Right column: Discord + Privacy + About
    let discord_card = Rect::new(right_x, content.y, col_w, 174.0);
    draw.push_bordered_rect(discord_card, RADIUS_CARD, SURFACE, 1.0, BORDER);
    draw.push_text(
        Rect::new(
            discord_card.x + 18.0,
            discord_card.y + 14.0,
            col_w - 36.0,
            22.0,
        ),
        t(locale, TextKey::SettingsDiscordGroup),
        15.0,
        TEXT,
        FontRole::Heading,
        FontWeight::SemiBold,
        TextAlign::Left,
    );
    let discord_rows = [
        (
            t(locale, TextKey::SettingsDiscordActivity),
            ControlId::SettingDiscordActivity,
            state.settings.discord_enabled,
        ),
        (
            t(locale, TextKey::SettingsDiscordMusic),
            ControlId::SettingDiscordMusic,
            state.settings.discord_show_music,
        ),
        (
            t(locale, TextKey::SettingsDiscordServer),
            ControlId::SettingDiscordServer,
            state.settings.discord_show_server,
        ),
    ];
    for (i, (label, id, value)) in discord_rows.into_iter().enumerate() {
        let ry = discord_card.y + 50.0 + i as f32 * 38.0;
        draw.push_text(
            Rect::new(discord_card.x + 18.0, ry, col_w - 90.0, 24.0),
            label,
            13.0,
            TEXT,
            FontRole::Ui,
            FontWeight::Regular,
            TextAlign::Left,
        );
        draw_toggle_switch(
            state,
            draw,
            id,
            Rect::new(discord_card.x + col_w - 62.0, ry, 44.0, 22.0),
            value,
        );
    }

    // Privacy group (telemetry off by default)
    let privacy_card = Rect::new(
        right_x,
        discord_card.y + discord_card.h + SPACE_LG,
        col_w,
        96.0,
    );
    draw.push_bordered_rect(privacy_card, RADIUS_CARD, SURFACE, 1.0, BORDER);
    draw.push_text(
        Rect::new(
            privacy_card.x + 18.0,
            privacy_card.y + 14.0,
            col_w - 36.0,
            22.0,
        ),
        t(locale, TextKey::SettingsPrivacyGroup),
        15.0,
        TEXT,
        FontRole::Heading,
        FontWeight::SemiBold,
        TextAlign::Left,
    );
    draw.push_text(
        Rect::new(
            privacy_card.x + 18.0,
            privacy_card.y + 48.0,
            col_w - 90.0,
            34.0,
        ),
        t(locale, TextKey::SettingsTelemetry),
        12.0,
        TEXT_MUTED,
        FontRole::Ui,
        FontWeight::Regular,
        TextAlign::Left,
    );
    draw_toggle_switch(
        state,
        draw,
        ControlId::SettingTelemetry,
        Rect::new(
            privacy_card.x + col_w - 62.0,
            privacy_card.y + 52.0,
            44.0,
            22.0,
        ),
        state.settings.telemetry_enabled,
    );

    // About group (mandatory disclaimer)
    let about_card = Rect::new(
        right_x,
        privacy_card.y + privacy_card.h + SPACE_LG,
        col_w,
        132.0,
    );
    draw.push_bordered_rect(about_card, RADIUS_CARD, SURFACE, 1.0, BORDER);
    draw.push_text(
        Rect::new(about_card.x + 18.0, about_card.y + 14.0, col_w - 36.0, 22.0),
        t(locale, TextKey::SettingsAboutGroup),
        15.0,
        TEXT,
        FontRole::Heading,
        FontWeight::SemiBold,
        TextAlign::Left,
    );
    draw.push_text(
        Rect::new(about_card.x + 18.0, about_card.y + 42.0, col_w - 36.0, 20.0),
        t(locale, TextKey::SettingsVersionLabel),
        13.0,
        TEXT,
        FontRole::Mono,
        FontWeight::Medium,
        TextAlign::Left,
    );
    draw.push_text(
        Rect::new(about_card.x + 18.0, about_card.y + 64.0, col_w - 36.0, 20.0),
        t(locale, TextKey::SettingsFreeNotice),
        12.0,
        TEXT_MUTED,
        FontRole::Ui,
        FontWeight::Regular,
        TextAlign::Left,
    );
    draw.push_text(
        Rect::new(about_card.x + 18.0, about_card.y + 88.0, col_w - 36.0, 34.0),
        OFFICIAL_DISCLAIMER,
        10.0,
        TEXT_MUTED,
        FontRole::Mono,
        FontWeight::Regular,
        TextAlign::Left,
    );
}
