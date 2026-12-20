fn main() {
    // Die mitgelieferten Plugins werden vorher aus `plugins/` gebaut
    // (`npm run plugins:build`, läuft auch bei `npm run tauri dev/build`).
    for id in ["verleihen", "monatsabschluss"] {
        let path = format!("bundled-plugins/{id}.wasm");
        println!("cargo:rerun-if-changed={path}");
        if !std::path::Path::new(&path).exists() {
            panic!(
                "{path} fehlt. Bitte zuerst `npm run plugins:build` im Hauptordner ausführen \
                 (braucht `rustup target add wasm32-unknown-unknown`)."
            );
        }
    }
    tauri_build::build()
}
