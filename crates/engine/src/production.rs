use scrupulous_studio_doc::{Document, ScheduleEntry};
fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}
fn line(out: &mut String, fields: &[String]) {
    out.push_str(
        &fields
            .iter()
            .map(|s| quote(s))
            .collect::<Vec<_>>()
            .join(","),
    );
    out.push('\n');
}
pub fn schedule_csv(d: &Document) -> String {
    let mut out = "Day,Scene,Heading,StudioLocation,Minutes,Characters\n".into();
    let scenes = d.scenes();
    for row in &d.schedule {
        match row {
            ScheduleEntry::Scene {
                scene,
                day,
                minutes,
            } => {
                if let Some(s) = scenes.iter().find(|s| s.id == *scene) {
                    line(
                        &mut out,
                        &[
                            day.to_string(),
                            s.number.clone(),
                            s.heading.clone(),
                            if d.production.get(scene).is_some_and(|p| p.studio) {
                                "Studio".into()
                            } else {
                                "Location".into()
                            },
                            minutes.to_string(),
                            s.characters.join("; "),
                        ],
                    );
                }
            }
            ScheduleEntry::Break {
                label,
                day,
                minutes,
            } => line(
                &mut out,
                &[
                    day.to_string(),
                    "Break".into(),
                    label.clone(),
                    String::new(),
                    minutes.to_string(),
                    String::new(),
                ],
            ),
        }
    }
    scrupulous_switcher::typography::smart_apostrophes(&out, d.writer_preferences.smart_quotes)
        .into_owned()
}
pub fn breakdown_csv(d: &Document) -> String {
    let mut out = "Scene,Heading,StoryDay,RunningSeconds,Characters,Tags\n".into();
    for s in d.scenes() {
        let meta = d.production.get(&s.id).cloned().unwrap_or_default();
        let tags = d
            .tags
            .iter()
            .filter(|t| {
                d.index(t.paragraph)
                    .is_some_and(|i| i >= s.start && i < s.end)
            })
            .map(|t| format!("{}: {}", t.category, t.item))
            .collect::<Vec<_>>()
            .join("; ");
        line(
            &mut out,
            &[
                s.number,
                s.heading,
                meta.story_day.to_string(),
                meta.running_seconds.to_string(),
                s.characters.join("; "),
                tags,
            ],
        );
    }
    scrupulous_switcher::typography::smart_apostrophes(&out, d.writer_preferences.smart_quotes)
        .into_owned()
}
