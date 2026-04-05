use std::path::PathBuf;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::pet::{DecayRates, PetStats};
use crate::state::{PetState, StateMachine};

/// The complete saveable state of the pet
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveData {
    pub stats: PetStats,
    pub state_machine: StateMachine,
}

impl SaveData {
    pub fn from_pet(stats: &PetStats, state_machine: &StateMachine) -> Self {
        Self {
            stats: stats.clone(),
            state_machine: state_machine.clone(),
        }
    }
}

/// Summary of what happened while the user was away
pub struct OfflineSummary {
    pub duration: String,
    pub hunger_lost: f64,
    pub happiness_lost: f64,
    pub energy_lost: f64,
}

/// Save the pet's state to a JSON file with a backup of the previous save
pub fn save(path: impl Into<PathBuf>, stats: &PetStats, state_machine: &StateMachine) -> std::io::Result<()> {
    let path: PathBuf = path.into();
    let backup_path = path.with_extension("json.bak");

    // If the current save file exists, copy it to backup first
    if path.exists() {
        let _ = std::fs::copy(&path, &backup_path);
    }

    let data = SaveData::from_pet(stats, state_machine);
    let json = serde_json::to_string_pretty(&data)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    std::fs::write(&path, json)
}

/// Result of loading: the pet state plus an optional offline summary
pub struct LoadResult {
    pub stats: PetStats,
    pub state_machine: StateMachine,
    pub offline_summary: Option<OfflineSummary>,
}

/// Load the pet's state from a JSON file.
/// If the file doesn't exist, returns None.
/// Applies offline decay and returns a summary if time passed.
pub fn load(path: impl Into<PathBuf>, decay_rates: &DecayRates) -> std::io::Result<Option<LoadResult>> {
    let path: PathBuf = path.into();
    if !path.exists() {
        // Try backup as fallback
        let backup = path.with_extension("json.bak");
        if backup.exists() {
            return load_from_file(backup, decay_rates, true);
        }
        return Ok(None);
    }

    load_from_file(path, decay_rates, false)
}

fn load_from_file(path: PathBuf, decay_rates: &DecayRates, _from_backup: bool) -> std::io::Result<Option<LoadResult>> {
    let json = std::fs::read_to_string(&path)?;
    let mut data: SaveData = serde_json::from_str(&json)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;

    let now = Utc::now();
    let offline_seconds = (now - data.stats.last_updated).num_seconds() as f64;

    let offline_summary = if offline_seconds > 5.0 {
        // Track stat loss for summary
        let hunger_before = data.stats.hunger;
        let happy_before = data.stats.happiness;
        let energy_before = data.stats.energy;

        // Apply offline decay
        data.stats.hunger -= decay_rates.hunger * offline_seconds;
        data.stats.happiness -= decay_rates.happiness * offline_seconds;
        data.stats.energy -= decay_rates.energy * offline_seconds;
        data.stats.clamp();
        data.stats.last_updated = now;

        // Re-evaluate state
        let new_state = PetState::from_stats(&data.stats);
        if data.state_machine.current != new_state {
            data.state_machine.previous = data.state_machine.current;
            data.state_machine.current = new_state;
        }

        let duration = if offline_seconds < 3600.0 {
            format!("{:.0}m", offline_seconds / 60.0)
        } else if offline_seconds < 86400.0 {
            format!("{:.1}h", offline_seconds / 3600.0)
        } else {
            format!("{:.1}d", offline_seconds / 86400.0)
        };

        Some(OfflineSummary {
            duration,
            hunger_lost: (hunger_before - data.stats.hunger).max(0.0),
            happiness_lost: (happy_before - data.stats.happiness).max(0.0),
            energy_lost: (energy_before - data.stats.energy).max(0.0),
        })
    } else {
        None
    };

    Ok(Some(LoadResult {
        stats: data.stats,
        state_machine: data.state_machine,
        offline_summary,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn test_save_and_load() {
        let temp_path = Path::new("test_save_persist.json");
        let stats = PetStats::new("Test");
        let state_machine = StateMachine::new(PetState::Idle);
        let rates = DecayRates::default();

        save(temp_path, &stats, &state_machine).unwrap();
        let loaded = load(temp_path, &rates).unwrap().unwrap();

        assert_eq!(loaded.stats.hunger, stats.hunger);
        assert_eq!(loaded.state_machine.current, PetState::Idle);
        assert!(loaded.offline_summary.is_none());

        std::fs::remove_file(temp_path).ok();
        std::fs::remove_file(temp_path.with_extension("json.bak")).ok();
    }

    #[test]
    fn test_load_nonexistent() {
        let rates = DecayRates::default();
        let result = load("nonexistent_file_12345.json", &rates).unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn test_backup_creation() {
        let temp_path = Path::new("test_backup_persist.json");
        let stats = PetStats::new("Test");
        let state_machine = StateMachine::new(PetState::Idle);
        let rates = DecayRates::default();

        // First save
        save(temp_path, &stats, &state_machine).unwrap();
        assert!(!temp_path.with_extension("json.bak").exists());

        // Second save should create backup
        save(temp_path, &stats, &state_machine).unwrap();
        assert!(temp_path.with_extension("json.bak").exists());

        // Load should work fine
        let loaded = load(temp_path, &rates).unwrap().unwrap();
        assert_eq!(loaded.state_machine.current, PetState::Idle);

        std::fs::remove_file(temp_path).ok();
        std::fs::remove_file(temp_path.with_extension("json.bak")).ok();
    }
}
