//! Flags common contractions in screenplay Action text when the writer opts in.

use crate::{Issue, IssueKind, words};

const EXPANSIONS: &[(&str, &[&str])] = &[
    ("'bout", &["about"]),
    ("'cause", &["because"]),
    ("'em", &["them"]),
    ("'fore", &["before"]),
    ("'nuff", &["enough"]),
    ("'round", &["around"]),
    ("'til", &["until"]),
    ("'till", &["until"]),
    ("'tis", &["it is"]),
    ("'twas", &["it was"]),
    ("'twere", &["it were"]),
    ("'twill", &["it will"]),
    ("'twould", &["it would"]),
    ("all's", &["all is"]),
    (
        "ain't",
        &["am not", "is not", "are not", "has not", "have not"],
    ),
    ("amn't", &["am not"]),
    ("an't", &["am not", "are not"]),
    ("aren't", &["are not"]),
    ("can't", &["cannot"]),
    ("can't've", &["cannot have"]),
    ("c'mon", &["come on"]),
    ("c'mere", &["come here"]),
    ("coulda", &["could have"]),
    ("couldja", &["could you"]),
    ("could've", &["could have"]),
    ("couldn't", &["could not"]),
    ("couldn't've", &["could not have"]),
    ("daren't", &["dare not"]),
    ("d'ye", &["do you"]),
    ("d'you", &["do you"]),
    ("didn't", &["did not"]),
    ("didja", &["did you"]),
    ("doesn't", &["does not"]),
    ("don't", &["do not"]),
    ("dunno", &["do not know"]),
    ("dontcha", &["do you not"]),
    ("e'er", &["ever"]),
    ("finna", &["fixing to", "going to"]),
    ("betcha", &["bet you"]),
    ("gimme", &["give me"]),
    ("gonna", &["going to"]),
    ("gotta", &["got to", "have got to"]),
    ("had've", &["had have"]),
    ("hadda", &["had to"]),
    ("hadn't", &["had not"]),
    ("hadn't've", &["had not have"]),
    ("hafta", &["have to"]),
    ("hasn't", &["has not"]),
    ("haven't", &["have not"]),
    ("he'd", &["he would", "he had"]),
    ("he'll", &["he will"]),
    ("he's", &["he is", "he has"]),
    ("he'd've", &["he would have"]),
    ("here'd", &["here would", "here had"]),
    ("here'd've", &["here would have"]),
    ("here'll", &["here will"]),
    ("here're", &["here are"]),
    ("here's", &["here is", "here has"]),
    ("here've", &["here have"]),
    ("how'd", &["how did", "how would", "how had"]),
    ("how'd've", &["how would have"]),
    ("how'll", &["how will"]),
    ("how're", &["how are"]),
    ("how's", &["how is", "how has"]),
    ("how've", &["how have"]),
    ("i'd", &["i would", "i had"]),
    ("i'd've", &["i would have"]),
    ("i'll", &["i will"]),
    ("i'm", &["i am"]),
    ("i've", &["i have"]),
    ("isn't", &["is not"]),
    ("innit", &["is not it", "is it not"]),
    ("it'd", &["it would", "it had"]),
    ("it'd've", &["it would have"]),
    ("it'll", &["it will"]),
    ("it's", &["it is", "it has"]),
    ("let's", &["let us"]),
    ("lemme", &["let me"]),
    ("lotta", &["a lot of"]),
    ("ma'am", &["madam"]),
    ("may've", &["may have"]),
    ("mayn't", &["may not"]),
    ("mayn't've", &["may not have"]),
    ("might've", &["might have"]),
    ("mightn't", &["might not"]),
    ("mightn't've", &["might not have"]),
    ("mighta", &["might have"]),
    ("musta", &["must have"]),
    ("must've", &["must have"]),
    ("mustn't", &["must not"]),
    ("mustn't've", &["must not have"]),
    ("needn't", &["need not"]),
    ("needn't've", &["need not have"]),
    ("ne'er", &["never"]),
    ("o'clock", &["of the clock"]),
    ("o'er", &["over"]),
    ("ol'", &["old"]),
    ("oughta", &["ought to"]),
    ("oughtn't", &["ought not"]),
    ("oughtn't've", &["ought not have"]),
    ("outta", &["out of"]),
    ("shan't", &["shall not"]),
    ("shan't've", &["shall not have"]),
    ("shall've", &["shall have"]),
    ("she'd", &["she would", "she had"]),
    ("she'll", &["she will"]),
    ("she's", &["she is", "she has"]),
    ("she'd've", &["she would have"]),
    ("shoulda", &["should have"]),
    ("should've", &["should have"]),
    ("shouldn't", &["should not"]),
    ("shouldn't've", &["should not have"]),
    ("sorta", &["sort of"]),
    ("that'd", &["that would", "that had"]),
    ("that'd've", &["that would have"]),
    ("that'll", &["that will"]),
    ("that's", &["that is", "that has"]),
    ("there'd", &["there would", "there had"]),
    ("there'd've", &["there would have"]),
    ("there'll", &["there will"]),
    ("there're", &["there are"]),
    ("there's", &["there is", "there has"]),
    ("there've", &["there have"]),
    ("these'd", &["these would", "these had"]),
    ("these'll", &["these will"]),
    ("these're", &["these are"]),
    ("these've", &["these have"]),
    ("they'd", &["they would", "they had"]),
    ("they'd've", &["they would have"]),
    ("they'll", &["they will"]),
    ("they're", &["they are"]),
    ("they've", &["they have"]),
    ("this'd", &["this would", "this had"]),
    ("this'll", &["this will"]),
    ("this's", &["this is", "this has"]),
    ("those'd", &["those would", "those had"]),
    ("those'll", &["those will"]),
    ("those're", &["those are"]),
    ("those've", &["those have"]),
    ("wasn't", &["was not"]),
    ("we'd", &["we would", "we had"]),
    ("we'd've", &["we would have"]),
    ("we'll", &["we will"]),
    ("we're", &["we are"]),
    ("we've", &["we have"]),
    ("weren't", &["were not"]),
    ("what'd", &["what did", "what would", "what had"]),
    ("what'd've", &["what would have"]),
    ("what'll", &["what will"]),
    ("what're", &["what are"]),
    ("what's", &["what is", "what has"]),
    ("what've", &["what have"]),
    ("whatcha", &["what are you", "what do you", "what have you"]),
    ("whaddya", &["what do you"]),
    ("when's", &["when is", "when has"]),
    ("when'd", &["when did", "when would", "when had"]),
    ("when'd've", &["when would have"]),
    ("when'll", &["when will"]),
    ("when're", &["when are"]),
    ("when've", &["when have"]),
    ("where'd", &["where did", "where would", "where had"]),
    ("where'd've", &["where would have"]),
    ("where'll", &["where will"]),
    ("where're", &["where are"]),
    ("where's", &["where is", "where has"]),
    ("where've", &["where have"]),
    ("who'd", &["who did", "who would", "who had"]),
    ("who'd've", &["who would have"]),
    ("who'll", &["who will"]),
    ("who're", &["who are"]),
    ("who's", &["who is", "who has"]),
    ("who've", &["who have"]),
    ("why's", &["why is", "why has"]),
    ("why'd", &["why did", "why would", "why had"]),
    ("why'd've", &["why would have"]),
    ("why'll", &["why will"]),
    ("why're", &["why are"]),
    ("why've", &["why have"]),
    ("will've", &["will have"]),
    ("won't", &["will not"]),
    ("would've", &["would have"]),
    ("wouldn't", &["would not"]),
    ("won't've", &["will not have"]),
    ("wouldn't've", &["would not have"]),
    ("woulda", &["would have"]),
    ("wouldja", &["would you"]),
    ("shouldja", &["should you"]),
    ("sposta", &["supposed to"]),
    ("useta", &["used to"]),
    ("usta", &["used to"]),
    ("you'd", &["you would", "you had"]),
    ("you'd've", &["you would have"]),
    ("you'll", &["you will"]),
    ("you're", &["you are"]),
    ("you've", &["you have"]),
    ("y'all", &["you all"]),
    ("y'all'd", &["you all would", "you all had"]),
    ("y'all'd've", &["you all would have"]),
    ("y'all'll", &["you all will"]),
    ("y'all're", &["you all are"]),
    ("y'all've", &["you all have"]),
    ("y'know", &["you know"]),
    ("wanna", &["want to"]),
    ("wotcha", &["what are you", "what do you"]),
    ("tryna", &["trying to"]),
];

