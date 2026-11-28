//! Effects: what lights up, when, and how it mixes with what's underneath.

use crate::settings::{SettingRange, SettingSpec, choices, effect_params};
use crate::{Curve, CurveInputs, CurveTime, DmxValues, EffectId, Rgb, ShaderInputs, TimingTrackId};
use pf_model::{BufferTransform, RenderStyle};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// The colors an effect draws with. An empty palette draws white.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Palette {
    #[serde(default)]
    pub colors: Vec<Rgb>,
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            colors: vec![Rgb::WHITE],
        }
    }
}

impl Palette {
    pub fn new(colors: impl Into<Vec<Rgb>>) -> Self {
        Self {
            colors: colors.into(),
        }
    }
}

/// How an effect's colors combine with the layers below it **on the same row**. Rows don't
/// blend with each other: a later row covers an earlier one by coverage (where it's lit).
/// Layer 0 is the bottom layer (the opposite of xLights, where layer 1 is drawn on top).
// The lowest effect drawn on a row at any moment always covers, whatever its blend, as in xLights
// (there is nothing below it to mix with). Apart from Normal, the blends work on the colors as
// they show (dimmed by coverage and fades), as xLights' layer methods do, and "lit" means
// brighter than black on an 8-bit pixel. Each variant notes xLights' name for it, where "1" is
// this effect and "2" the layers below it. Not here: xLights' "Effect 1" and "Effect 2" (they
// cross-fade by the layer mix amount, which PixelFlow doesn't have). The notes are plain comments
// so the AI tools' schema stays small.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Blend {
    /// Covers what's below where lit.
    #[default]
    Normal,
    /// Adds its light.
    // xLights: Additive.
    Add,
    /// Takes its light away.
    // xLights: Subtractive.
    Subtract,
    /// The brighter of the two, per channel.
    Max,
    /// The darker of the two, per channel.
    Min,
    /// Tints what's below by its colors.
    Multiply,
    /// Averages the two where both are lit.
    Average,
    /// Shows where lit; what's below elsewhere.
    // xLights: 1 reveals 2.
    Over,
    /// Shows only where what's below is dark.
    // xLights: 2 reveals 1, and Layered (the same).
    Behind,
    /// Blacks out what's below where lit.
    // xLights: 1 is Mask.
    Mask,
    /// What's below only where lit; black elsewhere.
    // xLights: 1 is True Unmask.
    Reveal,
    /// What's below at its brightness where lit; black elsewhere.
    // xLights: 1 is Unmask.
    RevealBrightness,
    /// Shows only where what's below is dark; black elsewhere.
    // xLights: 2 is Mask.
    CutOut,
    /// Shows only where what's below is lit; black elsewhere.
    // xLights: 2 is True Unmask.
    Clip,
    /// Its colors at the brightness of what's below; black where that's dark.
    // xLights: 2 is Unmask.
    ClipBrightness,
    /// Shifts the hue of what's below where lit.
    // xLights: Shadow 1 on 2.
    Shadow,
    /// Its colors, hue shifted by what's below.
    // xLights: Shadow 2 on 1.
    ShadowBelow,
    /// Shows only where both are lit.
    Highlight,
    /// Adds its light only where what's below is lit.
    // xLights: Highlight Vibrant.
    HighlightAdd,
    /// Shows on the bottom half; what's below on the top half.
    // xLights: Bottom-Top.
    BottomHalf,
    /// Shows on the left half; what's below on the right half.
    // xLights: Left-Right.
    LeftHalf,
}

impl Blend {
    pub const ALL: [Blend; 21] = [
        Blend::Normal,
        Blend::Add,
        Blend::Subtract,
        Blend::Max,
        Blend::Min,
        Blend::Multiply,
        Blend::Average,
        Blend::Over,
        Blend::Behind,
        Blend::Mask,
        Blend::Reveal,
        Blend::RevealBrightness,
        Blend::CutOut,
        Blend::Clip,
        Blend::ClipBrightness,
        Blend::Shadow,
        Blend::ShadowBelow,
        Blend::Highlight,
        Blend::HighlightAdd,
        Blend::BottomHalf,
        Blend::LeftHalf,
    ];

    /// The blend's name in files (`"cutOut"`).
    pub fn key(self) -> &'static str {
        match self {
            Blend::Normal => "normal",
            Blend::Add => "add",
            Blend::Subtract => "subtract",
            Blend::Max => "max",
            Blend::Min => "min",
            Blend::Multiply => "multiply",
            Blend::Average => "average",
            Blend::Over => "over",
            Blend::Behind => "behind",
            Blend::Mask => "mask",
            Blend::Reveal => "reveal",
            Blend::RevealBrightness => "revealBrightness",
            Blend::CutOut => "cutOut",
            Blend::Clip => "clip",
            Blend::ClipBrightness => "clipBrightness",
            Blend::Shadow => "shadow",
            Blend::ShadowBelow => "shadowBelow",
            Blend::Highlight => "highlight",
            Blend::HighlightAdd => "highlightAdd",
            Blend::BottomHalf => "bottomHalf",
            Blend::LeftHalf => "leftHalf",
        }
    }
}

/// One timed effect on a layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Effect {
    pub id: EffectId,
    /// When the effect starts, in milliseconds from the start of the sequence.
    pub start_ms: u64,
    /// When it ends (exclusive).
    pub end_ms: u64,
    /// The effect's kind and settings (`params.kind` names the kind).
    pub params: EffectParams,
    #[serde(default)]
    pub palette: Palette,
    #[serde(default)]
    pub blend: Blend,
    #[serde(default)]
    pub fade_in_ms: u32,
    #[serde(default)]
    pub fade_out_ms: u32,
    /// Sparkles on lit pixels: 0 (none) to 200.
    // xLights' palette Sparkles slider: each lit pixel flashes `sparkle_color` once every
    // `208 - sparkles` frames, at its own random moment (see pf-render's sparkles). Up to
    // [`crate::MAX_SPARKLES`].
    #[serde(default)]
    pub sparkles: u32,
    #[serde(default = "white")]
    pub sparkle_color: Rgb,
    /// Sparkles follow the music: as many as its loudness, up to `sparkles`.
    // xLights' "Music" sparkles checkbox: the count times the music's peak in the frame. Without
    // the music, the steady count.
    #[serde(default, skip_serializing_if = "is_false")]
    pub music_sparkles: bool,
    /// Softens the effect: 0 (none) to 14.
    // Before it mixes with the layers below; xLights' Blur setting minus one, up to
    // [`crate::MAX_BLUR`].
    #[serde(default)]
    pub blur: u32,
    /// Turns its colors round the color wheel: -1 to 1.
    // The five color adjustments are xLights' (its color panel's Hue, Saturation, and Value
    // adjustments, Brightness, and Contrast), applied to what the effect drew as xLights applies
    // them: hue, saturation, and value before the sparkles, brightness and contrast after, all
    // before the effect fades and mixes with the layers below (see pf-render's `adjust`). A full
    // turn of hue is 1; saturation and value are added to and stop at their ends. Their notes
    // are short so the AI tools' schema stays small.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub hue_adjust: f32,
    /// Added to saturation: -1 to 1.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub saturation_adjust: f32,
    /// Added to lightness: -1 to 1.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub value_adjust: f32,
    /// 1 as drawn; 0 to 4.
    // Up to [`crate::MAX_BRIGHTNESS`].
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub brightness: f32,
    /// -1 to 1.
    // Above 0 it darkens the darker colors (value under a half) and brightens the brighter
    // ones; below 0, the other way.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub contrast: f32,
    /// How the target's pixels are laid out for the effect (the target's own layout by default).
    #[serde(default, skip_serializing_if = "is_default")]
    #[cfg_attr(feature = "schema", schemars(description = ""))]
    pub render_style: RenderStyle,
    /// Turns or flips the layout the effect draws on.
    #[serde(default, skip_serializing_if = "is_default")]
    #[cfg_attr(feature = "schema", schemars(description = ""))]
    pub buffer_transform: BufferTransform,
    /// Settings that change over the effect, by key (a `params` number setting, `sparkles`,
    /// `blur`, `brightness`, or an `…Adjust`).
    // Each takes the place of that setting's value while the effect plays.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub curves: BTreeMap<String, Curve>,
}

fn white() -> Rgb {
    Rgb::WHITE
}

fn one() -> f32 {
    1.0
}

fn is_zero(value: &f32) -> bool {
    *value == 0.0
}

fn is_one(value: &f32) -> bool {
    *value == 1.0
}

/// An effect-wide number setting that isn't a whole number: its key in files, the name people
/// see, its range, and its value when left alone.
struct Adjustment {
    key: &'static str,
    label: &'static str,
    min: f32,
    max: f32,
    neutral: f32,
}

/// The color adjustments every effect has, in the order they're listed. All but the last can
/// change over the effect.
const ADJUSTMENTS: [Adjustment; 5] = [
    Adjustment {
        key: "hueAdjust",
        label: "Hue shift",
        min: -1.0,
        max: 1.0,
        neutral: 0.0,
    },
    Adjustment {
        key: "saturationAdjust",
        label: "Saturation shift",
        min: -1.0,
        max: 1.0,
        neutral: 0.0,
    },
    Adjustment {
        key: "valueAdjust",
        label: "Lightness shift",
        min: -1.0,
        max: 1.0,
        neutral: 0.0,
    },
    Adjustment {
        key: "brightness",
        label: "Brightness",
        min: 0.0,
        max: crate::MAX_BRIGHTNESS,
        neutral: 1.0,
    },
    Adjustment {
        key: "contrast",
        label: "Contrast",
        min: -1.0,
        max: 1.0,
        neutral: 0.0,
    },
];

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

fn is_false(value: &bool) -> bool {
    !value
}

/// A number setting a curve can change: its range, and whether it's a whole number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurveRange {
    pub min: f32,
    pub max: f32,
    pub whole: bool,
}

impl Effect {
    /// A new effect of `kind` with default settings and a white palette.
    pub fn new(kind: EffectKind, start_ms: u64, end_ms: u64) -> Self {
        Self {
            id: EffectId::new(),
            start_ms,
            end_ms,
            params: EffectParams::default_for(kind),
            palette: Palette::default(),
            blend: Blend::default(),
            fade_in_ms: 0,
            fade_out_ms: 0,
            sparkles: 0,
            sparkle_color: Rgb::WHITE,
            music_sparkles: false,
            blur: 0,
            hue_adjust: 0.0,
            saturation_adjust: 0.0,
            value_adjust: 0.0,
            brightness: 1.0,
            contrast: 0.0,
            render_style: RenderStyle::Default,
            buffer_transform: BufferTransform::None,
            curves: BTreeMap::new(),
        }
    }

    /// The effect-wide settings a curve can change besides `sparkles` and `blur`: the color
    /// adjustments but contrast (which xLights holds steady too).
    pub const ADJUSTMENT_CURVES: [&'static str; 4] =
        ["hueAdjust", "saturationAdjust", "valueAdjust", "brightness"];

    /// The color adjustment `key`, where it's kept.
    fn adjustment(&mut self, key: &str) -> Option<&mut f32> {
        Some(match key {
            "hueAdjust" => &mut self.hue_adjust,
            "saturationAdjust" => &mut self.saturation_adjust,
            "valueAdjust" => &mut self.value_adjust,
            "brightness" => &mut self.brightness,
            "contrast" => &mut self.contrast,
            _ => return None,
        })
    }

    /// The range of the number setting `key` a curve can change on an effect of `kind`: one of
    /// the kind's number settings, `sparkles`, `blur`, or a color adjustment but contrast.
    /// `None` for any other key.
    ///
    /// One number of a shader's inputs (`inputs.<name>`, and `.x` or `.y` of a point) can change
    /// too. Its range is the shader file's to give, which isn't known here, so it's as wide as
    /// any input's can be; the renderer brings the value inside the file's own.
    pub fn curve_range(kind: EffectKind, key: &str) -> Option<CurveRange> {
        let whole = |max: u32| CurveRange {
            min: 0.0,
            max: max as f32,
            whole: true,
        };
        match key {
            "sparkles" => return Some(whole(crate::MAX_SPARKLES)),
            "blur" => return Some(whole(crate::MAX_BLUR)),
            _ => {}
        }
        if Self::ADJUSTMENT_CURVES.contains(&key) {
            return ADJUSTMENTS.iter().find(|a| a.key == key).map(|a| CurveRange {
                min: a.min,
                max: a.max,
                whole: false,
            });
        }
        if let Some((setting, part)) = key.split_once('.') {
            let channels = kind
                .settings()
                .iter()
                .any(|s| s.key == setting && s.range == SettingRange::DmxChannels);
            if channels {
                return DmxValues::channel_of(part).map(|_| whole(255));
            }
            let inputs = kind
                .settings()
                .iter()
                .any(|s| s.key == setting && s.range == SettingRange::ShaderInputs);
            return (inputs && crate::ShaderInputs::is_part(part)).then_some(CurveRange {
                min: -crate::MAX_SHADER_NUMBER,
                max: crate::MAX_SHADER_NUMBER,
                whole: false,
            });
        }
        match kind.settings().iter().find(|s| s.key == key)?.range {
            SettingRange::Number { min, max, .. } => Some(CurveRange {
                min,
                max,
                whole: false,
            }),
            SettingRange::Int { min, max, .. } => Some(CurveRange {
                min: min as f32,
                max: max as f32,
                whole: true,
            }),
            _ => None,
        }
    }

    /// Pulls the settings every effect has into range: sparkles, blur, the color adjustments, and
    /// curves (see [`EffectParams::sanitize`] for the kind's own). Curves on settings the kind
    /// doesn't have are dropped.
    pub fn sanitize(&mut self) {
        self.params.sanitize();
        self.sparkles = self.sparkles.min(crate::MAX_SPARKLES);
        self.blur = self.blur.min(crate::MAX_BLUR);
        for a in &ADJUSTMENTS {
            if let Some(value) = self.adjustment(a.key) {
                *value = if value.is_nan() {
                    a.neutral
                } else {
                    value.clamp(a.min, a.max)
                };
            }
        }
        let kind = self.kind();
        self.curves
            .retain(|key, curve| match Self::curve_range(kind, key) {
                Some(range) => {
                    curve.sanitize(range.min, range.max);
                    true
                }
                None => false,
            });
    }

    /// Where the effect is in its own time at `t_ms`: 0 at its start, approaching 1 at its end.
    pub fn progress(&self, t_ms: u64) -> f32 {
        let length = self.duration_ms().max(1);
        let elapsed = t_ms.saturating_sub(self.start_ms);
        (elapsed as f64 / length as f64).clamp(0.0, 1.0) as f32
    }

    /// The effect as it plays at `t_ms`: each curve's value at that moment in place of its
    /// setting (the effect itself when it has no curves). Curves that follow the music or a
    /// timing track sit halfway (see [`Effect::at_with`]).
    pub fn at(&self, t_ms: u64) -> Cow<'_, Effect> {
        self.at_with(t_ms, &CurveInputs::default())
    }

    /// [`Effect::at`] with the music and timing tracks that curves (and music sparkles) follow.
    pub fn at_with(&self, t_ms: u64, inputs: &CurveInputs) -> Cow<'_, Effect> {
        let music = self.music_sparkles.then_some(inputs.peak).flatten();
        if self.curves.is_empty() && music.is_none() {
            return Cow::Borrowed(self);
        }
        let at = CurveTime {
            start_ms: self.start_ms,
            end_ms: self.end_ms,
            t_ms,
        };
        let mut now = Effect {
            id: self.id,
            start_ms: self.start_ms,
            end_ms: self.end_ms,
            params: self.params.clone(),
            palette: self.palette.clone(),
            blend: self.blend,
            fade_in_ms: self.fade_in_ms,
            fade_out_ms: self.fade_out_ms,
            sparkles: self.sparkles,
            sparkle_color: self.sparkle_color,
            music_sparkles: self.music_sparkles,
            blur: self.blur,
            hue_adjust: self.hue_adjust,
            saturation_adjust: self.saturation_adjust,
            value_adjust: self.value_adjust,
            brightness: self.brightness,
            contrast: self.contrast,
            render_style: self.render_style,
            buffer_transform: self.buffer_transform,
            curves: BTreeMap::new(),
        };
        for (key, curve) in &self.curves {
            let value = curve.value_in(at, inputs);
            // Saturating casts: NaN becomes 0, and the limits clamp the rest.
            match key.as_str() {
                "sparkles" => now.sparkles = (value.round() as u32).min(crate::MAX_SPARKLES),
                "blur" => now.blur = (value.round() as u32).min(crate::MAX_BLUR),
                key if Self::ADJUSTMENT_CURVES.contains(&key) => {
                    if let Some(setting) = now.adjustment(key) {
                        *setting = value;
                    }
                }
                _ => {
                    now.params.set_number(key, value);
                }
            }
        }
        if let Some(peak) = music {
            // xLights' `(int)(factor * count)`.
            let frame = t_ms / u64::from(if inputs.frame_ms == 0 { 50 } else { inputs.frame_ms });
            now.sparkles = (peak(frame).clamp(0.0, 1.0) * now.sparkles as f32) as u32;
        }
        Cow::Owned(now)
    }

    /// The first setting outside its range, in plain words (see [`EffectParams::setting_problem`]).
    pub fn setting_problem(&self) -> Option<String> {
        if let Some(problem) = self.params.setting_problem() {
            return Some(problem);
        }
        if self.sparkles > crate::MAX_SPARKLES {
            return Some(format!(
                "Sparkles is {}; use 0 to {}",
                self.sparkles,
                crate::MAX_SPARKLES
            ));
        }
        if self.blur > crate::MAX_BLUR {
            return Some(format!("Blur is {}; use 0 to {}", self.blur, crate::MAX_BLUR));
        }
        for (a, value) in ADJUSTMENTS.iter().zip([
            self.hue_adjust,
            self.saturation_adjust,
            self.value_adjust,
            self.brightness,
            self.contrast,
        ]) {
            if !value.is_finite() {
                return Some(format!(
                    "{} isn't a usable number; use {} to {}",
                    a.label, a.min, a.max
                ));
            }
            if !(a.min..=a.max).contains(&value) {
                return Some(format!("{} is {value}; use {} to {}", a.label, a.min, a.max));
            }
        }
        let kind = self.kind();
        for (key, curve) in &self.curves {
            let Some(range) = Self::curve_range(kind, key) else {
                return Some(format!(
                    "'{key}' can't change over the effect: the {} effect has no number setting by that name",
                    kind.label()
                ));
            };
            if let Some(why) = curve.problem(range.min, range.max) {
                let label = match key.as_str() {
                    "sparkles" => "Sparkles",
                    "blur" => "Blur",
                    key if Self::ADJUSTMENT_CURVES.contains(&key) => {
                        ADJUSTMENTS.iter().find(|a| a.key == key).map_or("A", |a| a.label)
                    }
                    // One number of a setting that holds several goes by its own name.
                    key => match key.split_once('.') {
                        Some((_, part)) => part,
                        None => kind
                            .settings()
                            .iter()
                            .find(|s| s.key == key)
                            .map_or("A", |s| s.label),
                    },
                };
                return Some(format!("{label}'s curve {why}"));
            }
        }
        None
    }

    pub fn kind(&self) -> EffectKind {
        self.params.kind()
    }

    pub fn with_palette(mut self, colors: impl Into<Vec<Rgb>>) -> Self {
        self.palette = Palette::new(colors);
        self
    }

    pub fn with_params(mut self, params: EffectParams) -> Self {
        self.params = params;
        self
    }

    pub fn duration_ms(&self) -> u64 {
        self.end_ms.saturating_sub(self.start_ms)
    }

    /// True when the effect is lit at `t_ms` (`start <= t < end`).
    pub fn is_active_at(&self, t_ms: u64) -> bool {
        self.start_ms <= t_ms && t_ms < self.end_ms
    }

    /// True when the two effects share any time.
    pub fn overlaps(&self, other: &Effect) -> bool {
        self.start_ms < other.end_ms && other.start_ms < self.end_ms
    }
}

