//! Telling apart several tabs with the same connection: "Name (1)", "Name (2)".

use super::*;

/// The number of each tab, 0 for the only one with its connection. Numbers are kept
/// while there are several, so that closing one tab does not rename the others; new
/// tabs, which have 0, get the lowest free one.
fn numbers<T: PartialEq>(tabs: &[(T, usize)]) -> Vec<usize> {
    let mut numbers: Vec<usize> = tabs.iter().map(|(_, number)| *number).collect();
    for (index, (target, _)) in tabs.iter().enumerate() {
        let same: Vec<usize> = (0..tabs.len()).filter(|other| tabs[*other].0 == *target).collect();
        if same.len() == 1 {
            numbers[index] = 0;
        } else if numbers[index] == 0 {
            let is_free = |number: &usize| same.iter().all(|other| numbers[*other] != *number);
            numbers[index] = (1..).find(is_free).expect("there are fewer tabs than numbers");
        }
    }
    numbers
}

impl Window {
    /// To be called when a tab was added or is gone. Local shells have no numbers:
    /// their titles come from the shell.
    pub(super) fn number_tabs(&self) {
        let mut tabs = self.tabs();
        tabs.retain(|tab| tab.target().is_some());
        let known: Vec<_> =
            tabs.iter().map(|tab| (tab.target().map(Target::identity), tab.number())).collect();
        for (tab, number) in tabs.iter().zip(numbers(&known)) {
            tab.set_number(number);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_tabs_with_the_same_connection_get_numbers() {
        assert_eq!(numbers(&[("a", 0), ("b", 0)]), [0, 0]);
        assert_eq!(numbers(&[("a", 0), ("b", 0), ("a", 0)]), [1, 0, 2]);
        assert_eq!(numbers(&[("a", 0), ("b", 0), ("b", 0), ("a", 0)]), [1, 1, 2, 2]);
    }

    #[test]
    fn numbers_stay_until_one_tab_is_left() {
        assert_eq!(numbers(&[("a", 1), ("a", 3)]), [1, 3]);
        assert_eq!(numbers(&[("a", 1), ("a", 3), ("a", 0)]), [1, 3, 2]);
        // One from another window, dropped before the others.
        assert_eq!(numbers(&[("a", 0), ("a", 1), ("a", 2)]), [3, 1, 2]);
        assert_eq!(numbers(&[("a", 3)]), [0]);
    }
}
