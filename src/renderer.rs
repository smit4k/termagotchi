use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;

use crossterm::{
    cursor,
    execute,
    style::{Color, Print, ResetColor, SetForegroundColor},
    terminal::{Clear, ClearType},
};
use tapf::AnimationFile;

use crate::pet::PetStats;
use crate::state::PetState;

/// Configuration for the renderer
pub struct RendererConfig {
    pub animation_dir: PathBuf,
}

impl Default for RendererConfig {
    fn default() -> Self {
        Self {
            animation_dir: PathBuf::from("animations"),
        }
    }
}

/// Dialogue with fade state
struct Dialogue {
    message: String,
    ticks_remaining: u64,
    total_ticks: u64,
}

impl Dialogue {
    fn new(msg: &str, total_ticks: u64) -> Self {
        Self {
            message: msg.to_string(),
            ticks_remaining: total_ticks,
            total_ticks,
        }
    }

    /// 0.0 = fully faded out, 1.0 = fully visible
    fn fade_factor(&self) -> f64 {
        let fade_duration = 4u64; // first/last 4 ticks are fade in/out
        if self.total_ticks <= fade_duration * 2 {
            return 1.0;
        }
        if self.ticks_remaining > self.total_ticks - fade_duration {
            // Fade in
            let progress = (self.total_ticks - self.ticks_remaining) as f64 / fade_duration as f64;
            progress.clamp(0.0, 1.0)
        } else if self.ticks_remaining <= fade_duration {
            // Fade out
            self.ticks_remaining as f64 / fade_duration as f64
        } else {
            1.0
        }
    }

    fn tick(&mut self) {
        if self.ticks_remaining > 0 {
            self.ticks_remaining -= 1;
        }
    }

    fn is_done(&self) -> bool {
        self.ticks_remaining == 0
    }
}

/// Holds loaded animations and manages rendering
pub struct Renderer {
    animations: HashMap<String, AnimationFile>,
    config: RendererConfig,
    dialogue: Option<Dialogue>,
    /// Whether the help screen is currently visible
    pub show_help: bool,
    /// Whether the terminal is too small — show a warning
    min_size_warning: bool,
}

impl Renderer {
    pub fn new(config: RendererConfig) -> Self {
        Self {
            animations: HashMap::new(),
            config,
            dialogue: None,
            show_help: false,
            min_size_warning: false,
        }
    }

    /// Set a dialogue message to display (~3 seconds with fade)
    pub fn set_dialogue(&mut self, msg: &str) {
        self.dialogue = Some(Dialogue::new(msg, 20));
    }

    /// Set a persistent dialogue (until cleared)
    pub fn set_persistent_dialogue(&mut self, msg: &str) {
        self.dialogue = Some(Dialogue {
            message: msg.to_string(),
            ticks_remaining: u64::MAX,
            total_ticks: u64::MAX,
        });
    }

    /// Clear a persistent dialogue
    pub fn clear_dialogue(&mut self) {
        self.dialogue = None;
    }

    /// Tick down the dialogue timer
    pub fn tick_dialogue(&mut self) {
        if let Some(ref mut d) = self.dialogue {
            d.tick();
            if d.is_done() {
                self.dialogue = None;
            }
        }
    }

    /// Check if a dialogue is currently showing
    pub fn has_dialogue(&self) -> bool {
        self.dialogue.is_some()
    }

    /// Load an animation by state name. Caches loaded animations.
    fn get_or_load_animation(&mut self, state: PetState) -> Option<&AnimationFile> {
        let name = state.animation_name().to_string();

        if !self.animations.contains_key(&name) {
            let path = self.config.animation_dir.join(format!("{}.toml", name));
            match AnimationFile::load(&path) {
                Ok(anim) => {
                    self.animations.insert(name.clone(), anim);
                }
                Err(e) => {
                    eprintln!("Failed to load animation '{}': {}", name, e);
                    return None;
                }
            }
        }

        self.animations.get(&name)
    }

