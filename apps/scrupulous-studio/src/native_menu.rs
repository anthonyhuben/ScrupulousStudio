//! AppKit menus are installed only by the macOS desktop host, on its main thread.
use muda::{
    CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
    accelerator::{Accelerator, Code, Modifiers},
};
use scrupulous_studio_ui::{
    FileAction, FormatAction, IndexCardMode, MenuAction, MenuState, MenuToggle, ScriptApp,
    SplitView, ThemeMode,
};
use scrupulous_switcher::pdf::RasterPdfMode;
use std::sync::{
    Arc,
    mpsc::{self, Receiver},
};

enum Item {
    Plain(MenuItem),
    Check(CheckMenuItem),
}
impl Item {
    fn id(&self) -> &muda::MenuId {
        match self {
            Self::Plain(item) => item.id(),
            Self::Check(item) => item.id(),
        }
    }
    fn update(&self, state: MenuState) {
        match self {
            Self::Plain(item) => item.set_enabled(state.enabled),
            Self::Check(item) => {
                item.set_enabled(state.enabled);
                item.set_checked(state.checked);
            }
        }
    }
    fn checked_matches(&self, checked: bool) -> bool {
        match self {
            Self::Plain(_) => true,
            Self::Check(item) => item.is_checked() == checked,
        }
    }
}
struct Entry {
    item: Item,
    action: MenuAction,
    state: Option<MenuState>,
    shortcut: Option<Accelerator>,
}
pub struct NativeMenus {
    root: Menu,
    installed: bool,
    entries: Vec<Entry>,
    receiver: Receiver<muda::MenuId>,
}

fn key(code: Code) -> Option<Accelerator> {
    Some(Accelerator::new(Modifiers::META, code))
}
fn modified(modifiers: Modifiers, code: Code) -> Option<Accelerator> {
    Some(Accelerator::new(Modifiers::META | modifiers, code))
}
fn separator(menu: &Submenu) -> muda::Result<()> {
    menu.append(&PredefinedMenuItem::separator())
}

