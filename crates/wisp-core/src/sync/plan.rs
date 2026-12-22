//! Deciding what a world should do, from its history in the sync folder and the copy on this
//! computer. Pure: no files are touched here, so every case can be tested.
//!
//! The history can have holes. A cloud app delivers commits in any order, loses one now and then,
//! and Wisp itself tidies old ones away. So a commit's manifest also names the ones before it
//! (`Line::earlier`), and a hole is never read as "someone else's copy is newer": when it can't be
//! told what a hole means, the answer is to wait.

use std::collections::{HashMap, HashSet};

use super::remote::{ANCESTORS, Commit};

/// With this many commits around, one that's missing was most likely tidied away (that keeps at
/// least the ten newest).
const TIDIED: usize = 10;

/// An item's history, with what's known about the commits that aren't in it any more.
#[derive(Debug, Clone, Default)]
pub struct Line {
    /// Oldest first.
    pub commits: Vec<Commit>,
    /// For commits whose parents aren't all here: every commit before them, as they say
    /// themselves. One that's left out here doesn't say.
    pub earlier: HashMap<String, Vec<String>>,
}

/// Whether one commit came before another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Before {
    Yes,
    No,
    /// There's a hole in between, and nothing says what was in it.
    Unsure,
}

impl Line {
    #[cfg(test)]
    pub fn of(commits: &[Commit]) -> Self {
        Self { commits: commits.to_vec(), earlier: HashMap::new() }
    }

    pub fn get(&self, id: &str) -> Option<&Commit> {
        self.commits.iter().find(|commit| commit.id == id)
    }

    /// Commits with a parent that isn't here.
    pub fn torn(&self) -> Vec<&Commit> {
        let here: HashSet<&str> = self.commits.iter().map(|commit| commit.id.as_str()).collect();
        self.commits.iter().filter(|commit| commit.parents.iter().any(|parent| !here.contains(parent.as_str()))).collect()
    }

    /// Whether what's missing is old history Wisp cleared out, for all anyone can tell.
    fn tidied(&self) -> bool {
        self.commits.len() >= TIDIED
    }

    /// The newest commit on each branch, newest first: the ones nothing came after. The second
    /// value is false when a hole means one of them might not be.
    pub fn heads(&self) -> (Vec<&Commit>, bool) {
        let mut before: HashSet<&str> = self.commits.iter().flat_map(|commit| commit.parents.iter().map(String::as_str)).collect();
        before.extend(self.earlier.values().flatten().map(String::as_str));
        let mut heads: Vec<&Commit> = self.commits.iter().filter(|commit| !before.contains(commit.id.as_str())).collect();
        heads.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.id.cmp(&b.id)));
        let sure = heads.len() < 2 || self.tidied() || self.torn().iter().all(|commit| self.earlier.contains_key(&commit.id));
        (heads, sure)
    }

    /// The heads that are still in the cloud (not taken out on purpose).
    pub fn live(&self) -> Vec<&Commit> {
        self.heads().0.into_iter().filter(|commit| !commit.removed).collect()
    }

    /// Whether `ancestor` is `of` itself or one of the commits it came from.
    pub fn before(&self, ancestor: &str, of: &str) -> Before {
        let by_id: HashMap<&str, &Commit> = self.commits.iter().map(|commit| (commit.id.as_str(), commit)).collect();
        let mut pending = vec![of];
        let mut seen = HashSet::new();
        let mut unsure = false;
        while let Some(id) = pending.pop() {
            if id == ancestor {
                return Before::Yes;
            }
            if !seen.insert(id) {
                continue;
            }
            let Some(commit) = by_id.get(id) else { continue };
            if commit.parents.iter().any(|parent| !by_id.contains_key(parent.as_str())) {
                match self.earlier.get(id) {
                    Some(earlier) if earlier.iter().any(|known| known == ancestor) => return Before::Yes,
                    // A full list stops somewhere; what's further back isn't in it.
                    Some(earlier) => unsure |= earlier.len() >= ANCESTORS,
                    None => unsure = true,
                }
            }
            pending.extend(commit.parents.iter().map(String::as_str));
        }
        if unsure { Before::Unsure } else { Before::No }
    }

    /// Everything known to have come before both (or to be one of them, when it came before the
    /// other), in no particular order.
    pub fn common(&self, a: &str, b: &str) -> Vec<String> {
        let before = |id: &str| -> HashSet<String> { self.ancestors_of(&[id.to_string()]).into_iter().collect() };
        let theirs = before(b);
        before(a).into_iter().filter(|id| theirs.contains(id)).collect()
    }

    /// The nearest of `ids`: those none of the others came after.
    pub fn nearest(&self, ids: Vec<String>) -> Vec<String> {
        let mut nearest: Vec<String> = ids.iter().filter(|id| !ids.iter().any(|other| other != *id && self.before(id, other) == Before::Yes)).cloned().collect();
        nearest.sort();
        nearest
    }

    /// The commits a new one on top of `parents` comes after, nearest first, for its manifest.
    pub fn ancestors_of(&self, parents: &[String]) -> Vec<String> {
        let mut list: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut pending: std::collections::VecDeque<String> = parents.iter().cloned().collect();
        let mut later: Vec<String> = Vec::new();
        while let Some(id) = pending.pop_front() {
            if !seen.insert(id.clone()) {
                continue;
            }
            if let Some(commit) = self.get(&id) {
                pending.extend(commit.parents.iter().cloned());
                later.extend(self.earlier.get(&id).into_iter().flatten().cloned());
            }
            list.push(id);
        }
        for id in later {
            if seen.insert(id.clone()) {
                list.push(id);
            }
        }
        list.truncate(ANCESTORS);
        list
    }
}

