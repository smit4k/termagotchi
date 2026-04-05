use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEventKind};

/// Represents a user command
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Feed,
    Play,
    Sleep,
    Help,
    Name,
    Quit,
    None,
}

/// Non-blocking input handler that polls for keyboard events
pub struct InputHandler {
    running: Arc<AtomicBool>,
    rx: std::sync::mpsc::Receiver<Command>,
}

impl InputHandler {
    pub fn new() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let running = Arc::new(AtomicBool::new(true));
        let running_clone = running.clone();

        thread::spawn(move || {
            if let Err(e) = crossterm::terminal::enable_raw_mode() {
                eprintln!("Failed to enable raw mode: {}", e);
                return;
            }

            while running_clone.load(Ordering::Relaxed) {
                if event::poll(Duration::from_millis(100)).unwrap_or(false) {
                    if let Event::Key(key_event) = event::read().unwrap_or_else(|_| {
                        Event::Key(event::KeyEvent {
                            code: KeyCode::Null,
                            modifiers: event::KeyModifiers::NONE,
                            kind: KeyEventKind::Press,
                            state: event::KeyEventState::NONE,
                        })
                    }) {
                        if key_event.kind != KeyEventKind::Press {
                            continue;
                        }

                        let command = match key_event.code {
                            KeyCode::Char('f') | KeyCode::Char('F') => Command::Feed,
                            KeyCode::Char('p') | KeyCode::Char('P') => Command::Play,
                            KeyCode::Char('s') | KeyCode::Char('S') => Command::Sleep,
                            KeyCode::Char('h') | KeyCode::Char('H') => Command::Help,
                            KeyCode::Char('n') | KeyCode::Char('N') => Command::Name,
                            KeyCode::Char('q') | KeyCode::Char('Q') => Command::Quit,
                            _ => Command::None,
                        };

                        if command != Command::None {
                            if tx.send(command).is_err() {
                                break;
                            }
                        }
                    }
                }
            }

            let _ = crossterm::terminal::disable_raw_mode();
        });

        Self { running, rx }
    }

    /// Poll for a command (non-blocking). Returns Command::None if no input.
    pub fn poll_command(&self) -> Command {
        self.rx.try_recv().unwrap_or(Command::None)
    }

    /// Read a line of text from the user (blocking). Used for name input.
    /// Disables raw mode temporarily, reads, then re-enables.
    #[allow(dead_code)]
    pub fn read_line() -> std::io::Result<String> {
        let _ = crossterm::terminal::disable_raw_mode();
        let mut input = String::new();
        std::io::stdin().read_line(&mut input)?;
        let _ = crossterm::terminal::enable_raw_mode();
        Ok(input.trim().to_string())
    }

    /// Signal the input handler to stop
    pub fn stop(&self) {
        self.running.store(false, Ordering::Relaxed);
    }
}

impl Default for InputHandler {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for InputHandler {
    fn drop(&mut self) {
        self.stop();
    }
}
