use crate::bridge::{LatestTvState, ServerBridge, resolve_game_title};
use crate::graphics::GraphicsSettings;
use crate::qr::{
    DEFAULT_QR_MODULE_SCALE, DEFAULT_QR_QUIET_MODULES, QrTextureCache, qr_to_bevy_image,
    render_qr_rgba,
};
use crate::scene::parse_hex_color;
use bevy::picking::events::{PointerClick, PointerOut, PointerOver};
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode};
use platform_core::{
    HostCommand, PlayerId, RoomStatus, RuleValue, TableSceneSpec, TvSnapshot, VisualPackSummary,
};

/// Local UI toggle state for the TV host overlay.
#[derive(Resource, Default)]
pub struct TvUiState {
    pub show_rules: bool,
    pub show_settings: bool,
    pub combine_source: Option<PlayerId>,
}

/// Interactive button actions handled via Bevy 0.20 pointer click observers.
#[derive(Component, Clone, Debug)]
pub enum TvButtonAction {
    StartGame,
    AddBot,
    RemoveBot(PlayerId),
    KickPlayer(PlayerId),
    ReplaceWithBot(PlayerId),
    StartCombine(PlayerId),
    ConfirmCombine {
        primary: PlayerId,
        secondary: PlayerId,
    },
    CancelCombine,
    NextRound,
    ReturnToLobby,
    CycleGraphics,
    ToggleRules,
    ToggleSettings,
    ToggleMasterMute,
    ToggleShadows,
    ToggleCameraFollow,
    ToggleReducedMotion,
    ToggleNarrator,
    SfxVolDown,
    SfxVolUp,
    AmbVolDown,
    AmbVolUp,
    TestSound,
    SelectGame(String),
    ClearSelectedGame,
}

#[derive(Component)]
pub struct SettingsModalRoot;
#[derive(Component)]
pub struct SettingsGraphicsText;
#[derive(Component)]
pub struct SettingsAudioText;
#[derive(Component)]
pub struct SettingsControllersText;

#[derive(Component)]
pub struct ControllerHudRoot;
#[derive(Component)]
pub struct ControllerHudText;
#[derive(Component)]
pub struct FooterShortcutsText;
#[derive(Component)]
pub struct LobbyAddBotBtnText;
#[derive(Component)]
pub struct LobbyStartBtnText;
#[derive(Component)]
pub struct TopRulesBtnText;
#[derive(Component)]
pub struct TopSettingsBtnText;
#[derive(Component)]
pub struct TopLobbyBtnText;
#[derive(Component)]
pub struct LobbyGamePickerContainer;

#[derive(Component)]
pub struct TopBrandText;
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
pub struct LobbyHeaderText;
#[derive(Component)]
pub struct LobbyPackBadge;
#[derive(Component)]
pub struct LobbyPackBadgeText;
#[derive(Component)]
pub struct LobbyRosterContainer;
#[derive(Component)]
pub struct LobbySpectatorsText;
#[derive(Component)]
pub struct LobbyRulesSummaryText;
#[derive(Component)]
pub struct LobbyErrorText;

#[derive(Component)]
pub struct InGameHudRoot;
#[derive(Component)]
pub struct SceneBanner;
#[derive(Component)]
pub struct SceneBannerText;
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
pub struct RulesDrawerTitleText;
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

