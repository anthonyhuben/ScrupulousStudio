//! Conservative role-word detection, with explicit writer assignments taking precedence.
use scrupulous_studio_doc::{
    Document, Element, Gender, GenderAnalysis, GenderCharacter, character_name,
};
use std::collections::{BTreeMap, BTreeSet};
use unicode_segmentation::UnicodeSegmentation;

pub fn detect(name: &str) -> Gender {
    let mut women = false;
    let mut men = false;
    for word in name.to_uppercase().unicode_words() {
        let word = word.trim_end_matches("'S").trim_end_matches("’S");
        women |= matches!(
            word,
            "GIRL"
                | "GIRLS"
                | "WOMAN"
                | "WOMEN"
                | "FEMALE"
                | "MOTHER"
                | "MOM"
                | "MUM"
                | "MAMA"
                | "MOMMY"
                | "MUMMY"
                | "DAUGHTER"
                | "SISTER"
                | "WIFE"
                | "GIRLFRIEND"
                | "AUNT"
                | "AUNTIE"
                | "GRANDMOTHER"
                | "GRANDMA"
                | "GRANNY"
                | "GRANDDAUGHTER"
                | "LADY"
                | "LADIES"
                | "QUEEN"
                | "PRINCESS"
                | "WAITRESS"
                | "ACTRESS"
                | "POLICEWOMAN"
                | "CHAIRWOMAN"
                | "BUSINESSWOMAN"
                | "NUN"
        );
        men |= matches!(
            word,
            "BOY"
                | "BOYS"
                | "MAN"
                | "MEN"
                | "MALE"
                | "GUY"
                | "GUYS"
                | "FATHER"
                | "DAD"
                | "DADDY"
                | "PAPA"
                | "SON"
                | "BROTHER"
                | "HUSBAND"
                | "BOYFRIEND"
                | "UNCLE"
                | "GRANDFATHER"
                | "GRANDPA"
                | "GRANDDAD"
                | "GRANDSON"
                | "GENTLEMAN"
                | "GENTLEMEN"
                | "KING"
                | "PRINCE"
                | "POLICEMAN"
                | "CHAIRMAN"
                | "BUSINESSMAN"
                | "MONK"
        );
    }
    match (women, men) {
        (true, false) => Gender::Women,
        (false, true) => Gender::Men,
        _ => Gender::Unspecified,
    }
}

pub fn analyze(doc: &Document) -> GenderAnalysis {
    let mut report = GenderAnalysis::default();
    let mut names = BTreeMap::new();
    let mut speaker = None;
    let mut omitted = false;
    let mut in_scene = false;
    let mut women = BTreeSet::new();
    for p in &doc.paragraphs {
        if p.kind == Element::SceneHeading {
            if in_scene && women.len() >= 2 {
                report.scenes_with_women += 1;
            }
            women.clear();
            omitted = p.omitted;
            in_scene = !omitted && !p.text.trim().is_empty();
            report.scenes += usize::from(in_scene);
            speaker = None;
            continue;
        }
        if omitted || p.omitted {
            speaker = None;
            continue;
        }
        match p.kind {
            Element::Character => {
                let name = character_name(&p.text);
                if name.is_empty() {
                    speaker = None;
                    continue;
                }
                let next = report.characters.len();
                let index = *names.entry(name.clone()).or_insert(next);
                if index == next {
                    let gender = doc
                        .character_genders
                        .get(&name)
                        .copied()
                        .unwrap_or_else(|| detect(&name));
                    report.characters.push(GenderCharacter {
                        name,
                        gender,
                        lines: 0,
                        words: 0,
                    });
                    report.totals[gender.index()].characters += 1;
                }
                speaker = Some(index);
            }
            Element::Dialogue if !p.text.trim().is_empty() => {
                if let Some(index) = speaker {
                    let character = &mut report.characters[index];
                    let words = p
                        .text
                        .unicode_words()
                        .filter(|w| w.chars().any(char::is_alphanumeric))
                        .count();
                    character.lines += 1;
                    character.words += words;
                    let totals = &mut report.totals[character.gender.index()];
                    totals.lines += 1;
                    totals.words += words;
                    if in_scene && character.gender == Gender::Women {
                        women.insert(index);
                    }
                }
            }
            Element::Parenthetical
            | Element::Dialogue
            | Element::PageBreak
            | Element::Section
            | Element::Synopsis => {}
            _ => speaker = None,
        }
    }
    if in_scene && women.len() >= 2 {
        report.scenes_with_women += 1;
    }
    report
}
