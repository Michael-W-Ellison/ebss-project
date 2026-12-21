// src/analytics/mod.rs
//! Analytics, data logging, and emergence detection.

use crate::world::World;
use crate::agents::Population;
use crate::world::spatial_planning::{PlacementCriteria, PlacementStrategy};

pub mod simulation_controller;
pub mod inspector;

pub use simulation_controller::{SimulationController, SimulationState};
pub use inspector::{
    Inspector, Selection, AgentInspectorData, DriveInspectorData,
    TerrainInspectorData, MemorySummary, InventorySummary, SensorySummary, SkillsSummary,
    EmotionSummary, RelationshipSummary,
};
pub mod metrics;
pub mod emergence;
pub mod export;
pub mod performance;

// New observation interface modules
pub mod events;
pub mod replay;
pub mod storage;
pub mod web_api;

/// Doing the thing: the action verbs, one module per family.
pub mod doing;

/// A turn of the world, and one person's turn inside it.
pub mod turn;

/// Wanting: given a drive, what would answer it?
pub mod wanting;

/// What happens whether or not anybody decides anything.
pub mod happening;

/// How one agent stands towards another.
pub mod between_us;

pub use metrics::{SimulationMetrics, Turnsnapshot, PopulationSnapshot, DriveSnapshot, EmotionSnapshot};
pub use emergence::{
    EmergenceDetector, EmergentPattern, PatternType,
    DetectionThresholds, TrainingSample, CalibrationResult,
    TrendDirection, PatternPrediction,
};
pub use export::{DataExporter, ExportFormat};
pub use performance::{PerformanceMonitor, PerformanceSnapshot};

// Export new modules
pub use events::{EventBus, EventData, EventType, EventFilter, EventEmitter, SubscriptionId, EventValue};
pub use replay::{SessionRecorder, SessionPlayer, StateSnapshot, AgentSnapshot, WorldSnapshot, RecordingConfig};
pub use storage::{StorageManager, StorageConfig, TimeSeriesStore, DocumentStore, DataPoint};
pub use web_api::{ApiServer, ApiConfig, SimulationDataProvider, SimulationStatus, PopulationSummary, AgentSummary, AgentDetail};

use crate::core::DriveType;
use crate::world::FoodDatabase;
use crate::environment::Action;
use crate::visualization::AsciiRenderer;
use log::{debug, info};
use serde::{Serialize, Deserialize};
use std::path::{Path, PathBuf};
use std::fs::{File, self};
use std::io::{Write, Read};

/// Auto-save configuration for checkpointing
#[derive(Debug, Clone)]
pub struct AutoSaveConfig {
    pub enabled: bool,
    pub interval_turns: u32,
    pub max_checkpoints: usize,
    pub save_directory: PathBuf,
}

impl Default for AutoSaveConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_turns: 100,
            max_checkpoints: 5,
            save_directory: PathBuf::from("./checkpoints"),
        }
    }
}

pub struct Simulation {
    pub world: World,
    pub population: Population,
    pub current_turn: u32,
    pub renderer: Option<AsciiRenderer>,
    autosave_config: Option<AutoSaveConfig>,
    last_autosave_turn: u32,
    /// Nutritional data for food items, used when agents forage and eat
    food_database: FoodDatabase,
    /// A tally of every action any agent has chosen, by name.
    ///
    /// "Seventy-nine per cent of everything a settlement does is foraging" is
    /// the kind of claim this project keeps needing and kept answering by
    /// patching a counter in by hand and throwing it away afterwards. Kept
    /// here so the answer is reproducible and costs one hash lookup a turn.
    pub actions_taken: std::collections::BTreeMap<String, u64>,
    /// And how many of those came to nothing.
    ///
    /// An action chosen is not an action that worked. Counting only the
    /// choosing hides the case where a settlement spends a sixth of its life
    /// attempting something that almost never succeeds, which is exactly what
    /// it turned out to be doing.
    pub actions_failed: std::collections::BTreeMap<String, u64>,
    /// And what they said when they did.
    ///
    /// A count of failures tells you a settlement is wasting its time; the
    /// reasons tell you what on. Both are one hash lookup on a path that only
    /// runs when something has already gone wrong, and between them they turn
    /// "the drives ask for things that do not happen" into a list of named
    /// defects.
    pub actions_failed_because: std::collections::BTreeMap<String, u64>,
    /// How often curiosity ran out of named experiments and fell through to
    /// the general case - see the terminal of the `DriveType::Curiosity`
    /// branch in `what_this_drive_offers`.
    ///
    /// Counted rather than inferred. The settlement test that watches this
    /// used to guess from the name of the action chosen, on the grounds that
    /// the rungs above the terminal produce a known short list of them. That
    /// worked only while the terminal produced something else, and it stopped
    /// being true the moment the candidate list learned about products: the
    /// terminal can now reach for `craft`, which is also what a rung above it
    /// reaches for, so the guess read the whole of the ladder as ladder and
    /// called the terminal dead. A count cannot be wrong about it.
    ///
    /// A `Cell` because the decision layer reads the world and does not write
    /// to it - `what_this_drive_offers` takes `&self` - and this is a tally
    /// rather than a fact about the world.
    pub how_often_curiosity_reached_for_something_new: std::cell::Cell<u64>,
    /// Questions this settlement put to the world and got an answer to, by
    /// question - see `who_came_back_to_look`. Nobody wrote any of these down
    /// either; they are whatever anybody happened to leave lying about.
    pub what_anybody_found_out: std::collections::BTreeMap<String, u64>,
    /// And what one person told another, by discovery. The one way a thing
    /// somebody worked out has ever had of leaving the head that made it.
    pub what_anybody_was_told: std::collections::BTreeMap<String, u64>,
    /// How much of what was killed or gathered would not go in the pack and
    /// stayed where it fell. The other half of the waste - see
    /// `into_the_pack_or_on_the_ground`.
    pub what_would_not_fit_in_the_pack: u64,
    /// Pieces of wood hunters set down where a beast fell to carry its hides
    /// home instead (`put_down_wood_to_carry`, #446).
    pub wood_put_down_for_hides: u64,
    /// And how much of that went straight back where it came from.
    ///
    /// Two different things were being added into one counter. A carcass too
    /// big to carry is *left on the ground*, where it rots and is gone - that
    /// is the waste #165 is about. An armful of berries that will not go in
    /// the pack is `put_it_back` on the bush, and **nothing is lost at all**:
    /// the patch is exactly as it was, and the same berries are counted again
    /// on the next trip, and the trip after that.
    ///
    /// Pooling the two made a settlement look as though it was throwing away
    /// ten items of food for every one it kept. See ISSUES #118.
    pub what_went_back_on_the_bush: u64,
    /// Edible items that actually landed in somebody's pack off a forage.
    ///
    /// The other end of the food ledger: `what_would_not_fit_in_the_pack`
    /// counts what was picked and dropped, and this counts what was picked and
    /// kept. Without it there is no way to tell a settlement that is not
    /// gathering enough from one that is gathering plenty and losing it.
    pub food_items_into_packs: u64,

    /// What actually went down, by name, and what it was worth.
    ///
    /// A body burns `UNITS_BURNED_IN_AN_ORDINARY_DAY` - fourteen hundred and
    /// forty - and one item is `UNITS_IN_ORDINARY_ITEM` five units of volume
    /// times whatever that food's own energy is. So a handful of fat nuts at
    /// eighty is four hundred, and a handful of spring leaf at six is thirty:
    /// **thirteen handfuls of leaf to one of nuts.** Whether a settlement
    /// eats enough is therefore not a question about how much it gathers, it
    /// is a question about what. Nothing counted it until now.
    pub what_went_down: std::collections::BTreeMap<String, u64>,

    /// What was actually lifted out of a pit, in items.
    ///
    /// The pits hold nine thousand items in the month forty people die of
    /// hunger, and the packs hold nineteen. Something between the hole and the
    /// hand is the constraint and the refusal tables no longer name it - the
    /// store refusal went to nought in #215 - so this counts what comes out.
    pub what_came_out_of_the_store: u64,

    /// And what all of it came to, in the units a day is measured in.
    pub energy_that_went_down: f64,
    /// Where the threat tree came out, by the name of the branch.
    ///
    /// The same argument as `actions_failed_because`, one level earlier. An
    /// action tally can only count the answers a decision reached; it cannot
    /// tell a tree that is working from a tree that is never asked. #66
    /// measured `Freeze` at zero in sixty-four worlds and could say nothing
    /// about which of those it was, because every way of declining looks like
    /// `None` from outside. This counts the declining as well as the deciding.
    pub what_a_threat_came_to: std::collections::BTreeMap<String, u64>,
    /// How many extra minutes have been spent on the fast clock.
    ///
    /// A minute of somebody's life that they got to decide about because
    /// something was on them. Counted because the whole mechanism is invisible
    /// otherwise: it fires only for people in danger, and a run where it never
    /// fires looks exactly like a run without it. See
    /// `Simulation::everybody_takes_a_turn`.
    pub minutes_spent_in_danger: u64,
    /// Turns somebody lost because their turn failed and was caught rather
    /// than allowed to end the run - see `the_next_decision_kept_apart`.
    /// Nought in a sound run.
    pub turns_lost_to_a_fault: u64,
    /// Ground a route search has already found to be shut off from where it
    /// was going. See `wanting::errands::ShutIn` (#293).
    pub(crate) shut_in: std::cell::RefCell<wanting::errands::ShutIn>,
    /// A move of camp the decision layer has just proposed, waiting to be
    /// carried out if the person actually sets off. The decision layer reads
    /// the world and does not write to it, and moving a camp moves other
    /// people's hearths; see `Simulation::the_camp_moves` (#314).
    pub(crate) camp_move_proposed: std::cell::RefCell<Option<wanting::camp::CampMove>>,
    /// How many times a way of getting food was weighed by where the hand
    /// stood against the camp's, for the measurement (#407).
    pub(crate) ways_weighed_by_the_hand: std::cell::Cell<u64>,
    /// And how many times a store was reckoned off a tally (#408).
    pub(crate) stores_reckoned_by_tally: std::cell::Cell<u64>,
    /// How many times a farmer who keeps the fields they have left ground
    /// unbroken because their crops lately had not paid (#417).
    pub(crate) ground_left_unbroken: std::cell::Cell<u64>,
    /// And by somebody who does not keep fields, going along with a camp
    /// that does (#423).
    pub(crate) ground_left_by_the_camps_way: std::cell::Cell<u64>,
    /// Times somebody would have broken ground more than two walks from
    /// home and did not (#425).
    pub(crate) ground_left_too_far_out: std::cell::Cell<u64>,
    /// Times somebody who knows how to break ground did not, because their
    /// camp has not settled (#468).
    pub(crate) ground_left_unsettled: std::cell::Cell<u64>,
    /// A farmstead decided on, waiting on the turn to carry it out: whose
    /// household, where, and whether it is out on free land, which the
    /// household moves to (#468, #469).
    pub(crate) farmstead_proposed: std::cell::RefCell<Option<(uuid::Uuid, (i32, i32), bool)>>,
    /// When each person last looked for free land to farm (#469): once a
    /// day is enough.
    pub(crate) looked_for_land: std::cell::RefCell<std::collections::BTreeMap<uuid::Uuid, u32>>,
    /// How many times somebody would have gone out to free land and stayed
    /// rather than leave field crops with nobody to bring them in (#471).
    pub(crate) free_land_held_for_crops: std::cell::Cell<u64>,
    /// Person-nights a crop standing by the camp kept it from drifting
    /// off its fields (#427).
    pub(crate) nights_a_crop_held_the_camp: std::cell::Cell<u64>,
    /// And how many times somebody who keeps a planting calendar put a crop
    /// by for its time rather than sow it late (#418).
    pub(crate) sowings_put_off: std::cell::Cell<u64>,
    /// The route search's bookkeeping, kept between searches; see
    /// `the_way_there` (#315).
    pub(crate) route_scratch: std::cell::RefCell<RouteScratch>,
    /// Every beast that menaces anybody, where it stands and how much of a
    /// match it is, as of this half hour. Animals move on the half hour, so
    /// this holds for every minute of it, and a person can be re-appraised at
    /// their own minute without going through every animal again; see
    /// `feel_about_what_stands_in_the_way`.
    pub(crate) what_menaces: Vec<Menace>,
    /// Which minute of the half hour the world is at; see `take_a_minute`.
    pub(crate) minute_of_the_half_hour: u32,
    /// Who stood where as this half hour began.
    pub(crate) where_everybody_stood: Vec<(uuid::Uuid, (i32, i32, i32))>,
}

