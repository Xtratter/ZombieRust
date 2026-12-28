use std::{env, path::PathBuf, process::Command};

fn main() {
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    for name in ["course.vert", "course.frag"] {
        let file = format!("shaders/{name}");
        println!("cargo:rerun-if-changed={file}");
        let status = Command::new("glslang")
            .args(["-V", "--target-env", "vulkan1.1", "-o"])
            .arg(output.join(format!("{name}.spv")))
            .arg(file)
            .status()
            .expect("glslang 16.6.0");
        assert!(status.success(), "Shader compilation failed: {name}");
    }
}
