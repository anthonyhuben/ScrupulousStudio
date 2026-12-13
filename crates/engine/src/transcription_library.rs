//! Read-only folder collections and text search for transcriptions and documents.
use crate::{Error, Result};
use regex::{Regex, RegexBuilder};
use scrupulous_switcher::subtitle::{self, SubtitleCue};
use std::{
    ops::Range,
    path::{Path, PathBuf},
};

pub struct Transcription {
    pub path: PathBuf,
    cues: Vec<SubtitleCue>,
    text: String,
    cue_offsets: Vec<usize>,
    duration_ms: u64,
    timed: bool,
}

impl Transcription {
    pub fn supports_path(path: &Path) -> bool {
        let extension = scrupulous_switcher::extension(path);
        extension == "scrupulous-subs"
            || subtitle::is_supported_extension(&extension)
            || matches!(
                extension.as_str(),
                "scrupulous-recovery" | "tex" | "typ" | "adoc" | "asciidoc"
            )
            || (scrupulous_switcher::ALL_SUPPORTED_EXTENSIONS.contains(&extension.as_str())
                && !matches!(extension.as_str(), "scrupulous-project" | "png" | "cbz"))
    }

    pub fn cues(&self) -> &[SubtitleCue] {
        &self.cues
    }

    pub fn duration_ms(&self) -> u64 {
        self.duration_ms
    }

    pub fn has_timing(&self) -> bool {
        self.timed
    }

    pub fn cue_index(&self, start_ms: u64, end_ms: u64, text: &str) -> Option<usize> {
        let first = self.cues.partition_point(|cue| cue.start_ms < start_ms);
        self.cues[first..]
            .iter()
            .take_while(|cue| cue.start_ms == start_ms)
            .position(|cue| cue.end_ms == end_ms && cue.text == text)
            .map(|offset| first + offset)
    }

    /// Reads a subtitle track or converts an imported document to searchable text segments.
    pub fn read(path: PathBuf, bytes: &[u8]) -> Result<Option<Self>> {
        if !Self::supports_path(&path) {
            return Ok(None);
        }
        let max_bytes = scrupulous_switcher::max_input_bytes(&path);
        if bytes.len() > max_bytes {
            return Err(Error::Invalid(format!(
                "File exceeds the {} MiB import limit",
                max_bytes / (1024 * 1024)
            )));
        }
        let extension = scrupulous_switcher::extension(&path);
        let (cues, timed): (Vec<SubtitleCue>, bool) = if extension == "scrupulous-subs" {
            let cues = scrupulous_switcher::decode(&path, bytes)?
                .paragraphs
                .into_iter()
                .filter_map(|paragraph| {
                    let timing = paragraph.subtitle_timing?;
                    Some(SubtitleCue {
                        start_ms: timing.start_ms,
                        end_ms: timing.end_ms,
                        text: paragraph.text,
                    })
                })
                .collect();
            (cues, true)
        } else if subtitle::is_supported_extension(&extension) {
            let cues = match subtitle::read_cues_from_bytes(bytes, Some(&extension)) {
                Ok(cues) => cues,
                Err(_) if matches!(extension.as_str(), "txt" | "xml" | "json") => {
                    return Self::read_document(path, bytes);
                }
                Err(error) => return Err(error.into()),
            };
            (cues, true)
        } else {
            return Self::read_document(path, bytes);
        };
        Self::from_cues(path, cues, timed)
    }

