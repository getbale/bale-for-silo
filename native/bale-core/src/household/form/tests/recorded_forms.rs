//! Forms that were filled in at random, and what the app's first version made of them.

use serde::Deserialize;

use super::*;

#[derive(Deserialize)]
struct Known {
    id: Option<String>,
    name: Option<String>,
    avatar: Option<String>,
    has_pin: Option<bool>,
    is_child: Option<bool>,
    max_content_rating: Option<String>,
    library_restrictions_enabled: Option<bool>,
    allowed_library_ids: Option<Vec<Option<String>>>,
    quality_preference: Option<String>,
    subtitle_mode: Option<String>,
}

impl From<Known> for Member {
    fn from(known: Known) -> Self {
        Member {
            profile: Profile {
                id: known.id,
                name: known.name,
                avatar: known.avatar,
                has_pin: known.has_pin,
                is_child: known.is_child,
                max_content_rating: known.max_content_rating,
                library_restrictions_enabled: known.library_restrictions_enabled,
                allowed_library_ids: known.allowed_library_ids,
                quality_preference: known.quality_preference,
                subtitle_mode: known.subtitle_mode,
                ..Profile::default()
            },
            picture: None,
        }
    }
}

#[derive(Deserialize)]
struct Recorded {
    profile: Option<Known>,
    /// What the viewer did, each with its name first.
    steps: Vec<Vec<Value>>,
    others: Vec<Known>,
    assignable: Option<Vec<Option<String>>>,
    avatar: String,
    tint: u32,
    problem: Option<String>,
    creation: Value,
    change: Value,
}

fn fill_in(form: &mut ProfileForm, step: &[Value]) {
    let text = |at: usize| step[at].as_str().unwrap();
    let number = |at: usize| step[at].as_i64().unwrap();
    match text(0) {
        "name" => form.name = text(1).to_owned(),
        "style" => form.select_style(text(1)),
        "picture" => {
            let set = number(1) as i32;
            let style = form.style().to_owned();
            form.select_picture(&batch(&style, set)[number(2) as usize], set);
        }
        "remove_pin" => form.remove_pin(),
        "pin" => form.set_pin(text(1)),
        "child" => form.access.set_child(step[1] == true),
        "rating" => form.access.set_rating(step[1].as_str().map(str::to_owned)),
        "all_libraries" => form.access.allow_all_libraries(),
        "library" => form.access.toggle_library(text(1)),
        other => unreachable!("{other}"),
    }
}

#[test]
fn a_form_is_checked_and_sent_as_recorded() {
    let samples = include_str!("../../../../tests/fixtures/profile-forms.json");
    let samples: Vec<Recorded> = serde_json::from_str(samples).unwrap();
    assert!(samples.len() >= 400);
    for (number, sample) in samples.into_iter().enumerate() {
        let edited = sample.profile.map(Member::from);
        let mut form = edited.as_ref().map(ProfileForm::of).unwrap_or_default();
        for step in &sample.steps {
            fill_in(&mut form, step);
        }
        let about = format!("form {number}");
        assert_eq!(form.avatar(), sample.avatar, "{about}");
        assert_eq!(form.tint(), sample.tint, "{about}");
        let others: Vec<_> = sample.others.into_iter().map(Member::from).collect();
        let assignable = sample.assignable.as_deref();
        let problem = form.problem(&others, assignable);
        assert_eq!(problem, sample.problem.as_deref(), "{about}");
        assert_eq!(json_of(&form.creation()), sample.creation, "{about}");
        if edited.is_some() {
            assert_eq!(json_of(&form.change(assignable)), sample.change, "{about}");
        }
    }
}
