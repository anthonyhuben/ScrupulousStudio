use super::screenplay_nouns::{is_common_plural_noun, is_one_of_singular_noun};
use super::word_choice_support::token_gap_is_whitespace;

pub(super) fn is_action_determiner(word: &str) -> bool {
    matches!(
        word,
        "a" | "an"
            | "another"
            | "each"
            | "every"
            | "few"
            | "his"
            | "her"
            | "its"
            | "many"
            | "my"
            | "our"
            | "several"
            | "some"
            | "ten"
            | "the"
            | "their"
            | "these"
            | "this"
            | "those"
            | "three"
            | "two"
            | "your"
            | "one"
    )
}

pub(super) fn is_action_adverb(word: &str) -> bool {
    matches!(
        word,
        "actually"
            | "again"
            | "almost"
            | "also"
            | "already"
            | "certainly"
            | "clearly"
            | "carefully"
            | "deliberately"
            | "even"
            | "finally"
            | "honestly"
            | "immediately"
            | "just"
            | "never"
            | "now"
            | "often"
            | "perhaps"
            | "probably"
            | "quickly"
            | "quietly"
            | "really"
            | "slowly"
            | "still"
            | "suddenly"
            | "then"
            | "usually"
    )
}

pub(super) fn is_plural_action_subject(word: &str) -> bool {
    matches!(
        word,
        "actors"
            | "bodies"
            | "cars"
            | "children"
            | "feet"
            | "friends"
            | "guards"
            | "men"
            | "people"
            | "soldiers"
            | "teeth"
            | "women"
    ) || is_common_plural_noun(word)
}

pub(super) fn is_action_singular_subject(word: &str, sample: &str) -> bool {
    if is_plural_subject(word) || is_plural_action_subject(word) {
        return false;
    }
    is_singular_subject(word)
        || is_one_of_singular_noun(word)
        || sample.chars().next().is_some_and(char::is_uppercase)
            && !is_action_determiner(word)
            && !is_action_adverb(word)
        || sample.chars().all(char::is_uppercase)
            && sample.chars().any(char::is_alphabetic)
            && !is_action_determiner(word)
            && !is_action_adverb(word)
}

pub(super) fn is_subject_word(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    index: usize,
) -> bool {
    let word = tokens.get(index).map(String::as_str).unwrap_or("");
    if is_singular_subject(word)
        || is_plural_subject(word)
        || is_one_of_singular_noun(word)
        || is_common_plural_noun(word)
    {
        return true;
    }
    spans
        .get(index)
        .and_then(|(start, end)| text.get(*start..*end))
        .is_some_and(|sample| {
            sample.chars().next().is_some_and(char::is_uppercase)
                && !is_action_determiner(word)
                && !is_action_adverb(word)
                && !matches!(word, "and" | "but" | "or" | "so" | "yet")
        })
}

pub(super) fn is_one_of_the_plural_head(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    noun_index: usize,
) -> bool {
    if noun_index < 3
        || !is_plural_action_subject(tokens.get(noun_index).map(String::as_str).unwrap_or(""))
    {
        return false;
    }
    let first_candidate = noun_index.saturating_sub(7);
    for one_index in first_candidate..=noun_index - 3 {
        if !tokens.get(one_index).is_some_and(|word| word == "one")
            || !tokens.get(one_index + 1).is_some_and(|word| word == "of")
            || !tokens.get(one_index + 2).is_some_and(|word| word == "the")
            || !(one_index + 3..noun_index).all(|modifier| {
                tokens
                    .get(modifier)
                    .is_some_and(|word| is_one_of_the_modifier(word))
            })
        {
            continue;
        }
        if (one_index..noun_index).all(|left| token_gap_is_whitespace(text, spans, left, left + 1))
        {
            return true;
        }
    }
    false
}

pub(super) fn is_coordinated_action_subject(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    subject_index: usize,
) -> bool {
    let right_start = if subject_index > 0
        && tokens
            .get(subject_index - 1)
            .is_some_and(|word| matches!(word.as_str(), "a" | "an" | "the" | "this" | "that"))
    {
        subject_index - 1
    } else {
        subject_index
    };
    let Some(and_index) = right_start.checked_sub(1) else {
        return false;
    };
    let Some(left_index) = and_index.checked_sub(1) else {
        return false;
    };
    tokens.get(and_index).is_some_and(|word| word == "and")
        && is_subject_word(text, spans, tokens, left_index)
        && (left_index..subject_index)
            .all(|left| token_gap_is_whitespace(text, spans, left, left + 1))
}

fn is_one_of_the_modifier(word: &str) -> bool {
    matches!(
        word,
        "armed"
            | "black"
            | "closest"
            | "dead"
            | "elderly"
            | "first"
            | "frightened"
            | "injured"
            | "last"
            | "left"
            | "least"
            | "less"
            | "lone"
            | "masked"
            | "more"
            | "most"
            | "nearby"
            | "nearest"
            | "old"
            | "older"
            | "only"
            | "other"
            | "red"
            | "remaining"
            | "right"
            | "short"
            | "sleeping"
            | "small"
            | "tall"
            | "two"
            | "three"
            | "unconscious"
            | "very"
            | "white"
            | "wounded"
            | "young"
            | "younger"
    ) || word.chars().all(char::is_numeric)
        || word.ends_with("ed")
        || word.ends_with("ing")
        || word.ends_with("est")
        || word.ends_with("ly")
}

pub(super) fn is_singular_subject(word: &str) -> bool {
    matches!(
        word,
        "he" | "she"
            | "it"
            | "this"
            | "that"
            | "anybody"
            | "anyone"
            | "anything"
            | "each"
            | "either"
            | "everybody"
            | "everyone"
            | "everything"
            | "neither"
            | "nobody"
            | "nothing"
            | "one"
            | "somebody"
            | "someone"
            | "something"
    )
}

pub(super) fn is_plural_subject(word: &str) -> bool {
    matches!(
        word,
        "i" | "you" | "we" | "they" | "these" | "those" | "both" | "few" | "many" | "several"
    )
}