/// The kinds of effect PixelFlow can render.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum EffectKind {
    On,
    Off,
    ColorWash,
    Fade,
    Chase,
    Bars,
    Wave,
    Twinkle,
    Shimmer,
    Strobe,
    Spiral,
    Fire,
    Meteors,
    Ripple,
    Shape,
    Fan,
    Morph,
    Circles,
    Pinwheel,
    Snowflakes,
    Leaves,
    Plasma,
    Butterfly,
    Garlands,
    Lines,
    Life,
    Tendril,
    Text,
    Faces,
    VuMeter,
    Impact,
    Wipe,
    Lightning,
    Pulse,
    Sing,
    ColorShift,
    Dancer,
    Picture,
    Shockwave,
    Fill,
    Fireworks,
    Shader,
    Dmx,
    MovingHead,
    Servo,
}

impl EffectKind {
    pub const ALL: [EffectKind; 45] = [
        EffectKind::On,
        EffectKind::Off,
        EffectKind::ColorWash,
        EffectKind::Fade,
        EffectKind::Chase,
        EffectKind::Bars,
        EffectKind::Wave,
        EffectKind::Twinkle,
        EffectKind::Shimmer,
        EffectKind::Strobe,
        EffectKind::Spiral,
        EffectKind::Fire,
        EffectKind::Meteors,
        EffectKind::Ripple,
        EffectKind::Shape,
        EffectKind::Fan,
        EffectKind::Morph,
        EffectKind::Circles,
        EffectKind::Pinwheel,
        EffectKind::Snowflakes,
        EffectKind::Leaves,
        EffectKind::Plasma,
        EffectKind::Butterfly,
        EffectKind::Garlands,
        EffectKind::Lines,
        EffectKind::Life,
        EffectKind::Tendril,
        EffectKind::Text,
        EffectKind::Faces,
        EffectKind::VuMeter,
        EffectKind::Impact,
        EffectKind::Wipe,
        EffectKind::Lightning,
        EffectKind::Pulse,
        EffectKind::Sing,
        EffectKind::ColorShift,
        EffectKind::Dancer,
        EffectKind::Picture,
        EffectKind::Shockwave,
        EffectKind::Fill,
        EffectKind::Fireworks,
        EffectKind::Shader,
        EffectKind::Dmx,
        EffectKind::MovingHead,
        EffectKind::Servo,
    ];

    /// An effect that sets DMX fixtures' channels once the frame is drawn, and draws no color
    /// (DMX, Moving Head, Servo).
    pub fn sets_channels(self) -> bool {
        matches!(self, EffectKind::Dmx | EffectKind::MovingHead | EffectKind::Servo)
    }

    /// The name people see.
    pub fn label(self) -> &'static str {
        match self {
            EffectKind::On => "On",
            EffectKind::Off => "Off",
            EffectKind::ColorWash => "Color Wash",
            EffectKind::Fade => "Fade",
            EffectKind::Chase => "Chase",
            EffectKind::Bars => "Bars",
            EffectKind::Wave => "Wave",
            EffectKind::Twinkle => "Twinkle",
            EffectKind::Shimmer => "Shimmer",
            EffectKind::Strobe => "Strobe",
            EffectKind::Spiral => "Spiral",
            EffectKind::Fire => "Fire",
            EffectKind::Meteors => "Meteors",
            EffectKind::Ripple => "Ripple",
            EffectKind::Shape => "Shape",
            EffectKind::Fan => "Fan",
            EffectKind::Morph => "Morph",
            EffectKind::Circles => "Circles",
            EffectKind::Pinwheel => "Pinwheel",
            EffectKind::Snowflakes => "Snowflakes",
            EffectKind::Leaves => "Autumn Leaves",
            EffectKind::Plasma => "Plasma",
            EffectKind::Butterfly => "Butterfly",
            EffectKind::Garlands => "Garlands",
            EffectKind::Lines => "Lines",
            EffectKind::Life => "Life",
            EffectKind::Tendril => "Tendril",
            EffectKind::Text => "Text",
            EffectKind::Faces => "Faces",
            EffectKind::VuMeter => "VU Meter",
            EffectKind::Impact => "Impact",
            EffectKind::Wipe => "Wipe",
            EffectKind::Lightning => "Lightning",
            EffectKind::Pulse => "Pulse",
            EffectKind::Sing => "Sing",
            EffectKind::ColorShift => "Color Shift",
            EffectKind::Dancer => "Dancer",
            EffectKind::Picture => "Picture",
            EffectKind::Shockwave => "Shockwave",
            EffectKind::Fill => "Fill",
            EffectKind::Fireworks => "Fireworks",
            EffectKind::Shader => "Shader",
            EffectKind::Dmx => "DMX",
            EffectKind::MovingHead => "Moving Head",
            EffectKind::Servo => "Servo",
        }
    }

    /// What the effect looks like, in a sentence.
    pub fn description(self) -> &'static str {
        match self {
            EffectKind::On => {
                "A solid color, or the palette spread across the prop, at a steady or changing brightness."
            }
            EffectKind::Off => "Black: hides the layers below.",
            EffectKind::ColorWash => "Blends through the palette over the effect.",
            EffectKind::Fade => "The first palette color fading in or out.",
            EffectKind::Chase => "Bands of light moving along the pixels in wiring order.",
            EffectKind::Bars => "Stripes in the palette colors sliding across or up the prop.",
            EffectKind::Wave => "A wavy line rolling across the prop.",
            EffectKind::Twinkle => "Random pixels softly brightening and dimming.",
            EffectKind::Shimmer => "The whole prop flickering on and off.",
            EffectKind::Strobe => "Random pixels flashing, a new set each flash.",
            EffectKind::Spiral => "Diagonal stripes turning around the prop (made for trees and matrices).",
            EffectKind::Fire => "Flames rising from the bottom of the prop.",
            EffectKind::Meteors => "Streaks of light with fading tails.",
            EffectKind::Ripple => "Rings spreading out from the center of the prop.",
            EffectKind::Shape => {
                "Shapes (stars, hearts, snowflakes, and more) appearing, growing, and fading."
            }
            EffectKind::Fan => "Blades of color spinning out from a center point.",
            EffectKind::Morph => "A line sweeping from one place to another, with a head and a fading tail.",
            EffectKind::Circles => "Balls of color moving around the prop, or rings spreading from a point.",
            EffectKind::Pinwheel => "Arms of color turning around a center point, like a pinwheel.",
            EffectKind::Snowflakes => "Snowflakes drifting across the prop, or falling and piling up.",
            EffectKind::Leaves => {
                "Autumn leaves falling into a pile, then blowing away when full; repeats on matrices and pillars."
            }
            EffectKind::Plasma => "Swirling waves of color flowing over the prop.",
            EffectKind::Butterfly => "Shifting patterns of color, like a butterfly's wings.",
            EffectKind::Garlands => "Rows of swags stacking up the prop, one after another.",
            EffectKind::Lines => "Lines bouncing around the prop, with fading trails.",
            EffectKind::Life => "Cells living and dying by the rules of the Game of Life.",
            EffectKind::Tendril => "Tendrils trailing after a point that moves around the prop.",
            EffectKind::Text => "Words scrolling across the prop, or standing still.",
            EffectKind::Faces => {
                "A singing face: the prop's face mouths the words on a timing track, with eyes that blink."
            }
            EffectKind::VuMeter => "Bars, levels, and flashes that follow the music or a timing track.",
            EffectKind::Impact => "A full-brightness hit that fades away, for the big moments.",
            EffectKind::Wipe => {
                "Color sweeping across the prop (or the whole layout), then holding or clearing."
            }
            EffectKind::Lightning => "Bolts and flashes that flicker like real lightning.",
            EffectKind::Pulse => "Brightness breathing with the beat, a timing track, or the music.",
            EffectKind::Sing => {
                "Any prop sings along: brightness, a mouth bar, or a fill that follows the lyrics."
            }
            EffectKind::ColorShift => {
                "The palette colors changing one to the next, everywhere at once or sweeping across."
            }
            EffectKind::Dancer => {
                "A skeleton, ghost, witch, Santa, snowman, or elf dancing to the beat; for matrices."
            }
            EffectKind::Picture => {
                "Your own picture or animated GIF, fitted to the prop: still, scrolling, or zooming; for matrices."
            }
            EffectKind::Shockwave => {
                "One ring bursting out from a point, widening and changing color as it goes."
            }
            EffectKind::Fill => "Color filling the prop from one side, the palette spread along the way.",
            EffectKind::Fireworks => {
                "Bursts of sparks that fly out, fall, and fade: at random, on a timing track, or with the music."
            }
            EffectKind::Shader => {
                "A shader file's moving pattern drawn over the prop: one of PixelFlow's own, or your own file."
            }
            EffectKind::Dmx => {
                "Sets a DMX fixture's channels directly (strobe, modes, anything color can't say), changing with curves."
            }
            EffectKind::MovingHead => {
                "Points moving heads: still, or sweeping, circling or wandering, fanned across a group, lit in the palette's colors."
            }
            EffectKind::Servo => {
                "Turns servos to a position, or sweeps, waves or steps them, fanned across a group."
            }
        }
    }

    /// The kind's settings table: keys, labels, ranges (see [`crate::effect_catalog`]).
    pub fn settings(self) -> &'static [SettingSpec] {
        match self {
            EffectKind::On => OnParams::SETTINGS,
            EffectKind::Off => OffParams::SETTINGS,
            EffectKind::ColorWash => ColorWashParams::SETTINGS,
            EffectKind::Fade => FadeParams::SETTINGS,
            EffectKind::Chase => ChaseParams::SETTINGS,
            EffectKind::Bars => BarsParams::SETTINGS,
            EffectKind::Wave => WaveParams::SETTINGS,
            EffectKind::Twinkle => TwinkleParams::SETTINGS,
            EffectKind::Shimmer => ShimmerParams::SETTINGS,
            EffectKind::Strobe => StrobeParams::SETTINGS,
            EffectKind::Spiral => SpiralParams::SETTINGS,
            EffectKind::Fire => FireParams::SETTINGS,
            EffectKind::Meteors => MeteorsParams::SETTINGS,
            EffectKind::Ripple => RippleParams::SETTINGS,
            EffectKind::Shape => ShapeParams::SETTINGS,
            EffectKind::Fan => FanParams::SETTINGS,
            EffectKind::Morph => MorphParams::SETTINGS,
            EffectKind::Circles => CirclesParams::SETTINGS,
            EffectKind::Pinwheel => PinwheelParams::SETTINGS,
            EffectKind::Snowflakes => SnowflakesParams::SETTINGS,
            EffectKind::Leaves => LeavesParams::SETTINGS,
            EffectKind::Plasma => PlasmaParams::SETTINGS,
            EffectKind::Butterfly => ButterflyParams::SETTINGS,
            EffectKind::Garlands => GarlandsParams::SETTINGS,
            EffectKind::Lines => LinesParams::SETTINGS,
            EffectKind::Life => LifeParams::SETTINGS,
            EffectKind::Tendril => TendrilParams::SETTINGS,
            EffectKind::Text => TextParams::SETTINGS,
            EffectKind::Faces => FacesParams::SETTINGS,
            EffectKind::VuMeter => VuMeterParams::SETTINGS,
            EffectKind::Impact => ImpactParams::SETTINGS,
            EffectKind::Wipe => WipeParams::SETTINGS,
            EffectKind::Lightning => LightningParams::SETTINGS,
            EffectKind::Pulse => PulseParams::SETTINGS,
            EffectKind::Sing => SingParams::SETTINGS,
            EffectKind::ColorShift => ColorShiftParams::SETTINGS,
            EffectKind::Dancer => DancerParams::SETTINGS,
            EffectKind::Picture => PictureParams::SETTINGS,
            EffectKind::Shockwave => ShockwaveParams::SETTINGS,
            EffectKind::Fill => FillParams::SETTINGS,
            EffectKind::Fireworks => FireworksParams::SETTINGS,
            EffectKind::Shader => ShaderParams::SETTINGS,
            EffectKind::Dmx => DmxParams::SETTINGS,
            EffectKind::MovingHead => MovingHeadParams::SETTINGS,
            EffectKind::Servo => ServoParams::SETTINGS,
        }
    }
}

/// Settings for each kind of effect. Missing settings take their defaults, so
/// `{ "kind": "chase" }` is a complete chase.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EffectParams {
    On(OnParams),
    Off(OffParams),
    ColorWash(ColorWashParams),
    Fade(FadeParams),
    Chase(ChaseParams),
    Bars(BarsParams),
    Wave(WaveParams),
    Twinkle(TwinkleParams),
    Shimmer(ShimmerParams),
    Strobe(StrobeParams),
    Spiral(SpiralParams),
    Fire(FireParams),
    Meteors(MeteorsParams),
    Ripple(RippleParams),
    Shape(ShapeParams),
    Fan(FanParams),
    Morph(MorphParams),
    Circles(CirclesParams),
    Pinwheel(PinwheelParams),
    Snowflakes(SnowflakesParams),
    Leaves(LeavesParams),
    Plasma(PlasmaParams),
    Butterfly(ButterflyParams),
    Garlands(GarlandsParams),
    Lines(LinesParams),
    Life(LifeParams),
    Tendril(TendrilParams),
    Text(TextParams),
    Faces(FacesParams),
    VuMeter(VuMeterParams),
    Impact(ImpactParams),
    Wipe(WipeParams),
    Lightning(LightningParams),
    Pulse(PulseParams),
    Sing(SingParams),
    ColorShift(ColorShiftParams),
    Dancer(DancerParams),
    Picture(PictureParams),
    Shockwave(ShockwaveParams),
    Fill(FillParams),
    Fireworks(FireworksParams),
    Shader(ShaderParams),
    Dmx(DmxParams),
    MovingHead(MovingHeadParams),
    Servo(ServoParams),
}

impl EffectParams {
    pub fn kind(&self) -> EffectKind {
        match self {
            EffectParams::On(_) => EffectKind::On,
            EffectParams::Off(_) => EffectKind::Off,
            EffectParams::ColorWash(_) => EffectKind::ColorWash,
            EffectParams::Fade(_) => EffectKind::Fade,
            EffectParams::Chase(_) => EffectKind::Chase,
            EffectParams::Bars(_) => EffectKind::Bars,
            EffectParams::Wave(_) => EffectKind::Wave,
            EffectParams::Twinkle(_) => EffectKind::Twinkle,
            EffectParams::Shimmer(_) => EffectKind::Shimmer,
            EffectParams::Strobe(_) => EffectKind::Strobe,
            EffectParams::Spiral(_) => EffectKind::Spiral,
            EffectParams::Fire(_) => EffectKind::Fire,
            EffectParams::Meteors(_) => EffectKind::Meteors,
            EffectParams::Ripple(_) => EffectKind::Ripple,
            EffectParams::Shape(_) => EffectKind::Shape,
            EffectParams::Fan(_) => EffectKind::Fan,
            EffectParams::Morph(_) => EffectKind::Morph,
            EffectParams::Circles(_) => EffectKind::Circles,
            EffectParams::Pinwheel(_) => EffectKind::Pinwheel,
            EffectParams::Snowflakes(_) => EffectKind::Snowflakes,
            EffectParams::Leaves(_) => EffectKind::Leaves,
            EffectParams::Plasma(_) => EffectKind::Plasma,
            EffectParams::Butterfly(_) => EffectKind::Butterfly,
            EffectParams::Garlands(_) => EffectKind::Garlands,
            EffectParams::Lines(_) => EffectKind::Lines,
            EffectParams::Life(_) => EffectKind::Life,
            EffectParams::Tendril(_) => EffectKind::Tendril,
            EffectParams::Text(_) => EffectKind::Text,
            EffectParams::Faces(_) => EffectKind::Faces,
            EffectParams::VuMeter(_) => EffectKind::VuMeter,
            EffectParams::Impact(_) => EffectKind::Impact,
            EffectParams::Wipe(_) => EffectKind::Wipe,
            EffectParams::Lightning(_) => EffectKind::Lightning,
            EffectParams::Pulse(_) => EffectKind::Pulse,
            EffectParams::Sing(_) => EffectKind::Sing,
            EffectParams::ColorShift(_) => EffectKind::ColorShift,
            EffectParams::Dancer(_) => EffectKind::Dancer,
            EffectParams::Picture(_) => EffectKind::Picture,
            EffectParams::Shockwave(_) => EffectKind::Shockwave,
            EffectParams::Fill(_) => EffectKind::Fill,
            EffectParams::Fireworks(_) => EffectKind::Fireworks,
            EffectParams::Shader(_) => EffectKind::Shader,
            EffectParams::Dmx(_) => EffectKind::Dmx,
            EffectParams::MovingHead(_) => EffectKind::MovingHead,
            EffectParams::Servo(_) => EffectKind::Servo,
        }
    }

