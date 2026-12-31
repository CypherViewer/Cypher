// Original copyright notices of the code this file ports or follows, from the
// Second Life viewer and Firestorm sources (indra/):
//   newview/llsurfacepatch.cpp, newview/llsurfacepatch.h,
//   newview/llvlcomposition.cpp, newview/llvlcomposition.h,
//   llmath/llvolume.cpp, newview/llvosurfacepatch.cpp
//     Copyright (C) 2010, Linden Research, Inc.
//     originally LGPL 2.1 only
// Firestorm's changes to these sources: Copyright (C) The Phoenix Firestorm
// Project, Inc. Translated to Rust and modified by the Aurora Viewer
// contributors from October 2026 on (dates in the Git history). LGPL 2.1 code
// is distributed here under GPL-3.0-or-later.
// See NOTICE.md.

//! Terrain layer weights shared by the windowed and offscreen scene builders.
use aurora_prim::noise;

/// Parameters for the texture composition (from RegionHandshake).
#[derive(Debug, Clone, Copy)]
pub struct Composition {
    /// TerrainStartHeight00, 01, 10, 11 = LLVLComposition corners SOUTHWEST,
    /// SOUTHEAST, NORTHWEST, NORTHEAST.
    pub start_height: [f32; 4],
    pub height_range: [f32; 4],
    pub origin_x: f64,
    pub origin_y: f64,
}

/// llvlcomposition.cpp `bilinear(v00, v01, v10, v11, x, y)`, called with
/// (SW, SE, NW, NE): despite the corner names, the second corner (SE) is
/// weighted along y and the third (NW) along x. Kept as is: the region's
/// corner heights are authored against what the viewers draw.
pub(super) fn bilinear(v: [f32; 4], x: f32, y: f32) -> f32 {
    let ix = 1.0 - x;
    let iy = 1.0 - y;
    ix * iy * v[0] + x * iy * v[2] + ix * y * v[1] + x * y * v[3]
}

impl Composition {
    /// LLSurfacePatch::eval's second alpha-ramp coordinate, computed at
    /// mesh vertices and interpolated independently of the composition.
    pub(super) fn blend_noise(&self, x: f32, y: f32) -> f32 {
        let scale = (1.0 / (4.9215_f32 * 7.0)) * 0.222_222_22;
        let vx = (((self.origin_x + f64::from(x)) as f32) * scale) % 256.0;
        let vy = (((self.origin_y + f64::from(y)) as f32) * scale) % 256.0;
        (noise::noise2(vx, vy) * 0.75 + 0.5).clamp(0.0, 1.0)
    }

    /// Composition value in [0, 3] at region coordinates: port of
    /// LLVLComposition::generateHeights (llvlcomposition.cpp, originally
    /// LGPL 2.1). Only the horizontal position feeds the noise (noise2 /
    /// turbulence2 ignore the height component LL fills in).
    pub fn value_at(&self, size: [u32; 2], x: f32, y: f32, height: f32) -> f32 {
        const XY_SCALE_INV: f32 = 1.0 / 4.9215;
        const SLOPE_SQUARED: f32 = 1.5 * 1.5;
        const NOISE_MAGNITUDE: f32 = 2.0;
        const ASSET_COUNT: f32 = 4.0;
        let fx = x / size[0] as f32;
        let fy = y / size[1] as f32;
        let start = bilinear(self.start_height, fx, fy);
        let range = bilinear(self.height_range, fx, fy);
        let vx = ((self.origin_x + x as f64) as f32) * XY_SCALE_INV;
        let vy = ((self.origin_y + y as f64) as f32) * XY_SCALE_INV;
        // low frequency component for large divisions
        let mut twiddle = noise::noise2(vx * 0.222_222_22, vy * 0.222_222_22) * 6.5;
        // high frequency component
        twiddle += noise::turbulence2(vx, vy, 2.0) * SLOPE_SQUARED;
        twiddle *= NOISE_MAGNITUDE;
        let v = (height + twiddle - start) * ASSET_COUNT / range;
        // LL divides by the raw range: a zero range gives +-inf (clamped to
        // 0 or 3); 0 / 0 (undefined in LL) gives the first layer
        if v.is_nan() { 0.0 } else { v.clamp(0.0, 3.0) }
    }
}
