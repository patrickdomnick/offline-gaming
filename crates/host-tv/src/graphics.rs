use bevy::prelude::*;
use clap::ValueEnum;
use std::fmt;
use std::str::FromStr;

/// Compile-time flag indicating whether Bevy Solari ray-tracing support is linked in.
pub const SOLARI_COMPILED: bool = cfg!(feature = "solari");

/// User-selectable graphics preference parsed from `--graphics`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum GraphicsPreference {
    #[default]
    Auto,
    Low,
    Medium,
    High,
    Solari,
}

impl fmt::Display for GraphicsPreference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::Auto => "auto",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Solari => "solari",
        };
        f.write_str(s)
    }
}

impl FromStr for GraphicsPreference {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "low" => Ok(Self::Low),
            "medium" | "med" => Ok(Self::Medium),
            "high" => Ok(Self::High),
            "solari" | "rt" | "pathtracing" => Ok(Self::Solari),
            other => Err(format!(
                "invalid graphics preference '{other}' (expected auto, low, medium, high, or solari)"
            )),
        }
    }
}

/// Active rendering tier applied to the 3D PlayLink TV studio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum GraphicsTier {
    Low,
    Medium,
    #[default]
    High,
    SolariPathTracing,
}

impl GraphicsTier {
    /// Human-readable label shown in diagnostics and the TV graphics badge.
    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low (Basic)",
            Self::Medium => "Medium (PBR)",
            Self::High => "High (PBR + Contact Shadows)",
            Self::SolariPathTracing => "Solari (Path Tracing)",
        }
    }

    /// Compact badge text for the top bar overlay.
    pub fn short_badge(self) -> &'static str {
        match self {
            Self::Low => "GFX: LOW",
            Self::Medium => "GFX: MED",
            Self::High => "GFX: HIGH",
            Self::SolariPathTracing => "GFX: SOLARI RT",
        }
    }

    /// Cycles strictly through every tier in order (for testing & full menu switching).
    pub fn cycle_next(self) -> Self {
        match self {
            Self::Low => Self::Medium,
            Self::Medium => Self::High,
            Self::High => Self::SolariPathTracing,
            Self::SolariPathTracing => Self::Low,
        }
    }

    /// Cycles to the next tier usable on the current build/GPU (skips Solari when unavailable).
    pub fn cycle_next_available(self, solari_available: bool) -> Self {
        let next = self.cycle_next();
        if next == Self::SolariPathTracing && !solari_available {
            Self::Low
        } else {
            next
        }
    }
}

/// Simplified GPU device classification used by [`resolve_graphics_tier`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuDeviceType {
    DiscreteGpu,
    IntegratedGpu,
    VirtualGpu,
    Cpu,
    Other,
}

/// Adapter metadata decoupled from `wgpu` internals so tier resolution is pure and unit-testable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterInfoSummary {
    pub name: String,
    pub device_type: GpuDeviceType,
}

impl AdapterInfoSummary {
    pub fn new(name: impl Into<String>, device_type: GpuDeviceType) -> Self {
        Self {
            name: name.into(),
            device_type,
        }
    }
}

/// Resolves the active [`GraphicsTier`] from user preference, GPU adapter hints, and RT capability.
pub fn resolve_graphics_tier(
    pref: GraphicsPreference,
    adapter_info: Option<&AdapterInfoSummary>,
    solari_compiled: bool,
    rt_supported: bool,
) -> GraphicsTier {
    resolve_graphics_tier_with_notice(pref, adapter_info, solari_compiled, rt_supported).0
}

/// Same as [`resolve_graphics_tier`], also returning an optional fallback explanation.
pub fn resolve_graphics_tier_with_notice(
    pref: GraphicsPreference,
    adapter_info: Option<&AdapterInfoSummary>,
    solari_compiled: bool,
    rt_supported: bool,
) -> (GraphicsTier, Option<String>) {
    match pref {
        GraphicsPreference::Low => (GraphicsTier::Low, None),
        GraphicsPreference::Medium => (GraphicsTier::Medium, None),
        GraphicsPreference::High => (GraphicsTier::High, None),
        GraphicsPreference::Solari => {
            if solari_compiled && rt_supported {
                (GraphicsTier::SolariPathTracing, None)
            } else {
                let reason = if !solari_compiled {
                    "Solari path tracing not compiled in (rebuild with --features solari); falling back to High"
                } else {
                    "GPU does not advertise required Solari ray-tracing features; falling back to High"
                };
                (GraphicsTier::High, Some(reason.to_owned()))
            }
        }
        GraphicsPreference::Auto => (auto_select_tier(adapter_info), None),
    }
}

