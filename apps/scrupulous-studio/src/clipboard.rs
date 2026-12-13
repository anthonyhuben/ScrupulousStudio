use scrupulous_switcher::clipboard::{self, ClipboardText};

#[derive(Default)]
pub struct Clipboard {
    #[cfg(target_os = "macos")]
    board: Option<objc2::rc::Retained<objc2_app_kit::NSPasteboard>>,
    #[cfg(not(target_os = "macos"))]
    clipboard: Option<arboard::Clipboard>,
}

impl Clipboard {
    pub fn read(&mut self, expected_text: &str) -> Option<clipboard::DetectedPaste> {
        #[cfg(target_os = "macos")]
        {
            use objc2_app_kit::NSPasteboard;
            use objc2_foundation::NSString;
            let board = self
                .board
                .get_or_insert_with(NSPasteboard::generalPasteboard);
            objc2::rc::autoreleasepool(|_| {
                let generation = board.changeCount();
                let plain = board
                    .stringForType(&NSString::from_str("public.utf8-plain-text"))?
                    .to_string();
                if plain.replace("\r\n", "\n") != expected_text.replace("\r\n", "\n") {
                    return None;
                }
                let html = board
                    .stringForType(&NSString::from_str("public.html"))
                    .map(|html| html.to_string());
                let rtf = board
                    .dataForType(&NSString::from_str("public.rtf"))
                    .filter(|data| data.len() <= scrupulous_studio_doc::MAX_FILE_BYTES)
                    .map(|data| data.to_vec());
                let source = clipboard::detect(&plain, html.as_deref(), rtf.as_deref());
                (generation == board.changeCount()).then_some(source)
            })
        }
        #[cfg(not(target_os = "macos"))]
        {
            if self.clipboard.is_none() {
                self.clipboard = arboard::Clipboard::new().ok();
            }
            let board = self.clipboard.as_mut()?;
            let plain = board.get_text().ok()?;
            if plain.replace("\r\n", "\n") != expected_text.replace("\r\n", "\n") {
                return None;
            }
            let html = board.get().html().ok();
            Some(clipboard::detect(&plain, html.as_deref(), None))
        }
    }

    pub fn write(&mut self, content: &ClipboardText) -> bool {
        #[cfg(target_os = "macos")]
        {
            use objc2_app_kit::NSPasteboard;
            use objc2_foundation::{NSData, NSString};
            let board = self
                .board
                .get_or_insert_with(NSPasteboard::generalPasteboard);
            objc2::rc::autoreleasepool(|_| {
                board.clearContents();
                let plain = board.setString_forType(
                    &NSString::from_str(&content.text),
                    &NSString::from_str("public.utf8-plain-text"),
                );
                let html = board.setString_forType(
                    &NSString::from_str(&content.html),
                    &NSString::from_str("public.html"),
                );
                let rtf = board.setData_forType(
                    Some(&NSData::with_bytes(content.rtf.as_bytes())),
                    &NSString::from_str("public.rtf"),
                );
                plain && (html || rtf)
            })
        }
        #[cfg(not(target_os = "macos"))]
        {
            if self.clipboard.is_none() {
                self.clipboard = arboard::Clipboard::new().ok();
            }
            self.clipboard
                .as_mut()
                .is_some_and(|board| board.set_html(&content.html, Some(&content.text)).is_ok())
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use objc2_app_kit::NSPasteboard;
    use objc2_foundation::{NSData, NSString};

    #[test]
    #[ignore = "requires a running macOS pasteboard service"]
    fn native_rich_clipboard_round_trip_and_rtf_fallback() {
        objc2::rc::autoreleasepool(|_| {
            let board = NSPasteboard::pasteboardWithUniqueName();
            let mut bridge = Clipboard {
                board: Some(board.clone()),
            };
            let emoji = "👩🏽‍💻 ❤️ 🇨🇦";
            let document = scrupulous_switcher::fountain::read(&format!(
                "!**Café** _under_ *italic* ~~gone~~ {emoji}"
            ))
            .unwrap();
            let content = clipboard::write(&document);
            assert!(content.text.contains(emoji));
            assert!(bridge.write(&content));
            assert!(
                board
                    .stringForType(&NSString::from_str("public.html"))
                    .is_some()
            );
            assert!(
                board
                    .dataForType(&NSString::from_str("public.rtf"))
                    .is_some()
            );
            let detected = bridge.read(&content.text).unwrap();
            assert_eq!(detected.source, clipboard::PasteSource::ScrupulousStudio);
            let source = detected.fountain.unwrap();
            assert!(source.contains("**Café**"));
            assert!(source.contains(emoji));
            assert!(bridge.read("a different clipboard snapshot").is_none());
            board.clearContents();
            board.setString_forType(
                &NSString::from_str(&content.text),
                &NSString::from_str("public.utf8-plain-text"),
            );
            board.setData_forType(
                Some(&NSData::with_bytes(content.rtf.as_bytes())),
                &NSString::from_str("public.rtf"),
            );
            let detected = bridge.read(&content.text).unwrap();
            assert_eq!(detected.source, clipboard::PasteSource::RichText);
            let source = detected.fountain.unwrap();
            for text in ["**Café**", "_under_", "*italic*", "~~gone~~", emoji] {
                assert!(source.contains(text), "{source}");
            }
            board.clearContents();
        });
    }
}