/// Spawns the complete game-agnostic game-show TV UI overlay hierarchy.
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
            // === TOP BAR (razor-thin single-line header) ===
            root.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(10.0),
                    flex_wrap: FlexWrap::NoWrap,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|bar| {
                // Brand + game title + room code pill
                bar.spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(10.0),
                        padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                        border: UiRect::all(Val::Px(1.2)),
                        border_radius: BorderRadius::px(999.0, 999.0, 999.0, 999.0),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.035, 0.04, 0.10, 0.78)),
                    BorderColor::all(CYAN_BORDER),
                ))
                .with_children(|p| {
                    p.spawn((
                        Text::new("OFFLINE ARENA"),
                        TextFont::from_font_size(14.5),
                        TextColor(TEXT_PRIMARY),
                        TopBrandText,
                    ));
                    p.spawn((
                        Text::new("----"),
                        TextFont::from_font_size(13.5),
                        TextColor(GOLD_ACCENT),
                        TopRoomCodeText,
                    ));
                });

                // Center phase/status pill
                bar.spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                        border: UiRect::all(Val::Px(1.2)),
                        border_radius: BorderRadius::px(999.0, 999.0, 999.0, 999.0),
                        flex_shrink: 1.0,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.035, 0.04, 0.10, 0.78)),
                    BorderColor::all(MAGENTA_BORDER),
                ))
                .with_children(|p| {
                    p.spawn((
                        Text::new("LOBBY - SCAN QR TO JOIN"),
                        TextFont::from_font_size(13.5),
                        TextColor(TEXT_PRIMARY),
                        TopStatusText,
                    ));
                });

                // Right compact controls
                bar.spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(6.0),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|controls| {
                    spawn_button(
                        controls,
                        "GFX [F2]",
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
                        Some(TopRulesBtnText),
                    );
                    spawn_button(
                        controls,
                        "SET [S]",
                        BTN_SECONDARY,
                        CYAN_BORDER,
                        TvButtonAction::ToggleSettings,
                        Some(TopSettingsBtnText),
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
                                "LOBBY",
                                BTN_DANGER,
                                MAGENTA_BORDER,
                                TvButtonAction::ReturnToLobby,
                                Some(TopLobbyBtnText),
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

            // === LIVING 3D LOBBY OVERLAY (compact right rail leaves ~70% open for 3D table & avatars!) ===
            root.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::FlexEnd,
                    align_items: AlignItems::Stretch,
                    margin: UiRect::vertical(Val::Px(8.0)),
                    display: Display::Flex,
                    ..default()
                },
                Pickable::IGNORE,
                LobbyOverlayRoot,
            ))
            .with_children(|lobby| {
                // Single sleek glassmorphic right rail (QR + URL + Game Picker + Roster + Start)
                lobby
                    .spawn((
                        Node {
                            width: Val::Px(348.0),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(8.0),
                            padding: UiRect::all(Val::Px(14.0)),
                            border: UiRect::all(Val::Px(1.5)),
                            border_radius: BorderRadius::px(18.0, 18.0, 18.0, 18.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.032, 0.036, 0.092, 0.84)),
                        BorderColor::all(CYAN_BORDER),
                    ))
                    .with_children(|rail| {
                        // Compact QR + Join URL row
                        rail.spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(12.0),
                            ..default()
                        })
                        .with_children(|qr_row| {
                            qr_row
                                .spawn((
                                    Node {
                                        width: Val::Px(118.0),
                                        height: Val::Px(118.0),
                                        padding: UiRect::all(Val::Px(6.0)),
                                        justify_content: JustifyContent::Center,
                                        align_items: AlignItems::Center,
                                        border_radius: BorderRadius::px(10.0, 10.0, 10.0, 10.0),
                                        flex_shrink: 0.0,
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

                            qr_row
                                .spawn(Node {
                                    flex_direction: FlexDirection::Column,
                                    row_gap: Val::Px(3.0),
                                    flex_shrink: 1.0,
                                    ..default()
                                })
                                .with_children(|info| {
                                    info.spawn((
                                        Text::new("SCAN TO JOIN"),
                                        TextFont::from_font_size(12.0),
                                        TextColor(CYAN_BORDER),
                                    ));
                                    info.spawn((
                                        Text::new("http://localhost:8080"),
                                        TextFont::from_font_size(12.5),
                                        TextColor(TEXT_PRIMARY),
                                        LobbyJoinUrlText,
                                    ));
                                    info.spawn((
                                        Text::new(""),
                                        TextFont::from_font_size(10.5),
                                        TextColor(TEXT_MUTED),
                                        LobbyMdnsUrlText,
                                    ));
                                    info.spawn((
                                        Text::new("CODE: ----"),
                                        TextFont::from_font_size(17.0),
                                        TextColor(GOLD_ACCENT),
                                        LobbyRoomCodeBigText,
                                    ));
                                });
                        });

                        // Header + Visual Pack Badge
                        rail.spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(6.0),
                            ..default()
                        })
                        .with_children(|header| {
                            header.spawn((
                                Text::new("LOBBY (0 / 8)"),
                                TextFont::from_font_size(14.5),
                                TextColor(MAGENTA_BORDER),
                                LobbyHeaderText,
                            ));
                            header
                                .spawn((
                                    Node {
                                        padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                                        border: UiRect::all(Val::Px(1.0)),
                                        border_radius: BorderRadius::px(6.0, 6.0, 6.0, 6.0),
                                        display: Display::None,
                                        ..default()
                                    },
                                    BackgroundColor(PANEL_BG_DARK),
                                    BorderColor::all(GOLD_ACCENT),
                                    LobbyPackBadge,
                                ))
                                .with_children(|badge| {
                                    badge.spawn((
                                        Text::new(""),
                                        TextFont::from_font_size(10.0),
                                        TextColor(GOLD_ACCENT),
                                        LobbyPackBadgeText,
                                    ));
                                });
                        });

                        // Compact Game Picker grid
                        rail.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Row,
                                flex_wrap: FlexWrap::Wrap,
                                column_gap: Val::Px(5.0),
                                row_gap: Val::Px(5.0),
                                ..default()
                            },
                            LobbyGamePickerContainer,
                        ));

                        // Compact Player Roster
                        rail.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(4.0),
                                flex_grow: 1.0,
                                ..default()
                            },
                            LobbyRosterContainer,
                        ));

                        rail.spawn((
                            Text::new(""),
                            TextFont::from_font_size(11.0),
                            TextColor(TEXT_MUTED),
                            Node {
                                display: Display::None,
                                ..default()
                            },
                            LobbySpectatorsText,
                        ));

                        rail.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                padding: UiRect::all(Val::Px(8.0)),
                                border_radius: BorderRadius::px(8.0, 8.0, 8.0, 8.0),
                                ..default()
                            },
                            BackgroundColor(PANEL_BG_DARK),
                        ))
                        .with_children(|rules_box| {
                            rules_box.spawn((
                                Text::new("Select a game to preview the live 3D stage."),
                                TextFont::from_font_size(11.5),
                                TextColor(TEXT_MUTED),
                                LobbyRulesSummaryText,
                            ));
                        });
                        rail.spawn((
                            Text::new(""),
                            TextFont::from_font_size(11.5),
                            TextColor(Color::srgb(1.0, 0.45, 0.45)),
                            LobbyErrorText,
                        ));
                        rail.spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            column_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|row| {
                            spawn_button(
                                row,
                                "ADD BOT [B]",
                                BTN_SECONDARY,
                                CYAN_BORDER,
                                TvButtonAction::AddBot,
                                Some(LobbyAddBotBtnText),
                            );
                            spawn_button(
                                row,
                                "START [ENTER]",
                                BTN_PRIMARY,
                                GOLD_ACCENT,
                                TvButtonAction::StartGame,
                                Some(LobbyStartBtnText),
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
                // Top area: sleek Catan/PlayLink horizontal player portrait strip + compact deck pill + dynamic banner.
                hud.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: Val::Px(8.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|top_stack| {
                    top_stack
                        .spawn((
                            Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Row,
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                flex_wrap: FlexWrap::Wrap,
                                column_gap: Val::Px(10.0),
                                row_gap: Val::Px(6.0),
                                ..default()
                            },
                            Pickable::IGNORE,
                            HudScoreboardContainer,
                        ));

                    // Compact horizontal deck / turn / direction pill + scene alert banner row
                    top_stack
                        .spawn((
                            Node {
                                flex_direction: FlexDirection::Row,
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(12.0),
                                ..default()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_children(|pill_row| {
                            pill_row
                                .spawn((
                                    Node {
                                        flex_direction: FlexDirection::Row,
                                        align_items: AlignItems::Center,
                                        column_gap: Val::Px(12.0),
                                        padding: UiRect::axes(Val::Px(14.0), Val::Px(5.0)),
                                        border: UiRect::all(Val::Px(1.0)),
                                        border_radius: BorderRadius::px(999.0, 999.0, 999.0, 999.0),
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgba(0.035, 0.04, 0.095, 0.78)),
                                    BorderColor::all(Color::srgba(0.0, 0.84, 1.0, 0.45)),
                                ))
                                .with_children(|info| {
                                    info.spawn((
                                        Text::new("DECK: -- | DISCARD: --"),
                                        TextFont::from_font_size(12.5),
                                        TextColor(TEXT_PRIMARY),
                                        HudDeckInfoText,
                                    ));
                                    info.spawn((
                                        Text::new("PHASE: --"),
                                        TextFont::from_font_size(12.0),
                                        TextColor(CYAN_BORDER),
                                        HudStageText,
                                    ));
                                });

                            pill_row
                                .spawn((
                                    Node {
                                        padding: UiRect::axes(Val::Px(18.0), Val::Px(6.0)),
                                        border: UiRect::all(Val::Px(2.0)),
                                        border_radius: BorderRadius::px(999.0, 999.0, 999.0, 999.0),
                                        display: Display::None,
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgba(0.18, 0.08, 0.24, 0.92)),
                                    BorderColor::all(GOLD_ACCENT),
                                    SceneBanner,
                                ))
                                .with_children(|banner| {
                                    banner.spawn((
                                        Text::new(""),
                                        TextFont::from_font_size(15.5),
                                        TextColor(GOLD_ACCENT),
                                        SceneBannerText,
                                    ));
                                });
                        });
                });

                // Centered cinematic action subtitle above footer
                hud.spawn((
                    Node {
                        align_self: AlignSelf::Center,
                        max_width: Val::Px(760.0),
                        padding: UiRect::axes(Val::Px(20.0), Val::Px(8.0)),
                        border: UiRect::all(Val::Px(1.5)),
                        border_radius: BorderRadius::px(999.0, 999.0, 999.0, 999.0),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.03, 0.035, 0.08, 0.82)),
                    BorderColor::all(Color::srgba(1.0, 0.82, 0.28, 0.45)),
                ))
                .with_children(|feed| {
                    feed.spawn((
                        Text::new("Waiting for action..."),
                        TextFont::from_font_size(14.5),
                        TextColor(TEXT_PRIMARY),
                        HudEventFeedText,
                    ));
                });
            });

            // === PODIUM / ROUND END / GAME OVER OVERLAY ===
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
                BackgroundColor(Color::srgba(0.015, 0.015, 0.05, 0.64)),
                RoundOverlayRoot,
            ))
            .with_children(|backdrop| {
                backdrop
                    .spawn((
                        Node {
                            width: Val::Px(700.0),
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
                    width: Val::Px(380.0),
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
                    Text::new("GAME RULES"),
                    TextFont::from_font_size(15.0),
                    TextColor(CYAN_BORDER),
                    RulesDrawerTitleText,
                ));
                drawer.spawn((
                    Text::new(""),
                    TextFont::from_font_size(13.0),
                    TextColor(TEXT_PRIMARY),
                    RulesDrawerBodyText,
                ));
            });

            // === LIVE CONTROLLER DETECTION & BUTTON FEEDBACK BADGE ===
            root.spawn((
                Node {
                    align_self: AlignSelf::FlexEnd,
                    padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                    margin: UiRect::bottom(Val::Px(6.0)),
                    border: UiRect::all(Val::Px(1.5)),
                    border_radius: BorderRadius::px(999.0, 999.0, 999.0, 999.0),
                    display: Display::None,
                    ..default()
                },
                BackgroundColor(PANEL_BG_DARK),
                BorderColor::all(CYAN_BORDER),
                ControllerHudRoot,
            ))
            .with_children(|pad_pill| {
                pad_pill.spawn((
                    Text::new("CONTROLLER READY"),
                    TextFont::from_font_size(12.0),
                    TextColor(TEXT_PRIMARY),
                    ControllerHudText,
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
                        "[Enter] Start   [B] Add Bot   [N] Next Round   [Esc] Lobby   [F2] Graphics   [R] Rules   [S] Settings   [F11] Fullscreen",
                    ),
                    TextFont::from_font_size(12.0),
                    TextColor(TEXT_MUTED),
                    FooterShortcutsText,
                ));
            });

            // === GLOBAL SETTINGS MODAL ===
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    right: Val::Px(0.0),
                    top: Val::Px(0.0),
                    bottom: Val::Px(0.0),
                    display: Display::None,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.02, 0.02, 0.06, 0.72)),
                ZIndex(20),
                SettingsModalRoot,
            ))
            .with_children(|backdrop| {
                backdrop
                    .spawn((
                        Node {
                            width: Val::Px(540.0),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(12.0),
                            padding: UiRect::all(Val::Px(22.0)),
                            border: UiRect::all(Val::Px(2.0)),
                            border_radius: BorderRadius::px(16.0, 16.0, 16.0, 16.0),
                            ..default()
                        },
                        BackgroundColor(PANEL_BG_DARK),
                        BorderColor::all(CYAN_BORDER),
                    ))
                    .with_children(|card| {
                        card.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|hdr| {
                            hdr.spawn((
                                Text::new("STUDIO SETTINGS"),
                                TextFont::from_font_size(20.0),
                                TextColor(TEXT_PRIMARY),
                            ));
                            spawn_button(
                                hdr,
                                "DONE [S]",
                                BTN_PRIMARY,
                                CYAN_BORDER,
                                TvButtonAction::ToggleSettings,
                                None::<()>,
                            );
                        });

                        card.spawn((
                            Text::new("Graphics: High"),
                            TextFont::from_font_size(14.0),
                            TextColor(TEXT_MUTED),
                            SettingsGraphicsText,
                        ));
                        card.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(8.0),
                            row_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|row| {
                            spawn_button(row, "CYCLE TIER", BTN_SECONDARY, CYAN_BORDER, TvButtonAction::CycleGraphics, None::<()>);
                            spawn_button(row, "SHADOWS", BTN_SECONDARY, CYAN_BORDER, TvButtonAction::ToggleShadows, None::<()>);
                            spawn_button(row, "CAM FOLLOW", BTN_SECONDARY, CYAN_BORDER, TvButtonAction::ToggleCameraFollow, None::<()>);
                            spawn_button(row, "REDUCED MOTION", BTN_SECONDARY, CYAN_BORDER, TvButtonAction::ToggleReducedMotion, None::<()>);
                        });

                        card.spawn((
                            Text::new("Audio: SFX 85% | Ambience 25% | Narrator ON"),
                            TextFont::from_font_size(14.0),
                            TextColor(TEXT_MUTED),
                            SettingsAudioText,
                        ));
                        card.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(8.0),
                            row_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|row| {
                            spawn_button(row, "MUTE ALL", BTN_DANGER, MAGENTA_BORDER, TvButtonAction::ToggleMasterMute, None::<()>);
                            spawn_button(row, "SFX -", BTN_SECONDARY, CYAN_BORDER, TvButtonAction::SfxVolDown, None::<()>);
                            spawn_button(row, "SFX +", BTN_SECONDARY, CYAN_BORDER, TvButtonAction::SfxVolUp, None::<()>);
                            spawn_button(row, "AMB -", BTN_SECONDARY, CYAN_BORDER, TvButtonAction::AmbVolDown, None::<()>);
                            spawn_button(row, "AMB +", BTN_SECONDARY, CYAN_BORDER, TvButtonAction::AmbVolUp, None::<()>);
                            spawn_button(row, "NARRATOR", BTN_SECONDARY, CYAN_BORDER, TvButtonAction::ToggleNarrator, None::<()>);
                            spawn_button(row, "TEST SFX", BTN_PRIMARY, CYAN_BORDER, TvButtonAction::TestSound, None::<()>);
                        });

                        card.spawn((
                            Text::new("Controllers: None detected"),
                            TextFont::from_font_size(14.0),
                            TextColor(GOLD_ACCENT),
                            SettingsControllersText,
                        ));
                    });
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
    if keys.just_pressed(KeyCode::F5) {
        send_cmd(&bridge, HostCommand::ReloadVisualPacks);
    }
    if keys.just_pressed(KeyCode::KeyR) {
        ui_state.show_rules = !ui_state.show_rules;
    }
    if keys.just_pressed(KeyCode::KeyS) {
        ui_state.show_settings = !ui_state.show_settings;
    }
    if keys.just_pressed(KeyCode::F11)
        && let Ok(mut window) = window_q.single_mut()
    {
        window.mode = match window.mode {
            WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            _ => WindowMode::Windowed,
        };
    }

    let scene = tv_state.table_scene();
    let in_lobby = tv_state
        .snapshot
        .as_ref()
        .is_none_or(|s| s.room.status == RoomStatus::Lobby)
        || scene.is_none();
    let can_next_round = scene.is_some_and(|s| s.can_next_round);

    if in_lobby && (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space)) {
        send_cmd(&bridge, HostCommand::StartGame);
    }
    if in_lobby && keys.just_pressed(KeyCode::KeyB) {
        send_cmd(&bridge, HostCommand::AddBot { name: None });
    }
    if can_next_round && keys.just_pressed(KeyCode::KeyN) {
        send_cmd(&bridge, HostCommand::NextRound);
    }
    if keys.just_pressed(KeyCode::Escape) {
        if ui_state.show_settings {
            ui_state.show_settings = false;
        } else if ui_state.show_rules {
            ui_state.show_rules = false;
        } else if !in_lobby {
            send_cmd(&bridge, HostCommand::ReturnToLobby);
        }
    }
}