fn auto_select_tier(adapter_info: Option<&AdapterInfoSummary>) -> GraphicsTier {
    let Some(info) = adapter_info else {
        return GraphicsTier::Low;
    };

    let lower = info.name.to_ascii_lowercase();
    let is_software = matches!(
        info.device_type,
        GpuDeviceType::Cpu | GpuDeviceType::VirtualGpu
    ) || lower.contains("llvmpipe")
        || lower.contains("swiftshader")
        || lower.contains("lavapipe")
        || lower.contains("software")
        || lower.contains("microsoft basic");
    if is_software {
        return GraphicsTier::Low;
    }

    let is_apple_or_integrated = lower.contains("apple")
        || lower.contains("iris")
        || lower.contains("uhd graphics")
        || lower.contains("hd graphics")
        || lower.contains("adreno")
        || lower.contains("mali")
        || lower.contains("radeon graphics");

    let is_discrete_brand = lower.contains("nvidia")
        || lower.contains("geforce")
        || lower.contains("rtx")
        || lower.contains("gtx")
        || lower.contains("quadro")
        || lower.contains("radeon rx")
        || lower.contains("radeon pro")
        || lower.contains("intel arc")
        || lower.contains("intel(r) arc")
        || lower.contains("arc(tm)");

    match info.device_type {
        GpuDeviceType::DiscreteGpu => GraphicsTier::High,
        GpuDeviceType::IntegratedGpu => {
            if is_discrete_brand && !lower.contains("apple") {
                GraphicsTier::High
            } else {
                GraphicsTier::Medium
            }
        }
        GpuDeviceType::Other => {
            if is_discrete_brand {
                GraphicsTier::High
            } else if is_apple_or_integrated {
                GraphicsTier::Medium
            } else {
                GraphicsTier::Low
            }
        }
        GpuDeviceType::Cpu | GpuDeviceType::VirtualGpu => GraphicsTier::Low,
    }
}

/// Runtime resource tracking the active graphics tier and GPU capability flags.
#[derive(Resource, Debug, Clone)]
pub struct GraphicsSettings {
    pub preference: GraphicsPreference,
    pub active_tier: GraphicsTier,
    pub solari_compiled: bool,
    pub solari_plugins_installed: bool,
    pub rt_supported: bool,
    pub adapter_name: Option<String>,
    pub fallback_notice: Option<String>,
    pub dirty: bool,
}

impl GraphicsSettings {
    pub fn new(preference: GraphicsPreference) -> Self {
        let solari_plugins_installed = SOLARI_COMPILED && preference == GraphicsPreference::Solari;
        let (active_tier, fallback_notice) = if preference == GraphicsPreference::Solari {
            if SOLARI_COMPILED {
                // Defer Solari RT capability warning until `apply_adapter_probe` runs.
                (GraphicsTier::High, None)
            } else {
                let (tier, notice) =
                    resolve_graphics_tier_with_notice(preference, None, SOLARI_COMPILED, false);
                if let Some(reason) = &notice {
                    tracing::warn!("{reason}");
                }
                (tier, notice)
            }
        } else {
            resolve_graphics_tier_with_notice(preference, None, SOLARI_COMPILED, false)
        };
        Self {
            preference,
            active_tier,
            solari_compiled: SOLARI_COMPILED,
            solari_plugins_installed,
            rt_supported: false,
            adapter_name: None,
            fallback_notice,
            dirty: true,
        }
    }

    pub fn solari_available(&self) -> bool {
        self.solari_compiled && self.solari_plugins_installed && self.rt_supported
    }

    pub fn apply_adapter_probe(
        &mut self,
        adapter_info: Option<&AdapterInfoSummary>,
        rt_supported: bool,
    ) {
        self.adapter_name = adapter_info.map(|info| info.name.clone());
        self.rt_supported = rt_supported;
        let (tier, notice) = resolve_graphics_tier_with_notice(
            self.preference,
            adapter_info,
            self.solari_compiled,
            self.rt_supported,
        );
        if self.preference == GraphicsPreference::Solari
            && let Some(reason) = &notice
        {
            tracing::warn!("{reason}");
        }
        if self.active_tier != tier || self.fallback_notice != notice {
            self.active_tier = tier;
            self.fallback_notice = notice;
            self.dirty = true;
        }
        tracing::info!(
            adapter = self.adapter_name.as_deref().unwrap_or("unknown"),
            preference = %self.preference,
            tier = self.active_tier.label(),
            solari_compiled = self.solari_compiled,
            solari_plugins_installed = self.solari_plugins_installed,
            rt_supported = self.rt_supported,
            "Resolved TV graphics tier"
        );
    }

