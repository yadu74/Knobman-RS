//! Parameter system: typed key/value maps + a static descriptor registry.
//! Keys match the .knob file format so load/save is a direct mapping.

use crate::col::Col;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq)]
pub enum ParamValue {
    I(i32),
    F(f64),
    S(String),
    C(Col),
}

impl ParamValue {
    pub fn as_f(&self) -> f64 {
        match self {
            ParamValue::F(v) => *v,
            ParamValue::I(v) => *v as f64,
            _ => 0.0,
        }
    }
    pub fn as_i(&self) -> i32 {
        match self {
            ParamValue::I(v) => *v,
            ParamValue::F(v) => *v as i32,
            _ => 0,
        }
    }
    pub fn as_s(&self) -> String {
        match self {
            ParamValue::S(v) => v.clone(),
            _ => String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Check, // 0/1 checkbox
    Int,   // integer spin
    Val,   // float slider/spin
    Sel,   // enum selector
    Text,  // string
    Color, // rgb color
    Anim,  // 0=off 1=linear 2..9=curve1..8
    File,  // file path string
}

#[derive(Clone, Debug)]
pub struct ParamDef {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub def: ParamValue,
    pub min: f64,
    pub max: f64,
    pub group: &'static str,
    /// bitmask of primitive types this applies to (bit n = type n); 0xFFFF = all
    pub types: u16,
    pub opts: &'static [&'static str],
}

const fn i(key: &'static str, label: &'static str, def: i32, min: f64, max: f64, group: &'static str, types: u16) -> ParamDef {
    ParamDef { key, label, kind: Kind::Int, def: ParamValue::I(def), min, max, group, types, opts: &[] }
}
const fn v(key: &'static str, label: &'static str, def: f64, min: f64, max: f64, group: &'static str, types: u16) -> ParamDef {
    ParamDef { key, label, kind: Kind::Val, def: ParamValue::F(def), min, max, group, types, opts: &[] }
}
const fn c(key: &'static str, label: &'static str, def: i32, group: &'static str, types: u16) -> ParamDef {
    ParamDef { key, label, kind: Kind::Check, def: ParamValue::I(def), min: 0.0, max: 1.0, group, types, opts: &[] }
}
const fn s(key: &'static str, label: &'static str, def: i32, group: &'static str, types: u16, opts: &'static [&'static str]) -> ParamDef {
    ParamDef { key, label, kind: Kind::Sel, def: ParamValue::I(def), min: 0.0, max: 0.0, group, types, opts }
}
const fn t(key: &'static str, label: &'static str, _def: &'static str, group: &'static str, types: u16) -> ParamDef {
    ParamDef { key, label, kind: Kind::Text, def: ParamValue::S(String::new()), min: 0.0, max: 0.0, group, types, opts: &[] }
}

pub const PRIM_TYPES: &[&str] = &[
    "None", "Image", "Circle", "CircleFill", "MetalCircle", "WaveCircle", "Sphere", "Rect",
    "RectFill", "Triangle", "Line", "RadiateLine", "H-Lines", "V-Lines", "Text", "Shape",
];

const ALL: u16 = 0xFFFF;
const fn ty(bits: &[u16]) -> u16 {
    let mut m = 0u16;
    let mut i = 0;
    while i < bits.len() {
        m |= 1 << bits[i];
        i += 1;
    }
    m
}

pub const PRIM_DEFS: &[ParamDef] = &[
    s("Type", "Primitive", 0, "Primitive", ALL, PRIM_TYPES),
    ParamDef { key: "Color", label: "Color", kind: Kind::Color, def: ParamValue::C(Col::rgb(255, 0, 0)), min: 0.0, max: 0.0, group: "Primitive", types: ALL & !1, opts: &[] },
    v("PrimAspect", "Aspect", 0.0, -99.0, 99.0, "Shape", ty(&[2, 3, 4, 5, 6, 7, 8, 11, 12, 13])),
    v("PrimRound", "Round", 0.0, 0.0, 100.0, "Shape", ty(&[7, 8])),
    v("PrimWidth", "Width", 10.0, 0.0, 100.0, "Shape", ty(&[2, 5, 7, 9, 10, 11, 12, 13, 15])),
    v("PrimLength", "Length", 50.0, 0.0, 100.0, "Shape", ty(&[9, 10, 11, 12, 13])),
    v("PrimStep", "Step", 20.0, 0.0, 100.0, "Shape", ty(&[12, 13])),
    v("PrimAngleStep", "AngleStep", 45.0, 1.0, 180.0, "Shape", ty(&[5, 11])),
    v("PrimDiffuse", "Diffuse", 0.0, 0.0, 100.0, "Shape", ty(&[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 15])),
    v("PrimSpecular", "Specular", 0.0, 0.0, 100.0, "Lighting", ty(&[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 15])),
    v("PrimEmboss", "Emboss", 0.0, -100.0, 100.0, "Lighting", ty(&[3, 4, 6, 8])),
    v("PrimEmbossDiffuse", "EmbossDiffuse", 0.0, 0.0, 100.0, "Lighting", ty(&[3, 4, 6, 8])),
    v("PrimAmbient", "Ambient", 50.0, 0.0, 100.0, "Lighting", ty(&[4, 6])),
    v("PrimLightDir", "LightDir", -50.0, -180.0, 180.0, "Lighting", ty(&[6])),
    v("PrimSpecWidth", "SpecWidth", 50.0, 0.0, 100.0, "Lighting", ty(&[4, 6])),
    ParamDef { key: "PrimTextureFile", label: "Texture", kind: Kind::Text, def: ParamValue::S(String::new()), min: 0.0, max: 0.0, group: "Texture", types: ty(&[3, 4, 5, 6, 8, 9, 15]), opts: &[] },
    v("PrimTexture", "TextureDepth", 0.0, 0.0, 100.0, "Texture", ty(&[3, 4, 5, 6, 8, 9, 15])),
    v("PrimTexZoom", "TextureZoom", 100.0, 1.0, 400.0, "Texture", ty(&[3, 4, 5, 6, 8, 9, 15])),
    ParamDef { key: "PrimFile", label: "ImageFile", kind: Kind::File, def: ParamValue::S(String::new()), min: 0.0, max: 0.0, group: "Image", types: ty(&[1]), opts: &[] },
    s("Transparent", "Transparent", 0, "Image", ty(&[1]), &["Alpha", "Opaque", "ColorKey"]),
    i("IntelliAlpha", "IntelliAlpha", 0, 0.0, 100.0, "Image", ty(&[1])),
    c("AutoFit", "AutoFit", 1, "Image", ty(&[1])),
    i("PrimFrames", "Frames", 1, 1.0, 1000.0, "Image", ty(&[1])),
    s("PrimAlign", "FrameAlign", 0, "Image", ty(&[1]), &["Vertical", "Horizontal", "Files"]),
    ParamDef { key: "PrimText", label: "Text", kind: Kind::Text, def: ParamValue::S(String::new()), min: 0.0, max: 0.0, group: "Text", types: ty(&[14]), opts: &[] },
    ParamDef { key: "PrimFont", label: "Font", kind: Kind::Text, def: ParamValue::S(String::new()), min: 0.0, max: 0.0, group: "Text", types: ty(&[14]), opts: &[] },
    v("PrimSize", "FontSize", 50.0, 1.0, 200.0, "Text", ty(&[14])),
    c("PrimBold", "Bold", 0, "Text", ty(&[14])),
    c("PrimItalic", "Italic", 0, "Text", ty(&[14])),
    s("PrimTextAlign", "Align", 0, "Text", ty(&[14]), &["Center", "Left", "Right"]),
    ParamDef { key: "PrimShape", label: "Shape", kind: Kind::Text, def: ParamValue::S(String::new()), min: 0.0, max: 0.0, group: "Shape", types: ty(&[15]), opts: &[] },
    c("PrimFill", "Fill", 1, "Shape", ty(&[15])),
];

const ANIM_OPTS: &[&str] = &["Off", "Linear", "Curve1", "Curve2", "Curve3", "Curve4", "Curve5", "Curve6", "Curve7", "Curve8"];
const fn a(key: &'static str, label: &'static str, group: &'static str) -> ParamDef {
    ParamDef { key, label, kind: Kind::Anim, def: ParamValue::I(0), min: 0.0, max: 9.0, group, types: ALL, opts: ANIM_OPTS }
}

pub const EFF_DEFS: &[ParamDef] = &[
    c("Antialias", "Antialias", 1, "General", ALL),
    c("Unfold", "Unfold", 0, "General", ALL),
    i("AnimStep", "AnimStep", 0, 0.0, 1000.0, "General", ALL),
    // Transform
    c("ZoomXYSepa", "ZoomXYSepa", 0, "Transform", ALL),
    v("Zoom1", "ZoomX from", 100.0, 0.0, 400.0, "Transform", ALL),
    v("Zoom2", "ZoomX to", 100.0, 0.0, 400.0, "Transform", ALL),
    a("ZoomXAnim", "ZoomX anim", "Transform"),
    v("ZoomY1", "ZoomY from", 100.0, 0.0, 400.0, "Transform", ALL),
    v("ZoomY2", "ZoomY to", 100.0, 0.0, 400.0, "Transform", ALL),
    a("ZoomYAnim", "ZoomY anim", "Transform"),
    v("LayerOffsetX1", "OffsetX from", 0.0, -200.0, 200.0, "Transform", ALL),
    v("LayerOffsetX2", "OffsetX to", 0.0, -200.0, 200.0, "Transform", ALL),
    a("OffXAnim", "OffsetX anim", "Transform"),
    v("LayerOffsetY1", "OffsetY from", 0.0, -200.0, 200.0, "Transform", ALL),
    v("LayerOffsetY2", "OffsetY to", 0.0, -200.0, 200.0, "Transform", ALL),
    a("OffYAnim", "OffsetY anim", "Transform"),
    c("KeepDir", "KeepDir", 0, "Transform", ALL),
    v("RotCenterX1", "CenterX", 0.0, -100.0, 100.0, "Transform", ALL),
    v("RotCenterY1", "CenterY", 0.0, -100.0, 100.0, "Transform", ALL),
    v("Angle1", "Angle from", 0.0, -3600.0, 3600.0, "Transform", ALL),
    v("Angle2", "Angle to", 0.0, -3600.0, 3600.0, "Transform", ALL),
    a("AngleAnim", "Angle anim", "Transform"),
    // Color
    v("Alpha1", "Alpha from", 100.0, 0.0, 100.0, "Color", ALL),
    v("Alpha2", "Alpha to", 100.0, 0.0, 100.0, "Color", ALL),
    a("AlphaAnim", "Alpha anim", "Color"),
    v("Brightness1", "Bright from", 0.0, -100.0, 100.0, "Color", ALL),
    v("Brightness2", "Bright to", 0.0, -100.0, 100.0, "Color", ALL),
    a("BrightAnim", "Bright anim", "Color"),
    v("Contrast1", "Contrast from", 0.0, -100.0, 100.0, "Color", ALL),
    v("Contrast2", "Contrast to", 0.0, -100.0, 100.0, "Color", ALL),
    a("ContrastAnim", "Contrast anim", "Color"),
    v("Saturation1", "Saturation from", 0.0, -100.0, 100.0, "Color", ALL),
    v("Saturation2", "Saturation to", 0.0, -100.0, 100.0, "Color", ALL),
    a("SaturationAnim", "Saturation anim", "Color"),
    v("Hue1", "Hue from", 0.0, -180.0, 180.0, "Color", ALL),
    v("Hue2", "Hue to", 0.0, -180.0, 180.0, "Color", ALL),
    a("HueAnim", "Hue anim", "Color"),
    // Mask 1
    c("UseMask", "Enable", 0, "Mask", ALL),
    s("MaskType", "Type", 0, "Mask", ALL, &["Radial", "Circle", "Horizontal", "Vertical"]),
    v("MaskGradation", "Gradation", 0.0, 0.0, 100.0, "Mask", ALL),
    s("MaskGradDir", "GradDir", 0, "Mask", ALL, &["OneWay", "Both"]),
    v("MaskStart1", "Start from", -140.0, -360.0, 360.0, "Mask", ALL),
    v("MaskStart2", "Start to", -140.0, -360.0, 360.0, "Mask", ALL),
    a("Mask1StartAnim", "Start anim", "Mask"),
    v("MaskStop1", "Stop from", 140.0, -360.0, 360.0, "Mask", ALL),
    v("MaskStop2", "Stop to", 140.0, -360.0, 360.0, "Mask", ALL),
    a("Mask1StopAnim", "Stop anim", "Mask"),
    // Mask 2
    c("UseMask2", "Enable", 0, "Mask", ALL),
    s("Mask2Operation", "Operation", 0, "Mask", ALL, &["AND", "OR"]),
    s("Mask2Type", "Type", 0, "Mask", ALL, &["Radial", "Circle", "Horizontal", "Vertical"]),
    v("Mask2Gradation", "Gradation", 0.0, 0.0, 100.0, "Mask", ALL),
    s("Mask2GradDir", "GradDir", 0, "Mask", ALL, &["OneWay", "Both"]),
    v("Mask2Start1", "Start from", -140.0, -360.0, 360.0, "Mask", ALL),
    v("Mask2Start2", "Start to", -140.0, -360.0, 360.0, "Mask", ALL),
    a("Mask2StartAnim", "Start anim", "Mask"),
    v("Mask2Stop1", "Stop from", 140.0, -360.0, 360.0, "Mask", ALL),
    v("Mask2Stop2", "Stop to", 140.0, -360.0, 360.0, "Mask", ALL),
    a("Mask2StopAnim", "Stop anim", "Mask"),
    // Frame mask
    s("UseFMask", "Enable", 0, "Mask", ALL, &["Off", "Range", "Maskbits"]),
    v("FMaskStart", "Start", 0.0, 0.0, 100.0, "Mask", ALL),
    v("FMaskStop", "Stop", 100.0, 0.0, 100.0, "Mask", ALL),
    ParamDef { key: "FMaskBits", label: "Bits", kind: Kind::Text, def: ParamValue::S(String::new()), min: 0.0, max: 0.0, group: "Mask", types: ALL, opts: &[] },
    // Lighting
    v("LightDir", "LightDir from", -45.0, -180.0, 180.0, "Lighting", ALL),
    v("LightDir2", "LightDir to", -45.0, -180.0, 180.0, "Lighting", ALL),
    a("SLightDirAnim", "LightDir anim", "Lighting"),
    v("Lighting", "Density from", 0.0, -100.0, 100.0, "Lighting", ALL),
    v("Lighting2", "Density to", 0.0, -100.0, 100.0, "Lighting", ALL),
    a("SDensityAnim", "Density anim", "Lighting"),
    // Drop shadow
    c("LightDirDEn", "SeparateDir", 0, "Drop Shadow", ALL),
    v("LightDirD", "LightDir from", -45.0, -180.0, 180.0, "Drop Shadow", ALL),
    v("LightDirD2", "LightDir to", -45.0, -180.0, 180.0, "Drop Shadow", ALL),
    a("DLightDirAnim", "LightDir anim", "Drop Shadow"),
    v("ShadowOffset1", "Offset from", 5.0, 0.0, 100.0, "Drop Shadow", ALL),
    v("ShadowOffset2", "Offset to", 5.0, 0.0, 100.0, "Drop Shadow", ALL),
    a("DOffsetAnim", "Offset anim", "Drop Shadow"),
    v("ShadowDensity1", "Density from", 0.0, -100.0, 100.0, "Drop Shadow", ALL),
    v("ShadowDensity2", "Density to", 0.0, -100.0, 100.0, "Drop Shadow", ALL),
    a("DDensityAnim", "Density anim", "Drop Shadow"),
    v("ShadowDiffuse1", "Diffuse from", 20.0, 0.0, 100.0, "Drop Shadow", ALL),
    v("ShadowDiffuse2", "Diffuse to", 20.0, 0.0, 100.0, "Drop Shadow", ALL),
    a("DDiffuseAnim", "Diffuse anim", "Drop Shadow"),
    s("ShadowType", "Type", 0, "Drop Shadow", ALL, &["Solid", "Gradate"]),
    v("ShadowGradate", "Gradate", 100.0, 0.0, 100.0, "Drop Shadow", ALL),
    // Inner shadow
    c("LightDirIEn", "SeparateDir", 0, "Inner Shadow", ALL),
    v("LightDirI", "LightDir from", -45.0, -180.0, 180.0, "Inner Shadow", ALL),
    v("LightDirI2", "LightDir to", -45.0, -180.0, 180.0, "Inner Shadow", ALL),
    a("ILightDirAnim", "LightDir anim", "Inner Shadow"),
    v("IShadowOffset1", "Offset from", 5.0, 0.0, 100.0, "Inner Shadow", ALL),
    v("IShadowOffset2", "Offset to", 5.0, 0.0, 100.0, "Inner Shadow", ALL),
    a("IOffsetAnim", "Offset anim", "Inner Shadow"),
    v("IShadowDensity1", "Density from", 0.0, -100.0, 100.0, "Inner Shadow", ALL),
    v("IShadowDensity2", "Density to", 0.0, -100.0, 100.0, "Inner Shadow", ALL),
    a("IDensityAnim", "Density anim", "Inner Shadow"),
    v("IShadowDiffuse1", "Diffuse from", 20.0, 0.0, 100.0, "Inner Shadow", ALL),
    v("IShadowDiffuse2", "Diffuse to", 20.0, 0.0, 100.0, "Inner Shadow", ALL),
    a("IDiffuseAnim", "Diffuse anim", "Inner Shadow"),
    // Highlight (emboss edge light)
    c("LightDirEEn", "SeparateDir", 0, "Highlight", ALL),
    v("LightDirE", "LightDir from", -45.0, -180.0, 180.0, "Highlight", ALL),
    v("LightDirE2", "LightDir to", -45.0, -180.0, 180.0, "Highlight", ALL),
    a("ELightDirAnim", "LightDir anim", "Highlight"),
    v("HilightOffset1", "Offset from", 20.0, 0.0, 100.0, "Highlight", ALL),
    v("HilightOffset2", "Offset to", 20.0, 0.0, 100.0, "Highlight", ALL),
    a("EOffsetAnim", "Offset anim", "Highlight"),
    v("HilightDensity1", "Density from", 0.0, -100.0, 100.0, "Highlight", ALL),
    v("HilightDensity2", "Density to", 0.0, -100.0, 100.0, "Highlight", ALL),
    a("EDensityAnim", "Density anim", "Highlight"),
];

/// (runtime anim key, file from, file to, file animate flag, file curve index)
pub const EFF_ANIM_TABLE: &[(&str, &str, &str, &str, &str)] = &[
    ("ZoomXAnim", "Zoom1", "Zoom2", "AnimateZoom", "ZoomCurve"),
    ("ZoomYAnim", "ZoomY1", "ZoomY2", "AnimateZoomY", "ZoomYCurve"),
    ("OffXAnim", "LayerOffsetX1", "LayerOffsetX2", "AnimateLayerOffsetX", "LayerOffsetXCurve"),
    ("OffYAnim", "LayerOffsetY1", "LayerOffsetY2", "AnimateLayerOffsetY", "LayerOffsetYCurve"),
    ("AngleAnim", "Angle1", "Angle2", "AnimateAngle", "AngleCurve"),
    ("AlphaAnim", "Alpha1", "Alpha2", "AnimateAlpha", "AlphaCurve"),
    ("BrightAnim", "Brightness1", "Brightness2", "AnimateBrightness", "BrightnessCurve"),
    ("ContrastAnim", "Contrast1", "Contrast2", "AnimateContrast", "ContrastCurve"),
    ("SaturationAnim", "Saturation1", "Saturation2", "AnimateSaturation", "SaturationCurve"),
    ("HueAnim", "Hue1", "Hue2", "AnimateHue", "HueCurve"),
    ("Mask1StartAnim", "MaskStart1", "MaskStart2", "AnimateMaskStart", "MaskStartCurve"),
    ("Mask1StopAnim", "MaskStop1", "MaskStop2", "AnimateMaskStop", "MaskStopCurve"),
    ("Mask2StartAnim", "Mask2Start1", "Mask2Start2", "AnimateMask2Start", "Mask2StartCurve"),
    ("Mask2StopAnim", "Mask2Stop1", "Mask2Stop2", "AnimateMask2Stop", "Mask2StopCurve"),
    ("SLightDirAnim", "LightDir", "LightDir2", "AnimateLightDir", "LightDirCurve"),
    ("SDensityAnim", "Lighting", "Lighting2", "AnimateLighting", "LightingCurve"),
    ("DLightDirAnim", "LightDirD", "LightDirD2", "AnimateLightDirD", "LightDirDCurve"),
    ("DOffsetAnim", "ShadowOffset1", "ShadowOffset2", "AnimateShadowOffset", "ShadowOffsetCurve"),
    ("DDensityAnim", "ShadowDensity1", "ShadowDensity2", "AnimateShadowDensity", "ShadowDensityCurve"),
    ("DDiffuseAnim", "ShadowDiffuse1", "ShadowDiffuse2", "AnimateShadowDiffuse", "ShadowDiffuseCurve"),
    ("ILightDirAnim", "LightDirI", "LightDirI2", "AnimateLightDirI", "LightDirICurve"),
    ("IOffsetAnim", "IShadowOffset1", "IShadowOffset2", "AnimateIShadowOffset", "IShadowOffsetCurve"),
    ("IDensityAnim", "IShadowDensity1", "IShadowDensity2", "AnimateIShadowDensity", "IShadowDensityCurve"),
    ("IDiffuseAnim", "IShadowDiffuse1", "IShadowDiffuse2", "AnimateIShadowDiffuse", "IShadowDiffuseCurve"),
    ("ELightDirAnim", "LightDirE", "LightDirE2", "AnimateLightDirE", "LightDirECurve"),
    ("EOffsetAnim", "HilightOffset1", "HilightOffset2", "AnimateHilightOffset", "HilightOffsetCurve"),
    ("EDensityAnim", "HilightDensity1", "HilightDensity2", "AnimateHilightDensity", "HilightDensityCurve"),
];

pub const EFF_GROUPS: &[&str] = &[
    "General", "Transform", "Color", "Mask", "Lighting",
    "Drop Shadow", "Inner Shadow", "Highlight",
];

/// Sub-sections inside a group, mirroring the original EffPanel layout.
pub fn eff_sub(group: &str, key: &str) -> Option<&'static str> {
    match group {
        "Transform" => Some(match key {
            "ZoomXYSepa" | "Zoom1" | "Zoom2" | "ZoomXAnim" | "ZoomY1" | "ZoomY2" | "ZoomYAnim" => "Zoom",
            "LayerOffsetX1" | "LayerOffsetX2" | "OffXAnim" | "LayerOffsetY1" | "LayerOffsetY2"
            | "OffYAnim" => "Offset",
            _ => "RotateAt",
        }),
        "Mask" => Some(
            if key == "UseMask2" || key.starts_with("Mask2") {
                "Mask 2"
            } else if key == "UseFMask" || key.starts_with("FMask") {
                "Frame"
            } else {
                "Mask 1"
            },
        ),
        _ => None,
    }
}

fn registry() -> &'static HashMap<&'static str, &'static ParamDef> {
    static REG: OnceLock<HashMap<&'static str, &'static ParamDef>> = OnceLock::new();
    REG.get_or_init(|| {
        let mut m = HashMap::new();
        for d in PRIM_DEFS.iter().chain(EFF_DEFS.iter()) {
            m.insert(d.key, d);
        }
        m
    })
}

