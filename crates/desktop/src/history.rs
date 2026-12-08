//! Back and forward through the views a window has shown, like a browser's. Per window and
//! never synced.

pub struct History<T> {
    back: Vec<T>,
    forward: Vec<T>,
}

impl<T: Copy + PartialEq> History<T> {
    pub fn new() -> Self {
        Self {
            back: Vec::new(),
            forward: Vec::new(),
        }
    }

    /// Records leaving `from` for a new view. A new visit drops the forward entries.
    pub fn visit(&mut self, from: T) {
        self.back.push(from);
        self.forward.clear();
    }

    /// The view to show instead of `current`, which becomes the next forward entry.
    pub fn back(&mut self, current: T) -> Option<T> {
        let to = self.back.pop()?;
        self.forward.push(current);
        Some(to)
    }

    /// The view to show instead of `current`, which becomes the next back entry.
    pub fn forward(&mut self, current: T) -> Option<T> {
        let to = self.forward.pop()?;
        self.back.push(current);
        Some(to)
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// Drops every entry `keep` rejects, such as a deleted list, then the repeats that leaves
    /// behind, so each step of back or forward changes the view.
    pub fn retain(&mut self, current: T, keep: impl Fn(T) -> bool) {
        let tidy = |stack: &mut Vec<T>| {
            stack.retain(|v| keep(*v));
            stack.dedup();
            while stack.last() == Some(&current) {
                stack.pop();
            }
        };
        tidy(&mut self.back);
        tidy(&mut self.forward);
    }
}

#[cfg(test)]
mod tests {
    use super::History;

    /// Walks `history` from `current` with `steps` of `'b'` (back) and `'f'` (forward),
    /// returning each view reached. A step with nowhere to go stays put.
    fn walk(history: &mut History<char>, mut current: char, steps: &str) -> String {
        steps
            .chars()
            .map(|step| {
                let to = match step {
                    'b' => history.back(current),
                    _ => history.forward(current),
                };
                current = to.unwrap_or(current);
                current
            })
            .collect()
    }

    fn visited(views: &str) -> (History<char>, char) {
        let mut history = History::new();
        let mut chars = views.chars();
        let mut current = chars.next().unwrap();
        for next in chars {
            history.visit(current);
            current = next;
        }
        (history, current)
    }

    #[test]
    fn back_and_forward_retrace_the_visits() {
        let (mut history, current) = visited("abc");
        assert_eq!(walk(&mut history, current, "bbbfff"), "baabcc");
    }

    #[test]
    fn nothing_to_go_to_at_either_end() {
        let (history, _) = visited("a");
        assert!(!history.can_go_back() && !history.can_go_forward());
        let (mut history, current) = visited("ab");
        assert!(history.can_go_back() && !history.can_go_forward());
        history.back(current);
        assert!(!history.can_go_back() && history.can_go_forward());
    }

    #[test]
    fn a_new_visit_drops_the_forward_entries() {
        let (mut history, current) = visited("abc");
        let current = history.back(current).unwrap();
        history.visit(current);
        assert!(!history.can_go_forward());
        assert_eq!(walk(&mut history, 'd', "bbb"), "baa");
    }

    #[test]
    fn a_removed_view_leaves_both_directions_without_repeats() {
        // a b a c b, then back twice: current is a, back holds [a b], forward holds [b c].
        let (mut history, current) = visited("abacb");
        let current = walk(&mut history, current, "bb").chars().last().unwrap();
        assert_eq!(current, 'a');
        history.retain(current, |v| v != 'b');
        // Back: [a] then trailing a == current is dropped. Forward: [c].
        assert!(!history.can_go_back());
        assert_eq!(walk(&mut history, current, "ff"), "cc");
    }
}