/// The commit this computer last synced with, and what its copy held then.
#[derive(Debug, Clone, Copy)]
pub struct Base<'a> {
    pub id: &'a str,
    pub content: &'a str,
}

/// The copy on this computer.
#[derive(Debug, Clone, Copy)]
pub struct Local<'a> {
    /// What it holds now (its content hash), or None when it isn't on this computer.
    pub content: Option<&'a str>,
    pub base: Option<Base<'a>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// Nothing to do.
    InStep,
    /// The cloud already has exactly this: just remember that commit as synced.
    Adopt { head: String },
    /// Send this computer's copy, on top of `parents`.
    Upload { parents: Vec<String> },
    /// The cloud's copy is newer and this one hasn't changed: bring it here.
    Download { head: String },
    /// Computers synced identical copies at the same time: tie the branches back together.
    Join { heads: Vec<String> },
    /// Changed here and elsewhere since both had the same. Worlds are never merged, so one has to
    /// be chosen.
    Conflict { heads: Vec<String> },
    /// Two different copies meet for the first time: they may be the same world at different
    /// moments, or two worlds that happen to have the same folder name.
    Meet { head: String },
    /// In the cloud and never on this computer.
    New { head: String },
    /// Synced here once, but not on this computer any more (removed here): the cloud's copy is
    /// left alone, and offered back.
    Gone { head: String },
    /// Taken out of the cloud on purpose; this computer keeps its copy and stops syncing it.
    Removed,
    /// The commit this computer last synced with isn't in the folder, and nothing that's there
    /// came after it: the cloud app lost it. It has to go back in before anything's decided, or
    /// an older copy would pass for a newer one.
    Lost,
    /// Something in between hasn't arrived, and what's right depends on it.
    Wait,
}

/// Whether the commit this computer last synced with can be accounted for: None when it's there,
/// or something that came after it is. Otherwise what to do about it first (`Lost` or `Wait`).
pub fn missing(line: &Line, base: &str, settled: bool) -> Option<Plan> {
    if line.get(base).is_some() {
        return None;
    }
    // Something here may have come after it (then it was tidied away, or is late).
    let (heads, _) = line.heads();
    let mut unsure = false;
    for head in heads {
        match line.before(base, &head.id) {
            Before::Yes => return None,
            Before::Unsure => unsure = true,
            Before::No => {}
        }
    }
    if !unsure {
        Some(Plan::Lost)
    } else if line.tidied() || settled {
        None
    } else {
        Some(Plan::Wait)
    }
}

