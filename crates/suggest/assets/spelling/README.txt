Moby Word II shards
===================

The MobyWordsSingle, MobyWordsCompound, MobyWordsPlaces, MobyWordsNames, and
MobyWordsAcronyms folders contain the plain-text word lists loaded by Scrupulous.
Each list is sorted and contains one lowercase spelling per line. Files are split
by the spelling's first character: A-Z, with Other for non-ASCII letters and symbols.

Word Completion Suggestions capitalize the first letter of names and places,
and show acronyms in ALL CAPS. Acronym casing takes precedence for spellings
that also appear in other Moby categories. Prefix matching and stored spelling
lists remain lowercase; suggestions keep their casing when inserted.

The lists are editable directly. Moby Word II provenance and licensing are in
Dictionary-LICENSE.txt.

ScrupulousWords shards
======================

The ScrupulousWordsStandard and ScrupulousWordsUncensored folders supplement
Moby Word II with contemporary technology, social, cultural, health, everyday,
regional, technical, inflected, and slang vocabulary. Each contains lowercase
words sorted into first-character shards A-Z; Other is for entries that do not
begin with an ASCII letter.
Profanity, vulgar insults, and explicit sexual slang are in the Uncensored
folder. The Standard folder retains neutral and educational terminology.
Entries in both folders are deduplicated against all five Moby lists after
applying Moby hyphen normalization. Scrupulous currently loads both folders.
Their provenance and license are in Dictionary-LICENSE.txt.

The WiktionaryWords folder contains 677,148 unique lowercase English headwords
from the bundled Wiktionary dataset. It excludes spellings already present in
any other spelling-list folder. Its A-Z and Other shards follow the same sorted,
one-word-per-line format as the other lists. The list is experimental and is
off by default; enable it in Writer's Preferences > Typing > Word completion.
Enabling it requires accepting a notice. When enabled, its headwords appear in
completion suggestions. The list does not change spelling checks. Its source,
extraction method, and license are documented in Dictionary-LICENSE.txt and
assets/wiktionary/README.md.

Writer's Preferences > Typing enables Word Completion Suggestions by default.
Its nested Names, Places, and Acronyms options are all on by default and control
the matching Moby categories. Disabling a category excludes its spellings from
every completion source, including entries shared with other Moby lists.
The Modern Language checkbox is on by default and includes spellings from
ScrupulousWordsStandard. Turning it off filters these spellings from completion
suggestions while retaining their spelling recognition.
Its nested Uncensored option is off by default and controls whether
completion suggestions include spellings from ScrupulousWordsUncensored.
Each time Uncensored is enabled, the user must accept an acknowledgment that
they are over 18 years old and mature enough to read explicit language.
Canceling or dismissing the message leaves Uncensored off.
The Wiktionary Words option is also off by default. It enables suggestions from
WiktionaryWords after an experimental-use notice is accepted. The broad list
includes rare, archaic, regional, technical, offensive, explicit, and
nonstandard spellings.
Canceling or dismissing the notice leaves the option off.
The ScrupulousWords folders remain available to spelling checks.

The two 2026-10-31 expansions add 41,535 Standard spellings and 1,439 Uncensored
spellings, bringing the lists to 47,808 and 3,252 entries respectively. The
second pass contributes 26,328 Standard and 519 Uncensored spellings. Sources
include the English Speller Database (ESDB/SCOWL) 2026.02.25 through size 80,
the bundled Open English WordNet Plus, selected cuss/profane-words headwords,
and contributor-curated slang and inflections. Source versions, extraction
settings, selection details, and checks are in ScrupulousWords-SOURCES.md.
Upstream notices are retained in ESDB-LICENSE.txt, Cuss-LICENSE.txt,
ProfaneWords-LICENSE.txt, and WordNet-LICENSE.txt.

