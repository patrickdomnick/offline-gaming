use crate::bridge::{LatestTvState, ServerBridge};
use crate::graphics::GraphicsSettings;
use crate::qr::{
    DEFAULT_QR_MODULE_SCALE, DEFAULT_QR_QUIET_MODULES, QrTextureCache, qr_to_bevy_image,
    render_qr_rgba,
};
use bevy::picking::events::{PointerClick, PointerOut, PointerOver};
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode};
use game_cabo::{CaboEndMode, CaboPhase, CaboRules, CaboTvView, CardAbility, TurnStage};
use platform_core::{HostCommand, PlayerId, RoomStatus, TvSnapshot};

/// Local UI toggle state for the TV host overlay.
#[derive(Resource, Default)]
pub struct TvUiState {
    pub show_rules: bool,
}

/// Interactive button actions handled via Bevy 0.20 pointer click observers.
#[derive(Component, Clone, Debug)]
pub enum TvButtonAction {
    StartGame,
    AddBot,
    RemoveBot(PlayerId),
    NextRound,
    ReturnToLobby,
    CycleGraphics,
    ToggleRules,
}

#[derive(Component)]
pub struct TopRoomCodeText;
#[derive(Component)]
pub struct TopStatusText;
#[derive(Component)]
pub struct GraphicsBadgeText;
#[derive(Component)]
pub struct FallbackNoticeText;

#[derive(Component)]
pub struct LobbyOverlayRoot;
#[derive(Component)]
pub struct LobbyQrImage;
#[derive(Component)]
pub struct LobbyJoinUrlText;
#[derive(Component)]
pub struct LobbyMdnsUrlText;
#[derive(Component)]
pub struct LobbyRoomCodeBigText;
#[derive(Component)]
pub struct LobbyRosterContainer;
#[derive(Component)]
pub struct LobbyRulesSummaryText;
#[derive(Component)]
pub struct LobbyErrorText;

#[derive(Component)]
pub struct InGameHudRoot;
#[derive(Component)]
pub struct CaboAlertBanner;
#[derive(Component)]
pub struct CaboAlertText;
#[derive(Component)]
pub struct HudDeckInfoText;
#[derive(Component)]
pub struct HudStageText;
#[derive(Component)]
pub struct HudEventFeedText;
#[derive(Component)]
pub struct HudScoreboardContainer;

#[derive(Component)]
pub struct RoundOverlayRoot;
#[derive(Component)]
pub struct RoundOverlayTitleText;
#[derive(Component)]
pub struct RoundOverlaySubtitleText;
#[derive(Component)]
pub struct RoundStandingsContainer;
#[derive(Component)]
pub struct RoundNextButton;

#[derive(Component)]
pub struct RulesDrawerRoot;
#[derive(Component)]
pub struct RulesDrawerBodyText;

#[derive(Component)]
pub struct TopLobbyButton;

const PANEL_BG: Color = Color::srgba(0.055, 0.055, 0.145, 0.88);
const PANEL_BG_DARK: Color = Color::srgba(0.035, 0.035, 0.095, 0.92);
const CYAN_BORDER: Color = Color::srgba(0.0, 0.84, 1.0, 0.72);
const MAGENTA_BORDER: Color = Color::srgba(1.0, 0.30, 0.65, 0.75);
const GOLD_ACCENT: Color = Color::srgb(1.0, 0.82, 0.28);
const TEXT_PRIMARY: Color = Color::srgb(0.95, 0.97, 1.0);
const TEXT_MUTED: Color = Color::srgb(0.68, 0.74, 0.88);

const BTN_PRIMARY: Color = Color::srgb(0.0, 0.56, 0.78);
const BTN_SECONDARY: Color = Color::srgb(0.18, 0.16, 0.36);
const BTN_DANGER: Color = Color::srgb(0.68, 0.18, 0.30);