/// A beast that menaces people, as it stands this half hour.
#[derive(Debug, Clone)]
pub(crate) struct Menace {
    pub(crate) at: (i32, i32),
    /// How much of a match it is, before nearness.
    pub(crate) strength: f32,
    /// The kind, by name, which is what fear and anger are held against.
    pub(crate) name: String,
    /// The kind, by id, which is what a strike is recorded against.
    pub(crate) species: String,
    /// What its blow costs.
    pub(crate) damage: f32,
    /// Too small to take a grown person; see `Simulation::could_it_take`.
    pub(crate) only_takes_the_small: bool,
    /// How near before it matters: a hunter comes for you, and a beast that
    /// only keeps its ground does not (`NEAR_ENOUGH_TO_BE_WARY_OF_IT`).
    pub(crate) reach: i32,
}

/// Flat tables for the route search, the size of the map, cleared by stamp.
#[derive(Debug, Default)]
pub(crate) struct RouteScratch {
    pub(crate) stamp: u32,
    pub(crate) stamps: Vec<u32>,
    pub(crate) walked: Vec<u32>,
    pub(crate) came_from: Vec<u32>,
}

impl RouteScratch {
    /// Ready for a fresh search over a map of this many cells.
    pub(crate) fn ready_for(&mut self, cells: usize) {
        if self.stamps.len() != cells {
            self.stamps = vec![0; cells];
            self.walked = vec![0; cells];
            self.came_from = vec![0; cells];
            self.stamp = 0;
        }
        self.stamp = self.stamp.wrapping_add(1);
        if self.stamp == 0 {
            self.stamps.iter_mut().for_each(|stamp| *stamp = 0);
            self.stamp = 1;
        }
    }
}

/// Configuration for simulation behavior and limits
#[derive(Debug, Clone)]
pub struct SimulationConfig {
    /// Maximum number of turns before simulation auto-stops (None = unlimited)
    pub max_turns: Option<u32>,
    /// Enable logging output
    pub enable_logging: bool,
    /// Enable metrics collection
    pub enable_metrics: bool,
    /// How often to record metrics (every N turns)
    pub metrics_interval: u32,
}

impl Default for SimulationConfig {
    fn default() -> Self {
        Self {
            max_turns: None,
            enable_logging: true,
            enable_metrics: true,
            metrics_interval: 1,
        }
    }
}

impl SimulationConfig {
    /// Fixing a run is `core::dice::seed`, and this is where the note about
    /// it lives.
    ///
    /// There used to be a `random_seed` on this config, set from
    /// `SystemTime::now()` and **read by nothing at all** - a store with a
    /// writer and no reader, and the writer was the wall clock, in a model
    /// whose whole cost of repeatability had already been paid next door in
    /// `core::dice`. Anybody reaching for "the seed" would have found it,
    /// set it, and got a world it had no effect on. See
    /// `crate::core::dice::seed`, which is the one that works.

    /// Set maximum number of turns
    pub fn with_max_turns(mut self, max_turns: u32) -> Self {
        self.max_turns = Some(max_turns);
        self
    }

    /// Enable or disable logging
    pub fn with_logging(mut self, enable: bool) -> Self {
        self.enable_logging = enable;
        self
    }

    /// Enable or disable metrics collection
    pub fn with_metrics(mut self, enable: bool) -> Self {
        self.enable_metrics = enable;
        self
    }

    /// Set metrics collection interval
    pub fn with_metrics_interval(mut self, interval: u32) -> Self {
        self.metrics_interval = interval;
        self
    }

    /// Validate configuration values
    pub fn validate(&self) -> Result<(), String> {
        if let Some(max_turns) = self.max_turns {
            if max_turns == 0 {
                return Err("max_turns must be greater than 0".to_string());
            }
        }

        if self.metrics_interval == 0 {
            return Err("metrics_interval must be greater than 0".to_string());
        }

        Ok(())
    }
}

pub struct Analytics;
pub struct BehaviorAnalysis;

/// Serializable simulation state for save/load functionality
#[derive(Debug, Clone, Serialize, Deserialize)]
struct SerializableSimulationState {
    world: World,
    agents: Vec<crate::agents::Agent>,
    current_turn: u32,
    population_stats: PopulationStatsSnapshot,
}

/// Snapshot of population stats for serialization
#[derive(Debug, Clone, Serialize, Deserialize)]
struct PopulationStatsSnapshot {
    total_births: u64,
    total_deaths: u64,
    total_abandonments: u64,
}

/// Determines the appropriate placement strategy and criteria for a building type
pub(crate) fn determine_placement_approach(building_type: crate::world::BuildingType) -> (PlacementCriteria, PlacementStrategy) {
    use crate::world::BuildingType;

    match building_type {
        // Residential buildings should cluster near existing settlement
        BuildingType::SmallHouse | BuildingType::MediumHouse | BuildingType::LargeHouse => {
            (PlacementCriteria::NearSettlement, PlacementStrategy::BalancedProximity)
        },

        // Storage buildings should be central to settlement
        BuildingType::Storehouse => {
            (PlacementCriteria::CentralToSettlement, PlacementStrategy::BalancedProximity)
        },

        // Production buildings with specific resource needs
        BuildingType::Farm => {
            (PlacementCriteria::NearSettlement, PlacementStrategy::BalancedProximity)
        },
        BuildingType::Mill => {
            // Needs Farm as prerequisite
            (PlacementCriteria::NearRelatedBuilding, PlacementStrategy::NearResources)
        },
        BuildingType::Bakery => {
            // Needs Mill as prerequisite
            (PlacementCriteria::NearRelatedBuilding, PlacementStrategy::NearResources)
        },
        BuildingType::Workshop => {
            // Needs wood primarily
            (PlacementCriteria::NearResource("wood".to_string()), PlacementStrategy::NearResources)
        },
        BuildingType::Forge => {
            // Needs iron primarily - prioritize iron resources
            (PlacementCriteria::NearResource("iron".to_string()), PlacementStrategy::NearResources)
        },
        BuildingType::Smithy => {
            // Advanced metalworking - needs Forge and iron
            (PlacementCriteria::NearResource("iron".to_string()), PlacementStrategy::NearResources)
        },

        // Default for any other building types
        _ => {
            (PlacementCriteria::NearSettlement, PlacementStrategy::NearestAvailable)
        }
    }
}

impl Simulation {
    pub fn new(world: World, population: Population) -> Self {
        Self {
            world,
            population,
            current_turn: 0,
            renderer: None,
            autosave_config: None,
            last_autosave_turn: 0,
            food_database: FoodDatabase::default(),
            actions_taken: std::collections::BTreeMap::new(),
            actions_failed: std::collections::BTreeMap::new(),
            actions_failed_because: std::collections::BTreeMap::new(),
            how_often_curiosity_reached_for_something_new: std::cell::Cell::new(0),
            what_a_threat_came_to: std::collections::BTreeMap::new(),
            minutes_spent_in_danger: 0,
            turns_lost_to_a_fault: 0,
            shut_in: Default::default(),
            camp_move_proposed: Default::default(),
            ways_weighed_by_the_hand: Default::default(),
            stores_reckoned_by_tally: Default::default(),
            ground_left_unbroken: Default::default(),
            ground_left_by_the_camps_way: Default::default(),
            ground_left_too_far_out: Default::default(),
            ground_left_unsettled: Default::default(),
            farmstead_proposed: Default::default(),
            looked_for_land: Default::default(),
            free_land_held_for_crops: Default::default(),
            nights_a_crop_held_the_camp: Default::default(),
            sowings_put_off: Default::default(),
            route_scratch: Default::default(),
            what_menaces: Vec::new(),
            minute_of_the_half_hour: 0,
            where_everybody_stood: Vec::new(),
            what_anybody_found_out: std::collections::BTreeMap::new(),
            what_anybody_was_told: std::collections::BTreeMap::new(),
            what_would_not_fit_in_the_pack: 0,
            wood_put_down_for_hides: 0,
            what_went_back_on_the_bush: 0,
            food_items_into_packs: 0,
            what_went_down: std::collections::BTreeMap::new(),
            what_came_out_of_the_store: 0,
            energy_that_went_down: 0.0,
        }
    }

    /// Enable ASCII visualization
    pub fn with_visualization(mut self) -> Self {
        self.renderer = Some(AsciiRenderer::default());
        self
    }

    /// Run the simulation for a specified number of turns
    pub fn run_for_turns(&mut self, turns: u32) {
        for _ in 0..turns {
            self.take_a_turn();
        }
        info!("Simulation completed {} turns", turns);
    }

