//! The passes drawn the same way for every preset, in GLSL ES 3.00 (WebGL 2, OpenGL ES 3): the
//! warp and the composite of MilkDrop 1, the draws, the vertex shaders of a preset's own
//! warp and composite shaders, MilkDrop 2's blur. One text for the page
//! (`web/milkviz/milkviz.js`, through `mv_pass`) and for the site's app.
//!
//! The attributes of every program are at the same places: `pos` 0, `uv` 1, `ra` 2, `alpha`
//! 3; but the draws' ([`DRAW_VS`]: `pos` 0, `uv` 1, `rgba` wherever the linker puts it).

/// The previous frame through the warp mesh.
pub const WARP_VS: &str = include_str!("passes/warp.vert");
/// the previous frame where the mesh says, darkened by decay
/// a triangle projectM's warp leaves NaN (marked by the engine with a huge u, NAN_UV): Mesa
/// reads a NaN coordinate at the frame's corner — the four corners blended when the frame
/// wraps, the bottom right one when it is clamped
pub const WARP_FS: &str = include_str!("passes/warp.frag");

/// Shapes, waves, borders, motion vectors.
pub const DRAW_VS: &str = include_str!("passes/draw.vert");
/// shapes, waves, borders: their color, times the previous frame for textured shapes
pub const DRAW_FS: &str = include_str!("passes/draw.frag");

/// MilkDrop 1 shows the frame on a quad a pixel larger than the window all round, its uv 0
/// to 1 (ShowToUser_NoShaders), so with Direct3D 9's pixel centres pixel x of a width w
/// reads the frame at (x + 0.5) / (w + 1) from the left, y the same from the top: the
/// picture a little smaller, read between texels. squeeze: that uv as a scale and offset
/// of the window's own.
pub const COMP_VS: &str = include_str!("passes/comp.vert");
/// the frame shown: echo, hue of the corners, gamma, then brighten, darken, solarize, invert
pub const COMP_FS: &str = include_str!("passes/comp.frag");

/// MilkDrop 2: the vertex shaders of the preset's own warp and composite shaders. Their
/// fragment shaders (from the engine) take v_diffuse, v_uv, v_rad_ang with uv counted
/// from the top, as in Direct3D; pictures are kept bottom row first, as GL keeps them.
pub const SHADER_WARP_VS: &str = include_str!("passes/warp_shader.vert");
/// the hue of the corners, mixed for each vertex of the composite grid
pub const SHADER_COMP_VS: &str = include_str!("passes/comp_shader.vert");

/// MilkDrop 2's blur passes (data/blur1_ps.fx, blur2_ps.fx: Nullsoft, BSD-3-Clause):
/// a long horizontal pass, then a short vertical one. uv as Direct3D 9 gave it: a
/// pixel's corner, v up the screen (MilkDrop draws the quad upside down, so each pass
/// turns the picture over, and two passes put it back). pm 1 and 2: as projectM's
/// (Blur1/Blur2FragmentShaderGlsl330): uv in GL, a pixel's centre, the vertical pass not
/// moved a texel to the right; its first pass turns the picture over and the rest work on
/// it upside down (its composite reads the levels so), so in our frame the horizontal
/// passes move a texel up (1, the first) or down (2, the rest).
pub const BLUR_VS: &str = include_str!("passes/blur.vert");
pub const BLUR1_FS: &str = concat!(
    include_str!("passes/blur_head.frag"),
    include_str!("passes/blur1.frag")
);
pub const BLUR2_FS: &str = concat!(
    include_str!("passes/blur_head.frag"),
    include_str!("passes/blur2.frag")
);

/// All of them by name, in the order of `mv_pass`.
pub const SOURCES: [(&str, &str); 11] = [
    ("WARP_VS", WARP_VS),
    ("WARP_FS", WARP_FS),
    ("DRAW_VS", DRAW_VS),
    ("DRAW_FS", DRAW_FS),
    ("COMP_VS", COMP_VS),
    ("COMP_FS", COMP_FS),
    ("SH_WARP_VS", SHADER_WARP_VS),
    ("SH_COMP_VS", SHADER_COMP_VS),
    ("BLUR_VS", BLUR_VS),
    ("BLUR1_FS", BLUR1_FS),
    ("BLUR2_FS", BLUR2_FS),
];

/// The blur's weights and offsets (`BlurPasses`): of the horizontal passes (`w`, `d` and the
/// third number of `sbw` in their shader) and of the vertical ones (`c5`, the first of `c6`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blur {
    pub w1: [f32; 4],
    pub d1: [f32; 4],
    pub scale1: f32,
    pub w2: [f32; 2],
    pub d2: [f32; 2],
    pub scale2: f32,
}

impl Default for Blur {
    fn default() -> Self {
        Self::new()
    }
}

impl Blur {
    pub fn new() -> Self {
        const W: [f64; 8] = [4.0, 3.8, 3.5, 2.9, 1.9, 1.2, 0.7, 0.3];
        let w1 = [W[0] + W[1], W[2] + W[3], W[4] + W[5], W[6] + W[7]];
        let d1: [f64; 4] = std::array::from_fn(|i| 2.0 * i as f64 + 2.0 * W[2 * i + 1] / w1[i]);
        let w2 = [w1[0] + w1[1], w1[2] + w1[3]];
        let d2 = [2.0 * (w1[1] / w2[0]), 2.0 + 2.0 * (w1[3] / w2[1])];
        Self {
            w1: w1.map(|x| x as f32),
            d1: d1.map(|x| x as f32),
            scale1: (0.5 / w1.iter().sum::<f64>()) as f32,
            w2: w2.map(|x| x as f32),
            d2: d2.map(|x| x as f32),
            scale2: (1.0 / ((w2[0] + w2[1]) * 2.0)) as f32,
        }
    }
}

/// The sizes of the six blur textures of a `w`×`h` picture (`AllocateDX9Stuff`): halving, two
/// passes a level.
pub fn blur_sizes(mut w: u32, mut h: u32) -> [(u32, u32); 6] {
    std::array::from_fn(|i| {
        if i % 2 == 0 || i < 2 {
            w = (w >> 1).max(16);
            h = (h >> 1).max(16);
        }
        ((w + 3) >> 4 << 4, (h + 3) >> 2 << 2)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_source_is_whole() {
        for (name, text) in SOURCES {
            assert!(text.starts_with("#version 300 es\n"), "{name}");
            assert!(text.contains("void main()"), "{name}");
        }
    }

    #[test]
    fn the_blur_of_milkdrop() {
        let b = Blur::new();
        assert_eq!(b.w1, [7.8, 6.4, 3.1, 1.0]);
        assert_eq!(b.w2, [14.2, 4.1]);
        assert!((b.scale1 - 0.5 / 18.3).abs() < 1e-7 && (b.scale2 - 1.0 / 36.6).abs() < 1e-7);
        assert_eq!(
            blur_sizes(512, 512),
            [
                (256, 256),
                (128, 128),
                (64, 64),
                (64, 64),
                (32, 32),
                (32, 32)
            ]
        );
    }
}