    fn read_document(path: PathBuf, bytes: &[u8]) -> Result<Option<Self>> {
        let document = if scrupulous_switcher::extension(&path) == "pdf" {
            scrupulous_switcher::decode_pdf_text_layer(bytes)?
        } else {
            scrupulous_switcher::decode(&path, bytes)?
        };
        let timed = document
            .paragraphs
            .iter()
            .any(|paragraph| paragraph.subtitle_timing.is_some());
        let mut cues = Vec::new();
        for (index, paragraph) in document.paragraphs.into_iter().enumerate() {
            let text = paragraph.display_text();
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if text.is_empty() {
                continue;
            }
            let (start_ms, end_ms) = if timed {
                let Some(timing) = paragraph.subtitle_timing else {
                    continue;
                };
                (timing.start_ms, timing.end_ms)
            } else {
                (index as u64, index as u64 + 1)
            };
            cues.push(SubtitleCue {
                start_ms,
                end_ms,
                text,
            });
        }
        if !timed {
            let mut append_text = |text: &str| {
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                if !text.is_empty() {
                    let start_ms = cues.len() as u64;
                    cues.push(SubtitleCue {
                        start_ms,
                        end_ms: start_ms + 1,
                        text,
                    });
                }
            };
            if let Some(storyboard) = document.storyboard {
                for scene in storyboard.scenes {
                    append_text(&scene.heading);
                    for shot in scene.shots {
                        append_text(&shot.action);
                        append_text(&shot.dialogue);
                    }
                }
            }
            if let Some(deck) = document.pitch_deck {
                for slide in deck.slides {
                    append_text(&slide.title);
                    append_text(&slide.body);
                    append_text(&slide.notes);
                    for object in slide.objects {
                        append_text(&object.text);
                    }
                }
            }
        }
        Self::from_cues(path, cues, timed)
    }

    fn from_cues(path: PathBuf, mut cues: Vec<SubtitleCue>, timed: bool) -> Result<Option<Self>> {
        cues.retain(|cue| !cue.text.trim().is_empty());
        if cues.is_empty() {
            let message = if timed {
                "Transcription has no readable cues"
            } else {
                "Document has no readable text"
            };
            return Err(Error::Invalid(message.into()));
        }
        if timed {
            cues.sort_by_key(|cue| cue.start_ms);
        }
        let duration_ms = if timed {
            cues.iter().map(|cue| cue.end_ms).max().unwrap_or(0)
        } else {
            0
        };

        let mut text = String::new();
        let mut cue_offsets = Vec::with_capacity(cues.len());
        for cue in &mut cues {
            cue.text = cue.text.split_whitespace().collect::<Vec<_>>().join(" ");
            if !cue_offsets.is_empty() {
                text.push(' ');
            }
            cue_offsets.push(text.len());
            text.push_str(&cue.text);
        }
        Ok(Some(Self {
            path,
            cues,
            text,
            cue_offsets,
            duration_ms,
            timed,
        }))
    }

    /// Returns the original text for the cues touched by the match, and the match range within it.
    fn context(&self, hit: &SearchHit) -> (&str, Range<usize>) {
        let start = self.cue_offsets[hit.first_cue];
        let end = self.cue_offsets[hit.last_cue] + self.cues[hit.last_cue].text.len();
        (
            &self.text[start..end],
            hit.bytes.start - start..hit.bytes.end - start,
        )
    }

    fn cue_match(&self, hit: &SearchHit, cue: usize) -> Option<Range<usize>> {
        if !(hit.first_cue..=hit.last_cue).contains(&cue) {
            return None;
        }
        let offset = self.cue_offsets[cue];
        Some(
            hit.bytes.start.saturating_sub(offset)
                ..(hit.bytes.end - offset).min(self.cues[cue].text.len()),
        )
    }
}

#[derive(Default)]
pub struct TranscriptionLibrary {
    pub files: Vec<Transcription>,
    pub issues: Vec<String>,
}

impl TranscriptionLibrary {
    pub fn add(&mut self, path: PathBuf, bytes: Result<Vec<u8>>) {
        match bytes.and_then(|bytes| Transcription::read(path.clone(), &bytes)) {
            Ok(Some(transcription)) => self.files.push(transcription),
            Ok(None) => {}
            Err(error) => self.issues.push(format!("{} — {error}", path.display())),
        }
    }

