# Future Features

Planned and proposed features for Termagotchi, organized by complexity and implementation approach.

---

## 🔥 High Priority / Low Effort

### 1. Smooth Stat Bar Animations with Partial-Block Characters
**Current**: Stat bars use 10-segment `█`/`░` blocks that jump in 10% increments.  
**Goal**: Use Unicode partial-block characters (`▏▎▍▌▋▊▉█`) for 80-level resolution (1/10th per character), making decay appear smooth and continuous.

**How**: Replace the `stat_bar_colored` function in `renderer.rs`:
- Instead of `filled = value / 10`, use `full_blocks = (value / 10).floor()` and `partial_index = ((value / 10.0).fract() * 8).round()`
- Map partial_index to `[' ', '▏', '▎', '▍', '▌', '▋', '▊', '▉', '█']`
- Build bar as: `full_blocks × '█' + partial_char + remaining × '░'`

### 2. Day/Night Cycle
**Current**: No awareness of real-world time.  
**Goal**: Pet behavior and visual theme shift based on time of day — more sleepy at night, more energetic during daytime.

**How**:
- Add `is_nighttime()` helper in `pet.rs` using `chrono::Local` (e.g., 10 PM – 6 AM = night)
- During night: energy decay rate reduced by 50%, pet more likely to enter Sleeping state
- During day: happiness decay slightly faster (pet wants to play), energy recovers slower
- Background color shift: use `SetBackgroundColor(Color::DarkGrey)` at night, normal during day
- Display a sun/moon indicator: `🌙` or `☀️` next to the state name

### 3. Achievement / Milestone System
**Current**: No progress tracking.  
**Goal**: Reward the user for keeping their pet alive and happy. Track milestones like "First Feed", "Survived 1 Hour", "Perfect Stats", "Played 50 Times".

**How**:
- Add `struct Achievements { times_fed: u32, times_played: u32, total_playtime_seconds: u64, longest_session_seconds: u64, badges: Vec<String> }` to `PetStats`
- Serialize in `pet_save.json`
- On achievement unlock, trigger a dialogue: `"🏆 Achievement unlocked: First Steps!"`
- Add `/achievements` command (or `a` key) to list earned badges

### 4. Revival Mechanic
**Current**: Death is permanent — game effectively ends.  
**Goal**: Give the user a second chance with meaningful consequences.

**How**:
- On death, show persistent dialogue: `"💀 Your pet has passed away. Press [r] to revive (once per session), or [q] to quit."`
- Add `Command::Revive` to input handler
- Revive sets all stats to 30.0, increments a `revival_count` field
- Each revival costs more: first = 30 stats, second = 20, etc.
- After 3 revivals, death is permanent
- Track revival count in `PetStats` and save file

---

## 🌟 Medium Priority / Medium Effort

### 5. Custom Animation Packs / Themes
**Current**: Hardcoded cat ASCII art in `animations/*.toml`.  
**Goal**: Let users choose between different pet types (cat, dog, slime, ghost, dragon).

**How**:
- Create subdirectories: `animations/cat/`, `animations/dog/`, `animations/slime/`
- Add `theme: String` field to `PetStats`
- Update `RendererConfig` to include `theme` field
- `[n] Name` could become `[n] Name / [t] Theme` to switch
- Default fallback sprites per theme in `renderer.rs`
- Ship with 3-4 built-in themes, document how to add custom ones

### 6. Help Overlay (Already partially implemented)
**Current**: `[h]` toggles a basic help screen.  
**Goal**: Richer help with visual stat explanations, decay rate chart, and tips.

**How**:
- Add a decay rate table to the help screen: `"Hunger: -0.5/s | Happiness: -0.3/s | Energy: -0.2/s"`
- Show a mini "how states work" diagram
- Add a `"Tips"` section with contextual advice
- Consider making it scrollable if content exceeds screen height

### 7. Sound / Bell Notifications
**Current**: Visual-only feedback.  
**Goal**: Subtle audio cues for critical events using the terminal bell character (`\x07`).

**How**:
- Ring bell (`print!("\x07")`) sparingly for:
  - Pet enters Sad state
  - Any stat drops below 10
  - Pet wakes up from sleep naturally
  - Achievement unlocked
- Make it configurable: add a `bell_enabled: bool` flag
- On Windows, this triggers the default system beep

### 8. Configurable Difficulty
**Current**: Decay rates are hardcoded constants.  
**Goal**: Let users choose Easy / Normal / Hard mode.

**How**:
- Create `config.toml`:
  ```toml
  [difficulty]
  mode = "normal"  # easy | normal | hard
  hunger_decay = 0.5
  happiness_decay = 0.3
  energy_decay = 0.2
  ```
- On first launch, prompt: `"Select difficulty: [e] Easy  [n] Normal  [h] Hard"`
- Save config separately from pet save so it persists across pets
- Load `DecayRates` from config instead of `Default::default()`

---

## 🚀 Ambitious / High Effort

### 9. Multiple Pets
**Current**: Single pet per save.  
**Goal**: Support 2-4 pets that the user can cycle between.