    /// Default settings for a kind.
    pub fn default_for(kind: EffectKind) -> Self {
        match kind {
            EffectKind::On => EffectParams::On(OnParams::default()),
            EffectKind::Off => EffectParams::Off(OffParams::default()),
            EffectKind::ColorWash => EffectParams::ColorWash(ColorWashParams::default()),
            EffectKind::Fade => EffectParams::Fade(FadeParams::default()),
            EffectKind::Chase => EffectParams::Chase(ChaseParams::default()),
            EffectKind::Bars => EffectParams::Bars(BarsParams::default()),
            EffectKind::Wave => EffectParams::Wave(WaveParams::default()),
            EffectKind::Twinkle => EffectParams::Twinkle(TwinkleParams::default()),
            EffectKind::Shimmer => EffectParams::Shimmer(ShimmerParams::default()),
            EffectKind::Strobe => EffectParams::Strobe(StrobeParams::default()),
            EffectKind::Spiral => EffectParams::Spiral(SpiralParams::default()),
            EffectKind::Fire => EffectParams::Fire(FireParams::default()),
            EffectKind::Meteors => EffectParams::Meteors(MeteorsParams::default()),
            EffectKind::Ripple => EffectParams::Ripple(RippleParams::default()),
            EffectKind::Shape => EffectParams::Shape(ShapeParams::default()),
            EffectKind::Fan => EffectParams::Fan(FanParams::default()),
            EffectKind::Morph => EffectParams::Morph(MorphParams::default()),
            EffectKind::Circles => EffectParams::Circles(CirclesParams::default()),
            EffectKind::Pinwheel => EffectParams::Pinwheel(PinwheelParams::default()),
            EffectKind::Snowflakes => EffectParams::Snowflakes(SnowflakesParams::default()),
            EffectKind::Leaves => EffectParams::Leaves(LeavesParams::default()),
            EffectKind::Plasma => EffectParams::Plasma(PlasmaParams::default()),
            EffectKind::Butterfly => EffectParams::Butterfly(ButterflyParams::default()),
            EffectKind::Garlands => EffectParams::Garlands(GarlandsParams::default()),
            EffectKind::Lines => EffectParams::Lines(LinesParams::default()),
            EffectKind::Life => EffectParams::Life(LifeParams::default()),
            EffectKind::Tendril => EffectParams::Tendril(TendrilParams::default()),
            EffectKind::Text => EffectParams::Text(TextParams::default()),
            EffectKind::Faces => EffectParams::Faces(FacesParams::default()),
            EffectKind::VuMeter => EffectParams::VuMeter(VuMeterParams::default()),
            EffectKind::Impact => EffectParams::Impact(ImpactParams::default()),
            EffectKind::Wipe => EffectParams::Wipe(WipeParams::default()),
            EffectKind::Lightning => EffectParams::Lightning(LightningParams::default()),
            EffectKind::Pulse => EffectParams::Pulse(PulseParams::default()),
            EffectKind::Sing => EffectParams::Sing(SingParams::default()),
            EffectKind::ColorShift => EffectParams::ColorShift(ColorShiftParams::default()),
            EffectKind::Dancer => EffectParams::Dancer(DancerParams::default()),
            EffectKind::Picture => EffectParams::Picture(PictureParams::default()),
            EffectKind::Shockwave => EffectParams::Shockwave(ShockwaveParams::default()),
            EffectKind::Fill => EffectParams::Fill(FillParams::default()),
            EffectKind::Fireworks => EffectParams::Fireworks(FireworksParams::default()),
            EffectKind::Shader => EffectParams::Shader(ShaderParams::default()),
            EffectKind::Dmx => EffectParams::Dmx(DmxParams::default()),
            EffectKind::MovingHead => EffectParams::MovingHead(MovingHeadParams::default()),
            EffectKind::Servo => EffectParams::Servo(ServoParams::default()),
        }
    }

    /// Pulls every setting into the range its kind's table allows (NaN becomes the default).
    /// Files are clamped like this when they open, and the renderer draws clamped settings.
    pub fn sanitize(&mut self) {
        match self {
            EffectParams::On(p) => p.sanitize(),
            EffectParams::Off(p) => p.sanitize(),
            EffectParams::ColorWash(p) => p.sanitize(),
            EffectParams::Fade(p) => p.sanitize(),
            EffectParams::Chase(p) => p.sanitize(),
            EffectParams::Bars(p) => p.sanitize(),
            EffectParams::Wave(p) => p.sanitize(),
            EffectParams::Twinkle(p) => p.sanitize(),
            EffectParams::Shimmer(p) => p.sanitize(),
            EffectParams::Strobe(p) => p.sanitize(),
            EffectParams::Spiral(p) => p.sanitize(),
            EffectParams::Fire(p) => p.sanitize(),
            EffectParams::Meteors(p) => p.sanitize(),
            EffectParams::Ripple(p) => p.sanitize(),
            EffectParams::Shape(p) => p.sanitize(),
            EffectParams::Fan(p) => p.sanitize(),
            EffectParams::Morph(p) => p.sanitize(),
            EffectParams::Circles(p) => p.sanitize(),
            EffectParams::Pinwheel(p) => p.sanitize(),
            EffectParams::Snowflakes(p) => p.sanitize(),
            EffectParams::Leaves(p) => p.sanitize(),
            EffectParams::Plasma(p) => p.sanitize(),
            EffectParams::Butterfly(p) => p.sanitize(),
            EffectParams::Garlands(p) => p.sanitize(),
            EffectParams::Lines(p) => p.sanitize(),
            EffectParams::Life(p) => p.sanitize(),
            EffectParams::Tendril(p) => p.sanitize(),
            EffectParams::Text(p) => p.sanitize(),
            EffectParams::Faces(p) => p.sanitize(),
            EffectParams::VuMeter(p) => p.sanitize(),
            EffectParams::Impact(p) => p.sanitize(),
            EffectParams::Wipe(p) => p.sanitize(),
            EffectParams::Lightning(p) => p.sanitize(),
            EffectParams::Pulse(p) => p.sanitize(),
            EffectParams::Sing(p) => p.sanitize(),
            EffectParams::ColorShift(p) => p.sanitize(),
            EffectParams::Dancer(p) => p.sanitize(),
            EffectParams::Picture(p) => p.sanitize(),
            EffectParams::Shockwave(p) => p.sanitize(),
            EffectParams::Fill(p) => p.sanitize(),
            EffectParams::Fireworks(p) => p.sanitize(),
            EffectParams::Shader(p) => p.sanitize(),
            EffectParams::Dmx(p) => p.sanitize(),
            EffectParams::MovingHead(p) => p.sanitize(),
            EffectParams::Servo(p) => p.sanitize(),
        }
    }

    /// A clamped copy (see [`EffectParams::sanitize`]).
    pub fn sanitized(&self) -> Self {
        let mut copy = self.clone();
        copy.sanitize();
        copy
    }

    /// The number setting `key`; `None` when the kind has no number setting by that name.
    pub fn number(&self, key: &str) -> Option<f32> {
        match self {
            EffectParams::On(p) => p.number(key),
            EffectParams::Off(p) => p.number(key),
            EffectParams::ColorWash(p) => p.number(key),
            EffectParams::Fade(p) => p.number(key),
            EffectParams::Chase(p) => p.number(key),
            EffectParams::Bars(p) => p.number(key),
            EffectParams::Wave(p) => p.number(key),
            EffectParams::Twinkle(p) => p.number(key),
            EffectParams::Shimmer(p) => p.number(key),
            EffectParams::Strobe(p) => p.number(key),
            EffectParams::Spiral(p) => p.number(key),
            EffectParams::Fire(p) => p.number(key),
            EffectParams::Meteors(p) => p.number(key),
            EffectParams::Ripple(p) => p.number(key),
            EffectParams::Shape(p) => p.number(key),
            EffectParams::Fan(p) => p.number(key),
            EffectParams::Morph(p) => p.number(key),
            EffectParams::Circles(p) => p.number(key),
            EffectParams::Pinwheel(p) => p.number(key),
            EffectParams::Snowflakes(p) => p.number(key),
            EffectParams::Leaves(p) => p.number(key),
            EffectParams::Plasma(p) => p.number(key),
            EffectParams::Butterfly(p) => p.number(key),
            EffectParams::Garlands(p) => p.number(key),
            EffectParams::Lines(p) => p.number(key),
            EffectParams::Life(p) => p.number(key),
            EffectParams::Tendril(p) => p.number(key),
            EffectParams::Text(p) => p.number(key),
            EffectParams::Faces(p) => p.number(key),
            EffectParams::VuMeter(p) => p.number(key),
            EffectParams::Impact(p) => p.number(key),
            EffectParams::Wipe(p) => p.number(key),
            EffectParams::Lightning(p) => p.number(key),
            EffectParams::Pulse(p) => p.number(key),
            EffectParams::Sing(p) => p.number(key),
            EffectParams::ColorShift(p) => p.number(key),
            EffectParams::Dancer(p) => p.number(key),
            EffectParams::Picture(p) => p.number(key),
            EffectParams::Shockwave(p) => p.number(key),
            EffectParams::Fill(p) => p.number(key),
            EffectParams::Fireworks(p) => p.number(key),
            EffectParams::Shader(p) => p.number(key),
            EffectParams::Dmx(p) => p.number(key),
            EffectParams::MovingHead(p) => p.number(key),
            EffectParams::Servo(p) => p.number(key),
        }
    }

    /// Sets the number setting `key` to `value` (a whole number rounded; not clamped); false when
    /// the kind has no number setting by that name.
    pub fn set_number(&mut self, key: &str, value: f32) -> bool {
        match self {
            EffectParams::On(p) => p.set_number(key, value),
            EffectParams::Off(p) => p.set_number(key, value),
            EffectParams::ColorWash(p) => p.set_number(key, value),
            EffectParams::Fade(p) => p.set_number(key, value),
            EffectParams::Chase(p) => p.set_number(key, value),
            EffectParams::Bars(p) => p.set_number(key, value),
            EffectParams::Wave(p) => p.set_number(key, value),
            EffectParams::Twinkle(p) => p.set_number(key, value),
            EffectParams::Shimmer(p) => p.set_number(key, value),
            EffectParams::Strobe(p) => p.set_number(key, value),
            EffectParams::Spiral(p) => p.set_number(key, value),
            EffectParams::Fire(p) => p.set_number(key, value),
            EffectParams::Meteors(p) => p.set_number(key, value),
            EffectParams::Ripple(p) => p.set_number(key, value),
            EffectParams::Shape(p) => p.set_number(key, value),
            EffectParams::Fan(p) => p.set_number(key, value),
            EffectParams::Morph(p) => p.set_number(key, value),
            EffectParams::Circles(p) => p.set_number(key, value),
            EffectParams::Pinwheel(p) => p.set_number(key, value),
            EffectParams::Snowflakes(p) => p.set_number(key, value),
            EffectParams::Leaves(p) => p.set_number(key, value),
            EffectParams::Plasma(p) => p.set_number(key, value),
            EffectParams::Butterfly(p) => p.set_number(key, value),
            EffectParams::Garlands(p) => p.set_number(key, value),
            EffectParams::Lines(p) => p.set_number(key, value),
            EffectParams::Life(p) => p.set_number(key, value),
            EffectParams::Tendril(p) => p.set_number(key, value),
            EffectParams::Text(p) => p.set_number(key, value),
            EffectParams::Faces(p) => p.set_number(key, value),
            EffectParams::VuMeter(p) => p.set_number(key, value),
            EffectParams::Impact(p) => p.set_number(key, value),
            EffectParams::Wipe(p) => p.set_number(key, value),
            EffectParams::Lightning(p) => p.set_number(key, value),
            EffectParams::Pulse(p) => p.set_number(key, value),
            EffectParams::Sing(p) => p.set_number(key, value),
            EffectParams::ColorShift(p) => p.set_number(key, value),
            EffectParams::Dancer(p) => p.set_number(key, value),
            EffectParams::Picture(p) => p.set_number(key, value),
            EffectParams::Shockwave(p) => p.set_number(key, value),
            EffectParams::Fill(p) => p.set_number(key, value),
            EffectParams::Fireworks(p) => p.set_number(key, value),
            EffectParams::Shader(p) => p.set_number(key, value),
            EffectParams::Dmx(p) => p.set_number(key, value),
            EffectParams::MovingHead(p) => p.set_number(key, value),
            EffectParams::Servo(p) => p.set_number(key, value),
        }
    }

    /// The first setting outside its range, in plain words (e.g. "Speed is 70; use 0 to 50").
    pub fn setting_problem(&self) -> Option<String> {
        let found = match self {
            EffectParams::On(p) => p.setting_problem(),
            EffectParams::Off(p) => p.setting_problem(),
            EffectParams::ColorWash(p) => p.setting_problem(),
            EffectParams::Fade(p) => p.setting_problem(),
            EffectParams::Chase(p) => p.setting_problem(),
            EffectParams::Bars(p) => p.setting_problem(),
            EffectParams::Wave(p) => p.setting_problem(),
            EffectParams::Twinkle(p) => p.setting_problem(),
            EffectParams::Shimmer(p) => p.setting_problem(),
            EffectParams::Strobe(p) => p.setting_problem(),
            EffectParams::Spiral(p) => p.setting_problem(),
            EffectParams::Fire(p) => p.setting_problem(),
            EffectParams::Meteors(p) => p.setting_problem(),
            EffectParams::Ripple(p) => p.setting_problem(),
            EffectParams::Shape(p) => p.setting_problem(),
            EffectParams::Fan(p) => p.setting_problem(),
            EffectParams::Morph(p) => p.setting_problem(),
            EffectParams::Circles(p) => p.setting_problem(),
            EffectParams::Pinwheel(p) => p.setting_problem(),
            EffectParams::Snowflakes(p) => p.setting_problem(),
            EffectParams::Leaves(p) => p.setting_problem(),
            EffectParams::Plasma(p) => p.setting_problem(),
            EffectParams::Butterfly(p) => p.setting_problem(),
            EffectParams::Garlands(p) => p.setting_problem(),
            EffectParams::Lines(p) => p.setting_problem(),
            EffectParams::Life(p) => p.setting_problem(),
            EffectParams::Tendril(p) => p.setting_problem(),
            EffectParams::Text(p) => p.setting_problem(),
            EffectParams::Faces(p) => p.setting_problem(),
            EffectParams::VuMeter(p) => p.setting_problem(),
            EffectParams::Impact(p) => p.setting_problem(),
            EffectParams::Wipe(p) => p.setting_problem(),
            EffectParams::Lightning(p) => p.setting_problem(),
            EffectParams::Pulse(p) => p.setting_problem(),
            EffectParams::Sing(p) => p.setting_problem(),
            EffectParams::ColorShift(p) => p.setting_problem(),
            EffectParams::Dancer(p) => p.setting_problem(),
            EffectParams::Picture(p) => p.setting_problem(),
            EffectParams::Shockwave(p) => p.setting_problem(),
            EffectParams::Fill(p) => p.setting_problem(),
            EffectParams::Fireworks(p) => p.setting_problem(),
            EffectParams::Shader(p) => p.setting_problem(),
            EffectParams::Dmx(p) => p.setting_problem(),
            EffectParams::MovingHead(p) => p.setting_problem(),
            EffectParams::Servo(p) => p.setting_problem(),
        };
        found.map(|(spec, why)| format!("{} {why}", spec.label))
    }
}

/// Spreads the palette across the prop instead of using one color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Gradient {
    #[default]
    None,
    /// Left to right.
    Horizontal,
    /// Bottom to top.
    Vertical,
}

choices!(Gradient { "none" => "None", "horizontal" => "Left to right", "vertical" => "Bottom to top" });

/// Which way something moves along the pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Direction {
    /// Toward higher pixel numbers, rightward, or upward.
    #[default]
    Forward,
    Reverse,
}

choices!(Direction { "forward" => "Forward", "reverse" => "Reverse" });

/// Across (horizontal) or up and down (vertical).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Axis {
    Horizontal,
    #[default]
    Vertical,
}

choices!(Axis { "horizontal" => "Across", "vertical" => "Up and down" });

/// How bars move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum BarsMotion {
    /// All one way.
    #[default]
    Slide,
    /// Apart from the center, mirrored about it (reversed: in to the center). xLights' "expand"
    /// and "compress".
    Split,
    /// One way, a whole bar at a time (xLights' "Alternate").
    Step,
}

choices!(BarsMotion { "slide" => "Slide", "split" => "From the center", "step" => "A bar at a time" });

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum FadeDirection {
    #[default]
    In,
    Out,
}

choices!(FadeDirection { "in" => "Fade in", "out" => "Fade out" });

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum MeteorDirection {
    #[default]
    Down,
    Up,
    Left,
    Right,
}

choices!(MeteorDirection { "down" => "Down", "up" => "Up", "left" => "Left", "right" => "Right" });

/// A singing face's eyes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum FaceEyes {
    Open,
    /// Open, blinking every few seconds.
    #[default]
    Auto,
    Closed,
}

choices!(FaceEyes { "open" => "Open", "auto" => "Open, blinking", "closed" => "Closed" });

/// Where a singing face's colors come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum FaceColorSource {
    /// The colors the face was made with (the palette when it has none).
    #[default]
    Face,
    /// The palette: mouth, eyes, outline.
    Palette,
}

choices!(FaceColorSource { "face" => "The face's own", "palette" => "The palette (mouth, eyes, outline)" });

// Each settings struct below is the single table for its kind: type, default, JSON key, label,
// and range (see `settings.rs`). The renderer clamps to these ranges, files are clamped to them
// on open, and edits outside them are refused.

effect_params! {
    /// Solid color (the first palette color), or the palette spread across the prop, with the
    /// brightness going from `start_level` to `end_level` over the effect.
    #[derive(Copy)]
    pub struct OnParams {
        /// Spread the palette across the prop instead of using the first color.
        gradient: Gradient = Gradient::None => "gradient", "Gradient", choice;
        /// Brightness at the start of the effect (0–1).
        start_level: f32 = 1.0 => "startLevel", "Start brightness", number(0.0, 1.0, 0.01);
        /// Brightness at the end of the effect (0–1).
        end_level: f32 = 1.0 => "endLevel", "End brightness", number(0.0, 1.0, 0.01);
        /// A dimmed color still hides what's below it, as xLights' On does. Otherwise the
        /// dimmer it is, the more of what's below shows through.
        solid: bool = false => "solid", "Dim without showing through", toggle, more;
        /// How much of what's below shows through whatever the brightness (0–1). Its sparkles
        /// still show.
        transparency: f32 = 0.0 => "transparency", "Transparency", number(0.0, 1.0, 0.01), more;
        /// Every other frame is the second palette color, or dark with only one color.
        shimmer: bool = false => "shimmer", "Shimmer", toggle, more;
    }
}

effect_params! {
    /// Black: hides the layers below.
    #[derive(Copy)]
    pub struct OffParams {}
}

effect_params! {
    /// Blends through the palette over the effect, `cycles` times; with a gradient, the colors
    /// also spread across the prop.
    #[derive(Copy)]
    pub struct ColorWashParams {
        /// Times through the palette over the effect.
        cycles: f32 = 1.0 => "cycles", "Cycles", number(0.0, 100.0, 0.1);
        /// Also spread the colors across the prop.
        gradient: Gradient = Gradient::None => "gradient", "Gradient", choice;
    }
}

effect_params! {
    /// The first palette color fading in (or out) over the effect.
    #[derive(Copy)]
    pub struct FadeParams {
        /// Fade in or fade out.
        direction: FadeDirection = FadeDirection::In => "direction", "Direction", choice;
    }
}

/// What a Chase runs along.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ChaseOrder {
    #[default]
    Wiring,
    /// The pixels, left to right.
    Across,
    /// A group's props in turn, in the group's order.
    Props,
    /// A group's props in turn, left to right.
    PropsAcross,
}

choices!(ChaseOrder {
    "wiring" => "Along the wiring",
    "across" => "Left to right",
    "props" => "Prop by prop, in group order",
    "propsAcross" => "Prop by prop, left to right",
});