    pub fn sort(&mut self) {
        self.files.sort_by_cached_key(|file| {
            (
                file.path.to_string_lossy().to_lowercase(),
                file.path.clone(),
            )
        });
        self.issues.sort();
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn open(folder: &Path) -> Result<Self> {
        use std::io::Read;

        let mut library = Self::default();
        let mut directories = vec![PathBuf::new()];
        while let Some(relative) = directories.pop() {
            let directory = folder.join(&relative);
            let entries = match directory.read_dir() {
                Ok(entries) => entries,
                Err(error) if relative.as_os_str().is_empty() => return Err(error.into()),
                Err(error) => {
                    library
                        .issues
                        .push(format!("{} — {error}", relative.display()));
                    continue;
                }
            };
            for entry in entries {
                let (path, kind) = match entry
                    .and_then(|entry| Ok((relative.join(entry.file_name()), entry.file_type()?)))
                {
                    Ok(entry) => entry,
                    Err(error) => {
                        library
                            .issues
                            .push(format!("{} — {error}", folder.join(&relative).display()));
                        continue;
                    }
                };
                let full_path = folder.join(&path);
                if kind.is_dir() {
                    directories.push(path);
                } else if kind.is_file() && Transcription::supports_path(&path) {
                    let bytes = (|| {
                        let max_bytes = scrupulous_switcher::max_input_bytes(&full_path);
                        let mut bytes = Vec::new();
                        std::fs::File::open(full_path)?
                            .take(max_bytes as u64 + 1)
                            .read_to_end(&mut bytes)?;
                        Ok(bytes)
                    })();
                    library.add(path, bytes);
                }
            }
        }
        library.sort();
        Ok(library)
    }
}

#[derive(Default, Clone, Copy)]
pub struct SearchOptions {
    pub match_case: bool,
    pub whole_words: bool,
    pub regex: bool,
}

pub struct SearchHit {
    pub transcription: usize,
    pub first_cue: usize,
    pub last_cue: usize,
    bytes: Range<usize>,
}

impl SearchHit {
    pub fn context<'a>(&self, library: &'a TranscriptionLibrary) -> (&'a str, Range<usize>) {
        library.files[self.transcription].context(self)
    }

    pub fn cue_match(&self, library: &TranscriptionLibrary, cue: usize) -> Option<Range<usize>> {
        library.files[self.transcription].cue_match(self, cue)
    }

    pub fn time_range(&self, library: &TranscriptionLibrary) -> Range<u64> {
        let cues = &library.files[self.transcription].cues[self.first_cue..=self.last_cue];
        cues[0].start_ms..cues.iter().map(|cue| cue.end_ms).max().unwrap_or(0)
    }
}

pub fn search(
    library: &TranscriptionLibrary,
    query: &str,
    options: SearchOptions,
    transcription: Option<usize>,
) -> std::result::Result<Vec<SearchHit>, regex::Error> {
    let files =
        (0..library.files.len()).filter(|&index| transcription.is_none_or(|id| id == index));
    search_files(library, query, options, files, false, None)
}

/// Search the supplied files in order. A time window includes cues that overlap it.
pub fn search_files(
    library: &TranscriptionLibrary,
    query: &str,
    options: SearchOptions,
    files: impl IntoIterator<Item = usize>,
    single_cue: bool,
    time_window: Option<Range<u64>>,
) -> std::result::Result<Vec<SearchHit>, regex::Error> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let pattern = if options.regex {
        query.to_owned()
    } else {
        regex::escape(&query.split_whitespace().collect::<Vec<_>>().join(" "))
    };
    let pattern = if options.whole_words {
        format!(r"\b{{start-half}}(?:{pattern})\b{{end-half}}")
    } else {
        pattern
    };
    let matcher = RegexBuilder::new(&pattern)
        .case_insensitive(!options.match_case)
        .build()?;
    let mut hits = Vec::new();
    for index in files {
        let Some(file) = library.files.get(index) else {
            continue;
        };
        if single_cue {
            for (cue, text) in file.cues.iter().enumerate() {
                if file.timed
                    && time_window.as_ref().is_some_and(|window| {
                        text.start_ms >= window.end || text.end_ms <= window.start
                    })
                {
                    continue;
                }
                let offset = file.cue_offsets[cue];
                hits.extend(
                    matcher
                        .find_iter(&text.text)
                        .filter(|found| !found.is_empty())
                        .map(|found| SearchHit {
                            transcription: index,
                            first_cue: cue,
                            last_cue: cue,
                            bytes: found.start() + offset..found.end() + offset,
                        }),
                );
            }
        } else {
            append_hits(&matcher, index, file, &mut hits);
        }
    }
    if let Some(window) = time_window.filter(|_| !single_cue) {
        hits.retain(|hit| {
            let file = &library.files[hit.transcription];
            !file.timed || {
                let time = hit.time_range(library);
                time.start < window.end && time.end > window.start
            }
        });
    }
    Ok(hits)
}

