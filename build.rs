use std::{env, path::PathBuf, process::Command};

fn main() {
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=shaders/light.glsl");
    println!("cargo:rerun-if-changed=shaders/atmosphere.glsl");
    println!("cargo:rerun-if-changed=shaders/materials.glsl");
    println!("cargo:rerun-if-changed=shaders/materials-rc1.glsl");
    println!("cargo:rerun-if-changed=shaders/materials-rc2.glsl");
    for include in [
        "intersections",
        "rt",
        "rt_lighting",
        "pt_common",
        "material_profiles",
    ] {
        println!("cargo:rerun-if-changed=shaders/{include}.glsl");
    }
    atlas(&output);
    for (name, binary) in [
        ("pt.comp", "pt.comp"),
        ("pt_denoise.comp", "pt_denoise.comp"),
        ("pt.vert", "pt.vert"),
        ("menu_background.frag", "menu_background.frag"),
        ("pt_display.frag", "pt_display.frag"),
        ("rt.comp", "rt.comp"),
        ("rt_resolve.comp", "rt_resolve.comp"),
        ("rt_effect.frag", "rt_effect.frag"),
        ("particle.vert", "particle.vert"),
        ("particle.frag", "particle.frag"),
        ("hud.vert", "hud.vert"),
        ("hud.frag", "hud.frag"),
        ("rc2-course.vert", "pbr-rc2-adaptive.vert"),
        ("rc2-course.frag", "pbr-rc2-adaptive.frag"),
        ("course.vert", "course.vert"),
        ("course.vert", "shadowed.vert"),
        ("course.frag", "course.frag"),
        ("course.frag", "shadowed.frag"),
        ("rays.frag", "rays.frag"),
        ("rays.frag", "adaptive-rays.frag"),
        ("course.frag", "adaptive.frag"),
        ("course.vert", "adaptive.vert"),
        ("course.vert", "hybrid.vert"),
        ("course.frag", "hybrid.frag"),
        ("course.frag", "pcss.frag"),
        ("course.frag", "pbr-course.frag"),
        ("course.frag", "pbr-wall-course.frag"),
        ("course.frag", "pbr-wall-shadowed.frag"),
        ("course.frag", "pbr-wall-pcss.frag"),
        ("course.frag", "pbr-wall-adaptive.frag"),
        ("course.frag", "pbr-wall-hybrid.frag"),
        ("course.frag", "pbr-shadowed.frag"),
        ("course.frag", "pbr-pcss.frag"),
        ("course.frag", "pbr-hybrid.frag"),
        ("course.frag", "pbr-adaptive.frag"),
        ("course.vert", "pbr-course.vert"),
        ("course.vert", "pbr-shadowed.vert"),
        ("course.vert", "pbr-hybrid.vert"),
        ("course.vert", "pbr-adaptive.vert"),
        ("course-rc1.vert", "pbr-rc1-adaptive.vert"),
        ("course-rc1.frag", "pbr-rc1-adaptive.frag"),
        ("course.frag", "pbr-early-adaptive.frag"),
        ("course.vert", "cluster-shadowed.vert"),
        ("course.vert", "pbr-cluster-shadowed.vert"),
        ("sun.vert", "cluster-sun.vert"),
        ("sun.vert", "sun.vert"),
    ] {
        let file = format!("shaders/{name}");
        println!("cargo:rerun-if-changed={file}");
        let mut compiler = Command::new("glslang");
        let binary_name = binary.strip_prefix("pbr-").unwrap_or(binary);
        if binary_name != binary {
            compiler.arg("-DPBR=1");
        }
        let output_name = binary;
        let binary = if let Some(binary) = binary_name.strip_prefix("wall-") {
            compiler.arg("-DWALL_AUDIT=1");
            binary
        } else {
            binary_name
        };
        let binary = binary.strip_prefix("rc1-").unwrap_or(binary);
        let binary = binary.strip_prefix("rc2-").unwrap_or(binary);
        if name == "rc2-course.frag" || binary.starts_with("early-") {
            compiler.arg("-DEARLY=1");
        }
        let binary = binary.strip_prefix("early-").unwrap_or(binary);
        if binary.starts_with("cluster-") {
            compiler.arg("-DCLUSTER=1");
        }
        let binary = binary.strip_prefix("cluster-").unwrap_or(binary);
        if binary.starts_with("adaptive") {
            compiler.arg("-DADAPTIVE=1");
        }
        if binary.starts_with("shadowed.")
            || binary.starts_with("hybrid.")
            || binary.starts_with("pcss.")
            || binary == "adaptive.frag"
            || binary == "adaptive.vert"
        {
            compiler.arg("-DSHADOWS=1");
        }
        if binary.starts_with("hybrid.") || binary == "adaptive.frag" || binary == "adaptive.vert" {
            compiler.arg("-DHYBRID=1");
        }
        if binary.starts_with("hybrid.") || binary.starts_with("pcss.") || binary == "adaptive.frag"
        {
            compiler.arg("-DPCSS=1");
        }
        let status = compiler
            .args(["-V", "--target-env", "vulkan1.1", "-o"])
            .arg(output.join(format!("{output_name}.spv")))
            .arg(file)
            .status()
            .expect("glslang 16.6.0");
        assert!(status.success(), "Shader compilation failed: {name}");
    }
}

fn atlas(output: &std::path::Path) {
    use std::fmt::Write;
    let mut image = Command::new("magick");
    image.args([
        "-size",
        "1024x1024",
        "xc:black",
        "-fill",
        "white",
        "-pointsize",
        "48",
    ]);
    for (weight, family) in ["Regular", "SemiBold"].iter().enumerate() {
        let path = format!("assets/fonts/JetBrainsMono-{family}.ttf");
        println!("cargo:rerun-if-changed={path}");
        let mut draw = String::new();
        let alphabet = (' '..='~').chain('А'..='я').chain("Ёё°−…→←×·«»‹›".chars());
        for (i, ch) in alphabet.enumerate() {
            if ch == ' ' {
                continue;
            }
            let col = i % 32;
            let row = i / 32 + weight * 8;
            let text = match ch {
                '\'' => {
                    writeln!(draw, "text {} {} \"'\"", col * 32 + 2, row * 64 + 48).unwrap();
                    continue;
                }
                '\\' => {
                    writeln!(draw, "text {} {} \"\\\\\\\\\"", col * 32 + 2, row * 64 + 48).unwrap();
                    continue;
                }
                _ => ch.to_string(),
            };
            write!(draw, "text {} {} '{text}'\n", col * 32 + 2, row * 64 + 48).unwrap();
        }
        image.arg("-font").arg(path).arg("-draw").arg(draw);
    }
    let file = output.join("atlas.r8");
    let status = image
        .args(["-depth", "8"])
        .arg(format!("gray:{}", file.display()))
        .status()
        .expect("ImageMagick");
    assert!(status.success() && file.metadata().unwrap().len() == 1024 * 1024);
}
