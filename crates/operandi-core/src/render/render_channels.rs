//! The Render item's settings as channels (GitHub #41), so they hold keys,
//! copy and paste, reset and join render passes like an item's channels.
//!
//! They belong to the Render item, which channel keys and pass groups name
//! as shader-tree layer 0 (`layer_channels::RENDER_ITEM_KEY`): a key on
//! Maximum Quality is `layer:0:samples`, and `item.channel layer:0
//! name:samples value:128` sets it. One row of [`CHANNELS`] is one setting
//! of `RenderSettings`; every set is one `Command::SetRenderSettings`, the
//! edit the panel's rows make.
//!
//! A kit renderer's own settings are channels too, named `<renderer id>/
//! <key>` and typed as the renderer declares them ([`kit_setting`]). They
//! exist while their kit is on.
//!
//! Renderer (a name) and Dicing Camera (an item) aren't numbers, so they
//! can't hold keys; passes carry them.
//!
//! Channel names are Operandi's own (provisional, as in channels.rs).
use crate::animation::ChannelKey;
use crate::channels::{Channel, ChannelType, ChannelValue, Target};
use crate::kit_render::{self, RendererSetting, SettingKind, SettingValue};
use crate::layer_channels::RENDER_ITEM_KEY;
use crate::post_effects::{
    INTENSITY_LIMIT, LENGTH_RANGE, MAX_THRESHOLD, RADIUS_RANGE, STREAK_CHOICES,
};
use crate::render_passes::{AddrTarget, ChannelAddr};
use crate::render_settings::*;
use crate::{Command, Result, Scene};

/// The Render item as a `Target::Layer`.
pub const RENDER_LAYER: u64 = 0;

/// The Render item's channel `name`, as keys name it.
pub fn key(name: &str) -> ChannelKey {
    ChannelKey::layer(RENDER_LAYER, name)
}

fn is_render_item(_: &Scene, target: Target) -> bool {
    target == Target::Layer(RENDER_LAYER)
}

/// The command that makes `change` to the scene's render settings.
fn edit(scene: &Scene, change: impl FnOnce(&mut RenderSettings) -> Result<()>) -> Result<Command> {
    let mut render = scene.render.clone();
    change(&mut render)?;
    Ok(Command::SetRenderSettings(render))
}

/// A settings field as a channel value.
trait Field {
    fn value(&self) -> ChannelValue;
    fn assign(&mut self, value: ChannelValue) -> Result<()>;
}

impl Field for u32 {
    fn value(&self) -> ChannelValue {
        ChannelValue::Int(i64::from(*self))
    }
    fn assign(&mut self, value: ChannelValue) -> Result<()> {
        let ChannelValue::Int(n) = value else {
            return Err("Expected a whole number".into());
        };
        *self = u32::try_from(n).map_err(|_| format!("{n} is out of range"))?;
        Ok(())
    }
}

impl Field for f64 {
    fn value(&self) -> ChannelValue {
        ChannelValue::Float(*self)
    }
    fn assign(&mut self, value: ChannelValue) -> Result<()> {
        *self = match value {
            ChannelValue::Float(f) => f,
            ChannelValue::Int(n) => n as f64,
            _ => return Err("Expected a number".into()),
        };
        Ok(())
    }
}

impl Field for bool {
    fn value(&self) -> ChannelValue {
        ChannelValue::Bool(*self)
    }
    fn assign(&mut self, value: ChannelValue) -> Result<()> {
        let ChannelValue::Bool(on) = value else {
            return Err("Expected true or false".into());
        };
        *self = on;
        Ok(())
    }
}

impl Field for [f64; 3] {
    fn value(&self) -> ChannelValue {
        ChannelValue::Colour(*self)
    }
    fn assign(&mut self, value: ChannelValue) -> Result<()> {
        let ChannelValue::Colour(rgb) = value else {
            return Err("Expected a colour".into());
        };
        *self = rgb;
        Ok(())
    }
}

/// The renderer's id.
impl Field for String {
    fn value(&self) -> ChannelValue {
        ChannelValue::Text(self.clone())
    }
    fn assign(&mut self, value: ChannelValue) -> Result<()> {
        let ChannelValue::Text(text) = value else {
            return Err("Expected text".into());
        };
        *self = text;
        Ok(())
    }
}

/// An item, or none.
impl Field for Option<u64> {
    fn value(&self) -> ChannelValue {
        ChannelValue::Item(*self)
    }
    fn assign(&mut self, value: ChannelValue) -> Result<()> {
        let ChannelValue::Item(id) = value else {
            return Err("Expected an item".into());
        };
        *self = id;
        Ok(())
    }
}