effect_params! {
    /// Bands of light moving along the pixels in wiring order (several bands make a marquee),
    /// across the prop, or from prop to prop of a group.
    #[derive(Copy)]
    pub struct ChaseParams {
        /// Trips along the whole prop per second.
        speed: f32 = 1.0 => "speed", "Speed", number(0.0, 50.0, 0.1, "per second");
        /// Each band's length, as a fraction of the space between bands (0–1).
        width: f32 = 0.2 => "width", "Band width", number(0.0, 1.0, 0.01);
        /// Bands spread evenly along the prop; they take the palette colors in turn.
        bands: u32 = 1 => "bands", "Bands", int(1, 1000);
        /// Which way the bands move.
        direction: Direction = Direction::Forward => "direction", "Direction", choice;
        /// Go back and forth instead of wrapping around.
        bounce: bool = false => "bounce", "Bounce", toggle;
        /// Along the wiring, left to right, or prop by prop on a group.
        order: ChaseOrder = ChaseOrder::Wiring => "order", "Order", choice;
        /// Step on each mark instead of moving at the speed: a prop, or a band's length.
        timing_track: Option<TimingTrackId> = None => "timingTrack", "Step on marks of", timing_track, more;
    }
}

effect_params! {
    /// Stripes in the palette colors sliding across or up the prop, drawn on its grid as xLights
    /// draws them: each bar a whole number of cells, enough of them that `count` fill the prop.
    #[derive(Copy)]
    pub struct BarsParams {
        /// Bars visible at once.
        count: u32 = 4 => "count", "Bars", int(1, 100);
        /// Prop widths (or heights) moved per second.
        speed: f32 = 0.5 => "speed", "Speed", number(0.0, 20.0, 0.05, "per second");
        /// Bars sliding across or up and down.
        axis: Axis = Axis::Vertical => "axis", "Axis", choice;
        /// Which way the bars slide: forward is right or up, or apart from the center.
        direction: Direction = Direction::Forward => "direction", "Direction", choice;
        /// All one way, mirrored about the center, or a bar at a time.
        motion: BarsMotion = BarsMotion::Slide => "motion", "Movement", choice;
        /// How much of each bar is lit (0–1); the rest is a gap. xLights' bars have no gaps.
        fill: f32 = 0.5 => "fill", "Bar size", number(0.0, 1.0, 0.05);
        /// Where bars moving from the center meet: 0 is the middle, ±100 the edges.
        center: f32 = 0.0 => "center", "Center", number(-100.0, 100.0, 1.0, "%"), more;
        /// Each bar fades away along its length (xLights' "3D").
        shaded: bool = false => "shaded", "Fade each bar", toggle, more;
        /// Each bar's first line of cells is white.
        highlight: bool = false => "highlight", "Highlight", toggle, more;
        /// Each bar blends into the next color along its length.
        gradient: bool = false => "gradient", "Gradient", toggle, more;
    }
}

effect_params! {
    /// A sine wave line across the prop, rolling sideways.
    #[derive(Copy)]
    pub struct WaveParams {
        /// Waves across the prop.
        cycles: f32 = 1.0 => "cycles", "Waves", number(0.0, 20.0, 0.1);
        /// Waves passing per second.
        speed: f32 = 1.0 => "speed", "Speed", number(0.0, 20.0, 0.1, "per second");
        /// Peak-to-peak height, as a fraction of the prop's height (0–1).
        height: f32 = 0.8 => "height", "Height", number(0.0, 1.0, 0.01);
        /// Line thickness, as a fraction of the prop's height.
        thickness: f32 = 0.2 => "thickness", "Thickness", number(0.0, 1.0, 0.01);
        /// Which way the wave rolls.
        direction: Direction = Direction::Forward => "direction", "Direction", choice;
    }
}

effect_params! {
    /// Random pixels softly brightening and dimming.
    #[derive(Copy)]
    pub struct TwinkleParams {
        /// Fraction of pixels lit at any moment (0–1).
        density: f32 = 0.3 => "density", "Density", number(0.0, 1.0, 0.01);
        /// Twinkles per second for each pixel.
        rate: f32 = 1.0 => "rate", "Rate", number(0.0, 50.0, 0.1, "per second");
    }
}

effect_params! {
    /// The whole prop flickering on and off.
    #[derive(Copy)]
    pub struct ShimmerParams {
        /// Flickers per second.
        rate: f32 = 10.0 => "rate", "Rate", number(0.0, 60.0, 0.5, "per second");
        /// Fraction of each flicker spent on (0–1).
        duty: f32 = 0.5 => "duty", "On time", number(0.0, 1.0, 0.01);
    }
}

effect_params! {
    /// Random pixels flashing, a new set each flash.
    #[derive(Copy)]
    pub struct StrobeParams {
        /// Flashes per second.
        rate: f32 = 10.0 => "rate", "Rate", number(0.0, 60.0, 0.5, "per second");
        /// Fraction of pixels in each flash (0–1).
        density: f32 = 0.2 => "density", "Density", number(0.0, 1.0, 0.01);
    }
}

effect_params! {
    /// Diagonal stripes rotating around the prop (made for trees and matrices).
    #[derive(Copy)]
    pub struct SpiralParams {
        /// Stripes around the prop.
        count: u32 = 3 => "count", "Stripes", int(1, 100);
        /// Turns per second.
        speed: f32 = 0.5 => "speed", "Speed", number(0.0, 20.0, 0.05, "turns per second");
        /// Fraction of each stripe's space that is lit (0–1), plus a cell.
        thickness: f32 = 0.5 => "thickness", "Thickness", number(0.0, 1.0, 0.01);
        /// How many times the stripes wind round the prop from bottom to top (0 = straight up;
        /// negative winds the other way).
        twist: f32 = 1.0 => "twist", "Twist", number(-10.0, 10.0, 0.1);
        /// Cells the stripes lean across from bottom to top, on top of the twist. xLights counts
        /// a spiral's rotation this way, so the same setting winds less on a wider prop.
        lean: f32 = 0.0 => "lean", "Lean", number(-300.0, 300.0, 1.0, "cells");
        /// Which way the stripes turn.
        direction: Direction = Direction::Forward => "direction", "Direction", choice;
        /// Each stripe fades away across its width (xLights' "3D").
        shaded: bool = false => "shaded", "Fade each stripe", toggle, more;
        /// Every stripe takes the palette blended down the prop, first color at the top
        /// (xLights' "Blend").
        gradient: bool = false => "gradient", "Blend colors down the prop", toggle, more;
        /// The stripes widen to fill the space between them over each turn.
        grow: bool = false => "grow", "Grow", toggle, more;
        /// The stripes start filling the space between them and narrow over each turn (with
        /// Grow: they widen for half a turn, then narrow).
        shrink: bool = false => "shrink", "Shrink", toggle, more;
    }
}

/// How Fire makes its flames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum FireStyle {
    /// Heat that rises and cools from one moment to the next.
    #[default]
    Rolling,
    /// New flames every frame, drawn cell by cell on the prop's grid, as xLights' Fire draws
    /// them.
    Flicker,
}

choices!(FireStyle { "rolling" => "Rolling", "flicker" => "Flickering (as in xLights)" });

/// The edge of the prop a fire burns from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum FireLocation {
    #[default]
    Bottom,
    Top,
    Left,
    Right,
}

choices!(FireLocation { "bottom" => "The bottom", "top" => "The top", "left" => "The left", "right" => "The right" });

effect_params! {
    /// Flames rising from one edge of the prop.
    #[derive(Copy)]
    pub struct FireParams {
        /// How far the flames reach, as a fraction of the prop's height (0–1).
        height: f32 = 0.8 => "height", "Height", number(0.0, 1.0, 0.01);
        /// How often new flames flare up (0–1), for rolling flames.
        sparks: f32 = 0.6 => "sparks", "Sparks", number(0.0, 1.0, 0.01);
        /// The edge the flames burn from.
        location: FireLocation = FireLocation::Bottom => "location", "Burns from", choice;
        /// Rolling flames, or xLights' flickering ones.
        style: FireStyle = FireStyle::Rolling => "style", "Flames", choice, more;
        /// Moves flickering flames' colors round the color wheel, red toward yellow, green,
        /// and blue (0–1).
        hue_shift: f32 = 0.0 => "hueShift", "Hue shift", number(0.0, 1.0, 0.01), more;
        /// Times flickering flames grow taller and shrink back over the effect (0: steady).
        growth_cycles: f32 = 0.0 => "growthCycles", "Grow and shrink", number(0.0, 20.0, 0.1, "times"), more;
        /// Flickering flames as tall as the music is loud, instead of the height above.
        grow_with_music: bool = false => "growWithMusic", "Grow with the music", toggle, more;
    }
}

effect_params! {
    /// Streaks of light with fading tails.
    #[derive(Copy)]
    pub struct MeteorsParams {
        /// Meteors on the prop at once.
        count: u32 = 5 => "count", "Meteors", int(1, 100);
        /// Prop heights (or widths) travelled per second.
        speed: f32 = 1.0 => "speed", "Speed", number(0.01, 20.0, 0.01, "per second");
        /// Tail length, as a fraction of the prop's height (or width).
        length: f32 = 0.25 => "length", "Tail length", number(0.01, 1.0, 0.01);
        /// Which way the meteors fall.
        direction: MeteorDirection = MeteorDirection::Down => "direction", "Direction", choice;
    }
}

effect_params! {
    /// Rings spreading out from the center of the prop.
    #[derive(Copy)]
    pub struct RippleParams {
        /// How fast rings grow: center-to-corner distances per second.
        speed: f32 = 0.5 => "speed", "Speed", number(0.0, 20.0, 0.05, "per second");
        /// Distance between rings (center-to-corner = 1).
        spacing: f32 = 0.4 => "spacing", "Spacing", number(0.01, 4.0, 0.01);
        /// Ring thickness (center-to-corner = 1).
        thickness: f32 = 0.12 => "thickness", "Thickness", number(0.01, 1.0, 0.01);
    }
}

effect_params! {
    /// One ring growing from a point, its width changing as it goes, its color running through
    /// the palette: xLights' Shockwave, drawn cell by cell on the prop's grid.
    #[derive(Copy)]
    pub struct ShockwaveParams {
        /// Where the ring is centered across the prop: 0 is the left edge, 100 the right.
        center_x: f32 = 50.0 => "centerX", "Center, across", number(0.0, 100.0, 1.0, "%");
        /// Where the ring is centered up the prop: 0 is the bottom, 100 the top.
        center_y: f32 = 50.0 => "centerY", "Center, up", number(0.0, 100.0, 1.0, "%");
        /// The ring's radius at the start.
        start_radius: f32 = 1.0 => "startRadius", "Start radius", number(0.0, 750.0, 1.0);
        /// The ring's radius at the end.
        end_radius: f32 = 100.0 => "endRadius", "End radius", number(0.0, 750.0, 1.0);
        /// How wide the ring is at the start.
        start_width: f32 = 5.0 => "startWidth", "Start width", number(0.0, 255.0, 1.0);
        /// How wide the ring is at the end.
        end_width: f32 = 10.0 => "endWidth", "End width", number(0.0, 255.0, 1.0);
        /// Rings over the effect, one after another.
        cycles: u32 = 1 => "cycles", "Rings", int(1, 100);
        /// Speeds the ring up as it goes (above 0) or slows it down (below).
        acceleration: f32 = 0.0 => "acceleration", "Acceleration", number(-10.0, 10.0, 1.0), more;
        /// The ring fades out toward both its edges.
        blend_edges: bool = true => "blendEdges", "Soft edges", toggle, more;
        /// Sizes are percent of the prop's longer side (a radius of 100 reaches its ends).
        /// Otherwise they count cells of the prop's grid, as xLights' older sequences do.
        scale: bool = true => "scale", "Sizes in percent of the prop", toggle, more;
    }
}

/// Which way a Fill goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum FillDirection {
    #[default]
    Up,
    Down,
    Left,
    Right,
}

choices!(FillDirection { "up" => "Up", "down" => "Down", "left" => "Left", "right" => "Right" });

effect_params! {
    /// The prop filled from one side up to a position, the palette spread along the way:
    /// xLights' Fill. Give the position a curve to fill the prop over the effect.
    #[derive(Copy)]
    pub struct FillParams {
        /// How far the fill reaches: 0 is nothing, 100 the whole prop.
        position: f32 = 100.0 => "position", "Position", number(0.0, 100.0, 1.0, "%");
        /// The side the fill grows toward.
        direction: FillDirection = FillDirection::Up => "direction", "Direction", choice;
        /// With "Color by time": lines of cells in each band of color (0: one color).
        band_size: f32 = 0.0 => "bandSize", "Band size", number(0.0, 250.0, 1.0, "cells");
        /// With "Color by time" and a band size: dark lines of cells between the bands.
        skip_size: f32 = 0.0 => "skipSize", "Gap size", number(0.0, 250.0, 1.0, "cells");
        /// How far in from its side the fill starts.
        offset: f32 = 0.0 => "offset", "Offset", number(0.0, 100.0, 1.0);
        /// The offset counts lines of cells; otherwise it's a percent of the prop.
        offset_in_cells: bool = true => "offsetInCells", "Offset in cells", toggle, more;
        /// A fill that started part way in carries on round from the other side.
        wrap: bool = true => "wrap", "Wrap around", toggle, more;
        /// The whole fill takes the palette color for the moment in the effect (or bands of the
        /// palette colors), instead of spreading the palette along the fill.
        color_by_time: bool = false => "colorByTime", "Color by time", toggle, more;
    }
}

/// How the sparks of a Fireworks burst take the palette's colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum FireworksColors {
    /// Each burst one palette color, picked at random.
    #[default]
    Burst,
    /// Each spark its own palette color.
    Spark,
    /// Every spark the palette from its first color to its last, as it fades.
    Fade,
}

choices!(FireworksColors {
    "burst" => "One color a burst",
    "spark" => "A color for each spark",
    "fade" => "Through the palette as they fade",
});

effect_params! {
    /// Bursts of sparks: each burst goes off somewhere on the prop, and its sparks fly out from
    /// there, slow down, fall, and fade away. Bursts go off at random moments, on a timing
    /// track's marks, or with the music.
    #[derive(Copy)]
    pub struct FireworksParams {
        /// Bursts a second, going off at random moments (the first as the effect starts).
        rate: f32 = 1.0 => "rate", "Bursts", number(0.01, 20.0, 0.01, "per second");
        /// Sparks in each burst.
        sparks: u32 = 50 => "sparks", "Sparks", int(1, 200);
        /// How far the sparks fly before they have faded away: 100 reaches from the middle of
        /// the prop to the ends of its longer side.
        size: f32 = 60.0 => "size", "Burst size", number(1.0, 500.0, 1.0);
        /// How long a burst's sparks glow before they have faded away.
        life: f32 = 1.5 => "life", "Glow time", number(0.05, 10.0, 0.05, "seconds");
        /// The tail each spark draws behind it, as a share of how far it has flown (0: a dot).
        trail: f32 = 0.3 => "trail", "Tails", number(0.0, 1.0, 0.01);
        /// How far the sparks drop as they fade, as a share of the burst's size (0: they don't).
        fall: f32 = 0.3 => "fall", "Fall", number(0.0, 2.0, 0.01);
        /// One palette color for each burst, one for each spark, or the palette from its first
        /// color to its last as the sparks fade.
        colors: FireworksColors = FireworksColors::Burst => "colors", "Colors", choice;
        /// A burst at each mark of this timing track, instead of at random moments.
        timing_track: Option<TimingTrackId> = None => "timingTrack", "Burst on marks of", timing_track;
        /// A burst when the music gets louder than the trigger level (and twice a second while
        /// it stays louder), instead of at random moments.
        fire_on_music: bool = false => "fireOnMusic", "Burst with the music", toggle;
        /// Each burst somewhere new at random, instead of at the center below.
        random_location: bool = true => "randomLocation", "Random places", toggle;
        /// How loud the music must get to set off a burst.
        trigger_level: f32 = 50.0 => "triggerLevel", "Music trigger level", number(0.0, 100.0, 1.0, "%"), more;
        /// Where the bursts go off without random places, from the left (0) to the right (100).
        center_x: f32 = 50.0 => "centerX", "Center across", number(0.0, 100.0, 1.0, "%"), more;
        /// Where the bursts go off without random places, from the bottom (0) to the top (100).
        center_y: f32 = 50.0 => "centerY", "Center up", number(0.0, 100.0, 1.0, "%"), more;
        /// How wide each spark is, as a percent of the prop's longer side. A spark is never
        /// smaller than one pixel.
        spark_size: f32 = 2.0 => "sparkSize", "Spark size", number(0.0, 25.0, 0.1), more;
        /// How much the sparks slow down as they fly: 0 keeps them at one speed, 1 brings them
        /// to a stop as they fade out.
        slowing: f32 = 0.6 => "slowing", "Slowing", number(0.0, 1.0, 0.01), more;
        /// Sparks glide from pixel to pixel, their light shared between the pixels they are
        /// over. Otherwise each lights whole pixels and hops from one to the next, as xLights'
        /// sparks do.
        soft: bool = true => "soft", "Soft sparks", toggle, more;
        /// Burst size and spark size are percent of the prop's longer side. Otherwise they
        /// count cells of the prop's grid, as an imported xLights sequence's do.
        scale: bool = true => "scale", "Sizes in percent of the prop", toggle, more;
    }
}

effect_params! {
    /// A singing face: the mouth shape for the sound under the playhead on a timing track (a
    /// phoneme track, or words and lyrics read letter by letter), with eyes and an outline.
    pub struct FacesParams {
        /// Which of the prop's faces sings (blank: its first face).
        face: String = String::new() => "face", "Face", face;
        /// The phonemes, words, or lyrics the face sings.
        timing_track: Option<TimingTrackId> = None => "timingTrack", "Timing track", timing_track;
        /// Open, open and blinking every few seconds, or closed.
        eyes: FaceEyes = FaceEyes::Auto => "eyes", "Eyes", choice;
        /// The face's own colors, or the palette (first color the mouth, second the eyes, third
        /// the outline).
        colors: FaceColorSource = FaceColorSource::Face => "colors", "Colors", choice;
        /// Light the face's outline too.
        outline: bool = false => "outline", "Show outline", toggle;
    }
}

/// What the Shape effect draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ShapeObject {
    #[default]
    Circle,
    Ellipse,
    Triangle,
    Square,
    Pentagon,
    Hexagon,
    Octagon,
    Star,
    Heart,
    Tree,
    Snowflake,
    CandyCane,
    Crucifix,
    Present,
    /// A different shape (not an ellipse) each time one appears.
    Random,
}

choices!(ShapeObject {
    "circle" => "Circle",
    "ellipse" => "Ellipse",
    "triangle" => "Triangle",
    "square" => "Square",
    "pentagon" => "Pentagon",
    "hexagon" => "Hexagon",
    "octagon" => "Octagon",
    "star" => "Star",
    "heart" => "Heart",
    "tree" => "Tree",
    "snowflake" => "Snowflake",
    "candyCane" => "Candy cane",
    "crucifix" => "Cross",
    "present" => "Present",
    "random" => "A random shape each time",
});