/// Spawns the complete game-show TV UI overlay hierarchy.
pub fn setup_tv_ui(mut commands: Commands) {
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(Val::Px(18.0)),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|root| {
            // === TOP BAR ===
            root.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(12.0),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|bar| {
                // Brand + room code pill
                bar.spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(12.0),
                        padding: UiRect::axes(Val::Px(16.0), Val::Px(9.0)),
                        border: UiRect::all(Val::Px(1.5)),
                        border_radius: BorderRadius::px(12.0, 12.0, 12.0, 12.0),
                        ..default()
                    },
                    BackgroundColor(PANEL_BG),
                    BorderColor::all(CYAN_BORDER),
                ))
                .with_children(|p| {
                    p.spawn((
                        Text::new("OFFLINE ARENA - CABO"),
                        TextFont::from_font_size(17.0),
                        TextColor(TEXT_PRIMARY),
                    ));
                    p.spawn((
                        Text::new("ROOM ----"),
                        TextFont::from_font_size(15.0),
                        TextColor(GOLD_ACCENT),
                        TopRoomCodeText,
                    ));
                });

                // Center phase/status pill
                bar.spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(18.0), Val::Px(9.0)),
                        border: UiRect::all(Val::Px(1.5)),
                        border_radius: BorderRadius::px(12.0, 12.0, 12.0, 12.0),
                        ..default()
                    },
                    BackgroundColor(PANEL_BG),
                    BorderColor::all(MAGENTA_BORDER),
                ))
                .with_children(|p| {
                    p.spawn((
                        Text::new("LOBBY - SCAN QR TO JOIN"),
                        TextFont::from_font_size(16.0),
                        TextColor(TEXT_PRIMARY),
                        TopStatusText,
                    ));
                });

                // Right controls
                bar.spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(8.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|controls| {
                    spawn_button(
                        controls,
                        "GFX: HIGH [F2]",
                        BTN_SECONDARY,
                        CYAN_BORDER,
                        TvButtonAction::CycleGraphics,
                        Some(GraphicsBadgeText),
                    );
                    spawn_button(
                        controls,
                        "RULES [R]",
                        BTN_SECONDARY,
                        Color::srgba(0.6, 0.65, 0.85, 0.45),
                        TvButtonAction::ToggleRules,
                        None::<()>,
                    );
                    controls
                        .spawn((
                            Node {
                                display: Display::None,
                                ..default()
                            },
                            TopLobbyButton,
                        ))
                        .with_children(|wrap| {
                            spawn_button(
                                wrap,
                                "LOBBY [ESC]",
                                BTN_DANGER,
                                MAGENTA_BORDER,
                                TvButtonAction::ReturnToLobby,
                                None::<()>,
                            );
                        });
                });
            });

            // Optional fallback notice strip below top bar
            root.spawn((
                Text::new(""),
                TextFont::from_font_size(12.0),
                TextColor(GOLD_ACCENT),
                Node {
                    align_self: AlignSelf::FlexEnd,
                    margin: UiRect::top(Val::Px(4.0)),
                    display: Display::None,
                    ..default()
                },
                FallbackNoticeText,
            ));

            // === LOBBY OVERLAY ===
            root.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(24.0),
                    margin: UiRect::vertical(Val::Px(14.0)),
                    display: Display::Flex,
                    ..default()
                },
                Pickable::IGNORE,
                LobbyOverlayRoot,
            ))
            .with_children(|lobby| {
                // Left Join Card with scannable QR ImageNode
                lobby
                    .spawn((
                        Node {
                            width: Val::Px(360.0),
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            row_gap: Val::Px(10.0),
                            padding: UiRect::all(Val::Px(20.0)),
                            border: UiRect::all(Val::Px(2.0)),
                            border_radius: BorderRadius::px(18.0, 18.0, 18.0, 18.0),
                            ..default()
                        },
                        BackgroundColor(PANEL_BG),
                        BorderColor::all(CYAN_BORDER),
                    ))
                    .with_children(|card| {
                        card.spawn((
                            Text::new("JOIN ON YOUR PHONE"),
                            TextFont::from_font_size(19.0),
                            TextColor(CYAN_BORDER),
                        ));
                        card.spawn((
                            Node {
                                width: Val::Px(220.0),
                                height: Val::Px(220.0),
                                padding: UiRect::all(Val::Px(10.0)),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                border_radius: BorderRadius::px(12.0, 12.0, 12.0, 12.0),
                                ..default()
                            },
                            BackgroundColor(Color::WHITE),
                        ))
                        .with_children(|frame| {
                            frame.spawn((
                                Node {
                                    width: Val::Percent(100.0),
                                    height: Val::Percent(100.0),
                                    ..default()
                                },
                                ImageNode::default(),
                                LobbyQrImage,
                            ));
                        });
                        card.spawn((
                            Text::new("http://localhost:8080"),
                            TextFont::from_font_size(20.0),
                            TextColor(TEXT_PRIMARY),
                            LobbyJoinUrlText,
                        ));
                        card.spawn((
                            Text::new(""),
                            TextFont::from_font_size(14.0),
                            TextColor(TEXT_MUTED),
                            LobbyMdnsUrlText,
                        ));
                        card.spawn((
                            Text::new("CODE: ----"),
                            TextFont::from_font_size(24.0),
                            TextColor(GOLD_ACCENT),
                            LobbyRoomCodeBigText,
                        ));
                    });

                // Right Roster + Rules + Start Controls Card
                lobby
                    .spawn((
                        Node {
                            width: Val::Px(410.0),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(12.0),
                            padding: UiRect::all(Val::Px(20.0)),
                            border: UiRect::all(Val::Px(2.0)),
                            border_radius: BorderRadius::px(18.0, 18.0, 18.0, 18.0),
                            ..default()
                        },
                        BackgroundColor(PANEL_BG),
                        BorderColor::all(MAGENTA_BORDER),
                    ))
                    .with_children(|card| {
                        card.spawn((
                            Text::new("PLAYER LOBBY"),
                            TextFont::from_font_size(19.0),
                            TextColor(MAGENTA_BORDER),
                        ));
                        card.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(6.0),
                                min_height: Val::Px(140.0),
                                ..default()
                            },
                            LobbyRosterContainer,
                        ));
                        card.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                padding: UiRect::all(Val::Px(10.0)),
                                border_radius: BorderRadius::px(10.0, 10.0, 10.0, 10.0),
                                ..default()
                            },
                            BackgroundColor(PANEL_BG_DARK),
                        ))
                        .with_children(|rules_box| {
                            rules_box.spawn((
                                Text::new("Rules: Official CABO 2nd Edition"),
                                TextFont::from_font_size(13.0),
                                TextColor(TEXT_MUTED),
                                LobbyRulesSummaryText,
                            ));
                        });
                        card.spawn((
                            Text::new(""),
                            TextFont::from_font_size(13.0),
                            TextColor(Color::srgb(1.0, 0.45, 0.45)),
                            LobbyErrorText,
                        ));
                        card.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Row,
                                justify_content: JustifyContent::SpaceBetween,
                                column_gap: Val::Px(10.0),
                                ..default()
                            },
                        ))
                        .with_children(|row| {
                            spawn_button(
                                row,
                                "ADD BOT [B]",
                                BTN_SECONDARY,
                                CYAN_BORDER,
                                TvButtonAction::AddBot,
                                None::<()>,
                            );
                            spawn_button(
                                row,
                                "START GAME [ENTER]",
                                BTN_PRIMARY,
                                GOLD_ACCENT,
                                TvButtonAction::StartGame,
                                None::<()>,
                            );
                        });
                    });
            });

            // === IN-GAME HUD ===
            root.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::SpaceBetween,
                    margin: UiRect::vertical(Val::Px(10.0)),
                    display: Display::None,
                    ..default()
                },
                Pickable::IGNORE,
                InGameHudRoot,
            ))
            .with_children(|hud| {
                // Top row: CABO alert banner (centered) + right scoreboard
                hud.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::FlexStart,
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|top_row| {
                    // Left compact stage & deck card
                    top_row
                        .spawn((
                            Node {
                                width: Val::Px(260.0),
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(6.0),
                                padding: UiRect::all(Val::Px(12.0)),
                                border: UiRect::all(Val::Px(1.5)),
                                border_radius: BorderRadius::px(12.0, 12.0, 12.0, 12.0),
                                ..default()
                            },
                            BackgroundColor(PANEL_BG),
                            BorderColor::all(CYAN_BORDER),
                        ))
                        .with_children(|info| {
                            info.spawn((
                                Text::new("DECK: -- | DISCARD: --"),
                                TextFont::from_font_size(14.0),
                                TextColor(TEXT_PRIMARY),
                                HudDeckInfoText,
                            ));
                            info.spawn((
                                Text::new("STAGE: --"),
                                TextFont::from_font_size(13.0),
                                TextColor(CYAN_BORDER),
                                HudStageText,
                            ));
                        });

                    // Center CABO called alert banner
                    top_row
                        .spawn((
                            Node {
                                padding: UiRect::axes(Val::Px(22.0), Val::Px(10.0)),
                                border: UiRect::all(Val::Px(2.0)),
                                border_radius: BorderRadius::px(12.0, 12.0, 12.0, 12.0),
                                display: Display::None,
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.68, 0.08, 0.22, 0.94)),
                            BorderColor::all(GOLD_ACCENT),
                            CaboAlertBanner,
                        ))
                        .with_children(|banner| {
                            banner.spawn((
                                Text::new("CABO CALLED!"),
                                TextFont::from_font_size(20.0),
                                TextColor(GOLD_ACCENT),
                                CaboAlertText,
                            ));
                        });

                    // Right live Scoreboard panel
                    top_row
                        .spawn((
                            Node {
                                width: Val::Px(270.0),
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(6.0),
                                padding: UiRect::all(Val::Px(12.0)),
                                border: UiRect::all(Val::Px(1.5)),
                                border_radius: BorderRadius::px(12.0, 12.0, 12.0, 12.0),
                                ..default()
                            },
                            BackgroundColor(PANEL_BG),
                            BorderColor::all(MAGENTA_BORDER),
                        ))
                        .with_children(|sb| {
                            sb.spawn((
                                Text::new("SCOREBOARD"),
                                TextFont::from_font_size(14.0),
                                TextColor(MAGENTA_BORDER),
                            ));
                            sb.spawn((
                                Node {
                                    width: Val::Percent(100.0),
                                    flex_direction: FlexDirection::Column,
                                    row_gap: Val::Px(4.0),
                                    ..default()
                                },
                                HudScoreboardContainer,
                            ));
                        });
                });

                // Bottom event feed banner
                hud.spawn((
                    Node {
                        align_self: AlignSelf::FlexStart,
                        max_width: Val::Px(640.0),
                        padding: UiRect::axes(Val::Px(16.0), Val::Px(9.0)),
                        border: UiRect::all(Val::Px(1.5)),
                        border_radius: BorderRadius::px(10.0, 10.0, 10.0, 10.0),
                        ..default()
                    },
                    BackgroundColor(PANEL_BG),
                    BorderColor::all(CYAN_BORDER),
                ))
                .with_children(|feed| {
                    feed.spawn((
                        Text::new("Waiting for action..."),
                        TextFont::from_font_size(14.0),
                        TextColor(TEXT_PRIMARY),
                        HudEventFeedText,
                    ));
                });
            });

            // === ROUND END / GAME OVER OVERLAY ===
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    right: Val::Px(0.0),
                    top: Val::Px(0.0),
                    bottom: Val::Px(0.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    display: Display::None,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.015, 0.015, 0.05, 0.62)),
                RoundOverlayRoot,
            ))
            .with_children(|backdrop| {
                backdrop
                    .spawn((
                        Node {
                            width: Val::Px(680.0),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(14.0),
                            padding: UiRect::all(Val::Px(24.0)),
                            border: UiRect::all(Val::Px(2.0)),
                            border_radius: BorderRadius::px(18.0, 18.0, 18.0, 18.0),
                            ..default()
                        },
                        BackgroundColor(PANEL_BG_DARK),
                        BorderColor::all(GOLD_ACCENT),
                    ))
                    .with_children(|panel| {
                        panel.spawn((
                            Text::new("ROUND COMPLETE"),
                            TextFont::from_font_size(26.0),
                            TextColor(GOLD_ACCENT),
                            RoundOverlayTitleText,
                        ));
                        panel.spawn((
                            Text::new(""),
                            TextFont::from_font_size(15.0),
                            TextColor(TEXT_MUTED),
                            RoundOverlaySubtitleText,
                        ));
                        panel.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(6.0),
                                ..default()
                            },
                            RoundStandingsContainer,
                        ));
                        panel
                            .spawn((Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Row,
                                justify_content: JustifyContent::FlexEnd,
                                column_gap: Val::Px(12.0),
                                ..default()
                            },))
                            .with_children(|actions| {
                                spawn_button(
                                    actions,
                                    "RETURN TO LOBBY [ESC]",
                                    BTN_SECONDARY,
                                    MAGENTA_BORDER,
                                    TvButtonAction::ReturnToLobby,
                                    None::<()>,
                                );
                                actions
                                    .spawn((
                                        Node {
                                            display: Display::Flex,
                                            ..default()
                                        },
                                        RoundNextButton,
                                    ))
                                    .with_children(|wrap| {
                                        spawn_button(
                                            wrap,
                                            "NEXT ROUND [N]",
                                            BTN_PRIMARY,
                                            GOLD_ACCENT,
                                            TvButtonAction::NextRound,
                                            None::<()>,
                                        );
                                    });
                            });
                    });
            });

            // === RULES QUICK-REFERENCE DRAWER ===
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Px(18.0),
                    bottom: Val::Px(46.0),
                    width: Val::Px(360.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(8.0),
                    padding: UiRect::all(Val::Px(16.0)),
                    border: UiRect::all(Val::Px(1.5)),
                    border_radius: BorderRadius::px(14.0, 14.0, 14.0, 14.0),
                    display: Display::None,
                    ..default()
                },
                BackgroundColor(PANEL_BG_DARK),
                BorderColor::all(CYAN_BORDER),
                RulesDrawerRoot,
            ))
            .with_children(|drawer| {
                drawer.spawn((
                    Text::new("CABO RULES & ABILITIES"),
                    TextFont::from_font_size(15.0),
                    TextColor(CYAN_BORDER),
                ));
                drawer.spawn((
                    Text::new(""),
                    TextFont::from_font_size(13.0),
                    TextColor(TEXT_PRIMARY),
                    RulesDrawerBodyText,
                ));
            });

            // === BOTTOM KEY-HINT BAR ===
            root.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|footer| {
                footer.spawn((
                    Text::new(
                        "[Enter] Start   [B] Add Bot   [N] Next Round   [Esc] Lobby   [F2] Graphics   [R] Rules   [F11] Fullscreen",
                    ),
                    TextFont::from_font_size(12.0),
                    TextColor(TEXT_MUTED),
                ));
            });
        });
}

