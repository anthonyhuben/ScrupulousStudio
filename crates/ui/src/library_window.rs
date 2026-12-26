//! Catalog and on-demand downloads for the Library window.
use crate::ScriptApp;
use scrupulous_studio_engine::Session;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

struct LibraryEntry {
    title: &'static str,
    author: &'static str,
    year: &'static str,
    form: &'static str,
    description: &'static str,
    credit: &'static str,
    filename: &'static str,
}

// Only metadata is compiled into the app. Documents live in the GitHub repository.
const ENTRIES: &[LibraryEntry] = &[
    LibraryEntry {
        title: "A Room with a View",
        author: "E. M. Forster",
        year: "1908",
        form: "Novel",
        description: "Lucy Honeychurch’s experiences in Italy challenge the conventions of her life in England.",
        credit: "Text from Project Gutenberg. Includes both parts, 20 chapters, verse, and letters.",
        filename: "a-room-with-a-view.scrupulous",
    },
    LibraryEntry {
        title: "The Adventures of Tom Sawyer",
        author: "Mark Twain",
        year: "1876",
        form: "Novel",
        description: "Tom and his friends turn everyday life along the Mississippi into a series of adventures.",
        credit: "Text from Project Gutenberg. Includes the preface, 35 chapters, conclusion, and verse.",
        filename: "the-adventures-of-tom-sawyer.scrupulous",
    },
    LibraryEntry {
        title: "The Time Machine",
        author: "H. G. Wells",
        year: "1895",
        form: "Novel",
        description: "A traveler journeys into the distant future and encounters the descendants of humanity.",
        credit: "Text from Project Gutenberg. Includes all 16 chapters and the epilogue.",
        filename: "the-time-machine.scrupulous",
    },
    LibraryEntry {
        title: "Ulysses",
        author: "James Joyce",
        year: "1922",
        form: "Novel",
        description: "The events of a single day in Dublin unfold through the lives of Leopold Bloom and Stephen Dedalus.",
        credit: "Text from Project Gutenberg. Includes three parts, 18 episodes, verse, and the dramatic passages.",
        filename: "ulysses.scrupulous",
    },
    LibraryEntry {
        title: "Adventures of Huckleberry Finn",
        author: "Mark Twain",
        year: "1884–1885",
        form: "Novel",
        description: "Huck and Jim travel down the Mississippi River and encounter the contradictions of their society.",
        credit: "Text from Project Gutenberg. Includes the author’s explanatory note, 43 chapters, and verse.",
        filename: "adventures-of-huckleberry-finn.scrupulous",
    },
    LibraryEntry {
        title: "The Strange Case of Dr. Jekyll and Mr. Hyde",
        author: "Robert Louis Stevenson",
        year: "1886",
        form: "Novel",
        description: "A lawyer investigates the connection between a respected doctor and a sinister stranger.",
        credit: "Text from Project Gutenberg. Includes all 10 chapters, letters, and narrative accounts.",
        filename: "the-strange-case-of-dr-jekyll-and-mr-hyde.scrupulous",
    },
    LibraryEntry {
        title: "The Enchanted April",
        author: "Elizabeth von Arnim",
        year: "1922",
        form: "Novel",
        description: "Four women share a month at an Italian castle and find their lives changing.",
        credit: "Text from Project Gutenberg. Includes all 22 chapters and letters.",
        filename: "the-enchanted-april.scrupulous",
    },
    LibraryEntry {
        title: "Cranford",
        author: "Elizabeth Cleghorn Gaskell",
        year: "1853",
        form: "Novel",
        description: "The residents of a small English town navigate friendship, change, and social expectations.",
        credit: "Text from Project Gutenberg. Includes all 16 chapters, verse, and letters.",
        filename: "cranford.scrupulous",
    },
    LibraryEntry {
        title: "The King in Yellow",
        author: "Robert W. Chambers",
        year: "1895",
        form: "Novel",
        description: "A collection of uncanny tales and romances linked in part by a mysterious play.",
        credit: "Text from Project Gutenberg. Includes all 10 stories, verse, and excerpts from the fictional play.",
        filename: "the-king-in-yellow.scrupulous",
    },
    LibraryEntry {
        title: "Emma",
        author: "Jane Austen",
        year: "1815",
        form: "Novel",
        description: "Emma Woodhouse’s matchmaking plans lead to misunderstandings in her English village.",
        credit: "Text from Project Gutenberg. Includes three volumes, 55 chapters, verse, and letters.",
        filename: "emma.scrupulous",
    },
    LibraryEntry {
        title: "The Scarlet Letter",
        author: "Nathaniel Hawthorne",
        year: "1850",
        form: "Novel",
        description: "Hester Prynne faces public judgment and private consequences in seventeenth-century Boston.",
        credit: "Text from Project Gutenberg. Includes the second-edition preface, The Custom-House, and 24 chapters.",
        filename: "the-scarlet-letter.scrupulous",
    },
    LibraryEntry {
        title: "Gulliver’s Travels into Several Remote Nations of the World",
        author: "Jonathan Swift",
        year: "1726",
        form: "Novel",
        description: "Lemuel Gulliver’s voyages take him to four extraordinary societies.",
        credit: "Text from Project Gutenberg. Includes four voyages, 39 chapters, introductory letters, and footnotes.",
        filename: "gullivers-travels.scrupulous",
    },
    LibraryEntry {
        title: "Twenty Thousand Leagues under the Sea",
        author: "Jules Verne",
        year: "1869–1870",
        form: "Novel",
        description: "An ocean scientist and his companions travel aboard Captain Nemo’s submarine.",
        credit: "English translation by Lewis Page Mercier. Includes two parts and 46 chapters.",
        filename: "twenty-thousand-leagues-under-the-sea.scrupulous",
    },
    LibraryEntry {
        title: "Carmilla",
        author: "Joseph Sheridan Le Fanu",
        year: "1872",
        form: "Novel",
        description: "A young woman befriends a mysterious visitor whose presence conceals a sinister secret.",
        credit: "Text from Project Gutenberg. Includes the prologue and 16 chapters.",
        filename: "carmilla.scrupulous",
    },
    LibraryEntry {
        title: "The Importance of Being Earnest: A Trivial Comedy for Serious People",
        author: "Oscar Wilde",
        year: "1895",
        form: "Novel",
        description: "Two men use assumed names in a comedy of courtship and social manners.",
        credit: "Text from Project Gutenberg. Includes the cast, three acts, dialogue, and stage directions in Novel mode.",
        filename: "the-importance-of-being-earnest.scrupulous",
    },
    LibraryEntry {
        title: "Peter and Wendy",
        author: "J. M. Barrie",
        year: "1911",
        form: "Novel",
        description: "Wendy and her brothers travel with Peter Pan to Neverland.",
        credit: "Text from Project Gutenberg. Includes all 17 chapters and verse. The source is also titled Peter Pan.",
        filename: "peter-and-wendy.scrupulous",
    },
    LibraryEntry {
        title: "The Jungle Book",
        author: "Rudyard Kipling",
        year: "1894",
        form: "Novel",
        description: "Stories and verses follow Mowgli and other animals through the jungle and beyond.",
        credit: "Text from Project Gutenberg. Includes seven stories and their accompanying verse.",
        filename: "the-jungle-book.scrupulous",
    },
    LibraryEntry {
        title: "Jane Eyre: An Autobiography",
        author: "Charlotte Brontë",
        year: "1847",
        form: "Novel",
        description: "Jane grows from an isolated child into a governess whose life at Thornfield Hall brings love and secrets.",
        credit: "Text from Project Gutenberg. Includes the preface, third-edition note, 38 chapters, verse, and italic emphasis.",
        filename: "jane-eyre-an-autobiography.scrupulous",
    },
    LibraryEntry {
        title: "The Picture of Dorian Gray",
        author: "Oscar Wilde",
        year: "1890–1891",
        form: "Novel",
        description: "A young man’s portrait bears the marks of his aging and moral corruption.",
        credit: "Text from Project Gutenberg. Includes the preface, 20 chapters, verse, and italic emphasis.",
        filename: "the-picture-of-dorian-gray.scrupulous",
    },
    LibraryEntry {
        title: "Les Misérables",
        author: "Victor Hugo",
        year: "1862",
        form: "Novel",
        description: "Jean Valjean’s struggle for redemption unfolds amid the upheavals of nineteenth-century France.",
        credit: "English translation by Isabel F. Hapgood. Includes five volumes, 365 chapters, verse, and footnotes.",
        filename: "les-miserables.scrupulous",
    },
    LibraryEntry {
        title: "Great Expectations",
        author: "Charles Dickens",
        year: "1861",
        form: "Novel",
        description: "Pip’s unexpected inheritance changes his prospects and his understanding of love and loyalty.",
        credit: "Text from Project Gutenberg. Includes 59 chapters, letters, and italic emphasis.",
        filename: "great-expectations.scrupulous",
    },
    LibraryEntry {
        title: "Crime and Punishment",
        author: "Fyodor Dostoevsky",
        year: "1866",
        form: "Novel",
        description: "A former student’s crime leads him into a struggle with guilt and conscience in Saint Petersburg.",
        credit: "English translation by Constance Garnett. Includes the translator’s preface, six parts, and epilogue.",
        filename: "crime-and-punishment.scrupulous",
    },
    LibraryEntry {
        title: "The Brothers Karamazov",
        author: "Fyodor Dostoevsky",
        year: "1879–1880",
        form: "Novel",
        description: "Three brothers confront faith, family conflict, and moral responsibility.",
        credit: "English translation by Constance Garnett. Includes four parts, the epilogue, verse, and footnotes.",
        filename: "the-brothers-karamazov.scrupulous",
    },
    LibraryEntry {
        title: "The Great Gatsby",
        author: "F. Scott Fitzgerald",
        year: "1925",
        form: "Novel",
        description: "Nick Carraway recounts Jay Gatsby’s pursuit of an idealized past on Long Island.",
        credit: "Text from Project Gutenberg. Includes the dedication, epigraph, and nine chapters.",
        filename: "the-great-gatsby.scrupulous",
    },
    LibraryEntry {
        title: "The Metamorphosis",
        author: "Franz Kafka",
        year: "1915",
        form: "Novel",
        description: "Gregor Samsa awakens transformed into a monstrous insect and faces the consequences for his family.",
        credit: "English translation by Ian Johnston, from the public-domain Vancouver Island University edition. Includes all three sections.",
        filename: "the-metamorphosis.scrupulous",
    },
    LibraryEntry {
        title: "His Girl Friday",
        author: "Charles Lederer",
        year: "1939",
        form: "Screenplay",
        description: "A newspaper editor tries to keep his star reporter from leaving the newsroom.",
        credit: "Shooting draft based on The Front Page by Ben Hecht and Charles MacArthur. Source contains a missing-page marker.",
        filename: "his-girl-friday.scrupulous",
    },
    LibraryEntry {
        title: "Meet John Doe",
        author: "Robert Riskin",
        year: "1941",
        form: "Screenplay",
        description: "A fabricated letter creates a national sensation and draws a reporter into a growing movement.",
        credit: "Based on a story by Richard Connell and Robert Presnell. Source from IMSDb.",
        filename: "meet-john-doe.scrupulous",
    },
    LibraryEntry {
        title: "The Stranger",
        author: "Anthony Veiller",
        year: "1946",
        form: "Screenplay",
        description: "An investigator follows a fugitive to a small Connecticut town.",
        credit: "Adapted by Victor Trivas and Decla Dunning from a story by Trivas. The shooting script retains alternate pages and setup numbers.",
        filename: "the-stranger.scrupulous",
    },
    LibraryEntry {
        title: "Alice’s Adventures in Wonderland",
        author: "Lewis Carroll",
        year: "1865",
        form: "Novel",
        description: "Alice follows a White Rabbit into a world of curious creatures and impossible events.",
        credit: "Text from Project Gutenberg. Chapter headings, verse, and italic emphasis are retained. Illustrations are omitted.",
        filename: "alices-adventures-in-wonderland.scrupulous",
    },
    LibraryEntry {
        title: "Moby-Dick, or The Whale",
        author: "Herman Melville",
        year: "1851",
        form: "Novel",
        description: "Ishmael recounts the voyage of the Pequod and Captain Ahab’s pursuit of the white whale.",
        credit: "Text from Project Gutenberg. Includes the etymology, extracts, 135 chapters, and epilogue.",
        filename: "moby-dick-or-the-whale.scrupulous",
    },
    LibraryEntry {
        title: "The Wonderful Wizard of Oz",
        author: "L. Frank Baum",
        year: "1900",
        form: "Novel",
        description: "Dorothy and her friends travel through Oz in search of the great Wizard.",
        credit: "Text from Project Gutenberg. Includes the dedication, introduction, and 24 chapters. Illustrations are omitted.",
        filename: "the-wonderful-wizard-of-oz.scrupulous",
    },
    LibraryEntry {
        title: "Little Women; Or, Meg, Jo, Beth, and Amy",
        author: "Louisa May Alcott",
        year: "1868–1869",
        form: "Novel",
        description: "The four March sisters grow up together, facing the joys and hardships of family life.",
        credit: "Text from Project Gutenberg. Includes both parts, all 47 chapters, and embedded verse and letters. Illustrations are omitted.",
        filename: "little-women.scrupulous",
    },
    LibraryEntry {
        title: "Middlemarch",
        author: "George Eliot",
        year: "1871–1872",
        form: "Novel",
        description: "The lives of Dorothea Brooke, Tertius Lydgate, and their neighbors unfold in a provincial English town.",
        credit: "Text from Project Gutenberg. Includes the dedication, prelude, eight books, 86 chapters, finale, and epigraphs.",
        filename: "middlemarch.scrupulous",
    },
    LibraryEntry {
        title: "Frankenstein; Or, The Modern Prometheus",
        author: "Mary Wollstonecraft Shelley",
        year: "1818",
        form: "Novel",
        description: "Victor Frankenstein’s creation sets in motion a story of ambition, isolation, and responsibility.",
        credit: "Text from Project Gutenberg. Includes four opening letters, 24 chapters, and verse.",
        filename: "frankenstein-or-the-modern-prometheus.scrupulous",
    },
    LibraryEntry {
        title: "The Adventures of Sherlock Holmes",
        author: "Arthur Conan Doyle",
        year: "1892",
        form: "Novel",
        description: "Sherlock Holmes and Dr. Watson investigate twelve cases in London and beyond.",
        credit: "Text from Project Gutenberg. Includes all 12 stories, section headings, letters, and italic emphasis.",
        filename: "the-adventures-of-sherlock-holmes.scrupulous",
    },
    LibraryEntry {
        title: "The Complete Works of William Shakespeare",
        author: "William Shakespeare",
        year: "16th–17th century",
        form: "Novel",
        description: "A collection of plays, sonnets, and narrative poems.",
        credit: "Text from Project Gutenberg. Includes the plays, acts, scenes, stage directions, sonnets, and poems in Novel mode.",
        filename: "the-complete-works-of-william-shakespeare.scrupulous",
    },
    LibraryEntry {
        title: "Dracula",
        author: "Bram Stoker",
        year: "1897",
        form: "Novel",
        description: "A collection of journals, letters, and records recounts a struggle against Count Dracula.",
        credit: "Text from Project Gutenberg. Includes all 27 chapters, the concluding note, letters, and verse.",
        filename: "dracula.scrupulous",
    },
    LibraryEntry {
        title: "War and Peace",
        author: "Leo Tolstoy",
        year: "1869",
        form: "Novel",
        description: "The lives of Russian families unfold against the Napoleonic wars.",
        credit: "English translation by Aylmer and Louise Maude. Includes 15 books, both epilogues, verse, and notes.",
        filename: "war-and-peace.scrupulous",
    },
    LibraryEntry {
        title: "A Tale of Two Cities",
        author: "Charles Dickens",
        year: "1859",
        form: "Novel",
        description: "Lives in London and Paris become intertwined during the French Revolution.",
        credit: "Text from Project Gutenberg. Includes all three books and 45 chapters. Illustrations are omitted.",
        filename: "a-tale-of-two-cities.scrupulous",
    },
    LibraryEntry {
        title: "Pride and Prejudice",
        author: "Jane Austen",
        year: "1813",
        form: "Novel",
        description: "Elizabeth Bennet and Fitzwilliam Darcy confront first impressions and family expectations in English society.",
        credit: "Text from Project Gutenberg. Includes all 61 chapters, George Saintsbury’s preface, letters, and italic emphasis. Illustrations are omitted.",
        filename: "pride-and-prejudice.scrupulous",
    },
    LibraryEntry {
        title: "Wuthering Heights",
        author: "Emily Brontë",
        year: "1847",
        form: "Novel",
        description: "The lives of two families on the Yorkshire moors are bound together by Heathcliff and Catherine.",
        credit: "Text from Project Gutenberg. Includes all 34 chapters, scene breaks, verse, and italic emphasis. Illustrations are omitted.",
        filename: "wuthering-heights.scrupulous",
    },
    LibraryEntry {
        title: "The Odyssey",
        author: "Homer",
        year: "c. 8th century BCE",
        form: "Novel",
        description: "Ulysses struggles to return to Ithaca after the Trojan War.",
        credit: "English prose translation by Samuel Butler. Includes both prefaces, all 24 books, and footnotes. Illustrations are omitted.",
        filename: "the-odyssey.scrupulous",
    },
    LibraryEntry {
        title: "Grimms’ Fairy Tales",
        author: "Jacob Grimm and Wilhelm Grimm",
        year: "1812",
        form: "Novel",
        description: "A collection of traditional fairy tales, from The Golden Bird to Snow-White and Rose-Red.",
        credit: "Text from Project Gutenberg, based on translations by Edgar Taylor and Marian Edwardes. Includes 62 tales, verse, and editorial notes. Illustrations are omitted.",
        filename: "grimms-fairy-tales.scrupulous",
    },
    LibraryEntry {
        title: "The War of the Worlds",
        author: "H. G. Wells",
        year: "1898",
        form: "Novel",
        description: "A narrator recounts the Martian invasion of Earth and the collapse of familiar society.",
        credit: "Text from Project Gutenberg. Includes the epigraph, both books, 27 chapters, and italic emphasis. Illustrations are omitted.",
        filename: "the-war-of-the-worlds.scrupulous",
    },
    LibraryEntry {
        title: "Treasure Island",
        author: "Robert Louis Stevenson",
        year: "1883",
        form: "Novel",
        description: "Jim Hawkins sets sail in search of buried treasure and encounters the formidable Long John Silver.",
        credit: "Text from Project Gutenberg. Includes the dedication, introductory verse, six parts, 34 chapters, letters, and italic emphasis. Illustrations are omitted.",
        filename: "treasure-island.scrupulous",
    },
    LibraryEntry {
        title: "Anne of Green Gables",
        author: "L. M. Montgomery",
        year: "1908",
        form: "Novel",
        description: "An imaginative orphan comes to live with the Cuthberts on Prince Edward Island.",
        credit: "Text from Project Gutenberg. Includes all 38 chapters, verse, letters, and italic emphasis. Illustrations are omitted.",
        filename: "anne-of-green-gables.scrupulous",
    },
    LibraryEntry {
        title: "A Christmas Carol in Prose; Being a Ghost Story of Christmas",
        author: "Charles Dickens",
        year: "1843",
        form: "Novel",
        description: "Ebenezer Scrooge encounters the spirits of Christmas and reconsiders his life.",
        credit: "Text from Project Gutenberg. Includes the preface, five staves, verse, and italic emphasis. Illustrations are omitted.",
        filename: "a-christmas-carol.scrupulous",
    },
    LibraryEntry {
        title: "The Count of Monte Cristo",
        author: "Alexandre Dumas and Auguste Maquet",
        year: "1844–1846",
        form: "Novel",
        description: "Edmond Dantès escapes imprisonment and returns under a new identity to pursue those who betrayed him.",
        credit: "Text from Project Gutenberg. Includes five volumes, 117 chapters, and footnotes. Illustrations are omitted.",
        filename: "the-count-of-monte-cristo.scrupulous",
    },
];

