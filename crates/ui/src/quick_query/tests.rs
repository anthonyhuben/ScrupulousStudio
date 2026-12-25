use super::{QuickQueryMutation, answer_removals};
use scrupulous_suggest::cmudict;

fn ask(request: &str) -> String {
    let text = format!("Café.\n{request}\nContinue.");
    let cursor = "Café.\n".chars().count() + request.chars().count();
    let mutation = QuickQueryMutation::prepare(&text, cursor, true, true);
    assert!(
        matches!(mutation, Some(QuickQueryMutation::Answer { .. })),
        "{request}"
    );
    let Some(QuickQueryMutation::Answer { line, answer }) = mutation else {
        return String::new();
    };
    assert_eq!(&text[line], request);
    assert!(
        answer
            .lines()
            .all(|s| s.starts_with("%%") && s.ends_with("%%")),
        "{answer}"
    );
    let mut retained = format!("Café.\n{answer}\nContinue.");
    for range in answer_removals(&retained).into_iter().rev() {
        retained.replace_range(range, "");
    }
    assert_eq!(retained, "Café.\nContinue.", "{request}");
    answer.replace("%%", "")
}

#[test]
fn compare_extracts_definitions_instead_of_headers_and_prefers_requested_case() {
    let answer = ask("/compare apple");
    assert_eq!(answer.lines().count(), 4, "{answer}");
    for phrase in [
        "WordNet",
        "Wiktionary · apple",
        "A common, firm",
        "Webster’s 1913 · Apple · The fleshy",
        "Webster’s 1828 · apple · The fruit",
    ] {
        assert!(answer.contains(phrase), "{answer}");
    }
    assert!(ask("/wiktionary Apple").contains("New York City"));
    assert!(ask("/webster1913 beautiful").contains("Having the qualities"));
    assert!(ask("/webster1828 raven").contains("A large fowl"));
    assert!(ask("/webster1828 hush").contains("Silent"));
    assert!(ask("/compare qzxq").starts_with("No matching"));
}

#[test]
fn overview_and_browse_cover_the_bundled_sources() {
    let overview = ask("/all quiet");
    let browse = ask("/browse quiet");
    for source in [
        "WordNet",
        "Wiktionary",
        "Webster’s 1913",
        "Webster’s 1828",
        "Roget",
        "Fallows",
        "Ordway",
        "Moby",
    ] {
        assert!(overview.contains(source), "{source} in {overview}");
        assert!(browse.contains(source), "{source} in {browse}");
    }
    assert!(overview.contains("CMUdict") && overview.contains("Rhymes"));
    assert!(overview.chars().count() < 2500);
    assert!(browse.contains("Names"));
    assert!(ask("/all Arthur").contains("Names"));
    assert!(ask("/names Akal").contains("Akala"));
    assert!(ask("/spell beleive").contains("believe"));
}

#[test]
fn numbered_senses_keep_examples_and_relations_together() {
    let bank = ask("/senses bank");
    assert!(
        bank.contains("1. bank · Noun · sloping") && bank.contains("2. bank · Noun · a financial")
    );
    let sense = ask("/sense 2 bank");
    assert!(sense.contains("financial institution") && sense.contains("cashed a check"));
    assert!(sense.contains("Synonyms") && sense.contains("Categories"));
    assert!(!sense.contains("sloping"));
    assert!(ask("/sense 0 bank").contains("Choose a sense"));
    assert!(ask("/sense bank").contains("/sense 2 bank"));
    let verbs = ask("/verb drift");
    assert!(verbs.contains("· Verb ·") && !verbs.contains("· Noun ·"));
    assert!(ask("/forms swam").contains("swimming"));
    let examples = ask("/examples drift");
    assert!(
        examples.lines().count() > 1
            && examples.starts_with("6 · Noun · “caught the general drift")
    );
}

