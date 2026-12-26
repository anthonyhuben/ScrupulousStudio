//! Reviewable scene outlines backed by the screenplay's Scene Mapping.

use super::{DraftTarget, Passes, model::GeneratedText};
use scrupulous_studio_doc::{Document, SceneMapping, SceneThreeAct};
use serde::Deserialize;

pub(super) const GRAMMAR: &str = r#"
root ::= ws "{" ws "\"intention\"" ws ":" ws string ws "," ws "\"obstacle\"" ws ":" ws string ws "," ws "\"reaction\"" ws ":" ws string ws "," ws "\"three_act\"" ws ":" ws "{" ws "\"act_one\"" ws ":" ws act-one ws "," ws "\"act_two\"" ws ":" ws act-two ws "," ws "\"act_three\"" ws ":" ws act-three ws "}" ws "}" ws
act-one ::= "{" ws "\"entry\"" ws ":" ws string ws "," ws "\"first_move\"" ws ":" ws string ws "," ws "\"turn\"" ws ":" ws string ws "}"
act-two ::= "{" ws "\"tactic\"" ws ":" ws string ws "," ws "\"complication\"" ws ":" ws string ws "," ws "\"turn\"" ws ":" ws string ws "}"
act-three ::= "{" ws "\"climax\"" ws ":" ws string ws "," ws "\"outcome\"" ws ":" ws string ws "," ws "\"exit_state\"" ws ":" ws string ws "}"
string ::= "\"" char+ "\""
char ::= [^"\\\x00-\x1f] | "\\" ["\\/bfnrt]
ws ::= [ \t\n\r]*
"#;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Outline {
    pub intention: String,
    pub obstacle: String,
    pub reaction: String,
    pub three_act: SceneThreeAct,
}

impl Outline {
    pub fn parse(result: GeneratedText) -> Result<Self, String> {
        if result.reached_limit {
            return Err("The outline reached the output limit. Generate it again with shorter instructions.".into());
        }
        let outline: Self = serde_json::from_str(&result.text)
            .map_err(|_| "The model returned an invalid scene outline. Try again.")?;
        if !outline.complete() {
            return Err("The model left part of the scene outline empty. Try again.".into());
        }
        Ok(outline)
    }

    fn complete(&self) -> bool {
        let a = &self.three_act;
        [
            &self.intention,
            &self.obstacle,
            &self.reaction,
            &a.act_one.entry,
            &a.act_one.first_move,
            &a.act_one.turn,
            &a.act_two.tactic,
            &a.act_two.complication,
            &a.act_two.turn,
            &a.act_three.climax,
            &a.act_three.outcome,
            &a.act_three.exit_state,
        ]
        .iter()
        .all(|value| !value.trim().is_empty())
    }

    fn mapping(&self, previous: Option<&SceneMapping>) -> SceneMapping {
        SceneMapping {
            intention: self.intention.trim().into(),
            obstacle: self.obstacle.trim().into(),
            reaction: self.reaction.trim().into(),
            three_act: self.three_act.clone(),
            position: previous.and_then(|mapping| mapping.position),
        }
    }

    fn show(&mut self, ui: &mut egui::Ui) {
        fn field(ui: &mut egui::Ui, label: &str, value: &mut String) {
            ui.label(label);
            ui.add(
                egui::TextEdit::multiline(value)
                    .desired_width(f32::INFINITY)
                    .desired_rows(2),
            );
        }
        field(ui, "Intention", &mut self.intention);
        field(ui, "Obstacle", &mut self.obstacle);
        field(ui, "Reaction", &mut self.reaction);
        ui.collapsing("Act One · Entry", |ui| {
            let a = &mut self.three_act.act_one;
            field(ui, "Entry pressure", &mut a.entry);
            field(ui, "First move", &mut a.first_move);
            field(ui, "First turn", &mut a.turn);
        });
        ui.collapsing("Act Two · Escalation", |ui| {
            let a = &mut self.three_act.act_two;
            field(ui, "Changed tactic", &mut a.tactic);
            field(ui, "Complication", &mut a.complication);
            field(ui, "Second turn", &mut a.turn);
        });
        ui.collapsing("Act Three · Outcome", |ui| {
            let a = &mut self.three_act.act_three;
            field(ui, "Climactic choice", &mut a.climax);
            field(ui, "Outcome", &mut a.outcome);
            field(ui, "Exit state", &mut a.exit_state);
        });
    }
}

struct Review {
    target: DraftTarget,
    original: Option<SceneMapping>,
    passes: Passes<Outline>,
}

