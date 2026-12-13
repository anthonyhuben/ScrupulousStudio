//! Regression tests for adapted Harper behavior and Scrupulous contexts.
use super::*;
use crate::{Issue, Options};

type Checker = fn(&str) -> Vec<Issue>;

fn fixed(check: Checker, input: &str, expected: &str) {
    let issues = check(input);
    assert_eq!(issues.len(), 1, "{input:?}: {issues:?}");
    let issue = &issues[0];
    assert!(input.is_char_boundary(issue.start) && input.is_char_boundary(issue.end));
    let mut output = input.to_owned();
    output.replace_range(issue.start..issue.end, &issue.suggestions[0]);
    assert_eq!(output, expected, "{input:?}: {issue:?}");
    assert!(
        check(&output).is_empty(),
        "Correction must be stable: {output:?}"
    );
}

macro_rules! cases {
    ($name:ident, $check:path, [$($input:literal => $output:literal),+ $(,)?], [$($valid:literal),+ $(,)?]) => {
        #[test]
        fn $name() {
            $(fixed($check, $input, $output);)+
            $(assert!($check($valid).is_empty(), "Should preserve {:?}: {:?}", $valid, $check($valid));)+
        }
    };
}

cases!(bear_in_mind, word_choice::bare_in_mind::check, [
    "Bare in mind the door is locked." => "Bear in mind the door is locked.",
    "BARE IN MIND." => "BEAR IN MIND.",
    "Élodie says to bare\tin mind the risk." => "Élodie says to bear\tin mind the risk.",
], ["Bear in mind the risk.", "His feet are bare.", "Bare. In mind only.", "bare-in-mind", "bare in mindful silence"]);

cases!(bear_with_me, word_choice::bare_with_me::check, [
    "Bare with me." => "Bear with me.",
    "Please bare with us." => "Please bear with us.",
    "BARE WITH THEM." => "BEAR WITH THEM.",
], ["Bear with her.", "The room is bare with no furniture.", "Bare, with me beside you.", "They barely withstand it."]);

cases!(free_rein, word_choice::free_rein::check, [
    "She gives him free reign." => "She gives him free rein.",
    "FREE REIGN." => "FREE REIN.",
    "He has free\nreign." => "He has free\nrein.",
], ["Free rein.", "The queen's reign ends.", "Free. Reign over them."]);

cases!(beck_and_call, word_choice::beck_and_call::check, [
    "He is at her back and call." => "He is at her beck and call.",
    "I'm at your beckon call." => "I'm at your beck and call.",
    "AT THEIR BACK AND CALL." => "AT THEIR BECK AND CALL.",
], ["Step back and call me.", "Come back and call him.", "At her beck and call.", "At her back, and call later."]);

cases!(case_in_point, word_choice::case_in_point::check, [
    "Case and point: the broken lock." => "Case in point: the broken lock.",
    "A case and point." => "A case in point.",
    "CASE AND POINT." => "CASE IN POINT.",
], ["Study the case and point out the flaw.", "Case in point.", "Case, and point at it."]);

cases!(whet_appetite, word_choice::whet_your_appetite::check, [
    "Wet your appetite." => "Whet your appetite.",
    "It wets her appetite." => "It whets her appetite.",
    "He wetted their appetite." => "He whetted their appetite.",
], ["Whet your appetite.", "She wets her lips.", "Wet, your appetite returns.", "The wet appetite monster."]);

cases!(wreak_havoc, word_choice::wreak_havoc::check, [
    "They wreck havoc." => "They wreak havoc.",
    "The storm wrecked havoc." => "The storm wreaked havoc.",
    "WRECKING HAVOC." => "WREAKING HAVOC.",
], ["Wreak havoc.", "The wreck blocks the road.", "They wreck. Havoc follows."]);

cases!(pique_interest, word_choice::pique_interest::check, [
    "She peaked his interest." => "She piqued his interest.",
    "It peeks my interest." => "It piques my interest.",
    "PEAKING THEIR INTEREST." => "PIQUING THEIR INTEREST.",
], ["She piqued his interest.", "Interest peaked yesterday.", "Peek at her desk.", "Peak, her interest fades.", "Peak interest rates."]);

cases!(rogue_rouge, word_choice::rogue_rouge::check, [
    "He goes rouge." => "He goes rogue.",
    "Baton Rogue is home." => "Baton Rouge is home.",
    "She buys rogue lipstick." => "She buys rouge lipstick.",
], ["She wears rouge.", "Moulin Rouge.", "A rogue agent.", "Go, Rouge!", "The rogue applies lipstick."]);