#[test]
fn thesaurus_keeps_different_senses_and_concepts_distinct() {
    let consensus = ask("/consensus quiet");
    assert!(consensus.contains("Synonym · calm") && consensus.contains("Antonym"));
    assert!(consensus.lines().all(|line| {
        line.split_once(" — ")
            .is_some_and(|(_, labels)| labels.contains(", ") && !labels.contains("Roget"))
    }));
    assert!(!consensus.contains("· silent —"));
    let complete = ask("/thesaurus quiet");
    assert!(
        complete.contains("Synonyms and antonyms in different senses")
            && complete.contains("Broader related terms")
    );
    let related = ask("/related quiet");
    assert!(
        related.contains("WordNet categories")
            && related.contains("Roget")
            && related.contains("1828 glosses")
    );
    assert!(!ask("/hypernyms quiet").contains("Roget"));
    assert!(ask("/fallows quiet").contains("quiet (v)"));
    assert!(ask("/ordway quiet").contains("quiet (a.)"));
}

#[test]
fn wordplay_reports_alternates_and_never_counts_missing_words_as_zero() {
    let sounds = ask("/sound night");
    for label in [
        "Wiktionary",
        "CMUdict",
        "Near rhymes",
        "Homophones",
        "knight",
        "Alliteration",
    ] {
        assert!(sounds.contains(label), "{sounds}");
    }
    assert!(ask("/syllables a quiet night").starts_with("4 syllables · a 1 · quiet 2 · night 1"));
    assert!(ask("/syllables night qzxq").starts_with("No count for “qzxq”"));
    let rhymes = ask("/rhyme 2 design");
    assert!(rhymes.contains("align"));
    for word in rhymes
        .split(" — ")
        .next()
        .unwrap_or_default()
        .split(" · ")
        .skip(1)
    {
        assert!(
            cmudict::syllable_counts(word).is_some_and(|counts| counts.contains(&2)),
            "{word}"
        );
    }
    assert!(ask("/rhyme 0 design").contains("positive"));
}

#[test]
fn lexical_questions_never_fall_through_to_the_model() {
    for (question, command) in [
        ("/What   IS the opposite of “quiet”?", "/antonym quiet"),
        (
            "/HOW many syllables are in a quiet night?",
            "/syllables a quiet night",
        ),
        ("/words starting with quiet", "/browse quiet"),
        ("/what is a synonym for qzxq?", "/synonym qzxq"),
        ("/What is the definition of qzxq?", "/define qzxq"),
        ("/how do you pronounce qzxq?", "/pronounce qzxq"),
        ("/what does “ice cream” mean?", "/define ice cream"),
    ] {
        assert_eq!(ask(question), ask(command));
    }
    assert!(ask("/what rhymes with?").contains("Add a word"));
    assert!(ask("/help").contains("/sources"));
    assert!(ask("/sources").contains("/webster1913"));
}

#[test]
fn clearing_blocks_preserves_intentional_line_breaks_and_inline_prose() {
    for (text, expected) in [
        ("Café.\n\n%%one%%\n%%two%%", "Café.\n"),
        ("%%one%%\n%%two%%", ""),
        ("Café.\n%%one%%\n%%two%%\n", "Café.\n"),
        ("A\n%%one%%\n%%two%%\nB %%three%% C\n%%four%%", "A\nB  C"),
    ] {
        let mut retained = text.to_owned();
        for range in answer_removals(text).into_iter().rev() {
            retained.replace_range(range, "");
        }
        assert_eq!(retained, expected);
    }
}

#[test]
fn source_discovery_and_cross_reference_views() {
    let sources = ask("/sources quiet");
    for label in [
        "WordNet",
        "Wiktionary",
        "Webster’s 1913",
        "Webster’s 1828",
        "Fallows",
        "Ordway",
        "Roget",
        "CMUdict",
    ] {
        assert!(sources.contains(label), "{label} in {sources}");
    }
    assert_eq!(ask("/which sources cover quiet?"), sources);
    assert!(ask("/sources qzxq").contains("No exact source coverage"));
    assert!(ask("/explore swam").contains("base form swim"));
    let evidence = ask("/evidence quiet");
    assert!(evidence.contains("Synonym · calm —") && evidence.contains("Antonym"));
    let relation = ask("/relate night | knight");
    assert!(relation.contains("Homophones — CMUdict"), "{relation}");
    assert!(ask("/relate quiet").contains("quiet | silent"));
    let concepts = ask("/concepts quiet");
    assert!(concepts.contains("Roget’s Thesaurus (1911)"));
    let number = scrupulous_suggest::roget::lookup("quiet", 1)[0].number;
    let concept = ask(&format!("/concept {number}"));
    assert!(concept.starts_with(&format!("{number}.")));
    assert!(ask("/concept 0").contains("concept number"));
}