pub const LIBRARY_TREE_URL: &str =
    "https://api.github.com/repos/anthonyhuben/ScrupulousStudio/git/trees/main?recursive=1";

#[derive(Default)]
pub(crate) struct LibraryWindow {
    query: String,
    form: String,
    selected: usize,
}

#[derive(Clone, Debug)]
pub struct LibraryFile {
    /// Path relative to the Library folder.
    pub path: String,
    pub url: String,
}

#[derive(Clone)]
pub struct LibraryStoredFile {
    pub path: String,
    pub bytes: Vec<u8>,
}

pub enum LibraryOperation {
    Download(Vec<LibraryFile>),
    CheckUpdates,
    ImportFolder,
}

pub struct LibraryRequest {
    pub id: u64,
    pub operation: LibraryOperation,
}

pub enum LibraryResponse {
    Downloaded {
        files: Vec<LibraryStoredFile>,
        errors: Vec<String>,
    },
    Checked(BTreeMap<String, String>),
    Imported {
        files: Vec<LibraryStoredFile>,
        errors: Vec<String>,
    },
    Cancelled,
}

enum JobKind {
    Download { open: Option<usize> },
    Check,
    Import,
}

#[derive(Default)]
pub(crate) struct LibraryCache {
    files: BTreeMap<String, Vec<u8>>,
    updates: BTreeMap<usize, String>,
    job: Option<(u64, JobKind)>,
    request: Option<LibraryRequest>,
    next_id: u64,
    loading: bool,
    message: Option<String>,
    error: Option<String>,
}