    pub fn cycle_tier(&mut self) {
        let next = self
            .active_tier
            .cycle_next_available(self.solari_available());
        if next != self.active_tier {
            self.active_tier = next;
            self.fallback_notice = None;
            self.dirty = true;
            tracing::info!(tier = self.active_tier.label(), "Switched TV graphics tier");
        }
    }
}

/// Resource populated inside the main world at app finish when `RenderAdapterInfo` is available.
#[derive(Resource, Debug, Clone, Default)]
pub struct DetectedGpuCapabilities {
    pub adapter: Option<AdapterInfoSummary>,
    pub rt_supported: bool,
}

/// Extracts GPU adapter metadata and Solari RT feature availability from the render world.
pub fn probe_render_capabilities(app: &mut App) {
    let Some(render_app) = app.get_sub_app(bevy::render::RenderApp) else {
        return;
    };
    let world = render_app.world();
    let adapter = world
        .get_resource::<bevy::render::renderer::RenderAdapterInfo>()
        .map(|info| {
            let name = info.name.clone();
            let device_type = match format!("{:?}", info.device_type).as_str() {
                "DiscreteGpu" => GpuDeviceType::DiscreteGpu,
                "IntegratedGpu" => GpuDeviceType::IntegratedGpu,
                "VirtualGpu" => GpuDeviceType::VirtualGpu,
                "Cpu" => GpuDeviceType::Cpu,
                _ => GpuDeviceType::Other,
            };
            AdapterInfoSummary::new(name, device_type)
        });

    #[cfg(feature = "solari")]
    let rt_supported = world
        .get_resource::<bevy::render::renderer::RenderDevice>()
        .is_some_and(|dev| {
            dev.features()
                .contains(bevy::solari::SolariPlugins::required_wgpu_features())
        });

    #[cfg(not(feature = "solari"))]
    let rt_supported = false;

    if let Some(mut settings) = app.world_mut().get_resource_mut::<GraphicsSettings>() {
        settings.apply_adapter_probe(adapter.as_ref(), rt_supported);
    }
    app.world_mut().insert_resource(DetectedGpuCapabilities {
        adapter,
        rt_supported,
    });
}

/// Registers Bevy Solari plugins only when compiled with `--features solari` and requested.
pub fn add_optional_solari_plugins(app: &mut App, preference: GraphicsPreference) {
    #[cfg(feature = "solari")]
    if preference == GraphicsPreference::Solari {
        app.add_plugins(bevy::solari::prelude::SolariPlugins);
    }
    #[cfg(not(feature = "solari"))]
    let _ = (app, preference);
}

