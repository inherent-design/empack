//! Display provider traits for dependency injection.

/// Provider trait for all user-facing communication
///
/// This trait abstracts all display operations, enabling dependency injection
/// and comprehensive testing of business logic without side effects.
pub trait DisplayProvider {
    /// Display status messages with semantic meaning
    fn status(&self) -> Box<dyn StatusProvider>;

    /// Display progress for long-running operations  
    fn progress(&self) -> Box<dyn ProgressProvider>;

    /// Display structured output (tables, lists)
    fn table(&self) -> Box<dyn StructuredProvider>;
}

/// Semantic styling for a textual status label; color is never the only state indicator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    Success,
    Warning,
    Error,
    Muted,
    Info,
}

/// Provider trait for status updates and user feedback
pub trait StatusProvider {
    /// Show a status label and human name without a symbol or an added colon.
    fn labelled(&self, label: &str, name: &str, _tone: StatusTone) {
        self.message(&format!(
            "{} {}",
            crate::terminal::display_line(label),
            crate::terminal::display_line(name)
        ));
    }

    /// Display a working/checking status
    fn checking(&self, task: &str);

    /// Display a success status with optional details
    fn success(&self, item: &str, details: &str);

    /// Display an error status with details
    fn error(&self, item: &str, details: &str);

    /// Display a warning status with details
    fn warning(&self, message: &str);

    /// Display an info status
    fn info(&self, message: &str);

    /// Display a simple message without status symbols
    fn message(&self, text: &str);

    /// Display an emphasized message
    fn emphasis(&self, text: &str);

    /// Display a subtle/secondary message
    fn subtle(&self, text: &str);

    /// Display a list of items with bullets
    fn list(&self, items: &[&str]);

    /// Display a completion message
    fn complete(&self, task: &str);

    /// Check and report tool availability
    fn tool_check(&self, tool: &str, available: bool, version: &str);

    /// Display a header for a section of work
    fn section(&self, title: &str);

    /// Display a step in a multi-step process
    fn step(&self, current: usize, total: usize, description: &str);
}

/// Provider trait for progress tracking
pub trait ProgressProvider {
    /// A provisional progress message on stderr, including redirected output.
    fn message(&self, message: &str);

    /// Create a progress bar for operations with known total
    fn bar(&self, total: u64) -> Box<dyn ProgressTracker>;

    /// Create a spinner for operations with unknown duration
    fn spinner(&self, message: &str) -> Box<dyn ProgressTracker>;

    /// Create a multi-progress manager for parallel operations
    fn multi(&self) -> Box<dyn MultiProgressProvider>;
}

/// Individual progress tracker interface
pub trait ProgressTracker {
    /// Set the current position
    fn set_position(&self, pos: u64);

    /// Increment position by 1
    fn inc(&self);

    /// Increment position by n
    fn inc_by(&self, n: u64);

    /// Update the message
    fn set_message(&self, message: &str);

    /// Update message with current item info
    fn tick(&self, item: &str);

    /// Finish with success message
    fn finish(&self, message: &str);

    /// Abandon with error message
    fn abandon(&self, message: &str);

    /// Finish and clear the progress bar
    fn finish_clear(&self);
}

/// Multi-progress manager interface
pub trait MultiProgressProvider {
    /// Add a progress bar to the multi-progress
    fn add_bar(&self, total: u64, message: &str) -> Box<dyn ProgressTracker>;

    /// Add a spinner to the multi-progress
    fn add_spinner(&self, message: &str) -> Box<dyn ProgressTracker>;

    /// Clear all progress bars
    fn clear(&self);
}

/// Provider trait for structured output
pub trait StructuredProvider {
    /// Display data in a table format
    fn table(&self, headers: &[&str], rows: &[Vec<&str>]);

    /// Display a simple list
    fn list(&self, items: &[&str]);

    /// Display key-value pairs
    fn properties(&self, pairs: &[(&str, &str)]);
}
