//! Command pipeline: every mutation is a Command with apply/undo.
//! The command log is the undo stack and the collaboration transport.

use crate::error::DomainError;
use crate::model::Timeline;
use std::fmt;

/// A reversible mutation. Commands capture the state they need for undo
/// during `apply`, so `undo` is exact.
pub trait Command: fmt::Debug + Send {
    fn apply(&mut self, timeline: &mut Timeline) -> Result<(), DomainError>;
    fn undo(&mut self, timeline: &mut Timeline) -> Result<(), DomainError>;
    fn name(&self) -> &'static str;
}

/// Undo/redo stack over commands.
#[derive(Default)]
pub struct History {
    undo_stack: Vec<Box<dyn Command>>,
    redo_stack: Vec<Box<dyn Command>>,
}

impl History {
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies a command and records it. Clears the redo stack.
    pub fn execute(
        &mut self,
        mut cmd: Box<dyn Command>,
        timeline: &mut Timeline,
    ) -> Result<(), DomainError> {
        cmd.apply(timeline)?;
        self.undo_stack.push(cmd);
        self.redo_stack.clear();
        Ok(())
    }

    /// Undoes the last command, if any.
    pub fn undo(&mut self, timeline: &mut Timeline) -> Option<Result<(), DomainError>> {
        let mut cmd = self.undo_stack.pop()?;
        let result = cmd.undo(timeline);
        self.redo_stack.push(cmd);
        Some(result)
    }

    /// Redoes the last undone command, if any.
    pub fn redo(&mut self, timeline: &mut Timeline) -> Option<Result<(), DomainError>> {
        let mut cmd = self.redo_stack.pop()?;
        let result = cmd.apply(timeline);
        self.undo_stack.push(cmd);
        Some(result)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn len(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn is_empty(&self) -> bool {
        self.undo_stack.is_empty()
    }
}

impl fmt::Debug for History {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "History {{ undo: {}, redo: {} }}", self.undo_stack.len(), self.redo_stack.len())
    }
}
