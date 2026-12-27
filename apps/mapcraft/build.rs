//! Puts the app icon and name in the Windows executable, which the taskbar, Explorer and shortcuts show.

fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=assets/mapcraft.ico");
    println!("cargo:rerun-if-env-changed=MAPCRAFT_BRAND");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        let brand = std::env::var("MAPCRAFT_BRAND").unwrap_or_else(|_| "MapCraft".into());
        winresource::WindowsResource::new().set_icon("assets/mapcraft.ico").set("ProductName", &brand).set("FileDescription", &brand).compile()?;
    }
    Ok(())
}
