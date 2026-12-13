# Screenplay and novel grammar rules

Scrupulous keeps the screenplay-aware coordinator in `src/grammar.rs` and puts each check in its own public module under `src/grammar/rules/`. Import a root rule through `scrupulous_suggest::grammar::rules::<module>::check`, or a word-choice rule through `scrupulous_suggest::grammar::rules::word_choice::<module>::check`; `grammar::check` remains the context-aware entry point used by the app.

## Writing-mode coverage

Screenplay action receives helper-verb, pronoun-case, comma-splice, and long-sentence checks. General and compound-subject agreement checks are disabled for screenplay action and dialogue. Dialogue still receives punctuation, targeted indefinite-pronoun agreement, and word-choice checks. New Harper-derived missing-helper, infinitive, progressive, mass-noun, classical-plural, and irregular-form checks run in action only. Neither action nor dialogue is restricted to a narrative tense. Parentheticals keep their existing narrow set of checks.

Novel prose and dialogue share the general grammar and word-choice rules, including subject–verb agreement, without an automatic narrative tense check. The new structural and morphology checks, along with comma-splice, pronoun-case, and quote-matching checks, apply to novel prose. The new phrase corrections and mechanical apostrophe/ordinal checks also run in novel dialogue. Verse receives only low-risk spacing checks, and display headings remain untouched.

## Rule modules

| Module | Scope |
|---|---|
| `screenplay_format` | Uppercase scene headings, character cues, transitions, and shots |
| `scene_heading_prefix` | `INT.` and `EXT.` scene-heading prefixes |
| `repeated_words` | Repeated words, with allowance for screenplay dialogue stutters |
| `articles` | `a` / `an` based on likely pronunciation |
| `comma_splices` | Commas joining two likely independent clauses |
| `unclosed_quotes` | Unmatched straight and curly double quotes in prose/action blocks |
| `pronoun_case` | Subjective pronouns after prepositions in action and prose |
| `fewer_less` | Count nouns with `fewer`; mass nouns with `less` |
| `double_comparatives` | Redundant forms such as `more better` and `most fastest` |
| `indefinite_pronoun_agreement` | Singular verbs after `each`, `either`, and `neither of` phrases |
| `introductory_commas` | Commas after common opening time and transition phrases |
| `word_choice` | Dispatcher for the standalone confusion rules listed below |
| `word_choice::than_then` | Comparative `than` and temporal `then` |
| `word_choice::where_were` | Contextual `where` / `were` |
| `word_choice::who_whose` | Possessive `whose` and contraction `who's` |
| `word_choice::quiet_quite` | Contextual `quiet` / `quite` |
| `word_choice::past_passed` | `past` / `passed` in movement and time phrases |
| `word_choice::your_youre` | `your` / `you're` |
| `word_choice::its_its` | Possessive `its` / contraction `it's` |
| `word_choice::their_there` | `their` / `there` / `they're` |
| `word_choice::to_too` | Excess, additive “me too,” and fixed infinitive expressions such as “too big to fail” |
| `word_choice::possessive_pronouns` | Apostrophes in possessive pronouns |
| `word_choice::a_part_apart` | Contextual `a part` / `apart` corrections |
| `word_choice::ever_every` | `ever` / `every` typo after auxiliaries and subject pronouns |
| `word_choice::all_hell_break_loose` | The fixed idiom “all hell breaks loose” |
| `word_choice::all_intents_and_purposes` | Common mishearings of “all intents and purposes” |
| `word_choice::despite_of` | Corrects “despite of,” with “in spite of” as an alternative |
| `word_choice::except_of` | Corrects “except of” while preserving “except of course” |
| `word_choice::be_allowed` | Missing “be” in “will not be allowed” and “won't be allowed” |
| `word_choice::was_aloud` | `aloud` / `allowed` in permission phrases |
| `word_choice::waist_waste` | `waist` / `waste` before abstract nouns |
| `word_choice::loose_lose` | `loose` / `lose` in common loss phrases |
| `word_choice::breath_breathe` | Noun `breath` / verb `breathe` in clear contexts |
| `word_choice::everyday_every_day` | Adjective `everyday` / frequency phrase `every day` |
| `word_choice::could_care_less` | The indifference idiom `couldn't care less` |
| `word_choice::bated_baited` | `bated breath` / `baited breath` |
| `word_choice::moot_point` | `moot point` / `mute point` |
| `word_choice::sneak_peek` | `sneak peek` / `sneak peak` |
| `word_choice::deep_seated` | `deep-seated` / `deep seeded` |
| `word_choice::all_the_sudden` | `all of a sudden` / `all the sudden` |
| `word_choice::take_for_granted` | `take for granted` / `take for granite` |
| `word_choice::who_whom` | `who` as a subject instead of `whom` in clear verb patterns |
| `word_choice::bare_in_mind` | “bare in mind” → “bear in mind” |
| `word_choice::bare_with_me` | “bare with me/us/him/her/them” → “bear with …” |
| `word_choice::free_rein` | “free reign” → “free rein” |
| `word_choice::beck_and_call` | Possessive “back and call” / “beckon call”; preserves “step back and call” |
| `word_choice::case_in_point` | “case and point” → “case in point”; preserves literal “point out/at/to” |
| `word_choice::whet_your_appetite` | “wet your appetite” and inflections → “whet your appetite” |
| `word_choice::wreak_havoc` | “wreck havoc” and inflections → “wreak havoc” |
| `word_choice::pique_interest` | “peaked/peeked his interest” → “piqued his interest” |
| `word_choice::rogue_rouge` | Targeted “go rogue,” place-name, and makeup confusions |
| `word_choice::worse_worst` | Targeted comparative, superlative, and fixed-expression confusions |
| `word_choice::spinal_chord` | Anatomical and electrical “chord/chords” → “cord/cords” |
| `word_choice::strike_chord` | “strike a cord” in clear emotional/audience contexts; preserves physical cords |
| `word_choice::looks_likes` | Extra “s” in “looks/looked/looking likes” |
| `word_choice::supposed_to` | “suppose to” after forms of “be”; preserves “what do you suppose to be true?” |
| `word_choice::use_to_used_to` | “use to” after forms of “be” or “get” meaning accustomed to |
| `one_of_the_plural` | Plural nouns after “one of the” |
| `apostrophes` | Missing or mistyped apostrophes, plus contextual “lets” / “let’s” in both directions |
| `misused_of` | “Could of” and similar auxiliary errors |
| `discourse_markers` | Introductory commas |
| `quote_spacing` | Spacing around dialogue quotes |
| `punctuation_spacing` | Spacing around punctuation |
| `ellipsis_length` | Three-period screenplay ellipses |
| `sentence_spacing` | Spacing after sentence-ending punctuation |
| `sentence_capitalization` | Sentence starts, accounting for screenplay fragments, parentheticals, and ellipses |
| `first_person_pronoun` | Capitalization of `I` |
| `action_subject_verb_agreement` | Agreement for common, named, indefinite, and “one of the” action subjects |
| `compound_subject_agreement` | Agreement for subjects joined by “and” |
| `there_agreement` | Agreement in “there is/are” constructions |
| `inflected_verb_after_helper` | Base verbs after do-support; participles after auxiliaries |
| `double_modals` | Adjacent modal verbs |
| `long_action_sentences` | Long action sentences |
| `modal_be_adjective` | Missing “be” before curated adjectives after modals, in narrative only |
| `missing_to` | Missing infinitive “to” after curated controllers, in narrative only |
| `it_time_auxiliary` | “it time to/for” at clear clause starts, in narrative only |
| `inflected_verb_after_to` | Base forms in clear infinitive contexts, in narrative only |
| `will_non_lemma` | Verb forms after “will/shall,” with progressive alternatives, in narrative only |
| `progressive_needs_be` | “I have / I’ve looking”; offers progressive and perfect-progressive alternatives, in narrative only |
| `each_others_possessive` | Reciprocal possession in “each others hands” |
| `plural_decades` | Apostrophes in contextually clear plural decades and ages; preserves singular-year possessives |
| `correct_number_suffix` | Ordinal suffixes including 11th/12th/13th and larger numbers; preserves suffix casing |
| `criteria_phenomena` | Classical singular/plural forms after explicit determiners and numbers, in narrative only |
| `mass_nouns` | Curated uncountable nouns and count-unit suggestions; preserves count senses, in narrative only |
| `regular_irregulars` | Curated irregular nouns and verbs, with auxiliary-aware suggestions and name exceptions, in narrative only |
| `extra_spaces` | Repeated spaces in prose blocks |

