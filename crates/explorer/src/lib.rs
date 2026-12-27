#![forbid(unsafe_code)]
//! File Explorer workspace state: multi-tab/split-pane navigation history and validated
//! file operation requests ready for Windows `IFileOperation` execution in Phase 2.

use std::path::{Path, PathBuf};
use thiserror::Error;
use velvet_core::models::FileOpKind;

pub const THIS_PC_PATH: &str = "::ThisPC";

pub fn is_this_pc(path: &Path) -> bool {
    path == Path::new(THIS_PC_PATH)
}

#[derive(Debug, Error)]
pub enum ExplorerError {
    #[error("file operation has no source paths")]
    EmptySources,
    #[error("operation {0:?} requires a destination path")]
    MissingDestination(FileOpKind),
    #[error("tab id {0} not found")]
    TabNotFound(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavigationHistory {
    entries: Vec<PathBuf>,
    index: usize,
}

impl NavigationHistory {
    pub fn new(initial: impl Into<PathBuf>) -> Self {
        Self {
            entries: vec![initial.into()],
            index: 0,
        }
    }

    pub fn current(&self) -> &Path {
        &self.entries[self.index]
    }

    pub fn can_back(&self) -> bool {
        self.index > 0
    }

    pub fn can_forward(&self) -> bool {
        self.index + 1 < self.entries.len()
    }

    pub fn navigate(&mut self, path: impl Into<PathBuf>) {
        let next = path.into();
        if self.current() == next {
            return;
        }
        self.entries.truncate(self.index + 1);
        self.entries.push(next);
        self.index += 1;
    }

    pub fn back(&mut self) -> Option<&Path> {
        if !self.can_back() {
            return None;
        }
        self.index -= 1;
        Some(self.current())
    }

    pub fn forward(&mut self) -> Option<&Path> {
        if !self.can_forward() {
            return None;
        }
        self.index += 1;
        Some(self.current())
    }

    pub fn up(&mut self) -> Option<&Path> {
        if is_this_pc(self.current()) {
            return None;
        }
        let next = match self.current().parent() {
            Some(parent) => parent.to_path_buf(),
            None => PathBuf::from(THIS_PC_PATH),
        };
        self.navigate(next);
        Some(self.current())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabState {
    pub id: u64,
    pub history: NavigationHistory,
    pub show_preview_pane: bool,
}

#[derive(Clone, Debug)]
pub struct ExplorerWorkspace {
    tabs: Vec<TabState>,
    active_tab: u64,
    next_id: u64,
    pub split_pane_enabled: bool,
}

impl ExplorerWorkspace {
    pub fn new(initial_dir: impl Into<PathBuf>) -> Self {
        Self {
            tabs: vec![TabState {
                id: 1,
                history: NavigationHistory::new(initial_dir),
                show_preview_pane: true,
            }],
            active_tab: 1,
            next_id: 2,
            split_pane_enabled: false,
        }
    }

    pub fn tabs(&self) -> &[TabState] {
        &self.tabs
    }

    pub fn active_tab(&self) -> Option<&TabState> {
        self.tabs.iter().find(|t| t.id == self.active_tab)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut TabState> {
        let id = self.active_tab;
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    pub fn open_tab(&mut self, dir: impl Into<PathBuf>) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.tabs.push(TabState {
            id,
            history: NavigationHistory::new(dir),
            show_preview_pane: true,
        });
        self.active_tab = id;
        id
    }

    pub fn close_tab(&mut self, id: u64) -> Result<(), ExplorerError> {
        let Some(pos) = self.tabs.iter().position(|t| t.id == id) else {
            return Err(ExplorerError::TabNotFound(id));
        };
        if self.tabs.len() == 1 {
            return Ok(());
        }
        self.tabs.remove(pos);
        if self.active_tab == id {
            let next_pos = pos.min(self.tabs.len() - 1);
            self.active_tab = self.tabs[next_pos].id;
        }
        Ok(())
    }
}

/// Validated file operation request destined for Windows `IFileOperation`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SafeFileOpRequest {
    pub kind: FileOpKind,
    pub sources: Vec<PathBuf>,
    pub destination: Option<PathBuf>,
}

impl SafeFileOpRequest {
    pub fn validate(
        kind: FileOpKind,
        sources: Vec<PathBuf>,
        destination: Option<PathBuf>,
    ) -> Result<Self, ExplorerError> {
        let clean_sources: Vec<PathBuf> = sources
            .into_iter()
            .filter(|p| !p.as_os_str().is_empty())
            .collect();
        if clean_sources.is_empty() {
            return Err(ExplorerError::EmptySources);
        }
        let needs_dest = matches!(kind, FileOpKind::Copy | FileOpKind::Move | FileOpKind::Rename);
        if needs_dest && destination.as_ref().is_none_or(|d| d.as_os_str().is_empty()) {
            return Err(ExplorerError::MissingDestination(kind));
        }
        Ok(Self {
            kind,
            sources: clean_sources,
            destination,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_history_back_forward_and_branch() {
        let mut h = NavigationHistory::new(r"C:\Users");
        h.navigate(r"C:\Users\Demo");
        h.navigate(r"C:\Users\Demo\Desktop");
        assert!(h.can_back());
        assert_eq!(h.back(), Some(Path::new(r"C:\Users\Demo")));
        assert!(h.can_forward());
        h.navigate(r"C:\Users\Demo\Downloads");
        assert!(!h.can_forward());
        assert_eq!(h.current(), Path::new(r"C:\Users\Demo\Downloads"));

        let mut root_h = NavigationHistory::new(r"C:\");
        assert_eq!(root_h.up(), Some(Path::new(THIS_PC_PATH)));
        assert!(is_this_pc(root_h.current()));
        assert_eq!(root_h.up(), None);
    }

    #[test]
    fn file_op_validation_rejects_empty_inputs() {
        assert!(SafeFileOpRequest::validate(FileOpKind::Trash, vec![], None).is_err());
        assert!(SafeFileOpRequest::validate(FileOpKind::Move, vec![PathBuf::from("a.txt")], None).is_err());
        assert!(
            SafeFileOpRequest::validate(
                FileOpKind::Copy,
                vec![PathBuf::from("a.txt")],
                Some(PathBuf::from("b.txt")),
            )
            .is_ok()
        );
    }
}