cases!(worse_worst, word_choice::worse_worst::check, [
    "It gets worst." => "It gets worse.",
    "At worse, we walk." => "At worst, we walk.",
    "The worse case scenario." => "The worst-case scenario.",
    "A lot worst." => "A lot worse.",
], ["The worst day.", "It gets worse.", "At worst, we walk.", "Get. Worst case, we run."]);

cases!(anatomical_cords, word_choice::spinal_chord::check, [
    "His spinal chord is injured." => "His spinal cord is injured.",
    "She rests her vocal chords." => "She rests her vocal cords.",
    "ELECTRICAL CHORDS." => "ELECTRICAL CORDS.",
], ["The guitar chord rings.", "His spinal cord.", "Vocal. Chords ring out.", "A chord chart."]);

cases!(figurative_chord, word_choice::strike_chord::check, [
    "It strikes a cord with her." => "It strikes a chord with her.",
    "The song struck a cord in him." => "The song struck a chord in him.",
    "STRIKE A CORD WITH THEM." => "STRIKE A CHORD WITH THEM.",
], ["He strikes a cord with a stick.", "She strikes a cord.", "It struck a chord in him."]);

cases!(looks_like, word_choice::looks_likes::check, [
    "It looks likes rain." => "It looks like rain.",
    "She looked likes a ghost." => "She looked like a ghost.",
    "LOOKING LIKES TROUBLE." => "LOOKING LIKE TROUBLE.",
], ["She likes his looks.", "It looks like rain.", "She looks. Likes what she sees."]);

cases!(supposed_to, word_choice::supposed_to::check, [
    "He is suppose to go." => "He is supposed to go.",
    "You're not suppose to leave." => "You're not supposed to leave.",
    "She wasn’t suppose to know." => "She wasn’t supposed to know.",
], ["What do you suppose to be true?", "He is supposed to go.", "You're suppose. To be clear."]);

cases!(accustomed_to, word_choice::use_to_used_to::check, [
    "I'm use to it." => "I'm used to it.",
    "She’s use to the noise." => "She’s used to the noise.",
    "He is getting use to it." => "He is getting used to it.",
], ["Did she use to live here?", "I'm used to it.", "He can use tools.", "I'm use. To whom?"]);

cases!(modal_missing_be, modal_be_adjective::check, [
    "It would nice." => "It would be nice.",
    "Mara will not happy." => "Mara will not be happy.",
    "IT COULD DANGEROUS." => "IT COULD BE DANGEROUS.",
], ["It would be nice.", "Would happy neighbors agree?", "He can fine people.", "They will ready the boat.", "It would. Nice day."]);

cases!(missing_infinitive_to, missing_to::check, [
    "She managed escape." => "She managed to escape.",
    "He wants go." => "He wants to go.",
    "SHE FAILED LEAVE." => "SHE FAILED TO LEAVE.",
], ["They need help.", "She wants change.", "She managed to escape.", "He tried. Go away.", "She is ready aim fire."]);

cases!(time_auxiliary, it_time_auxiliary::check, [
    "It time to leave." => "It's time to leave.",
    "When it time for lunch, go." => "When it's time for lunch, go.",
    "IT TIME FOR BED." => "IT'S TIME FOR BED.",
], ["Give it time to heal.", "I think it time to leave.", "It's time to leave.", "It, time to go.", "It takes time to heal."]);

cases!(inflected_infinitive, inflected_verb_after_to::check, [
    "She wants to walks." => "She wants to walk.",
    "He tried to went." => "He tried to go.",
    "SHE IS READY TO RUNNING." => "SHE IS READY TO RUN.",
], ["She wants to walk.", "She listens to screams.", "They look forward to meeting us.", "She wants to. Walks away.", "He responds to calls."]);

cases!(will_base_form, will_non_lemma::check, [
    "He will walked." => "He will walk.",
    "Mara will not leaves." => "Mara will not leave.",
    "THEY SHALL RUNNING." => "THEY SHALL RUN.",
    "He will tapped." => "He will tap.",
    "She will grabbed." => "She will grab.",
], ["Will guards notice?", "Will drinks be expensive?", "He will walk.", "He will. Walked away.", "He will saw the wood."]);

cases!(progressive_helpers, progressive_needs_be::check, [
    "I've looking into it." => "I'm looking into it.",
    "We have working today." => "We are working today.",
    "They’ve not looking at him." => "They’re not looking at him.",
    "I have looking at him." => "I am looking at him.",
], ["I have running water.", "They have swimming lessons.", "I've been looking into it.", "I have. Looking at him.", "I've running shoes."]);