/// Decides. With `settled`, a hole in the history has been there so long that whatever was in it
/// isn't coming: go by what's here.
pub fn plan(line: &Line, local: Local, settled: bool) -> Plan {
    let (all, sure) = line.heads();
    if let Some(base) = local.base
        && let Some(first) = missing(line, base.id, settled)
    {
        return first;
    }
    if all.is_empty() {
        return match local.content {
            Some(_) => Plan::Upload { parents: Vec::new() },
            None => Plan::InStep,
        };
    }
    if !sure && !settled {
        return Plan::Wait;
    }
    // A removal followed by someone syncing it again counts as put back.
    let live: Vec<&Commit> = all.iter().copied().filter(|commit| !commit.removed).collect();
    if live.is_empty() {
        return Plan::Removed;
    }
    // Not on this computer: nothing here to clash with, whatever the others still have to settle.
    if local.content.is_none() {
        let head = live[0].id.clone();
        return if local.base.is_some() { Plan::Gone { head } } else { Plan::New { head } };
    }
    if live.len() > 1 {
        let ids = live.iter().map(|commit| commit.id.clone()).collect();
        return if live.iter().all(|commit| commit.content == live[0].content) { Plan::Join { heads: ids } } else { Plan::Conflict { heads: ids } };
    }
    let head = live[0];
    let id = || head.id.clone();
    let content = local.content.unwrap_or_default();
    if let Some(base) = local.base
        && base.id == head.id
        && content == base.content
    {
        return Plan::InStep;
    }
    if content == head.content {
        return Plan::Adopt { head: id() };
    }
    let Some(base) = local.base else {
        // This computer has no memory of syncing it. If its copy is one the cloud had before, it's
        // only behind; otherwise it's a different one.
        let behind = line.commits.iter().any(|commit| !commit.removed && commit.content == content && line.before(&commit.id, &head.id) == Before::Yes);
        return if behind { Plan::Download { head: id() } } else { Plan::Meet { head: id() } };
    };
    let changed_here = content != base.content;
    if base.id == head.id {
        return Plan::Upload { parents: vec![id()] };
    }
    match line.before(base.id, &head.id) {
        Before::No => Plan::Conflict { heads: vec![id()] },
        _ if changed_here => Plan::Conflict { heads: vec![id()] },
        _ => Plan::Download { head: id() },
    }
}

#[cfg(test)]
mod tests {
    use super::super::remote::ItemKind;
    use super::*;

    fn make(parents: &[&Commit], at: i64, content: &str) -> Commit {
        Commit {
            id: String::new(),
            item: "w-k".into(),
            kind: ItemKind::World,
            parents: parents.iter().map(|parent| parent.id.clone()).collect(),
            device: "d".into(),
            device_name: "D".into(),
            at,
            instance: "i".into(),
            world: Some("W".into()),
            name: "W".into(),
            manifest: "m".into(),
            content: content.into(),
            files: 1,
            bytes: 1,
            removed: false,
        }
        .named()
    }