/// Handles keyboard shortcuts for the TV host display.
pub fn handle_tv_shortcuts(
    keys: Res<ButtonInput<KeyCode>>,
    tv_state: Res<LatestTvState>,
    bridge: Res<ServerBridge>,
    mut graphics: ResMut<GraphicsSettings>,
    mut ui_state: ResMut<TvUiState>,
    mut window_q: Query<&mut Window, With<PrimaryWindow>>,
) {
    if keys.just_pressed(KeyCode::F2) {
        graphics.cycle_tier();
    }
    if keys.just_pressed(KeyCode::KeyR) {
        ui_state.show_rules = !ui_state.show_rules;
    }
    if keys.just_pressed(KeyCode::F11)
        && let Ok(mut window) = window_q.single_mut()
    {
        window.mode = match window.mode {
            WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            _ => WindowMode::Windowed,
        };
    }

    let in_lobby = tv_state
        .snapshot
        .as_ref()
        .is_none_or(|s| s.room.status == RoomStatus::Lobby);
    let in_round_end = tv_state
        .cabo_view
        .as_ref()
        .is_some_and(|v| v.phase == CaboPhase::RoundEnd);

    if in_lobby && (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space)) {
        send_cmd(&bridge, HostCommand::StartGame);
    }
    if in_lobby && keys.just_pressed(KeyCode::KeyB) {
        send_cmd(&bridge, HostCommand::AddBot { name: None });
    }
    if in_round_end && keys.just_pressed(KeyCode::KeyN) {
        send_cmd(&bridge, HostCommand::NextRound);
    }
    if !in_lobby && keys.just_pressed(KeyCode::Escape) {
        send_cmd(&bridge, HostCommand::ReturnToLobby);
    }
}

