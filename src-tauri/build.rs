fn main() {
    // `tauri icon` 会原地覆盖这些文件；不声明依赖的话 cargo 会认为 crate 是新鲜的，
    // generate_context! 内嵌的图标（Dock / 任务栏 / 窗口图标）就一直是旧图。
    for f in [
        "icons/icon.png",
        "icons/32x32.png",
        "icons/64x64.png",
        "icons/128x128.png",
        "icons/128x128@2x.png",
        "icons/icon.icns",
        "icons/icon.ico",
        "tauri.conf.json",
    ] {
        println!("cargo:rerun-if-changed={f}");
    }
    tauri_build::build()
}