    /// Render the full screen
    pub fn render(
        &mut self,
        state: PetState,
        stats: &PetStats,
        frame_tick: u64,
        idle_message: Option<String>,
        cols: u16,
        rows: u16,
    ) -> std::io::Result<()> {
        // Check minimum terminal size
        if cols < 60 || rows < 18 {
            self.min_size_warning = true;
            return self.render_min_size_warning(cols, rows);
        }
        self.min_size_warning = false;

        // Help screen
        if self.show_help {
            return self.render_help(cols, rows);
        }

        // Clear screen
        execute!(std::io::stdout(), Clear(ClearType::All))?;

        // Status bar (rows 1-4)
        draw_status_lines(state, stats)?;

        // Pet sprite (starts row 6, horizontally centered)
        let sprite_start_row = 6;

        let sprite = if let Some(anim) = self.get_or_load_animation(state) {
            Self::get_frame_static(anim, frame_tick)
        } else {
            self.fallback_sprite(state)
        };

        let sprite_lines: Vec<&str> = sprite.lines().collect();
        let sprite_width = sprite_lines.iter().map(|l| l.len()).max().unwrap_or(0) as u16;
        let sprite_col = ((cols - sprite_width) / 2).max(1);

        for (i, line) in sprite_lines.iter().enumerate() {
            execute!(
                std::io::stdout(),
                cursor::MoveTo(sprite_col, sprite_start_row + i as u16),
                Print(*line),
            )?;
        }

        let sprite_height = sprite_lines.len() as u16;

        // Idle event message (shown between sprite and dialogue)
        let mut next_row = sprite_start_row + sprite_height + 1;
        if let Some(ref msg) = idle_message {
            execute!(
                std::io::stdout(),
                cursor::MoveTo(sprite_col, next_row),
                SetForegroundColor(Color::DarkGrey),
                Print(msg),
                ResetColor,
            )?;
            next_row += 1;
        }

        // Dialogue box
        if let Some(ref dialogue) = self.dialogue {
            draw_dialogue_box(&dialogue.message, next_row, cols, dialogue.fade_factor())?;
        }

        // Controls at bottom
        draw_controls(rows)?;

        std::io::stdout().flush().ok();
        Ok(())
    }

    /// Get the current frame string from an animation, respecting its FPS
    fn get_frame_static(anim: &AnimationFile, frame_tick: u64) -> String {
        let frame_count = anim.frame_count();
        if frame_count == 0 {
            return Self::fallback_sprite_static(PetState::Idle);
        }

        // Use the animation's configured FPS
        let fps = anim.animation.fps.max(1);
        let ticks_per_frame = (fps as u64).max(1);
        let effective_tick = frame_tick / ticks_per_frame;

        let frame_index = if anim.should_loop() {
            (effective_tick as usize) % frame_count
        } else {
            (effective_tick as usize).min(frame_count - 1)
        };

        anim.animation.frames[frame_index].data.trim().to_string()
    }

    /// Fallback sprite when animation files are missing
    fn fallback_sprite(&self, state: PetState) -> String {
        Self::fallback_sprite_static(state)
    }

    fn fallback_sprite_static(state: PetState) -> String {
        match state {
            PetState::Idle => "    /\\_/\\\n   ( o.o )\n    > ^ <\n   /|   |\\\n  (_|   |_)",
            PetState::Eating => "    /\\_/\\\n   ( O.O )\n    > ^ < ~~~\n   /|   |\\\n  (_|   |_)",
            PetState::Sleeping => "    /\\_/\\\n   ( -.- )\n    > ~ <    Zzz\n   /|   |\\\n  (_|   |_)",
            PetState::Playing => "    /\\_/\\  ~\n   ( ^.^ )\n    > ^ <\n   /|   |\\\n  (_|   |_)",
            PetState::Sad => "    /\\_/\\\n   ( x.x )\n    > ~ <\n   /|   |\\\n  (_|   |_)",
            PetState::Dead => "    /\\_/\\\n   ( X.X )\n    > ~ <\n   /|   |\\\n  (_|   |_)\n   R.I.P.",
        }
        .to_string()
    }

    /// Render a help screen overlay
    fn render_help(&mut self, cols: u16, rows: u16) -> std::io::Result<()> {
        execute!(std::io::stdout(), Clear(ClearType::All))?;

        let help_text = [
            "═══════════════════════════════════════",
            "          🐾 TERMAGOTCHI HELP 🐾       ",
            "═══════════════════════════════════════",
            "",
            "  COMMANDS:",
            "    [f] Feed     — +Hunger, +Happiness",
            "    [p] Play     — +Happiness, -Energy, -Hunger",
            "    [s] Sleep    — +Energy",
            "    [h] Help     — Toggle this screen",
            "    [n] Name     — Rename your pet",
            "    [q] Quit     — Save and exit",
            "",
            "  STATS:",
            "    Hunger    — Decays over time. At 0, pet starves.",
            "    Happiness — Decays over time. Low → Sad state.",
            "    Energy    — Decays over time. At 0, pet sleeps.",
            "",
            "  DEATH:",
            "    If all stats hit 0, your pet passes away.",
            "    Neglected pets decay faster (starvation spiral).",
            "    Well-fed, happy pets recover energy faster.",
            "",
            "  TIPS:",
            "    • Keep Hunger above 30 to avoid Sad state",
            "    • Sleep recovers Energy but takes time",
            "    • Playing costs Energy but boosts Happiness",
            "    • Your pet lives on even when you're away!",
            "",
            "  Press [h] to close this screen.",
        ];

        let start_row = (rows as usize / 2).saturating_sub(help_text.len() / 2);
        for (i, line) in help_text.iter().enumerate() {
            let col = ((cols as usize).saturating_sub(45)) as u16;
            execute!(
                std::io::stdout(),
                cursor::MoveTo(col, (start_row + i) as u16),
                Print(line),
            )?;
        }

        std::io::stdout().flush().ok();
        Ok(())
    }