/// Applies gamepad navigation messages to TV UI modals and lobby/round commands.
pub fn handle_gamepad_ui_actions(
    mut reader: MessageReader<crate::gamepad::TvUiActionMessage>,
    tv_state: Res<LatestTvState>,
    bridge: Res<ServerBridge>,
    mut graphics: ResMut<GraphicsSettings>,
    mut ui_state: ResMut<TvUiState>,
) {
    use crate::gamepad::TvUiActionMessage;
    for action in reader.read() {
        match action {
            TvUiActionMessage::ToggleSettings => {
                ui_state.show_settings = !ui_state.show_settings;
            }
            TvUiActionMessage::ToggleRules => {
                ui_state.show_rules = !ui_state.show_rules;
            }
            TvUiActionMessage::CycleGraphics => {
                graphics.cycle_tier();
            }
            TvUiActionMessage::AddBot => {
                if tv_state.table_scene().is_none() {
                    send_cmd(&bridge, HostCommand::AddBot { name: None });
                }
            }
            TvUiActionMessage::Back => {
                if ui_state.show_settings {
                    ui_state.show_settings = false;
                } else if ui_state.show_rules {
                    ui_state.show_rules = false;
                } else if ui_state.combine_source.is_some() {
                    ui_state.combine_source = None;
                } else if tv_state.table_scene().is_some() {
                    send_cmd(&bridge, HostCommand::ReturnToLobby);
                }
            }
            TvUiActionMessage::Confirm | TvUiActionMessage::StartOrNext => {
                if let Some(scene) = tv_state.table_scene() {
                    if scene.can_next_round {
                        send_cmd(&bridge, HostCommand::NextRound);
                    }
                } else if tv_state.selected_game_id().is_some() {
                    send_cmd(&bridge, HostCommand::StartGame);
                }
            }
            TvUiActionMessage::PrevTab | TvUiActionMessage::NextTab => {
                if tv_state.table_scene().is_none()
                    && let Some(snap) = tv_state.snapshot.as_ref()
                    && !snap.game_catalog.is_empty()
                {
                    let len = snap.game_catalog.len();
                    let curr_idx = snap
                        .room
                        .selected_game_id
                        .as_deref()
                        .and_then(|gid| snap.game_catalog.iter().position(|g| g.id == gid));
                    let next_idx = match (curr_idx, action) {
                        (None, _) => 0,
                        (Some(i), TvUiActionMessage::NextTab) => (i + 1) % len,
                        (Some(i), TvUiActionMessage::PrevTab) => (i + len - 1) % len,
                        _ => 0,
                    };
                    send_cmd(
                        &bridge,
                        HostCommand::SelectGame {
                            game_id: snap.game_catalog[next_idx].id.clone(),
                        },
                    );
                }
            }
            _ => {}
        }
    }
}