cases!(reciprocal_possessive, each_others_possessive::check, [
    "They hold each others hands." => "They hold each other's hands.",
    "We know each others names." => "We know each other's names.",
    "EACH OTHERS SECRETS." => "EACH OTHER'S SECRETS.",
    "They know each others’ names." => "They know each other’s names.",
    "They know each others' names." => "They know each other's names.",
], ["They hold each other's hands.", "Each other is here.", "Each others. Hands up."]);

cases!(decades_and_ages, plural_decades::check, [
    "The 1980's were loud." => "The 1980s were loud.",
    "She is in her 20’s." => "She is in her 20s.",
    "Late 90's music." => "Late 90s music.",
], ["1980's election.", "The 1981's headline.", "The 1980s were loud.", "Her, 20's portrait."]);

cases!(ordinal_suffixes, correct_number_suffix::check, [
    "Her 2st attempt." => "Her 2nd attempt.",
    "The 11st hour." => "The 11th hour.",
    "His 112nd birthday." => "His 112th birthday.",
    "121TH." => "121ST.",
], ["1st 2nd 3rd 4th 11th 12th 13th 21st 22nd 23rd 111th 112th 113th.", "B2st is a code.", "1ST STREET.", "２st", "st nd rd th"]);

cases!(classical_plurals, criteria_phenomena::check, [
    "One criteria is enough." => "One criterion is enough.",
    "These phenomenon are rare." => "These phenomena are rare.",
    "12 criterion." => "12 criteria.",
], ["One criterion.", "These phenomena.", "The criteria are strict.", "One. Criteria vary."]);

cases!(uncountable_nouns, mass_nouns::check, [
    "She gives bad advices." => "She gives bad advice.",
    "He has an equipment." => "He has a piece of equipment.",
    "She gives two advices." => "She gives two pieces of advice.",
    "Three equipments." => "Three pieces of equipment.",
], ["Two coffees and three experiences.", "His works are here.", "Some equipment.", "A piece of advice.", "The furniture is old."]);

cases!(irregular_forms, regular_irregulars::check, [
    "He eated." => "He ate.",
    "She has eated." => "She has eaten.",
    "She has not eated." => "She has not eaten.",
    "She hasn’t eated." => "She hasn’t eaten.",
    "He didn’t eated." => "He didn’t eat.",
    "They will writed." => "They will write.",
    "The childs ran." => "The children ran.",
    "He has. Eated." => "He has. Ate.",
], ["He ate.", "He has eaten.", "She mans the desk.", "He foots the bill.", "Computer mouses.", "Childs enters.", "The Childs family arrives."]);

cases!(lets_both_directions, apostrophes::check, [
    "She let's him go." => "She lets him go.",
    "Mara let’s us leave." => "Mara lets us leave.",
    "Lets go." => "Let's go.",
    "So lets try again." => "So let's try again.",
], ["Mara lets go.", "She lets him go.", "Mara, let's go.", "Let's all go.", "Please let's go.", "He. Let's go."]);

cases!(to_too_extensions, word_choice::to_too::check, [
    "It is too big too fail." => "It is too big to fail.",
    "To good to be true." => "Too good to be true.",
    "Me to!" => "Me too!",
    "He has to many bags." => "He has too many bags.",
], ["She knows who to ask.", "Who are you talking to?", "You to?", "To much of the world, it is unknown.", "A letter to. Many things remain.", "Too big to fail.", "He sends a letter to many people.", "To many, it is unclear."]);

#[test]
fn alternatives_preserve_meaning_and_smart_apostrophes() {
    let issues = progressive_needs_be::check("They’ve not looking at him.");
    assert_eq!(issues[0].suggestions, ["They’re not", "They’ve not been"]);
    let issues = will_non_lemma::check("He will walking.");
    assert_eq!(issues[0].suggestions, ["walk", "be walking"]);
    let issues = it_time_auxiliary::check("It time to go.");
    assert_eq!(issues[0].suggestions, ["It's", "It is"]);
}

