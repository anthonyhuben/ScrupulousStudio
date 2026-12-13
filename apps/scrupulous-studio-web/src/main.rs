//! Scrupulous Web Binary Entrypoint for Trunk and WebAssembly.
#![forbid(unsafe_code)]

fn main() {
    #[cfg(target_arch = "wasm32")]
    {
        wasm_bindgen_futures::spawn_local(async {
            if let Err(e) = scrupulous_studio_web::start_app().await {
                log::error!("Failed to initialize Scrupulous Web: {e:?}");
            }
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        eprintln!(
            "scrupulous-studio-web is intended to run in a browser with WebAssembly.\nTo serve it locally, run:\n    cd apps/scrupulous-studio-web\n    trunk serve --open"
        );
    }
}
