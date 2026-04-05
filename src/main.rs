mod input;
mod persistence;
mod pet;
mod renderer;
mod state;

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crossterm::{
    cursor,
    execute,
    terminal,
    terminal::{Clear, ClearType, DisableLineWrap, EnableLineWrap},
};

use input::{Command, InputHandler};
use pet::{DecayRates, PetStats};
use renderer::{Renderer, RendererConfig};
use state::{PetState, StateMachine};

const SAVE_FILE: &str = "pet_save.json";
const SAVE_INTERVAL: Duration = Duration::from_secs(10);
const UPDATE_INTERVAL: Duration = Duration::from_millis(1000);
const FRAME_DURATION: Duration = Duration::from_millis(150);

/// Shared flag for graceful shutdown
static RUNNING: AtomicBool = AtomicBool::new(true);

fn main() {
    // Register Ctrl+C handler for graceful shutdown
    ctrlc::set_handler(|| {
        RUNNING.store(false, Ordering::SeqCst);
    })
    .expect("Error setting Ctrl+C handler");

    // Set up terminal
    if let Err(e) = crossterm::terminal::enable_raw_mode() {
        eprintln!("Failed to enable raw mode: {}", e);
        return;
    }
    execute!(std::io::stdout(), DisableLineWrap).ok();

    // Show loading screen
    show_loading_screen();

    // Initialize components
    let decay_rates = DecayRates::default();
    let render_config = RendererConfig::default();
    let mut renderer = Renderer::new(render_config);
    let input_handler = InputHandler::new();

    // Load or create pet state
    let mut had_offline_summary = false;
    let load_result = match persistence::load(SAVE_FILE, &decay_rates) {
        Ok(Some(result)) => {
            if result.offline_summary.is_some() {
                had_offline_summary = true;
                let summary = result.offline_summary.as_ref().unwrap();
                renderer.set_persistent_dialogue(&format!(
                    "Welcome back! You were away for {}. Hunger -{:.0}, Happiness -{:.0}, Energy -{:.0}",
                    summary.duration, summary.hunger_lost, summary.happiness_lost, summary.energy_lost
                ));
            }
            Some(result)
        }
        Ok(None) => None,
        Err(e) => {
            eprintln!("Error loading save file: {}", e);
            None
        }
    };

    let (mut stats, mut state_machine) = if let Some(result) = load_result {
        (result.stats, result.state_machine)
    } else {
        new_pet_flow(&mut renderer)
    };

    // Track timing
    let mut last_update = Instant::now();
    let mut last_save = Instant::now();
    let mut last_frame = Instant::now();
    let mut frame_tick: u64 = 0;

    // Main game loop
    while RUNNING.load(Ordering::SeqCst) {
        // Clear persistent dialogue if it was the offline summary on first interaction
        let cmd = input_handler.poll_command();
        if had_offline_summary && renderer.has_dialogue() && cmd != Command::None {
            renderer.clear_dialogue();
            had_offline_summary = false;
        }

        // --- Handle Input ---
        match cmd {
            Command::Feed => {
                if state_machine.current == PetState::Dead {
                    renderer.set_dialogue("Your pet has already passed away...");
                } else {
                    stats.feed();
                    state_machine.force_transition(PetState::Eating);
                    renderer.set_dialogue(random_dialogue("feed"));
                }
            }
            Command::Play => {
                if state_machine.current == PetState::Dead {
                    renderer.set_dialogue("Your pet has already passed away...");
                } else if stats.energy > 10.0 {
                    stats.play();
                    state_machine.force_transition(PetState::Playing);
                    renderer.set_dialogue(random_dialogue("play"));
                } else {
                    renderer.set_dialogue("Too tired to play...");
                }
            }
            Command::Sleep => {
                if state_machine.current == PetState::Dead {
                    renderer.set_dialogue("Your pet has already passed away...");
                } else {
                    stats.sleep();
                    state_machine.force_transition(PetState::Sleeping);
                    renderer.set_dialogue(random_dialogue("sleep"));
                }
            }
            Command::Help => {
                renderer.show_help = !renderer.show_help;
            }
            Command::Name => {
                if state_machine.current != PetState::Dead {
                    rename_pet_flow(&mut stats, &mut renderer);
                }
            }
            Command::Quit => {
                break;
            }
            Command::None => {}
        }

        // Check running flag
        if !RUNNING.load(Ordering::SeqCst) {
            break;
        }

        // --- Update Stats (every UPDATE_INTERVAL) ---
        if last_update.elapsed() >= UPDATE_INTERVAL {
            if state_machine.current != PetState::Dead {
                stats.decay(&decay_rates);
                state_machine.update(&stats);
            }
            last_update = Instant::now();
        }

        // --- Auto-Save (every SAVE_INTERVAL) ---
        if last_save.elapsed() >= SAVE_INTERVAL {
            if let Err(e) = persistence::save(SAVE_FILE, &stats, &state_machine) {
                eprintln!("Failed to auto-save: {}", e);
            }
            last_save = Instant::now();
        }

        // --- Idle event ticks ---
        let current_state = state_machine.current;
        let idle_message = state_machine.tick_idle_events();

        // --- Render (every FRAME_DURATION) ---
        if last_frame.elapsed() >= FRAME_DURATION {
            renderer.tick_dialogue();
            let (cols, rows) = terminal::size().unwrap_or((80, 24));
            if let Err(e) = renderer.render(
                current_state,
                &stats,
                frame_tick,
                idle_message,
                cols,
                rows,
            ) {
                eprintln!("Render error: {}", e);
                break;
            }
            frame_tick += 1;
            last_frame = Instant::now();
        }

        std::thread::sleep(Duration::from_millis(50));
    }

    // --- Cleanup ---
    if let Err(e) = persistence::save(SAVE_FILE, &stats, &state_machine) {
        eprintln!("Failed to save on exit: {}", e);
    }

    execute!(std::io::stdout(), EnableLineWrap).ok();
    let _ = crossterm::terminal::disable_raw_mode();
    clear_screen();
    println!("Thanks for playing! {} has been saved. Goodbye!", stats.name);
}