The helper modules `action_verb_data`, `action_subjects`, `screenplay_nouns`, `word_choice_support`, `action_support`, `verb_forms`, and `sentence_support` hold shared data and utilities; they are not enabled rules.

## Harper source and adaptation

Harper's linter implementations depend on its own `Document`, token metadata, POS tags, `Lint`, and expression APIs, so they cannot be imported as standalone Scrupulous checks without pulling in Harper's engine. Scrupulous keeps its existing `Issue` API and imports only screenplay-relevant behavior as individual, context-aware modules. Source references are recorded in the relevant rule files and in [ATTRIBUTION.md](../ATTRIBUTION.md); Harper's Apache-2.0 license remains in the repository.


## Settings and conservative matching

The new phrase rules use `Options::check_word_choice`. The nine structural and morphology additions use `check_grammar_rules` and run only in screenplay action or novel prose. Reciprocal possessives and plural decades use `check_punctuation`; ordinal suffixes use `check_formatting`. All remain individually importable through their public `check` functions.

The adaptations use curated patterns rather than Harper's full POS engine. Their coverage is deliberately narrower where noun/verb ambiguity, physical action, dialect, or names could otherwise cause false positives. Corrections preserve UTF-8 byte spans and unchanged surrounding text. Progressive-helper errors retain alternatives when the intended tense is uncertain; no rule enforces a narrative tense. Editorial preferences such as contraction avoidance, profanity filtering, informal-form expansion, and double negatives are not enabled by this addition.

Regression coverage lives in `src/grammar/rules/harper_tests.rs`, including correction application, valid-expression exceptions, casing, Unicode, apostrophe styles, option switches, and screenplay/novel context routing.
