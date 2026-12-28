use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-env-changed=GITHUB_RUN_NUMBER");
    println!("cargo:rerun-if-env-changed=GITHUB_REF_NAME");
    println!(
        "cargo:rustc-env=NP_BUILD={}",
        env::var("GITHUB_RUN_NUMBER").unwrap_or("0".into())
    );
    let channel = match env::var("GITHUB_REF_NAME").as_deref() {
        Ok("dev") => "dev",
        Ok("test") => "test",
        _ => "main",
    };
    println!("cargo:rustc-env=NP_CHANNEL={channel}");
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut ico = vec![0u8, 0, 1, 0, 1, 0, 64, 64, 0, 0, 1, 0, 32, 0];
    for v in [
        40u32 + 64 * 64 * 4 + 512,
        22,
        40,
        64,
        128,
        2097153,
        0,
        16384,
        0,
        0,
        0,
        0,
    ] {
        ico.extend(v.to_le_bytes())
    }
    let mut rgba = vec![];
    for y in (0i32..64).rev() {
        for x in 0i32..64 {
            let a = (x - 32).abs();
            let b = (y - 32).abs();
            let mut c = [0, 0, 0, 0];
            if (a - 17).max(0).pow(2) + (b - 17).max(0).pow(2) < 210 {
                c = [31, 29, 44, 255]
            }
            if (13..=50).contains(&y)
                && a < 20 + (y - 13) / 5
                && (y < 43 || a > y - 35)
                && (a - 9).max(0).pow(2) + (24 - y).max(0).pow(2) < 160
            {
                c = [205 - y, 183 - y, 255, 255]
            }
            if (22..=39).contains(&y)
                && ((a - 7).abs() <= 2 || ((x - 32) * 17 - (y - 30) * 14).abs() < 55)
            {
                c = [35, 31, 54, 255]
            }
            if (x - 15).abs() + (y - 30).abs() <= 4 && ((x - 15).abs() < 2 || (y - 30).abs() < 2)
                || (x - 49).pow(2) + (y - 28).pow(2) < 6
            {
                c = [48, 39, 75, 255]
            }
            let [r, g, b, a] = c.map(|i| i as u8);
            ico.extend([b, g, r, a]);
            rgba.extend([r, g, b, a]);
        }
    }
    ico.resize(ico.len() + 512, 0);
    let path = out.join("NexPad.ico");
    fs::write(&path, ico).unwrap();
    let img = rgba
        .chunks_exact(256)
        .rev()
        .flatten()
        .copied()
        .collect::<Vec<_>>();
    fs::write(out.join("icon.bin"), img).unwrap();
    let manifest = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
    <dependency>
        <dependentAssembly>
            <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls"
                version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
        </dependentAssembly>
    </dependency>
</assembly>"#;
    if env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc" {
        winres::WindowsResource::new()
            .set_icon(path.to_str().unwrap())
            .set_manifest(manifest)
            .compile()
            .unwrap();
    } else {
        fs::write(out.join("nexpad.manifest"), manifest).unwrap();
        fs::write(
            out.join("icon.rc"),
            "1 ICON \"NexPad.ico\"\n1 24 \"nexpad.manifest\"",
        )
        .unwrap();
        assert!(Command::new("windres")
            .current_dir(&out)
            .args(["--preprocessor=cat", "icon.rc", "-o", "icon.o"])
            .status()
            .unwrap()
            .success());
        println!("cargo:rustc-link-arg={}", out.join("icon.o").display());
    }
}
