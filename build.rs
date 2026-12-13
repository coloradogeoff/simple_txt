fn main() {
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rerun-if-changed=src/finder.m");
        cc::Build::new()
            .file("src/finder.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("finder");
        println!("cargo:rustc-link-lib=framework=UniformTypeIdentifiers");
    }
}