impl LibraryEntry {
    fn matches(&self, query: &str, form: &str) -> bool {
        (form.is_empty() || self.form == form)
            && (query.is_empty()
                || [self.title, self.author, self.year, self.form]
                    .iter()
                    .any(|field| field.to_lowercase().contains(query)))
    }

    fn file(&self) -> LibraryFile {
        let folder = match self.form {
            "Screenplay" => "screenplays",
            "Novel" => "novels",
            _ => unreachable!("Unknown Library form"),
        };
        let path = format!("{folder}/{}", self.filename);
        let url = format!(
            "https://raw.githubusercontent.com/anthonyhuben/ScrupulousStudio/main/library/{path}"
        );
        LibraryFile { path, url }
    }

    fn session(&self, bytes: &[u8]) -> Result<Session, String> {
        if bytes.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
            return Err("The downloaded document exceeds the file size limit.".into());
        }
        let document = scrupulous_switcher::decode(Path::new(self.filename), bytes)
            .map_err(|error| error.to_string())?;
        Session::new(document).map_err(|error| error.to_string())
    }
}

/// The catalog is the authority for all paths accepted by Library storage.
pub fn library_files() -> Vec<LibraryFile> {
    ENTRIES.iter().map(LibraryEntry::file).collect()
}

/// Validate a file imported from a user-selected folder before storing it.
pub fn validate_library_file(path: &str, bytes: &[u8]) -> Result<(), String> {
    let entry = ENTRIES
        .iter()
        .find(|entry| entry.file().path == path)
        .ok_or("Unknown Library path.")?;
    if bytes.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return Err("The document exceeds the file size limit.".into());
    }
    scrupulous_switcher::decode(Path::new(entry.filename), bytes)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Compute the Git blob ID used by GitHub's tree API.