/// Synchronizes the Bevy UI overlay from [`LatestTvState`], [`GraphicsSettings`], and [`TvUiState`].
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn sync_tv_ui(
    mut commands: Commands,
    tv_state: Res<LatestTvState>,
    graphics: Res<GraphicsSettings>,
    ui_state: Res<TvUiState>,
    mut images: ResMut<Assets<Image>>,
    mut qr_cache: ResMut<QrTextureCache>,
    mut last_rev: Local<u64>,
    mut top_texts: ParamSet<(
        Query<&mut Text, With<TopRoomCodeText>>,
        Query<&mut Text, With<TopStatusText>>,
        Query<&mut Text, With<GraphicsBadgeText>>,
        Query<(&mut Text, &mut Node), With<FallbackNoticeText>>,
    )>,
    mut lobby_nodes: ParamSet<(
        Query<&mut Node, With<LobbyOverlayRoot>>,
        Query<&mut ImageNode, With<LobbyQrImage>>,
        Query<&mut Text, With<LobbyJoinUrlText>>,
        Query<&mut Text, With<LobbyMdnsUrlText>>,
        Query<&mut Text, With<LobbyRoomCodeBigText>>,
        Query<&mut Text, With<LobbyRulesSummaryText>>,
        Query<&mut Text, With<LobbyErrorText>>,
    )>,
    roster_q: Query<Entity, With<LobbyRosterContainer>>,
    mut hud_nodes: ParamSet<(
        Query<&mut Node, With<InGameHudRoot>>,
        Query<&mut Node, With<CaboAlertBanner>>,
        Query<&mut Text, With<CaboAlertText>>,
        Query<&mut Text, With<HudDeckInfoText>>,
        Query<&mut Text, With<HudStageText>>,
        Query<&mut Text, With<HudEventFeedText>>,
    )>,
    scoreboard_q: Query<Entity, With<HudScoreboardContainer>>,
    mut round_nodes: ParamSet<(
        Query<&mut Node, With<RoundOverlayRoot>>,
        Query<&mut Text, With<RoundOverlayTitleText>>,
        Query<&mut Text, With<RoundOverlaySubtitleText>>,
        Query<&mut Node, With<RoundNextButton>>,
    )>,
    standings_q: Query<Entity, With<RoundStandingsContainer>>,
    mut rules_nodes: ParamSet<(
        Query<&mut Node, With<RulesDrawerRoot>>,
        Query<&mut Text, With<RulesDrawerBodyText>>,
        Query<&mut Node, With<TopLobbyButton>>,
    )>,
) {
    // Always keep graphics badge & rules drawer visibility fresh (even if no server snapshot changed).
    if let Ok(mut text) = top_texts.p2().single_mut() {
        text.0 = format!("{} [F2]", graphics.active_tier.short_badge());
    }
    if let Ok((mut text, mut node)) = top_texts.p3().single_mut() {
        if let Some(notice) = &graphics.fallback_notice {
            text.0 = notice.clone();
            node.display = Display::Flex;
        } else {
            text.0.clear();
            node.display = Display::None;
        }
    }
    if let Ok(mut drawer) = rules_nodes.p0().single_mut() {
        drawer.display = if ui_state.show_rules {
            Display::Flex
        } else {
            Display::None
        };
    }

    if let Some(snapshot) = tv_state.snapshot.as_ref()
        && let Ok(mut body) = rules_nodes.p1().single_mut()
    {
        body.0 = format_rules_drawer(snapshot, tv_state.cabo_view.as_ref());
    }

    if *last_rev == tv_state.revision {
        return;
    }
    *last_rev = tv_state.revision;

    let Some(snapshot) = tv_state.snapshot.as_ref() else {
        return;
    };

    // Top bar room code & status
    if let Ok(mut t) = top_texts.p0().single_mut() {
        t.0 = format!("ROOM {}", snapshot.room.room_code);
    }

    let view = tv_state.cabo_view.as_ref();
    let in_lobby = snapshot.room.status == RoomStatus::Lobby || view.is_none();

    if let Ok(mut t) = top_texts.p1().single_mut() {
        t.0 = match view {
            None => "LOBBY - SCAN QR TO JOIN".to_owned(),
            Some(v) => match v.phase {
                CaboPhase::InitialPeek => {
                    format!("ROUND {} - INITIAL PEEK (LOOK AT 2 CARDS)", v.round_number)
                }
                CaboPhase::Playing => {
                    let active_name = player_name(v, &v.active_player_id);
                    format!("ROUND {} - {}'S TURN", v.round_number, active_name)
                }
                CaboPhase::RoundEnd => format!("ROUND {} COMPLETE", v.round_number),
                CaboPhase::GameOver => "MATCH COMPLETE".to_owned(),
            },
        };
    }

    if let Ok(mut top_lobby_btn) = rules_nodes.p2().single_mut() {
        top_lobby_btn.display = if in_lobby {
            Display::None
        } else {
            Display::Flex
        };
    }

    // --- Lobby overlay ---
    if let Ok(mut n) = lobby_nodes.p0().single_mut() {
        n.display = if in_lobby {
            Display::Flex
        } else {
            Display::None
        };
    }

    if in_lobby {
        ensure_qr_texture(&snapshot.primary_join_url, &mut images, &mut qr_cache);
        if let (Some(handle), Ok(mut img_node)) = (&qr_cache.handle, lobby_nodes.p1().single_mut())
        {
            img_node.image = handle.clone();
        }
        if let Ok(mut url_t) = lobby_nodes.p2().single_mut() {
            url_t.0 = snapshot.primary_join_url.clone();
        }
        if let Ok(mut mdns_t) = lobby_nodes.p3().single_mut() {
            mdns_t.0 = snapshot
                .mdns_url
                .as_deref()
                .map(|m| format!("or {m}"))
                .unwrap_or_default();
        }
        if let Ok(mut code_t) = lobby_nodes.p4().single_mut() {
            code_t.0 = format!("CODE: {}", snapshot.room.room_code);
        }
        if let Ok(mut rules_t) = lobby_nodes.p5().single_mut() {
            rules_t.0 = format_lobby_rules_summary(snapshot);
        }
        if let Ok(mut err_t) = lobby_nodes.p6().single_mut() {
            err_t.0 = tv_state.last_error.clone().unwrap_or_default();
        }

        if let Ok(container) = roster_q.single() {
            commands.entity(container).despawn_children();
            commands.entity(container).with_children(|list| {
                if snapshot.room.players.is_empty() {
                    list.spawn((
                        Text::new(
                            "Waiting for players to scan the QR code or press [B] for a bot.",
                        ),
                        TextFont::from_font_size(13.0),
                        TextColor(TEXT_MUTED),
                    ));
                }
                for p in &snapshot.room.players {
                    let av = p.avatar.clamped();
                    let dot_color = Color::srgb_u8(av.rgb[0], av.rgb[1], av.rgb[2]);
                    let mut tag = Vec::new();
                    if p.is_host {
                        tag.push("HOST");
                    }
                    if p.is_bot {
                        tag.push("BOT");
                    }
                    if !p.connected {
                        tag.push("OFFLINE");
                    }
                    let tag_str = if tag.is_empty() {
                        String::new()
                    } else {
                        format!("[{}]", tag.join(" "))
                    };

                    list.spawn((
                        Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(7.0)),
                            border_radius: BorderRadius::px(8.0, 8.0, 8.0, 8.0),
                            ..default()
                        },
                        BackgroundColor(PANEL_BG_DARK),
                    ))
                    .with_children(|row| {
                        row.spawn((Node {
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(10.0),
                            ..default()
                        },))
                            .with_children(|left| {
                                left.spawn((
                                    Node {
                                        width: Val::Px(14.0),
                                        height: Val::Px(14.0),
                                        border_radius: BorderRadius::MAX,
                                        ..default()
                                    },
                                    BackgroundColor(dot_color),
                                ));
                                left.spawn((
                                    Text::new(p.name.clone()),
                                    TextFont::from_font_size(15.0),
                                    TextColor(TEXT_PRIMARY),
                                ));
                                if !tag_str.is_empty() {
                                    left.spawn((
                                        Text::new(tag_str),
                                        TextFont::from_font_size(11.0),
                                        TextColor(GOLD_ACCENT),
                                    ));
                                }
                            });
                        if p.is_bot {
                            spawn_button(
                                row,
                                "X",
                                BTN_DANGER,
                                Color::NONE,
                                TvButtonAction::RemoveBot(p.id.clone()),
                                None::<()>,
                            );
                        }
                    });
                }
            });
        }
    }

    // --- In-game HUD ---
    if let Ok(mut n) = hud_nodes.p0().single_mut() {
        n.display = if !in_lobby {
            Display::Flex
        } else {
            Display::None
        };
    }

    if let Some(v) = view {
        let cabo_active = v.cabo_caller_id.is_some() && v.phase == CaboPhase::Playing;
        if let Ok(mut banner) = hud_nodes.p1().single_mut() {
            banner.display = if cabo_active {
                Display::Flex
            } else {
                Display::None
            };
        }
        if cabo_active
            && let Some(caller_id) = &v.cabo_caller_id
            && let Ok(mut alert_t) = hud_nodes.p2().single_mut()
        {
            let turns_left = v
                .turns_remaining_after_cabo
                .map(|n| format!(" - {n} turn(s) left"))
                .unwrap_or_default();
            alert_t.0 = format!("CABO CALLED BY {}{turns_left}", player_name(v, caller_id));
        }

        if let Ok(mut deck_t) = hud_nodes.p3().single_mut() {
            let discard_lbl = v
                .discard_top
                .map(|d| d.to_string())
                .unwrap_or_else(|| "-".to_owned());
            deck_t.0 = format!(
                "DECK: {}   |   DISCARD: {} ({})",
                v.deck_count, v.discard_count, discard_lbl
            );
        }

        if let Ok(mut stage_t) = hud_nodes.p4().single_mut() {
            stage_t.0 = format_turn_stage(v);
        }

        if let Ok(mut feed_t) = hud_nodes.p5().single_mut() {
            feed_t.0 = snapshot
                .recent_events
                .last()
                .map(|ev| ev.summary.clone())
                .unwrap_or_else(|| "Match in progress".to_owned());
        }

        if let Ok(sb_container) = scoreboard_q.single() {
            commands.entity(sb_container).despawn_children();
            commands.entity(sb_container).with_children(|list| {
                for p in &v.players {
                    let is_active = v.phase == CaboPhase::Playing && p.id == v.active_player_id;
                    let av = p.avatar.clamped();
                    let dot_color = Color::srgb_u8(av.rgb[0], av.rgb[1], av.rgb[2]);
                    let row_bg = if is_active {
                        Color::srgba(0.12, 0.24, 0.42, 0.92)
                    } else {
                        PANEL_BG_DARK
                    };
                    let status_hint = if v.phase == CaboPhase::InitialPeek {
                        if p.initial_ready { " [READY]" } else { "" }
                    } else if p.called_cabo {
                        " [CABO]"
                    } else if is_active {
                        " <-"
                    } else {
                        ""
                    };
                    list.spawn((
                        Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                            border_radius: BorderRadius::px(6.0, 6.0, 6.0, 6.0),
                            border: UiRect::all(Val::Px(if is_active { 1.0 } else { 0.0 })),
                            ..default()
                        },
                        BackgroundColor(row_bg),
                        BorderColor::all(if is_active { GOLD_ACCENT } else { Color::NONE }),
                    ))
                    .with_children(|row| {
                        row.spawn((Node {
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(8.0),
                            ..default()
                        },))
                            .with_children(|left| {
                                left.spawn((
                                    Node {
                                        width: Val::Px(10.0),
                                        height: Val::Px(10.0),
                                        border_radius: BorderRadius::MAX,
                                        ..default()
                                    },
                                    BackgroundColor(dot_color),
                                ));
                                left.spawn((
                                    Text::new(format!("{}{}", p.name, status_hint)),
                                    TextFont::from_font_size(13.0),
                                    TextColor(if is_active { GOLD_ACCENT } else { TEXT_PRIMARY }),
                                ));
                            });
                        let resets = if p.resets_used > 0 {
                            format!("{} pts (R{})", p.total_score, p.resets_used)
                        } else {
                            format!("{} pts", p.total_score)
                        };
                        row.spawn((
                            Text::new(resets),
                            TextFont::from_font_size(13.0),
                            TextColor(TEXT_MUTED),
                        ));
                    });
                }
            });
        }
    }

    // --- RoundEnd / GameOver overlay ---
    let show_round_overlay = matches!(
        view.map(|v| v.phase),
        Some(CaboPhase::RoundEnd | CaboPhase::GameOver)
    );
    if let Ok(mut n) = round_nodes.p0().single_mut() {
        n.display = if show_round_overlay {
            Display::Flex
        } else {
            Display::None
        };
    }

    if show_round_overlay && let Some(v) = view {
        let is_game_over = v.phase == CaboPhase::GameOver;
        if let Ok(mut title) = round_nodes.p1().single_mut() {
            title.0 = if is_game_over {
                let winners: Vec<&str> = v.winner_ids.iter().map(|id| player_name(v, id)).collect();
                if winners.is_empty() {
                    "MATCH COMPLETE".to_owned()
                } else {
                    format!("CHAMPION: {}", winners.join(", "))
                }
            } else {
                format!("ROUND {} COMPLETE", v.round_number)
            };
        }

        if let Ok(mut subtitle) = round_nodes.p2().single_mut() {
            subtitle.0 = format_round_highlights(v);
        }

        if let Ok(mut next_wrap) = round_nodes.p3().single_mut() {
            next_wrap.display = if is_game_over {
                Display::None
            } else {
                Display::Flex
            };
        }

        if let Ok(standings) = standings_q.single() {
            commands.entity(standings).despawn_children();
            commands.entity(standings).with_children(|list| {
                if let Some(summary) = &v.last_round_summary {
                    for r in &summary.player_results {
                        let cards_str = r
                            .cards
                            .iter()
                            .map(u8::to_string)
                            .collect::<Vec<_>>()
                            .join(", ");
                        let badge = if r.reset_triggered {
                            " [RESET]"
                        } else if r.is_winner {
                            " [LOW]"
                        } else {
                            ""
                        };
                        let bg = if r.is_winner {
                            Color::srgba(0.10, 0.28, 0.22, 0.92)
                        } else {
                            PANEL_BG
                        };
                        list.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Row,
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                                border_radius: BorderRadius::px(8.0, 8.0, 8.0, 8.0),
                                ..default()
                            },
                            BackgroundColor(bg),
                        ))
                        .with_children(|row| {
                            row.spawn((
                                Text::new(format!("{}{badge}  [{}]", r.name, cards_str)),
                                TextFont::from_font_size(14.0),
                                TextColor(TEXT_PRIMARY),
                            ));
                            row.spawn((
                                Text::new(format!(
                                    "sum {}  |  +{}  |  total {}",
                                    r.raw_sum, r.round_delta, r.new_total
                                )),
                                TextFont::from_font_size(14.0),
                                TextColor(if r.reset_triggered {
                                    CYAN_BORDER
                                } else {
                                    GOLD_ACCENT
                                }),
                            ));
                        });
                    }
                }
            });
        }
    }
}