impl NativeMenus {
    pub fn new(ctx: &egui::Context, app: &ScriptApp) -> muda::Result<Self> {
        let (sender, receiver) = mpsc::channel();
        let mut menus = Self {
            root: Menu::new(),
            installed: false,
            entries: Vec::new(),
            receiver,
        };
        menus.build(app.mp4_export_available)?;
        menus.sync(app, ctx, false);
        menus.root.init_for_nsapp();
        menus.installed = true;
        let ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            if sender.send(event.id).is_ok() {
                ctx.request_repaint();
            }
        })));
        Ok(menus)
    }
    fn submenu(&self, title: &str) -> muda::Result<Submenu> {
        let menu = Submenu::new(title, true);
        self.root.append(&menu)?;
        Ok(menu)
    }
    fn item(
        &mut self,
        parent: &Submenu,
        title: &str,
        action: MenuAction,
        shortcut: Option<Accelerator>,
    ) -> muda::Result<()> {
        let item = MenuItem::new(title, true, shortcut);
        parent.append(&item)?;
        self.entries.push(Entry {
            item: Item::Plain(item),
            action,
            state: None,
            shortcut,
        });
        Ok(())
    }
    fn check(
        &mut self,
        parent: &Submenu,
        title: &str,
        action: MenuAction,
        shortcut: Option<Accelerator>,
    ) -> muda::Result<()> {
        let item = CheckMenuItem::new(title, true, false, shortcut);
        parent.append(&item)?;
        self.entries.push(Entry {
            item: Item::Check(item),
            action,
            state: None,
            shortcut,
        });
        Ok(())
    }
    fn build(&mut self, mp4_export_available: bool) -> muda::Result<()> {
        use MenuAction::*;
        let application = self.submenu("Scrupulous")?;
        self.item(&application, "About Scrupulous", About, None)?;
        separator(&application)?;
        application.append(&PredefinedMenuItem::services(None))?;
        separator(&application)?;
        application.append(&PredefinedMenuItem::hide(None))?;
        application.append(&PredefinedMenuItem::hide_others(None))?;
        application.append(&PredefinedMenuItem::show_all(None))?;
        separator(&application)?;
        self.item(
            &application,
            "Quit Scrupulous",
            File(FileAction::Quit),
            key(Code::KeyQ),
        )?;

        let file = self.submenu("File")?;
        self.item(
            &file,
            "New Screenplay",
            File(FileAction::New),
            key(Code::KeyN),
        )?;
        self.item(
            &file,
            "New Novel",
            File(FileAction::NewNovel),
            modified(Modifiers::SHIFT, Code::KeyN),
        )?;
        self.item(
            &file,
            "New Academic Writing",
            File(FileAction::NewAcademicWriting),
            None,
        )?;
        self.item(
            &file,
            "New Multi-Cam Sitcom",
            File(FileAction::NewMultiCamSitcom),
            None,
        )?;
        self.item(
            &file,
            "New Storyboard",
            File(FileAction::NewStoryboard),
            None,
        )?;
        self.item(
            &file,
            "New Pitch Deck",
            File(FileAction::NewPitchDeck),
            None,
        )?;
        self.item(
            &file,
            "New Subtitle Track",
            File(FileAction::NewSubtitles),
            None,
        )?;
        self.item(
            &file,
            "Open Script…",
            File(FileAction::Open),
            key(Code::KeyO),
        )?;
        self.item(&file, "Open Project…", File(FileAction::OpenProject), None)?;
        self.item(&file, "Sample Screenplay", File(FileAction::Sample), None)?;
        separator(&file)?;
        self.item(&file, "Save", File(FileAction::Save), key(Code::KeyS))?;
        self.item(
            &file,
            "Save Script As…",
            File(FileAction::SaveAs),
            modified(Modifiers::SHIFT, Code::KeyS),
        )?;
        self.item(&file, "Save Project", File(FileAction::SaveProject), None)?;
        self.item(
            &file,
            "Choose Library Folder…",
            File(FileAction::OpenTranscriptionFolder),
            None,
        )?;
        self.item(
            &file,
            "Reload Library Folder",
            File(FileAction::ReloadTranscriptionFolder),
            None,
        )?;
        self.item(
            &file,
            "Export Search Results…",
            File(FileAction::ExportTranscriptionResults),
            None,
        )?;
        self.item(&file, "Backup Vault…", File(FileAction::BackupVault), None)?;
        self.item(&file, "Recover Workspace", File(FileAction::Recover), None)?;
        separator(&file)?;
        let import = Submenu::new("Import", true);
        file.append(&import)?;
        self.item(
            &import,
            scrupulous_switcher::ImportFormat::AnySupported.label(),
            File(FileAction::ImportFormat(
                scrupulous_switcher::ImportFormat::AnySupported,
            )),
            None,
        )?;
        separator(&import)?;
        self.item(
            &import,
            "SVG Drawing…",
            File(FileAction::ImportStoryboardSvg),
            None,
        )?;
        separator(&import)?;
        for (label, formats) in scrupulous_switcher::ImportFormat::GROUPS {
            let group = Submenu::new(*label, true);
            import.append(&group)?;
            if *label == "Video and subtitles" {
                self.item(
                    &group,
                    "Video and Timed Text Subtitles",
                    File(FileAction::ImportSubtitleVideo),
                    None,
                )?;
                separator(&group)?;
            }
            for fmt in *formats {
                self.item(
                    &group,
                    fmt.label(),
                    File(FileAction::ImportFormat(*fmt)),
                    None,
                )?;
            }
            if *label == "PDF tools" {
                separator(&group)?;
                self.item(
                    &group,
                    "Add PDF Import Correction…",
                    File(FileAction::AddPdfDebugCorrection),
                    None,
                )?;
            }
        }
        let export = Submenu::new("Export", true);
        file.append(&export)?;
        self.item(
            &export,
            "Export PDF…",
            File(FileAction::Export("pdf")),
            key(Code::KeyP),
        )?;
        for mode in [RasterPdfMode::AntiAi, RasterPdfMode::ImageBased] {
            self.item(
                &export,
                &format!("{}…", mode.export_title()),
                File(FileAction::ExportRasterPdf(mode)),
                None,
            )?;
        }
        if mp4_export_available {
            self.item(
                &export,
                "Export MP4 Video…",
                File(FileAction::ExportMp4Video),
                None,
            )?;
        }
        self.item(
            &export,
            "Export SubRip Subtitles (.srt)…",
            File(FileAction::Export("srt")),
            None,
        )?;
        self.item(
            &export,
            "Export WebVTT Subtitles (.vtt)…",
            File(FileAction::Export("vtt")),
            None,
        )?;
        self.item(
            &export,
            "Export Advanced SubStation Alpha (.ass)…",
            File(FileAction::Export("ass")),
            None,
        )?;
        self.item(
            &export,
            "Export SubStation Alpha (.ssa)…",
            File(FileAction::Export("ssa")),
            None,
        )?;
        separator(&export)?;
        self.item(
            &export,
            "SVG Drawing…",
            File(FileAction::ExportStoryboardSvg),
            None,
        )?;
        separator(&export)?;
        for (label, formats) in scrupulous_switcher::ExportFormat::ALL_GROUPS {
            let group = Submenu::new(*label, true);
            export.append(&group)?;
            for fmt in *formats {
                self.item(
                    &group,
                    fmt.label(),
                    File(FileAction::ExportFormat(*fmt)),
                    None,
                )?;
            }
            if *label == "Production" {
                separator(&group)?;
                self.item(
                    &group,
                    "Export Production CSV…",
                    File(FileAction::ExportSchedule),
                    None,
                )?;
            }
        }
        separator(&file)?;
        self.item(
            &file,
            "Close Tab",
            File(FileAction::CloseDocument),
            key(Code::KeyW),
        )?;

        let edit = self.submenu("Edit")?;
        self.item(&edit, "Undo", Undo, key(Code::KeyZ))?;
        self.item(&edit, "Redo", Redo, modified(Modifiers::SHIFT, Code::KeyZ))?;
        separator(&edit)?;
        self.item(&edit, "Cut", Cut, key(Code::KeyX))?;
        self.item(&edit, "Copy", Copy, key(Code::KeyC))?;
        self.item(&edit, "Copy as Fountain Text", CopyFountain, None)?;
        self.item(&edit, "Paste Fountain Text", PasteFountain, None)?;
        self.item(&edit, "Copy as Plain Text", CopyPlainText, None)?;
        self.item(&edit, "Select All", SelectAll, key(Code::KeyA))?;
        separator(&edit)?;
        self.item(&edit, "Emojis…", Emojis, None)?;
        separator(&edit)?;
        self.item(&edit, "Find…", Find, key(Code::KeyF))?;
        self.item(&edit, "Find and Replace…", Find, None)?;

        let view = self.submenu("View")?;
        self.check(
            &view,
            "Writing View (Normal)",
            View(scrupulous_studio_ui::View::Writing),
            modified(Modifiers::ALT, Code::Digit1),
        )?;
        self.check(
            &view,
            "Page View",
            View(scrupulous_studio_ui::View::Pages),
            None,
        )?;
        self.check(
            &view,
            "Index Cards",
            Cards(IndexCardMode::Script),
            modified(Modifiers::ALT, Code::Digit2),
        )?;
        self.check(
            &view,
            "Index Cards – Summary",
            Cards(IndexCardMode::Summary),
            None,
        )?;
        let columns = Submenu::new("Cards Across", true);
        view.append(&columns)?;
        for count in 1..=9 {
            self.check(&columns, &count.to_string(), CardsAcross(count), None)?;
        }
        self.check(
            &view,
            "Beat Board",
            View(scrupulous_studio_ui::View::Board),
            modified(Modifiers::ALT, Code::Digit3),
        )?;
        self.check(&view, "Grid Snapping", Toggle(MenuToggle::GridSnap), None)?;
        self.check(
            &view,
            "Scene Mapping",
            View(scrupulous_studio_ui::View::SceneMapping),
            None,
        )?;
        self.item(&view, "Arrange in Script Order", ArrangeSceneMappings, None)?;
        self.check(
            &view,
            "Writing Stats and Reports",
            View(scrupulous_studio_ui::View::Reports),
            modified(Modifiers::ALT, Code::Digit4),
        )?;
        self.check(
            &view,
            "Transcription Library",
            View(scrupulous_studio_ui::View::TranscriptionLibrary),
            None,
        )?;
        self.check(
            &view,
            "Subtitle Editor",
            View(scrupulous_studio_ui::View::SubtitleEditor),
            None,
        )?;
        self.check(
            &view,
            "Title Page",
            View(scrupulous_studio_ui::View::TitlePage),
            None,
        )?;
        self.check(
            &view,
            "Welcome",
            View(scrupulous_studio_ui::View::Home),
            None,
        )?;
        self.check(
            &view,
            "Projects",
            View(scrupulous_studio_ui::View::Projects),
            None,
        )?;
        separator(&view)?;
        let split = Submenu::new("Split View", true);
        view.append(&split)?;
        for (title, value) in [
            ("No Split", SplitView::None),
            ("Split Vertically", SplitView::Vertical),
            ("Split Horizontally", SplitView::Horizontal),
        ] {
            self.check(&split, title, Split(value), None)?;
        }
        separator(&view)?;
        self.check(
            &view,
            "Show Invisibles",
            Toggle(MenuToggle::Invisibles),
            key(Code::KeyJ),
        )?;
        self.check(
            &view,
            "Focus Mode",
            Toggle(MenuToggle::FocusMode),
            modified(Modifiers::SHIFT, Code::KeyF),
        )?;
        self.check(
            &view,
            "Console",
            Toggle(MenuToggle::Console),
            Some(Accelerator::new(Modifiers::CONTROL, Code::Backquote)),
        )?;
        for (title, value) in [
            ("Inspector", MenuToggle::Inspector),
            (
                scrupulous_studio_ui::AI_WORKSTATION_NAME,
                MenuToggle::AiWorkstation,
            ),
            (
                "Local Subtitle Transcription",
                MenuToggle::SubtitleTranscription,
            ),
            ("Outliner Timeline", MenuToggle::OutlinerToolbar),
            ("Ruler", MenuToggle::Ruler),
        ] {
            self.check(&view, title, Toggle(value), None)?;
        }
        let appearance = Submenu::new("Theme and Appearance", true);
        self.check(
            &view,
            "Typewriter Mode",
            Toggle(MenuToggle::Typewriter),
            modified(Modifiers::SHIFT, Code::KeyT),
        )?;
        self.item(&view, "Typewriter Settings…", TypewriterSettings, None)?;
        self.check(&view, "Soundscapes", Toggle(MenuToggle::Soundscapes), None)?;
        self.item(&view, "Soundscapes Settings…", SoundscapesSettings, None)?;
        self.item(&view, "Customize Cursor…", CustomizeCursor, None)?;
        let cursor_menu = Submenu::new("Cursor Style", true);
        view.append(&cursor_menu)?;
        for style in scrupulous_studio_ui::CursorStyle::ALL {
            self.check(&cursor_menu, style.label(), SetCursorStyle(style), None)?;
        }
        separator(&cursor_menu)?;
        self.item(&cursor_menu, "Customize Cursor…", CustomizeCursor, None)?;
        view.append(&appearance)?;
        self.item(&appearance, "Themes…", Themes, None)?;
        separator(&appearance)?;
        for mode in ThemeMode::ALL {
            self.check(&appearance, mode.label(), Appearance(mode), None)?;
        }

        let format = self.submenu("Format")?;
        self.item(
            &format,
            "Elements Settings…",
            Elements,
            modified(Modifiers::ALT, Code::KeyE),
        )?;
        self.item(&format, "SmartType Settings…", SmartTypes, None)?;
        separator(&format)?;
        self.check(&format, "Dual Dialogue", DualDialogue, key(Code::KeyD))?;
        separator(&format)?;
        let font = Submenu::new("Font Style", true);
        format.append(&font)?;
        for (title, value, shortcut) in [
            ("Bold", FormatAction::Bold, key(Code::KeyB)),
            ("Italic", FormatAction::Italic, key(Code::KeyI)),
            ("Underline", FormatAction::Underline, key(Code::KeyU)),
            ("Strikethrough", FormatAction::Strikethrough, None),
            ("Change Case", FormatAction::ChangeCase, None),
        ] {
            self.item(&font, title, Format(value), shortcut)?;
        }
        let element = Submenu::new("Change Element to", true);
        format.append(&element)?;
        let insert = self.submenu("Insert")?;
        for (name, code) in [
            ("Scene Heading", Code::Digit1),
            ("Action", Code::Digit2),
            ("Character", Code::Digit3),
            ("Parenthetical", Code::Digit4),
            ("Dialogue", Code::Digit5),
            ("Transition", Code::Digit6),
            ("Shot", Code::Digit7),
            ("Cast List", Code::Digit8),
            ("New Act", Code::Digit9),
            ("General", Code::Digit0),
        ] {
            self.item(&element, name, SetElement(name), key(code))?;
            self.item(&insert, &format!("New {name}"), InsertElement(name), None)?;
        }
        for name in [
            "Part Heading",
            "Chapter Title",
            "Chapter Subtitle",
            "First Paragraph",
            "Body Text",
            "Poetry / Verse",
            "Flush Paragraph",
            "Scene Break",
            "Block Quote",
            "Epigraph",
            "Attribution",
            "Dedication",
            "The End",
            "Note",
        ] {
            self.item(&element, name, SetElement(name), None)?;
            self.item(&insert, &format!("New {name}"), InsertElement(name), None)?;
        }
        separator(&insert)?;
        self.item(
            &insert,
            "Add Alt",
            AddAlternateDialogue,
            modified(Modifiers::SHIFT, Code::Period),
        )?;
        self.item(&insert, "Remove Alt", RemoveAlternateDialogue, None)?;
        self.item(&insert, "New Beat", NewBeat, None)?;
        self.item(&insert, "New Scene", NewScene, None)?;
        self.item(&insert, "Page Break", PageBreak, key(Code::Enter))?;
        self.item(
            &insert,
            "Title Page",
            View(scrupulous_studio_ui::View::TitlePage),
            None,
        )?;

        let document = self.submenu("Document")?;
        self.item(&document, "Writer’s Preferences…", WriterPreferences, None)?;
        self.item(&document, "Header and Footer…", HeaderFooter, None)?;
        separator(&document)?;
        self.item(
            &document,
            "Edit Title Page…",
            View(scrupulous_studio_ui::View::TitlePage),
            None,
        )?;
        self.check(
            &document,
            "Include Title Page in Exports",
            IncludeTitle,
            None,
        )?;

        let tools = self.submenu("Tools")?;
        self.item(
            &tools,
            "Mores and Continues…",
            MenuAction::MoreContinues,
            None,
        )?;
        separator(&tools)?;
        self.item(&tools, "Gender Analysis…", GenderAnalysis, None)?;
        self.item(&tools, "Table Read…", TableRead, None)?;
        self.item(&tools, "Rename Character…", RenameCharacter, None)?;
        self.item(&tools, "Map Appearances by Scene…", AppearanceMap, None)?;
        self.item(&tools, "Names Database…", NamesDatabase, None)?;
        self.item(
            &tools,
            "Dictionary and Thesaurus…",
            DictionaryThesaurus,
            modified(Modifiers::SHIFT, Code::KeyD),
        )?;
        separator(&tools)?;
        self.item(
            &tools,
            "Spelling and Grammar Check",
            Proofing,
            Some(Accelerator::new(Modifiers::empty(), Code::F7)),
        )?;
        separator(&tools)?;
        for (title, toggle) in [
            ("Check Spelling as you type", MenuToggle::Spelling),
            ("Check Grammar as you type", MenuToggle::Grammar),
            ("Ignore words in UPPERCASE", MenuToggle::IgnoreUppercase),
            ("Ignore words with numbers", MenuToggle::IgnoreNumbers),
        ] {
            self.check(&tools, title, Toggle(toggle), None)?;
        }
        separator(&tools)?;
        self.item(&tools, "Writing Sprint Timer…", Sprint, None)?;

        let production = self.submenu("Production")?;
        use scrupulous_studio_ui::ProductionAction as P;
        self.item(
            &production,
            "Scene Numbers…",
            Production(P::SceneNumbers),
            None,
        )?;
        self.item(
            &production,
            "Edit Scene Number…",
            Production(P::EditSceneNumber),
            modified(Modifiers::SHIFT, Code::KeyJ),
        )?;
        self.check(
            &production,
            "Lock Scene Numbers",
            Production(P::LockScenes),
            None,
        )?;
        self.item(
            &production,
            "Unlock Scene Numbers",
            Production(P::UnlockScenes),
            None,
        )?;
        self.item(
            &production,
            "Omit / Restore Scene",
            Production(P::OmitScene),
            None,
        )?;
        separator(&production)?;
        self.item(&production, "Revisions…", Production(P::Revisions), None)?;
        self.check(
            &production,
            "Revision Mode",
            Production(P::RevisionMode),
            None,
        )?;
        self.item(
            &production,
            "Mark Revised",
            Production(P::Mark),
            key(Code::BracketRight),
        )?;
        self.item(
            &production,
            "Clear Revised",
            Production(P::Clear),
            key(Code::BracketLeft),
        )?;
        self.item(
            &production,
            "Clear All Revisions",
            Production(P::ClearAll),
            None,
        )?;
        self.item(
            &production,
            "Go to Next Revision",
            Production(P::Next),
            modified(Modifiers::SHIFT, Code::KeyR),
        )?;
        self.item(
            &production,
            "Go to Previous Revision",
            Production(P::Previous),
            None,
        )?;
        separator(&production)?;
        self.item(&production, "Lock Pages", Production(P::LockPages), None)?;
        self.item(
            &production,
            "Lock A Pages",
            Production(P::LockInsertedPages),
            None,
        )?;
        self.item(
            &production,
            "Unlock A Pages",
            Production(P::UnlockInsertedPages),
            None,
        )?;
        self.item(
            &production,
            "Unlock All Pages",
            Production(P::UnlockAllPages),
            None,
        )?;
        let locking = Submenu::new("Locking Tools", true);
        production.append(&locking)?;
        for (label, action) in [
            ("Relock Pages…", P::RelockPages),
            ("Adjust Locked Page…", P::AdjustLockedPage),
            ("Edit Locked Page Number…", P::EditLockedPageNumber),
            ("Lock New Page…", P::LockNewPage),
            ("Unlock Page", P::UnlockPage),
        ] {
            self.item(&locking, label, Production(action), None)?;
        }
        separator(&production)?;
        self.item(
            &production,
            "Shooting Schedule",
            View(scrupulous_studio_ui::View::Schedule),
            None,
        )?;
        self.item(
            &production,
            "Breakdown Reports",
            View(scrupulous_studio_ui::View::Reports),
            None,
        )?;
        let window = self.submenu("Window")?;
        window.append(&PredefinedMenuItem::minimize(None))?;
        window.append(&PredefinedMenuItem::maximize(None))?;
        self.item(
            &window,
            "Enter Full Screen",
            Fullscreen,
            modified(Modifiers::CONTROL, Code::KeyF),
        )?;
        window.set_as_windows_menu_for_nsapp();
        let help = self.submenu("Help")?;
        self.item(&help, "About Scrupulous", About, None)?;
        help.set_as_help_menu_for_nsapp();
        Ok(())
    }
    pub fn poll(&mut self, app: &mut ScriptApp, ctx: &egui::Context, pending: bool) {
        let ids: Vec<_> = self.receiver.try_iter().collect();
        for id in ids {
            if !pending {
                let action = self
                    .entries
                    .iter()
                    .find(|entry| entry.item.id() == &id)
                    .map(|entry| entry.action);
                if let Some(action) = action {
                    app.run_menu_action(action, ctx);
                }
            }
        }
    }
    pub fn sync(&mut self, app: &ScriptApp, ctx: &egui::Context, pending: bool) {
        for entry in &mut self.entries {
            if let MenuAction::SetElement(name) = entry.action
                && let Item::Plain(item) = &entry.item
            {
                let shortcut = app.menu_element_shortcut(name).and_then(|digit| {
                    [
                        Code::Digit0,
                        Code::Digit1,
                        Code::Digit2,
                        Code::Digit3,
                        Code::Digit4,
                        Code::Digit5,
                        Code::Digit6,
                        Code::Digit7,
                        Code::Digit8,
                        Code::Digit9,
                    ]
                    .get(usize::from(digit))
                    .copied()
                    .and_then(key)
                });
                if shortcut != entry.shortcut {
                    if let Err(error) = item.set_accelerator(shortcut) {
                        eprintln!("Cannot update element menu shortcut: {error}");
                    } else {
                        entry.shortcut = shortcut;
                    }
                }
            }
            let mut state = app.menu_action_state(entry.action, ctx);
            state.enabled &= !pending;
            if entry.state != Some(state) || !entry.item.checked_matches(state.checked) {
                entry.item.update(state);
                if entry.action == MenuAction::Fullscreen
                    && let Item::Plain(item) = &entry.item
                {
                    item.set_text(if state.checked {
                        "Exit Full Screen"
                    } else {
                        "Enter Full Screen"
                    });
                }
                entry.state = Some(state);
            }
        }
    }
}
impl Drop for NativeMenus {
    fn drop(&mut self) {
        if self.installed {
            MenuEvent::set_event_handler(None);
            self.root.remove_for_nsapp();
        }
    }
}