pub fn library_blob_hash(bytes: &[u8]) -> String {
    use sha1::{Digest, Sha1};
    let mut hash = Sha1::new();
    hash.update(format!("blob {}\0", bytes.len()).as_bytes());
    hash.update(bytes);
    format!("{:x}", hash.finalize())
}

/// Extract the catalog's blob IDs from a GitHub tree response.
pub fn parse_library_tree(bytes: &[u8]) -> Result<BTreeMap<String, String>, String> {
    let tree: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|error| format!("Invalid GitHub tree response. {error}"))?;
    if tree["truncated"].as_bool() != Some(false) {
        return Err("GitHub returned an incomplete repository tree.".into());
    }
    let entries = tree["tree"]
        .as_array()
        .ok_or("GitHub returned no repository tree.")?;
    let mut result = BTreeMap::new();
    for entry in entries {
        let (Some(path), Some(sha)) = (entry["path"].as_str(), entry["sha"].as_str()) else {
            continue;
        };
        if let Some(path) = path.strip_prefix("library/") {
            if sha.len() == 40 && sha.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                result.insert(path.to_owned(), sha.to_owned());
            }
        }
    }
    Ok(result)
}

impl ScriptApp {
    /// Delay Library actions until the host has loaded its persistent storage.
    pub fn begin_library_restore(&mut self) {
        self.library_cache.loading = true;
    }

    /// Restore managed copies from disk or browser storage.
    pub fn restore_library_files(&mut self, result: Result<Vec<LibraryStoredFile>, String>) {
        self.library_cache.loading = false;
        match result {
            Ok(files) => self.store_library_files(files),
            Err(error) => self.library_cache.error = Some(error),
        }
    }

    fn store_library_files(&mut self, files: Vec<LibraryStoredFile>) {
        let known: BTreeSet<_> = library_files().into_iter().map(|file| file.path).collect();
        for file in files {
            if known.contains(&file.path)
                && file.bytes.len() <= scrupulous_studio_doc::MAX_FILE_BYTES
            {
                self.library_cache.files.insert(file.path, file.bytes);
            }
        }
    }

    fn start_library_job(&mut self, operation: LibraryOperation, kind: JobKind) {
        if self.library_cache.loading || self.library_cache.job.is_some() {
            return;
        }
        self.library_cache.next_id += 1;
        let id = self.library_cache.next_id;
        self.library_cache.job = Some((id, kind));
        self.library_cache.request = Some(LibraryRequest { id, operation });
        self.library_cache.error = None;
        self.library_cache.message = None;
    }

    fn download_library_indices(
        &mut self,
        indices: impl IntoIterator<Item = usize>,
        open: Option<usize>,
    ) {
        let files: Vec<_> = indices
            .into_iter()
            .filter_map(|index| ENTRIES.get(index).map(LibraryEntry::file))
            .collect();
        if !files.is_empty() {
            self.start_library_job(
                LibraryOperation::Download(files),
                JobKind::Download { open },
            );
        }
    }

    /// Take the next Library operation for the platform host to execute.
    pub fn take_library_request(&mut self) -> Option<LibraryRequest> {
        self.library_cache.request.take()
    }

    /// Apply a completed host operation. Downloaded files have already been saved by the host.
    pub fn finish_library_request(&mut self, id: u64, result: Result<LibraryResponse, String>) {
        if !self
            .library_cache
            .job
            .as_ref()
            .is_some_and(|(pending, _)| *pending == id)
        {
            return;
        }
        let (_, kind) = self.library_cache.job.take().unwrap();
        self.library_cache.request = None;
        match (kind, result) {
            (_, Err(error)) => self.library_cache.error = Some(error),
            (JobKind::Check, Ok(LibraryResponse::Checked(tree))) => {
                self.library_cache.updates.clear();
                for (index, entry) in ENTRIES.iter().enumerate() {
                    let file = entry.file();
                    if let Some(bytes) = self.library_cache.files.get(&file.path) {
                        match tree.get(&file.path) {
                            Some(sha) if *sha != library_blob_hash(bytes) => {
                                self.library_cache.updates.insert(index, sha.clone());
                            }
                            None => {
                                self.library_cache.error =
                                    Some(format!("{} is missing from GitHub.", entry.title))
                            }
                            _ => {}
                        }
                    }
                }
                if !self.library_cache.updates.is_empty() {
                    self.library_cache.message = Some(format!(
                        "{} update(s) available.",
                        self.library_cache.updates.len()
                    ));
                } else if self.library_cache.error.is_none() {
                    self.library_cache.message = Some("No updates found.".into());
                }
            }
            (JobKind::Download { open }, Ok(LibraryResponse::Downloaded { files, errors })) => {
                let count = files.len();
                // The host verified each download against the latest GitHub tree.
                self.library_cache.updates.retain(|index, _| {
                    !files
                        .iter()
                        .any(|file| file.path == ENTRIES[*index].file().path)
                });
                self.store_library_files(files);
                self.library_cache.message = Some(format!("Downloaded {count} document(s)."));
                if !errors.is_empty() {
                    self.library_cache.error = Some(errors.join("\n"));
                }
                if let Some(index) = open
                    && self.library_window.is_some()
                {
                    self.open_cached_library_entry(index);
                }
            }
            (JobKind::Import, Ok(LibraryResponse::Imported { files, errors })) => {
                let count = files.len();
                self.store_library_files(files);
                self.clear_current_library_updates();
                self.library_cache.message = Some(format!("Imported {count} document(s)."));
                if !errors.is_empty() {
                    self.library_cache.error = Some(errors.join("\n"));
                }
            }
            (_, Ok(LibraryResponse::Cancelled)) => {}
            _ => self.library_cache.error = Some("Unexpected Library response.".into()),
        }
    }

    fn clear_current_library_updates(&mut self) {
        let files = &self.library_cache.files;
        self.library_cache.updates.retain(|index, sha| {
            files
                .get(&ENTRIES[*index].file().path)
                .is_none_or(|bytes| library_blob_hash(bytes) != *sha)
        });
    }

    fn open_cached_library_entry(&mut self, index: usize) {
        let Some(entry) = ENTRIES.get(index) else {
            return;
        };
        let Some(bytes) = self.library_cache.files.get(&entry.file().path).cloned() else {
            return;
        };
        match self.open_library_entry(index, &bytes) {
            Ok(()) => self.library_window = None,
            Err(error) => self.library_cache.error = Some(error),
        }
    }

    fn open_library_entry(&mut self, index: usize, bytes: &[u8]) -> Result<(), String> {
        let entry = ENTRIES.get(index).ok_or("Unknown Library document.")?;
        let session = entry.session(bytes)?;
        if !self
            .library
            .projects
            .iter()
            .any(|project| project.id == self.project_selected)
        {
            if let Some(project) = self
                .library
                .projects
                .iter()
                .find(|project| !project.archived)
            {
                self.project_selected = project.id;
            } else {
                self.create_project("Library".into());
            }
        }
        // The downloaded copy has no local file path until the user saves it.
        if self.adopt_session(session) {
            self.status = format!("Opened {} from Library", entry.title);
            Ok(())
        } else {
            Err("Could not open the downloaded document.".into())
        }
    }

