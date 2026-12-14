use super::{QuickQueryMutation, concise, marked_answer};
use crate::ScriptApp;
use scrupulous_studio_doc::{Id, Paragraph};
use std::{
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
};

/// Optional host service for the local Quick Query model.
pub trait QuickQueryProvider: Send + Sync + 'static {
    fn enabled(&self) -> bool;
    fn set_enabled(&self, enabled: bool) -> Result<(), String>;
    fn installed(&self) -> bool;
    fn download_size(&self) -> u64;
    fn download(
        &self,
        cancelled: &AtomicBool,
        progress: &(dyn Fn(u64) + Sync),
    ) -> Result<(), String>;
    fn answer(&self, question: String, cancelled: &AtomicBool) -> Result<Option<String>, String>;
}

#[derive(Default)]
pub(crate) struct QuickQueryFacts {
    provider: Option<Arc<dyn QuickQueryProvider>>,
    enabled: bool,
    pub(crate) settings_open: bool,
    error: Option<String>,
    download: Option<Download>,
    pending: Option<PendingAnswer>,
}

struct Job<T> {
    result: Receiver<Result<T, String>>,
    cancelled: Arc<AtomicBool>,
}

impl<T: Send + 'static> Job<T> {
    fn start(
        ctx: &egui::Context,
        task: impl FnOnce(&AtomicBool) -> Result<T, String> + Send + 'static,
    ) -> Result<Self, String> {
        let (send, result) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancel = Arc::clone(&cancelled);
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("scrupulous-quick-query".into())
            .spawn(move || {
                let _ = send.send(task(&cancel));
                ctx.request_repaint();
            })
            .map_err(|error| error.to_string())?;
        Ok(Self { result, cancelled })
    }

    fn poll(&self) -> Option<Result<T, String>> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("The local model worker stopped.".into())),
        }
    }
}

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

struct Download {
    job: Job<()>,
    bytes: Arc<AtomicU64>,
}

struct PendingAnswer {
    document: Id,
    paragraph: Id,
    original: String,
    line: Range<usize>,
    job: Job<Option<String>>,
}

impl QuickQueryFacts {
    pub(crate) fn available(&self) -> bool {
        self.provider.is_some()
    }

    pub(crate) fn ready(&self) -> bool {
        self.enabled
            && self
                .provider
                .as_ref()
                .is_some_and(|provider| provider.installed())
    }

    pub(crate) fn waiting(&self, document: Id, paragraph: Id) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|pending| pending.document == document && pending.paragraph == paragraph)
    }

    pub(crate) fn cancel_answer(&mut self) {
        self.pending = None;
    }

    fn unavailable_message(&self) -> &'static str {
        match (&self.provider, self.enabled) {
            (None, _) => "The Quick Query model is available in the desktop app.",
            (_, false) => "Use /fact settings to enable the local model.",
            _ => "Use /fact settings to download the local model.",
        }
    }
}

impl ScriptApp {
    pub fn set_quick_query_provider(&mut self, provider: impl QuickQueryProvider) {
        self.quick_query_facts = QuickQueryFacts {
            enabled: provider.enabled(),
            provider: Some(Arc::new(provider)),
            ..Default::default()
        };
    }

    pub(crate) fn start_quick_query_fact(
        &mut self,
        paragraph: &Paragraph,
        line: Range<usize>,
        question: String,
        ctx: &egui::Context,
    ) -> Option<(Id, usize)> {
        let facts = &mut self.quick_query_facts;
        let provider = facts.provider.clone().filter(|_| facts.ready());
        let message = if let Some(provider) = provider {
            if facts.waiting(self.active_document, paragraph.id)
                && facts.pending.as_ref().is_some_and(|pending| {
                    pending.original == paragraph.text && pending.line == line
                })
            {
                return None;
            }
            match Job::start(ctx, move |cancelled| provider.answer(question, cancelled)) {
                Ok(job) => {
                    facts.pending = Some(PendingAnswer {
                        document: self.active_document,
                        paragraph: paragraph.id,
                        original: paragraph.text.clone(),
                        line,
                        job,
                    });
                    self.status = "Quick Query is checking the local model".into();
                    ctx.request_repaint();
                    return None;
                }
                Err(_) => "The local model could not start. Try again.",
            }
        } else {
            facts.unavailable_message()
        };
        self.apply_quick_query_mutation(
            paragraph,
            QuickQueryMutation::Answer {
                line,
                answer: marked_answer(message, None),
            },
        )
    }

