//! The evaluation study kit (E12.1, D9): five system questions per
//! fixture, each answered in an assigned view (Map, World or Outline),
//! rotated across participants as a Latin square; answers timed in the
//! viewer, saved by the server, and scored against keys that come from
//! `rosetta atlas query`, so the keys are the map's own answers.
//!
//! D9's rule: the World stays a default exploration mode only if it matches
//! the Map on accuracy (within five points) and is faster on at least three
//! of the five tasks.
//!
//! The World was called the City: `city` in a study file or a saved
//! answer is read as `world`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A view's name as the study knows it: `city` is the old name of `world`.
fn view_name(v: String) -> String {
    if v == "city" { "world".into() } else { v }
}

fn de_view<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    String::deserialize(d).map(view_name)
}

fn de_views<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    Ok(Vec::<String>::deserialize(d)?
        .into_iter()
        .map(view_name)
        .collect())
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyFile {
    /// The views compared, in rotation order.
    #[serde(deserialize_with = "de_views")]
    pub views: Vec<String>,
    #[serde(rename = "fixture")]
    pub fixtures: Vec<Fixture>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fixture {
    pub id: String,
    /// The repo, relative to the study file.
    pub path: String,
    #[serde(rename = "task")]
    pub tasks: Vec<Task>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: String,
    pub question: String,
    /// The `rosetta atlas query` that gives the key, as its arguments.
    pub query: Vec<String>,
    /// Words a correct answer names (case-insensitive). All: correct;
    /// some: half; none: wrong.
    pub expect: Vec<String>,
}

/// What one participant sees: tasks in order, each with its view.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    pub fixture: String,
    pub participant: u32,
    pub tasks: Vec<PlannedTask>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlannedTask {
    pub id: String,
    pub question: String,
    #[serde(deserialize_with = "de_view")]
    pub view: String,
}

/// One answer, as the viewer records it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Answer {
    pub participant: u32,
    pub fixture: String,
    pub task: String,
    #[serde(deserialize_with = "de_view")]
    pub view: String,
    pub seconds: f64,
    pub answer: String,
    #[serde(default)]
    pub confidence: Option<u8>,
    /// Views opened while answering, besides the assigned one.
    #[serde(default, deserialize_with = "de_views")]
    pub strayed: Vec<String>,
}

/// The Latin-square plan for a participant: task order and views both
/// rotate, so every task meets every view across participants.
pub fn plan(study: &StudyFile, fixture: &str, participant: u32) -> Result<Plan, String> {
    let f = study
        .fixtures
        .iter()
        .find(|f| f.id == fixture)
        .ok_or_else(|| format!("no fixture `{fixture}` in the study"))?;
    if study.views.is_empty() || f.tasks.is_empty() {
        return Err("a study needs views and tasks".into());
    }
    let n = f.tasks.len();
    let p = participant as usize;
    let tasks = (0..n)
        .map(|i| {
            let t = &f.tasks[(i + p) % n];
            PlannedTask {
                id: t.id.clone(),
                question: t.question.clone(),
                // Views go by position, tasks rotate: each task meets
                // each view as participants change.
                view: study.views[i % study.views.len()].clone(),
            }
        })
        .collect();
    Ok(Plan {
        fixture: fixture.to_string(),
        participant,
        tasks,
    })
}

/// 1, 0.5 or 0 for an answer against a task's expected words.
pub fn score(task: &Task, answer: &str) -> f64 {
    let a = answer.to_lowercase();
    let hit = task
        .expect
        .iter()
        .filter(|w| a.contains(&w.to_lowercase()))
        .count();
    if task.expect.is_empty() || hit == task.expect.len() {
        1.0
    } else if hit > 0 {
        0.5
    } else {
        0.0
    }
}

fn median(mut xs: Vec<f64>) -> Option<f64> {
    if xs.is_empty() {
        return None;
    }
    xs.sort_by(f64::total_cmp);
    let m = xs.len() / 2;
    Some(if xs.len() % 2 == 1 {
        xs[m]
    } else {
        (xs[m - 1] + xs[m]) / 2.0
    })
}