    pub(crate) fn library_window(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.library_window.take() else {
            return;
        };
        let palette = self.palette();
        let mut open = true;
        let mut action = None;
        let busy = self.library_cache.loading || self.library_cache.job.is_some();
        let downloaded = |index: usize| {
            self.library_cache
                .files
                .contains_key(&ENTRIES[index].file().path)
        };
        egui::Window::new("Library")
            .open(&mut open)
            .default_size([700.0, 500.0])
            .max_width(780.0)
            .min_size([320.0, 260.0])
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(egui::RichText::new("Public domain collection").strong());
                ui.add(egui::Label::new(egui::RichText::new("Downloaded documents remain available offline. Rights may vary by jurisdiction.").color(palette.muted)).wrap());
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(!busy && ENTRIES.iter().enumerate().any(|(i, _)| !downloaded(i)), egui::Button::new("Download all")).clicked() {
                        action = Some(LibraryAction::DownloadAll);
                    }
                    if ui.add_enabled(!busy && !self.library_cache.files.is_empty(), egui::Button::new("Check for updates")).clicked() {
                        action = Some(LibraryAction::Check);
                    }
                    if ui.add_enabled(!busy && !self.library_cache.updates.is_empty(), egui::Button::new("Download updates")).clicked() {
                        action = Some(LibraryAction::Update);
                    }
                    if ui.add_enabled(!busy, egui::Button::new("Import folder…")).clicked() {
                        action = Some(LibraryAction::Import);
                    }
                });
                ui.label(format!("{} of {} documents downloaded", self.library_cache.files.len(), ENTRIES.len()));
                if busy { ui.label("Working…"); }
                if let Some(message) = &self.library_cache.message { ui.label(message); }
                if let Some(error) = &self.library_cache.error {
                    ui.colored_label(egui::Color32::LIGHT_RED, error);
                }
                ui.add_space(6.0);
                ui.add(egui::TextEdit::singleline(&mut state.query)
                    .hint_text("Search titles, authors, or years").desired_width(f32::INFINITY));
                let mut forms: Vec<_> = ENTRIES.iter().map(|entry| entry.form).collect();
                forms.sort_unstable();
                forms.dedup();
                ui.horizontal(|ui| {
                    ui.label("Form");
                    egui::ComboBox::from_id_salt("library-form")
                        .selected_text(if state.form.is_empty() { "All forms" } else { &state.form })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut state.form, String::new(), "All forms");
                            for form in forms { ui.selectable_value(&mut state.form, form.into(), form); }
                        });
                });
                let query = state.query.trim().to_lowercase();
                let visible: Vec<_> = ENTRIES.iter().enumerate()
                    .filter(|(_, entry)| entry.matches(&query, &state.form))
                    .map(|(index, _)| index).collect();
                if !visible.contains(&state.selected) {
                    if let Some(&first) = visible.first() { state.selected = first; }
                }
                ui.separator();
                if visible.is_empty() {
                    ui.label("No documents match your search.");
                    if ui.button("Clear search and filters").clicked() {
                        state.query.clear(); state.form.clear();
                    }
                    return;
                }
                // Render details after the list so selection takes effect immediately.
                let wide = ui.available_width() >= 560.0;
                if wide {
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(220.0);
                            ui.set_max_width(220.0);
                            egui::ScrollArea::vertical().id_salt("library-list-wide")
                                .max_height(340.0).show(ui, |ui| library_list(ui, &visible, &mut state.selected, &self.library_cache, busy, &mut action));
                        });
                        ui.separator();
                        ui.vertical(|ui| {
                            ui.set_max_width(400.0);
                            library_details(ui, state.selected, downloaded(state.selected), busy, &mut action);
                        });
                    });
                } else {
                    egui::ScrollArea::vertical().id_salt("library-list-narrow")
                        .max_height(130.0).show(ui, |ui| library_list(ui, &visible, &mut state.selected, &self.library_cache, busy, &mut action));
                    ui.separator();
                    library_details(ui, state.selected, downloaded(state.selected), busy, &mut action);
                }
            });
        if !open {
            return;
        }
        self.library_window = Some(state);
        match action {
            Some(LibraryAction::Open(index)) => {
                if self
                    .library_cache
                    .files
                    .contains_key(&ENTRIES[index].file().path)
                {
                    self.open_cached_library_entry(index);
                } else {
                    self.download_library_indices([index], Some(index));
                }
            }
            Some(LibraryAction::DownloadAll) => {
                let missing: Vec<_> = ENTRIES
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| !self.library_cache.files.contains_key(&entry.file().path))
                    .map(|(index, _)| index)
                    .collect();
                self.download_library_indices(missing, None);
            }
            Some(LibraryAction::Check) => {
                self.start_library_job(LibraryOperation::CheckUpdates, JobKind::Check)
            }
            Some(LibraryAction::Update) => {
                let indices: Vec<_> = self.library_cache.updates.keys().copied().collect();
                self.download_library_indices(indices, None);
            }
            Some(LibraryAction::Import) => {
                self.start_library_job(LibraryOperation::ImportFolder, JobKind::Import)
            }
            None => {}
        }
    }
}

enum LibraryAction {
    Open(usize),
    DownloadAll,
    Check,
    Update,
    Import,
}

fn library_list(
    ui: &mut egui::Ui,
    visible: &[usize],
    selected: &mut usize,
    cache: &LibraryCache,
    busy: bool,
    action: &mut Option<LibraryAction>,
) {
    for &index in visible {
        let entry = &ENTRIES[index];
        let status = if cache.updates.contains_key(&index) {
            " · Update available"
        } else if cache.files.contains_key(&entry.file().path) {
            " · Downloaded"
        } else {
            ""
        };
        let response = ui.add(
            egui::Button::selectable(
                *selected == index,
                format!(
                    "{}\n{} · {}{}",
                    entry.title, entry.author, entry.year, status
                ),
            )
            .wrap(),
        );
        if response.clicked() {
            *selected = index;
        }
        if response.double_clicked() && !busy {
            *action = Some(LibraryAction::Open(index));
        }
    }
}

