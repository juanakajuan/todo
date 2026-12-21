//! Quick search across views, lists, labels and live tasks for the `Ctrl+K` / `/` palette.

use todo_core::{INBOX, List, ListId, Task, TaskId};

use crate::{View, home};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchHit {
    View(View),
    Task {
        id: TaskId,
        list_id: ListId,
        title: String,
        done: bool,
    },
}

const MAX_DEFAULT: usize = 12;
const MAX_TASKS: usize = 20;

/// Returns navigation hits and matching live tasks for `query`. An empty query shows the
/// built-in views followed by the first lists.
pub fn search(
    query: &str,
    live: &[Task],
    lists: &[List],
    labels: &[(String, usize)],
) -> Vec<SearchHit> {
    let needle = query.trim().to_lowercase();
    let built_in = [
        (View::Today, "Today"),
        (View::List(INBOX), "Inbox"),
        (View::Upcoming, "Upcoming"),
        (View::Labels, "Labels"),
        (View::Settings, "Settings"),
    ];
    let mut hits = Vec::new();
    if needle.is_empty() {
        for (view, _) in built_in {
            hits.push(SearchHit::View(view));
        }
        for list in lists {
            if hits.len() >= MAX_DEFAULT {
                break;
            }
            hits.push(SearchHit::View(View::List(list.id)));
        }
        return hits;
    }

    for (view, name) in built_in {
        if name.to_lowercase().contains(&needle) {
            hits.push(SearchHit::View(view));
        }
    }
    for list in lists {
        let name_hit = list.name.to_lowercase().contains(&needle);
        let emoji_hit = list
            .emoji
            .as_deref()
            .is_some_and(|e| e.to_lowercase().contains(&needle));
        if name_hit || emoji_hit {
            hits.push(SearchHit::View(View::List(list.id)));
        }
    }
    let tag_needle = needle.strip_prefix('@').unwrap_or(&needle);
    if !tag_needle.is_empty() {
        for (tag, _) in labels {
            if tag.to_lowercase().contains(tag_needle) {
                hits.push(SearchHit::View(View::Label(tag.clone().into())));
            }
        }
    }

    let mut matching_tasks: Vec<&Task> = live
        .iter()
        .filter(|task| {
            task.title.to_lowercase().contains(&needle)
                || task.notes.to_lowercase().contains(&needle)
                || task
                    .labels
                    .iter()
                    .any(|tag| tag.to_lowercase().contains(tag_needle))
        })
        .collect();
    matching_tasks.sort_by(|a, b| (a.done, &a.title, a.id.0).cmp(&(b.done, &b.title, b.id.0)));
    for task in matching_tasks.into_iter().take(MAX_TASKS) {
        hits.push(SearchHit::Task {
            id: task.id,
            list_id: home(task.list_id, lists),
            title: task.title.clone(),
            done: task.done,
        });
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_query_shows_built_in_views_and_lists() {
        let work = List::new("Work");
        let hits = search("", &[], std::slice::from_ref(&work), &[]);
        assert_eq!(
            hits,
            [
                SearchHit::View(View::Today),
                SearchHit::View(View::List(INBOX)),
                SearchHit::View(View::Upcoming),
                SearchHit::View(View::Labels),
                SearchHit::View(View::Settings),
                SearchHit::View(View::List(work.id)),
            ]
        );
    }

    #[test]
    fn matches_views_lists_labels_and_tasks_with_undone_first() {
        let chores = List::new("Chores");
        let mut done = Task::new(chores.id, "Wash towels");
        done.done = true;
        let mut open = Task::new(INBOX, "Wash sheets");
        open.set_labels(["home".into()]);
        let hits = search(
            "wash",
            &[done.clone(), open.clone()],
            std::slice::from_ref(&chores),
            &[("home".into(), 1)],
        );
        assert_eq!(
            hits,
            [
                SearchHit::Task {
                    id: open.id,
                    list_id: INBOX,
                    title: "Wash sheets".into(),
                    done: false,
                },
                SearchHit::Task {
                    id: done.id,
                    list_id: chores.id,
                    title: "Wash towels".into(),
                    done: true,
                },
            ]
        );

        let label_hits = search("@hom", &[open.clone()], &[], &[("home".into(), 1)]);
        assert_eq!(label_hits[0], SearchHit::View(View::Label("home".into())));
        assert!(matches!(label_hits[1], SearchHit::Task { id, .. } if id == open.id));
    }
}