/// Shows live controller connection status, pressed button badges, and switches prompt hints.
#[allow(clippy::type_complexity)]
pub fn sync_tv_controller_ui(
    gamepad_status: Res<crate::gamepad::GamepadStatus>,
    graphics: Res<GraphicsSettings>,
    mut pill_q: Query<
        (&mut Node, &mut BorderColor, &mut BackgroundColor),
        (
            With<ControllerHudRoot>,
            Without<ControllerHudText>,
            Without<FooterShortcutsText>,
            Without<LobbyAddBotBtnText>,
            Without<LobbyStartBtnText>,
            Without<TopRulesBtnText>,
            Without<TopSettingsBtnText>,
            Without<TopLobbyBtnText>,
        ),
    >,
    mut texts: ParamSet<(
        Query<&mut Text, With<ControllerHudText>>,
        Query<&mut Text, With<FooterShortcutsText>>,
        Query<&mut Text, With<LobbyAddBotBtnText>>,
        Query<&mut Text, With<LobbyStartBtnText>>,
        Query<&mut Text, With<TopRulesBtnText>>,
        Query<&mut Text, With<TopSettingsBtnText>>,
        Query<&mut Text, With<TopLobbyBtnText>>,
    )>,
) {
    let connected = !gamepad_status.connected_names.is_empty();
    let flashing =
        gamepad_status.last_press_flash_s > 0.0 || !gamepad_status.pressed_badges.is_empty();

    if let Ok((mut node, mut border, mut bg)) = pill_q.single_mut() {
        node.display = if connected {
            Display::Flex
        } else {
            Display::None
        };
        if flashing {
            *border = BorderColor::all(GOLD_ACCENT);
            bg.0 = Color::srgba(0.32, 0.08, 0.30, 0.94);
        } else {
            *border = BorderColor::all(CYAN_BORDER);
            bg.0 = PANEL_BG_DARK;
        }
    }

    if connected && let Ok(mut t) = texts.p0().single_mut() {
        let name = gamepad_status
            .connected_names
            .first()
            .map(String::as_str)
            .unwrap_or("Controller");
        if !gamepad_status.pressed_badges.is_empty() {
            t.0 = format!(
                "PAD: {}  |  PRESSED: {}",
                name,
                gamepad_status.pressed_badges.join(" ")
            );
        } else if flashing && let Some(last) = gamepad_status.last_action_label.as_deref() {
            t.0 = format!("PAD: {}  |  LAST: {}", name, last);
        } else {
            t.0 = format!(
                "PAD READY: {}  ([A]/[START] Start | [X] Bot | [Y] Settings | [LB/RB] Game)",
                name
            );
        }
    }

    let use_pad = gamepad_status.active_gamepad_mode || connected;
    if let Ok(mut t) = texts.p1().single_mut() {
        t.0 = if use_pad {
            "[A]/[START] Start   [X] Add Bot   [LB/RB] Game   [LT/RT] Rules   [Y] Settings   [SELECT] GFX   [B] Back".to_owned()
        } else {
            "[Enter] Start   [B] Add Bot   [F2] Graphics   [R] Rules   [S] Settings   [F11] Fullscreen".to_owned()
        };
    }
    if let Ok(mut t) = texts.p2().single_mut() {
        t.0 = if use_pad {
            "ADD BOT [X]".to_owned()
        } else {
            "ADD BOT [B]".to_owned()
        };
    }
    if let Ok(mut t) = texts.p3().single_mut() {
        t.0 = if use_pad {
            "START GAME [A]".to_owned()
        } else {
            "START GAME [ENTER]".to_owned()
        };
    }
    if let Ok(mut t) = texts.p4().single_mut() {
        t.0 = if use_pad {
            "RULES [LT]".to_owned()
        } else {
            "RULES [R]".to_owned()
        };
    }
    if let Ok(mut t) = texts.p5().single_mut() {
        t.0 = if use_pad {
            "SETTINGS [Y]".to_owned()
        } else {
            "SETTINGS [S]".to_owned()
        };
    }
    if let Ok(mut t) = texts.p6().single_mut() {
        t.0 = if use_pad {
            "LOBBY [B]".to_owned()
        } else {
            "LOBBY [ESC]".to_owned()
        };
    }
    let _ = graphics;
}

/// Synchronizes the global Settings modal visibility and live Graphics/Audio/Controller readouts.
#[allow(clippy::type_complexity)]
pub fn sync_tv_settings_ui(
    ui_state: Res<TvUiState>,
    graphics: Res<GraphicsSettings>,
    settings: Res<crate::settings::HostSettings>,
    gamepad_status: Res<crate::gamepad::GamepadStatus>,
    mut modal_q: Query<
        &mut Node,
        (
            With<SettingsModalRoot>,
            Without<SettingsGraphicsText>,
            Without<SettingsAudioText>,
            Without<SettingsControllersText>,
        ),
    >,
    mut texts: ParamSet<(
        Query<&mut Text, With<SettingsGraphicsText>>,
        Query<&mut Text, With<SettingsAudioText>>,
        Query<&mut Text, With<SettingsControllersText>>,
    )>,
) {
    if let Ok(mut node) = modal_q.single_mut() {
        node.display = if ui_state.show_settings {
            Display::Flex
        } else {
            Display::None
        };
    }
    if !ui_state.show_settings {
        return;
    }
    if let Ok(mut t) = texts.p0().single_mut() {
        t.0 = format!(
            "Graphics: {}  |  Shadows: {}  |  Cam Follow: {}  |  Reduced Motion: {}",
            graphics.active_tier.short_badge(),
            if settings.shadows_enabled {
                "ON"
            } else {
                "OFF"
            },
            if settings.camera_follow_active {
                "ON"
            } else {
                "OFF"
            },
            if settings.reduced_motion { "ON" } else { "OFF" },
        );
    }
    if let Ok(mut t) = texts.p1().single_mut() {
        t.0 = format!(
            "Audio: {}  |  SFX: {}%  |  Ambience: {}%  |  Narrator: {}",
            if settings.master_muted { "MUTED" } else { "ON" },
            (settings.sfx_volume * 100.0).round() as i32,
            (settings.ambience_volume * 100.0).round() as i32,
            if settings.narrator_enabled {
                "ON"
            } else {
                "OFF"
            },
        );
    }
    if let Ok(mut t) = texts.p2().single_mut() {
        let list = if gamepad_status.connected_names.is_empty() {
            "None detected (plug in Xbox / PlayStation / generic controller)".to_owned()
        } else {
            gamepad_status.connected_names.join(", ")
        };
        let last = gamepad_status
            .last_action_label
            .as_deref()
            .map(|s| format!("  |  Last: {s}"))
            .unwrap_or_default();
        t.0 = format!("Controllers: {list}{last}");
    }
}

