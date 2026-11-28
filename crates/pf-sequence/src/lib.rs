//! PixelFlow sequence documents.
//!
//! A sequence (`*.pfseq.json`) is its own file, separate from the show: timed effects placed on
//! rows that target the show's props and groups by id, plus timing tracks (beats, bars, lyrics)
//! to line effects up with the music. Pure data: JSON conversion with schema migrations, size
//! limits, and validation; rendering lives in `pf-render`.

mod curve;
mod dmx;
mod document;
mod effect;
mod ids;
mod io;
mod limits;
mod settings;
mod shader;
mod timing;
mod validate;

pub use curve::{
    Curve, CurveInputs, CurveShape, CurveTime, MAX_CURVE_CYCLES, MAX_CURVE_FADE, MAX_CURVE_POINTS,
    MIN_CURVE_CYCLES,
};
pub use dmx::{DmxValues, MAX_DMX_EFFECT_CHANNEL, dmx_value};
pub use document::{
    CURRENT_SCHEMA_VERSION, Layer, Mark, MusicLevelSource, Row, RowBlending, Sequence, Target, TimingKind,
    TimingTrack,
};
pub use effect::{
    Axis, BarsMotion, BarsParams, Blend, ButterflyColors, ButterflyParams, ChaseOrder, ChaseParams,
    CirclesLook, CirclesParams, ColorShiftParams, ColorWashParams, CurveRange, DEFAULT_SHADER,
    DancerBackground, DancerCharacter, DancerMove, DancerParams, DancerSpeed, Direction, DmxParams, Effect,
    EffectKind, EffectParams, FaceColorSource, FaceEyes, FacesParams, FadeDirection, FadeParams, FanParams,
    FillDirection, FillParams, FireLocation, FireParams, FireStyle, FireworksColors, FireworksParams,
    GarlandShape, GarlandsDirection, GarlandsParams, Gradient, HeadColor, HeadPattern, HitColor, ImpactDecay,
    ImpactParams, LeavesParams, LeavesWind, LifeParams, LifeRules, LightningParams, LinesParams,
    MeteorDirection, MeteorsParams, MorphParams, MovingHeadParams, OffParams, OnParams, Palette, PictureFit,
    PictureMovement, PictureParams, PictureResize, PictureTiming, PictureTurn, PinwheelParams,
    PinwheelShading, PinwheelStyle, PlasmaColors, PlasmaParams, PulseParams, PulseShape, PulseSource,
    RippleParams, ServoParams, ServoPattern, ShaderParams, ShapeObject, ShapeParams, ShiftEase,
    ShimmerParams, ShockwaveParams, SingMode, SingParams, SnowflakeShape, SnowflakesMotion, SnowflakesParams,
    SpiralParams, StrobeParams, Sweep, TendrilMovement, TendrilParams, TextCountdown, TextMovement,
    TextOrientation, TextParams, TwinkleParams, VuMeterParams, VuMeterShape, VuMeterType, WaveParams,
    WipeMode, WipeParams,
};
pub use ids::{EffectId, RowId, TimingTrackId};
pub use io::{SequenceError, check_sequence, sequence_from_json, sequence_to_json};
pub use limits::{
    MAX_BLUR, MAX_BRIGHTNESS, MAX_DURATION_MS, MAX_EFFECTS, MAX_FRAME_MS, MAX_LAYERS_PER_ROW, MAX_MARKS,
    MAX_PALETTE_COLORS, MAX_ROWS, MAX_SEQUENCE_BYTES, MAX_SPARKLES, MAX_TEXT_LEN, MAX_TIMING_TRACKS,
    MIN_FRAME_MS, limit_problems,
};
pub use pf_model::Rgb;
pub use settings::{
    ChoiceOption, EffectInfo, SettingInfo, SettingRange, SettingSpec, SettingValue, effect_catalog,
};
pub use shader::{
    MAX_SHADER_INPUT_NAME, MAX_SHADER_INPUTS, MAX_SHADER_NUMBER, ShaderInputs, ShaderValue,
    is_shader_input_name,
};
pub use timing::{
    MAX_TIMING_FILE_BYTES, MIN_MARK_INTERVAL_MS, TidyReport, audacity_labels, check_mark, every_nth_mark,
    fixed_marks, lyric_lines, marks_overlap, parse_audacity_labels, split_words, spread_phrases, tidy_marks,
};
pub use validate::{SequenceIssue, format_ms, validate_sequence};