fn ensure_qr_texture(url: &str, images: &mut Assets<Image>, cache: &mut QrTextureCache) {
    if cache.encoded_url.as_deref() == Some(url) && cache.handle.is_some() {
        return;
    }
    match render_qr_rgba(url, DEFAULT_QR_MODULE_SCALE, DEFAULT_QR_QUIET_MODULES) {
        Ok(buffer) => {
            let handle = images.add(qr_to_bevy_image(&buffer));
            cache.encoded_url = Some(url.to_owned());
            cache.handle = Some(handle);
        }
        Err(err) => {
            tracing::warn!("Failed to generate lobby QR image for '{url}': {err}");
        }
    }
}

fn spawn_button(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    bg: Color,
    border: Color,
    action: TvButtonAction,
    label_marker: Option<impl Bundle>,
) {
    let base_bg = bg;
    let hover_bg = lighten_color(bg, 0.12);
    let mut entity = parent.spawn((
        Node {
            padding: UiRect::axes(Val::Px(13.0), Val::Px(8.0)),
            border: UiRect::all(Val::Px(1.5)),
            border_radius: BorderRadius::px(9.0, 9.0, 9.0, 9.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(base_bg),
        BorderColor::all(border),
        action,
    ));

    entity.with_children(|b| {
        if let Some(marker) = label_marker {
            b.spawn((
                Text::new(label),
                TextFont::from_font_size(13.0),
                TextColor(TEXT_PRIMARY),
                marker,
            ));
        } else {
            b.spawn((
                Text::new(label),
                TextFont::from_font_size(13.0),
                TextColor(TEXT_PRIMARY),
            ));
        }
    });

    entity.observe(
        move |_click: On<PointerClick>,
              action_q: Query<&TvButtonAction>,
              bridge: Res<ServerBridge>,
              mut graphics: ResMut<GraphicsSettings>,
              mut ui_state: ResMut<TvUiState>| {
            let target = _click.event_target();
            if let Ok(act) = action_q.get(target) {
                match act {
                    TvButtonAction::StartGame => send_cmd(&bridge, HostCommand::StartGame),
                    TvButtonAction::AddBot => send_cmd(&bridge, HostCommand::AddBot { name: None }),
                    TvButtonAction::RemoveBot(bot_id) => send_cmd(
                        &bridge,
                        HostCommand::RemoveBot {
                            bot_id: bot_id.clone(),
                        },
                    ),
                    TvButtonAction::NextRound => send_cmd(&bridge, HostCommand::NextRound),
                    TvButtonAction::ReturnToLobby => send_cmd(&bridge, HostCommand::ReturnToLobby),
                    TvButtonAction::CycleGraphics => graphics.cycle_tier(),
                    TvButtonAction::ToggleRules => ui_state.show_rules = !ui_state.show_rules,
                }
            }
        },
    );
    entity.observe(
        move |over: On<PointerOver>, mut bg_q: Query<&mut BackgroundColor>| {
            if let Ok(mut bg_col) = bg_q.get_mut(over.event_target()) {
                bg_col.0 = hover_bg;
            }
        },
    );
    entity.observe(
        move |out: On<PointerOut>, mut bg_q: Query<&mut BackgroundColor>| {
            if let Ok(mut bg_col) = bg_q.get_mut(out.event_target()) {
                bg_col.0 = base_bg;
            }
        },
    );
}

fn send_cmd(bridge: &ServerBridge, cmd: HostCommand) {
    if let Err(err) = bridge.send_host_command(cmd) {
        tracing::warn!("Host command failed: {err}");
    }
}

fn lighten_color(color: Color, delta: f32) -> Color {
    let srgba = color.to_srgba();
    Color::srgba(
        (srgba.red + delta).min(1.0),
        (srgba.green + delta).min(1.0),
        (srgba.blue + delta).min(1.0),
        srgba.alpha,
    )
}

fn player_name<'a>(view: &'a CaboTvView, id: &PlayerId) -> &'a str {
    view.players
        .iter()
        .find(|p| &p.id == id)
        .map(|p| p.name.as_str())
        .unwrap_or("Unknown")
}

