//! MilkDrop 2's pixel shaders (HLSL, shader model 2 and 3) translated into GLSL ES 3.00
//! for WebGL2: the preset's text is wrapped as MilkDrop wraps it (`include.fx`, the
//! defines of the warp or composite shader, `shader_body` made a function with
//! `float3 ret`), preprocessed, parsed, typed and written out (see `emit`).
//!
//! The wrapping follows MilkDrop 2's own source and data files (`plugin.cpp`,
//! `data/include.fx`; Nullsoft, BSD-3-Clause, the notice is in `engine.rs`).

mod emit;
mod lex;
mod parse;
mod pp;

pub use emit::sampler_texture;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Warp,
    Comp,
}

/// What a sampler shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Texture {
    /// The previous frame.
    Main,
    /// Blur level 1, 2 or 3.
    Blur(u8),
    /// A noise texture made by the player: `noise_lq`, `noise_lq_lite`, `noise_mq`,
    /// `noise_hq` (2D), `noisevol_lq`, `noisevol_hq` (3D).
    Noise(String),
    /// A random texture of the slot (0–15), whose file name starts with the prefix.
    Rand(u8, String),
    /// A texture file of this name (without extension).
    File(String),
}

/// A sampler the shader uses: its uniform's name and what to bind to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sampler {
    pub name: String,
    pub dim: u8,
    pub texture: Texture,
    pub wrap: bool,
    pub bilinear: bool,
}

/// A translated shader.
#[derive(Debug, Clone)]
pub struct Glsl {
    /// A complete fragment shader. Inputs: `v_diffuse` (vec4), `v_uv` (vec4 for warp:
    /// warped and original uv; vec2 for comp), `v_rad_ang` (vec2); output `o_color`.
    /// Uniforms: `_c0`…`_c13`, `_qa`…`_qh`, `rand_frame`, `rand_preset`, `rot_*` (mat4x3),
    /// `texsize_*` and the samplers — only those used are declared.
    pub text: String,
    pub samplers: Vec<Sampler>,
    /// Texture names whose `texsize_<name>` the shader reads.
    pub texsizes: Vec<String>,
}

/// `include.fx`: the names presets use, as macros over the uniforms.
const INCLUDE: &[&str] = &[
    "M_PI 3.14159265359",
    "M_PI_2 6.28318530718",
    "M_INV_PI_2 0.159154943091895",
    "time _c2.x",
    "fps _c2.y",
    "frame _c2.z",
    "progress _c2.w",
    "bass _c3.x",
    "mid _c3.y",
    "treb _c3.z",
    "vol _c3.w",
    "bass_att _c4.x",
    "mid_att _c4.y",
    "treb_att _c4.z",
    "vol_att _c4.w",
    "aspect _c0",
    "texsize _c7",
    "roam_cos _c8",
    "roam_sin _c9",
    "slow_roam_cos _c10",
    "slow_roam_sin _c11",
    "mip_x _c12.x",
    "mip_y _c12.y",
    "mip_xy _c12.xy",
    "mip_avg _c12.z",
    "blur1_min _c6.z",
    "blur1_max _c6.w",
    "blur2_min _c13.x",
    "blur2_max _c13.y",
    "blur3_min _c13.z",
    "blur3_max _c13.w",
    "GetMain(uv) (tex2D(sampler_main,uv).xyz)",
    "GetPixel(uv) (tex2D(sampler_main,uv).xyz)",
    "GetBlur1(uv) (tex2D(sampler_blur1,uv).xyz*_c5.x + _c5.y)",
    "GetBlur2(uv) (tex2D(sampler_blur2,uv).xyz*_c5.z + _c5.w)",
    "GetBlur3(uv) (tex2D(sampler_blur3,uv).xyz*_c6.x + _c6.y)",
    "lum(x) (dot(x,float3(0.32,0.49,0.29)))",
    "tex2d tex2D",
    "tex3d tex3D",
    "sampler_FC_main sampler_fc_main",
    "sampler_PC_main sampler_pc_main",
    "sampler_FW_main sampler_fw_main",
    "sampler_PW_main sampler_pw_main",
];

/// Translates a preset's warp or composite shader, as Direct3D 9 runs it (MilkDrop).
pub fn translate(src: &str, stage: Stage) -> Result<Glsl, String> {
    translate_as(src, stage, false)
}

