use crate::{Color, Error};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SmartCategory {
    Characters,
    Extensions,
    SceneIntros,
    Locations,
    Times,
    Transitions,
}
impl SmartCategory {
    pub const ALL: [Self; 6] = [
        Self::Characters,
        Self::Extensions,
        Self::SceneIntros,
        Self::Locations,
        Self::Times,
        Self::Transitions,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Characters => "Characters",
            Self::Extensions => "Extensions",
            Self::SceneIntros => "Scene Intros",
            Self::Locations => "Locations",
            Self::Times => "Times",
            Self::Transitions => "Transitions",
        }
    }
    pub fn xml(self) -> (&'static str, &'static str) {
        match self {
            Self::Characters => ("Characters", "Character"),
            Self::Extensions => ("Extensions", "Extension"),
            Self::SceneIntros => ("SceneIntros", "SceneIntro"),
            Self::Locations => ("Locations", "Location"),
            Self::Times => ("TimesOfDay", "TimeOfDay"),
            Self::Transitions => ("Transitions", "Transition"),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmartOrder {
    #[default]
    Custom,
    Alphabetical,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SmartTypes {
    pub lists: BTreeMap<SmartCategory, Vec<String>>,
    pub intro_separator: String,
    pub time_separator: String,
    pub scene_matching: bool,
    pub transition_matching: bool,
    pub character_matching: bool,
    pub auto_guess_character: bool,
    pub tab_extensions: bool,
    pub show_window: bool,
    pub auto_position: bool,
    pub order: SmartOrder,
    pub sort_characters_by_dialogues: bool,
    pub color: Color,
}
impl Default for SmartTypes {
    fn default() -> Self {
        let mut lists = BTreeMap::new();
        for category in SmartCategory::ALL {
            lists.insert(category, Vec::new());
        }
        for (category, values) in [
            (
                SmartCategory::Extensions,
                vec![
                    "(V.O.)",
                    "(O.S.)",
                    "(O.C.)",
                    "(CONT'D)",
                    "(SUBTITLE)",
                    "(TEXT)",
                ],
            ),
            (SmartCategory::SceneIntros, vec!["INT", "EXT", "I/E"]),
            (
                SmartCategory::Times,
                vec![
                    "DAY",
                    "NIGHT",
                    "AFTERNOON",
                    "MORNING",
                    "EVENING",
                    "LATER",
                    "MOMENTS LATER",
                    "CONTINUOUS",
                    "THE NEXT DAY",
                    "MAGIC HOUR",
                    "DAWN",
                    "DUSK",
                    "SAME",
                    "SAME TIME",
                ],
            ),
            (
                SmartCategory::Transitions,
                vec![
                    "CUT TO:",
                    "FADE IN:",
                    "FADE OUT.",
                    "FADE TO:",
                    "DISSOLVE TO:",
                    "BACK TO:",
                    "MATCH CUT TO:",
                    "JUMP CUT TO:",
                    "FADE TO BLACK.",
                    "SMASH CUT TO:",
                    "CUT TO BLACK.",
                    "TIME CUT:",
                ],
            ),
        ] {
            lists.insert(category, values.into_iter().map(str::to_owned).collect());
        }
        Self {
            lists,
            intro_separator: ". ".into(),
            time_separator: " - ".into(),
            scene_matching: true,
            transition_matching: true,
            character_matching: true,
            auto_guess_character: true,
            tab_extensions: false,
            show_window: true,
            auto_position: true,
            order: SmartOrder::Custom,
            sort_characters_by_dialogues: true,
            color: Color(188, 188, 188),
        }
    }
}
impl SmartTypes {
    pub const MAX_ITEMS: usize = 4096;

    pub fn valid_item(item: &str) -> bool {
        !item.trim().is_empty() && item.len() <= 256 && !item.contains(['\n', '\0'])
    }

    pub fn list(&self, category: SmartCategory) -> &[String] {
        self.lists.get(&category).map_or(&[], Vec::as_slice)
    }
    pub fn list_mut(&mut self, category: SmartCategory) -> &mut Vec<String> {
        self.lists.entry(category).or_default()
    }
    pub fn validate(&self) -> Result<(), Error> {
        for category in SmartCategory::ALL {
            let mut seen = BTreeSet::new();
            let items = self.list(category);
            if items.len() > Self::MAX_ITEMS
                || items
                    .iter()
                    .any(|item| !Self::valid_item(item) || !seen.insert(item.to_uppercase()))
            {
                return Err(Error(
                    "SmartType lists require unique nonempty items, up to 256 bytes each".into(),
                ));
            }
        }
        for separator in [&self.intro_separator, &self.time_separator] {
            if separator.trim().is_empty()
                || separator.len() > 16
                || separator.contains(['\n', '\0'])
            {
                return Err(Error("SmartType separators require 1–16 bytes".into()));
            }
        }
        Ok(())
    }
    pub fn estimated_bytes(&self) -> usize {
        self.lists
            .values()
            .flatten()
            .map(|s| s.len() + 32)
            .sum::<usize>()
            + 256
    }
}