fn format_turn_stage(view: &CaboTvView) -> String {
    if view.phase == CaboPhase::InitialPeek {
        return "STAGE: Secretly peek 2 cards".to_owned();
    }
    let stage = match view.turn_stage {
        TurnStage::ChooseAction => "Draw or Call CABO",
        TurnStage::DecideDrawnCard => "Keep or Discard drawn card",
        TurnStage::PlaceDiscardCard => "Place drawn discard card",
        TurnStage::AbilityPeekOwn => "Ability: PEEK OWN (7-8)",
        TurnStage::AbilitySpyOther => "Ability: SPY OTHER (9-10)",
        TurnStage::AbilitySwap => "Ability: SWAP CARDS (11-12)",
    };
    let ability = match view.pending_ability {
        Some(CardAbility::PeekOwn) => " [PEEK]",
        Some(CardAbility::SpyOther) => " [SPY]",
        Some(CardAbility::Swap) => " [SWAP]",
        None => "",
    };
    format!("STAGE: {stage}{ability}")
}

fn format_round_highlights(view: &CaboTvView) -> String {
    let Some(summary) = &view.last_round_summary else {
        return String::new();
    };
    let mut parts = Vec::new();
    if let Some(kamikaze_id) = &summary.kamikaze_player {
        parts.push(format!(
            "KAMIKAZE by {}! (0 pts / +50 opponents)",
            player_name(view, kamikaze_id)
        ));
    }
    if let Some(caller_id) = &summary.cabo_caller {
        let outcome = if summary.cabo_success == Some(true) {
            "SUCCEEDED"
        } else {
            "FAILED (+penalty)"
        };
        parts.push(format!(
            "CABO by {} {outcome}",
            player_name(view, caller_id)
        ));
    }
    if summary.deck_depleted {
        parts.push("Deck depleted!".to_owned());
    }
    parts.join("  |  ")
}

