use std::{env, path::PathBuf, process::Command};

fn main() {
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=shaders/light.glsl");
    for (name, binary) in [
        ("course.vert", "course.vert"),
        ("course.vert", "shadowed.vert"),
        ("course.frag", "course.frag"),
        ("course.frag", "shadowed.frag"),
        ("sun.vert", "sun.vert"),
    ] {
        let file = format!("shaders/{name}");
        println!("cargo:rerun-if-changed={file}");
        let mut compiler = Command::new("glslang");
        if binary.starts_with("shadowed.") {
            compiler.arg("-DSHADOWS=1");
        }
        let status = compiler
            .args(["-V", "--target-env", "vulkan1.1", "-o"])
            .arg(output.join(format!("{binary}.spv")))
            .arg(file)
            .status()
            .expect("glslang 16.6.0");
        assert!(status.success(), "Shader compilation failed: {name}");
    }
}
