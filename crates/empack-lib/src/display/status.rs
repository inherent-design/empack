//! Status display for user feedback
//!
//! Provides semantic status updates that replace raw println! usage
//! with terminal-capability-aware formatting.

use super::styling::StyleManager;
use crate::terminal::{display_line, display_text};
use std::io::{self, Write};

/// Status display manager for semantic user feedback
pub struct StatusDisplay<'a> {
    styling: &'a StyleManager,
}

impl<'a> StatusDisplay<'a> {
    pub fn labelled(&self, label: &str, name: &str, tone: super::providers::StatusTone) {
        use super::providers::StatusTone;
        let label = match tone {
            StatusTone::Success => self.styling.style_success(label),
            StatusTone::Warning => self.styling.style_warning(label),
            StatusTone::Error => self.styling.style_error(label),
            StatusTone::Muted => self.styling.style_subtle(label),
            StatusTone::Info => self.styling.style_info(label),
        };
        println!("{label} {}", display_line(name));
    }

    pub(crate) fn new(styling: &'a StyleManager) -> Self {
        Self { styling }
    }

    /// Display a working/checking status
    ///
    /// Example: `display.status().checking("tool dependencies")`
    /// Output: `⠋ Checking tool dependencies...`
    pub fn checking(&self, task: &str) {
        let message = format!("Checking {}...", display_line(task));
        eprintln!("{}", self.styling.format_working(&message));
        io::stderr().flush().unwrap_or(());
    }

    /// Display a success status with optional details
    ///
    /// Example: `display.status().success("java", "21.0.1")`
    /// Output: `✓ java: 21.0.1`
    pub fn success(&self, item: &str, details: &str) {
        let message = if details.is_empty() {
            item.to_string()
        } else {
            format!("{}: {}", item, details)
        };
        println!("{}", self.styling.format_success(&message));
    }

    /// Display an error status with details
    ///
    /// Example: `display.status().error("java", "not found")`
    /// Output: `✗ java: not found`
    pub fn error(&self, item: &str, details: &str) {
        let message = if details.is_empty() {
            item.to_string()
        } else {
            format!("{}: {}", item, details)
        };
        eprintln!("{}", self.styling.format_error(&message));
    }

    /// Display a warning status with details
    ///
    /// Example: `display.status().warning("experimental feature enabled")`
    /// Output: `! experimental feature enabled`
    pub fn warning(&self, message: &str) {
        eprintln!("{}", self.styling.format_warning(message));
    }

    /// Display an info status
    ///
    /// Example: `display.status().info("using default configuration")`
    /// Output: `· using default configuration`
    pub fn info(&self, message: &str) {
        println!("{}", self.styling.format_info(message));
    }

    /// Display a simple message without status symbols
    ///
    /// Example: `display.status().message("Empack modpack manager")`
    /// Output: `Empack modpack manager`
    pub fn message(&self, text: &str) {
        println!("{}", display_text(text));
    }

    /// Display an emphasized message
    ///
    /// Example: `display.status().emphasis("Configuration complete")`
    /// Output: `**Configuration complete**` (styled)
    pub fn emphasis(&self, text: &str) {
        println!("{}", self.styling.style_emphasis(text));
    }

    /// Display a subtle/secondary message
    ///
    /// Example: `display.status().subtle("Run 'empack --help' for usage")`
    /// Output: subtle gray styled text
    pub fn subtle(&self, text: &str) {
        println!("{}", self.styling.style_subtle(text));
    }

    /// Display a list of items with bullets
    ///
    /// Example:
    /// ```
    /// # use empack_lib::display::Display;
    /// let display = Display::default();
    /// display.status().list(&[
    ///     "java installed",
    ///     "archive tools available",
    ///     "configuration loaded"
    /// ]);
    /// ```
    pub fn list(&self, items: &[&str]) {
        for item in items {
            println!("  {} {}", self.styling.bullet(), display_line(item));
        }
    }

    /// Display a completion message
    ///
    /// Example: `display.status().complete("Dependencies checked")`
    /// Output: `✓ Dependencies checked`
    pub fn complete(&self, task: &str) {
        println!("{}", self.styling.format_success(task));
    }
}

/// Convenience functions for common status patterns
impl<'a> StatusDisplay<'a> {
    /// Check and report tool availability
    ///
    /// Example: `display.status().tool_check("java", true, "21.0.1")`
    pub fn tool_check(&self, tool: &str, available: bool, version: &str) {
        if available {
            self.success(tool, version);
        } else {
            self.error(tool, "not found");
        }
    }

    /// Display a header for a section of work
    ///
    /// Example: `display.status().section("Checking Dependencies")`
    pub fn section(&self, title: &str) {
        println!();
        println!("{}", self.styling.style_emphasis(title));
    }

    /// Display a step in a multi-step process
    ///
    /// Example: `display.status().step(1, 3, "Loading configuration")`
    /// Output: `[1/3] Loading configuration`
    pub fn step(&self, current: usize, total: usize, description: &str) {
        let prefix = format!("[{}/{}]", current, total);
        println!(
            "{} {}",
            self.styling.style_subtle(&prefix),
            display_text(description)
        );
    }
}
