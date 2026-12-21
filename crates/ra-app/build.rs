fn main() {
    if std::env::var("PROFILE").as_deref() == Ok("release") && tauri_build::is_dev() {
        panic!(
            "Refusing to build a release binary of ra-app without `custom-protocol` enabled. \
             Build `ui/dist` first (`npm --prefix ui run build`) and pass `--features custom-protocol` \
             (or build via `cargo tauri build`) so production UI assets are embedded instead of \
             pointing WebView2 at http://localhost:1420."
        );
    }
    tauri_build::build();
}