Contemporary vocabulary and slang headwords are curated with dictionary updates,
SlangDex, and Urban Dictionary as usage discovery sources. Only selected
headwords are included; definitions and example sentences are not copied.
Urban Dictionary entries are crowd-sourced. Representative references
consulted include:
  https://www.dictionary.com/articles/word-of-the-year-2026
  https://www.dictionary.com/articles/summer-word-drop-2026-5900-reasons-to-update-your-vocabulary
  https://dictionaryblog.cambridge.org/2026/07/27/new-words-27-july-2026/
  https://slangdex.com/category/internet-slang/
  https://slangdex.com/category/texting-abbreviations/
  https://slangdex.com/category/gaming-slang/
  https://slangdex.com/category/tiktok-slang/
  https://slangdex.com/category/gen-z-slang/
  https://slangdex.com/trending/
  https://languages.oup.com/about-us/annual-updates/spring-2024-1/
  https://www.cambridge.org/news-and-insights/cambridge-dictionary-adds-skibidi-delulu-and-tradwife
  https://www.ap.org/news-highlights/spotlights/2025/hard-pass-cold-brew-dad-bod-merriam-webster-adds-over-5000-words-to-collegiate-dictionary/
  https://slangdex.com/browse/
  https://slangdex.com/new/
  https://www.axios.com/2025/08/06/ai-chatgpt-star-wars-clankers
  https://slangora.com/learn/tiktok-slang-glossary-2026
  https://streamernews.gg/glossary/
  https://support.reddithelp.com/hc/en-us/articles/205313845-What-do-these-expressions-mean
  https://ao3wiki.com/glossary/
  https://media.sproutsocial.com/uploads/2025/10/The-Social-Dictionary-2.pdf
  https://sproutsocial.com/insights/?p=72884
  https://giveupinternet.com/blog/streamer-slang-glossary/
  https://www.slang.net/terms/online_gaming-all
  https://www.cyberdefinitions.com/online_gaming_terms.html
  https://www.urbandictionary.com/define.php?page=9&term=67
  https://www.urbandictionary.com/define.php?term=boy+kibble
  https://www.urbandictionary.com/define.php?term=choppelganger
  https://www.urbandictionary.com/define.php?page=1&term=insults
  https://www.urbandictionary.com/define.php?term=fucktrumpet
  https://www.urbandictionary.com/define.php?term=douchecanoe
  https://www.urbandictionary.com/define.php?term=gooncave
  https://www.urbandictionary.com/define.php?term=cockwomble
  https://www.urbandictionary.com/define.php?term=twatwaffle
  https://www.urbandictionary.com/define.php?term=fuckwit
  https://www.urbandictionary.com/define.php?term=dickwad
  https://www.urbandictionary.com/define.php?term=queef
  https://www.urbandictionary.com/define.php?term=muffdiver
  https://www.urbandictionary.com/define.php?term=shitehawk
  https://www.dictionary.com/culture/acronyms/ijbol
  https://www.dictionary.com/culture/slang/moots
  https://giveupinternet.com/blog/gen-z-slang-glossary-2026/
  https://giveupinternet.com/blog/k-pop-fandom-glossary-2026/
  https://www.mentalfloss.com/language/slang/top-gen-alpha-slang-2026
  https://knowyourmeme.com/memes/dogwater
  https://knowyourmeme.com/memes/oomf-oomfie
  https://www.netlingo.com/
  https://globalwellnessinstitute.org/wp-content/uploads/2026/05/2026-GWI-Initiative-Trends-FINAL-v2.pdf
  https://www.anthropic.com/research/effective-context-engineering-for-ai-agents
  https://openai.com/index/harness-engineering/
  https://calipzo.co/blog/new-tech-terms
  https://giveupinternet.com/blog/ai-slang-glossary/
  https://www.cambridge.org/news-and-insights/the-evolving-language-of-work
  https://www.dictionary.com/articles/supersized-summer-word-drop-2025
  https://www.dictionary.com/articles/fan-favorite-winter-word-drop-2026
  https://www.oxfordlearnersdictionaries.com/wordlist/new_words
  https://corp.oup.com/news/10-highlights-from-the-march-2026-oxford-english-dictionary-update/
  https://www.grammarbook.com/blog/definitions/new-gen-alpha-slang-2026/
  https://preply.com/en/blog/2026-slang-definitions-and-statistics/
  https://www.brookings.edu/articles/glossary-of-artificial-intelligence-terms/
  https://dictionaryblog.cambridge.org/2026/08/31/the-word-watcher-food-and-drink/
  https://dictionaryblog.cambridge.org/2026/08/04/the-word-watcher-airports-and-air-travel/
  https://dictionaryblog.cambridge.org/category/new-words/
  https://ai.thedigital.gov.ua/en/news/Speaking%20the%20same%20language%20as%20technology%3A%20National%20AI%20terminology%20glossary%20updated
  https://casrai.org/guides/ai-terms-glossary
  https://www.nbspraxis.com/glossary/
  https://panoramaglobal.org/resilience-fund/glossary-of-climate-terms/