    /// Run the simulation with visualization
    pub fn run_visual(&mut self, turns: u32, update_interval: u32) {
        for _ in 0..turns {
            self.take_a_turn();

            // Render visualization at intervals
            if self.current_turn % update_interval == 0 {
                if let Some(renderer) = &self.renderer {
                    renderer.render(&self.population, self.current_turn);
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }

        // Final render
        if let Some(renderer) = &self.renderer {
            renderer.render(&self.population, self.current_turn);
        }
    }


    /// Map environment Action to observable ActionType for broadcasting
    fn map_action_to_broadcast_type(action: &Action) -> Option<crate::agents::observational_learning::ActionType> {
        use crate::agents::observational_learning::ActionType;

        match action {
            Action::Gather { .. } => Some(ActionType::Mining),
            Action::Craft { .. } => Some(ActionType::Crafting),
            Action::Build { .. } => Some(ActionType::Building),
            Action::Attack { .. } => Some(ActionType::Combat),
            Action::Hunt { .. } => Some(ActionType::Combat), // Hunting is combat-like
            Action::Tame { .. } => Some(ActionType::Social), // Taming requires social skills
            Action::CollectAnimalProduct { .. } => Some(ActionType::Crafting), // Animal husbandry
            Action::PutUpFold | Action::MuckOut => Some(ActionType::Farming),
            Action::StartMidden | Action::DigLatrine | Action::PutUpThornHedge => Some(ActionType::Building),
            Action::Slaughter { .. } => Some(ActionType::Combat), // As a hunt is
            Action::HarvestPlant { .. } => Some(ActionType::Crafting), // Plant farming
            Action::Cook { .. } => Some(ActionType::Cooking),
            Action::StoneBoil | Action::PitOven => Some(ActionType::Cooking),
            Action::Smoke { .. } | Action::Brine { .. } | Action::HangUp { .. } => Some(ActionType::Cooking),
            Action::Cache | Action::PutUpRack | Action::LayBedding => Some(ActionType::Building),
            Action::MakeClothing { .. } => Some(ActionType::Crafting),
            Action::TillSoil => Some(ActionType::Farming),
            Action::ScatterSeed | Action::BurnOff | Action::DigDitch | Action::DigOutMidden => {
                Some(ActionType::Farming)
            }
            Action::LineStore => Some(ActionType::Building),
            Action::RaiseGranary => Some(ActionType::Building),
            Action::HedgeAField => Some(ActionType::Farming),
            Action::TendField => Some(ActionType::Farming),
            Action::TakeFrom { .. } | Action::RobFishTrap { .. } => Some(ActionType::Social),
            Action::FleeFrom { .. } | Action::DriveOff { .. } => Some(ActionType::Combat),
            Action::Examine { .. } => Some(ActionType::Crafting),
            Action::PickUp { .. } | Action::PutDown { .. } => Some(ActionType::Mining),
            Action::Trade { .. } | Action::GiveTo { .. } => Some(ActionType::Social),
            Action::Work { .. } => Some(ActionType::Crafting),
            Action::Taste => Some(ActionType::Farming),
            Action::TrySwapping { .. } => Some(ActionType::Crafting),
            Action::TakeCutting => Some(ActionType::Farming),
            Action::PlantCutting => Some(ActionType::Farming),
            Action::SpreadMuck => Some(ActionType::Farming),
            // Herbalism is what a remedy is read against, and Herbalism is
            // what gathering teaches.
            // Watching somebody dose a sick man is watching a problem being
            // worked at, which is the nearest thing the observation tiers
            // have to doctoring.
            Action::Treat { .. }
            | Action::PressOnWound { .. }
            | Action::Bandage { .. }
            | Action::CleanWound { .. }
            | Action::Cauterise { .. }
            | Action::StitchWound { .. }
            | Action::SetBone { .. }
            | Action::AttendBirth { .. } => {
                Some(ActionType::ProblemSolving)
            }
            Action::Fish => Some(ActionType::Mining), // Taking something off the world
            Action::ForageShallows | Action::SetFishTrap | Action::CheckFishTraps => Some(ActionType::Mining),
            Action::SetSnare | Action::CheckSnares => Some(ActionType::Mining),
            Action::LightFire => Some(ActionType::Cooking), // Getting a fire going is half of cooking
            Action::Eat { food_type } if food_type == "cooked" || food_type == "prepared" => {
                Some(ActionType::Cooking)
            }
            Action::Socialize { .. } => Some(ActionType::Social),
            Action::ShareInformation { .. } => Some(ActionType::Social), // Information sharing is social
            Action::Mate { .. } => Some(ActionType::Social), // Mating is a social interaction
            Action::Mount { .. } | Action::Dismount => Some(ActionType::ToolUse), // Mount management is tool use
            Action::Move { .. } | Action::Explore { .. } => Some(ActionType::Navigation),
            Action::Store { .. } | Action::Retrieve { .. } => Some(ActionType::ToolUse), // Resource management
            _ => None, // Sleep, Wait, etc. are not observable learning opportunities
        }
    }

    /// Something lying about that this agent has a use for.
    ///
    /// A thing on the ground is a thing somebody else made and did not take
    /// with them: a worn axe beside a man who drowned, a spear thrown and not
    /// recovered, whatever fell out of a full pack. Picking it up is the
    /// cheapest way there is to get a tool, and it is why what a people makes
    /// outlives the people who made it.
    /// A material within reach that this agent has never done anything with.
    ///
    /// Only what is close enough to be a detour rather than an expedition,
    /// only what the ground here actually offers, and only where there is a
    /// working nobody here has found out yet that wants it. A person who has
    /// already tried everything clay does walks past the clay.
    fn something_nobody_has_tried_within_reach(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<String> {
        use crate::environment::making;

        // What an untried working wants, that this pack has not got enough of
        let wanted: Vec<&'static str> = making::every_working_to_find_out()
            .filter(|working| !agent.what_i_found_out().contains(working.makes))
            .filter(|working| agent.how_many_i_have(working.to) < working.how_much)
            .map(|working| working.to)
            .collect();

        if wanted.is_empty() {
            return None;
        }

        // And which of those the ground within a short walk is offering.
        //
        // Scanned directly rather than through `nearest_resource_within`,
        // which hands back a position: two nodes can sit on one tile, and
        // looking the position up again could just as easily find the wood
        // as the clay.
        let here = crate::world::Position::new(agent_position.0, agent_position.1);

        let now = self.current_turn;

        // What a gather of food would take is not the food node this finds:
        // a request for food takes the nearest thing edible of any kind
        // (`the_node_this_gather_takes`). Priced as the berries this saw,
        // half a unit, a pack with three fifths of a unit of room passed,
        // and the gather took roots at a whole unit, which did not go in.
        // Sent back every half hour, or every minute on the minute clock,
        // they ate it on the bush each time (#459). So food is priced at
        // what that gather would actually bring.
        let what_a_gather_of_food_weighs = self
            .population
            .agents
            .iter()
            .position(|them| them.id == agent.id)
            .and_then(|index| self.the_node_this_gather_takes(index, crate::world::ResourceType::Food))
            .map(|(node, _)| {
                let found = match self.world.resources[node].resource_type {
                    crate::world::ResourceType::StrangePlant => crate::world::ResourceType::Food,
                    found => found,
                };
                Self::what_one_of_these_weighs(found)
            });

        self.nodes_known_to(agent, here, Self::AS_FAR_AS_CURIOSITY_WALKS)
            .filter(|resource| resource.anything_to_take())
            .filter(|resource| {
                !agent
                    .exploration_knowledge
                    .is_it_picked_out(resource.position, now)
            })
            .filter(|resource| here.distance_to(&resource.position) <= Self::AS_FAR_AS_CURIOSITY_WALKS)
            .filter_map(|resource| {
                let each = Self::what_one_of_these_weighs(resource.resource_type);
                let each = if resource.resource_type == crate::world::ResourceType::Food {
                    what_a_gather_of_food_weighs.map_or(each, |taken| taken.max(each))
                } else {
                    each
                };
                Self::gathered_as(resource.resource_type)
                    .filter(|named| wanted.contains(named))
                    // And only what there is room to carry home. A full body
                    // with a full pack sent for berries to ferment ate them on
                    // the bush, so the pack never held enough to try, and the
                    // walk came round again: about two thousand seven hundred
                    // turns a settlement-year in seeds 0 and 1 (#369).
                    .filter(|_| agent.could_i_take_another_handful(each))
                    .map(|named| (named, here.distance_to(&resource.position)))
            })
            .min_by_key(|(_, apart)| *apart)
            .map(|(named, _)| named.to_string())
    }

    /// What a resource node is called once it is in a pack.
    ///
    /// The same vocabulary `Gather` answers to, kept here so that the
    /// decision and the executor cannot drift apart.
    fn gathered_as(what: crate::world::ResourceType) -> Option<&'static str> {
        use crate::world::ResourceType;

        Some(match what {
            ResourceType::Wood => "wood",
            ResourceType::Stone => "stone",
            ResourceType::Iron => "iron",
            ResourceType::Food => "food",

            // Water belongs here as much as anything does, and it was the one
            // name the two lists did not share. Merging them without it took
            // `Action::Gather { "water" }` away from everybody: across twelve
            // worlds the person-samples fell from 5,327 to 286 and every
            // person still alive and ill had Thirst pressing hardest on them.
            // A settlement that cannot ask for water is dead in a fortnight.
            ResourceType::Water => "water",

            ResourceType::Clay => "clay",
            ResourceType::Salt => "salt",
            // Picked up where it lies, under the name the knapper's pack
            // already uses for what a smashed core gives (#373)
            ResourceType::Flint => "flint",
            ResourceType::Sand => "sand",
            ResourceType::Coal => "coal",
            ResourceType::Flax => "flax",
            ResourceType::Cotton => "cotton",
            ResourceType::Grain => "grain",
            ResourceType::Greens => "greens",
            ResourceType::Roots => "roots",
            ResourceType::Nuts => "nuts",
            ResourceType::Legumes => "legumes",
            ResourceType::Herbs => "herbs",
            ResourceType::Fish => "fish",
            ResourceType::Meat => "meat",
            ResourceType::Hides => "hides",
            ResourceType::Wool => "wool",
            ResourceType::Honey => "honey",
            _ => return None,
        })
    }

    /// How far somebody will go out of their way for a handful of something
    /// they have no use for.
    ///
    /// A detour, not an expedition. Curiosity does not outrank supper. Ten
    /// times what it was while a walk was a cell a turn, which is still less
    /// than a quarter of an hour - see `world::pace`.
    const AS_FAR_AS_CURIOSITY_WALKS: u32 = 12 * crate::world::pace::HOW_MUCH_FURTHER_IS_WORTH_WALKING;

    fn something_worth_stooping_for(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<Action> {
        use crate::world::Position;

        let here = Position::new(agent_position.0, agent_position.1);
        let short_of = agent.what_i_am_short_of();

        // Worth having: something the chain wants that this pack is short of,
        // or any tool at all - a spare axe is never wasted
        let worth_it = |what: &str| {
            short_of.contains(&what)
                || crate::environment::making::EVERY_TOOL
                    .iter()
                    .any(|tool| tool.called == what)
        };

        // Underfoot first
        if let Some(left) = self
            .world
            .what_is_lying_at(&here)
            .into_iter()
            .find(|left| worth_it(&left.item.item_id))
        {
            return Some(Action::PickUp {
                what: left.item.item_id.clone(),
            });
        }

        // Then anything close enough to be worth the walk
        let there = self
            .world
            .dropped
            .iter()
            .filter(|left| worth_it(&left.item.item_id))
            .map(|left| (left.where_it_is, here.distance_to(&left.where_it_is)))
            .filter(|(_, apart)| *apart <= Self::WORTH_WALKING_OVER_FOR)
            .min_by_key(|(_, apart)| *apart)
            .map(|(where_it_is, _)| where_it_is)?;

        Some(Action::Move {
            target: (there.x, there.y, agent_position.2),
        })
    }
    /// The bare name of an action, without whatever it is aimed at.
    ///
    /// `Gather { resource_type: "berries" }` and `Gather { resource_type:
    /// "wood" }` are the same kind of day's work for counting purposes.
    /// What to book an action under in `actions_taken`.
    ///
    /// Almost always its own name. The one exception is the fear branch's
    /// fallback, which runs from another *person* and comes out as an
    /// ordinary `Move` that nothing downstream could tell from a stroll.
    ///
    /// It used to be the other way round - everything chosen in the fear
    /// branch was booked as "Flee", `FleeFrom` and `Freeze` included. Both of
    /// those name themselves, and the failure path below books by
    /// `name_of`, so a *refused* run went under `FleeFrom` while a run that
    /// happened went under "Flee": the verb showed 19,626 failures against no
    /// attempts at all, and `Freeze` showed as never once taken in
    /// sixty-four worlds. Two names for one thing, which is this project's
    /// oldest defect and its sixth appearance. The invariant it broke is that
    /// nothing can fail at a thing it was never recorded doing.
    fn what_to_book(action: &Action, running_away: bool) -> String {
        if running_away && matches!(action, Action::Move { .. }) {
            return "Flee".to_string();
        }

        Self::name_of(action)
    }

    fn name_of(action: &Action) -> String {
        let full = format!("{:?}", action);
        match full.find(|c: char| c == ' ' || c == '{' || c == '(') {
            Some(at) => full[..at].to_string(),
            None => full,
        }
    }

    /// Turn what a carcass drops into things an agent can actually use.
    ///
    /// A kill drops names from the fauna model - mutton, deer_meat, thick_hide
    /// - that nothing downstream knows about, so meat that was never renamed
    /// could not be cooked or eaten. This is where a carcass becomes food with
    /// nutrition in it and skins that can become a coat.
    ///
    /// `with_a_knife` is what the tool in the butcher's hand multiplies the
    /// carcass by - see `Agent::how_much_my_tools_bring_back`. Taking a deer apart
    /// with a sharp flake and taking it apart with your hands are not the
    /// same job, and until now they were.
    /// Put as much of a stack into the pack as will go, and say how much went.
    ///
    /// `Inventory::add_item` is all or nothing: offered twenty items when
    /// there is room for ten it takes **none of them**. That is right for a
    /// tool, which is one thing or no thing, and wrong for an armful of
    /// berries, which is twenty separate berries.
    ///
    /// Butchering had already worked this out - it computed what fits and took
    /// that much - and the two paths that bring food home never learned it.
    /// Measured, 87,667 items of food went back on the bush in eight
    /// world-years while the agents putting them back had, on average, twelve
    /// and a half kilos of room: twenty-five items' worth of space, refusing
    /// an armful of fourteen because it was offered as one lump. See #118.
    pub(in crate::analytics) fn take_what_fits(
        &mut self,
        agent_index: usize,
        item: &crate::agents::InventoryItem,
    ) -> u32 {
        let each = item.what_one_of_them_weighs();
        let room = self.population.agents[agent_index]
            .inventory
            .weight_capacity_remaining();

        let fits = if each > 0.0 {
            ((room / each).floor() as u32).min(item.quantity)
        } else {
            item.quantity
        };

        if fits == 0 {
            return 0;
        }

        let mut taking = item.clone();
        taking.quantity = fits;

        // The slot limit can still refuse a kind of thing this pack has no
        // room for at all, and that is not a partial answer.
        if self.population.agents[agent_index]
            .inventory
            .add_item(taking)
        {
            fits
        } else {
            0
        }
    }

    /// Put these in the pack, and leave on the ground whatever will not go in.
    ///
    /// `Inventory::add_item` enforces the weight limit and returns `false`,
    /// and butchering ignored what it returned - so a deer that came to more
    /// than a man could carry was **silently deleted**, every time, and
    /// counted nowhere. A hunter walked away from three quarters of an animal
    /// and the world behaved as though the animal had been that size.
    ///
    /// What will not fit stays where it fell. It can be come back for, it
    /// counts against the hunt when it rots, and it is there for something
    /// else to find - which is what makes a second trip a decision rather than
    /// a formality.
    fn into_the_pack_or_on_the_ground(
        &mut self,
        agent_index: usize,
        items: Vec<crate::agents::InventoryItem>,
        where_it_fell: crate::world::Position,
    ) -> u32 {
        let turn_now = self.current_turn;
        let mut left_behind = 0u32;

        for item in items {
            // What fits goes in; a slot the pack has no room for at all comes
            // back as nought, and then the whole lot stays where it fell.
            let mut fits = self.take_what_fits(agent_index, &item);

            // A pack already full of firewood leaves the hides behind, and
            // nineteen hides in twenty were staying where the beast fell
            // (#445). Wood is lying about everywhere; a hide is the one thing
            // a coat is cut from and turns in a week. So the hunter puts down
            // as much wood as it takes to carry the hides, and no more.
            if item.item_id == Self::WHAT_A_COAT_IS_CUT_FROM && fits < item.quantity {
                let mut rest = item.clone();
                rest.quantity = item.quantity - fits;
                if self.put_down_wood_to_carry(agent_index, &rest, where_it_fell, turn_now) > 0 {
                    fits += self.take_what_fits(agent_index, &rest);
                }
            }

            let over = item.quantity - fits;
            if over > 0 {
                let mut leaving = item.clone();
                leaving.quantity = over;
                self.world.somebody_left_this(leaving, where_it_fell, turn_now);
                left_behind += over;
            }
        }

        if left_behind > 0 {
            self.what_would_not_fit_in_the_pack =
                self.what_would_not_fit_in_the_pack.saturating_add(left_behind as u64);
            debug!(
                "Agent {} left {left_behind} behind at {where_it_fell:?}",
                self.population.agents[agent_index].id
            );
        }

        left_behind
    }

    /// What comes off a carcass to be worked into clothing: every skin,
    /// whatever beast it came off, is "hides" once it is cut away
    /// (`butchered_item_id`).
    pub(in crate::analytics) const WHAT_A_COAT_IS_CUT_FROM: &'static str = "hides";

    /// What the hunter will set down to make room, and leave where it is.
    pub(in crate::analytics) const WHAT_IS_LYING_ABOUT_ANYWAY: &'static str = "wood";

    /// Set down enough wood, where the beast fell, to carry as many of these
    /// as it will make room for. Returns how many pieces were put down.
    ///
    /// Only what buys a whole one: wood put down for half a hide is wood
    /// left in the grass for nothing. If all the wood in the pack would not
    /// make room for even one, none of it is put down.
    pub(in crate::analytics) fn put_down_wood_to_carry(
        &mut self,
        agent_index: usize,
        wanted: &crate::agents::InventoryItem,
        where_it_fell: crate::world::Position,
        turn_now: u32,
    ) -> u32 {
        let wood = Self::WHAT_IS_LYING_ABOUT_ANYWAY;
        let inventory = &self.population.agents[agent_index].inventory;

        let Some(carried) = inventory.get_item(wood) else {
            return 0;
        };
        let each_piece = carried.what_one_of_them_weighs();
        let each_wanted = wanted.what_one_of_them_weighs();
        if each_piece <= 0.0 || each_wanted <= 0.0 {
            return 0;
        }

        let pieces = carried.quantity;
        let room = inventory.weight_capacity_remaining();
        let would_carry = |put_down: u32| {
            (((room + put_down as f32 * each_piece) / each_wanted).floor() as u32).min(wanted.quantity)
        };

        let most = would_carry(pieces);
        if most == 0 {
            return 0;
        }

        // The fewest pieces that carry as many as all of them would
        let mut put_down = (((most as f32 * each_wanted - room) / each_piece).ceil().max(0.0) as u32)
            .min(pieces);
        while put_down > 0 && would_carry(put_down - 1) >= most {
            put_down -= 1;
        }
        while put_down < pieces && would_carry(put_down) < most {
            put_down += 1;
        }
        if put_down == 0 {
            return 0;
        }

        let Some(set_down) = self.population.agents[agent_index]
            .inventory
            .remove_item(wood, put_down)
        else {
            return 0;
        };
        self.world.somebody_left_this(set_down, where_it_fell, turn_now);
        self.wood_put_down_for_hides = self.wood_put_down_for_hides.saturating_add(put_down as u64);

        put_down
    }

    /// What one piece off a carcass weighs - a joint, a hide, a horn - in
    /// kilograms.
    pub(in crate::analytics) const WHAT_A_JOINT_WEIGHS: f32 = 2.0;

    /// How many joints an ordinary grown pair of hands with an ordinary edge
    /// takes off a carcass in a turn of cutting. Bare hands manage a sixth of
    /// an edge's work (`what_bare_hands_manage`), so a man with nothing to cut
    /// with gets one joint a turn and one with a flint knife three or four.
    pub(in crate::analytics) const JOINTS_A_TURN_OF_CUTTING_TAKES: u32 = 2;

    /// How many joints of a beast go with one length of tendon worth
    /// keeping: a rabbit gives one, a deer three, a cow six or seven.
    pub(in crate::analytics) const JOINTS_TO_A_LENGTH_OF_SINEW: u32 = 3;

    /// How many joints this one takes off a carcass in a turn of cutting: the
    /// hand, the edge in it, and the age of the body behind it, the fraction
    /// carried as a chance. Never none - anybody can tear a joint off.
    pub(in crate::analytics) fn what_a_turn_of_cutting_takes_off(
        &self,
        agent_index: usize,
        rng: &mut impl rand::Rng,
    ) -> u32 {
        let trade = crate::agents::skills::SkillType::Leatherworking;
        let agent = &self.population.agents[agent_index];
        let worth = Self::JOINTS_A_TURN_OF_CUTTING_TAKES as f32
            * agent.skills.hand_for(trade)
            * agent.how_much_my_tools_bring_back(trade)
            * agent.state.what_i_can_do_for_my_age();
        let whole = worth.floor();
        ((whole as u32) + u32::from(rng.gen::<f32>() < worth - whole)).max(1)
    }

    /// A beast has come down here: the meat on it is cut as far as one turn
    /// takes it, and the rest is left lying as a carcass this one knows about.
    ///
    /// The meat is taken out of `dropped`, which keeps the skins, horn and
    /// fangs for `butcher` as before. Returns how many joints were left.
    ///
    /// The whole beast used to come apart in the instant it fell, at whatever
    /// the hunter happened to have in the pack to cut with - which was mostly
    /// nothing, since getting ready to hunt fetches a spear and never a knife -
    /// and bare hands keep fifteen in a hundred of it. The other eighty-five
    /// were never made at all, and what would not fit in the pack went on the
    /// grass, where nobody went back for it because nobody goes back for food
    /// they have dropped. A carcass is a slow job without an edge, not a lost
    /// one: what is not cut today is still on the bone tomorrow, for the
    /// hunter or for whoever he tells (#331).
    pub(in crate::analytics) fn the_beast_comes_down(
        &mut self,
        agent_index: usize,
        dropped: &mut Vec<crate::environment::ItemStack>,
        where_it_fell: crate::world::Position,
        rng: &mut impl rand::Rng,
    ) -> u32 {
        let condition = self.world.climate.how_fat_the_beasts_are();
        let mut joints_on_it = 0u32;
        dropped.retain(|stack| {
            if crate::agents::storage_integration::butchered_item_id(&stack.material_id) == "meat" {
                joints_on_it += ((stack.quantity as f32 * condition).round() as u32).max(1);
                false
            } else {
                true
            }
        });
        if joints_on_it == 0 {
            return 0;
        }

        let now = self.current_turn;
        let cut = self.what_a_turn_of_cutting_takes_off(agent_index, rng).min(joints_on_it);
        let mut joints = crate::agents::InventoryItem::new_with_weight(
            "meat".to_string(),
            cut,
            Self::WHAT_A_JOINT_WEIGHS,
        );
        joints.food_data = self
            .food_database
            .create_food_data(&crate::world::ItemType::Meat, now);
        if let Some(quality) = self.population.agents[agent_index]
            .how_well_made_is_what_i_work_this_trade_with(
                crate::agents::skills::SkillType::Leatherworking,
            )
        {
            joints.quality = Some(quality);
        }
        let took = self.take_what_fits(agent_index, &joints);

        // And the sinew, which comes out with the first joints: a length of
        // tendon for every few joints on the beast, the strongest of the
        // natural bindings (`LASHING_FROM_SINEW`).
        let sinew = crate::agents::InventoryItem::new_with_weight(
            "sinew".to_string(),
            joints_on_it.div_ceil(Self::JOINTS_TO_A_LENGTH_OF_SINEW),
            0.1,
        );
        self.take_what_fits(agent_index, &sinew);

        let left = joints_on_it - took;
        if let Some(carcass) = self.world.a_carcass_lies_here(where_it_fell, left, now) {
            self.world.resources[carcass].killed_by = Some(self.population.agents[agent_index].id);
            let knows = &mut self.population.agents[agent_index].exploration_knowledge;
            knows.discover_resource(where_it_fell, crate::world::ResourceType::Meat, now);
            knows.saw_it_again(where_it_fell, left, now);
            knows.found_some_at(where_it_fell);
        }
        if took > 0 && self.population.agents[agent_index]
            .how_much_my_tools_bring_back(crate::agents::skills::SkillType::Leatherworking)
            > 1.0
        {
            self.population.agents[agent_index]
                .wear_what_i_worked_with(crate::agents::skills::SkillType::Leatherworking);
        }
        left
    }

    /// Counts the skins that came off a carcass (#444), for the measurement
    /// of who goes after what for a coat. It changes nothing.
    pub(in crate::analytics) fn count_the_skins(
        &mut self,
        species: &crate::environment::AnimalSpecies,
        butchered: &[crate::agents::InventoryItem],
    ) {
        for item in butchered {
            if matches!(item.item_id.as_str(), "hides" | "leather" | "wool") {
                *self
                    .world
                    .skins_off_carcasses
                    .entry(format!("{} {}", species.id, item.item_id))
                    .or_insert(0) += item.quantity as u64;
            }
        }
    }

    fn butcher(
        &self,
        dropped: &[crate::environment::ItemStack],
        with_a_knife: f32,
    ) -> Vec<crate::agents::InventoryItem> {
        use crate::agents::InventoryItem;

        let current_turn = self.current_turn;

        // And how much there was on it to begin with, which is a question
        // about the time of year - see `Climate::how_fat_the_beasts_are`.
        let condition = self.world.climate.how_fat_the_beasts_are();

        dropped
            .iter()
            .map(|stack| {
                let off_the_carcass = ((stack.quantity as f32 * with_a_knife * condition).round()
                    as u32)
                    .max(1);
                let item_id =
                    crate::agents::storage_integration::butchered_item_id(&stack.material_id)
                        .to_string();
                let food_data = crate::agents::storage_integration::id_to_item_type(&item_id)
                    .filter(|item_type| item_type.is_consumable())
                    .and_then(|item_type| {
                        self.food_database.create_food_data(&item_type, current_turn)
                    });

                // Two kilos is what an animal drop weighs unless something
                // else says otherwise
                let mut item =
                    InventoryItem::new_with_weight(item_id, off_the_carcass, Self::WHAT_A_JOINT_WEIGHS);
                item.food_data = food_data;

                // And how good it is, which the caller decided when it read
                // the flake in the hand. A hide is the first thing in this
                // model whose worth is set by somebody's work rather than by
                // its own making, and it is the thing a coat is cut from -
                // so this is where the specification's "same clothing items
                // but of differing quality" actually starts.
                item.quality = stack.quality;
                item
            })
            .collect()
    }

    /// How often a throw tells, for somebody with no skill and no spear.
    ///
    /// Everything else - the hand, the shaft, being up on a horse - is added
    /// to this. It was six in ten, which made hunting a matter of finding an
    /// animal rather than of killing one.
    /// The biggest thing a thrown stone brings down.
    ///
    /// Rabbits, birds and the like sit at ten to fifteen health in the fauna
    /// tables; a deer is thirty and upwards. So the line falls between them,
    /// and above it "hunting any larger animal requires at least a spear".
    const AS_BIG_AS_A_STONE_WILL_KILL: f32 = 20.0;

    /// Whether this one could bring that down with what it is carrying.
    ///
    /// The decision layer and the executor were asking two different questions
    /// and getting two different answers. `worth_hunting` asked
    /// `equipment.get_weapon()`, which is the equipment slot; the executor
    /// asked `what_i_have_to_work_with(Hunting)`, which is the pack. So an
    /// agent decided to hunt, walked to the animal, threw the turn away and
    /// was refused - **589 hunts in 599 over six worlds**, every one of them
    /// "no spear in hand". Two spellings of one question is how this project
    /// has lost measurements before, so there is now one.
    pub(in crate::analytics) fn could_bring_it_down(
        agent: &crate::agents::Agent,
        species: &crate::environment::AnimalSpecies,
    ) -> bool {
        species.health <= Self::AS_BIG_AS_A_STONE_WILL_KILL
            || agent
                .what_i_have_to_work_with(crate::agents::skills::SkillType::Hunting)
                .is_some()
    }

    const A_THROW_THAT_TELLS: f32 = 0.3;

    /// What a throw that tells takes off an animal, for each point of the
    /// arm that threw it and of the point it carried.
    ///
    /// A throw took a third of whatever it hit, so every animal from a
    /// rabbit to a mammoth went down to three throws that told and the point
    /// counted only towards whether one told. "A wooden spear is enough, but
    /// should take several attacks to kill the animal, depending on the size
    /// of the animal. A flint spear should reduce the number of attacks."
    /// Sized so that an ordinary grown arm (strength 1.0; the brave are
    /// 1.3) with a flint spear still takes about the three it always took
    /// for a cow or a boar, or four once it is worn - which is most of the
    /// meat a hunt brings in - two for a deer and nine for a mammoth; a
    /// sharpened stick three for a deer and five for a cow, and a thrown
    /// stone about three for a rabbit (#329).
    pub(in crate::analytics) const WHAT_AN_ARM_PUTS_BEHIND_A_THROWN_POINT: f32 = 17.0;

    /// What a throw that tells takes off an animal, from an arm of this
    /// strength with a point of this worth (`how_fast_my_tools_make_this_go`
    /// for Hunting: a stone 0.3, a sharpened stick 1.4, a flint spear 2.0).
    pub(in crate::analytics) fn what_a_throw_takes_off(strength: f32, point: f32) -> f32 {
        Self::WHAT_AN_ARM_PUTS_BEHIND_A_THROWN_POINT * strength * point
    }

    /// How often a throw from this one tells: the hand that throws it, what is
    /// in the hand, and being up on a horse.
    ///
    /// Asked where the throw is made and where the hunt is weighed, so that
    /// what a hunter expects of a hunt is what the hunt gives him. Never under
    /// a tenth, which is the floor a man with no skill and nothing in his
    /// hand still has, and never over nine in ten.
    pub(in crate::analytics) fn how_often_a_throw_tells(
        agent: &crate::agents::Agent,
        carrying_a_weapon: bool,
    ) -> f32 {
        let hunting_skill = agent
            .skills
            .get_skill_if_exists(crate::agents::skills::SkillType::Hunting)
            .map(|s| s.level)
            .unwrap_or(-10);
        // A spear in the hand, which is the whole of stone-age hunting.
        // `carrying_a_weapon` is the older flag and still counts; what is in
        // the pack counts for more, and counts for less as it wears.
        let spear = agent.how_fast_my_tools_make_this_go(crate::agents::skills::SkillType::Hunting);
        let carried_flag: f32 = if carrying_a_weapon { 0.2 } else { 0.0 };
        let weapon_bonus = carried_flag.max((spear - 1.0) * 0.25);
        let mount_bonus = agent.transport.mounted_combat_bonus();

        (Self::A_THROW_THAT_TELLS + (hunting_skill as f32 * 0.03) + weapon_bonus + mount_bonus)
            .clamp(0.1_f32, 0.9_f32)
    }

    /// How often a throw that misses puts the shaft somewhere you have to go
    /// and get it.
    ///
    /// Half. A spear is not spent by being thrown, it is mislaid by it, and
    /// the difference between those two is a walk.
    const HOW_OFTEN_A_MISS_LOSES_THE_SHAFT: f64 = 0.5;

    /// What a throw costs, whether or not it lands.
    ///
    /// Hunting is walking, waiting, and throwing, and most of it comes to
    /// nothing. Three or four throws to bring a deer down at twenty-two apiece
    /// is a morning's work for a morning's meat.
    const WHAT_A_THROW_COSTS: f32 = 22.0;

    /// How far an agent will go after prey it has spotted.
    ///
    /// Short on purpose. Crossing the map for a sheep costs more than the
    /// skin is worth: at thirty tiles hunting took a seventh of the
    /// population and returned no more warmth than not hunting at all.
    const HUNT_SEARCH_RADIUS: f32 = 12.0;

    /// The nodes within `reach` cells either way of `from` that this agent
    /// knows are there, in list order.
    ///
    /// What it can see from here, what it remembers, what it can smell and
    /// what is under its hand - and nothing else. Every search for somewhere
    /// to go read the whole map, so a man knew where every berry within sixty
    /// paces was whether or not he had ever been that way, and a blind man
    /// knew it as well as anybody. Now the ground an agent goes after is
    /// ground it has some reason to think is there:
    ///
    /// - **in sight**: within `Agent::sight_range` of where it stands, the
    ///   same circle the exploration pass looks over;
    /// - **remembered**: a place in its `known_resources`, whether it saw the
    ///   thing itself or was told - which is what makes being told worth
    ///   anything;
    /// - **smelled**: the source of a food or water smell it is picking up;
    /// - **to hand**: the tile it is on and the four beside it.
    ///
    /// Remembering a place is not remembering what is on it now: whoever asks
    /// still reads the node as it stands, so an agent walking to a patch it
    /// remembers finds the patch as it is. What it cannot do is set out for
    /// something it has never had any way of knowing about.
    pub(in crate::analytics) fn nodes_this_one_knows_of(
        &self,
        agent: &crate::agents::Agent,
        from: crate::world::Position,
        reach: u32,
    ) -> Vec<usize> {
        use crate::agents::senses::ScentType;
        use crate::world::Position;

        let sight = agent.sight_range();
        let within_reach = |at: &Position| {
            (at.x - from.x).unsigned_abs() <= reach && (at.y - from.y).unsigned_abs() <= reach
        };

        // What is in view, and to hand
        let mut known: Vec<usize> = self
            .world
            .node_numbers_near(from, reach.min(sight.max(1)))
            .into_iter()
            .filter(|&number| {
                let at = self.world.resources[number].position;
                let (dx, dy) = ((at.x - from.x) as i64, (at.y - from.y) as i64);
                dx.abs() + dy.abs() <= 1 || dx * dx + dy * dy <= (sight as i64) * (sight as i64)
            })
            .collect();

        // What it remembers.
        //
        // **Only the band it could reach, and straight into the list.** This
        // read every place the agent had ever filed, near or far, and asked
        // for each one in reach with a list of its own; it is asked a dozen
        // times a turn by everybody weighing a need (#290). Places are filed
        // west to east, so the ones between the near and far edges of the
        // reach are one run of the file, and the rest of the run's test is
        // the same test as before.
        let reach_across = i64::from(reach).min(i64::from(i32::MAX));
        let west = (i64::from(from.x) - reach_across).max(i64::from(i32::MIN)) as i32;
        let east = (i64::from(from.x) + reach_across).min(i64::from(i32::MAX)) as i32;
        for at in agent
            .exploration_knowledge
            .known_resources
            .range(Position::new(west, i32::MIN)..=Position::new(east, i32::MAX))
            .map(|(at, _)| at)
            .filter(|at| within_reach(at))
        {
            self.world.add_the_node_numbers_on(*at, &mut known);
        }

        // And what it can smell
        for scent in agent.senses.smell.detected_scents.iter().filter(|scent| {
            matches!(scent.scent_type, ScentType::Food | ScentType::Water)
        }) {
            let at = Position::new(scent.source_position.0, scent.source_position.1);
            if within_reach(&at) {
                self.world.add_the_node_numbers_on(at, &mut known);
            }
        }

        known.sort_unstable();
        known.dedup();

        // **And only what it could walk to.** A spring or a fishing place on
        // the far bank of a river is in sight, and is remembered, and is no
        // use to somebody with no way over: they set out for it and walked at
        // the water (#321).
        let here = (from.x, from.y);
        known.retain(|&number| {
            let at = self.world.resources[number].position;
            self.world.can_walk_between(here, (at.x, at.y))
        });

        // **Nor somebody else's kill** (#374), which is theirs to give away
        // or pay to have carried and not anybody's who happens past it.
        known.retain(|&number| self.may_i_cut_from(agent, &self.world.resources[number]));
        known
    }

    /// Whether this one may take meat off this carcass.
    ///
    /// Anybody may, as they always could, until its killer takes people on to
    /// carry it home for a share. From then until the carrying is over it is
    /// his: the killer and his kin, whoever he told of it (which is giving it
    /// away), whoever is carrying it, and anybody starving, since a band feeds
    /// the man with nothing.
    ///
    /// A claim from the moment of the kill was tried, for the five days a
    /// carcass lies and for the first day. Over forty settlements in two
    /// years the crows had 324 joints of 1,060 and 334 of 995, against 247 of
    /// 1,020 with no claim - more, but within what one world differs from
    /// another (t 0.70 and 0.85, paired by world). A claim made by having it
    /// carried is kept because it takes nothing from a passer-by but what is
    /// being carried home: 290 of 978, t 0.50 (#374).
    pub(in crate::analytics) fn may_i_cut_from(
        &self,
        agent: &crate::agents::Agent,
        node: &crate::world::ResourceNode,
    ) -> bool {
        let Some(whose) = node.killed_by else {
            return true;
        };
        let at = (node.position.x, node.position.y);
        let being_carried_for_him = self.population.agents.iter().any(|other| {
            other
                .working_for
                .as_ref()
                .is_some_and(|hire| hire.by == whose && hire.from_and_to().0 == at)
        });
        !being_carried_for_him
            || agent.may_i_use(&crate::world::Belongs::To(whose)).is_mine_to_use()
            || agent.exploration_knowledge.who_told_me.contains_key(&node.position)
            || agent.working_for.as_ref().is_some_and(|hire| hire.from_and_to().0 == at)
            || agent.state.is_starving()
    }

    /// Bring every place this agent remembers up to today, before it makes up
    /// its mind.
    ///
    /// What an agent sees, smells or has to hand is always near somebody -
    /// itself - so it is never asleep. What it remembers can be anywhere, and
    /// a node far enough from everybody sleeps (`world::sleeping`): read as it
    /// stands, it is what it was when it fell asleep. The search for the best
    /// food anywhere goes as far as memory does, so a man could set out for a
    /// patch that had borne since, or pass one that had since fallen bare,
    /// on a stale reading no world without sleep would ever have given him.
    /// Woken first, it is read as it would have stood. See ISSUES_FOUND #251.
    pub(in crate::analytics) fn wake_what_this_one_remembers(&mut self, agent_index: usize) {
        let Some(agent) = self.population.agents.get(agent_index) else {
            return;
        };
        let remembered: Vec<crate::world::Position> = agent
            .exploration_knowledge
            .known_resources
            .keys()
            .copied()
            .collect();
        self.world.wake_the_nodes_at(remembered);
    }

    /// Every node within `reach` of `from` that this agent knows is there, in
    /// list order. See `nodes_this_one_knows_of`.
    pub(in crate::analytics) fn nodes_known_to<'a>(
        &'a self,
        agent: &crate::agents::Agent,
        from: crate::world::Position,
        reach: u32,
    ) -> impl Iterator<Item = &'a crate::world::ResourceNode> + 'a {
        self.nodes_this_one_knows_of(agent, from, reach)
            .into_iter()
            .map(move |number| &self.world.resources[number])
    }

    /// Position of the closest resource within `radius` walking steps that the
    /// agent knows of and has some use for
    fn nearest_resource_within(
        &self,
        agent: &crate::agents::Agent,
        position: (i32, i32, i32),
        radius: u32,
        wanted: impl Fn(&crate::world::ResourceNode) -> bool,
    ) -> Option<crate::world::Position> {
        use crate::world::Position;

        let from = Position::new(position.0, position.1);

        self.nodes_known_to(agent, from, radius)
            .filter(|resource| resource.anything_to_take() && wanted(resource))
            .map(|resource| (resource.position, from.distance_to(&resource.position)))
            .filter(|(_, distance)| *distance <= radius)
            .min_by_key(|(_, distance)| *distance)
            .map(|(position, _)| position)
    }

    /// Whether asking to gather this, here, could come to anything at all.
    ///
    /// "No food sources nearby" was **ten thousand refused turns a world** and
    /// "inventory full" another five thousand - between them more than half of
    /// everything a settlement ever got refused. Both come from the same
    /// place: several of the paths that produce a `Gather` cannot see the
    /// world at all. `generate_action_for_drive` is a static table that maps
    /// Sustenance to "gather food" and Industry to "gather generic" with no
    /// notion of whether there is any food or any wood within a day's walk.
    ///
    /// So the question gets asked once, here, on the way past - and a drive
    /// that cannot be answered stands aside and lets the next one have the
    /// turn, which is the same doctrine `how_this_agent_answers` already runs
    /// on.
    fn could_this_gather_come_to_anything(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
        named: &str,
    ) -> bool {
        // Somebody who is actually making a thing is exempt from the pack
        // questions below. He is not hoarding, he is short two stone for a
        // knife, and `Errand::to_make` is where the model already says so.
        let on_a_making = agent
            .errand
            .as_ref()
            .is_some_and(|errand| errand.to_make.is_some());
        self.could_this_gather_come_to_anything_for(agent, agent_position, named, on_a_making)
    }

    /// The same, for a gather that is a step towards making something.
    ///
    /// A full pack is not a reason to leave a knife unmade: what is gathered
    /// for a making is put in the pack ahead of whatever is worth least in it
    /// (`set_down_to_make_room`). Asked of somebody who has not yet taken the
    /// making on as an errand, the pack questions refused it - most packs run
    /// full, and stone is five to the unit - so a man without a knife stood
    /// over a seam he could not take a flake from, every time (#332).
    pub(in crate::analytics) fn could_this_gather_come_to_anything_for(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
        named: &str,
        on_a_making: bool,
    ) -> bool {
        use crate::world::{Position, ResourceType};

        let Some(wanted) = Self::what_a_gather_asks_for(named) else {
            // Not a word this world knows. The executor will refuse it, and
            // there is no sense spending the turn finding that out.
            return false;
        };

        // Water is drunk rather than carried off, and a full waterskin is an
        // answer to thirst on ground with no stream on it. Both of the checks
        // below would be wrong about it.
        if wanted == ResourceType::Water {
            return true;
        }

        // A pack with no room in it. Five thousand refused turns a world were
        // somebody asking for another armful with their arms already full.
        //
        // Unless it is food, in which case the pack is not the reason to stay
        // where you are. A full pack is full of something, and food is worth
        // more than what it is full of: the stone goes on the grass and the
        // crop goes in - see `set_down_what_is_worth_less_than_food`. Where
        // there is nothing anybody would set down, what will not go in the
        // pack goes in the mouth - see the tail of `gathering`. Either way
        // the trip is worth making, and this gate used to stop the decision
        // before the executor could do either, so a starving man with a full
        // pack did not walk to the bush at all.
        let food_is_the_point = wanted == ResourceType::Food;

        // And for a making, only if there is something to put down to make
        // the room: a pack full of food is full, making or not, and a stone
        // asked for into it came back "Inventory full" 2,130 times in a year
        // on one world (#332).
        let room = agent.inventory.weight_capacity_remaining();
        let one = Self::what_one_of_these_weighs(wanted);
        if !food_is_the_point
            && room < one
            && (!on_a_making || room + agent.room_i_could_make(&agent.what_my_makings_want()) < one)
        {
            return false;
        }

        // A material this one already has a working stock of, or has no use
        // for at all.
        //
        // Both questions are asked here because every way of deciding to
        // gather anything comes through this gate, and both had no answer
        // anywhere. Measured over eight seeded world-years, sampling every
        // living pack once a day: **a pack holds 17.4 units and carries 15.7,
        // and 89.2% of them had under five units of room.** What was in them
        // was not food - wood was 25.7% of all the weight anybody carried and
        // iron 9.4%, against about a third for everything edible put
        // together. A people who cannot smelt were each carrying half a
        // pack's worth of iron ore about with them for life.
        //
        // And nothing capped it. `WHAT_A_WORKING_STOCK_IS` is twelve, counted
        // in items, and it governs only the top-up branch; twelve wood at two
        // units each is **twenty-four units of weight, more than the whole
        // pack holds**. Two numbers about the same pack that had never been
        // compared, which is this project's recurring defect in the plainest
        // form it has yet taken.
        //
        // The consequence was not hoarding for its own sake. It was that
        // every one of 4,983 sampled moments where somebody needed stone or
        // wood for a tool - every single one, without exception - found the
        // pack too full to take it, so `Excavate` was refused 9,952 times out
        // of 10,014 and nobody could dig the store that would have held the
        // food.
        //
        // Somebody who is actually making a thing is exempt - see above.
        if !food_is_the_point && !on_a_making {
            let knows = |step: &crate::environment::making::Making| agent.knows_how_to(step);

            if !crate::environment::making::is_this_any_use_to(named, &knows) {
                return false;
            }

            if agent.how_many_i_have(named) as f32 * Self::what_one_of_these_weighs(wanted)
                >= Self::what_a_working_stock_weighs(agent)
            {
                return false;
            }
        }

        let here = Position::new(agent_position.0, agent_position.1);
        let now = self.current_turn;
        let after_anything_edible = wanted == ResourceType::Food;

        self.nodes_known_to(agent, here, Self::FORAGE_RADIUS).any(|resource| {
            if !resource.anything_to_take() {
                return false;
            }
            if here.distance_to(&resource.position) > Self::FORAGE_RADIUS {
                return false;
            }
            // Ground this one has already stripped and has no reason to think
            // has grown back
            if agent
                .exploration_knowledge
                .is_it_picked_out(resource.position, now)
            {
                return false;
            }

            resource.resource_type == wanted
                || (after_anything_edible
                    && Self::edible_item_for(resource.resource_type).is_some())
        })
    }

    /// What one of a thing weighs once it is in a pack.
    ///
    /// One table, because it was two and they disagreed. The executor charged
    /// **five for a stone, eight for iron, two for wood** and the decision
    /// asked only whether there was `AS_MUCH_AS_ONE_TRIP_WEIGHS` - a flat
    /// **one** - of room. So a pack with a unit and a half of space left
    /// passed the gate for stone and was refused by `take_what_fits` the
    /// instant the turn was spent, and passed it again the next turn, and the
    /// next, for the rest of that agent's life.
    ///
    /// Measured over eight seeded world-years: `Gather: Inventory full -
    /// cannot carry more` was **241,191 refusals, 79.7% of every refusal in
    /// the model**, against 23,293 person-days - **better than ten of the
    /// forty-eight turns in everybody's day, spent asking for something the
    /// executor was always going to refuse.** This is the same fault as #243
    /// with different numbers on it: one question answered in two places that
    /// do not agree.
    pub(in crate::analytics) fn what_one_of_these_weighs(
        what: crate::world::ResourceType,
    ) -> f32 {
        use crate::world::ResourceType;

        match what {
            ResourceType::Wood => 2.0,  // Wood is light but bulky
            ResourceType::Stone => 5.0, // Stone is heavy
            ResourceType::Iron => 8.0,  // Iron is very heavy
            ResourceType::Food => crate::agents::provision::WHAT_A_HANDFUL_OF_FOOD_WEIGHS,
            ResourceType::Meat => Self::WHAT_A_JOINT_WEIGHS,
            _ => 1.0,
        }
    }

    /// Something worth taking while this one is standing here anyway.
    ///
    /// The whole of "make the trip pay". Three things have to be true and each
    /// is doing work. It has to be **underfoot or a pace away**, because the
    /// premise is that the walk has already been paid for - a thing nine paces
    /// off is a trip, not a top-up. It has to be something that **keeps**, so
    /// that a load put by is still a load in a fortnight; there is no sense
    /// carrying home a fortnight of berries. And this one has to hold **less
    /// than a working stock** of it already, or every agent in the world spends
    /// its life at a woodpile.
    ///
    /// Salt is the case that shows why it matters: a salt flat is a long walk
    /// and salt keeps for ever, so taking one lot is throwing away the walk.
    fn what_i_should_take_while_i_am_here(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<String> {
        use crate::world::Position;

        let here = Position::new(agent_position.0, agent_position.1);
        let now = self.current_turn;

        self.nodes_known_to(agent, here, Self::ALREADY_STANDING_HERE)
            .filter(|resource| resource.anything_to_take())
            .filter(|resource| here.distance_to(&resource.position) <= Self::ALREADY_STANDING_HERE)
            .filter(|resource| {
                !agent
                    .exploration_knowledge
                    .is_it_picked_out(resource.position, now)
            })
            .filter_map(|resource| Self::gathered_as(resource.resource_type))
            .filter(|named| Self::does_it_keep(named))
            .find(|named| {
                agent.how_many_i_have(named) < Self::WHAT_A_WORKING_STOCK_IS
                    && self.could_this_gather_come_to_anything(agent, agent_position, named)
            })
            .map(|named| named.to_string())
    }

    /// Whether a load of this is still a load in a fortnight.
    ///
    /// Deliberately not "is it food": greens and roots go off and stone does
    /// not, and the question here is about keeping rather than about eating.
    fn does_it_keep(named: &str) -> bool {
        matches!(
            named,
            "wood" | "stone" | "salt" | "clay" | "flax" | "cotton" | "iron"
        )
    }

    /// How far off still counts as being here. A thing underfoot or a pace
    /// away costs nothing to pick up; a thing nine paces off is a trip.
    const ALREADY_STANDING_HERE: u32 = 1;

    /// How much of a keeping thing is enough to stop topping up.
    ///
    /// Enough wood for several fires rather than one, and enough salt to see a
    /// winter's meat put by. Above this an agent has better things to do than
    /// stand at a woodpile.
    ///
    /// Counted in items, which is why it wants the weight-denominated
    /// companion below rather than a bigger number: twelve is right for salt
    /// at one unit each and absurd for stone at five.
    const WHAT_A_WORKING_STOCK_IS: u32 = 12;

    /// The same question in the units the pack is actually kept in.
    ///
    /// A working stock is not a count, it is a share of what a person can
    /// carry - because the thing a stock competes with is supper, and supper
    /// is weighed. A third of the pack, so that two thirds are left for a
    /// day's food and the tools of a trade. On the pack this model gives a
    /// grown body that is about six units: three lengths of wood, or one
    /// stone and a little, which is what somebody walking about their own
    /// country would actually have on them.
    ///
    /// Read off the agent's own pack rather than named, so that a child, an
    /// injured man and somebody with a handcart each get the answer their own
    /// back gives - and so that this cannot drift away from the pack the way
    /// the count above did.
    pub(in crate::analytics) fn what_a_working_stock_weighs(
        agent: &crate::agents::Agent,
    ) -> f32 {
        agent.inventory.max_weight * Self::WHAT_SHARE_OF_A_PACK_MATERIALS_GET
    }

    /// How much of a pack a person will give up to what they are carrying for
    /// later, rather than to what they will eat tonight.
    const WHAT_SHARE_OF_A_PACK_MATERIALS_GET: f32 = 1.0 / 3.0;

    /// What a request to gather names, in the world's own terms.
    ///
    /// The only vocabulary `Gather` has. It lived inside the executor, where
    /// nothing that had to *decide* whether a gather was worth asking for
    /// could read it - and a vocabulary in one place that a second place has
    /// to guess at is how clay came to spawn in every world for a year with
    /// nobody able to pick any of it up.
    fn what_a_gather_asks_for(named: &str) -> Option<crate::world::ResourceType> {
        use crate::world::ResourceType;

        // "generic" is not a thing in the world. It is what the drive ladder
        // says when Industry wins and it cannot name what it wants, and it
        // comes out as a trip for timber.
        if named == "generic" {
            return Some(ResourceType::Wood);
        }

        // Everything else is the inverse of `gathered_as`, walked rather than
        // written out again.
        //
        // This was a second hand-written list, and `gathered_as` claims in its
        // own docstring to be "the same vocabulary `Gather` answers to, kept
        // here so that the decision and the executor cannot drift apart". They
        // drifted apart three times. Its own comments record two of them:
        // grain, which "fell through to unknown resource type and failed" so
        // that a people who had never handled grain had none to sow; and clay,
        // which "has been spawning on every riverbank and every marsh in every
        // world since the project began and no agent could ever pick any of it
        // up: it was missing from this list."
        //
        // The third was **herbs**, and it cost the whole of the treatment
        // machinery. `Action::Gather { resource_type: "herbs" }` is what an
        // ill agent with an empty pack is sent to do, Rest wins the turn for
        // 194 of 426 ill person-samples, and every one of those turns came
        // back "Unknown resource type: herbs". Measured across twelve worlds
        // and 5,327 person-samples: **not one person ever held a remedy**,
        // with seven thousand bearing herb patches on the maps and the nearest
        // one a median twelve paces away. See ISSUES_FOUND.md #163 and #166.
        //
        // A list cannot fail this way if there is only one of it.
        ResourceType::all()
            .into_iter()
            .find(|what| Self::gathered_as(*what) == Some(named))
    }

    /// Bring everybody alive to the nearest dry ground to the middle of the
    /// country, and say where that was.
    ///
    /// People are spawned standing at (0, 0), which on the half-kilometre test
    /// map is a corner of a small country and on the hundred square
    /// kilometres (`WorldConfig::big_enough_for_an_ecology`) is a corner five
    /// kilometres from the middle, often in water. A people founding a
    /// settlement on the big map starts here instead, with the whole country
    /// round it. The nearest open grass or meadow, looked for in rings outward
    /// from the middle, so the answer is the same for the same map; or, on a
    /// map with none, the nearest ground that can be stood on.
    ///
    /// **Open country, not merely dry ground.** While terrain was drawn tile
    /// by tile at random, every kind of ground was within a few paces of
    /// every other and any dry tile would do. Smooth country has mountain
    /// ranges kilometres across, and the middle of the big map fell in one on
    /// four seeds of five: a people put down there would start a long walk
    /// from anything that grows. Grass and meadow are where food grows and
    /// what a plough takes, so that is where a people arriving would stop
    /// (#315). With woods in reach, too - trees to sleep under out of the
    /// rain, within the walk a sleeper takes to get under them, and wood to
    /// burn: on one fresh world a people that stopped in the middle of a plain
    /// died of the weather the month winter came, eleven of twelve. And with
    /// fresh water in reach, for drinking and for fish: fish is what dries
    /// and keeps, and a people put down among greens and roots with the
    /// river forty cells off filled a quarter of the store a riverside people
    /// did by midsummer, and never once opened the gate for a child in its
    /// first year.
    ///
    /// **And with a living in reach.** Woods and water tiles nearby were not
    /// enough: what a people needs from the country round it is wood, stone,
    /// plant food, fish and springs, all within a forage. So the place is the
    /// nearest open ground with all of those
    /// (`WHAT_A_LIVING_NEEDS_IN_REACH`). Where nowhere has all of it, it is
    /// the place with most of what it is shortest of. The rules above only
    /// come back on a map with no open ground at all (#316).
    pub fn bring_everybody_to_the_middle(&mut self) -> (i32, i32) {
        let middle = (
            self.world.grid.width as i32 / 2,
            self.world.grid.height as i32 / 2,
        );
        let furthest = middle.0.max(middle.1);
        let open_country = |simulation: &Self, x: i32, y: i32| {
            simulation
                .world
                .grid
                .get_tile(&crate::world::Position::new(x, y))
                .map(|tile| tile.terrain.can_be_tilled())
                .unwrap_or(false)
        };
        let nearest = |simulation: &Self, will_do: &dyn Fn(&Self, i32, i32) -> bool| {
            for ring in 0..=furthest {
                for dx in -ring..=ring {
                    for dy in -ring..=ring {
                        if dx.abs() != ring && dy.abs() != ring {
                            continue;
                        }
                        if will_do(simulation, middle.0 + dx, middle.1 + dy) {
                            return Some((middle.0 + dx, middle.1 + dy));
                        }
                    }
                }
            }
            None
        };
        let in_reach = |simulation: &Self, x: i32, y: i32, kind: crate::world::TerrainType| {
            let reach = Self::NEAR_ENOUGH_TO_SLEEP_WITH_THE_OTHERS;
            (-reach..=reach).any(|dx| {
                (-reach..=reach).any(|dy| {
                    simulation
                        .world
                        .grid
                        .get_tile(&crate::world::Position::new(x + dx, y + dy))
                        .is_some_and(|tile| tile.terrain.terrain_type == kind)
                })
            })
        };
        let woods_in_reach = |s: &Self, x: i32, y: i32| in_reach(s, x, y, crate::world::TerrainType::Forest);
        let water_in_reach = |s: &Self, x: i32, y: i32| in_reach(s, x, y, crate::world::TerrainType::Water);
        // On scattered ground, where everything is within a pace or two, the
        // nearest dry ground, as it always was (`TerrainStyle`).
        if self.world.terrain_style == crate::world::TerrainStyle::Scattered {
            let at = nearest(self, &|s, x, y| s.is_passable_tile(x, y)).unwrap_or(middle);
            for agent in self.population.agents.iter_mut().filter(|agent| agent.state.is_alive) {
                agent.state.position = (at.0, at.1, agent.state.position.2);
            }
            return at;
        }
        let at = self
            .where_a_living_is_in_reach(middle)
            .or_else(|| {
                nearest(self, &|s, x, y| {
                    open_country(s, x, y)
                        && s.is_passable_tile(x, y)
                        && woods_in_reach(s, x, y)
                        && water_in_reach(s, x, y)
                })
            })
        .or_else(|| {
            nearest(self, &|s, x, y| {
                open_country(s, x, y) && s.is_passable_tile(x, y) && woods_in_reach(s, x, y)
            })
        })
        .or_else(|| nearest(self, &|s, x, y| open_country(s, x, y) && s.is_passable_tile(x, y)))
        .or_else(|| nearest(self, &|s, x, y| s.is_passable_tile(x, y)))
        .unwrap_or(middle);
        for agent in self.population.agents.iter_mut().filter(|agent| agent.state.is_alive) {
            agent.state.position = (at.0, at.1, agent.state.position.2);
        }
        at
    }

    /// What a people arriving needs within a forage of where it stops, as
    /// counts of what grows or lies there: wood, stone, plant food, fish and
    /// fresh water.
    ///
    /// About what lay within a forage of anywhere on the old scattered map,
    /// where every kind of ground was a few paces from every other. Smooth
    /// country gathers each of those into a region of its own. A people put
    /// down on open grass with little of the first two in reach wore out the
    /// handaxes it arrived with and could not make more: no stone for the
    /// edge, no wood for the haft. After that nobody could cut wood, dig a pit
    /// or raise a roof, and on four worlds of four the store never reached
    /// half of what the gate for a child asks (#316).
    pub(crate) const WHAT_A_LIVING_NEEDS_IN_REACH: [(&'static str, u32); 5] = [
        ("wood", 10),
        ("stone", 6),
        ("plants", 100),
        ("fish", 15),
        ("springs", 5),
    ];

    /// The nearest open, dry ground to `middle` with everything in
    /// `WHAT_A_LIVING_NEEDS_IN_REACH` within a forage of it; or, if nowhere
    /// has all of it, the place with most of what it is shortest of.
    /// `None` only on a map with no open ground at all.
    fn where_a_living_is_in_reach(&self, middle: (i32, i32)) -> Option<(i32, i32)> {
        use crate::world::ResourceType;

        let (w, h) = (self.world.grid.width as i32, self.world.grid.height as i32);
        let kind = |what: ResourceType| -> Option<usize> {
            match what {
                ResourceType::Wood => Some(0),
                ResourceType::Stone => Some(1),
                ResourceType::Fish => Some(3),
                ResourceType::Water => Some(4),
                other if other.is_it_food() && other != ResourceType::Meat => Some(2),
                _ => None,
            }
        };
        // A running total over the map for each, so any square's count is
        // four lookups.
        let side = (w + 1) as usize;
        let mut sums = vec![vec![0u32; side * (h + 1) as usize]; 5];
        for node in &self.world.resources {
            let (x, y) = (node.position.x, node.position.y);
            if x < 0 || y < 0 || x >= w || y >= h {
                continue;
            }
            if let Some(k) = kind(node.resource_type) {
                sums[k][(y + 1) as usize * side + (x + 1) as usize] += 1;
            }
        }
        for table in sums.iter_mut() {
            for y in 1..=h as usize {
                for x in 1..=w as usize {
                    table[y * side + x] +=
                        table[(y - 1) * side + x] + table[y * side + x - 1] - table[(y - 1) * side + x - 1];
                }
            }
        }
        // A forage is a walk of `FORAGE_RADIUS` paces, a diamond on the grid.
        // A square of the same area stands in for it, so the running totals
        // can count it.
        let reach = (Self::FORAGE_RADIUS as f32 / std::f32::consts::SQRT_2).round() as i32;
        let in_reach = |k: usize, x: i32, y: i32| -> u32 {
            let (x0, y0) = ((x - reach).max(0) as usize, (y - reach).max(0) as usize);
            let (x1, y1) = ((x + reach + 1).min(w) as usize, (y + reach + 1).min(h) as usize);
            let t = &sums[k];
            t[y1 * side + x1] + t[y0 * side + x0] - t[y0 * side + x1] - t[y1 * side + x0]
        };
        // How well a place answers the need it answers worst: 1 or more is
        // all of it.
        let how_well = |x: i32, y: i32| -> f32 {
            Self::WHAT_A_LIVING_NEEDS_IN_REACH
                .iter()
                .enumerate()
                .map(|(k, (_, wanted))| in_reach(k, x, y) as f32 / *wanted as f32)
                .fold(f32::MAX, f32::min)
        };

        // **And on the mainland.** Smooth country's rivers can close on
        // themselves round an island with no ford. On one world the middle's
        // best ground was on an island of 1,179 cells, and the people put
        // down there could only leave it by bolting from danger across the
        // water. Two never did, and starved walking at the river towards the
        // pits the others had dug on the far bank (#317). So a people
        // arrives on the largest piece of ground a foot can cross.
        let mainland = {
            let mut piece = vec![0u32; (w * h) as usize];
            let mut sizes = vec![0usize];
            for start in 0..(w * h) {
                let (sx, sy) = (start % w, start / w);
                if piece[start as usize] != 0 || !self.is_passable_tile(sx, sy) {
                    continue;
                }
                let id = sizes.len() as u32;
                sizes.push(0);
                piece[start as usize] = id;
                let mut to_look_at = vec![(sx, sy)];
                while let Some((x, y)) = to_look_at.pop() {
                    sizes[id as usize] += 1;
                    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let (nx, ny) = (x + dx, y + dy);
                        if nx < 0 || ny < 0 || nx >= w || ny >= h {
                            continue;
                        }
                        let i = (ny * w + nx) as usize;
                        if piece[i] == 0 && self.is_passable_tile(nx, ny) {
                            piece[i] = id;
                            to_look_at.push((nx, ny));
                        }
                    }
                }
            }
            let largest = (1..sizes.len()).max_by_key(|id| sizes[*id]).unwrap_or(0) as u32;
            move |x: i32, y: i32| piece[(y * w + x) as usize] == largest
        };

        let mut best: Option<((i32, i32), f32)> = None;
        for ring in 0..=middle.0.max(middle.1) {
            for dx in -ring..=ring {
                for dy in -ring..=ring {
                    if dx.abs() != ring && dy.abs() != ring {
                        continue;
                    }
                    let (x, y) = (middle.0 + dx, middle.1 + dy);
                    let open = self
                        .world
                        .grid
                        .get_tile(&crate::world::Position::new(x, y))
                        .is_some_and(|tile| tile.terrain.can_be_tilled());
                    if !open || !self.is_passable_tile(x, y) || !mainland(x, y) {
                        continue;
                    }
                    let score = how_well(x, y);
                    if score >= 1.0 {
                        return Some((x, y));
                    }
                    if best.is_none_or(|(_, so_far)| score > so_far) {
                        best = Some(((x, y), score));
                    }
                }
            }
        }
        best.map(|(at, _)| at)
    }

    /// Whether an agent can stand on this tile
    /// Shout if somebody has just been put where there is no map.
    ///
    /// Temporary: `Move: No passable route` is half of every refusal left in
    /// the model and every one of them is an agent standing off the grid.
    /// Four places move an agent and all four look guarded, so this asks them
    /// one at a time which is lying.
    fn is_passable_tile(&self, x: i32, y: i32) -> bool {
        use crate::world::Position;

        if x < 0
            || x >= self.world.grid.width as i32
            || y < 0
            || y >= self.world.grid.height as i32
        {
            return false;
        }

        let pos = Position::new(x, y);

        // What a body can stand on is the terrain's own question, and this is
        // the second place that answered it.
        //
        // It named `TerrainType::Water` and nothing else. `Terrain::is_walkable`
        // has said `Water | Sea => false` since the sea was split off from
        // fresh water, and this was never told - so the pathfinder walked
        // people into the sea and let them live there. Measured over one
        // settlement-year: **three of twelve people standing in salt water at
        // once**, one of them on the same sea tile from day 120 to day 190,
        // and 2,975 refusals of "No passable route toward destination
        // (standing on Sea, which is walkable, with 0 ways out)" - a man in a
        // one-cell pocket of sea, ringed by fresh water this function does
        // refuse, boxed in for the rest of his life. He cannot walk to food or
        // to the store. He starves where he is standing. See ISSUES_FOUND #227.
        //
        // Asked of the terrain now, so that adding a terrain cannot make this
        // wrong again. This only governs where a foot may be *put*: somebody
        // already standing somewhere they should not be can still step off,
        // because it is the candidate that is asked about and not the ground
        // underneath them.
        if let Some(tile) = self.world.grid.get_tile(&pos) {
            if !tile.terrain.is_walkable() {
                return false;
            }
        }

        // A building is somewhere to go, not an obstacle: agents take shelter
        // by standing in one, so refusing to walk onto its tile makes shelter
        // unreachable by any route the pathfinder will take.
        //
        // **And so is one still going up.** A site used to block, as
        // scaffolding, and a settlement starts its shelters all round the
        // place it lives: traced through a winter, somebody stood on a
        // hillside between three burrows that had been begun and never
        // finished and a river on the fourth side, with **no way out of the
        // one tile they were on**, and spent 14,560 turns being refused a step
        // towards a larder eight paces away until they starved. A half-dug
        // burrow is a hole you can climb across, and a half-built house is a
        // floor. See ISSUES_FOUND #252.
        //
        // Which is why nothing here asks after buildings at all: it looked
        // the tile up in the whole list of them, on every step of every
        // search, to return `true` - the same answer as not asking (#288).

        // Resources sit on the ground rather than walling it off - a berry
        // patch or a stand of trees is somewhere to walk to, not around, and
        // treating them as solid cuts agents off from woodland shelter.
        true
    }

    /// Log simulation statistics
    fn log_statistics(&self) {
        info!("--- Turn {} Statistics ---", self.current_turn);
        info!("Population size: {}", self.population.agents.len());

        // Aggregate drive statistics
        let mut total_hunger = 0.0;
        let mut total_rest = 0.0;
        let mut total_curiosity = 0.0;

        for agent in &self.population.agents {
            if let Some(hunger) = agent.drives.get(DriveType::Hunger) {
                total_hunger += hunger.value;
            }
            if let Some(rest) = agent.drives.get(DriveType::Rest) {
                total_rest += rest.value;
            }
            if let Some(curiosity) = agent.drives.get(DriveType::Curiosity) {
                total_curiosity += curiosity.value;
            }
        }

        let agent_count = self.population.agents.len() as f32;
        if agent_count > 0.0 {
            info!("Average Hunger: {:.2}", total_hunger / agent_count);
            info!("Average Rest: {:.2}", total_rest / agent_count);
            info!("Average Curiosity: {:.2}", total_curiosity / agent_count);
        }
    }

    /// Update exposure damage for all agents based on weather and environmental conditions
    /// How close a predator has to be to an agent to try it
    const PREDATOR_STRIKE_RANGE: i32 = 3;

    /// Save simulation state to a file
    pub fn save<P: AsRef<Path>>(&self, path: P) -> std::io::Result<()> {
        // Create serializable state
        let state = SerializableSimulationState {
            world: self.world.clone(),
            agents: self.population.agents.clone(),
            current_turn: self.current_turn,
            population_stats: PopulationStatsSnapshot {
                total_births: self.population.stats.total_births,
                total_deaths: self.population.stats.total_deaths,
                total_abandonments: self.population.stats.total_abandonments,
            },
        };

        // Serialize to MessagePack (supports complex BTreeMap keys like Position)
        let bytes = rmp_serde::to_vec(&state)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;

        // Write to file
        let mut file = File::create(path)?;
        file.write_all(&bytes)?;

        info!("Simulation saved at turn {}", self.current_turn);
        Ok(())
    }

    /// Load simulation state from a file
    pub fn load<P: AsRef<Path>>(path: P) -> std::io::Result<Self> {
        // Read file
        let mut file = File::open(path)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;

        // Deserialize from MessagePack
        let state: SerializableSimulationState = rmp_serde::from_slice(&bytes)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;

        // Reconstruct Population
        let mut population = Population::new();
        population.agents = state.agents;
        population.current_turn = state.current_turn;
        population.stats.total_births = state.population_stats.total_births;
        population.stats.total_deaths = state.population_stats.total_deaths;
        population.stats.total_abandonments = state.population_stats.total_abandonments;

        // What is not saved and has to be put back: without the books of
        // species no animal or plant takes a turn. See ISSUES_FOUND #305.
        let mut world = state.world;
        world.animals.the_registry_back();
        world.plants.the_registry_back();

        // Reconstruct Simulation
        let sim = Simulation {
            world,
            population,
            current_turn: state.current_turn,
            renderer: None,
            autosave_config: None,
            last_autosave_turn: 0,
            food_database: FoodDatabase::default(),
            // A tally of this run, not of the saved one
            actions_taken: std::collections::BTreeMap::new(),
            actions_failed: std::collections::BTreeMap::new(),
            actions_failed_because: std::collections::BTreeMap::new(),
            how_often_curiosity_reached_for_something_new: std::cell::Cell::new(0),
            what_a_threat_came_to: std::collections::BTreeMap::new(),
            minutes_spent_in_danger: 0,
            turns_lost_to_a_fault: 0,
            shut_in: Default::default(),
            camp_move_proposed: Default::default(),
            ways_weighed_by_the_hand: Default::default(),
            stores_reckoned_by_tally: Default::default(),
            ground_left_unbroken: Default::default(),
            ground_left_by_the_camps_way: Default::default(),
            ground_left_too_far_out: Default::default(),
            ground_left_unsettled: Default::default(),
            farmstead_proposed: Default::default(),
            looked_for_land: Default::default(),
            free_land_held_for_crops: Default::default(),
            nights_a_crop_held_the_camp: Default::default(),
            sowings_put_off: Default::default(),
            route_scratch: Default::default(),
            what_menaces: Vec::new(),
            minute_of_the_half_hour: 0,
            where_everybody_stood: Vec::new(),
            what_anybody_found_out: std::collections::BTreeMap::new(),
            what_anybody_was_told: std::collections::BTreeMap::new(),
            what_would_not_fit_in_the_pack: 0,
            wood_put_down_for_hides: 0,
            what_went_back_on_the_bush: 0,
            food_items_into_packs: 0,
            what_went_down: std::collections::BTreeMap::new(),
            what_came_out_of_the_store: 0,
            energy_that_went_down: 0.0,
        };

        info!("Simulation loaded from turn {}", sim.current_turn);
        Ok(sim)
    }

    /// Enable auto-save with given configuration
    pub fn enable_autosave(&mut self, config: AutoSaveConfig) -> std::io::Result<()> {
        // Create save directory if it doesn't exist
        if !config.save_directory.exists() {
            fs::create_dir_all(&config.save_directory)?;
        }

        self.autosave_config = Some(config);
        self.last_autosave_turn = self.current_turn;

        info!("Auto-save enabled: interval={}, max_checkpoints={}, directory={:?}",
              self.autosave_config.as_ref().unwrap().interval_turns,
              self.autosave_config.as_ref().unwrap().max_checkpoints,
              self.autosave_config.as_ref().unwrap().save_directory);

        Ok(())
    }


    /// Check if auto-save should trigger and perform it
    fn check_autosave(&mut self) -> std::io::Result<()> {
        if let Some(config) = &self.autosave_config {
            if !config.enabled {
                return Ok(());
            }

            // Check if it's time to auto-save
            let turns_since_last_save = self.current_turn - self.last_autosave_turn;
            if turns_since_last_save >= config.interval_turns {
                self.perform_autosave()?;
                self.last_autosave_turn = self.current_turn;
            }
        }

        Ok(())
    }

    /// Perform an auto-save checkpoint
    fn perform_autosave(&self) -> std::io::Result<()> {
        if let Some(config) = &self.autosave_config {
            // Generate checkpoint filename with timestamp
            let filename = format!("checkpoint_turn_{:08}.json", self.current_turn);
            let checkpoint_path = config.save_directory.join(&filename);

            // Save the simulation
            self.save(&checkpoint_path)?;

            info!("Auto-save checkpoint created: {}", filename);

            // Clean up old checkpoints
            self.cleanup_old_checkpoints()?;
        }

        Ok(())
    }

    /// Remove old checkpoints, keeping only the most recent max_checkpoints
    fn cleanup_old_checkpoints(&self) -> std::io::Result<()> {
        if let Some(config) = &self.autosave_config {
            // Get all checkpoint files
            let mut checkpoint_files: Vec<_> = fs::read_dir(&config.save_directory)?
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.path())
                .filter(|path| {
                    path.file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.starts_with("checkpoint_") && n.ends_with(".json"))
                        .unwrap_or(false)
                })
                .collect();

            // Newest first, by the turn in the name. The modification time
            // ties for two saves made within the clock's resolution, and a
            // tie kept whichever the directory listed first.
            checkpoint_files.sort();
            checkpoint_files.reverse();

            // Remove old checkpoints beyond max_checkpoints
            if checkpoint_files.len() > config.max_checkpoints {
                for old_checkpoint in checkpoint_files.iter().skip(config.max_checkpoints) {
                    fs::remove_file(old_checkpoint)?;
                    debug!("Removed old checkpoint: {:?}", old_checkpoint.file_name());
                }
            }
        }

        Ok(())
    }

    /// Get the latest checkpoint file from a directory
    pub fn get_latest_checkpoint<P: AsRef<Path>>(checkpoint_dir: P) -> std::io::Result<PathBuf> {
        let mut checkpoint_files: Vec<_> = fs::read_dir(checkpoint_dir)?
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with("checkpoint_") && n.ends_with(".json"))
                    .unwrap_or(false)
            })
            .collect();

        if checkpoint_files.is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "No checkpoint files found"
            ));
        }

        // Newest first, by the zero-padded turn in the name - see
        // `cleanup_old_checkpoints`
        checkpoint_files.sort();
        checkpoint_files.reverse();

        Ok(checkpoint_files[0].clone())
    }
}


#[cfg(test)]
mod tests;

/// What a full sitting down to eat answers of a hunger.
///
/// The figure every eating path used to subtract flat, whatever had actually
/// gone down. It is still what a *full* meal answers; what a partial one
/// answers is now that much of it - see
/// `agents::physiology::what_this_meal_answers`.
pub const WHAT_A_FULL_SITTING_ANSWERS: f32 = 0.3;