/// The same; `projectm`: as projectM's translator writes it (see `emit::Em::projectm`).
pub fn translate_as(src: &str, stage: Stage, projectm: bool) -> Result<Glsl, String> {
    let mut pp = pp::Pp::new();
    for d in INCLUDE {
        pp.define(d)?;
    }
    for (i, q) in "abcdefgh".chars().enumerate() {
        for (j, c) in "xyzw".chars().enumerate() {
            pp.define(&format!("q{} _q{q}.{c}", i * 4 + j + 1))?;
        }
    }
    pp.define("rad _rad_ang.x")?;
    pp.define("ang _rad_ang.y")?;
    pp.define("uv _uv.xy")?;
    match stage {
        Stage::Warp => pp.define("uv_orig _uv.zw")?,
        Stage::Comp => {
            pp.define("uv_orig _uv.xy")?;
            pp.define("hue_shader _vDiffuse.xyz")?;
        }
    }
    // MilkDrop puts its last line ("_return_value = float4(ret.xyz, …);") in place of the
    // text's last `}` and drops what follows: a body that ends in a comma ends in a comma
    // expression there — an assignment that does nothing stands in for that line
    let src = match src.rfind('}') {
        Some(i) => format!("{} ret = ret;\n}}\n", &src[..i]),
        None => src.to_string(),
    };
    let toks = pp.run(&src)?;
    // samplers given to tex3D are 3D (a plain `sampler` says nothing)
    let mut dims3 = std::collections::BTreeSet::new();
    for w in toks.windows(3) {
        if (w[0].is("tex3D") || w[0].is("tex3Dlod") || w[0].is("tex3Dbias")) && w[1].is("(") {
            dims3.insert(w[2].text.clone());
        }
    }
    let tree = parse::parse(&toks)?;
    let out = emit::emit(&tree, stage, dims3, projectm)?;
    Ok(Glsl {
        text: out.glsl,
        samplers: out.samplers,
        texsizes: out.texsizes,
    })
}

/// The warp shader MilkDrop writes for a preset that has none (`GenWarpPShaderText`).
pub fn default_warp(decay: f64, wrap: bool) -> String {
    format!(
        "shader_body\n{{\n    ret = tex2D( sampler{}_main, uv ).xyz;\n    ret *= {:.2};\n}}\n",
        if wrap { "" } else { "_fc" },
        decay
    )
}