/// How the Circles effect draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum CirclesLook {
    /// Solid balls.
    #[default]
    Solid,
    /// Balls bright in the middle, fading to their edge.
    Fading,
    /// Outlines drifting the same way.
    Bubbles,
    /// Glowing blobs that merge where they meet.
    Plasma,
    /// Rings of the palette colors spreading from a point.
    Radial,
    /// Rainbow rings spreading from a point.
    RainbowRadial,
}

choices!(CirclesLook {
    "solid" => "Solid balls",
    "fading" => "Fading balls",
    "bubbles" => "Bubbles",
    "plasma" => "Plasma blobs",
    "radial" => "Rings from a point",
    "rainbowRadial" => "Rainbow rings from a point",
});

effect_params! {
    /// Shapes appearing at random places (or one place), growing and fading over their lifetime;
    /// a new one takes each one's place as it goes, so `count` show at once. With a timing track,
    /// one appears at each of its marks instead.
    pub struct ShapeParams {
        /// The shape drawn.
        shape: ShapeObject = ShapeObject::Circle => "shape", "Shape", choice;
        /// Shapes on the prop at once.
        count: u32 = 5 => "count", "Shapes", int(1, 100);
        /// How long each shape lasts, as a share of the effect.
        lifetime: f32 = 5.0 => "lifetime", "Lifetime", number(1.0, 100.0, 1.0, "% of the effect");
        /// Each shape's size when it appears: its radius in pixels.
        start_size: f32 = 1.0 => "startSize", "Start size", number(0.0, 100.0, 1.0, "pixels");
        /// How much each shape's radius grows over its lifetime (negative shrinks it).
        growth: f32 = 10.0 => "growth", "Growth", number(-100.0, 100.0, 1.0, "pixels");
        /// Line thickness.
        thickness: u32 = 1 => "thickness", "Thickness", int(1, 100, "pixels");
        /// Dim each shape as it ages.
        fade: bool = true => "fade", "Fade away", toggle;
        /// Put each shape somewhere new at random, instead of at the center below.
        random_location: bool = true => "randomLocation", "Random places", toggle;
        /// Turns the shapes (circles and candy canes don't turn).
        rotation: f32 = 0.0 => "rotation", "Rotation", number(0.0, 360.0, 1.0, "degrees"), more;
        /// A star's points; for an ellipse, its height as tenths of its width.
        points: u32 = 5 => "points", "Points", int(2, 9), more;
        /// Where the shapes appear without random places, from the left (0) to the right (100).
        center_x: f32 = 50.0 => "centerX", "Center across", number(0.0, 100.0, 1.0, "%"), more;
        /// Where the shapes appear without random places, from the bottom (0) to the top (100).
        center_y: f32 = 50.0 => "centerY", "Center up", number(0.0, 100.0, 1.0, "%"), more;
        /// How fast each shape drifts.
        speed: f32 = 0.0 => "speed", "Drift speed", number(0.0, 1000.0, 1.0, "pixels per second"), more;
        /// Which way the shapes drift: 0 is right, 90 up.
        direction: f32 = 90.0 => "direction", "Drift direction", number(0.0, 359.0, 1.0, "degrees"), more;
        /// Each shape drifts at its own random speed and direction.
        random_movement: bool = false => "randomMovement", "Random drift", toggle, more;
        /// Start the first shapes part way through their lifetimes, so they don't all appear at once.
        random_start: bool = true => "randomStart", "Staggered start", toggle, more;
        /// Make a shape appear at each mark on this timing track, instead of keeping `count` shown.
        timing_track: Option<TimingTrackId> = None => "timingTrack", "Appear on marks of", timing_track, more;
        /// Make a shape appear when the music gets louder than the trigger level (and every 21
        /// frames while it stays louder), instead of keeping `count` shown.
        fire_on_music: bool = false => "fireOnMusic", "Appear with the music", toggle, more;
        /// How loud the music must get to make a shape appear.
        trigger_level: f32 = 50.0 => "triggerLevel", "Music trigger level", number(0.0, 100.0, 1.0, "%"), more;
    }
}

effect_params! {
    /// Blades of color spinning around a center point, growing out at the start and shrinking
    /// away at the end. Each blade takes the palette colors side by side.
    #[derive(Copy)]
    pub struct FanParams {
        /// The center, from the left (0) to the right (100).
        center_x: f32 = 50.0 => "centerX", "Center across", number(0.0, 100.0, 1.0, "%");
        /// The center, from the bottom (0) to the top (100).
        center_y: f32 = 50.0 => "centerY", "Center up", number(0.0, 100.0, 1.0, "%");
        /// Where the blades start (100 reaches the edge of the prop's longer side).
        start_radius: f32 = 1.0 => "startRadius", "Inner radius", number(0.0, 2500.0, 1.0);
        /// Where the blades end (100 reaches the edge of the prop's longer side).
        end_radius: f32 = 50.0 => "endRadius", "Outer radius", number(0.0, 2500.0, 1.0);
        /// Number of blades.
        blades: u32 = 3 => "blades", "Blades", int(1, 16);
        /// How much of each blade's slice of the circle it fills.
        blade_width: f32 = 50.0 => "bladeWidth", "Blade width", number(5.0, 100.0, 1.0, "%");
        /// Turns over the effect.
        revolutions: f32 = 2.0 => "revolutions", "Turns", number(0.0, 10.0, 0.05);
        /// How far the blades curve from center to tip (0 is straight).
        blade_angle: f32 = 90.0 => "bladeAngle", "Blade curve", number(-360.0, 360.0, 1.0, "degrees");
        /// How much of the effect the blades are at full length (they grow before and shrink after).
        duration: f32 = 80.0 => "duration", "Full length for", number(0.0, 100.0, 1.0, "%"), more;
        /// Where the first blade points at the start.
        start_angle: f32 = 0.0 => "startAngle", "Start angle", number(0.0, 360.0, 1.0, "degrees"), more;
        /// Stripes each color is split into across a blade.
        elements: u32 = 1 => "elements", "Stripes per color", int(1, 4), more;
        /// How much of its space each stripe fills.
        element_width: f32 = 100.0 => "elementWidth", "Stripe width", number(5.0, 100.0, 1.0, "%"), more;
        /// Speeds up (positive) or slows down (negative) the spin over the effect.
        acceleration: f32 = 0.0 => "acceleration", "Acceleration", number(-10.0, 10.0, 1.0), more;
        /// Which way the blades turn.
        direction: Direction = Direction::Forward => "direction", "Direction", choice, more;
        /// Soften each stripe toward its edges.
        blend_edges: bool = true => "blendEdges", "Soft edges", toggle, more;
        /// Radii as a share of the prop (100 reaches the edge of its longer side) instead of pixels.
        scale: bool = true => "scale", "Radius in % of the prop", toggle, more;
    }
}

effect_params! {
    /// A line from (startX1, startY1) to (startX2, startY2) sweeping to the line from (endX1,
    /// endY1) to (endX2, endY2): a head in the first palette colors, then a fading tail in the
    /// rest. Positions run 0–100 from the left and from the bottom.
    #[derive(Copy)]
    pub struct MorphParams {
        /// Where the line starts: its first end, from the left.
        start_x1: f32 = 0.0 => "startX1", "Start X1", number(0.0, 100.0, 1.0, "%");
        /// Where the line starts: its first end, from the bottom.
        start_y1: f32 = 0.0 => "startY1", "Start Y1", number(0.0, 100.0, 1.0, "%");
        /// Where the line starts: its second end, from the left.
        start_x2: f32 = 100.0 => "startX2", "Start X2", number(0.0, 100.0, 1.0, "%");
        /// Where the line starts: its second end, from the bottom.
        start_y2: f32 = 0.0 => "startY2", "Start Y2", number(0.0, 100.0, 1.0, "%");
        /// Where the line ends up: its first end, from the left.
        end_x1: f32 = 0.0 => "endX1", "End X1", number(0.0, 100.0, 1.0, "%");
        /// Where the line ends up: its first end, from the bottom.
        end_y1: f32 = 100.0 => "endY1", "End Y1", number(0.0, 100.0, 1.0, "%");
        /// Where the line ends up: its second end, from the left.
        end_x2: f32 = 100.0 => "endX2", "End X2", number(0.0, 100.0, 1.0, "%");
        /// Where the line ends up: its second end, from the bottom.
        end_y2: f32 = 100.0 => "endY2", "End Y2", number(0.0, 100.0, 1.0, "%");
        /// How much of the effect the head takes to cross; the tail follows it out.
        head_duration: f32 = 20.0 => "headDuration", "Head time", number(0.0, 100.0, 1.0, "% of the effect");
        /// The head's length as it sets off.
        start_length: f32 = 1.0 => "startLength", "Start head length",
            number(0.0, 100.0, 1.0, "pixels"), more;
        /// The head's length as it arrives.
        end_length: f32 = 1.0 => "endLength", "End head length", number(0.0, 100.0, 1.0, "pixels"), more;
        /// Speeds up (positive) or slows down (negative) the sweep over the effect.
        acceleration: f32 = 0.0 => "acceleration", "Acceleration", number(-10.0, 10.0, 1.0), more;
        /// Extra copies of the line, side by side.
        repeats: u32 = 0 => "repeats", "Repeats", int(0, 250), more;
        /// Space between the copies.
        repeat_spacing: u32 = 1 => "repeatSpacing", "Repeat spacing", int(1, 100, "pixels"), more;
        /// Starts the copies one after another instead of together (negative: last copy first).
        stagger: f32 = 0.0 => "stagger", "Stagger", number(-100.0, 100.0, 1.0), more;
        /// Show the whole head at its start before it sets off.
        head_at_start: bool = false => "headAtStart", "Show head at start", toggle, more;
        /// As many copies as fill the prop (instead of Repeats).
        auto_repeat: bool = false => "autoRepeat", "Repeat to fill", toggle, more;
    }
}

effect_params! {
    /// Balls of the palette colors moving around the prop (wrapping around its edges, or
    /// bouncing off them), or rings spreading from a point.
    #[derive(Copy)]
    pub struct CirclesParams {
        /// Number of balls (rings repeat the palette this many times across the rings).
        count: u32 = 3 => "count", "Circles", int(1, 10);
        /// Each ball's radius (for rings: how thin each color band is).
        size: u32 = 5 => "size", "Size", int(1, 20, "pixels");
        /// How fast the balls move or the rings spread (10 moves a ball 50 to 150 pixels a second).
        speed: f32 = 10.0 => "speed", "Speed", number(1.0, 30.0, 1.0);
        /// Solid or fading balls, bubbles, plasma, or rings.
        look: CirclesLook = CirclesLook::Solid => "look", "Look", choice;
        /// Bounce off the prop's edges instead of wrapping around to the other side.
        bounce: bool = false => "bounce", "Bounce", toggle;
        /// Where the rings spread from, left (-50) to right (50) of the center.
        center_x: f32 = 0.0 => "centerX", "Rings center across", number(-50.0, 50.0, 1.0), more;
        /// Where the rings spread from, below (-50) to above (50) the center.
        center_y: f32 = 0.0 => "centerY", "Rings center up", number(-50.0, 50.0, 1.0), more;
    }
}

/// How a Pinwheel's arms are shaded across their width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum PinwheelShading {
    #[default]
    Flat,
    /// Brightest down the middle of each arm (xLights' 3D).
    Raised,
    /// Brightest at each arm's edges (xLights' 3D Inverted).
    Sunken,
    /// Fading from one edge of each arm to the other (xLights' Sweep).
    Sweep,
}

choices!(PinwheelShading {
    "flat" => "Flat",
    "raised" => "Bright middle",
    "sunken" => "Bright edges",
    "sweep" => "Fading sweep",
});

/// How a Pinwheel's arms are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum PinwheelStyle {
    /// Every pixel within an arm lit (xLights' new render method).
    #[default]
    Smooth,
    /// Each arm drawn as a bundle of spokes (xLights' old render method).
    Spokes,
}

choices!(PinwheelStyle { "smooth" => "Smooth arms", "spokes" => "Spokes (older xLights)" });

effect_params! {
    /// Arms of the palette colors (from the second color on) turning around a center point,
    /// bending as they go out with twist.
    #[derive(Copy)]
    pub struct PinwheelParams {
        /// Number of arms.
        arms: u32 = 3 => "arms", "Arms", int(1, 20);
        /// How far the arms reach: 100 reaches the prop's corners.
        arm_size: f32 = 100.0 => "armSize", "Arm length", number(0.0, 400.0, 1.0, "%");
        /// How far the arms bend from center to tip.
        twist: f32 = 0.0 => "twist", "Twist", number(-360.0, 360.0, 1.0, "degrees");
        /// How much of each arm's slice of the circle it fills (0 is a thin line).
        thickness: f32 = 0.0 => "thickness", "Thickness", number(0.0, 100.0, 1.0, "%");
        /// How fast the arms turn (10 turns them 200 degrees a second).
        speed: f32 = 10.0 => "speed", "Speed", number(0.0, 50.0, 1.0);
        /// Turn counterclockwise (xLights' Rotation box) instead of clockwise.
        counterclockwise: bool = true => "counterclockwise", "Counterclockwise", toggle;
        /// Flat arms, or shaded across their width.
        shading: PinwheelShading = PinwheelShading::Flat => "shading", "Shading", choice;
        /// Where the first arm points at the start.
        offset: f32 = 0.0 => "offset", "Start angle", number(0.0, 360.0, 1.0, "degrees"), more;
        /// The center, left (-100) to right (100) of the middle.
        center_x: f32 = 0.0 => "centerX", "Center across", number(-100.0, 100.0, 1.0), more;
        /// The center, below (-100) to above (100) the middle.
        center_y: f32 = 0.0 => "centerY", "Center up", number(-100.0, 100.0, 1.0), more;
        /// Smooth arms, or arms drawn as spokes as older xLights did.
        style: PinwheelStyle = PinwheelStyle::Smooth => "style", "Drawing", choice, more;
    }
}

/// What each snowflake looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum SnowflakeShape {
    /// A different look for each flake.
    Random,
    #[default]
    Dot,
    Cross,
    Bar,
    BigCross,
    Star,
    Square,
    Plus,
    Diamond,
    X,
}

choices!(SnowflakeShape {
    "random" => "A random look each",
    "dot" => "Dot",
    "cross" => "Small cross (two colors)",
    "bar" => "Three dots (two colors)",
    "bigCross" => "Large cross (two colors)",
    "star" => "Star (two colors)",
    "square" => "Square",
    "plus" => "Plus",
    "diamond" => "Diamond",
    "x" => "X",
});

/// How snowflakes move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum SnowflakesMotion {
    /// Sliding diagonally across the prop, wrapping around (xLights' Driving).
    #[default]
    Blowing,
    /// Falling to the bottom and away, new ones starting at the top.
    Falling,
    /// Falling and piling up at the bottom.
    PilingUp,
}

choices!(SnowflakesMotion {
    "blowing" => "Blowing",
    "falling" => "Falling",
    "pilingUp" => "Falling and piling up",
});

effect_params! {
    /// Snowflakes in the first palette color (the two-color looks take the second for their
    /// arms), blowing across the prop or falling down it.
    #[derive(Copy)]
    pub struct SnowflakesParams {
        /// Snowflakes on the prop at once.
        count: u32 = 5 => "count", "Flakes", int(1, 100);
        /// What each flake looks like.
        flake: SnowflakeShape = SnowflakeShape::Dot => "flake", "Flake", choice;
        /// How fast they move.
        speed: f32 = 10.0 => "speed", "Speed", number(0.0, 50.0, 1.0);
        /// Blowing across, falling, or falling and piling up.
        motion: SnowflakesMotion = SnowflakesMotion::Blowing => "motion", "Motion", choice;
        /// Frames of falling done before the effect starts, so the flakes are already spread out.
        warmup: u32 = 0 => "warmup", "Head start", int(0, 100, "frames"), more;
    }
}

/// Where Plasma's colors come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum PlasmaColors {
    #[default]
    Palette,
    RedGreen,
    BlueGreen,
    Rainbow,
    White,
}

choices!(PlasmaColors {
    "palette" => "The palette",
    "redGreen" => "Red and green",
    "blueGreen" => "Blue and green",
    "rainbow" => "Rainbow",
    "white" => "Shades of white",
});

effect_params! {
    /// Waves of color flowing over the prop, worked out from several moving sine waves.
    #[derive(Copy)]
    pub struct PlasmaParams {
        /// The palette blended across the waves, or a fixed color scheme.
        colors: PlasmaColors = PlasmaColors::Palette => "colors", "Colors", choice;
        /// Tightens the circular waves.
        twist: u32 = 1 => "twist", "Twist", int(1, 10);
        /// How many bands of color the waves are split into.
        density: u32 = 1 => "density", "Line density", int(1, 10);
        /// How fast the waves flow.
        speed: f32 = 10.0 => "speed", "Speed", number(0.0, 100.0, 1.0);
    }
}

/// Where Butterfly's colors come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ButterflyColors {
    #[default]
    Rainbow,
    Palette,
}

choices!(ButterflyColors { "rainbow" => "Rainbow", "palette" => "The palette" });

effect_params! {
    /// Patterns worked out from each pixel's place, shifting over time: butterfly wings
    /// (patterns 1 to 5) or plasma looks (6 to 10).
    #[derive(Copy)]
    pub struct ButterflyParams {
        /// Patterns 1 to 5 are wings; 6 to 9 plasmas in fixed colors, and 10 a plasma in the palette.
        pattern: u32 = 1 => "pattern", "Pattern", int(1, 10);
        /// A rainbow, or the palette blended across the pattern.
        colors: ButterflyColors = ButterflyColors::Rainbow => "colors", "Colors", choice;
        /// How fast the pattern shifts.
        speed: f32 = 10.0 => "speed", "Speed", number(0.0, 100.0, 1.0);
        /// Which way the pattern shifts.
        direction: Direction = Direction::Forward => "direction", "Direction", choice;
        /// Splits the pattern into bands (for plasmas, more bands of color).
        chunks: u32 = 1 => "chunks", "Chunks", int(1, 10), more;
        /// With more than one chunk, every band this many apart is left dark.
        skip: u32 = 2 => "skip", "Dark every", int(2, 10), more;
    }
}

/// The shape of each garland.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum GarlandShape {
    #[default]
    Straight,
    SmallSwags,
    Swags,
    DeepSwags,
    DoubleDips,
}

choices!(GarlandShape {
    "straight" => "Straight",
    "smallSwags" => "Small swags",
    "swags" => "Swags",
    "deepSwags" => "Deep swags",
    "doubleDips" => "Double dips",
});

/// Which way garlands stack up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum GarlandsDirection {
    #[default]
    Up,
    Down,
    Left,
    Right,
    UpThenDown,
    DownThenUp,
    LeftThenRight,
    RightThenLeft,
}