fn format_lobby_rules_summary(snapshot: &TvSnapshot) -> String {
    let preset_name = snapshot
        .room
        .active_preset_id
        .as_deref()
        .and_then(|id| snapshot.presets.iter().find(|p| p.id == id))
        .map(|p| p.name.as_str())
        .unwrap_or("Custom Rules");

    if let Ok(rules) = CaboRules::from_map(&snapshot.room.active_rules) {
        let mode = match rules.end_mode {
            CaboEndMode::ScoreLimit => format!("First over {} pts", rules.target_score),
            CaboEndMode::FixedRounds => format!("{} rounds", rules.fixed_rounds),
        };
        let reset = if rules.exact_reset_enabled {
            format!(
                "Reset {}->{} (x{})",
                rules.target_score, rules.exact_reset_target, rules.max_resets_per_game
            )
        } else {
            "No reset".to_owned()
        };
        let kamikaze = if rules.kamikaze_enabled {
            "Kamikaze ON"
        } else {
            "Kamikaze OFF"
        };
        format!(
            "Preset: {preset_name}\n{mode} | Fail +{} | {reset} | {kamikaze}",
            rules.cabo_fail_penalty
        )
    } else {
        format!("Preset: {preset_name}")
    }
}

fn format_rules_drawer(snapshot: &TvSnapshot, view: Option<&CaboTvView>) -> String {
    let rules = view
        .map(|v| v.rules.clone())
        .or_else(|| CaboRules::from_map(&snapshot.room.active_rules).ok())
        .unwrap_or_default();

    let mode = match rules.end_mode {
        CaboEndMode::ScoreLimit => {
            format!("Score Limit (ends strictly above {})", rules.target_score)
        }
        CaboEndMode::FixedRounds => format!("Fixed Rounds ({} rounds)", rules.fixed_rounds),
    };
    format!(
        "Mode: {mode}\n\
         Failed CABO penalty: +{}\n\
         Exact reset: {}\n\
         Kamikaze [12,12,13,13]: {}\n\n\
         Card Abilities (when drawn from deck & discarded):\n\
         - 7 / 8  : Peek at one of your own cards\n\
         - 9 / 10 : Spy on one opponent card\n\
         - 11 / 12: Swap a card with an opponent\n\
         - Goal   : Finish with the lowest card sum!",
        rules.cabo_fail_penalty,
        if rules.exact_reset_enabled {
            format!(
                "{} -> {} (max {}x)",
                rules.target_score, rules.exact_reset_target, rules.max_resets_per_game
            )
        } else {
            "Disabled".to_owned()
        },
        if rules.kamikaze_enabled {
            "ON (0 pts / opponents +50)"
        } else {
            "OFF"
        }
    )
}