/// The composite shader MilkDrop writes for a preset that has none
/// (`GenCompPShaderText`): video echo, gamma, hue and the four color effects.
#[allow(clippy::too_many_arguments)]
pub fn default_comp(
    gamma: f64,
    echo_alpha: f64,
    echo_zoom: f64,
    echo_orient: i32,
    hue: f64,
    brighten: bool,
    darken: bool,
    solarize: bool,
    invert: bool,
) -> String {
    let mut s = String::from("shader_body\n{\n");
    if echo_alpha > 0.001 {
        let ox = if echo_orient % 2 != 0 { -1 } else { 1 };
        let oy = if echo_orient >= 2 { -1 } else { 1 };
        s += &format!(
            "    float2 uv_echo = (uv - 0.5)*{:.3}*float2({ox},{oy}) + 0.5;\n",
            1.0 / echo_zoom
        );
        s += "    ret = lerp( tex2D(sampler_main, uv).xyz, \n";
        s += "                tex2D(sampler_main, uv_echo).xyz, \n";
        s += &format!("                {echo_alpha:.2} \n              );\n");
    } else {
        s += "    ret = tex2D(sampler_main, uv).xyz;\n";
    }
    s += &format!("    ret *= {gamma:.2};\n");
    if hue >= 1.0 {
        s += "    ret *= hue_shader;\n";
    } else if hue > 0.001 {
        s += &format!("    ret *= {:.2} + {:.2}*hue_shader;\n", 1.0 - hue, hue);
    }
    if brighten {
        s += "    ret = sqrt(ret);\n";
    }
    if darken {
        s += "    ret *= ret;\n";
    }
    if solarize {
        s += "    ret = ret*(1-ret)*4;\n";
    }
    if invert {
        s += "    ret = 1 - ret;\n";
    }
    s += "}\n";
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shader_with_the_usual_tricks() {
        let src = "sampler sampler_pw_noise_lq;\nfloat3 crisp,dx;\nfloat2 zz;\nfloat n1;\n\
            static float2 sunpos = float2 (0*sin(time/3),-.0);\n\
            static float2x2 ofs = float2x2 (texsize.z,0,0,texsize.w)*4;\n\
            float3 cloud (float2 uv_in) { return (.2+(1+bass_att)*.01/length(uv_in-sunpos)); }\n\
            shader_body {\n float2 uv1 = float2(uv.x-0.5+q19,uv.y-0.5);\n\
            dx = tex2D(sampler_main,uv+ofs[0]) - tex2D(sampler_main,uv-ofs[0]);\n\
            zz = float2(dx.b,dx.b);\n n1 = tex3D(sampler_noisevol_hq,float3(uv1.x,uv1.y,time)).b;\n\
            n1 = time*.08 + .0*GetPixel(uv);\n uv = uv + n1*.1;\n\
            ret = cloud(uv1)*n1/2 + GetBlur1(uv-.02*zz)*(1-n1)-.01 + tex2D(sampler_pw_noise_lq, uv);\n}";
        let g = translate(src, Stage::Warp).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            g.text.contains("uniform sampler3D sampler_noisevol_hq;"),
            "{}",
            g.text
        );
        assert!(g.text.contains("uniform vec4 _qe;"));
        let names: Vec<&str> = g.samplers.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "sampler_blur1",
                "sampler_main",
                "sampler_noisevol_hq",
                "sampler_pw_noise_lq"
            ]
        );
        let pw = &g.samplers[3];
        assert_eq!(pw.texture, Texture::Noise("noise_lq".into()));
        assert!(pw.wrap && !pw.bilinear);
        assert!(!g.samplers[0].wrap, "blur is clamped");
    }

    #[test]
    fn a_body_may_end_in_a_comma() {
        // MilkDrop's last line takes the place of the last `}`: the comma joins it, and what
        // follows the brace is dropped
        let src = "shader_body {\n ret = tex2D(sampler_main, uv).x,\n ret *= 2,\n} junk";
        let g = translate(src, Stage::Comp).unwrap_or_else(|e| panic!("{e}"));
        assert!(g.text.contains("ret = ret"), "{}", g.text);
    }

    #[test]
    fn zero_divided_is_zero() {
        // as Direct3D 9: 0 / 0 is 0, a whole frame of NaN otherwise; a literal divisor stays as is
        let src = "shader_body {\n float2 c = float2(q15,q16);\n float2 m = c / dot(c,c);\n\
            float l = q1 / q2;\n l /= q3;\n ret = float3(m, l) / 2;\n}";
        let g = translate(src, Stage::Comp).unwrap_or_else(|e| panic!("{e}"));
        let t = &g.text;
        assert!(t.contains("vec2 _div(vec2 a, vec2 b)"), "{t}");
        assert_eq!(t.matches("_div(").count(), 4 + 3, "{t}");
        assert!(!t.contains("_div(vec3("), "{t}");
    }

    #[test]
    fn atan2_of_zeros_is_zero() {
        // as Direct3D 9's atan2 (min/max times a reciprocal, 0 * inf = 0); GL leaves it undefined
        let src = "shader_body {\n float a = atan2(q1, q2);\n float2 b = atan2(uv, uv_orig);\n\
            ret = float3(a, b);\n}";
        let g = translate(src, Stage::Comp).unwrap_or_else(|e| panic!("{e}"));
        let t = &g.text;
        assert!(t.contains("float _atan2(float y, float x)"), "{t}");
        assert!(t.contains("vec2 _atan2(vec2 y, vec2 x)"), "{t}");
        assert_eq!(t.matches("_atan2(").count(), 4 + 2, "{t}");
    }

    #[test]
    fn zero_times_anything_is_zero() {
        // as Direct3D 9: 0 * inf is 0; a literal factor other than 0 stays a plain product
        let src = "shader_body {\n float r = 8*q13;\n float3 x = .4/r * GetBlur1(uv)*q22;\n\
            x *= q1;\n x *= 2;\n ret = x;\n}";
        let g = translate(src, Stage::Comp).unwrap_or_else(|e| panic!("{e}"));
        let t = &g.text;
        assert!(t.contains("float _mul(float a, float b)"), "{t}");
        // 4 definitions; (.4/r)*blur, that *q22, x *= q1, and GetBlur1's own scale
        assert_eq!(t.matches("_mul(").count(), 4 + 4, "{t}");
        assert!(t.contains("(h_x *= 2.0)"), "{t}");
    }

    #[test]
    fn sampler_names() {
        assert_eq!(
            sampler_texture("sampler_rand03_smalltiled"),
            (Texture::Rand(3, "smalltiled".into()), true, true)
        );
        assert_eq!(
            sampler_texture("sampler_fc_main"),
            (Texture::Main, false, true)
        );
        assert_eq!(
            sampler_texture("sampler_clouds"),
            (Texture::File("clouds".into()), true, true)
        );
        assert_eq!(
            sampler_texture("sampler_PW_blur2"),
            (Texture::Blur(2), true, false)
        );
    }

    #[test]
    fn default_shaders_translate() {
        translate(&default_warp(0.98, false), Stage::Warp).unwrap();
        let c = default_comp(2.0, 0.5, 2.0, 3, 0.5, true, true, true, true);
        assert!(c.contains("float2(-1,-1)"));
        translate(&c, Stage::Comp).unwrap();
    }
}