pub fn check(text: &str) -> Vec<Issue> {
    contraction_spans(text)
        .into_iter()
        .filter_map(|(start, end)| {
            let word = text.get(start..end)?;
            let normalized = word.to_ascii_lowercase().replace('’', "'");
            let (_, expansions) = EXPANSIONS
                .iter()
                .find(|(contraction, _)| *contraction == normalized)?;
            Some(Issue {
                start,
                end,
                kind: IssueKind::Grammar,
                message: "Avoid contractions in action text".into(),
                suggestions: expansions
                    .iter()
                    .map(|suggestion| preserve_case(word, suggestion))
                    .collect(),
            })
        })
        .collect()
}

fn contraction_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = words(text);
    for (start, end) in spans.clone() {
        if let Some((apostrophe_start, apostrophe)) = text[..start].char_indices().next_back()
            && matches!(apostrophe, '\'' | '’')
        {
            spans.push((apostrophe_start, end));
        }
        if let Some(apostrophe) = text[end..].chars().next()
            && matches!(apostrophe, '\'' | '’')
        {
            spans.push((start, end + apostrophe.len_utf8()));
        }
    }
    spans.sort_unstable();
    spans.dedup();
    spans
}

fn preserve_case(source: &str, suggestion: &str) -> String {
    let letters: Vec<char> = source
        .chars()
        .filter(|character| character.is_alphabetic())
        .collect();
    if !letters.is_empty() && letters.iter().all(|character| character.is_uppercase()) {
        return suggestion.to_uppercase();
    }
    if letters
        .first()
        .is_some_and(|character| character.is_uppercase())
    {
        let mut chars = suggestion.chars();
        if let Some(first) = chars.next() {
            return first.to_uppercase().chain(chars).collect();
        }
    }
    suggestion.to_string()
}
