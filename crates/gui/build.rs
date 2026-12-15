fn main() {
    println!("cargo:rerun-if-changed=../../packaging/windows/app_logo.ico");

    #[cfg(target_os = "windows")]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("../../packaging/windows/app_logo.ico");
            res.set("ProductName", "Skills Manager");
            res.set("FileDescription", "AI Agent Skills & MCP Unified Manager");
            res.set("OriginalFilename", "skills-manager.exe");
            res.set("LegalCopyright", "MIT License");
            if let Err(err) = res.compile() {
                if std::env::var("CI").is_ok() {
                    panic!("failed to embed Windows icon/resources in CI: {err}");
                }
                println!("cargo:warning=failed to embed Windows icon/resources: {err}");
            }
        }
    }
}