/// Applies the active [`GraphicsTier`] to the 3D camera entity (HDR + Bloom + Tonemapping / MSAA / Solari RT).
pub fn apply_camera_tier(
    commands: &mut Commands,
    camera_entity: Entity,
    tier: GraphicsTier,
    solari_available: bool,
) {
    let mut bloom = bevy::post_process::bloom::Bloom::NATURAL;
    bloom.intensity = 0.18;

    match tier {
        GraphicsTier::Low => {
            commands.entity(camera_entity).remove::<(
                bevy::pbr::ContactShadows,
                bevy::post_process::bloom::Bloom,
                bevy::camera::Hdr,
            )>();
            commands.entity(camera_entity).insert(Msaa::Off);
            #[cfg(feature = "solari")]
            commands
                .entity(camera_entity)
                .remove::<bevy::solari::prelude::SolariLighting>();
        }
        GraphicsTier::Medium | GraphicsTier::High => {
            // Avoid aggressive default screen-space ContactShadows which caused checkerboard dither
            // acne across curved avatar bodies and thick deck stacks on GTX 1650.
            commands
                .entity(camera_entity)
                .remove::<bevy::pbr::ContactShadows>();
            commands.entity(camera_entity).insert((
                bevy::camera::Hdr,
                bevy::core_pipeline::tonemapping::Tonemapping::TonyMcMapface,
                bloom,
                Msaa::Sample4,
            ));
            #[cfg(feature = "solari")]
            commands
                .entity(camera_entity)
                .remove::<bevy::solari::prelude::SolariLighting>();
        }
        GraphicsTier::SolariPathTracing => {
            commands
                .entity(camera_entity)
                .remove::<(bevy::pbr::ContactShadows, bevy::post_process::bloom::Bloom)>();
            #[cfg(feature = "solari")]
            if solari_available {
                commands.entity(camera_entity).insert((
                    bevy::camera::CameraMainTextureUsages::default()
                        .with(bevy::render::render_resource::TextureUsages::STORAGE_BINDING),
                    Msaa::Off,
                    bevy::solari::prelude::SolariLighting {
                        restir: true,
                        ..default()
                    },
                ));
            }
            #[cfg(not(feature = "solari"))]
            let _ = solari_available;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_resolves_discrete_integrated_and_software_adapters() {
        let discrete_nv =
            AdapterInfoSummary::new("NVIDIA GeForce RTX 4070", GpuDeviceType::DiscreteGpu);
        let discrete_amd =
            AdapterInfoSummary::new("AMD Radeon RX 7800 XT", GpuDeviceType::DiscreteGpu);
        let discrete_arc =
            AdapterInfoSummary::new("Intel(R) Arc(TM) A770", GpuDeviceType::DiscreteGpu);
        assert_eq!(
            resolve_graphics_tier(GraphicsPreference::Auto, Some(&discrete_nv), false, false),
            GraphicsTier::High
        );
        assert_eq!(
            resolve_graphics_tier(GraphicsPreference::Auto, Some(&discrete_amd), false, false),
            GraphicsTier::High
        );
        assert_eq!(
            resolve_graphics_tier(GraphicsPreference::Auto, Some(&discrete_arc), false, false),
            GraphicsTier::High
        );

        let integrated_apple =
            AdapterInfoSummary::new("Apple M3 Pro", GpuDeviceType::IntegratedGpu);
        let integrated_intel =
            AdapterInfoSummary::new("Intel(R) Iris(R) Xe", GpuDeviceType::IntegratedGpu);
        assert_eq!(
            resolve_graphics_tier(
                GraphicsPreference::Auto,
                Some(&integrated_apple),
                false,
                false
            ),
            GraphicsTier::Medium
        );
        assert_eq!(
            resolve_graphics_tier(
                GraphicsPreference::Auto,
                Some(&integrated_intel),
                false,
                false
            ),
            GraphicsTier::Medium
        );

        let software = AdapterInfoSummary::new("llvmpipe (LLVM 17, 256 bits)", GpuDeviceType::Cpu);
        assert_eq!(
            resolve_graphics_tier(GraphicsPreference::Auto, Some(&software), false, false),
            GraphicsTier::Low
        );
        assert_eq!(
            resolve_graphics_tier(GraphicsPreference::Auto, None, false, false),
            GraphicsTier::Low
        );
    }

    #[test]
    fn solari_falls_back_gracefully_without_feature_or_rt() {
        assert_eq!(
            resolve_graphics_tier(GraphicsPreference::Solari, None, false, true),
            GraphicsTier::High
        );
        assert_eq!(
            resolve_graphics_tier(GraphicsPreference::Solari, None, true, false),
            GraphicsTier::High
        );
        assert_eq!(
            resolve_graphics_tier(GraphicsPreference::Solari, None, true, true),
            GraphicsTier::SolariPathTracing
        );
    }

    #[test]
    fn cycle_next_wraps_all_tiers_and_skips_unavailable_solari() {
        assert_eq!(GraphicsTier::Low.cycle_next(), GraphicsTier::Medium);
        assert_eq!(GraphicsTier::Medium.cycle_next(), GraphicsTier::High);
        assert_eq!(
            GraphicsTier::High.cycle_next(),
            GraphicsTier::SolariPathTracing
        );
        assert_eq!(
            GraphicsTier::SolariPathTracing.cycle_next(),
            GraphicsTier::Low
        );

        assert_eq!(
            GraphicsTier::High.cycle_next_available(false),
            GraphicsTier::Low
        );
        assert_eq!(
            GraphicsTier::High.cycle_next_available(true),
            GraphicsTier::SolariPathTracing
        );
    }

    #[test]
    fn f2_cycle_skips_solari_when_plugins_not_installed_at_startup() {
        let mut settings = GraphicsSettings {
            preference: GraphicsPreference::High,
            active_tier: GraphicsTier::High,
            solari_compiled: true,
            solari_plugins_installed: false,
            rt_supported: true,
            adapter_name: Some("NVIDIA GeForce RTX 4070".to_owned()),
            fallback_notice: None,
            dirty: false,
        };
        assert!(!settings.solari_available());
        settings.cycle_tier();
        assert_eq!(settings.active_tier, GraphicsTier::Low);

        settings.solari_plugins_installed = true;
        settings.active_tier = GraphicsTier::High;
        assert!(settings.solari_available());
        settings.cycle_tier();
        assert_eq!(settings.active_tier, GraphicsTier::SolariPathTracing);
    }
}