/// Synchronizes the top bar brand, room code, status text, graphics badge, and fallback notice.
#[allow(clippy::type_complexity)]
pub fn sync_tv_top_bar_ui(
    tv_state: Res<LatestTvState>,
    graphics: Res<GraphicsSettings>,
    mut last_rev: Local<u64>,
    mut top_texts: ParamSet<(
        Query<&mut Text, With<TopBrandText>>,
        Query<&mut Text, With<TopRoomCodeText>>,
        Query<&mut Text, With<TopStatusText>>,
        Query<&mut Text, With<GraphicsBadgeText>>,
        Query<(&mut Text, &mut Node), With<FallbackNoticeText>>,
    )>,
) {
    if let Ok(mut text) = top_texts.p3().single_mut() {
        text.0 = format!("{} [F2]", graphics.active_tier.short_badge());
    }
    if let Ok((mut text, mut node)) = top_texts.p4().single_mut() {
        if let Some(notice) = &graphics.fallback_notice {
            text.0 = notice.clone();
            node.display = Display::Flex;
        } else {
            text.0.clear();
            node.display = Display::None;
        }
    }

    if *last_rev == tv_state.revision {
        return;
    }
    *last_rev = tv_state.revision;

    let Some(snapshot) = tv_state.snapshot.as_ref() else {
        return;
    };
    let active_pack = tv_state.active_pack();
    let scene = snapshot.table_scene.as_ref();
    let game_title = resolve_game_title(snapshot, active_pack);

    if let Ok(mut brand) = top_texts.p0().single_mut() {
        let in_lobby = snapshot.room.status == RoomStatus::Lobby || scene.is_none();
        brand.0 = if in_lobby {
            "OFFLINE ARENA".to_owned()
        } else {
            game_title.to_uppercase()
        };
    }
    if let Ok(mut room_t) = top_texts.p1().single_mut() {
        room_t.0 = format!("{}", snapshot.room.room_code);
    }
    if let Ok(mut status_t) = top_texts.p2().single_mut() {
        status_t.0 = format_top_status(scene);
    }
}

/// Synchronizes the collapsible rules drawer and top-bar lobby button visibility.
#[allow(clippy::type_complexity)]
pub fn sync_tv_rules_drawer_ui(
    tv_state: Res<LatestTvState>,
    ui_state: Res<TvUiState>,
    mut last_rev: Local<u64>,
    mut rules_nodes: ParamSet<(
        Query<&mut Node, With<RulesDrawerRoot>>,
        Query<&mut Text, With<RulesDrawerTitleText>>,
        Query<&mut Text, With<RulesDrawerBodyText>>,
        Query<&mut Node, With<TopLobbyButton>>,
    )>,
) {
    if let Ok(mut drawer) = rules_nodes.p0().single_mut() {
        drawer.display = if ui_state.show_rules {
            Display::Flex
        } else {
            Display::None
        };
    }

    let active_pack = tv_state.active_pack();
    if let Some(snapshot) = tv_state.snapshot.as_ref() {
        let game_title = resolve_game_title(snapshot, active_pack);
        if let Ok(mut title) = rules_nodes.p1().single_mut() {
            title.0 = format!("{} RULES", game_title.to_uppercase());
        }
        if let Ok(mut body) = rules_nodes.p2().single_mut() {
            body.0 = format_rules_drawer(snapshot, snapshot.table_scene.as_ref(), active_pack);
        }
    }

    if *last_rev == tv_state.revision {
        return;
    }
    *last_rev = tv_state.revision;

    let Some(snapshot) = tv_state.snapshot.as_ref() else {
        return;
    };
    let in_lobby = snapshot.room.status == RoomStatus::Lobby || snapshot.table_scene.is_none();
    if let Ok(mut top_lobby_btn) = rules_nodes.p3().single_mut() {
        top_lobby_btn.display = if in_lobby {
            Display::None
        } else {
            Display::Flex
        };
    }
}

/// Synchronizes the main lobby overlay, QR texture, join URLs, rules summary, error text, and roster.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn sync_tv_lobby_main_ui(
    mut commands: Commands,
    tv_state: Res<LatestTvState>,
    ui_state: Res<TvUiState>,
    mut images: ResMut<Assets<Image>>,
    mut qr_cache: ResMut<QrTextureCache>,
    mut last_rev: Local<u64>,
    mut last_combine: Local<Option<PlayerId>>,
    mut lobby_nodes: ParamSet<(
        Query<&mut Node, With<LobbyOverlayRoot>>,
        Query<&mut ImageNode, With<LobbyQrImage>>,
        Query<&mut Text, With<LobbyJoinUrlText>>,
        Query<&mut Text, With<LobbyMdnsUrlText>>,
        Query<&mut Text, With<LobbyRoomCodeBigText>>,
        Query<&mut Text, With<LobbyHeaderText>>,
        Query<&mut Text, With<LobbyRulesSummaryText>>,
        Query<&mut Text, With<LobbyErrorText>>,
    )>,
    roster_q: Query<Entity, With<LobbyRosterContainer>>,
    picker_q: Query<Entity, With<LobbyGamePickerContainer>>,
) {
    let combine_changed = *last_combine != ui_state.combine_source;
    if *last_rev == tv_state.revision && !combine_changed {
        return;
    }
    *last_rev = tv_state.revision;
    *last_combine = ui_state.combine_source.clone();

    let Some(snapshot) = tv_state.snapshot.as_ref() else {
        return;
    };
    let active_pack = tv_state.active_pack();
    let game_title = resolve_game_title(snapshot, active_pack);
    let in_lobby = snapshot.room.status == RoomStatus::Lobby || snapshot.table_scene.is_none();

    if let Ok(mut n) = lobby_nodes.p0().single_mut() {
        n.display = if in_lobby {
            Display::Flex
        } else {
            Display::None
        };
    }

    if !in_lobby {
        return;
    }

    ensure_qr_texture(&snapshot.primary_join_url, &mut images, &mut qr_cache);
    if let (Some(handle), Ok(mut img_node)) = (&qr_cache.handle, lobby_nodes.p1().single_mut()) {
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
    if let Ok(mut header_t) = lobby_nodes.p5().single_mut() {
        header_t.0 = format!(
            "{} ({} / {})",
            game_title.to_uppercase(),
            snapshot.room.players.len(),
            snapshot.room.max_seats
        );
    }
    if let Ok(mut rules_t) = lobby_nodes.p6().single_mut() {
        rules_t.0 = format_lobby_rules_summary(snapshot, active_pack);
    }
    if let Ok(mut err_t) = lobby_nodes.p7().single_mut() {
        err_t.0 = tv_state.last_error.clone().unwrap_or_default();
    }

    if let Ok(picker) = picker_q.single() {
        commands.entity(picker).despawn_children();
        let selected_gid = snapshot.room.selected_game_id.as_deref();
        commands.entity(picker).with_children(|row| {
            for desc in &snapshot.game_catalog {
                let is_sel = selected_gid == Some(desc.id.as_str());
                let short = match desc.id.as_str() {
                    "cabo" => "CABO",
                    "uno" => "UNO",
                    "flip7" => "Flip 7",
                    "flip7-vengeance" => "Vengeance",
                    "nope" => "NOPE!",
                    "skyjo" => "Skyjo",
                    "exploding-kittens" => "Kittens",
                    "wizard" => "Wizard",
                    other => other,
                };
                spawn_button(
                    row,
                    short,
                    if is_sel { BTN_PRIMARY } else { BTN_SECONDARY },
                    if is_sel {
                        GOLD_ACCENT
                    } else {
                        Color::srgba(0.6, 0.65, 0.85, 0.35)
                    },
                    TvButtonAction::SelectGame(desc.id.clone()),
                    None::<()>,
                );
            }
        });
    }

    if let Ok(container) = roster_q.single() {
        commands.entity(container).despawn_children();
        let total_players = snapshot.room.players.len();
        let combine_src = ui_state.combine_source.as_ref();
        commands.entity(container).with_children(|list| {
            if snapshot.room.players.is_empty() {
                list.spawn((
                    Text::new(
                        "Waiting for players to scan the QR code or press [B] / [X] for a bot.",
                    ),
                    TextFont::from_font_size(13.0),
                    TextColor(TEXT_MUTED),
                ));
            }
            for p in &snapshot.room.players {
                let av = p.avatar.clamped();
                let dot_color = Color::srgb_u8(av.rgb[0], av.rgb[1], av.rgb[2]);
                let is_combine_src = combine_src == Some(&p.id);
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
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                        border: UiRect::all(Val::Px(if is_combine_src { 1.5 } else { 0.0 })),
                        border_radius: BorderRadius::px(8.0, 8.0, 8.0, 8.0),
                        ..default()
                    },
                    BackgroundColor(PANEL_BG_DARK),
                    BorderColor::all(if is_combine_src {
                        GOLD_ACCENT
                    } else {
                        Color::NONE
                    }),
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
                                TextFont::from_font_size(14.0),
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
                    row.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(6.0),
                        ..default()
                    })
                    .with_children(|actions| {
                        if total_players >= 2 {
                            if is_combine_src {
                                spawn_button(
                                    actions,
                                    "CANCEL",
                                    BTN_SECONDARY,
                                    GOLD_ACCENT,
                                    TvButtonAction::CancelCombine,
                                    None::<()>,
                                );
                            } else if let Some(src_id) = combine_src {
                                spawn_button(
                                    actions,
                                    "MERGE",
                                    BTN_PRIMARY,
                                    GOLD_ACCENT,
                                    TvButtonAction::ConfirmCombine {
                                        primary: p.id.clone(),
                                        secondary: src_id.clone(),
                                    },
                                    None::<()>,
                                );
                            } else {
                                spawn_button(
                                    actions,
                                    "COMBINE",
                                    BTN_SECONDARY,
                                    CYAN_BORDER,
                                    TvButtonAction::StartCombine(p.id.clone()),
                                    None::<()>,
                                );
                            }
                        }
                        if p.is_bot {
                            spawn_button(
                                actions,
                                "X",
                                BTN_DANGER,
                                Color::NONE,
                                TvButtonAction::RemoveBot(p.id.clone()),
                                None::<()>,
                            );
                        } else {
                            spawn_button(
                                actions,
                                "X",
                                BTN_DANGER,
                                Color::NONE,
                                TvButtonAction::KickPlayer(p.id.clone()),
                                None::<()>,
                            );
                        }
                    });
                });
            }
        });
    }
}

