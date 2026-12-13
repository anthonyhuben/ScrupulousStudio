#![forbid(unsafe_code)]

#[cfg(target_arch = "wasm32")]
mod worker {
    use js_sys::{Array, Object, Reflect, Uint8Array};
    use scrupulous_studio_doc::{Document, Id, WriterPreferences};
    use scrupulous_studio_engine::Session;
    use scrupulous_studio_ui::{PdfImportSnapshot, PdfPreviewImage, ScriptApp};
    use scrupulous_switcher::pdf_import::PdfImportEvent;
    use serde::Serialize;
    use std::time::{Duration, Instant};
    use wasm_bindgen::{JsCast, JsValue, closure::Closure, prelude::wasm_bindgen};
    use web_sys::{Blob, DedicatedWorkerGlobalScope, File, MessageEvent};

    #[derive(Serialize)]
    struct Completion {
        document: Document,
        pages: Vec<(Id, usize)>,
    }

    #[wasm_bindgen(start)]
    pub fn start() -> Result<(), JsValue> {
        let scope = js_sys::global().unchecked_into::<DedicatedWorkerGlobalScope>();
        let error_scope = scope.clone();
        let callback = Closure::wrap(Box::new(move |event: MessageEvent| {
            let data = event.data();
            let file = Reflect::get(&data, &"file".into())
                .ok()
                .and_then(|value| value.dyn_into::<File>().ok());
            let preferences = Reflect::get(&data, &"preferences".into())
                .ok()
                .and_then(|value| value.as_string());
            match (file, preferences) {
                (Some(file), Some(preferences)) => {
                    let preferences = match serde_json::from_str::<WriterPreferences>(&preferences)
                    {
                        Ok(preferences) => preferences,
                        Err(_) => {
                            post_error(
                                &error_scope,
                                "The PDF worker received invalid writer settings",
                            );
                            return;
                        }
                    };
                    let file_blob = file.unchecked_ref::<Blob>();
                    if file_blob.size() > scrupulous_switcher::MAX_PDF_IMPORT_BYTES as f64 {
                        post_error(
                            &error_scope,
                            &format!(
                                "PDF exceeds the {} MiB import limit",
                                scrupulous_switcher::MAX_PDF_IMPORT_BYTES / (1024 * 1024)
                            ),
                        );
                        return;
                    }
                    let read = file_blob.array_buffer();
                    let scope = error_scope.clone();
                    wasm_bindgen_futures::spawn_local(async move {
                        match wasm_bindgen_futures::JsFuture::from(read).await {
                            Ok(buffer) => {
                                let bytes = Uint8Array::new(&buffer).to_vec();
                                drop(buffer);
                                import_pdf(bytes, preferences);
                            }
                            Err(error) => post_error(
                                &scope,
                                &format!("Could not read the selected PDF: {error:?}"),
                            ),
                        }
                    });
                }
                _ => post_error(&error_scope, "The PDF worker received invalid import data"),
            }
        }) as Box<dyn FnMut(MessageEvent)>);
        scope.set_onmessage(Some(callback.as_ref().unchecked_ref()));
        callback.forget();
        Ok(())
    }

    fn import_pdf(bytes: Vec<u8>, preferences: WriterPreferences) {
        let scope = js_sys::global().unchecked_into::<DedicatedWorkerGlobalScope>();
        if let Err(error) = scrupulous_switcher::pdf_import::prepare_ocr_engine() {
            post_error(&scope, &error.to_string());
            return;
        }
        let mut snapshot = PdfImportSnapshot::default();
        let mut pages = Vec::new();
        let mut sent_image_revision = 0;
        let mut last_progress = Instant::now();
        let imported = scrupulous_switcher::decode_pdf_with_updates(&bytes, |event| {
            if let PdfImportEvent::ScreenplayPage {
                index, elements, ..
            } = &event
            {
                pages.extend(elements.iter().map(|element| (element.id, *index + 1)));
                return true;
            }
            if matches!(
                &event,
                PdfImportEvent::LayoutReady { .. }
                    | PdfImportEvent::ScanRecognition(_)
                    | PdfImportEvent::OrientationAttempts(_)
                    | PdfImportEvent::ScreenplayBodyStart { .. }
            ) {
                return true;
            }

            let publish_progress = match &event {
                PdfImportEvent::PageStarted { .. }
                | PdfImportEvent::PageImage { .. }
                | PdfImportEvent::PageFinished => true,
                PdfImportEvent::Stage(stage) => snapshot.stage != *stage,
                PdfImportEvent::Text { .. } => {
                    last_progress.elapsed() >= Duration::from_millis(150)
                }
                _ => false,
            };
            snapshot.apply(event);
            if !publish_progress {
                return true;
            }
            let send_image = snapshot.image_revision != sent_image_revision;
            if send_image {
                sent_image_revision = snapshot.image_revision;
            }
            post_progress(
                &scope,
                &snapshot,
                send_image.then_some(snapshot.image.as_deref()).flatten(),
            );
            last_progress = Instant::now();
            true
        });

        match imported {
            Ok(document) => {
                let prepared = Session::new(document)
                    .map_err(|error| error.to_string())
                    .and_then(|mut session| {
                        session.set_import_page_goal();
                        ScriptApp::prepare_imported_session_for_adoption(session, preferences)
                    });
                let result = prepared.and_then(|session| {
                    serde_json::to_string(&Completion {
                        document: session.document,
                        pages,
                    })
                    .map_err(|error| format!("Could not package imported PDF: {error}"))
                });
                match result {
                    Ok(result) => post_text(&scope, "done", "result", &result),
                    Err(error) => post_error(&scope, &error),
                }
            }
            Err(error) => post_error(&scope, &error.to_string()),
        }
    }

    fn post_progress(
        scope: &DedicatedWorkerGlobalScope,
        snapshot: &PdfImportSnapshot,
        image: Option<&PdfPreviewImage>,
    ) {
        let Ok(snapshot) = serde_json::to_string(snapshot) else {
            return;
        };
        let message = Object::new();
        let _ = Reflect::set(&message, &"kind".into(), &"progress".into());
        let _ = Reflect::set(&message, &"snapshot".into(), &snapshot.into());
        let transfer = Array::new();
        if let Some(image) = image {
            let pixels = Uint8Array::from(image.pixels.as_slice());
            let buffer = pixels.buffer();
            let _ = Reflect::set(&message, &"pixels".into(), buffer.as_ref());
            transfer.push(buffer.as_ref());
        }
        if transfer.length() > 0 {
            let _ = scope.post_message_with_transfer(message.as_ref(), transfer.as_ref());
        } else {
            let _ = scope.post_message(message.as_ref());
        }
    }

    fn post_text(scope: &DedicatedWorkerGlobalScope, kind: &str, key: &str, value: &str) {
        let message = Object::new();
        let _ = Reflect::set(&message, &"kind".into(), &kind.into());
        let _ = Reflect::set(&message, &key.into(), &value.into());
        let _ = scope.post_message(message.as_ref());
    }

    fn post_error(scope: &DedicatedWorkerGlobalScope, message: &str) {
        post_text(scope, "error", "message", message);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("This binary runs inside the Scrupulous web PDF worker.");
}

#[cfg(target_arch = "wasm32")]
fn main() {}
