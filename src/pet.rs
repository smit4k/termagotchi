use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Core stats for the pet. All values range from 0.0 to 100.0
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PetStats {
    pub name: String,
    pub hunger: f64,       // 100 = fully fed, 0 = starving
    pub happiness: f64,    // 100 = ecstatic, 0 = depressed
    pub energy: f64,       // 100 = fully rested, 0 = exhausted
    pub birth_time: DateTime<Utc>,
    pub last_updated: DateTime<Utc>,
}

/// Configuration for stat decay rates (per second)
#[derive(Debug, Clone)]
pub struct DecayRates {
    pub hunger: f64,
    pub happiness: f64,
    pub energy: f64,
}

impl Default for DecayRates {
    fn default() -> Self {
        Self {
            hunger: 0.5,       // loses 0.5 per second
            happiness: 0.3,    // loses 0.3 per second
            energy: 0.2,       // loses 0.2 per second
        }
    }
}

/// Spontaneous idle events the pet might do
#[derive(Debug, Clone)]
pub struct IdleEvent {
    pub message: String,
    pub duration_ticks: u64,
}

impl IdleEvent {
    pub fn random() -> Self {
        let events: &[&str] = &[
            "*stretches*", "*yawns*", "*looks at you*", "*chases tail*",
            "*purrs softly*", "*tilts head*", "*wags tail*", "*scratches ear*",
            "*rolls over*", "*sniffs the air*",
        ];
        let msg = events[fastrand::usize(..events.len())];
        Self {
            message: msg.to_string(),
            duration_ticks: fastrand::u64(6..=12),
        }
    }
}

impl PetStats {
    /// Create a new pet with full stats
    pub fn new(name: impl Into<String>) -> Self {
        let now = Utc::now();
        Self {
            name: name.into(),
            hunger: 100.0,
            happiness: 100.0,
            energy: 100.0,
            birth_time: now,
            last_updated: now,
        }
    }

    /// Clamp all stats to the 0.0–100.0 range
    pub fn clamp(&mut self) {
        self.hunger = self.hunger.clamp(0.0, 100.0);
        self.happiness = self.happiness.clamp(0.0, 100.0);
        self.energy = self.energy.clamp(0.0, 100.0);
    }

    /// Apply decay based on elapsed seconds since last update.
    /// Includes stat interdependency: low stats affect other decay rates.
    pub fn decay(&mut self, rates: &DecayRates) {
        let now = Utc::now();
        let elapsed = (now - self.last_updated).num_seconds() as f64;
        if elapsed <= 0.0 {
            return;
        }

        // Stat interdependency modifiers
        // Low hunger → happiness decays faster (hungry pet is unhappy)
        let happiness_hunger_mod = if self.hunger < 30.0 { 1.8 } else { 1.0 };
        // Low energy → happiness decays slower (sleepy pet doesn't care as much)
        let happiness_energy_mod = if self.energy < 20.0 { 0.7 } else { 1.0 };
        // High hunger + high happiness → energy decays slower (well-fed happy pet rests well)
        let energy_rest_mod = if self.hunger > 70.0 && self.happiness > 70.0 { 0.7 } else { 1.0 };
        // Very low hunger → hunger decays faster (starvation spiral)
        let hunger_starvation_mod = if self.hunger < 15.0 { 1.5 } else { 1.0 };

        self.hunger -= rates.hunger * elapsed * hunger_starvation_mod;
        self.happiness -= rates.happiness * elapsed * happiness_hunger_mod * happiness_energy_mod;
        self.energy -= rates.energy * elapsed * energy_rest_mod;

        self.clamp();
        self.last_updated = now;
    }

    /// Feed the pet (increases hunger, small happiness boost)
    pub fn feed(&mut self) {
        self.hunger += 20.0;
        self.happiness += 5.0;
        self.clamp();
        self.last_updated = Utc::now();
    }

    /// Play with the pet (increases happiness, costs energy and hunger)
    pub fn play(&mut self) {
        self.happiness += 15.0;
        self.energy -= 10.0;
        self.hunger -= 8.0;
        self.clamp();
        self.last_updated = Utc::now();
    }

    /// Put the pet to sleep (recovers energy)
    pub fn sleep(&mut self) {
        self.energy += 30.0;
        self.clamp();
        self.last_updated = Utc::now();
    }

    /// Check if the pet is dead (all stats at 0)
    pub fn is_dead(&self) -> bool {
        self.hunger <= 0.0 && self.happiness <= 0.0 && self.energy <= 0.0
    }

    /// Check if any stat is critically low (warning threshold)
    pub fn is_warning(&self) -> bool {
        self.hunger <= 20.0 || self.happiness <= 20.0 || self.energy <= 20.0
    }

    /// Get the lowest stat value for warning display
    pub fn lowest_stat(&self) -> (&'static str, f64) {
        let stats = [
            ("Hunger", self.hunger),
            ("Happy", self.happiness),
            ("Energy", self.energy),
        ];
        stats.iter().min_by(|a, b| a.1.partial_cmp(&b.1).unwrap()).map(|s| (s.0, s.1)).unwrap()
    }

    /// Calculate the pet's age as a human-readable string
    pub fn age_string(&self) -> String {
        let now = Utc::now();
        let duration = now - self.birth_time;
        let total_seconds = duration.num_seconds();

        let days = total_seconds / 86400;
        let hours = (total_seconds % 86400) / 3600;
        let minutes = (total_seconds % 3600) / 60;

        if days > 0 {
            format!("{}d {}h", days, hours)
        } else if hours > 0 {
            format!("{}h {}m", hours, minutes)
        } else {
            format!("{}m", minutes.max(0))
        }
    }

    /// Check if enough time has passed to potentially trigger an idle event
    pub fn maybe_idle_event(_rng_seed: u64) -> Option<IdleEvent> {
        // ~15% chance per tick
        if fastrand::f64() < 0.15 {
            Some(IdleEvent::random())
        } else {
            None
        }
    }
}

impl Default for PetStats {
    fn default() -> Self {
        Self::new("Whiskers")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clamp() {
        let mut stats = PetStats::new("Test");
        stats.hunger = 150.0;
        stats.happiness = -10.0;
        stats.clamp();
        assert_eq!(stats.hunger, 100.0);
        assert_eq!(stats.happiness, 0.0);
    }

    #[test]
    fn test_is_dead() {
        let mut stats = PetStats::new("Test");
        assert!(!stats.is_dead());
        stats.hunger = 0.0;
        stats.happiness = 0.0;
        stats.energy = 0.0;
        assert!(stats.is_dead());
    }

    #[test]
    fn test_feed() {
        let mut stats = PetStats::new("Test");
        stats.hunger = 50.0;
        stats.feed();
        assert_eq!(stats.hunger, 70.0);
    }

    #[test]
    fn test_age_string() {
        let stats = PetStats::new("Test");
        let age = stats.age_string();
        assert!(age.contains("m") || age.contains("h") || age.contains("d"));
    }

    #[test]
    fn test_warning_threshold() {
        let mut stats = PetStats::new("Test");
        assert!(!stats.is_warning());
        stats.hunger = 15.0;
        assert!(stats.is_warning());
    }

    #[test]
    fn test_lowest_stat() {
        let mut stats = PetStats::new("Test");
        stats.hunger = 30.0;
        let (name, val) = stats.lowest_stat();
        assert_eq!(name, "Hunger");
        assert_eq!(val, 30.0);
    }
}
