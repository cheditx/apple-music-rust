//! Reads the covers of the local songs after the library is shown, a few seconds
//! at a time, showing them as they come.

use crate::{App, Message, Task};

impl App {
    /// The next part of the reading, when the library changed and none is running.
    pub(crate) fn read_covers(&mut self) -> Option<Task<Message>> {
        if !self.covers_wanted || self.covers_reading {
            return None;
        }
        self.covers_wanted = false;
        self.covers_reading = true;
        let catalog = self.services.catalog.clone_refs();
        Some(Task::perform(
            async move { catalog.read_new_covers().await.unwrap_or(false) },
            Message::CoversRead,
        ))
    }

    pub(crate) fn covers_read(&mut self, any: bool) -> Task<Message> {
        self.covers_reading = false;
        // Loading the library again shows them, and asks for the next part.
        if any {
            Task::done(Message::RefreshLibrary)
        } else {
            Task::none()
        }
    }
}