/// A choice: its names are its labels, in `ALL`'s order.
macro_rules! choice_field {
    ($($ty:ty),*) => {$(
        impl Field for $ty {
            fn value(&self) -> ChannelValue {
                ChannelValue::Enum(Self::ALL.iter().position(|c| c == self).unwrap_or(0))
            }
            fn assign(&mut self, value: ChannelValue) -> Result<()> {
                let ChannelValue::Enum(i) = value else {
                    return Err("Expected a choice".into());
                };
                *self = *Self::ALL.get(i).ok_or_else(|| format!("No choice {i}"))?;
                Ok(())
            }
        }
    )*};
}
choice_field!(
    Caustics,
    DenoiseGuides,
    DenoisePrefilter,
    DenoiseQuality,
    DirectLightSampling,
    PixelFilter,
    SamplingPattern
);

const FILTERS: ChannelType = ChannelType::Enum(&["Box", "Gaussian", "Blackman-Harris"]);
const PATTERNS: ChannelType = ChannelType::Enum(&["Automatic", "Tabulated Sobol", "Blue Noise"]);
const CAUSTICS: ChannelType =
    ChannelType::Enum(&["None", "Reflection Only", "Refraction Only", "Both"]);
const LIGHT_SAMPLING: ChannelType = ChannelType::Enum(&[
    "Multiple Importance",
    "Forward Path Tracing",
    "Next Event Estimation",
]);
const QUALITIES: ChannelType = ChannelType::Enum(&["High", "Balanced", "Fast"]);
const GUIDES: ChannelType = ChannelType::Enum(&["None", "Albedo", "Albedo + Normal"]);
const PREFILTERS: ChannelType = ChannelType::Enum(&["None", "Fast", "Accurate"]);
const STREAKS: ChannelType = ChannelType::Enum(&["2", "4", "6", "8"]);

/// Most a colour component takes (`GlobalIllumination::validate`,
/// `PostEffects::validate`).
const MAX_COLOUR: f64 = 1e6;
/// Maximum Radiance's panel range; scripts may set more.
const MAX_RADIANCE: f64 = 1e6;
const DEPTH: f64 = MAX_DEPTH as f64;
const EXTRA_SAMPLES: f64 = MAX_EXTRA_SAMPLES as f64;
/// The range of an on/off, choice, text or item channel: none is needed.
const ANY: (f64, f64) = (f64::MIN, f64::MAX);

/// `"name" type, (least, most), |render| field;` for each setting: its
/// channel, and the range posing keeps a curve's value in.
macro_rules! render_channels {
    ($($name:literal $ty:expr, $range:expr, |$r:ident| $field:expr;)*) => {
        /// The Render item's channels, in the panel's order.
        pub static CHANNELS: &[Channel] = &[$(Channel {
            name: $name,
            ty: $ty,
            applies: is_render_item,
            get: |scene, _| {
                let $r = &scene.render;
                Some($field.value())
            },
            set: |scene, _, value| edit(scene, |$r| $field.assign(value)),
        }),*];
        const RANGES: &[(&str, (f64, f64))] = &[$(($name, $range)),*];
    };
}

use ChannelType::{Bool, Colour, Float, Int, ItemRef, Percent, Text};