fn library_details(
    ui: &mut egui::Ui,
    index: usize,
    downloaded: bool,
    busy: bool,
    action: &mut Option<LibraryAction>,
) {
    ui.set_max_width(ui.available_width().min(400.0));
    let entry = &ENTRIES[index];
    ui.add(egui::Label::new(egui::RichText::new(entry.title).heading()).wrap());
    ui.add(
        egui::Label::new(format!(
            "{} · {} · {}",
            entry.author, entry.year, entry.form
        ))
        .wrap(),
    );
    ui.add_space(6.0);
    ui.add(egui::Label::new(entry.description).wrap());
    ui.add_space(6.0);
    ui.add(egui::Label::new(egui::RichText::new(entry.credit).weak()).wrap());
    ui.add_space(10.0);
    let label = if downloaded {
        "Open document"
    } else {
        "Download and open"
    };
    if ui.add_enabled(!busy, egui::Button::new(label)).clicked() {
        *action = Some(LibraryAction::Open(index));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(entry: &LibraryEntry) -> Vec<u8> {
        let folder = if entry.form == "Screenplay" {
            "screenplays"
        } else {
            "novels"
        };
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../library")
            .join(folder)
            .join(entry.filename);
        std::fs::read(path).unwrap()
    }

    impl LibraryEntry {
        fn test_session(&self) -> Result<Session, String> {
            self.session(&bytes(self))
        }
    }

    #[test]
    fn repository_entries_open_as_unsaved_documents() {
        for entry in ENTRIES {
            let session = entry.test_session().unwrap();
            assert_eq!(session.document.title_page.title, entry.title);
            match entry.form {
                "Screenplay" => assert!(session.document.kind.is_screenplay()),
                "Novel" => assert!(session.document.kind.is_novel()),
                _ => panic!("Unexpected library form"),
            }
            assert!(!session.document.paragraphs.is_empty());
            assert!(session.path.is_none());
        }
    }

    #[test]
    fn middlemarch_retains_novel_structure() {
        let document = ENTRIES
            .iter()
            .find(|entry| entry.title == "Middlemarch")
            .unwrap()
            .test_session()
            .unwrap()
            .document;
        assert!(document.kind.is_novel());
        assert_eq!(document.title_page.author, "George Eliot");
        let count = |name| {
            document
                .paragraphs
                .iter()
                .filter(|p| p.definition.as_deref() == Some(name))
                .count()
        };
        assert_eq!(count("Part Heading"), 8);
        assert_eq!(count("Chapter Title"), 88);
        assert_eq!(count("Epigraph"), 87);
        assert!(document.paragraphs.iter().any(|p| p.text == "FINALE."));
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| !p.style_ranges.is_empty())
        );
    }

    #[test]
    fn latest_library_editions_retain_structure() {
        for (title, author, chapter_titles) in [
            ("A Room with a View", "E. M. Forster", 20),
            ("The Adventures of Tom Sawyer", "Mark Twain", 35),
            ("The Time Machine", "H. G. Wells", 17),
            ("Ulysses", "James Joyce", 18),
            ("Adventures of Huckleberry Finn", "Mark Twain", 43),
            (
                "The Strange Case of Dr. Jekyll and Mr. Hyde",
                "Robert Louis Stevenson",
                10,
            ),
            ("The Enchanted April", "Elizabeth von Arnim", 22),
            ("Cranford", "Elizabeth Cleghorn Gaskell", 16),
            ("The King in Yellow", "Robert W. Chambers", 10),
            ("Emma", "Jane Austen", 55),
            ("The Scarlet Letter", "Nathaniel Hawthorne", 24),
            (
                "Gulliver’s Travels into Several Remote Nations of the World",
                "Jonathan Swift",
                39,
            ),
            ("Twenty Thousand Leagues under the Sea", "Jules Verne", 46),
            ("Carmilla", "Joseph Sheridan Le Fanu", 17),
            (
                "The Importance of Being Earnest: A Trivial Comedy for Serious People",
                "Oscar Wilde",
                0,
            ),
            ("Peter and Wendy", "J. M. Barrie", 17),
            ("The Jungle Book", "Rudyard Kipling", 14),
        ] {
            let document = ENTRIES
                .iter()
                .find(|entry| entry.title == title)
                .unwrap()
                .test_session()
                .unwrap()
                .document;
            assert!(document.kind.is_novel(), "{title}");
            assert_eq!(document.title_page.author, author);
            assert_eq!(
                document
                    .paragraphs
                    .iter()
                    .filter(|p| p.definition.as_deref() == Some("Chapter Title"))
                    .count(),
                chapter_titles,
                "{title}"
            );
        }
    }

    #[test]
    fn recent_novel_editions_retain_structure() {
        for (title, author, chapter_titles) in [
            ("Jane Eyre: An Autobiography", "Charlotte Brontë", 38),
            ("The Picture of Dorian Gray", "Oscar Wilde", 20),
            ("Les Misérables", "Victor Hugo", 365),
            ("Great Expectations", "Charles Dickens", 59),
            ("Crime and Punishment", "Fyodor Dostoevsky", 41),
            ("The Brothers Karamazov", "Fyodor Dostoevsky", 96),
            ("The Great Gatsby", "F. Scott Fitzgerald", 9),
            ("The Metamorphosis", "Franz Kafka", 3),
        ] {
            let document = ENTRIES
                .iter()
                .find(|entry| entry.title == title)
                .unwrap()
                .test_session()
                .unwrap()
                .document;
            assert!(document.kind.is_novel(), "{title}");
            assert_eq!(document.title_page.author, author);
            assert_eq!(
                document
                    .paragraphs
                    .iter()
                    .filter(|p| p.definition.as_deref() == Some("Chapter Title"))
                    .count(),
                chapter_titles,
                "{title}"
            );
        }
    }

    #[test]
    fn new_gutenberg_editions_retain_novel_structure() {
        for (title, author, chapter_titles) in [
            (
                "Frankenstein; Or, The Modern Prometheus",
                "Mary Wollstonecraft Shelley",
                28,
            ),
            (
                "The Adventures of Sherlock Holmes",
                "Arthur Conan Doyle",
                12,
            ),
            (
                "The Complete Works of William Shakespeare",
                "William Shakespeare",
                44,
            ),
            ("Dracula", "Bram Stoker", 28),
            ("War and Peace", "Leo Tolstoy", 365),
            ("A Tale of Two Cities", "Charles Dickens", 45),
        ] {
            let document = ENTRIES
                .iter()
                .find(|entry| entry.title == title)
                .unwrap()
                .test_session()
                .unwrap()
                .document;
            assert!(document.kind.is_novel(), "{title}");
            assert_eq!(document.title_page.author, author);
            assert_eq!(
                document
                    .paragraphs
                    .iter()
                    .filter(|p| p.definition.as_deref() == Some("Chapter Title"))
                    .count(),
                chapter_titles,
                "{title}"
            );
            if title == "The Complete Works of William Shakespeare" {
                assert!(document.paragraphs.iter().any(|p| p.text == "THE SONNETS"));
                assert!(document.paragraphs.iter().any(|p| p.text == "ACT I"));
                assert!(
                    document
                        .paragraphs
                        .iter()
                        .any(|p| p.definition.as_deref() == Some("Poetry / Verse"))
                );
            }
        }
    }

    #[test]
    fn pride_and_prejudice_retains_novel_structure() {
        let document = ENTRIES
            .iter()
            .find(|entry| entry.title == "Pride and Prejudice")
            .unwrap()
            .test_session()
            .unwrap()
            .document;
        assert!(document.kind.is_novel());
        assert_eq!(document.title_page.author, "Jane Austen");
        let chapters: Vec<_> = document
            .paragraphs
            .iter()
            .filter(|p| p.definition.as_deref() == Some("Chapter Title"))
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(chapters.len(), 62);
        assert_eq!(chapters[0], "Preface");
        assert_eq!(chapters[1], "Chapter I.");
        assert_eq!(chapters[61], "CHAPTER LXI.");
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| p.definition.as_deref() == Some("Block Quote"))
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| !p.style_ranges.is_empty())
        );
    }

    #[test]
    fn wuthering_heights_retains_novel_structure() {
        let document = ENTRIES
            .iter()
            .find(|entry| entry.title == "Wuthering Heights")
            .unwrap()
            .test_session()
            .unwrap()
            .document;
        assert!(document.kind.is_novel());
        assert_eq!(document.title_page.author, "Emily Brontë");
        let chapters: Vec<_> = document
            .paragraphs
            .iter()
            .filter(|p| p.definition.as_deref() == Some("Chapter Title"))
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(chapters.len(), 34);
        assert_eq!(chapters[0], "CHAPTER I");
        assert_eq!(chapters[33], "CHAPTER XXXIV");
        let count = |name| {
            document
                .paragraphs
                .iter()
                .filter(|p| p.definition.as_deref() == Some(name))
                .count()
        };
        assert_eq!(count("Scene Break"), 11);
        assert_eq!(count("Poetry / Verse"), 1);
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| !p.style_ranges.is_empty())
        );
    }

    #[test]
    fn grimms_fairy_tales_retains_novel_structure() {
        let document = ENTRIES
            .iter()
            .find(|entry| entry.title == "Grimms’ Fairy Tales")
            .unwrap()
            .test_session()
            .unwrap()
            .document;
        assert!(document.kind.is_novel());
        assert_eq!(document.title_page.author, "Jacob Grimm and Wilhelm Grimm");
        let count = |name| {
            document
                .paragraphs
                .iter()
                .filter(|p| p.definition.as_deref() == Some(name))
                .count()
        };
        let tales: Vec<_> = document
            .paragraphs
            .iter()
            .filter(|p| p.definition.as_deref() == Some("Chapter Title"))
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(tales.len(), 62);
        assert_eq!(tales[0], "THE GOLDEN BIRD");
        assert_eq!(tales[61], "SNOW-WHITE AND ROSE-RED");
        assert_eq!(count("Poetry / Verse"), 94);
        assert_eq!(count("Note"), 4);
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| !p.style_ranges.is_empty())
        );
    }

    #[test]
    fn war_of_the_worlds_retains_novel_structure() {
        let document = ENTRIES
            .iter()
            .find(|entry| entry.title == "The War of the Worlds")
            .unwrap()
            .test_session()
            .unwrap()
            .document;
        assert!(document.kind.is_novel());
        assert_eq!(document.title_page.author, "H. G. Wells");
        let parts: Vec<_> = document
            .paragraphs
            .iter()
            .filter(|p| p.definition.as_deref() == Some("Part Heading"))
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(
            parts,
            [
                "BOOK ONE
THE COMING OF THE MARTIANS",
                "BOOK TWO
THE EARTH UNDER THE MARTIANS."
            ]
        );
        let chapters: Vec<_> = document
            .paragraphs
            .iter()
            .filter(|p| p.definition.as_deref() == Some("Chapter Title"))
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(chapters.len(), 27);
        assert_eq!(chapters[0], "I.");
        assert_eq!(chapters[16], "XVII.");
        assert_eq!(chapters[17], "I.");
        assert_eq!(chapters[26], "X.");
        assert_eq!(
            document
                .paragraphs
                .iter()
                .filter(|p| p.definition.as_deref() == Some("Chapter Subtitle"))
                .count(),
            27
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| p.text == "THE EPILOGUE.")
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| p.definition.as_deref() == Some("Epigraph"))
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| !p.style_ranges.is_empty())
        );
    }

    #[test]
    fn treasure_island_retains_novel_structure() {
        let document = ENTRIES
            .iter()
            .find(|entry| entry.title == "Treasure Island")
            .unwrap()
            .test_session()
            .unwrap()
            .document;
        assert!(document.kind.is_novel());
        assert_eq!(document.title_page.author, "Robert Louis Stevenson");
        let chapters: Vec<_> = document
            .paragraphs
            .iter()
            .filter(|p| p.definition.as_deref() == Some("Chapter Title"))
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(chapters.len(), 34);
        assert_eq!(chapters[0], "I");
        assert_eq!(chapters[33], "XXXIV");
        let count = |name| {
            document
                .paragraphs
                .iter()
                .filter(|p| p.definition.as_deref() == Some(name))
                .count()
        };
        assert_eq!(count("Part Heading"), 6);
        assert_eq!(count("Chapter Subtitle"), 34);
        assert_eq!(count("Poetry / Verse"), 7);
        assert!(count("Dedication") > 0 && count("Block Quote") > 0);
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| !p.style_ranges.is_empty())
        );
    }

    #[test]
    fn anne_of_green_gables_retains_novel_structure() {
        let document = ENTRIES
            .iter()
            .find(|entry| entry.title == "Anne of Green Gables")
            .unwrap()
            .test_session()
            .unwrap()
            .document;
        assert!(document.kind.is_novel());
        assert_eq!(document.title_page.author, "L. M. Montgomery");
        let chapters: Vec<_> = document
            .paragraphs
            .iter()
            .filter(|p| p.definition.as_deref() == Some("Chapter Title"))
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(chapters.len(), 38);
        assert_eq!(chapters[0], "CHAPTER I.");
        assert_eq!(chapters[37], "CHAPTER XXXVIII.");
        assert_eq!(
            document
                .paragraphs
                .iter()
                .filter(|p| p.definition.as_deref() == Some("Chapter Subtitle"))
                .count(),
            38
        );
        assert_eq!(
            document
                .paragraphs
                .iter()
                .filter(|p| p.definition.as_deref() == Some("Poetry / Verse"))
                .count(),
            9
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| p.definition.as_deref() == Some("Block Quote"))
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| !p.style_ranges.is_empty())
        );
    }

    #[test]
    fn christmas_carol_retains_novel_structure() {
        let document = ENTRIES
            .iter()
            .find(|entry| entry.filename == "a-christmas-carol.scrupulous")
            .unwrap()
            .test_session()
            .unwrap()
            .document;
        assert!(document.kind.is_novel());
        assert_eq!(document.title_page.author, "Charles Dickens");
        let chapters: Vec<_> = document
            .paragraphs
            .iter()
            .filter(|p| p.definition.as_deref() == Some("Chapter Title"))
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(
            chapters,
            [
                "STAVE ONE.",
                "STAVE TWO.",
                "STAVE THREE.",
                "STAVE FOUR.",
                "STAVE FIVE."
            ]
        );
        assert_eq!(
            document
                .paragraphs
                .iter()
                .filter(|p| p.definition.as_deref() == Some("Chapter Subtitle"))
                .count(),
            5
        );
        assert!(document.paragraphs.iter().any(|p| p.text == "PREFACE"));
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| p.definition.as_deref() == Some("Poetry / Verse"))
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| !p.style_ranges.is_empty())
        );
    }

    #[test]
    fn alice_retains_novel_structure() {
        let document = ENTRIES
            .iter()
            .find(|entry| entry.author == "Lewis Carroll")
            .unwrap()
            .test_session()
            .unwrap()
            .document;
        assert_eq!(document.title_page.author, "Lewis Carroll");
        assert_eq!(
            document
                .paragraphs
                .iter()
                .filter(|p| p.definition.as_deref() == Some("Chapter Title"))
                .count(),
            12
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| p.definition.as_deref() == Some("Poetry / Verse"))
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| !p.style_ranges.is_empty())
        );
    }

    #[test]
    fn moby_dick_retains_novel_structure() {
        let document = ENTRIES
            .iter()
            .find(|entry| entry.author == "Herman Melville")
            .unwrap()
            .test_session()
            .unwrap()
            .document;
        assert_eq!(document.title_page.author, "Herman Melville");
        let chapters: Vec<_> = document
            .paragraphs
            .iter()
            .filter(|p| p.definition.as_deref() == Some("Chapter Title"))
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(chapters.len(), 138);
        assert!(chapters[0].starts_with("ETYMOLOGY."));
        assert!(chapters[137].eq_ignore_ascii_case("Epilogue"));
        for (number, chapter) in chapters[2..137].iter().enumerate() {
            assert!(chapter.starts_with(&format!("CHAPTER {}.", number + 1)));
        }
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| p.definition.as_deref() == Some("Poetry / Verse"))
        );
    }

    #[test]
    fn wizard_of_oz_retains_novel_structure() {
        let document = ENTRIES
            .iter()
            .find(|entry| entry.author == "L. Frank Baum")
            .unwrap()
            .test_session()
            .unwrap()
            .document;
        assert_eq!(document.title_page.author, "L. Frank Baum");
        assert_eq!(
            document
                .paragraphs
                .iter()
                .filter(|p| p.definition.as_deref() == Some("Chapter Subtitle"))
                .count(),
            24
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| p.definition.as_deref() == Some("Dedication"))
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| p.definition.as_deref() == Some("Poetry / Verse"))
        );
    }

    #[test]
    fn little_women_retains_novel_structure() {
        let document = ENTRIES
            .iter()
            .find(|entry| entry.author == "Louisa May Alcott")
            .unwrap()
            .test_session()
            .unwrap()
            .document;
        assert_eq!(document.title_page.author, "Louisa May Alcott");
        assert_eq!(
            document
                .paragraphs
                .iter()
                .filter(|p| p.definition.as_deref() == Some("Chapter Title"))
                .count(),
            47
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| p.definition.as_deref() == Some("Part Heading"))
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| p.definition.as_deref() == Some("Poetry / Verse"))
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| !p.style_ranges.is_empty())
        );
    }

    #[test]
    fn monte_cristo_retains_novel_structure() {
        let document = ENTRIES
            .iter()
            .find(|entry| entry.title == "The Count of Monte Cristo")
            .unwrap()
            .test_session()
            .unwrap()
            .document;
        assert_eq!(
            document.title_page.author,
            "Alexandre Dumas and Auguste Maquet"
        );
        assert_eq!(
            document
                .paragraphs
                .iter()
                .filter(|p| p.definition.as_deref() == Some("Chapter Title"))
                .count(),
            117
        );
        assert!(document.paragraphs.iter().any(|p| p.text == "FOOTNOTES:"));
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| p.text.starts_with("[30]"))
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| !p.style_ranges.is_empty())
        );
    }

    #[test]
    fn catalog_search_filters_by_form_and_author() {
        let entry = ENTRIES
            .iter()
            .find(|entry| entry.filename == "his-girl-friday.scrupulous")
            .unwrap();
        assert!(entry.matches("lederer", "Screenplay"));
        assert!(!entry.matches("lederer", "Novel"));
        assert!(!entry.matches("riskin", ""));
    }

    #[test]
    fn opening_a_library_copy_preserves_the_existing_document() {
        let mut app = ScriptApp::without_document();
        let ctx = egui::Context::default();
        assert!(
            app.menu_action_state(crate::MenuAction::Library, &ctx)
                .enabled
        );
        assert!(app.open_library_entry(0, &bytes(&ENTRIES[0])).is_ok());
        let first = app.active_document;
        assert!(app.session.path.is_none());
        assert!(app.open_library_entry(1, &bytes(&ENTRIES[1])).is_ok());
        assert_ne!(first, app.active_document);
        assert_eq!(app.session.document.title_page.title, ENTRIES[1].title);
        assert!(app.library.projects.iter().any(|project| {
            project
                .documents
                .iter()
                .any(|document| document.id == first && document.title == ENTRIES[0].title)
        }));
        assert!(app.open_library_entry(3, &bytes(&ENTRIES[3])).is_ok());
        assert!(app.session.document.kind.is_novel());
        assert!(app.session.path.is_none());
        assert!(app.open_library_entry(4, &bytes(&ENTRIES[4])).is_ok());
        assert!(app.session.document.kind.is_novel());
        assert!(app.session.path.is_none());
        assert!(app.open_library_entry(5, &bytes(&ENTRIES[5])).is_ok());
        assert!(app.session.document.kind.is_novel());
        assert!(app.session.path.is_none());
        assert!(app.open_library_entry(6, &bytes(&ENTRIES[6])).is_ok());
        assert!(app.session.document.kind.is_novel());
        assert!(app.session.path.is_none());
        assert!(app.open_library_entry(7, &bytes(&ENTRIES[7])).is_ok());
        assert!(app.session.document.kind.is_novel());
        assert!(app.session.path.is_none());
        assert!(app.unsaved());
    }

    #[test]
    fn git_blob_hash_and_tree_parsing_match_github() {
        assert_eq!(
            library_blob_hash(b"hello\n"),
            "ce013625030ba8dba906f756967f9e9ca394464a"
        );
        let tree = br#"{"truncated":false,"tree":[{"path":"library/novels/test.scrupulous","sha":"ce013625030ba8dba906f756967f9e9ca394464a"},{"path":"README.md","sha":"ce013625030ba8dba906f756967f9e9ca394464a"}]}"#;
        let parsed = parse_library_tree(tree).unwrap();
        assert_eq!(parsed.len(), 1);
        assert!(parsed.contains_key("novels/test.scrupulous"));
        assert!(parse_library_tree(br#"{"truncated":true,"tree":[]}"#).is_err());
        assert!(parse_library_tree(b"not json").is_err());
    }

    #[test]
    fn restored_documents_open_offline_and_updates_are_explicit() {
        let mut app = ScriptApp::without_document();
        let file = ENTRIES[0].file();
        let original = bytes(&ENTRIES[0]);
        app.restore_library_files(Ok(vec![
            LibraryStoredFile {
                path: file.path.clone(),
                bytes: original.clone(),
            },
            LibraryStoredFile {
                path: "../outside".into(),
                bytes: vec![1],
            },
        ]));
        assert_eq!(app.library_cache.files.len(), 1);
        app.library_window = Some(LibraryWindow::default());
        app.start_library_job(LibraryOperation::CheckUpdates, JobKind::Check);
        let check = app.take_library_request().unwrap();
        let new_hash = library_blob_hash(b"new version");
        let mut tree = BTreeMap::new();
        tree.insert(file.path.clone(), new_hash.clone());
        app.finish_library_request(check.id, Ok(LibraryResponse::Checked(tree)));
        assert_eq!(app.library_cache.updates.get(&0), Some(&new_hash));
        assert_eq!(app.library_cache.files.get(&file.path), Some(&original));
        app.download_library_indices([0], None);
        let download = app.take_library_request().unwrap();
        assert!(matches!(download.operation, LibraryOperation::Download(_)));
        app.finish_library_request(
            download.id,
            Ok(LibraryResponse::Downloaded {
                files: vec![LibraryStoredFile {
                    path: file.path.clone(),
                    bytes: b"even newer version".to_vec(),
                }],
                errors: vec!["Another file failed".into()],
            }),
        );
        assert!(app.library_cache.updates.is_empty());
        assert!(app.library_cache.error.is_some());
        // Restore the valid saved copy and open it without issuing a network request.
        app.restore_library_files(Ok(vec![LibraryStoredFile {
            path: file.path,
            bytes: original,
        }]));
        app.open_cached_library_entry(0);
        assert_eq!(app.session.document.title_page.title, ENTRIES[0].title);
        assert!(app.take_library_request().is_none());
    }

    #[test]
    fn bulk_download_requests_only_missing_files_and_ignores_stale_results() {
        let mut app = ScriptApp::without_document();
        app.restore_library_files(Ok(vec![LibraryStoredFile {
            path: ENTRIES[0].file().path,
            bytes: bytes(&ENTRIES[0]),
        }]));
        app.download_library_indices(1..ENTRIES.len(), None);
        let request = app.take_library_request().unwrap();
        let LibraryOperation::Download(files) = request.operation else {
            panic!("Expected download");
        };
        assert_eq!(files.len(), ENTRIES.len() - 1);
        app.finish_library_request(request.id + 1, Err("stale".into()));
        assert!(app.library_cache.job.is_some());
        app.finish_library_request(request.id, Err("Network unavailable".into()));
        assert!(app.library_cache.job.is_none());
        assert_eq!(
            app.library_cache.error.as_deref(),
            Some("Network unavailable")
        );
    }

    #[test]
    fn library_menu_state_tracks_the_window() {
        let mut app = ScriptApp::without_document();
        let ctx = egui::Context::default();
        let before = app.menu_sync_hash(&ctx, false);
        app.run_menu_action(crate::MenuAction::Library, &ctx);
        assert!(
            app.menu_action_state(crate::MenuAction::Library, &ctx)
                .checked
        );
        assert_ne!(before, app.menu_sync_hash(&ctx, false));
        app.run_menu_action(crate::MenuAction::Library, &ctx);
        assert!(
            !app.menu_action_state(crate::MenuAction::Library, &ctx)
                .checked
        );
    }
}