/// Synchronizes the lobby Visual Pack badge and spectator strip.
#[allow(clippy::type_complexity)]
pub fn sync_tv_lobby_extras_ui(
    tv_state: Res<LatestTvState>,
    mut last_rev: Local<u64>,
    mut lobby_extras: ParamSet<(
        Query<&mut Node, With<LobbyPackBadge>>,
        Query<&mut Text, With<LobbyPackBadgeText>>,
        Query<(&mut Text, &mut Node), With<LobbySpectatorsText>>,
    )>,
) {
    if *last_rev == tv_state.revision {
        return;
    }
    *last_rev = tv_state.revision;

    let Some(snapshot) = tv_state.snapshot.as_ref() else {
        return;
    };
    let in_lobby = snapshot.room.status == RoomStatus::Lobby || snapshot.table_scene.is_none();
    if !in_lobby {
        return;
    }
    let active_pack = tv_state.active_pack();

    if let Ok(mut badge_node) = lobby_extras.p0().single_mut() {
        badge_node.display = if active_pack.is_some() {
            Display::Flex
        } else {
            Display::None
        };
    }
    if let Ok(mut badge_text) = lobby_extras.p1().single_mut() {
        badge_text.0 = active_pack
            .map(|p| format!("PACK: {}", p.name))
            .unwrap_or_default();
    }
    if let Ok((mut spec_t, mut spec_node)) = lobby_extras.p2().single_mut() {
        if snapshot.room.spectators.is_empty() {
            spec_t.0.clear();
            spec_node.display = Display::None;
        } else {
            let names: Vec<&str> = snapshot
                .room
                .spectators
                .iter()
                .map(|s| s.name.as_str())
                .collect();
            spec_t.0 = format!(
                "SPECTATORS ({}): {}",
                snapshot.room.spectators.len(),
                names.join(", ")
            );
            spec_node.display = Display::Flex;
        }
    }
}