// ─────────────────────────────────────────────
// Flows
// ─────────────────────────────────────────────

/// Prompt the user for a name when creating a new pet
fn new_pet_flow(renderer: &mut Renderer) -> (PetStats, StateMachine) {
    clear_screen();
    print!("\n\n  What would you like to name your pet?\n  > ");
    let _ = std::io::stdout().flush();

    let _ = crossterm::terminal::disable_raw_mode();
    let mut name = String::new();
    let _ = std::io::stdin().read_line(&mut name);
    let _ = crossterm::terminal::enable_raw_mode();

    let name = name.trim();
    let name = if name.is_empty() { "Whiskers" } else { name };

    let stats = PetStats::new(name);
    let state_machine = StateMachine::new(PetState::Idle);

    renderer.set_dialogue(&format!("Hello, {}! Nice to meet you!", name));

    (stats, state_machine)
}

/// Rename the pet
fn rename_pet_flow(stats: &mut PetStats, renderer: &mut Renderer) {
    clear_screen();
    print!("\n\n  Current name: {}\n  New name (or Enter to keep): > ", stats.name);
    let _ = std::io::stdout().flush();

    let _ = crossterm::terminal::disable_raw_mode();
    let mut name = String::new();
    let _ = std::io::stdin().read_line(&mut name);
    let _ = crossterm::terminal::enable_raw_mode();

    let name = name.trim();
    if !name.is_empty() {
        stats.name = name.to_string();
        renderer.set_dialogue(&format!("From now on, I'm {}!", name));
    } else {
        renderer.set_dialogue(&format!("{} it is then!", stats.name));
    }
}

// ─────────────────────────────────────────────
// Dialogue variety
// ─────────────────────────────────────────────

fn random_dialogue(action: &str) -> &'static str {
    match action {
        "feed" => {
            let msgs = [
                "Yum! *nom nom nom*",
                "Delicious! More please!",
                "*happy munch*",
                "My favorite! *wags tail*",
                "*eats eagerly*",
                "Num num num~!",
            ];
            msgs[fastrand::usize(..msgs.len())]
        }
        "play" => {
            let msgs = [
                "Woosh! So fun!",
                "Wheee! Again again!",
                "*chases tail excitedly*",
                "Best day ever!",
                "*does a happy zoom*",
                "Catch me if you can!",
            ];
            msgs[fastrand::usize(..msgs.len())]
        }
        "sleep" => {
            let msgs = [
                "Good night... Zzz",
                "*yawns* So sleepy...",
                "Just 5 more minutes...",
                "*curls up and snores*",
                "Dreaming of treats...",
                "Zzz... zzz...",
            ];
            msgs[fastrand::usize(..msgs.len())]
        }
        _ => "...",
    }
}

// ─────────────────────────────────────────────
// Utilities
// ─────────────────────────────────────────────

fn clear_screen() {
    let _ = execute!(std::io::stdout(), Clear(ClearType::All), cursor::MoveTo(1, 1));
    let _ = std::io::stdout().flush();
}

fn show_loading_screen() {
    clear_screen();
    print!(
        "\n\n\n\n             ╔══════════════════════════╗\n             ║    🐾  TERMAGOTCHI  🐾    ║\n             ║        Loading...          ║\n             ╚══════════════════════════╝"
    );
    let _ = std::io::stdout().flush();
    std::thread::sleep(Duration::from_millis(400));
}