render_channels! {
    // Frame
    "frameWidth" Int, (1., MAX_FRAME as f64), |r| r.frame[0];
    "frameHeight" Int, (1., MAX_FRAME as f64), |r| r.frame[1];
    "transparentBackground" Bool, ANY, |r| r.cycles.transparent_background;
    "transparentGlass" Bool, ANY, |r| r.cycles.transparent_glass;
    "transparentRoughness" Float, (0., MAX_TRANSPARENT_ROUGHNESS), |r| r.cycles.transparent_roughness;
    // Settings
    "renderer" Text, ANY, |r| r.renderer;
    "samples" Int, (1., MAX_SAMPLES as f64), |r| r.samples;
    "noiseThreshold" Percent, (0., 1.), |r| r.adaptive_threshold;
    "pixelFilter" FILTERS, ANY, |r| r.pixel_filter;
    "filterWidth" Float, (*FILTER_WIDTH_RANGE.start(), *FILTER_WIDTH_RANGE.end()), |r| r.filter_width;
    "diffuseDepth" Int, (0., DEPTH), |r| r.diffuse_depth;
    "reflectionDepth" Int, (0., DEPTH), |r| r.reflection_depth;
    "refractionDepth" Int, (0., DEPTH), |r| r.refraction_depth;
    "volumeDepth" Int, (0., DEPTH), |r| r.cycles.volume_depth;
    "transparencyDepth" Int, (0., DEPTH), |r| r.cycles.transparency_depth;
    "totalBounces" Int, (0., DEPTH), |r| r.cycles.total_bounces;
    "minBounces" Int, (0., DEPTH), |r| r.cycles.min_bounces;
    "minTransparentBounces" Int, (0., DEPTH), |r| r.cycles.min_transparent_bounces;
    "dicingRate" Float, (*DICING_RATE_RANGE.start(), *DICING_RATE_RANGE.end()), |r| r.cycles.dicing_rate;
    "offscreenDicingScale" Float, (*OFFSCREEN_DICING_SCALE_RANGE.start(), *OFFSCREEN_DICING_SCALE_RANGE.end()), |r| r.cycles.offscreen_dicing_scale;
    "maxSubdivisions" Int, (0., MAX_SUBDIVISIONS as f64), |r| r.cycles.max_subdivisions;
    "dicingCamera" ItemRef, ANY, |r| r.cycles.dicing_camera;
    "volumeBiased" Bool, ANY, |r| r.cycles.volume_biased;
    "volumeStepRate" Float, (*VOLUME_STEP_RATE_RANGE.start(), *VOLUME_STEP_RATE_RANGE.end()), |r| r.cycles.volume_step_rate;
    "maxVolumeSteps" Int, (1., MAX_VOLUME_STEPS as f64), |r| r.cycles.max_volume_steps;
    "maxRadiance" Float, (0., MAX_RADIANCE), |r| r.max_radiance;
    "clampDirect" Float, (0., MAX_CLAMP_DIRECT), |r| r.cycles.clamp_direct;
    "minSamples" Int, (0., EXTRA_SAMPLES), |r| r.cycles.min_samples;
    "seed" Int, (0., u32::MAX as f64), |r| r.cycles.seed;
    "animateSeed" Bool, ANY, |r| r.cycles.animate_seed;
    "samplingPattern" PATTERNS, ANY, |r| r.cycles.sampling_pattern;
    "scramblingDistance" Float, (0., MAX_SCRAMBLING_DISTANCE), |r| r.cycles.scrambling_distance;
    "timeLimit" Float, (0., MAX_FINAL_MINUTES), |r| r.cycles.time_limit;
    // Global Illumination
    "ambientIntensity" Float, (0., MAX_AMBIENT_INTENSITY), |r| r.gi.ambient_intensity;
    "ambientColor" Colour, (0., MAX_COLOUR), |r| r.gi.ambient_color;
    "indirectIllumination" Bool, ANY, |r| r.gi.indirect;
    "fastGi" Bool, ANY, |r| r.cycles.fast_gi;
    "fastGiBounces" Int, (0., MAX_FAST_GI_BOUNCES as f64), |r| r.cycles.fast_gi_bounces;
    "fastGiAoFactor" Float, (0., MAX_FAST_GI_AMOUNT), |r| r.cycles.fast_gi_ao_factor;
    "fastGiAoDistance" Float, (0., MAX_FAST_GI_AMOUNT), |r| r.cycles.fast_gi_ao_distance;
    "directCaustics" Bool, ANY, |r| r.direct_caustics.enabled;
    "indirectCaustics" CAUSTICS, ANY, |r| r.caustics;
    "filterGlossy" Float, (0., MAX_FILTER_GLOSSY), |r| r.cycles.filter_glossy;
    "lightTree" Bool, ANY, |r| r.cycles.light_tree;
    "lightThreshold" Float, (0., MAX_LIGHT_THRESHOLD), |r| r.cycles.light_threshold;
    "directLightSampling" LIGHT_SAMPLING, ANY, |r| r.cycles.direct_light_sampling;
    "pathGuiding" Bool, ANY, |r| r.cycles.path_guiding;
    "surfaceGuiding" Bool, ANY, |r| r.cycles.surface_guiding;
    "volumeGuiding" Bool, ANY, |r| r.cycles.volume_guiding;
    "trainingSamples" Int, (1., EXTRA_SAMPLES), |r| r.cycles.training_samples;
    "directLight" Bool, ANY, |r| r.cycles.light_paths.direct;
    "indirectLight" Bool, ANY, |r| r.cycles.light_paths.indirect;
    "diffuseLight" Bool, ANY, |r| r.cycles.light_paths.diffuse;
    "glossyLight" Bool, ANY, |r| r.cycles.light_paths.glossy;
    "transmissionLight" Bool, ANY, |r| r.cycles.light_paths.transmission;
    "emissionLight" Bool, ANY, |r| r.cycles.light_paths.emission;
    // Performance
    "useTiling" Bool, ANY, |r| r.cycles.use_tiling;
    "tileSize" Int, (*TILE_SIZE_RANGE.start() as f64, *TILE_SIZE_RANGE.end() as f64), |r| r.cycles.tile_size;
    "textureLimit" Int, (0., MAX_TEXTURE_LIMIT as f64), |r| r.cycles.texture_limit;
    "persistentData" Bool, ANY, |r| r.cycles.persistent_data;
    "bvhSpatialSplits" Bool, ANY, |r| r.cycles.bvh_spatial_splits;
    "bvhCompact" Bool, ANY, |r| r.cycles.bvh_compact;
    // Preview
    "previewConvergence" Percent, (0., 1.), |r| r.preview_convergence;
    "previewTimeLimit" Float, (0., MAX_PREVIEW_MINUTES), |r| r.preview_time_limit;
    // Final Color's Denoising
    "denoise" Bool, ANY, |r| r.denoise;
    "denoiseQuality" QUALITIES, ANY, |r| r.cycles.denoise_quality;
    "denoiseGuides" GUIDES, ANY, |r| r.cycles.denoise_guides;
    "denoisePrefilter" PREFILTERS, ANY, |r| r.cycles.denoise_prefilter;
    // The Render window's Image Processing
    "bloom" Bool, ANY, |r| r.post.bloom.enabled;
    "bloomThreshold" Float, (0., MAX_THRESHOLD), |r| r.post.bloom.threshold;
    "bloomIntensity" Percent, (0., INTENSITY_LIMIT), |r| r.post.bloom.intensity;
    "bloomRadius" Percent, (*RADIUS_RANGE.start(), *RADIUS_RANGE.end()), |r| r.post.bloom.radius;
    "bloomTint" Colour, (0., MAX_COLOUR), |r| r.post.bloom.tint;
    "glare" Bool, ANY, |r| r.post.glare.enabled;
    "glareThreshold" Float, (0., MAX_THRESHOLD), |r| r.post.glare.threshold;
    "glareIntensity" Percent, (0., INTENSITY_LIMIT), |r| r.post.glare.intensity;
    "glareLength" Percent, (*LENGTH_RANGE.start(), *LENGTH_RANGE.end()), |r| r.post.glare.length;
    "glareTint" Colour, (0., MAX_COLOUR), |r| r.post.glare.tint;
}