impl Review {
    fn current(&self, document: &Document) -> bool {
        scrupulous_studio_ui::SceneSnapshot::capture(document, self.target.id)
            .is_some_and(|scene| scene.fingerprint == self.target.fingerprint)
            && document.scene_mappings.get(&self.target.id) == self.original.as_ref()
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
        app: &mut scrupulous_studio_ui::ScriptApp,
    ) -> Option<scrupulous_studio_doc::Id> {
        ui.separator();
        ui.strong("Review scene outline");
        ui.small(&self.target.heading);
        self.passes.show_selector(ui);
        let outline = if self.passes.show_second {
            self.passes
                .second
                .as_mut()
                .unwrap_or(&mut self.passes.first)
        } else {
            &mut self.passes.first
        };
        outline.show(ui);
        let current = self.current(&app.session.document);
        if !current {
            ui.label("The scene or its mapping changed. Generate a new outline before applying.");
        }
        if ui
            .add_enabled(
                current && outline_complete(&self.passes),
                egui::Button::new("Apply to Scene Mapping"),
            )
            .clicked()
        {
            let outline = if self.passes.show_second {
                self.passes.second.as_ref().unwrap_or(&self.passes.first)
            } else {
                &self.passes.first
            };
            let mapping = outline.mapping(self.original.as_ref());
            let scene = self.target.id;
            app.command(scrupulous_studio_engine::Command::SetSceneMapping { scene, mapping });
            return Some(scene);
        }
        None
    }
}

fn outline_complete(passes: &Passes<Outline>) -> bool {
    passes.selected().complete()
}

pub(super) struct OutlineReview(Review);

impl OutlineReview {
    pub fn new(
        target: DraftTarget,
        original: Option<SceneMapping>,
        passes: Passes<Outline>,
    ) -> Self {
        Self(Review {
            target,
            original,
            passes,
        })
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        app: &mut scrupulous_studio_ui::ScriptApp,
    ) -> Option<scrupulous_studio_doc::Id> {
        self.0.show(ui, app)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn result() -> GeneratedText {
        GeneratedText {
            text: serde_json::json!({
                "intention": "Mara wants a witness",
                "obstacle": "The gate is locked",
                "reaction": "She calls across the tracks",
                "three_act": {
                    "act_one": {"entry": "The train approaches", "first_move": "She tests the gate", "turn": "The lock holds"},
                    "act_two": {"tactic": "She calls out", "complication": "The witness turns away", "turn": "She offers a name"},
                    "act_three": {"climax": "She reveals the name", "outcome": "The witness stops", "exit_state": "They agree to talk"}
                }
            }).to_string(),
            reached_limit: false,
        }
    }

    #[test]
    fn outline_requires_a_complete_causal_plan_and_preserves_board_position() {
        let mut outline = Outline::parse(result()).unwrap();
        let original = SceneMapping {
            position: Some([12.0, 24.0]),
            ..Default::default()
        };
        let mapping = outline.mapping(Some(&original));
        assert_eq!(mapping.position, original.position);
        assert_eq!(mapping.reaction, outline.reaction);
        outline.three_act.act_two.turn = "  ".into();
        assert!(!outline.complete());

        let mut incomplete = result();
        incomplete.text = incomplete.text.replace("She offers a name", "");
        assert!(Outline::parse(incomplete).is_err());
        let mut truncated = result();
        truncated.reached_limit = true;
        assert!(Outline::parse(truncated).is_err());
    }

    #[test]
    fn review_rejects_a_changed_scene_or_mapping() {
        let document =
            scrupulous_switcher::fountain::read("INT. STATION - NIGHT\n\nMara waits.").unwrap();
        let id = document.paragraphs[0].id;
        let snapshot = scrupulous_studio_ui::SceneSnapshot::capture(&document, id).unwrap();
        let review = Review {
            target: DraftTarget {
                id,
                heading: snapshot.heading,
                fingerprint: snapshot.fingerprint,
                paragraph: None,
            },
            original: None,
            passes: Passes {
                first: Outline::parse(result()).unwrap(),
                second: None,
                show_second: false,
            },
        };
        assert!(review.current(&document));
        let mut changed = document.clone();
        changed.scene_mappings.insert(
            id,
            SceneMapping {
                intention: "Leave".into(),
                ..Default::default()
            },
        );
        assert!(!review.current(&changed));
        changed.scene_mappings.clear();
        changed.paragraphs[1].text = "Mara leaves.".into();
        assert!(!review.current(&changed));
    }
}