**How**:
- Change save format from single `SaveData` to `Vec<SaveData>`
- Add `←` / `→` commands to cycle between pets
- Each pet has independent state machines, stats, and idle events
- Display current pet index: `"Pet 2/3: Whiskers"`
- Consider a mini "pet selector" UI element
- Complexity: managing multiple state machines, ensuring smooth transitions, handling different themes per pet

### 10. Mini-Games
**Current**: Interactions are single-button actions.  
**Goal**: Add interactive mini-games that boost happiness more than plain "play."

**How**:
- Add a `MiniGameState` enum: `None`, `GuessNumber { target, attempts }`, `RPS { pet_choice }`, etc.
- Press `[g]` to start a game during Idle state
- Games last 3-5 seconds, reward is proportional to performance
- Games cost extra energy (15-20 instead of 10)
- Each game has its own mini-render overlay

### 11. Pet Personality / Traits
**Current**: All pets behave identically.  
**Goal**: Each pet has hidden personality traits that affect behavior.

**How**:
- Add `struct Personality { playfulness: f64, laziness: f64, sociability: f64 }` generated on birth
- Playful pet: happiness decays slower, play gives more boost
- Lazy pet: energy decays slower, sleep recovers more
- Sociable pet: idle events happen more often, more varied dialogue
- Display traits on the help screen or a `[i] Info` command
- Consider visual indicators: `"Whiskers is a Playful and Lazy cat"`

### 12. Event Log / Diary
**Current**: No history of what happened.  
**Goal**: A scrollable log of recent events: `"12:34 - Whiskers ate food (+20 Hunger)"`, `"12:36 - *chases tail*"`.

**How**:
- Add `Vec<LogEntry>` to `PetStats` with max 50 entries (circular buffer)
- `LogEntry { timestamp: DateTime<Utc>, message: String }`
- Press `[l]` to toggle log view
- Log renders as an overlay, scrolling with `↑`/`↓` keys
- Not serialized — log resets on load (or optionally save last 10 entries)

### 13. Network / Multiplayer
**Current**: Fully local.  
**Goal**: Pets can visit each other, play together, or be traded.

**How**:
- Serialize pet to a shareable string (base64-encoded JSON)
- `/export` command prints a code the user can share
- `/import <code>` loads another user's pet as a visitor
- Visitors can play with your pet for bonus happiness
- Requires no server — purely peer-to-peer via copy-paste
- Future: use a simple web API for pet "visiting cards"

### 14. Evolving / Growing Pet
**Current**: Pet sprite never changes.  
**Goal**: Pet evolves through life stages (baby → teen → adult → elder) based on age.

**How**:
- Add `enum LifeStage { Baby, Teen, Adult, Elder }` computed from `birth_time`
- Each stage has its own animation files: `animations/idle_baby.toml`, etc.
- Baby: smaller sprite, stats decay faster (needs more care)
- Adult: balanced stats, full sprite
- Elder: stats decay faster, unique dialogue, slower animations
- Visual evolution gives long-term progression feel

---

## 🛠 Technical Improvements

### 15. Dirty-Rectangle Rendering
**Current**: Full screen clear every frame causes flicker.  
**Goal**: Only redraw changed regions (current animation frame, updated stat bars).

**How**:
- Track which "regions" changed: `enum DirtyRegion { StatusBar, Sprite, Dialogue, Controls }`
- Instead of `Clear(ClearType::All)`, use cursor positioning to overwrite only dirty areas
- Stat bars only redraw when value changes by ≥ 1
- Sprite always redraws (animation), but use double-buffering: render to string first, then diff with previous frame
- Consider using `crossterm::terminal::BeginSynchronizedUpdate` / `EndSynchronizedUpdate` for flicker-free updates

### 16. Terminal Resize Handling
**Current**: Layout breaks on resize until next frame.  
**Goal**: Listen for `Event::Resize` and re-layout immediately.

**How**:
- In the input handler, also poll for `Event::Resize(cols, rows)`
- Send resize events through a separate channel or extend `Command`
- On resize, force a re-render with new dimensions
- Add minimum size enforcement: if too small, show the warning overlay

### 17. Async Runtime (Tokio)
**Current**: Thread-based input + synchronous main loop.  
**Goal**: Migrate to `tokio` for cleaner async/await concurrency.

**How**:
- Replace the input thread with `tokio::select!` + `crossterm::event::EventStream`
- Stat decay becomes `tokio::time::interval`
- Auto-save becomes another timed task
- Enables future features like network multiplayer more easily
- Trade-off: adds Tokio dependency (~500KB binary increase)

### 18. Integration Tests
**Current**: Only unit tests for individual modules.  
**Goal**: End-to-end tests that simulate input and verify output.

**How**:
- Create a `Game` struct that encapsulates the main loop state
- Write tests that:
  - Create a pet, feed it 10 times, verify hunger is high
  - Let stats decay for N seconds, verify state transitions
  - Save, modify timestamp to simulate offline, reload, verify decay
- Mock the renderer to capture output instead of writing to stdout