    /// Render a warning when terminal is too small
    fn render_min_size_warning(&self, cols: u16, rows: u16) -> std::io::Result<()> {
        execute!(std::io::stdout(), Clear(ClearType::All))?;
        let msg = format!(
            "Terminal too small! Need at least 60x18.\nCurrent: {}x{}. Resize and try again.",
            cols, rows
        );
        execute!(
            std::io::stdout(),
            cursor::MoveTo(1, 1),
            SetForegroundColor(Color::Yellow),
            Print(&msg),
            ResetColor,
        )?;
        std::io::stdout().flush().ok();
        Ok(())
    }
}

// ─────────────────────────────────────────────
// Drawing helpers
// ─────────────────────────────────────────────

/// Draw status lines: name, age, state, and stat bars
fn draw_status_lines(state: PetState, stats: &PetStats) -> std::io::Result<()> {
    // Row 1: pet name + age
    let name_line = format!("  🐾 {}  |  Age: {}", stats.name, stats.age_string());
    // Row 2: state
    let state_line = format!("  State: {:?}", state);
    // Row 3-5: stat bars
    let hunger_bar = stat_bar_colored("Hunger", stats.hunger);
    let happy_bar = stat_bar_colored("Happy ", stats.happiness);
    let energy_bar = stat_bar_colored("Energy", stats.energy);

    execute!(
        std::io::stdout(),
        cursor::MoveTo(1, 1),
        SetForegroundColor(Color::Magenta),
        Print(&name_line),
        ResetColor,
        cursor::MoveTo(1, 2),
        SetForegroundColor(Color::Cyan),
        Print(&state_line),
        ResetColor,
        cursor::MoveTo(1, 3),
        Print(&hunger_bar),
        ResetColor,
        cursor::MoveTo(1, 4),
        Print(&happy_bar),
        ResetColor,
        cursor::MoveTo(1, 5),
        Print(&energy_bar),
        ResetColor,
    )?;

    // Warning indicator if any stat is critical
    if stats.is_warning() {
        let (name, val) = stats.lowest_stat();
        let warning = format!("  ⚠  {} is critically low: {:.0}!", name, val);
        execute!(
            std::io::stdout(),
            cursor::MoveTo(1, 6),
            SetForegroundColor(Color::Red),
            Print(&warning),
            ResetColor,
        )?;
    }

    Ok(())
}

/// Draw a dialogue box with fade support
fn draw_dialogue_box(msg: &str, start_row: u16, cols: u16, fade: f64) -> std::io::Result<()> {
    let inner_width = (cols as usize).min(50).max(msg.len() + 4);
    let border: String = "─".repeat(inner_width);
    let padded_msg = format!(" {} ", msg);

    // Apply fade: adjust brightness via color choice
    let border_color = if fade > 0.8 {
        Color::Yellow
    } else if fade > 0.4 {
        Color::DarkYellow
    } else {
        Color::Grey
    };

    execute!(
        std::io::stdout(),
        cursor::MoveTo(1, start_row),
        SetForegroundColor(border_color),
        Print(format!("┌{}┐", border)),
        cursor::MoveTo(1, start_row + 1),
        Print(format!("│{:<width$}│", padded_msg, width = inner_width)),
        cursor::MoveTo(1, start_row + 2),
        Print(format!("└{}┘", border)),
        ResetColor,
    )?;

    Ok(())
}

/// Draw controls at the bottom
fn draw_controls(rows: u16) -> std::io::Result<()> {
    execute!(
        std::io::stdout(),
        cursor::MoveTo(1, rows.saturating_sub(1)),
        SetForegroundColor(Color::DarkGrey),
        Print("  [f] Feed  [p] Play  [s] Sleep  [h] Help  [n] Name  [q] Quit"),
        ResetColor,
    )?;
    Ok(())
}

/// Draw a colored stat bar using partial-block characters for smoothness
fn stat_bar_colored(label: &str, value: f64) -> crossterm::style::StyledContent<String> {
    use crossterm::style::Stylize;

    let filled = (value / 10.0).round() as usize;
    let empty = 10 - filled;

    let color = if value > 60.0 {
        Color::Green
    } else if value > 30.0 {
        Color::Yellow
    } else {
        Color::Red
    };

    let bar: String = std::iter::once('█')
        .cycle()
        .take(filled)
        .chain(std::iter::once('░').cycle().take(empty))
        .take(10)
        .collect();

    let output = format!("{}: [{}] {:>5.1}", label, bar, value);
    output.with(color)
}