/// Synchronizes the razor-thin top player portrait strip, compact deck/odds pill,
/// alert banner, and cinematic bottom action subtitle — hiding lobby shortcut hints in-game!
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn sync_tv_hud_ui(
    mut commands: Commands,
    tv_state: Res<LatestTvState>,
    presence: Option<Res<crate::bridge::LatestPresenceState>>,
    mut portrait_cache: Option<ResMut<crate::avatars::AvatarPortraitCache>>,
    mut images: Option<ResMut<Assets<Image>>>,
    bridge: Option<Res<ServerBridge>>,
    mut last_rev: Local<u64>,
    mut last_pres_rev: Local<u64>,
    mut hud_nodes: ParamSet<(
        Query<&mut Node, With<InGameHudRoot>>,
        Query<(&mut Node, &mut BorderColor), With<SceneBanner>>,
        Query<&mut Text, With<SceneBannerText>>,
        Query<&mut Text, With<HudDeckInfoText>>,
        Query<&mut Text, With<HudStageText>>,
        Query<&mut Text, With<HudEventFeedText>>,
        Query<&mut Node, With<FooterShortcutsText>>,
    )>,
    scoreboard_q: Query<Entity, With<HudScoreboardContainer>>,
) {
    let pres_rev = presence.as_ref().map(|p| p.revision).unwrap_or(0);
    if *last_rev == tv_state.revision && *last_pres_rev == pres_rev {
        return;
    }
    *last_rev = tv_state.revision;
    *last_pres_rev = pres_rev;

    let Some(snapshot) = tv_state.snapshot.as_ref() else {
        return;
    };
    let scene = snapshot.table_scene.as_ref();
    let in_lobby = snapshot.room.status == RoomStatus::Lobby || scene.is_none();

    if let Ok(mut n) = hud_nodes.p0().single_mut() {
        n.display = if !in_lobby {
            Display::Flex
        } else {
            Display::None
        };
    }
    // Hide keyboard lobby shortcuts during active gameplay so zero text overlaps the table!
    if let Ok(mut f) = hud_nodes.p6().single_mut() {
        f.display = if in_lobby {
            Display::Flex
        } else {
            Display::None
        };
    }

    let Some(scene) = scene else {
        return;
    };

    if let Ok((mut banner_node, mut banner_border)) = hud_nodes.p1().single_mut() {
        if scene
            .banner_text
            .as_deref()
            .is_some_and(|t| !t.trim().is_empty())
        {
            banner_node.display = Display::Flex;
            let border_col = scene
                .banner_accent_hex
                .as_deref()
                .and_then(parse_hex_color)
                .unwrap_or(GOLD_ACCENT);
            *banner_border = BorderColor::all(border_col);
        } else {
            banner_node.display = Display::None;
        }
    }
    if let Ok(mut banner_text) = hud_nodes.p2().single_mut() {
        banner_text.0 = sanitize_tv_text(scene.banner_text.as_deref().unwrap_or(""));
    }
    if let Ok(mut deck_t) = hud_nodes.p3().single_mut() {
        if scene.trump_card.is_some() {
            deck_t.0 = format!("DECK {}  |", scene.deck_count);
        } else if scene.discard_count > 0 {
            deck_t.0 = format!(
                "DECK {}  |  DISCARD {}  |",
                scene.deck_count, scene.discard_count
            );
        } else {
            deck_t.0 = format!("DECK {}  |", scene.deck_count);
        }
    }
    if let Ok(mut stage_t) = hud_nodes.p4().single_mut() {
        stage_t.0 = sanitize_tv_text(if let Some(detail) = scene.prompt_detail.as_deref() {
            detail
        } else if let Some(title) = scene.prompt_title.as_deref() {
            title
        } else {
            scene.round_label.as_str()
        });
    }
    if let Ok(mut feed_t) = hud_nodes.p5().single_mut() {
        let raw_feed = scene
            .last_move_summary
            .as_deref()
            .or_else(|| snapshot.recent_events.last().map(|ev| ev.summary.as_str()))
            .unwrap_or("Match in progress");
        feed_t.0 = sanitize_tv_text(raw_feed);
    }

    if let Ok(sb_container) = scoreboard_q.single() {
        commands.entity(sb_container).despawn_children();
        commands.entity(sb_container).with_children(|list| {
            for s in &scene.seats {
                let room_player = snapshot.room.players.iter().find(|p| p.id == s.player_id);
                let profile = room_player
                    .map(|p| p.avatar_profile.clone())
                    .unwrap_or_else(|| platform_core::PlayerAvatar::from_avatar_id(s.avatar));
                let av = s.avatar.clamped();
                let accent_color = parse_hex_color(&profile.base_color)
                    .unwrap_or_else(|| Color::srgb_u8(av.rgb[0], av.rgb[1], av.rgb[2]));
                let is_next = scene.next_player_id.as_ref() == Some(&s.player_id) && !s.is_active;
                let pres_badge = presence
                    .as_ref()
                    .and_then(|p| p.get(&s.player_id))
                    .and_then(|p| match p.activity {
                        platform_core::PresenceActivity::PeekingCard => Some("PEEKING"),
                        platform_core::PresenceActivity::AimingTarget => Some("AIMING"),
                        platform_core::PresenceActivity::HoldingCard => Some("HOLDING"),
                        platform_core::PresenceActivity::BrowsingHand => Some("LOOKING"),
                        _ => None,
                    });

                let portrait_handle = if let (Some(cache), Some(imgs)) =
                    (portrait_cache.as_deref_mut(), images.as_deref_mut())
                {
                    Some(cache.get_or_build(&s.player_id, &profile, bridge.as_deref(), imgs))
                } else {
                    None
                };

                let badge_txt = if let Some(pb) = pres_badge {
                    pb.to_owned()
                } else if s.is_active {
                    "TURN".to_owned()
                } else if let Some(b) = s.status_badge.as_deref().filter(|b| !b.is_empty()) {
                    b.to_owned()
                } else if is_next {
                    "NEXT".to_owned()
                } else if s.is_bot {
                    "BOT".to_owned()
                } else {
                    String::new()
                };

                let card_bg = if s.is_active {
                    Color::srgba(0.11, 0.14, 0.28, 0.94)
                } else {
                    Color::srgba(0.035, 0.04, 0.095, 0.84)
                };
                let border_col = if s.is_active {
                    GOLD_ACCENT
                } else if s.is_highlighted {
                    MAGENTA_BORDER
                } else {
                    accent_color.with_alpha(0.55)
                };

                list.spawn((
                    Node {
                        min_width: Val::Px(156.0),
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(8.0),
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                        border: UiRect::all(Val::Px(if s.is_active { 2.0 } else { 1.2 })),
                        border_radius: BorderRadius::px(12.0, 12.0, 12.0, 12.0),
                        ..default()
                    },
                    BackgroundColor(card_bg),
                    BorderColor::all(border_col),
                ))
                .with_children(|card| {
                    // Left color accent bar
                    card.spawn((
                        Node {
                            width: Val::Px(4.0),
                            height: Val::Px(34.0),
                            border_radius: BorderRadius::px(2.0, 2.0, 2.0, 2.0),
                            ..default()
                        },
                        BackgroundColor(accent_color),
                    ));
                    // Real customized avatar or uploaded selfie portrait!
                    if let Some(img_h) = portrait_handle {
                        card.spawn((
                            ImageNode::new(img_h),
                            Node {
                                width: Val::Px(38.0),
                                height: Val::Px(38.0),
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                        ));
                    } else {
                        card.spawn((
                            Node {
                                width: Val::Px(28.0),
                                height: Val::Px(28.0),
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                            BackgroundColor(accent_color),
                        ));
                    }
                    // Name + Score + Live Turn/Status badge
                    card.spawn((Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(2.0),
                        ..default()
                    },))
                        .with_children(|info| {
                            info.spawn((
                                Text::new(s.name.clone()),
                                TextFont::from_font_size(13.0),
                                TextColor(if s.is_active {
                                    GOLD_ACCENT
                                } else {
                                    TEXT_PRIMARY
                                }),
                            ));
                            let sub = sanitize_tv_text(&if badge_txt.is_empty() {
                                s.score_label.clone()
                            } else {
                                format!("{} | {}", s.score_label, badge_txt)
                            });
                            info.spawn((
                                Text::new(sub),
                                TextFont::from_font_size(11.0),
                                TextColor(if s.is_active { CYAN_BORDER } else { TEXT_MUTED }),
                            ));
                        });
                });
            }
        });
    }
}

/// Synchronizes the round-end / game-over podium overlay and standings list.
#[allow(clippy::type_complexity)]
pub fn sync_tv_podium_ui(
    mut commands: Commands,
    tv_state: Res<LatestTvState>,
    mut last_rev: Local<u64>,
    mut round_nodes: ParamSet<(
        Query<&mut Node, With<RoundOverlayRoot>>,
        Query<&mut Text, With<RoundOverlayTitleText>>,
        Query<&mut Text, With<RoundOverlaySubtitleText>>,
        Query<&mut Node, With<RoundNextButton>>,
    )>,
    standings_q: Query<Entity, With<RoundStandingsContainer>>,
) {
    if *last_rev == tv_state.revision {
        return;
    }
    *last_rev = tv_state.revision;

    let Some(snapshot) = tv_state.snapshot.as_ref() else {
        return;
    };
    let scene = snapshot.table_scene.as_ref();
    let show_podium = scene.is_some_and(|s| s.show_podium || s.match_over);
    if let Ok(mut n) = round_nodes.p0().single_mut() {
        n.display = if show_podium {
            Display::Flex
        } else {
            Display::None
        };
    }

    if !show_podium {
        return;
    }
    let Some(scene) = scene else {
        return;
    };

    if let Ok(mut title) = round_nodes.p1().single_mut() {
        title.0 = format_podium_title(scene);
    }
    if let Ok(mut subtitle) = round_nodes.p2().single_mut() {
        subtitle.0 = scene
            .banner_text
            .clone()
            .unwrap_or_else(|| scene.phase_label.clone());
    }
    if let Ok(mut next_wrap) = round_nodes.p3().single_mut() {
        next_wrap.display = if scene.can_next_round {
            Display::Flex
        } else {
            Display::None
        };
    }

    if let Ok(standings) = standings_q.single() {
        commands.entity(standings).despawn_children();
        commands.entity(standings).with_children(|list| {
            for (rank, r) in scene.standings.iter().enumerate() {
                let av = r.avatar.clamped();
                let dot_color = Color::srgb_u8(av.rgb[0], av.rgb[1], av.rgb[2]);
                let badge = if r.badge.trim().is_empty() {
                    String::new()
                } else {
                    format!("  [{}]", r.badge)
                };
                let delta = if r.delta_label.trim().is_empty() {
                    String::new()
                } else {
                    format!("{}  |  ", r.delta_label)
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
                    row.spawn((Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(10.0),
                        ..default()
                    },))
                        .with_children(|left| {
                            left.spawn((
                                Node {
                                    width: Val::Px(12.0),
                                    height: Val::Px(12.0),
                                    border_radius: BorderRadius::MAX,
                                    ..default()
                                },
                                BackgroundColor(dot_color),
                            ));
                            left.spawn((
                                Text::new(format!("#{}  {}{badge}", rank + 1, r.name)),
                                TextFont::from_font_size(14.0),
                                TextColor(TEXT_PRIMARY),
                            ));
                        });
                    row.spawn((
                        Text::new(format!("{delta}{} pts", r.score)),
                        TextFont::from_font_size(14.0),
                        TextColor(if r.is_winner {
                            CYAN_BORDER
                        } else {
                            GOLD_ACCENT
                        }),
                    ));
                });
            }
        });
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
              mut ui_state: ResMut<TvUiState>,
              mut settings: ResMut<crate::settings::HostSettings>,
              mut sfx_writer: MessageWriter<crate::bridge::SfxCueMessage>| {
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
                    TvButtonAction::KickPlayer(player_id) => {
                        if ui_state.combine_source.as_ref() == Some(player_id) {
                            ui_state.combine_source = None;
                        }
                        send_cmd(
                            &bridge,
                            HostCommand::KickPlayer {
                                target_player_id: player_id.clone(),
                            },
                        );
                    }
                    TvButtonAction::ReplaceWithBot(player_id) => send_cmd(
                        &bridge,
                        HostCommand::ReplaceWithBot {
                            target_player_id: player_id.clone(),
                        },
                    ),
                    TvButtonAction::StartCombine(player_id) => {
                        ui_state.combine_source = Some(player_id.clone());
                    }
                    TvButtonAction::ConfirmCombine { primary, secondary } => {
                        ui_state.combine_source = None;
                        send_cmd(
                            &bridge,
                            HostCommand::CombinePlayers {
                                primary_player_id: primary.clone(),
                                secondary_player_id: secondary.clone(),
                            },
                        );
                    }
                    TvButtonAction::CancelCombine => {
                        ui_state.combine_source = None;
                    }
                    TvButtonAction::NextRound => send_cmd(&bridge, HostCommand::NextRound),
                    TvButtonAction::ReturnToLobby => send_cmd(&bridge, HostCommand::ReturnToLobby),
                    TvButtonAction::CycleGraphics => graphics.cycle_tier(),
                    TvButtonAction::ToggleRules => ui_state.show_rules = !ui_state.show_rules,
                    TvButtonAction::ToggleSettings => {
                        ui_state.show_settings = !ui_state.show_settings;
                    }
                    TvButtonAction::ToggleMasterMute => {
                        settings.master_muted = !settings.master_muted;
                        settings.save();
                    }
                    TvButtonAction::ToggleShadows => {
                        settings.shadows_enabled = !settings.shadows_enabled;
                        settings.save();
                    }
                    TvButtonAction::ToggleCameraFollow => {
                        settings.camera_follow_active = !settings.camera_follow_active;
                        settings.save();
                    }
                    TvButtonAction::ToggleReducedMotion => {
                        settings.reduced_motion = !settings.reduced_motion;
                        settings.save();
                    }
                    TvButtonAction::ToggleNarrator => {
                        settings.narrator_enabled = !settings.narrator_enabled;
                        settings.save();
                    }
                    TvButtonAction::SfxVolDown => {
                        settings.sfx_volume = (settings.sfx_volume - 0.1).max(0.0);
                        settings.save();
                    }
                    TvButtonAction::SfxVolUp => {
                        settings.sfx_volume = (settings.sfx_volume + 0.1).min(1.0);
                        settings.save();
                    }
                    TvButtonAction::AmbVolDown => {
                        settings.ambience_volume = (settings.ambience_volume - 0.1).max(0.0);
                        settings.save();
                    }
                    TvButtonAction::AmbVolUp => {
                        settings.ambience_volume = (settings.ambience_volume + 0.1).min(1.0);
                        settings.save();
                    }
                    TvButtonAction::TestSound => {
                        sfx_writer.write(crate::bridge::SfxCueMessage(
                            platform_core::SfxCue::AbilityTrigger,
                        ));
                    }
                    TvButtonAction::SelectGame(gid) => {
                        send_cmd(
                            &bridge,
                            HostCommand::SelectGame {
                                game_id: gid.clone(),
                            },
                        );
                    }
                    TvButtonAction::ClearSelectedGame => {
                        send_cmd(&bridge, HostCommand::ClearSelectedGame);
                    }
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

fn sanitize_tv_text(raw: &str) -> String {
    raw.replace('·', "|")
        .replace('↺', "<")
        .replace('↻', ">")
        .replace("±", "+/-")
        .trim()
        .to_owned()
}

fn format_top_status(scene: Option<&TableSceneSpec>) -> String {
    let Some(scene) = scene else {
        return "LOBBY - SCAN QR TO JOIN".to_owned();
    };
    if scene.match_over {
        return "MATCH COMPLETE".to_owned();
    }
    if scene.show_podium {
        return format!("{} COMPLETE", scene.round_label.to_uppercase());
    }
    let active_names: Vec<&str> = scene
        .seats
        .iter()
        .filter(|s| s.is_active)
        .map(|s| s.name.as_str())
        .collect();
    if active_names.len() == 1 {
        format!(
            "{} - {} ({})",
            scene.round_label.to_uppercase(),
            scene.phase_label.to_uppercase(),
            active_names[0]
        )
    } else {
        format!(
            "{} - {}",
            scene.round_label.to_uppercase(),
            scene.phase_label.to_uppercase()
        )
    }
}

fn format_podium_title(scene: &TableSceneSpec) -> String {
    if scene.match_over {
        let winners: Vec<&str> = scene
            .standings
            .iter()
            .filter(|s| s.is_winner)
            .map(|s| s.name.as_str())
            .collect();
        if winners.is_empty() {
            "MATCH COMPLETE".to_owned()
        } else {
            format!("CHAMPION: {}", winners.join(", "))
        }
    } else {
        format!("{} COMPLETE", scene.round_label.to_uppercase())
    }
}

fn format_rule_value(val: &RuleValue) -> String {
    match val {
        RuleValue::Int(v) => v.to_string(),
        RuleValue::Bool(b) => if *b { "ON" } else { "OFF" }.to_owned(),
        RuleValue::Enum(s) => s.clone(),
    }
}

fn format_lobby_rules_summary(
    snapshot: &TvSnapshot,
    active_pack: Option<&VisualPackSummary>,
) -> String {
    let preset_name = snapshot
        .room
        .active_preset_id
        .as_deref()
        .and_then(|id| snapshot.presets.iter().find(|p| p.id == id))
        .map(|p| p.name.as_str())
        .unwrap_or("Custom Rules");

    let tagline = active_pack
        .and_then(|p| p.strings.as_ref())
        .and_then(|s| s.tagline.as_deref())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            snapshot
                .room
                .selected_game_id
                .as_deref()
                .and_then(|gid| snapshot.game_catalog.iter().find(|g| g.id == gid))
                .map(|g| g.tagline.as_str())
        });

    let mut lines = Vec::new();
    if let Some(tag) = tagline {
        lines.push(tag.to_owned());
    }
    lines.push(format!("Preset: {preset_name}"));
    if let Some(pack) = active_pack {
        lines.push(format!("Theme Pack: {} (v{})", pack.name, pack.version));
    }
    if let Some(scene) = snapshot.table_scene.as_ref()
        && !scene.rule_summary.trim().is_empty()
    {
        lines.push(scene.rule_summary.clone());
    }
    lines.join("\n")
}