    fn here<'a>(content: Option<&'a str>, base: Option<(&'a str, &'a str)>) -> Local<'a> {
        Local { content, base: base.map(|(id, content)| Base { id, content }) }
    }

    fn decide(commits: &[Commit], local: Local) -> Plan {
        plan(&Line::of(commits), local, false)
    }

    /// The line with each commit's manifest saying what came before it, as Wisp writes them.
    fn told(commits: &[Commit], all: &[Commit]) -> Line {
        let whole = Line::of(all);
        Line { commits: commits.to_vec(), earlier: commits.iter().map(|commit| (commit.id.clone(), whole.ancestors_of(&commit.parents))).collect() }
    }

    #[test]
    fn first_sync_and_steady_state() {
        assert_eq!(decide(&[], here(Some("a"), None)), Plan::Upload { parents: vec![] });
        assert_eq!(decide(&[], here(None, None)), Plan::InStep);
        let a = make(&[], 1, "a");
        let history = vec![a.clone()];
        assert_eq!(decide(&history, here(Some("a"), Some((&a.id, "a")))), Plan::InStep);
        // Played here since: send it.
        assert_eq!(decide(&history, here(Some("b"), Some((&a.id, "a")))), Plan::Upload { parents: vec![a.id.clone()] });
        // The same copy turned up on both computers: nothing to move.
        assert_eq!(decide(&history, here(Some("a"), None)), Plan::Adopt { head: a.id.clone() });
        // In step even if what this computer counts as part of the world differs a little from
        // the commit (an older Wisp counted .DS_Store).
        assert_eq!(decide(&history, here(Some("a without junk"), Some((&a.id, "a without junk")))), Plan::InStep);
    }

    #[test]
    fn newer_in_the_cloud_and_conflicts() {
        let a = make(&[], 1, "a");
        let b = make(&[&a], 2, "b");
        let history = vec![a.clone(), b.clone()];
        // Unchanged here, played elsewhere: bring it.
        assert_eq!(decide(&history, here(Some("a"), Some((&a.id, "a")))), Plan::Download { head: b.id.clone() });
        // Played in both places: one has to be chosen.
        assert_eq!(decide(&history, here(Some("c"), Some((&a.id, "a")))), Plan::Conflict { heads: vec![b.id.clone()] });
        // Two different worlds of the same name meet for the first time.
        assert_eq!(decide(&history, here(Some("z"), None)), Plan::Meet { head: b.id.clone() });
        // This computer forgot it ever synced, but its copy is one the cloud had: just behind.
        assert_eq!(decide(&history, here(Some("a"), None)), Plan::Download { head: b.id.clone() });
    }

    #[test]
    fn branches_join_when_identical_and_conflict_when_not() {
        let a = make(&[], 1, "a");
        let b = make(&[&a], 2, "same");
        let c = make(&[&a], 3, "same");
        let mut joined = decide(&[a.clone(), b.clone(), c.clone()], here(Some("a"), Some((&a.id, "a"))));
        if let Plan::Join { heads } = &mut joined {
            heads.sort();
        }
        let mut expected = vec![b.id.clone(), c.id.clone()];
        expected.sort();
        assert_eq!(joined, Plan::Join { heads: expected });
        let d = make(&[&a], 4, "different");
        assert!(matches!(decide(&[a.clone(), b.clone(), d], here(Some("a"), Some((&a.id, "a")))), Plan::Conflict { heads } if heads.len() == 2));
    }

    /// A world deleted on this computer stays deleted here, however the others are getting on.
    #[test]
    fn deleted_here_stays_deleted_while_others_fork() {
        let a = make(&[], 1, "a");
        let b = make(&[&a], 2, "b");
        let c = make(&[&a], 3, "c");
        assert_eq!(decide(&[a.clone(), b.clone(), c.clone()], here(None, Some((&a.id, "a")))), Plan::Gone { head: c.id.clone() });
        assert_eq!(decide(&[a.clone(), b, c.clone()], here(None, None)), Plan::New { head: c.id });
    }

    #[test]
    fn common_ancestors() {
        let a = make(&[], 1, "a");
        let b = make(&[&a], 2, "b");
        let c = make(&[&b], 3, "c");
        let d = make(&[&b], 4, "d");
        let other = make(&[], 5, "other");
        let line = Line::of(&[a.clone(), b.clone(), c.clone(), d.clone(), other.clone()]);
        assert_eq!(line.nearest(line.common(&c.id, &d.id)), vec![b.id.clone()]);
        assert_eq!(line.nearest(line.common(&c.id, &b.id)), vec![b.id.clone()]);
    }

    #[test]
    fn missing_here_and_removed() {
        let a = make(&[], 1, "a");
        assert_eq!(decide(std::slice::from_ref(&a), here(None, None)), Plan::New { head: a.id.clone() });
        assert_eq!(decide(std::slice::from_ref(&a), here(None, Some((&a.id, "a")))), Plan::Gone { head: a.id.clone() });
        let mut gone = make(&[&a], 2, "");
        gone.removed = true;
        let gone = gone.named();
        assert_eq!(decide(&[a.clone(), gone.clone()], here(Some("a"), Some((&a.id, "a")))), Plan::Removed);
        // Put back after a removal: it's a live world again.
        let back = make(&[&gone], 3, "a");
        assert_eq!(decide(&[a.clone(), gone, back.clone()], here(Some("a"), None)), Plan::Adopt { head: back.id.clone() });
    }

    /// A commit arrives before the one it's based on.
    #[test]
    fn a_late_commit_isnt_a_fork() {
        let a = make(&[], 1, "a");
        let b = make(&[&a], 2, "b");
        let c = make(&[&b], 3, "c");
        let all = [a.clone(), b.clone(), c.clone()];
        let late = [a.clone(), c.clone()];
        let unchanged = here(Some("a"), Some((&a.id, "a")));
        // Its manifest says what it came from: that's enough to go on.
        assert_eq!(plan(&told(&late, &all), unchanged, false), Plan::Download { head: c.id.clone() });
        assert_eq!(plan(&told(&late, &all), here(Some("mine"), Some((&a.id, "a"))), false), Plan::Conflict { heads: vec![c.id.clone()] });
        // From an older Wisp, which doesn't say: wait for the rest rather than call it a fork,
        // but not forever.
        assert_eq!(decide(&late, unchanged), Plan::Wait);
        assert!(matches!(plan(&Line::of(&late), unchanged, true), Plan::Conflict { .. }));
        // Nobody else's copy is missing anything: no waiting.
        assert_eq!(decide(&all, unchanged), Plan::Download { head: c.id.clone() });
    }

    /// The commit this computer made is gone from the folder. What's left is older, and must not
    /// be taken for newer.
    #[test]
    fn a_lost_commit_is_noticed() {
        let a = make(&[], 1, "a");
        let b = make(&[&a], 2, "b");
        let mine = here(Some("b"), Some((&b.id, "b")));
        assert_eq!(decide(std::slice::from_ref(&a), mine), Plan::Lost);
        assert_eq!(decide(&[], mine), Plan::Lost);
        // Even with a long history around it.
        let mut long = vec![a.clone()];
        for at in 3..20 {
            long.push(make(&[long.last().unwrap()], at, &format!("v{at}")));
        }
        let next = make(&[long.last().unwrap()], 30, "next");
        assert_eq!(decide(&long, here(Some("next"), Some((&next.id, "next")))), Plan::Lost);
    }

    /// History tidied away past where this computer was: unchanged here still means download.
    #[test]
    fn tidied_history_isnt_lost_history() {
        let mut all = vec![make(&[], 1, "v1")];
        for at in 2..=30 {
            all.push(make(&[all.last().unwrap()], at, &format!("v{at}")));
        }
        let kept = &all[20..];
        let newest = all.last().unwrap().id.clone();
        for old in [0, 5, 19] {
            let base = here(Some(&all[old].content), Some((&all[old].id, &all[old].content)));
            assert_eq!(plan(&told(kept, &all), base, false), Plan::Download { head: newest.clone() }, "from version {old}");
            // An older Wisp's history doesn't say, but it's long enough to have been tidied.
            assert_eq!(decide(kept, base), Plan::Download { head: newest.clone() });
        }
        // With only a few commits there's nothing to tidy: a hole is a hole.
        let base = here(Some(&all[0].content), Some((&all[0].id, &all[0].content)));
        assert_eq!(decide(&all[28..], base), Plan::Wait);
    }

    #[test]
    fn ancestors_are_listed_nearest_first_across_holes() {
        let a = make(&[], 1, "a");
        let b = make(&[&a], 2, "b");
        let c = make(&[&b], 3, "c");
        let d = make(&[&c], 4, "d");
        let all = [a.clone(), b.clone(), c.clone(), d.clone()];
        assert_eq!(Line::of(&all).ancestors_of(std::slice::from_ref(&d.id)), vec![d.id.clone(), c.id.clone(), b.id.clone(), a.id.clone()]);
        // a and b were tidied away; c still says they were there.
        let left = told(&[c.clone(), d.clone()], &all);
        assert_eq!(left.ancestors_of(std::slice::from_ref(&d.id)), vec![d.id.clone(), c.id.clone(), b.id.clone(), a.id.clone()]);
        assert_eq!(left.before(&a.id, &d.id), Before::Yes);
        assert_eq!(left.before("someone else's", &d.id), Before::No);
        assert_eq!(Line::of(&[c, d.clone()]).before(&a.id, &d.id), Before::Unsure);
    }

    /// Every order a small history can arrive in, one commit at a time: a computer that hasn't
    /// changed its copy is never told it has a conflict, never goes back, and ends up with the
    /// newest.
    #[test]
    fn any_order_of_arrival_ends_the_same() {
        let mut all = vec![make(&[], 1, "v1")];
        for at in 2..=5 {
            all.push(make(&[all.last().unwrap()], at, &format!("v{at}")));
        }
        let mut order: Vec<usize> = (0..all.len()).collect();
        let mut orders = 0;
        fn each(order: &mut Vec<usize>, from: usize, act: &mut dyn FnMut(&[usize])) {
            if from == order.len() {
                act(order);
                return;
            }
            for index in from..order.len() {
                order.swap(from, index);
                each(order, from + 1, act);
                order.swap(from, index);
            }
        }
        each(&mut order, 0, &mut |order| {
            orders += 1;
            let mut arrived: Vec<Commit> = Vec::new();
            let mut at: Option<usize> = None;
            for next in order {
                arrived.push(all[*next].clone());
                arrived.sort_by_key(|commit| commit.at);
                let line = told(&arrived, &all);
                let base = at.map(|at| (all[at].id.as_str(), all[at].content.as_str()));
                match plan(&line, here(base.map(|(_, content)| content), base), false) {
                    Plan::New { head } | Plan::Download { head } | Plan::Adopt { head } => {
                        let to = all.iter().position(|commit| commit.id == head).unwrap();
                        assert!(at.is_none_or(|at| to > at), "went back from {at:?} to {to} in {order:?}");
                        at = Some(to);
                    }
                    Plan::InStep => {}
                    other => panic!("{other:?} in {order:?} with {} arrived", arrived.len()),
                }
            }
            assert_eq!(at, Some(all.len() - 1), "{order:?}");
        });
        assert_eq!(orders, 120);
    }
}
