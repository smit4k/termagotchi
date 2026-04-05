use crate::pet::{IdleEvent, PetStats};
use serde::{Deserialize, Serialize};

/// All possible states the pet can be in
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PetState {
    Idle,
    Eating,
    Sleeping,
    Playing,
    Sad,
    Dead,
}

impl PetState {
    /// Determine the appropriate state from current stats
    pub fn from_stats(stats: &PetStats) -> Self {
        if stats.is_dead() {
            return Self::Dead;
        }

        // Sleeping takes priority if energy is critically low
        if stats.energy <= 10.0 {
            return Self::Sleeping;
        }

        // Sad state if happiness or hunger is very low
        if stats.happiness <= 20.0 || stats.hunger <= 15.0 {
            return Self::Sad;
        }

        Self::Idle
    }

    /// Get the animation file name for this state
    pub fn animation_name(&self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Eating => "eating",
            Self::Sleeping => "sleeping",
            Self::Playing => "playing",
            Self::Sad => "sad",
            Self::Dead => "dead",
        }
    }

    /// Check if this state is transient (returns to idle automatically)
    pub fn is_transient(&self) -> bool {
        matches!(self, Self::Eating | Self::Playing)
    }
}

/// A state machine that tracks the pet's current state and handles transitions
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateMachine {
    pub current: PetState,
    pub previous: PetState,
    /// How many decay cycles the pet has been in a transient state
    transient_counter: u32,
    /// Active idle event (if any) — not serialized, runtime only
    #[serde(skip, default)]
    pub active_idle_event: Option<IdleEvent>,
    /// Counter for idle event display
    #[serde(skip, default)]
    idle_event_ticks: u64,
    /// Random seed counter for idle event generation
    #[serde(skip, default)]
    idle_rng_counter: u64,
}

impl StateMachine {
    pub fn new(initial: PetState) -> Self {
        Self {
            current: initial,
            previous: initial,
            transient_counter: 0,
            active_idle_event: None,
            idle_event_ticks: 0,
            idle_rng_counter: 0,
        }
    }

    /// Update the state machine based on current stats.
    /// Returns true if the state changed.
    pub fn update(&mut self, stats: &PetStats) -> bool {
        let desired = PetState::from_stats(stats);

        // If dead, always transition to dead
        if desired == PetState::Dead {
            if self.current != PetState::Dead {
                self.previous = self.current;
                self.current = PetState::Dead;
                self.active_idle_event = None;
                return true;
            }
            return false;
        }

        // Handle transient states (eating, playing)
        if self.current.is_transient() {
            self.transient_counter += 1;
            if self.transient_counter >= 3 {
                self.transient_counter = 0;
                self.previous = self.current;
                self.current = desired;
                return true;
            }
            return false;
        }

        // If we're currently sleeping, stay sleeping until energy is recovered
        if self.current == PetState::Sleeping {
            if stats.energy >= 80.0 {
                self.previous = self.current;
                self.current = desired;
                return true;
            }
            return false;
        }

        // For idle/sad states, follow the desired state
        if self.current != desired {
            self.previous = self.current;
            self.current = desired;
            return true;
        }

        false
    }

    /// Force a transition to a specific state (for user actions)
    pub fn force_transition(&mut self, target: PetState) {
        self.previous = self.current;
        self.current = target;
        self.transient_counter = 0;
        self.active_idle_event = None;
        self.idle_event_ticks = 0;
    }

    /// Tick the idle event system. Returns the idle event message if one is active.
    pub fn tick_idle_events(&mut self) -> Option<String> {
        // If there's an active idle event, tick it down
        if self.active_idle_event.is_some() {
            self.idle_event_ticks = self.idle_event_ticks.saturating_sub(1);
            if self.idle_event_ticks == 0 {
                self.active_idle_event = None;
                return None;
            }
            return self.active_idle_event.as_ref().map(|e| e.message.clone());
        }

        // Try to generate a new idle event (only when idle)
        if self.current == PetState::Idle {
            self.idle_rng_counter += 1;
            if let Some(event) = crate::pet::PetStats::maybe_idle_event(self.idle_rng_counter) {
                self.active_idle_event = Some(event.clone());
                self.idle_event_ticks = event.duration_ticks;
                return Some(event.message);
            }
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_from_stats_dead() {
        let mut stats = PetStats::new("Test");
        stats.hunger = 0.0;
        stats.happiness = 0.0;
        stats.energy = 0.0;
        assert_eq!(PetState::from_stats(&stats), PetState::Dead);
    }

    #[test]
    fn test_from_stats_sleeping() {
        let mut stats = PetStats::new("Test");
        stats.energy = 5.0;
        assert_eq!(PetState::from_stats(&stats), PetState::Sleeping);
    }

    #[test]
    fn test_from_stats_sad() {
        let mut stats = PetStats::new("Test");
        stats.happiness = 10.0;
        assert_eq!(PetState::from_stats(&stats), PetState::Sad);
    }

    #[test]
    fn test_from_stats_idle() {
        let stats = PetStats::new("Test");
        assert_eq!(PetState::from_stats(&stats), PetState::Idle);
    }

    #[test]
    fn test_transient_state() {
        assert!(PetState::Eating.is_transient());
        assert!(PetState::Playing.is_transient());
        assert!(!PetState::Idle.is_transient());
        assert!(!PetState::Sleeping.is_transient());
    }

    #[test]
    fn test_force_transition_clears_idle_event() {
        let mut sm = StateMachine::new(PetState::Idle);
        sm.active_idle_event = Some(IdleEvent::random());
        sm.force_transition(PetState::Eating);
        assert_eq!(sm.current, PetState::Eating);
        assert!(sm.active_idle_event.is_none());
    }
}