//! Project data model.

use crate::bitmap::Bitmap;
use crate::col::Col;
use crate::curve::AnimCurve;
use crate::params::ParamMap;
use crate::tex::Tex;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Prefs {
    pub out_w: i32,
    pub out_h: i32,
    pub oversampling: i32,
    pub alignhorz: i32,
    pub render_frames: i32,
    pub preview_frames: i32,
    pub bkcolor: Col,
    pub exportoption: i32,
    pub duration: i32,
    pub loop_: i32,
    pub bidir: i32,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            out_w: 64,
            out_h: 64,
            oversampling: 0,
            alignhorz: 0,
            render_frames: 31,
            preview_frames: 5,
            bkcolor: Col::rgb(255, 255, 255),
            exportoption: 0,
            duration: 100,
            loop_: 0,
            bidir: 0,
        }
    }
}

impl Prefs {
    /// internal render width (output size << oversampling)
    pub fn width(&self) -> usize {
        (self.out_w.max(1) << self.oversampling.clamp(0, 4)) as usize
    }
    pub fn height(&self) -> usize {
        (self.out_h.max(1) << self.oversampling.clamp(0, 4)) as usize
    }
}

#[derive(Clone, Default)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    pub solo: bool,
    pub prim: ParamMap,
    pub eff: ParamMap,
    pub image: Option<Arc<Bitmap>>,
    pub texture: Option<Arc<Tex>>,
}

impl Layer {
    pub fn new() -> Self {
        Layer { visible: true, ..Default::default() }
    }

    pub fn prim_type(&self) -> i32 {
        self.prim.i("Type")
    }

    /// Primitive.CheckAnim
    pub fn prim_check_anim(&self) -> bool {
        let t = self.prim_type();
        (t == 1 && self.prim.i("PrimFrames") > 1) || t == 14
    }

    /// Eff.CheckAnim
    pub fn eff_check_anim(&self) -> bool {
        const KEYS: &[&str] = &[
            "ZoomXAnim", "ZoomYAnim", "OffXAnim", "OffYAnim", "AngleAnim", "AlphaAnim",
            "BrightAnim", "ContrastAnim", "SaturationAnim", "HueAnim", "Mask1StartAnim",
            "Mask1StopAnim", "Mask2StartAnim", "Mask2StopAnim", "SLightDirAnim", "SDensityAnim",
            "DLightDirAnim", "DOffsetAnim", "DDensityAnim", "DDiffuseAnim", "ILightDirAnim",
            "IOffsetAnim", "IDensityAnim", "IDiffuseAnim", "ELightDirAnim", "EOffsetAnim",
            "EDensityAnim",
        ];
        if self.eff.i("UseFMask") != 0 {
            return true;
        }
        KEYS.iter().any(|k| self.eff.i(k) != 0)
    }

    pub fn check_anim(&self) -> bool {
        self.prim_check_anim() || self.eff_check_anim()
    }
}

#[derive(Clone)]
pub struct Project {
    pub prefs: Prefs,
    pub layers: Vec<Layer>,
    pub curves: [AnimCurve; 8],
    pub pal: [i32; 24],
}

impl Default for Project {
    fn default() -> Self {
        Project {
            prefs: Prefs::default(),
            layers: vec![Layer::new(), Layer::new(), Layer::new()],
            curves: Default::default(),
            pal: [-1; 24],
        }
    }
}

impl Project {
    /// Effective visibility considering solo (Render.Redraw).
    pub fn layer_visible(&self, idx: usize) -> bool {
        let any_solo = self.layers.iter().any(|l| l.solo);
        let l = &self.layers[idx];
        if any_solo {
            l.solo
        } else {
            l.visible
        }
    }
}