fn append_hits(matcher: &Regex, index: usize, file: &Transcription, hits: &mut Vec<SearchHit>) {
    for found in matcher.find_iter(&file.text) {
        if found.is_empty() {
            continue;
        }
        let cue_at = |offset| file.cue_offsets.partition_point(|&start| start <= offset) - 1;
        let mut first_cue = cue_at(found.start());
        let last_cue = cue_at(found.end() - 1);
        // Exclude a leading or trailing separator from the result's visible range.
        if found.start() == file.cue_offsets[first_cue] + file.cues[first_cue].text.len() {
            first_cue += 1;
        }
        if first_cue > last_cue {
            continue;
        }
        let start = found.start().max(file.cue_offsets[first_cue]);
        let end = found
            .end()
            .min(file.cue_offsets[last_cue] + file.cues[last_cue].text.len());
        hits.push(SearchHit {
            transcription: index,
            first_cue,
            last_cue,
            bytes: start..end,
        });
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn search_filters_cues_by_time_and_preserves_file_scope_and_match_offsets() {
        let mut library = TranscriptionLibrary::default();
        library.add(
            "episodes/One.vtt".into(),
            Ok("WEBVTT\n\n00:01.000 --> 00:03.000\nCafé\n\n00:03.000 --> 00:04.000\nnoir\n\n00:04.000 --> 00:05.000\nCafé noir\n".as_bytes().to_vec()),
        );
        library.add(
            "extras/Two.vtt".into(),
            Ok("WEBVTT\n\n00:04.000 --> 00:05.000\nCafé noir\n"
                .as_bytes()
                .to_vec()),
        );
        let options = SearchOptions::default();
        let hits =
            search_files(&library, "café noir", options, [0], false, Some(2500..4000)).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].time_range(&library), 1000..4000);
        let (context, range) = hits[0].context(&library);
        assert_eq!(&context[range], "Café noir");
        assert!(
            search_files(&library, "café noir", options, [0], true, Some(2500..4000))
                .unwrap()
                .is_empty()
        );

        let options = SearchOptions {
            regex: true,
            ..options
        };
        let hits = search_files(
            &library,
            "^Café noir$",
            options,
            [1, 0],
            true,
            Some(4000..4500),
        )
        .unwrap();
        assert_eq!(
            hits.iter().map(|hit| hit.transcription).collect::<Vec<_>>(),
            vec![1, 0]
        );
        assert_eq!(hits[1].cue_match(&library, 2), Some(0.."Café noir".len()));
        assert_eq!(library.files[0].duration_ms(), 5000);
    }

    #[test]
    fn searches_phrases_across_cues_in_multiple_formats() {
        let mut library = TranscriptionLibrary::default();
        library.add("a.srt".into(), Ok(b"1\n00:00:01,000 --> 00:00:02,000\nA NIGHT\n\n2\n00:00:02,000 --> 00:00:03,000\ntrain and night trains\n".to_vec()));
        library.add(
            "b.vtt".into(),
            Ok(b"WEBVTT\n\n00:01.000 --> 00:02.000\nAnother night train\n".to_vec()),
        );
        library.add("notes.txt".into(), Ok(b"Unrelated text".to_vec()));
        library.add("broken.srt".into(), Ok(b"Invalid timing".to_vec()));
        assert_eq!(library.files.len(), 3);
        assert_eq!(library.issues.len(), 1);

        let whole_words = SearchOptions {
            whole_words: true,
            ..Default::default()
        };
        let hits = search(&library, "night  train", whole_words, None).unwrap();
        assert_eq!(hits.len(), 2);
        let hit = &hits[0];
        assert_eq!((hit.transcription, hit.first_cue, hit.last_cue), (0, 0, 1));
        let (text, range) = library.files[0].context(hit);
        assert_eq!(&text[range], "NIGHT train");
        assert_eq!(library.files[0].cue_match(hit, 0), Some(2..7));
        assert_eq!(library.files[0].cue_match(hit, 1), Some(0..5));
        assert_eq!(hits[1].transcription, 1);

        let options = SearchOptions {
            match_case: true,
            ..whole_words
        };
        assert!(
            search(&library, "night train", options, Some(0))
                .unwrap()
                .is_empty()
        );
        let options = SearchOptions {
            regex: true,
            ..Default::default()
        };
        assert_eq!(
            search(&library, r"night train[s]?", options, Some(0))
                .unwrap()
                .len(),
            2
        );
        assert!(search(&library, "[", options, None).is_err());
    }
}