    pub(crate) fn poll_quick_query_facts(&mut self, ctx: &egui::Context) {
        let facts = &mut self.quick_query_facts;
        if let Some(result) = facts
            .download
            .as_ref()
            .and_then(|download| download.job.poll())
        {
            facts.download = None;
            facts.error = result.err();
        }
        let Some(pending) = facts.pending.as_ref() else {
            return;
        };
        let Some(paragraph) = self
            .session
            .document
            .paragraph(pending.paragraph)
            .filter(|p| pending.document == self.active_document && p.text == pending.original)
        else {
            facts.cancel_answer();
            return;
        };
        let Some(result) = pending.job.poll() else {
            return;
        };
        let paragraph = paragraph.clone();
        let line = pending.line.clone();
        facts.cancel_answer();

        let (answer, source) = match result {
            Ok(Some(text)) => (concise(&text, 280), Some("Local model · unverified")),
            Ok(None) => (
                "The local model could not answer this confidently.".into(),
                None,
            ),
            Err(_) => ("The local model could not finish. Try again.".into(), None),
        };
        let selected = self.session.selected;
        let editor_id = egui::Id::unique(("paragraph", paragraph.id));
        let request_end = paragraph.text[..line.end].chars().count();
        let caret_at_request = ctx.memory(|memory| memory.has_focus(editor_id))
            && egui::text_edit::TextEditState::load(ctx, editor_id)
                .and_then(|state| state.cursor.char_range())
                .is_some_and(|range| {
                    range.primary.index.0 == request_end && range.secondary.index.0 == request_end
                });
        if let Some((target, offset)) = self.apply_quick_query_mutation(
            &paragraph,
            QuickQueryMutation::Answer {
                line,
                answer: marked_answer(&answer, source),
            },
        ) {
            if caret_at_request {
                self.finish_quick_query_focus(ctx, paragraph.id, target, offset);
            } else {
                self.session.select(selected);
            }
        }
    }

    pub(crate) fn quick_query_settings(&mut self, ctx: &egui::Context) {
        if !self.quick_query_facts.settings_open {
            return;
        }
        let font = self.palette().muted;
        let facts = &mut self.quick_query_facts;
        let controls = &mut self.control_rects;
        let Some(provider) = facts.provider.clone() else {
            facts.settings_open = false;
            return;
        };
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::unique("quick-query-settings")).show(ctx, |ui| {
            ui.set_max_width(360.0);
            ui.heading("Quick Query");
            let enable = ui.checkbox(&mut facts.enabled, "Use the local fact model");
            controls.insert("Quick Query Enable Model".into(), enable.rect);
            if enable.changed() {
                if let Err(error) = provider.set_enabled(facts.enabled) {
                    facts.enabled = !facts.enabled;
                    facts.error = Some(error);
                } else {
                    facts.error = None;
                    if !facts.enabled {
                        facts.download = None;
                        facts.cancel_answer();
                    }
                }
            }
            ui.label("Bundled dictionaries answer first. The model runs on this device and can be wrong.");
            if let Some(download) = &facts.download {
                let progress = download.bytes.load(Ordering::Relaxed) as f32 / provider.download_size() as f32;
                ui.add(egui::ProgressBar::new(progress).show_percentage());
                if ui.button("Cancel download").clicked() {
                    facts.download = None;
                }
            } else if provider.installed() {
                ui.label(egui::RichText::new("Model installed").color(font));
            } else {
                let mb = provider.download_size() as f64 / 1_000_000.0;
                let download = ui.add_enabled(
                    facts.enabled,
                    egui::Button::new(format!("Download model · {mb:.0} MB")),
                );
                controls.insert("Quick Query Download Model".into(), download.rect);
                if download.clicked() {
                    let bytes = Arc::new(AtomicU64::new(0));
                    let progress = Arc::clone(&bytes);
                    let repaint = ctx.clone();
                    match Job::start(ctx, move |cancelled| {
                        provider.download(cancelled, &|received| {
                            progress.store(received, Ordering::Relaxed);
                            repaint.request_repaint();
                        })
                    }) {
                        Ok(job) => {
                            facts.error = None;
                            facts.download = Some(Download { job, bytes });
                        }
                        Err(error) => facts.error = Some(error),
                    }
                }
            }
            if let Some(error) = &facts.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            let done = ui.button("Done");
            controls.insert("Quick Query Done".into(), done.rect);
            close = done.clicked();
        });
        if close || modal.should_close() {
            facts.settings_open = false;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use scrupulous_studio_engine::{Command, Session};

    #[test]
    fn pending_answer_is_discarded_after_the_request_is_edited() {
        let mut app = ScriptApp::new(Session::blank());
        let paragraph = app.session.selected;
        let original = "/Who invented the telephone?".to_owned();
        let (send, result) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        app.quick_query_facts.pending = Some(PendingAnswer {
            document: app.active_document,
            paragraph,
            line: 0..original.len(),
            original,
            job: Job {
                result,
                cancelled: Arc::clone(&cancelled),
            },
        });
        app.session
            .execute(Command::SetText {
                id: paragraph,
                text: "Keep this edit.".into(),
            })
            .unwrap();
        send.send(Ok(Some("Alexander Graham Bell.".into())))
            .unwrap();
        app.poll_quick_query_facts(&egui::Context::default());

        assert_eq!(
            app.session.document.paragraph(paragraph).unwrap().text,
            "Keep this edit."
        );
        assert!(
            !app.quick_query_facts
                .waiting(app.active_document, paragraph)
        );
        assert!(cancelled.load(Ordering::Relaxed));
    }
}