/// Glare's rows that aren't stored the way channels hold them: Streaks (a
/// count that is a choice) and Angle (stored in degrees, radians here).
pub static GLARE: &[Channel] = &[
    Channel {
        name: "glareStreaks",
        ty: STREAKS,
        applies: is_render_item,
        get: |s, _| {
            let now = s.render.post.glare.streaks;
            let i = STREAK_CHOICES.iter().position(|&n| n == now);
            Some(ChannelValue::Enum(i.unwrap_or(0)))
        },
        set: |s, _, v| {
            let ChannelValue::Enum(i) = v else {
                return Err("Expected a choice".into());
            };
            let n = *STREAK_CHOICES.get(i).ok_or("Streaks is 2, 4, 6 or 8")?;
            edit(s, |r| {
                r.post.glare.streaks = n;
                Ok(())
            })
        },
    },
    Channel {
        name: "glareAngle",
        ty: ChannelType::Angle,
        applies: is_render_item,
        get: |s, _| Some(ChannelValue::Float(s.render.post.glare.angle.to_radians())),
        set: |s, _, v| {
            let mut radians = 0.;
            radians.assign(v)?;
            edit(s, |r| {
                r.post.glare.angle = radians.to_degrees();
                Ok(())
            })
        },
    },
];

/// `value` kept inside channel `base`'s range: a curve may run past it
/// between keys.
pub(crate) fn in_range(base: &str, value: f64) -> f64 {
    RANGES
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(base))
        .map_or(value, |(_, (least, most))| value.clamp(*least, *most))
}

// ------------------------------------------------------------ kit renderers

/// The channel of a kit renderer's setting.
pub fn kit_channel(renderer: &str, setting: &RendererSetting) -> String {
    format!("{renderer}/{}", setting.key)
}

/// The kit renderer setting channel `name` is, with its renderer's id.
pub(crate) fn kit_setting(name: &str) -> Option<(String, RendererSetting)> {
    let (id, key) = name.split_once('/')?;
    let renderer = kit_render::renderer(id)?;
    let setting = renderer.setting(key)?.clone();
    Some((renderer.id, setting))
}