#[test]
fn grammar_additions_are_narrative_only() {
    let examples = [
        "It would nice.",
        "She managed escape.",
        "It time to leave.",
        "She wants to walks.",
        "He will walked.",
        "I've looking into it.",
        "One criteria.",
        "Some advices.",
        "He eated.",
    ];
    for text in examples {
        let expected = check_narrative_additions(text);
        assert!(!expected.is_empty(), "{text}");
        for (context, enabled) in [
            (ScreenplayContext::Action, true),
            (ScreenplayContext::Dialogue, false),
            (ScreenplayContext::Parenthetical, false),
            (ScreenplayContext::SceneHeading, false),
            (ScreenplayContext::CharacterCue, false),
            (ScreenplayContext::Transition, false),
            (ScreenplayContext::Shot, false),
            (ScreenplayContext::Other, false),
        ] {
            let actual = check(text, &Options::default(), context);
            for issue in &expected {
                assert_eq!(
                    actual.contains(issue),
                    enabled,
                    "{text}: {context:?}: {actual:?}"
                );
            }
        }
        for (context, enabled) in [
            (NovelContext::Prose, true),
            (NovelContext::Dialogue, false),
            (NovelContext::Verse, false),
            (NovelContext::Heading, false),
            (NovelContext::Other, false),
        ] {
            let actual = check_novel(text, &Options::default(), context);
            for issue in &expected {
                assert_eq!(
                    actual.contains(issue),
                    enabled,
                    "{text}: {context:?}: {actual:?}"
                );
            }
        }
    }
}

#[test]
fn word_choice_and_mechanics_follow_existing_contexts() {
    for (text, rule) in [
        ("Bare in mind.", word_choice::bare_in_mind::check as Checker),
        ("Each others hands.", each_others_possessive::check),
        ("The 1980's.", plural_decades::check),
        ("2st.", correct_number_suffix::check),
    ] {
        let expected = rule(text);
        assert_eq!(expected.len(), 1);
        for context in [ScreenplayContext::Action, ScreenplayContext::Dialogue] {
            assert!(check(text, &Options::default(), context).contains(&expected[0]));
        }
        for context in [NovelContext::Prose, NovelContext::Dialogue] {
            assert!(check_novel(text, &Options::default(), context).contains(&expected[0]));
        }
        for context in [
            NovelContext::Verse,
            NovelContext::Heading,
            NovelContext::Other,
        ] {
            assert!(!check_novel(text, &Options::default(), context).contains(&expected[0]));
        }
    }
}

#[test]
fn category_switches_disable_their_additions() {
    for (text, category) in [
        ("Bare in mind.", 0),
        ("It would nice.", 1),
        ("Each others hands.", 2),
        ("The 1980's.", 2),
        ("She let's him go.", 2),
        ("2st.", 3),
    ] {
        let mut options = Options::default();
        let before = check(text, &options, ScreenplayContext::Action);
        match category {
            0 => options.check_word_choice = false,
            1 => options.check_grammar_rules = false,
            2 => options.check_punctuation = false,
            _ => options.check_formatting = false,
        }
        let after = check(text, &options, ScreenplayContext::Action);
        assert!(
            after.len() < before.len(),
            "Toggle did not disable {text}: {before:?} {after:?}"
        );
    }
}

#[test]
fn empty_and_unicode_inputs_are_safe_for_every_new_rule() {
    let checks: &[Checker] = &[
        word_choice::bare_in_mind::check,
        word_choice::bare_with_me::check,
        word_choice::beck_and_call::check,
        word_choice::case_in_point::check,
        word_choice::free_rein::check,
        word_choice::looks_likes::check,
        word_choice::pique_interest::check,
        word_choice::rogue_rouge::check,
        word_choice::spinal_chord::check,
        word_choice::strike_chord::check,
        word_choice::supposed_to::check,
        word_choice::use_to_used_to::check,
        word_choice::whet_your_appetite::check,
        word_choice::worse_worst::check,
        word_choice::wreak_havoc::check,
        word_choice::to_too::check,
        apostrophes::check,
        modal_be_adjective::check,
        missing_to::check,
        it_time_auxiliary::check,
        inflected_verb_after_to::check,
        will_non_lemma::check,
        progressive_needs_be::check,
        each_others_possessive::check,
        plural_decades::check,
        correct_number_suffix::check,
        criteria_phenomena::check,
        mass_nouns::check,
        regular_irregulars::check,
    ];
    for check in checks {
        for text in [
            "", " ", "—", "🎬", "é", "世界", "’", "\n\t", "1", "to", "I've", "each",
        ] {
            assert!(check(text).is_empty(), "Unexpected issue for {text:?}");
        }
        let text = "🎬 Élodie: bare in mind.";
        for issue in check(text) {
            assert!(issue.start <= issue.end && issue.end <= text.len());
            assert!(text.is_char_boundary(issue.start) && text.is_char_boundary(issue.end));
        }
    }
}