/// The scored study as Markdown, ending with D9's verdict.
pub fn report(study: &StudyFile, answers: &[Answer]) -> String {
    use std::fmt::Write;
    let tasks: BTreeMap<(&str, &str), &Task> = study
        .fixtures
        .iter()
        .flat_map(|f| {
            f.tasks
                .iter()
                .map(move |t| ((f.id.as_str(), t.id.as_str()), t))
        })
        .collect();
    // (task, view) -> (scores, seconds)
    let mut cells: BTreeMap<(String, String), (Vec<f64>, Vec<f64>)> = BTreeMap::new();
    let mut by_view: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for a in answers {
        let Some(t) = tasks.get(&(a.fixture.as_str(), a.task.as_str())) else {
            continue;
        };
        let s = score(t, &a.answer);
        let c = cells.entry((a.task.clone(), a.view.clone())).or_default();
        c.0.push(s);
        c.1.push(a.seconds);
        by_view.entry(a.view.clone()).or_default().push(s);
    }
    let participants: std::collections::BTreeSet<u32> =
        answers.iter().map(|a| a.participant).collect();
    let mut s = format!(
        "# Evaluation results\n\n{} participants, {} answers.\n\n## Accuracy and median time by task and view\n\n| Task |",
        participants.len(),
        answers.len()
    );
    for v in &study.views {
        let _ = write!(s, " {v} |");
    }
    s.push_str("\n|---|");
    for _ in &study.views {
        s.push_str("---|");
    }
    s.push('\n');
    let task_ids: Vec<String> = {
        let mut v: Vec<String> = cells.keys().map(|(t, _)| t.clone()).collect();
        v.dedup();
        v
    };
    let mut world_faster = 0;
    let mut compared = 0;
    for t in &task_ids {
        let _ = write!(s, "| {t} |");
        for v in &study.views {
            match cells.get(&(t.clone(), v.clone())) {
                Some((sc, secs)) => {
                    let acc = sc.iter().sum::<f64>() / sc.len() as f64;
                    let _ = write!(
                        s,
                        " {:.0}% · {:.0}s (n={}) |",
                        acc * 100.0,
                        median(secs.clone()).unwrap_or(0.0),
                        sc.len()
                    );
                }
                None => s.push_str(" – |"),
            }
        }
        s.push('\n');
        let med = |v: &str| {
            cells
                .get(&(t.clone(), v.to_string()))
                .and_then(|c| median(c.1.clone()))
        };
        if let (Some(c), Some(m)) = (med("world"), med("map")) {
            compared += 1;
            if c < m {
                world_faster += 1;
            }
        }
    }
    let acc = |v: &str| {
        by_view
            .get(v)
            .map(|x| x.iter().sum::<f64>() / x.len() as f64)
    };
    s.push_str("\n## Overall accuracy\n\n");
    for v in &study.views {
        match acc(v) {
            Some(a) => {
                let _ = writeln!(s, "- {v}: {:.0}%", a * 100.0);
            }
            None => {
                let _ = writeln!(s, "- {v}: no answers");
            }
        }
    }
    s.push_str("\n## D9 verdict\n\n");
    match (acc("world"), acc("map")) {
        (Some(c), Some(m)) => {
            let matches = c + 0.05 >= m;
            let faster = world_faster >= 3;
            let _ = writeln!(
                s,
                "- World accuracy {:.0}% vs Map {:.0}%: {}.\n- World faster on {world_faster} of {compared} tasks (needs 3).\n\n**{}**",
                c * 100.0,
                m * 100.0,
                if matches { "matches" } else { "does not match" },
                if matches && faster {
                    "The World stays a default exploration mode."
                } else {
                    "The World does not meet the bar: keep it one click away, not a default."
                }
            );
        }
        _ => s.push_str("Not enough answers in the World and the Map to decide.\n"),
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn study() -> StudyFile {
        toml::from_str(
            r#"
views = ["map", "world", "outline"]
[[fixture]]
id = "f"
path = "."
[[fixture.task]]
id = "a"
question = "A?"
query = ["hosting", "x"]
expect = ["vercel"]
[[fixture.task]]
id = "b"
question = "B?"
query = ["flow", "x"]
expect = ["stripe", "resend"]
[[fixture.task]]
id = "c"
question = "C?"
query = ["blast", "x"]
expect = ["cart"]
"#,
        )
        .unwrap()
    }

    #[test]
    fn latin_square_and_scoring() {
        let s = study();
        let p0 = plan(&s, "f", 0).unwrap();
        let p1 = plan(&s, "f", 1).unwrap();
        assert_eq!(
            p0.tasks
                .iter()
                .map(|t| (t.id.as_str(), t.view.as_str()))
                .collect::<Vec<_>>(),
            [("a", "map"), ("b", "world"), ("c", "outline")]
        );
        assert_eq!(p1.tasks[0].id, "b");
        assert_eq!(p1.tasks[0].view, "map");
        // Across three participants every task meets every view.
        let mut seen = std::collections::BTreeSet::new();
        for p in 0..3 {
            for t in plan(&s, "f", p).unwrap().tasks {
                seen.insert((t.id, t.view));
            }
        }
        assert_eq!(seen.len(), 9);
        let t = &s.fixtures[0].tasks[1];
        assert_eq!(score(t, "Stripe then Resend"), 1.0);
        assert_eq!(score(t, "stripe"), 0.5);
        assert_eq!(score(t, "no idea"), 0.0);
        let answers: Vec<Answer> = (0..3)
            .flat_map(|p| {
                plan(&s, "f", p)
                    .unwrap()
                    .tasks
                    .into_iter()
                    .map(move |t| Answer {
                        participant: p,
                        fixture: "f".into(),
                        answer: "vercel stripe resend cart".into(),
                        seconds: if t.view == "world" { 10.0 } else { 20.0 },
                        task: t.id,
                        view: t.view,
                        confidence: None,
                        strayed: vec![],
                    })
            })
            .collect();
        let r = report(&s, &answers);
        assert!(r.contains("World faster on 3 of 3 tasks"), "{r}");
        assert!(
            r.contains("The World stays a default exploration mode."),
            "{r}"
        );
    }

    #[test]
    fn city_is_read_as_world() {
        let s: StudyFile = toml::from_str(
            r#"
views = ["map", "city"]
[[fixture]]
id = "f"
path = "."
[[fixture.task]]
id = "a"
question = "A?"
query = ["hosting", "x"]
expect = ["vercel"]
"#,
        )
        .unwrap();
        assert_eq!(s.views, ["map", "world"]);
        let a: Answer = serde_json::from_str(
            r#"{"participant":0,"fixture":"f","task":"a","view":"city","seconds":5,"answer":"vercel","strayed":["city","map"]}"#,
        )
        .unwrap();
        assert_eq!(a.view, "world");
        assert_eq!(a.strayed, ["world", "map"]);
        let m: Answer = serde_json::from_str(
            r#"{"participant":1,"fixture":"f","task":"a","view":"map","seconds":9,"answer":"vercel"}"#,
        )
        .unwrap();
        let r = report(&s, &[a, m]);
        assert!(r.contains("World faster on 1 of 1 tasks"), "{r}");
    }
}