/// Whether a setting's channel can hold keys: not text, and with a key
/// that commands can name in a list of channels.
pub fn kit_keyable(setting: &RendererSetting) -> bool {
    setting.kind != SettingKind::String
        && !setting
            .key
            .contains(|c: char| c.is_whitespace() || c == ',' || c == '"')
}

/// The scene renderer's settings as channel names.
pub fn kit_names(scene: &Scene) -> Vec<String> {
    kit_render::renderer(&scene.render.renderer).map_or_else(Vec::new, |r| {
        r.settings.iter().map(|s| kit_channel(&r.id, s)).collect()
    })
}

pub(crate) fn kit_read(scene: &Scene, name: &str) -> Option<f64> {
    let (id, setting) = kit_setting(name)?;
    kit_render::setting_value(&scene.render, &id, &setting).number()
}

pub(crate) fn kit_write(scene: &mut Scene, name: &str, value: f64) -> Result<()> {
    let (id, setting) = kit_setting(name).ok_or("No such renderer setting")?;
    let value = match setting.kind {
        // On from halfway, as every on/off channel poses.
        SettingKind::Bool => SettingValue::Bool(value >= 0.5),
        _ => SettingValue::Float(value),
    };
    kit_render::set_setting_value(&mut scene.render, &id, &setting, &value)
}

/// `item.channel layer:0 name:<renderer>/<key> value:?`.
pub(crate) fn channel_get(target: Target, scene: &Scene, name: &str) -> Option<Result<String>> {
    if target != Target::Layer(RENDER_LAYER) {
        return None;
    }
    let (id, setting) = kit_setting(name)?;
    Some(Ok(
        kit_render::setting_value(&scene.render, &id, &setting).to_string()
    ))
}

/// `item.channel layer:0 name:<renderer>/<key> value:<v>`.
pub(crate) fn channel_command(
    target: Target,
    scene: &Scene,
    name: &str,
    value: &str,
) -> Option<Result<Command>> {
    if target != Target::Layer(RENDER_LAYER) {
        return None;
    }
    let (id, setting) = kit_setting(name)?;
    let Some(typed) = setting.parse(value) else {
        return Some(Err(format!("{name} takes {}", setting.kind.describe())));
    };
    Some(edit(scene, |r| {
        kit_render::set_setting_value(r, &id, &setting, &typed)
    }))
}

// ------------------------------------------------------------ defaults, files

/// Whether the Render item's channel `name` (or a colour component) is one
/// of its settings, not a user channel (an older scene may have one of the
/// same name).
fn is_setting(scene: &Scene, name: &str) -> bool {
    let base = crate::channels::component(name).0;
    let user = &scene.animation.rig;
    user.user_channel(RENDER_ITEM_KEY, name).is_none()
        && (name.contains('/') || CHANNELS.iter().chain(GLARE).any(|c| c.name == base))
}

/// The value a new scene has in the Render item's setting `name`: what
/// Reset puts back. `None` when it isn't a setting.
pub(crate) fn default_value(scene: &Scene, key: &ChannelKey) -> Option<f64> {
    let name = key.channel.as_str();
    if key.item != RENDER_ITEM_KEY || !is_setting(scene, name) {
        return None;
    }
    if let Some((_, setting)) = kit_setting(name) {
        return setting.default.number();
    }
    let fresh = Scene {
        render: RenderSettings::new_scene(),
        ..Scene::default()
    };
    crate::layer_channels::read(&fresh, RENDER_LAYER, name)
}

/// Whether the scene keys the Render item's settings or carries them in a
/// pass group (scene-features/render_channels.feature). Its user channels
/// are older.
pub(crate) fn has_render_channels(scene: &Scene) -> bool {
    let anim = &scene.animation;
    let ours = |k: &ChannelKey| k.item == RENDER_ITEM_KEY && is_setting(scene, &k.channel);
    let in_actor = |a: &crate::anim::actors::Actor| {
        a.channels.iter().any(ours)
            || a.actions.iter().any(|x| x.values.keys().any(ours))
            || a.poses.iter().any(|x| x.values.keys().any(ours))
    };
    let in_pass =
        |a: &ChannelAddr| a.target == AddrTarget::Layer(RENDER_LAYER) && is_setting(scene, &a.name);
    anim.channels.keys().any(ours)
        || anim.locked.iter().any(ours)
        || anim.actors.parked.keys().any(ours)
        || anim.actors.list.iter().any(in_actor)
        || (scene.render_passes.groups.iter()).any(|g| g.channels.iter().any(in_pass))
}