fn format_rules_drawer(
    snapshot: &TvSnapshot,
    scene: Option<&TableSceneSpec>,
    active_pack: Option<&VisualPackSummary>,
) -> String {
    let mut lines = Vec::new();
    if let Some(gid) = snapshot.room.selected_game_id.as_deref()
        && let Some(desc) = snapshot.game_catalog.iter().find(|g| g.id == gid)
    {
        let tagline = active_pack
            .and_then(|p| p.strings.as_ref())
            .and_then(|s| s.tagline.as_deref())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(desc.tagline.as_str());
        lines.push(tagline.to_owned());
        lines.push(format!(
            "Players: {}-{} seats",
            desc.min_players, desc.max_players
        ));
        if !desc.rule_schema.is_empty() {
            lines.push(String::new());
            for field in &desc.rule_schema {
                if let Some(val) = snapshot.room.active_rules.get(&field.key) {
                    lines.push(format!("- {}: {}", field.label, format_rule_value(val)));
                }
            }
        }
    }

    if let Some(summary) = scene
        .map(|s| s.rule_summary.trim())
        .filter(|s| !s.is_empty())
    {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.push(summary.to_owned());
    }

    if lines.is_empty() {
        "Active game rules will appear here once a game is selected.".to_owned()
    } else {
        lines.join("\n")
    }
}