choices!(GarlandsDirection {
    "up" => "Up",
    "down" => "Down",
    "left" => "Left",
    "right" => "Right",
    "upThenDown" => "Up, then down",
    "downThenUp" => "Down, then up",
    "leftThenRight" => "Left, then right",
    "rightThenLeft" => "Right, then left",
});

effect_params! {
    /// Rows of garlands, one per row of pixels, sliding into place one after another until they
    /// fill the prop, `cycles` times over the effect. Colors run through the palette from the
    /// last row to the first.
    #[derive(Copy)]
    pub struct GarlandsParams {
        /// Straight rows, or swags of different depths.
        shape: GarlandShape = GarlandShape::Straight => "shape", "Garland", choice;
        /// How far apart the garlands start, as a share of the prop.
        spacing: f32 = 10.0 => "spacing", "Spacing", number(1.0, 100.0, 1.0, "%");
        /// Times the garlands stack up over the effect.
        cycles: f32 = 1.0 => "cycles", "Cycles", number(0.0, 20.0, 0.1);
        /// Which way they stack.
        direction: GarlandsDirection = GarlandsDirection::Up => "direction", "Stack direction", choice;
    }
}

effect_params! {
    /// Lines joining points that bounce around the prop, each line in the next palette color,
    /// with copies trailing behind.
    #[derive(Copy)]
    pub struct LinesParams {
        /// Number of lines.
        count: u32 = 2 => "count", "Lines", int(1, 20);
        /// Points in each line (more than two make a closed shape).
        points: u32 = 3 => "points", "Points", int(2, 6);
        /// Line thickness.
        thickness: u32 = 1 => "thickness", "Thickness", int(1, 10, "pixels");
        /// How far the points move each frame.
        speed: f32 = 1.0 => "speed", "Speed", number(0.0, 10.0, 0.1, "pixels a frame");
        /// Copies of each line left behind it.
        trails: u32 = 0 => "trails", "Trails", int(0, 10);
        /// Dim the trails, oldest the dimmest.
        fade_trails: bool = true => "fadeTrails", "Fade trails", toggle, more;
    }
}

/// The rules Life's cells live by: how many neighbors bring a cell to life (B) and keep it
/// alive (S).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum LifeRules {
    #[default]
    Classic,
    B35S236,
    Amoeba,
    Coagulations,
    B25678S5678,
}

choices!(LifeRules {
    "classic" => "Classic (B3/S23)",
    "b35S236" => "B35/S236",
    "amoeba" => "Amoeba (B357/S1358)",
    "coagulations" => "Coagulations (B378/S235678)",
    "b25678S5678" => "B25678/S5678",
});

effect_params! {
    /// Conway's Game of Life on the prop's grid: random cells in the palette colors to start,
    /// then a new generation every so often. The grid wraps around at its edges.
    #[derive(Copy)]
    pub struct LifeParams {
        /// How many cells are alive at the start (100 fills about half the grid).
        density: u32 = 50 => "density", "Starting cells", int(0, 100, "%");
        /// Which neighbors bring cells to life and keep them alive.
        rules: LifeRules = LifeRules::Classic => "rules", "Rules", choice;
        /// How many new generations come each second.
        speed: u32 = 10 => "speed", "Speed", int(1, 30);
    }
}

/// How the point a Tendril follows moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum TendrilMovement {
    Random,
    Square,
    #[default]
    Circle,
    HorizontalZigZag,
    HorizontalZigZagReturn,
    VerticalZigZag,
    VerticalZigZagReturn,
    /// Back and forth across, as high as the music is loud.
    MusicLine,
    /// Around a circle as wide as the music is loud.
    MusicCircle,
    /// Held at one point (`manualX`, `manualY`).
    Manual,
}

choices!(TendrilMovement {
    "random" => "Random",
    "square" => "Around a square",
    "circle" => "Around a circle",
    "horizontalZigZag" => "Zig zag across",
    "horizontalZigZagReturn" => "Zig zag across and back",
    "verticalZigZag" => "Zig zag up",
    "verticalZigZagReturn" => "Zig zag up and back",
    "musicLine" => "Across, as high as the music",
    "musicCircle" => "Around a circle sized by the music",
    "manual" => "Held at a point",
});

effect_params! {
    /// Springy tendrils trailing after a point that moves around the prop, in the palette
    /// colors blended over the effect.
    #[derive(Copy)]
    pub struct TendrilParams {
        /// How the point the tendrils follow moves.
        movement: TendrilMovement = TendrilMovement::Circle => "movement", "Movement", choice;
        /// How far the point moves each step.
        movement_size: f32 = 10.0 => "movementSize", "Movement size", number(0.0, 20.0, 1.0);
        /// How thick the tendrils are.
        thickness: f32 = 3.0 => "thickness", "Thickness", number(1.0, 20.0, 1.0, "pixels");
        /// Tendrils following the point, each a little springier.
        tendrils: u32 = 1 => "tendrils", "Tendrils", int(1, 20);
        /// Joints in each tendril: longer tendrils trail further.
        length: u32 = 60 => "length", "Length", int(5, 100);
        /// How often the point moves (9 or 10 every frame, 8 every other, and so on).
        speed: u32 = 10 => "speed", "Speed", int(1, 10);
        /// How quickly the tendrils slow down.
        friction: u32 = 10 => "friction", "Friction", int(0, 20), more;
        /// How much of the movement of the joint before it each joint carries on.
        dampening: u32 = 10 => "dampening", "Dampening", int(0, 20), more;
        /// How stiff the tendrils are toward their ends.
        tension: u32 = 20 => "tension", "Tension", int(0, 39), more;
        /// Moves the path left (negative) or right, as a share of the prop.
        offset_x: f32 = 0.0 => "offsetX", "Offset across", number(-100.0, 100.0, 1.0, "%"), more;
        /// Moves the path down (negative) or up, as a share of the prop.
        offset_y: f32 = 0.0 => "offsetY", "Offset up", number(-100.0, 100.0, 1.0, "%"), more;
        /// Where a held point is, from the left.
        manual_x: f32 = 0.0 => "manualX", "Point across", number(0.0, 100.0, 1.0, "%"), more;
        /// Where a held point is, from the bottom.
        manual_y: f32 = 0.0 => "manualY", "Point up", number(0.0, 100.0, 1.0, "%"), more;
    }
}

/// How text moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum TextMovement {
    #[default]
    None,
    Left,
    Right,
    Up,
    Down,
    UpLeft,
    DownLeft,
    UpRight,
    DownRight,
    /// From the start position to the end position over the effect.
    Vector,
    /// Left, bobbing up and down.
    Wavy,
    /// Left, then back right.
    LeftRight,
    /// Up, then back down.
    UpDown,
}

choices!(TextMovement {
    "none" => "Still",
    "left" => "Left",
    "right" => "Right",
    "up" => "Up",
    "down" => "Down",
    "upLeft" => "Up and left",
    "downLeft" => "Down and left",
    "upRight" => "Up and right",
    "downRight" => "Down and right",
    "vector" => "From start to end",
    "wavy" => "Left, bobbing",
    "leftRight" => "Back and forth",
    "upDown" => "Up and back down",
});

/// How text's letters are laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum TextOrientation {
    #[default]
    Across,
    /// One letter under the other, the first at the top.
    StackedDown,
    /// One letter above the other, the first at the bottom.
    StackedUp,
}

choices!(TextOrientation {
    "across" => "Across",
    "stackedDown" => "Stacked, reading down",
    "stackedUp" => "Stacked, reading up",
});

/// A countdown shown in place of the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum TextCountdown {
    #[default]
    None,
    /// The text is a number of seconds, counting down to 0.
    Seconds,
    /// The text is a number of seconds, shown as minutes and seconds counting down.
    MinutesSeconds,
}

choices!(TextCountdown {
    "none" => "None",
    "seconds" => "Seconds",
    "minutesSeconds" => "Minutes and seconds",
});

/// What a VU Meter draws (xLights' VU Meter types).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum VuMeterType {
    #[default]
    Spectrogram,
    SpectrogramPeak,
    SpectrogramLine,
    SpectrogramCircleLine,
    VolumeBars,
    Waveform,
    On,
    ColorOn,
    DominantFrequencyColor,
    DominantFrequencyColorGradient,
    IntensityWave,
    Pulse,
    LevelBar,
    LevelRandomBar,
    LevelColor,
    LevelPulse,
    LevelPulseColor,
    LevelJump,
    LevelJump100,
    LevelShape,
    TimingEventBar,
    TimingEventBarBounce,
    TimingEventRandomBar,
    TimingEventBars,
    TimingEventSpike,
    TimingEventSweep,
    TimingEventSweep2,
    TimingEventTimedSweep,
    TimingEventTimedSweep2,
    TimingEventAlternateTimedSweep,
    TimingEventAlternateTimedSweep2,
    TimingEventChaseFromMiddle,
    TimingEventChaseToMiddle,
    TimingEventColor,
    TimingEventJump,
    TimingEventJump100,
    TimingEventPulse,
    TimingEventPulseColor,
    NoteOn,
    NoteLevelPulse,
    NoteLevelJump,
    NoteLevelJump100,
    NoteLevelBar,
    NoteLevelRandomBar,
}

choices!(VuMeterType {
    "spectrogram" => "Spectrogram",
    "spectrogramPeak" => "Spectrogram with peaks",
    "spectrogramLine" => "Spectrogram line",
    "spectrogramCircleLine" => "Spectrogram circle",
    "volumeBars" => "Volume bars",
    "waveform" => "Waveform",
    "on" => "On with the level",
    "colorOn" => "Color by level",
    "dominantFrequencyColor" => "Color by the loudest note",
    "dominantFrequencyColorGradient" => "Blend by the loudest note",
    "intensityWave" => "Intensity wave",
    "pulse" => "Pulse on marks",
    "levelBar" => "Level bar",
    "levelRandomBar" => "Level random bar",
    "levelColor" => "Level color",
    "levelPulse" => "Level pulse",
    "levelPulseColor" => "Level pulse color",
    "levelJump" => "Level jump",
    "levelJump100" => "Level jump to the top",
    "levelShape" => "Level shape",
    "timingEventBar" => "Bar on marks",
    "timingEventBarBounce" => "Bouncing bar on marks",
    "timingEventRandomBar" => "Random bar on marks",
    "timingEventBars" => "Bars on marks",
    "timingEventSpike" => "Spike on marks",
    "timingEventSweep" => "Sweep on marks",
    "timingEventSweep2" => "Sweep on marks 2",
    "timingEventTimedSweep" => "Timed sweep",
    "timingEventTimedSweep2" => "Timed sweep 2",
    "timingEventAlternateTimedSweep" => "Alternating timed sweep",
    "timingEventAlternateTimedSweep2" => "Alternating timed sweep 2",
    "timingEventChaseFromMiddle" => "Timed chase from the middle",
    "timingEventChaseToMiddle" => "Timed chase to the middle",
    "timingEventColor" => "Color on marks",
    "timingEventJump" => "Jump on marks",
    "timingEventJump100" => "Jump to the top on marks",
    "timingEventPulse" => "Pulse up on marks",
    "timingEventPulseColor" => "Pulse color on marks",
    "noteOn" => "Notes on",
    "noteLevelPulse" => "Note level pulse",
    "noteLevelJump" => "Note level jump",
    "noteLevelJump100" => "Note level jump to the top",
    "noteLevelBar" => "Note level bar",
    "noteLevelRandomBar" => "Note level random bar",
});

impl VuMeterType {
    /// Whether the type reads the music (all but the timing types do, and Timing Event Jump
    /// jumps as high as the music is loud).
    pub fn uses_music(self) -> bool {
        !self.uses_marks() || self == VuMeterType::TimingEventJump
    }

    /// Whether the type follows a timing track's marks.
    pub fn uses_marks(self) -> bool {
        use VuMeterType as T;
        matches!(
            self,
            T::Pulse
                | T::TimingEventBar
                | T::TimingEventBarBounce
                | T::TimingEventRandomBar
                | T::TimingEventBars
                | T::TimingEventSpike
                | T::TimingEventSweep
                | T::TimingEventSweep2
                | T::TimingEventTimedSweep
                | T::TimingEventTimedSweep2
                | T::TimingEventAlternateTimedSweep
                | T::TimingEventAlternateTimedSweep2
                | T::TimingEventChaseFromMiddle
                | T::TimingEventChaseToMiddle
                | T::TimingEventColor
                | T::TimingEventJump
                | T::TimingEventJump100
                | T::TimingEventPulse
                | T::TimingEventPulseColor
        )
    }
}

/// The shape a VU Meter's Level Shape grows and shrinks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum VuMeterShape {
    #[default]
    Circle,
    FilledCircle,
    Square,
    FilledSquare,
    Diamond,
    FilledDiamond,
    Star,
    FilledStar,
    Tree,
    FilledTree,
    Crucifix,
    FilledCrucifix,
    Present,
    FilledPresent,
    CandyCane,
    Snowflake,
    Heart,
    FilledHeart,
}

choices!(VuMeterShape {
    "circle" => "Circle",
    "filledCircle" => "Filled circle",
    "square" => "Square",
    "filledSquare" => "Filled square",
    "diamond" => "Diamond",
    "filledDiamond" => "Filled diamond",
    "star" => "Star",
    "filledStar" => "Filled star",
    "tree" => "Tree",
    "filledTree" => "Filled tree",
    "crucifix" => "Cross",
    "filledCrucifix" => "Filled cross",
    "present" => "Present",
    "filledPresent" => "Filled present",
    "candyCane" => "Candy cane",
    "snowflake" => "Snowflake",
    "heart" => "Heart",
    "filledHeart" => "Filled heart",
});

effect_params! {
    /// xLights' VU Meter: bars, levels, shapes, and flashes worked out from the music's loudness
    /// and spectrum each frame, or from a timing track's marks. The palette colors the bars from
    /// bottom to top (the last color marks a spectrogram's peaks).
    pub struct VuMeterParams {
        /// What it draws.
        meter: VuMeterType = VuMeterType::Spectrogram => "meter", "Type", choice;
        /// Bars across (spectrograms, volume bars, waveforms), or frames a pulse or jump lasts.
        bars: u32 = 6 => "bars", "Bars", int(1, 100);
        /// The level (0-100) that triggers the level and note types; how long spectrogram peaks
        /// hold; a Level Shape's size.
        sensitivity: u32 = 70 => "sensitivity", "Sensitivity", int(0, 100);
        /// Boosts (or cuts) the music's level.
        gain: f32 = 0.0 => "gain", "Gain", number(-100.0, 100.0, 1.0, "%");
        /// The marks the timing types follow.
        timing_track: Option<TimingTrackId> = None => "timingTrack", "Timing track", timing_track;
        /// The shape a Level Shape draws.
        shape: VuMeterShape = VuMeterShape::Circle => "shape", "Shape", choice, more;
        /// Let bars and shapes fall back slowly.
        slow_falls: bool = true => "slowFalls", "Slow falls", toggle, more;
        /// The lowest MIDI note the spectrogram and note types read.
        start_note: u32 = 36 => "startNote", "Lowest note", int(0, 126), more;
        /// The highest.
        end_note: u32 = 84 => "endNote", "Highest note", int(0, 126), more;
        /// Spread the high notes wider than the low ones.
        log_x: bool = false => "logX", "Logarithmic across", toggle, more;
        /// Moves the drawing left (-) or right (+), as a share of the prop.
        x_offset: f32 = 0.0 => "xOffset", "Offset across", number(-100.0, 100.0, 1.0, "%"), more;
        /// Moves the drawing down (-) or up (+).
        y_offset: f32 = 0.0 => "yOffset", "Offset up", number(-100.0, 100.0, 1.0, "%"), more;
        /// Only marks with this label (one word of it) count.
        filter: String = String::new() => "filter", "Only marks labeled", text, more;
    }
}

effect_params! {
    /// Text, still or moving, in PixelFlow's own pixel font or in a font on the computer, in the
    /// first palette color (or a palette color per letter or word when the palette has several).
    pub struct TextParams {
        /// What it says (a new line starts with \n).
        text: String = "Hello".to_string() => "text", "Text", text;
        /// Blank for PixelFlow's own pixel font, or a font on the computer by family name ("Arial
        /// Narrow"). A computer without that font shows the pixel font.
        font: String = String::new() => "font", "Font", font;
        /// How big the letters are, in pixels: the pixel font's are this tall (8 is its own size);
        /// a computer font is drawn at this size, as a font size in points draws on a Mac.
        size: u32 = 8 => "size", "Size", int(4, 100, "pixels");
        /// Bold, in a computer font (made thicker when the family has no bold).
        bold: bool = false => "bold", "Bold", toggle;
        /// Italic, in a computer font (slanted when the family has no italic).
        italic: bool = false => "italic", "Italic", toggle;
        /// Still, or moving.
        movement: TextMovement = TextMovement::None => "movement", "Movement", choice;
        /// How fast it moves.
        speed: u32 = 10 => "speed", "Speed", int(0, 100);
        /// Letters across, or stacked one above another.
        orientation: TextOrientation = TextOrientation::Across => "orientation", "Letters", choice;
        /// Stop when the text reaches the middle.
        to_center: bool = false => "toCenter", "Stop in the middle", toggle, more;
        /// Cross the prop once instead of again and again.
        no_repeat: bool = false => "noRepeat", "Cross once", toggle, more;
        /// Where the text sits (or starts, moving from start to end), left (-) or right (+) of the middle.
        start_x: f32 = 0.0 => "startX", "Start across", number(-200.0, 200.0, 1.0), more;
        /// Where the text sits (or starts), below (-) or above (+) the middle.
        start_y: f32 = 0.0 => "startY", "Start up", number(-200.0, 200.0, 1.0), more;
        /// Where text moving from start to end ends, left (-) or right (+) of the middle.
        end_x: f32 = 0.0 => "endX", "End across", number(-200.0, 200.0, 1.0), more;
        /// Where text moving from start to end ends, below (-) or above (+) the middle.
        end_y: f32 = 0.0 => "endY", "End up", number(-200.0, 200.0, 1.0), more;
        /// Positions in pixels instead of a share of the prop.
        pixel_offsets: bool = false => "pixelOffsets", "Positions in pixels", toggle, more;
        /// A palette color per word instead of per letter.
        color_per_word: bool = false => "colorPerWord", "A color per word", toggle, more;
        /// Show a countdown from the number in the text instead.
        countdown: TextCountdown = TextCountdown::None => "countdown", "Countdown", choice, more;
    }
}

/// How an Impact's hit fades.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ImpactDecay {
    Linear,
    /// Fast, then slow.
    #[default]
    Exponential,
    /// Dips, rebounds, then fades.
    Punch,
}

choices!(ImpactDecay {
    "linear" => "Even",
    "exponential" => "Fast, then slow",
    "punch" => "Punch (dips and rebounds)",
});

/// The color of an Impact's hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum HitColor {
    #[default]
    White,
    /// The first palette color.
    Palette,
}

choices!(HitColor { "white" => "White", "palette" => "The first palette color" });