pub fn def(key: &str) -> Option<&'static ParamDef> {
    registry().get(key).cloned()
}

#[derive(Clone, Debug, Default)]
pub struct ParamMap {
    pub m: HashMap<String, ParamValue>,
}

impl ParamMap {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn set(&mut self, key: &str, val: ParamValue) {
        self.m.insert(key.to_string(), val);
    }
    pub fn set_f(&mut self, key: &str, val: f64) {
        self.set(key, ParamValue::F(val));
    }
    pub fn set_i(&mut self, key: &str, val: i32) {
        self.set(key, ParamValue::I(val));
    }
    pub fn set_s(&mut self, key: &str, val: &str) {
        self.set(key, ParamValue::S(val.to_string()));
    }
    pub fn get(&self, key: &str) -> ParamValue {
        if let Some(v) = self.m.get(key) {
            return v.clone();
        }
        def(key).map(|d| d.def.clone()).unwrap_or(ParamValue::I(0))
    }
    pub fn f(&self, key: &str) -> f64 {
        self.get(key).as_f()
    }
    pub fn i(&self, key: &str) -> i32 {
        self.get(key).as_i()
    }
    pub fn s(&self, key: &str) -> String {
        self.get(key).as_s()
    }
    pub fn col(&self, key: &str) -> Col {
        match self.get(key) {
            ParamValue::C(c) => c,
            _ => Col::rgb(255, 0, 0),
        }
    }
}