effect_params! {
    /// A full-brightness hit at the start that fades away over the effect, optionally blooming
    /// out from a point and fading through the palette.
    #[derive(Copy)]
    pub struct ImpactParams {
        /// How the hit fades.
        decay: ImpactDecay = ImpactDecay::Exponential => "decay", "Decay", choice;
        /// White, or the first palette color.
        color: HitColor = HitColor::White => "color", "Hit color", choice;
        /// Fade through the palette colors as it decays.
        color_shift: bool = false => "colorShift", "Shift colors", toggle;
        /// How long the hit takes to spread from its point (0: everywhere at once).
        bloom: f32 = 0.0 => "bloom", "Bloom", number(0.0, 2000.0, 10.0, "ms");
        /// How long it stays at full brightness before fading.
        hold: f32 = 0.0 => "hold", "Hold", number(0.0, 2000.0, 10.0, "ms"), more;
        /// Where the bloom starts, from the left (0) to the right (100).
        center_x: f32 = 50.0 => "centerX", "Hit point across", number(0.0, 100.0, 1.0, "%"), more;
        /// Where the bloom starts, from the bottom (0) to the top (100).
        center_y: f32 = 50.0 => "centerY", "Hit point up", number(0.0, 100.0, 1.0, "%"), more;
    }
}

/// Which way a sweep (a Wipe, a staggered Color Shift) travels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Sweep {
    #[default]
    LeftToRight,
    RightToLeft,
    Up,
    Down,
    CenterOut,
    EdgesIn,
    /// Bottom left to top right.
    Diagonal,
    /// A circle growing from the center.
    Radial,
}

choices!(Sweep {
    "leftToRight" => "Left to right",
    "rightToLeft" => "Right to left",
    "up" => "Up",
    "down" => "Down",
    "centerOut" => "From the center out",
    "edgesIn" => "From the edges in",
    "diagonal" => "Diagonal",
    "radial" => "Circle from the center",
});

/// What a Wipe does over the effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum WipeMode {
    /// Wipes on, then holds.
    #[default]
    On,
    /// Wipes on, holds, then wipes off at the end.
    OnOff,
    /// Starts lit and wipes off.
    Off,
}

choices!(WipeMode { "on" => "Wipe on and hold", "onOff" => "Wipe on, then off", "off" => "Wipe off" });

effect_params! {
    /// Color sweeping across the target's buffer (in the palette colors, spread along the
    /// sweep). On a group drawn Per Preview it sweeps across the layout.
    #[derive(Copy)]
    pub struct WipeParams {
        /// Which way it sweeps.
        direction: Sweep = Sweep::LeftToRight => "direction", "Direction", choice;
        /// Wipe on and hold, on then off, or off.
        mode: WipeMode = WipeMode::On => "mode", "Mode", choice;
        /// How long each wipe takes.
        duration: f32 = 50.0 => "duration", "Wipe time", number(1.0, 100.0, 1.0, "% of the effect");
        /// How soft the edge is, as a share of the prop.
        softness: f32 = 0.1 => "softness", "Soft edge", number(0.0, 1.0, 0.01);
        /// 0 fills behind the edge; more sweeps a bar this wide (a share of the prop) instead.
        band: f32 = 0.0 => "band", "Bar width", number(0.0, 1.0, 0.01);
    }
}

effect_params! {
    /// Lightning: strikes at random moments, each a bright stroke, quick re-strikes, then a
    /// fading glow, in the first palette color. Bolts on matrices and other wide props; a flash
    /// on lines and outlines.
    #[derive(Copy)]
    pub struct LightningParams {
        /// Strikes per second, on average.
        density: f32 = 1.0 => "density", "Strikes", number(0.1, 10.0, 0.1, "per second");
        /// How much the bolts fork (0: never).
        branches: f32 = 0.3 => "branches", "Branches", number(0.0, 1.0, 0.01);
        /// Flash the whole prop instead of drawing bolts.
        flash_only: bool = false => "flashOnly", "Flash only", toggle;
        /// How brightly the whole prop flashes with each bolt.
        glow: f32 = 0.25 => "glow", "Sky glow", number(0.0, 1.0, 0.01), more;
        /// Bolt thickness.
        thickness: u32 = 1 => "thickness", "Thickness", int(1, 10, "pixels"), more;
        /// Jags in each bolt.
        segments: u32 = 8 => "segments", "Jags", int(2, 30), more;
    }
}

/// What a Pulse follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum PulseSource {
    /// A timing track's marks (twice a second without one).
    #[default]
    Marks,
    Level,
    Bass,
    /// Each new sound.
    Onsets,
}

choices!(PulseSource {
    "marks" => "A timing track's marks",
    "level" => "The music's level",
    "bass" => "The bass",
    "onsets" => "Each new sound",
});

/// The shape of each pulse on a mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum PulseShape {
    #[default]
    Sine,
    Saw,
    Square,
    /// Two beats, the second softer.
    Heartbeat,
}

choices!(PulseShape {
    "sine" => "Smooth",
    "saw" => "Hit and fade",
    "square" => "On and off",
    "heartbeat" => "Heartbeat",
});

effect_params! {
    /// Brightness breathing between `min` and `max`: a pulse on each mark of a timing track
    /// (each mark takes the next palette color), or following the music's level, bass, or new
    /// sounds with an attack and release.
    #[derive(Copy)]
    pub struct PulseParams {
        /// What it pulses with.
        source: PulseSource = PulseSource::Marks => "source", "Follows", choice;
        /// The marks it pulses on (beats, bars, any track).
        timing_track: Option<TimingTrackId> = None => "timingTrack", "Timing track", timing_track;
        /// Each pulse's shape on the marks.
        shape: PulseShape = PulseShape::Sine => "shape", "Shape", choice;
        /// Brightness between pulses (0–1).
        min: f32 = 0.1 => "min", "Lowest", number(0.0, 1.0, 0.01);
        /// Brightness at the peak (0–1).
        max: f32 = 1.0 => "max", "Highest", number(0.0, 1.0, 0.01);
        /// How fast it rises with the music.
        attack: f32 = 20.0 => "attack", "Attack", number(0.0, 1000.0, 5.0, "ms"), more;
        /// How fast it falls back with the music.
        release: f32 = 250.0 => "release", "Release", number(0.0, 2000.0, 10.0, "ms"), more;
    }
}

/// How a Sing effect shows the singing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum SingMode {
    /// Brightness opens with the mouth on each syllable.
    #[default]
    Mouth,
    /// A flash on each word.
    WordPop,
    /// A band across the middle, as wide as the mouth is open.
    BarMouth,
    /// A fill across the prop over each word or line.
    Karaoke,
}

choices!(SingMode {
    "mouth" => "Brightness opens with the mouth",
    "wordPop" => "A flash on each word",
    "barMouth" => "A mouth bar",
    "karaoke" => "Fill across each word",
});

effect_params! {
    /// Makes any prop sing along with a timing track: words, syllables, or phonemes open the
    /// mouth by how they sound (wide for AI and O, shut for MBP); lines and words for the fill.
    #[derive(Copy)]
    pub struct SingParams {
        /// How the singing shows.
        mode: SingMode = SingMode::Mouth => "mode", "Style", choice;
        /// The syllables, words, phonemes, or lyric lines it sings.
        timing_track: Option<TimingTrackId> = None => "timingTrack", "Timing track", timing_track;
        /// Brightness with the mouth shut (0–1); what's still to sing in a fill.
        min: f32 = 0.0 => "min", "Closed brightness", number(0.0, 1.0, 0.01);
    }
}

/// How a Color Shift changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ShiftEase {
    Instant,
    Linear,
    #[default]
    Smooth,
}

choices!(ShiftEase { "instant" => "Instant", "linear" => "Even", "smooth" => "Eased" });

effect_params! {
    /// The palette colors in turn, changing from each to the next: the first change at the
    /// start, the rest spread evenly over the effect. Staggered, a change travels across the prop.
    #[derive(Copy)]
    pub struct ColorShiftParams {
        /// Instant, even, or eased.
        ease: ShiftEase = ShiftEase::Smooth => "ease", "Change", choice;
        /// How long each change takes.
        duration: f32 = 25.0 => "duration", "Change time", number(0.0, 100.0, 1.0, "% of the effect");
        /// How much of the change time it takes to travel across the prop (0: everywhere at once).
        stagger: f32 = 0.0 => "stagger", "Stagger", number(0.0, 100.0, 1.0, "%");
        /// Which way a staggered change travels.
        direction: Sweep = Sweep::LeftToRight => "direction", "Stagger direction", choice, more;
    }
}

/// Which way the gust carries the leaf pile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum LeavesWind {
    Left,
    #[default]
    Right,
}

choices!(LeavesWind { "left" => "Left", "right" => "Right" });

effect_params! {
    /// Leaves tumble down, settle from the bottom, then a gust clears the full pile and repeats.
    #[derive(Copy)]
    pub struct LeavesParams {
        /// Seconds from an empty prop to a full pile.
        fill_time: f32 = 12.0 => "fillTime", "Fill time", number(2.0, 120.0, 0.5, "seconds");
        /// Seconds for the gust to carry the pile off the prop.
        blow_time: f32 = 3.0 => "blowTime", "Blow-away time", number(0.5, 20.0, 0.25, "seconds");
        /// How high the pile grows before the gust starts.
        pile_height: f32 = 100.0 => "pileHeight", "Pile height", number(10.0, 100.0, 1.0, "%");
        /// Leaf size in matrix cells; two to three suits narrow pillars.
        size: f32 = 2.0 => "size", "Leaf size", number(1.0, 12.0, 0.25, "pixels");
        /// Trips down the prop per second while falling.
        speed: f32 = 0.5 => "speed", "Fall speed", number(0.1, 3.0, 0.05, "per second");
        /// How far leaves flutter sideways as they fall.
        flutter: f32 = 0.5 => "flutter", "Flutter", number(0.0, 1.0, 0.05);
        /// The direction of the clearing gust.
        wind: LeavesWind = LeavesWind::Right => "wind", "Wind direction", choice;
        /// Use the palette instead of the leaves' reds, oranges, golds, and browns.
        use_palette: bool = false => "usePalette", "Palette colors", toggle;
    }
}

/// Who a Dancer is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum DancerCharacter {
    #[default]
    Skeleton,
    Ghost,
    Witch,
    Santa,
    Snowman,
    Elf,
}

choices!(DancerCharacter {
    "skeleton" => "Skeleton",
    "ghost" => "Ghost",
    "witch" => "Witch",
    "santa" => "Santa",
    "snowman" => "Snowman",
    "elf" => "Elf",
});

/// What a Dancer dances.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum DancerMove {
    /// A different move each bar.
    #[default]
    Mix,
    Bounce,
    ArmWave,
    Kick,
    Twist,
    Shuffle,
    Jump,
    HeadBob,
}

choices!(DancerMove {
    "mix" => "Mix (a new move each bar)",
    "bounce" => "Bounce",
    "armWave" => "Arm wave",
    "kick" => "Kick",
    "twist" => "Twist",
    "shuffle" => "Shuffle",
    "jump" => "Jump",
    "headBob" => "Head bob",
});

/// How fast a Dancer dances next to the beat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum DancerSpeed {
    Half,
    #[default]
    Normal,
    Double,
}

choices!(DancerSpeed { "half" => "Half time", "normal" => "On the beat", "double" => "Double time" });

/// What's drawn behind a Dancer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum DancerBackground {
    #[default]
    Off,
    Glow,
}

choices!(DancerBackground { "off" => "None", "glow" => "A dim glow" });

effect_params! {
    /// A character drawn by code, dancing: a new pose on each beat, a new move each bar. Made to
    /// read on small matrices (a 12 × 50 pillar); it sheds detail as the prop gets smaller.
    #[derive(Copy)]
    pub struct DancerParams {
        /// Who dances.
        character: DancerCharacter = DancerCharacter::Skeleton => "character", "Character", choice;
        /// One move, or a mix that changes each bar.
        moves: DancerMove = DancerMove::Mix => "moves", "Moves", choice;
        /// The beats it dances to. None: the song's Beats track, else two beats a second.
        timing_track: Option<TimingTrackId> = None => "timingTrack", "Timing track", timing_track;
        /// Half time, on the beat, or double time.
        speed: DancerSpeed = DancerSpeed::Normal => "speed", "Speed", choice;
        /// Height, as a share of the prop's (less where the prop is too narrow).
        size: f32 = 90.0 => "size", "Size", number(10.0, 200.0, 1.0, "%");
        /// Flip left to right, so dancers on paired props face each other.
        mirror: bool = false => "mirror", "Mirror", toggle;
        /// Dancers side by side.
        count: u32 = 1 => "count", "Dancers", int(1, 12);
        /// Color the character from the palette instead of its own colors.
        use_palette: bool = false => "usePalette", "Palette colors", toggle;
        /// How much the bass adds to the bounce (0: none).
        bass_bounce: f32 = 0.0 => "bassBounce", "Bass bounce", number(0.0, 1.0, 0.01);
        /// Where it stands, from the left (0) to the right (100).
        x: f32 = 50.0 => "x", "Across", number(0.0, 100.0, 1.0, "%"), more;
        /// How far above the bottom it stands.
        y: f32 = 0.0 => "y", "Up", number(0.0, 100.0, 1.0, "%"), more;
        /// How many beats later each next dancer moves.
        stagger: f32 = 0.0 => "stagger", "Stagger", number(0.0, 4.0, 0.25, "beats"), more;
        /// A dim glow behind the dancer.
        background: DancerBackground = DancerBackground::Off => "background", "Background", choice, more;
        /// Which routine the mix dances. Dancers with the same number move together.
        routine: u32 = 1 => "routine", "Routine", int(1, 99), more;
    }
}

/// How a Picture is sized to the prop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum PictureFit {
    /// All of it shows, with room left over on two sides.
    #[default]
    Fit,
    /// It covers the prop, cut off on two sides.
    Fill,
    Stretch,
    /// One picture pixel per prop pixel.
    Actual,
}

choices!(PictureFit {
    "fit" => "Fit inside",
    "fill" => "Fill (crop)",
    "stretch" => "Stretch",
    "actual" => "Actual pixels",
});

/// How an animated Picture plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum PictureTiming {
    /// At its own speed, again and again.
    #[default]
    Loop,
    /// Once at its own speed, then its last frame stays.
    Once,
    /// One pass takes the whole effect.
    Stretch,
}

choices!(PictureTiming {
    "loop" => "Loop",
    "once" => "Play once and hold",
    "stretch" => "Stretch to the effect",
});

/// How a Picture moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum PictureMovement {
    #[default]
    None,
    Left,
    Right,
    Up,
    Down,
    /// Grows from nothing over the effect.
    ZoomIn,
    /// Shrinks to nothing over the effect.
    ZoomOut,
    /// A picture larger than the prop slides across it over the effect.
    Pan,
}

choices!(PictureMovement {
    "none" => "None",
    "left" => "Scroll left",
    "right" => "Scroll right",
    "up" => "Scroll up",
    "down" => "Scroll down",
    "zoomIn" => "Zoom in",
    "zoomOut" => "Zoom out",
    "pan" => "Slow pan",
});

/// How a Picture is turned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum PictureTurn {
    #[default]
    None,
    Right,
    Half,
    Left,
}

choices!(PictureTurn {
    "none" => "Upright",
    "right" => "Quarter turn right",
    "half" => "Upside down",
    "left" => "Quarter turn left",
});

/// Which of a Picture's pixels a cell takes when it's resized.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum PictureResize {
    /// PixelFlow's own: smoothed, or crisp.
    #[default]
    Own,
    /// As xLights before 2024.16: the pixel at each cell's corner (a shrink by a whole number
    /// averages each block).
    XlightsNearest,
    /// As xLights 2024.16 to 2025.05: shrinking mixes the four pixels round each cell's place;
    /// enlarging takes the pixel at its corner.
    XlightsMixed,
}

choices!(PictureResize {
    "own" => "Smooth, or crisp",
    "xlightsNearest" => "As xLights before 2024.16",
    "xlightsMixed" => "As xLights 2024.16 to 2025.05",
});

effect_params! {
    /// A picture or animated GIF from a file, drawn on the prop's grid a cell per pixel. Clear
    /// parts of the picture let the layers below show.
    pub struct PictureParams {
        /// The picture file: a GIF, PNG, JPEG, WebP, or BMP in the show's images folder.
        file: String = String::new() => "file", "Picture", image;
        /// How it's sized to the prop.
        fit: PictureFit = PictureFit::Fit => "fit", "Fit", choice;
        /// How an animated picture plays.
        timing: PictureTiming = PictureTiming::Loop => "timing", "Animation", choice;
        /// Times its own speed (stretched: passes over the effect).
        play_speed: f32 = 1.0 => "playSpeed", "Animation speed", number(0.1, 10.0, 0.05, "x");
        /// Still, scrolling, zooming, or panning.
        movement: PictureMovement = PictureMovement::None => "movement", "Movement", choice;
        /// Trips across the prop per second, scrolling.
        move_speed: f32 = 0.25 => "moveSpeed", "Scroll speed", number(0.0, 10.0, 0.01);
        /// What scrolls off one side comes back on the other.
        wrap: bool = false => "wrap", "Wrap around", toggle;
        /// Moves it left (-) or right (+), as a share of the prop.
        x_offset: f32 = 0.0 => "xOffset", "Offset across", number(-200.0, 200.0, 1.0, "%");
        /// Moves it down (-) or up (+).
        y_offset: f32 = 0.0 => "yOffset", "Offset up", number(-200.0, 200.0, 1.0, "%");
        /// Its size, on top of the fit.
        scale: f32 = 100.0 => "scale", "Scale", number(1.0, 1000.0, 1.0, "%");
        /// Black lets the layers below show, for pictures with no clear parts.
        black_transparent: bool = false => "blackTransparent", "Black is transparent", toggle;
        /// Turns the picture.
        turn: PictureTurn = PictureTurn::None => "turn", "Turn", choice, more;
        /// Sharp-edged pixels instead of smoothed ones when it's resized.
        crisp: bool = false => "crisp", "Crisp pixels", toggle, more;
        /// How dark still counts as black.
        black_level: f32 = 0.0 => "blackLevel", "Black up to", number(0.0, 100.0, 0.5, "%"), more;
        /// The frame an animated picture starts on.
        start_frame: u32 = 1 => "startFrame", "Start on frame", int(1, 10000), more;
        /// Offsets in prop pixels instead of a share of the prop.
        pixel_offsets: bool = false => "pixelOffsets", "Offsets in pixels", toggle, more;
        /// Tints the picture with the first palette color.
        tint: bool = false => "tint", "Tint with the palette", toggle, more;
        /// Resized as an older xLights resized it, for a sequence imported from that version.
        resize: PictureResize = PictureResize::Own => "resize", "Resized", choice, more;
    }
}

impl ShaderParams {
    /// Its speed and lead-in as [`Self::sanitize`] would leave them. The renderer reads these
    /// (and the inputs, which it holds against the shader file itself) straight from the
    /// effect each frame, so that drawing a shader copies nothing.
    pub fn clamped_timing(&self) -> (f32, f32) {
        let clamped = |key: &str, value: f32, default: f32| {
            let mut value = value;
            if let Some(spec) = Self::SETTINGS.iter().find(|spec| spec.key == key) {
                crate::settings::SettingField::sanitize(&mut value, &spec.range, default);
            }
            value
        };
        (
            clamped("speed", self.speed, 1.0),
            clamped("leadIn", self.lead_in, 0.0),
        )
    }
}

/// The shader a new Shader effect draws: one of PixelFlow's own, so there is something to see
/// before a file is chosen (see `pf_shader::built_in`).
pub const DEFAULT_SHADER: &str = "pixelflow:aurora";

effect_params! {
    /// A shader file run over the prop's grid: a small program that works out each pixel's color
    /// from where it is and the time. Clear where the shader leaves a pixel clear.
    // The file is GLSL with a header naming its inputs (the Interactive Shader Format), run by
    // `pf_shader`; `pixelflow:<name>` is one of the shaders that come with PixelFlow, anything
    // else a file in the show's shaders folder. The inputs the file declares are the effect's
    // settings as much as the ones here, kept by name in `inputs` (see `crate::shader`).
    pub struct ShaderParams {
        /// The shader: `pixelflow:<name>` for one of PixelFlow's own, or a file in the show's shaders folder.
        file: String = DEFAULT_SHADER.to_string() => "file", "Shader", shader_file;
        /// What the shader's own inputs are set to, by name. One left out is as its file has it.
        inputs: ShaderInputs = ShaderInputs::default() => "inputs", "Inputs", shader_inputs;
        /// Times the shader's own pace: 0 holds it still, below 0 runs it backwards.
        speed: f32 = 1.0 => "speed", "Time speed", number(-10.0, 10.0, 0.05, "x");
        /// Seconds the shader is already into when the effect starts.
        lead_in: f32 = 0.0 => "leadIn", "Start ahead", number(0.0, 600.0, 0.05, "s"), more;
        /// xLights' Offset X, kept from an import. PixelFlow doesn't apply it.
        // What xLights does with its three settings below isn't known from any sequence seen
        // (all leave them at 0), so they are carried, not guessed at.
        offset_x: f32 = 0.0 => "offsetX", "xLights offset X (not applied)", number(-1000.0, 1000.0, 1.0), more;
        /// xLights' Offset Y, kept from an import. PixelFlow doesn't apply it.
        offset_y: f32 = 0.0 => "offsetY", "xLights offset Y (not applied)", number(-1000.0, 1000.0, 1.0), more;
        /// xLights' Zoom, kept from an import. PixelFlow doesn't apply it.
        zoom: f32 = 0.0 => "zoom", "xLights zoom (not applied)", number(-1000.0, 1000.0, 1.0), more;
    }
}

effect_params! {
    /// Sets the channels of the DMX fixtures it plays on directly, by number from the fixture's
    /// own first channel: what the color drawn on a fixture can't say (its strobe, a mode or
    /// macro, a moving head's position). The channels it doesn't name come from the color as
    /// usual. Draws no color itself.
    // Rows later in the sequence, and higher layers, win where two set one channel. Fades don't
    // scale the values: a fade would change a mode channel into another mode.
    pub struct DmxParams {
        /// The channels it sets, by number (1 is the fixture's first), each to 0-255.
        channels: DmxValues = DmxValues::default() => "channels", "Channels", dmx_channels;
    }
}

/// How a Moving Head effect moves the heads about where it points them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum HeadPattern {
    #[default]
    Still,
    /// Back and forth along a line, across by the width and up and down by the height.
    Sweep,
    Circle,
    Eight,
    /// Across and back, rising and falling as it goes.
    Wave,
    /// A smooth random path, each head its own.
    Wander,
}

choices!(HeadPattern {
    "still" => "Still",
    "sweep" => "Sweep",
    "circle" => "Circle",
    "eight" => "Figure eight",
    "wave" => "Wave",
    "wander" => "Wander",
});

/// Where a Moving Head effect's light gets its color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum HeadColor {
    /// The first palette color.
    #[default]
    First,
    /// Through the palette's colors over the effect.
    Wash,
    /// Each head the next palette color.
    PerHead,
    /// Whatever the layers below draw on the head: the effect only moves it.
    Drawn,
}

choices!(HeadColor {
    "first" => "First color",
    "wash" => "Through the colors",
    "perHead" => "A color per head",
    "drawn" => "From the layers below",
});

effect_params! {
    /// Points the moving heads it plays on, in degrees from Home, and moves them about there;
    /// on a group, the heads fan out across it in member order. Lights them in the palette's
    /// colors through their color channels or color wheel.
    // Worked out in the same pass as the DMX effect (pf-render's dmx.rs): a later row or higher
    // layer wins a channel both set. Each head's position at a moment comes from the settings
    // and that moment alone, so scrubbing and playing agree. Limits clamp every position. Fades
    // dim the light; they never move a head.
    #[derive(Copy)]
    pub struct MovingHeadParams {
        /// Turning round, in degrees from Home (+ to the right, seen from the street).
        pan: f32 = 0.0 => "pan", "Pan", number(-360.0, 360.0, 1.0, "°");
        /// Leaning, in degrees from Home (straight up; + toward the street).
        tilt: f32 = 0.0 => "tilt", "Tilt", number(-180.0, 180.0, 1.0, "°");
        /// How it moves about the pan and tilt.
        pattern: HeadPattern = HeadPattern::Still => "pattern", "Movement", choice;
        /// How far the movement goes across (pan), end to end.
        width: f32 = 90.0 => "width", "Width", number(0.0, 360.0, 1.0, "°");
        /// How far the movement goes up and down (tilt), end to end.
        height: f32 = 45.0 => "height", "Height", number(0.0, 180.0, 1.0, "°");
        /// Times round the movement each second.
        speed: f32 = 0.25 => "speed", "Speed", number(0.0, 10.0, 0.01, "per second");
        /// Pan between neighboring heads of a group, spread evenly about the middle.
        fan_pan: f32 = 0.0 => "fanPan", "Fan pan", number(-180.0, 180.0, 1.0, "°");
        /// Tilt between neighboring heads of a group.
        fan_tilt: f32 = 0.0 => "fanTilt", "Fan tilt", number(-90.0, 90.0, 1.0, "°");
        /// Each head of a group runs this far behind the one before: 0 moves them together.
        delay: f32 = 0.0 => "delay", "Delay per head", number(0.0, 5.0, 0.01, "s");
        /// Splits a group's heads into this many fans side by side that move alike.
        fans: u32 = 1 => "fans", "Fans", int(1, 16), more;
        /// The right half of each fan points and moves as a mirror image of the left.
        mirror: bool = false => "mirror", "Mirror", toggle, more;
        /// Where its light's color comes from.
        color: HeadColor = HeadColor::First => "color", "Color", choice;
        /// How bright its light is.
        dimmer: f32 = 100.0 => "dimmer", "Dimmer", number(0.0, 100.0, 1.0, "%");
        /// Flashes it this many times a second through its strobe channel (0: the shutter open).
        strobe: f32 = 0.0 => "strobe", "Strobe", number(0.0, 20.0, 0.1, "per second");
        /// Picks the paths Wander takes.
        seed: u32 = 1 => "seed", "Seed", int(0, 9999), more;
    }
}

/// How a Servo effect moves the servos about their position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ServoPattern {
    #[default]
    Still,
    /// Back and forth at a steady speed.
    Sweep,
    /// Back and forth, easing at each end.
    Wave,
    /// From one end to the other in even jumps, then back to the first.
    Steps,
}

choices!(ServoPattern {
    "still" => "Still",
    "sweep" => "Sweep",
    "wave" => "Wave",
    "steps" => "Steps",
});

effect_params! {
    /// Turns the servos it plays on to a position in degrees from Home, and moves them about it;
    /// on a group, or a fixture of several servos, they fan out in order.
    // Worked out in the same pass as the DMX effect (pf-render's dmx.rs), from the settings and
    // the moment alone; limits clamp every position.
    #[derive(Copy)]
    pub struct ServoParams {
        /// Where it turns to, in degrees from Home.
        position: f32 = 0.0 => "position", "Position", number(-180.0, 180.0, 1.0, "°");
        /// How it moves about the position.
        pattern: ServoPattern = ServoPattern::Still => "pattern", "Movement", choice;
        /// How far the movement goes, end to end.
        size: f32 = 90.0 => "size", "Size", number(0.0, 360.0, 1.0, "°");
        /// Times back and forth each second.
        speed: f32 = 0.5 => "speed", "Speed", number(0.0, 10.0, 0.01, "per second");
        /// Positions Steps jumps between.
        steps: u32 = 4 => "steps", "Steps", int(2, 32), more;
        /// Between neighboring servos, spread evenly about the middle.
        fan: f32 = 0.0 => "fan", "Fan", number(-180.0, 180.0, 1.0, "°");
        /// Each servo runs this far behind the one before: 0 moves them together.
        delay: f32 = 0.0 => "delay", "Delay per servo", number(0.0, 5.0, 0.01, "s");
        /// Only this servo of each fixture (0: every one).
        servo: u32 = 0 => "servo", "Which servo", int(0, 64), more;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_settings_read_and_write_with_defaults() {
        let params: EffectParams = serde_json::from_str(r#"{ "kind": "faces", "face": "Singer" }"#).unwrap();
        let EffectParams::Faces(faces) = &params else {
            panic!("faces")
        };
        assert_eq!(faces.face, "Singer");
        assert_eq!(
            (faces.timing_track, faces.eyes, faces.colors, faces.outline),
            (None, FaceEyes::Auto, FaceColorSource::Face, false)
        );
        let json = serde_json::to_value(&params).unwrap();
        assert_eq!(json["timingTrack"], serde_json::Value::Null);
        assert_eq!(json["eyes"], "auto");
        assert_eq!(json["colors"], "face");
    }

    #[test]
    fn params_are_tagged_by_kind_and_missing_settings_take_defaults() {
        let params: EffectParams = serde_json::from_str(r#"{ "kind": "chase", "bands": 3 }"#).unwrap();
        assert_eq!(
            params,
            EffectParams::Chase(ChaseParams {
                bands: 3,
                ..ChaseParams::default()
            })
        );
        assert_eq!(params.kind(), EffectKind::Chase);
        let off: EffectParams = serde_json::from_str(r#"{ "kind": "off" }"#).unwrap();
        assert_eq!(off.kind(), EffectKind::Off);
        let json = serde_json::to_value(EffectParams::default_for(EffectKind::ColorWash)).unwrap();
        assert_eq!(json["kind"], "colorWash");
        assert_eq!(json["gradient"], "none");
    }

    #[test]
    fn every_kind_has_defaults_that_round_trip() {
        for kind in EffectKind::ALL {
            let params = EffectParams::default_for(kind);
            assert_eq!(params.kind(), kind);
            let text = serde_json::to_string(&params).unwrap();
            assert_eq!(
                serde_json::from_str::<EffectParams>(&text).unwrap(),
                params,
                "{text}"
            );
            assert!(!kind.label().is_empty());
        }
    }

    #[test]
    fn curves_take_the_place_of_their_settings_as_the_effect_plays() {
        let mut e = Effect::new(EffectKind::Chase, 1000, 3000);
        assert!(matches!(e.at(1500), Cow::Borrowed(_)), "no curves, no copy");
        e.curves.insert("speed".into(), Curve::ramp(0.0, 10.0));
        e.curves.insert("bands".into(), Curve::ramp(1.0, 4.0));
        e.curves.insert("sparkles".into(), Curve::ramp(0.0, 300.0));
        let now = e.at(1500);
        let EffectParams::Chase(p) = &now.params else {
            unreachable!()
        };
        assert_eq!((p.speed, p.bands), (2.5, 2), "a whole-number setting is rounded");
        assert_eq!(now.sparkles, 75);
        assert!(now.curves.is_empty());
        assert_eq!(e.at(2999).sparkles, 200, "kept to the most sparkles");
        assert_eq!(e.progress(0), 0.0);
        assert_eq!(e.progress(5000), 1.0);
        // Curves only fit number settings.
        assert!(Effect::curve_range(EffectKind::Chase, "speed").is_some());
        assert_eq!(Effect::curve_range(EffectKind::Chase, "direction"), None);
        assert_eq!(Effect::curve_range(EffectKind::Faces, "face"), None);
        assert!(Effect::curve_range(EffectKind::Off, "blur").is_some_and(|r| r.whole && r.max == 14.0));
        let mut params = EffectParams::default_for(EffectKind::Spiral);
        assert!(params.set_number("twist", -3.5));
        assert_eq!(params.number("twist"), Some(-3.5));
        assert_eq!(params.number("count"), Some(3.0));
        assert_eq!(params.number("direction"), None);
        assert!(!params.set_number("direction", 1.0));
        assert!(!params.set_number("nothing", 1.0));
    }

    #[test]
    fn music_sparkles_and_curves_follow_the_peak() {
        let mut e = Effect::new(EffectKind::Twinkle, 0, 1000);
        e.sparkles = 100;
        e.music_sparkles = true;
        let peak = |frame: u64| if frame < 4 { 0.25 } else { 0.999 };
        let inputs = CurveInputs {
            peak: Some(&peak),
            frame_ms: 25,
            tracks: &[],
        };
        assert_eq!(
            e.at_with(50, &inputs).sparkles,
            25,
            "a quarter as loud, a quarter as many"
        );
        assert_eq!(e.at_with(100, &inputs).sparkles, 99, "rounded down, as xLights");
        assert_eq!(e.at(50).sparkles, 100, "without the music, the steady count");
        e.curves
            .insert("density".into(), Curve::music(0.0, 1.0, 0.0, false));
        let EffectParams::Twinkle(p) = &e.at_with(50, &inputs).params else {
            unreachable!()
        };
        assert_eq!(p.density, 0.25);
        let json = serde_json::to_value(&e).unwrap();
        assert_eq!(json["musicSparkles"], true);
        assert!(serde_json::to_value(Effect::new(EffectKind::On, 0, 1)).unwrap()["musicSparkles"].is_null());
    }

    #[test]
    fn color_adjustments_are_left_out_when_neutral_and_kept_in_range() {
        let plain = Effect::new(EffectKind::On, 0, 1000);
        assert_eq!(
            (
                plain.hue_adjust,
                plain.saturation_adjust,
                plain.value_adjust,
                plain.brightness,
                plain.contrast
            ),
            (0.0, 0.0, 0.0, 1.0, 0.0)
        );
        let json = serde_json::to_value(&plain).unwrap();
        for key in [
            "hueAdjust",
            "saturationAdjust",
            "valueAdjust",
            "brightness",
            "contrast",
        ] {
            assert!(json[key].is_null(), "{key} is left out of the file");
        }
        // An effect written before them reads back neutral.
        let read: Effect = serde_json::from_value(json).unwrap();
        assert_eq!(read, plain);
        let mut e = plain.clone();
        (e.hue_adjust, e.brightness, e.contrast) = (-0.25, 2.5, 0.13);
        let json = serde_json::to_value(&e).unwrap();
        assert_eq!(json["hueAdjust"], -0.25);
        assert_eq!(json["brightness"], 2.5);
        assert!(json["valueAdjust"].is_null());
        assert_eq!(serde_json::from_value::<Effect>(json).unwrap(), e);
        assert_eq!(e.setting_problem(), None);
        // Out of range: said plainly, and pulled back in when a file opens.
        (e.hue_adjust, e.brightness, e.value_adjust) = (3.0, 9.0, f32::NAN);
        assert_eq!(
            e.setting_problem().as_deref(),
            Some("Hue shift is 3; use -1 to 1")
        );
        e.sanitize();
        assert_eq!(
            (e.hue_adjust, e.brightness, e.value_adjust),
            (1.0, crate::MAX_BRIGHTNESS, 0.0)
        );
        assert_eq!(e.setting_problem(), None);
    }

    #[test]
    fn color_adjustments_can_change_over_the_effect_all_but_contrast() {
        let mut e = Effect::new(EffectKind::On, 1000, 3000);
        e.curves.insert("hueAdjust".into(), Curve::ramp(-1.0, 1.0));
        e.curves.insert("saturationAdjust".into(), Curve::ramp(0.0, -1.0));
        e.curves.insert("valueAdjust".into(), Curve::ramp(0.5, 0.0));
        e.curves.insert("brightness".into(), Curve::ramp(1.0, 3.0));
        assert_eq!(e.setting_problem(), None);
        let now = e.at(1500);
        assert_eq!(
            (
                now.hue_adjust,
                now.saturation_adjust,
                now.value_adjust,
                now.brightness
            ),
            (-0.5, -0.25, 0.375, 1.5)
        );
        e.sanitize();
        assert_eq!(e.curves.len(), 4, "curves on the adjustments are kept");
        e.curves.insert("contrast".into(), Curve::ramp(0.0, 1.0));
        assert!(
            e.setting_problem()
                .is_some_and(|p| p.contains("'contrast' can't change over the effect"))
        );
        e.sanitize();
        assert!(!e.curves.contains_key("contrast"));
        assert_eq!(
            Effect::curve_range(EffectKind::Off, "brightness"),
            Some(CurveRange {
                min: 0.0,
                max: crate::MAX_BRIGHTNESS,
                whole: false
            })
        );
        // A curve past the range says which setting.
        e.curves.insert("brightness".into(), Curve::ramp(1.0, 30.0));
        assert!(
            e.setting_problem()
                .is_some_and(|p| p.starts_with("Brightness's curve"))
        );
    }

    #[test]
    fn no_kinds_setting_shares_a_key_with_a_setting_every_effect_has() {
        // A curve finds its setting by key alone, so the two kinds of key must not collide.
        let shared = [
            "sparkles",
            "blur",
            "hueAdjust",
            "saturationAdjust",
            "valueAdjust",
            "brightness",
            "contrast",
        ];
        for kind in EffectKind::ALL {
            for spec in kind.settings() {
                assert!(
                    !shared.contains(&spec.key),
                    "{kind:?} has a '{}' setting",
                    spec.key
                );
            }
        }
    }

    #[test]
    fn unknown_kinds_are_rejected() {
        let err = serde_json::from_str::<EffectParams>(r#"{ "kind": "lasers" }"#).unwrap_err();
        assert!(err.to_string().contains("lasers"), "{err}");
    }

    #[test]
    fn effect_timing_helpers() {
        let a = Effect::new(EffectKind::On, 100, 200);
        assert!(a.is_active_at(100) && a.is_active_at(199) && !a.is_active_at(200));
        assert!(a.overlaps(&Effect::new(EffectKind::On, 150, 250)));
        assert!(!a.overlaps(&Effect::new(EffectKind::On, 200, 250)));
        assert_eq!(a.duration_ms(), 100);
        assert_eq!(Effect::new(EffectKind::On, 300, 200).duration_ms(), 0);
    }
}
