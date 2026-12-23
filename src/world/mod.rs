// src/world/mod.rs
//! Complete world simulation system with terrain, resources, buildings, and spatial management.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use rand::Rng;

/// World size presets for common use cases
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorldSize {
    /// Tiny world: 64x64x64 - for quick testing
    Tiny,
    /// Small world: 128x128x96 - for small simulations
    Small,
    /// Medium world: 256x256x128 - default balanced size
    Medium,
    /// Large world: 512x512x160 - for complex simulations
    Large,
    /// Huge world: 1024x1024x192 - for massive simulations
    Huge,
    /// Custom size
    Custom(i32, i32, i32),
}

impl WorldSize {
    /// Get the dimensions (width, depth, height) for this size
    pub fn dimensions(&self) -> (i32, i32, i32) {
        match self {
            WorldSize::Tiny => (64, 64, 64),
            WorldSize::Small => (128, 128, 96),
            WorldSize::Medium => (256, 256, 128),
            WorldSize::Large => (512, 512, 160),
            WorldSize::Huge => (1024, 1024, 192),
            WorldSize::Custom(w, d, h) => (*w, *d, *h),
        }
    }

    /// Validate that dimensions are reasonable
    pub fn is_valid(&self) -> bool {
        let (w, d, h) = self.dimensions();
        w > 0 && d > 0 && h > 0 && w <= 4096 && d <= 4096 && h <= 512
    }

    /// Get estimated memory usage in MB (rough estimate)
    pub fn estimated_memory_mb(&self) -> f32 {
        let (w, d, h) = self.dimensions();
        let blocks = w as f32 * d as f32 * h as f32;
        // Rough estimate: ~100 bytes per block on average (with sparse storage)
        blocks * 100.0 / (1024.0 * 1024.0)
    }
}

// Module declarations
pub mod terrain;
pub mod resources;
pub mod buildings;
pub mod inventory;
pub mod actions;
pub mod grid;
pub mod render;
pub mod production;
pub mod economy;
pub mod climate;
pub mod combat;
pub mod crafting;
pub mod spatial_planning;
pub mod zoning;
pub mod path_planning;
pub mod territory;
pub mod resource_spawning;
pub mod nutrition;
pub mod soil;
pub mod sleeping;
pub mod node_index;
pub mod belonging;
pub mod pace;

// Re-exports
pub use terrain::{Terrain, TerrainType, Tile, TileVisibility};
pub use soil::{Field, Soil, SoilGrade, SoilType};
pub use belonging::{Access, Belongs};
pub use resources::{Bearing, Resource, ResourceType, ResourceNode};
pub use buildings::{Building, BuildingType, BuildingState, Cover};
pub use inventory::{Inventory, Item, ItemType};
pub use actions::{Action, ActionResult};
pub use grid::{Grid, Position};
pub use render::AsciiRenderer;
pub use production::{Recipe, Quality, ResourceRequirement, ProductionOutput};
pub use economy::{TradeOffer, Marketplace, MarketData, CompletedTrade, MarketStatistics};
pub use climate::{ClimateManager, terrain_to_biome};
pub use resource_spawning::{
    NaturalisticResourceConfig, NaturalisticSpawner, TerrainResourceMapper,
    AnimalResourceConfig, AnimalResourceMapper, TerrainGenerator,
};
pub use nutrition::{
    NutrientType, NutritionalContent, PreparationState, FoodData,
    FoodTemplate, FoodDatabase, NutritionalState, EatResult,
};

use crate::environment::{
    AnimalManager, AnimalSize, AnimalSpawnConfig, HeatSourceRegistry, PlantManager, TrophicRole,
};

/// How one stage of a country coming up went - see
/// [`World::let_the_country_come_up`].
#[derive(Debug, Clone)]
pub struct HowATierCameUp {
    /// What was admitted at this stage.
    pub tiers: Vec<TrophicRole>,
    /// And what band of grazers went with it.
    pub grazers: (AnimalSize, AnimalSize),
    /// How much of it was actually put down.
    pub put_down: usize,
    /// And what the whole country came to by the end of the stage, which is
    /// the number that says whether it held.
    pub standing_after: usize,
}

/// Status of a heat source for smelting
#[derive(Debug, Clone)]
pub struct HeatSourceStatus {
    pub is_lit: bool,
    pub current_temperature: f32,
    pub fuel_remaining: f32,
    pub contents: Vec<(String, u32, u32, f32)>, // (material_id, quantity, heating_time, current_temp)
}

/// Complete world state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct World {
    pub grid: Grid,
    pub resources: Vec<ResourceNode>,
    pub buildings: Vec<Building>,
    pub storehouse_inventory: Inventory,
    pub marketplace: Marketplace,
    pub climate: ClimateManager,
    pub heat_sources: HeatSourceRegistry,
    pub animals: AnimalManager,
    pub plants: PlantManager,
    #[serde(skip)]
    pub combat_manager: combat::CombatManager, // Combat system (not serialized)
    #[serde(skip)]
    pub crafting_manager: crafting::CraftingManager, // Crafting system (not serialized)
    pub turn: u32,
    pub config: WorldConfig, // Store configuration for spatial planning
    pub resource_nodes: std::collections::BTreeMap<String, Vec<(i32, i32, i32)>>, // Resource locations by type (as tuples)
    pub zone_manager: zoning::ZoneManager, // Spatial zoning for settlement planning
    pub road_network: path_planning::RoadNetwork, // Road and path network
    pub territory_manager: territory::TerritoryManager, // Territory claiming and ownership

    /// Everything lying about on the ground where somebody left it.
    ///
    /// Before this a thing was either in somebody's pack or it did not exist.
    /// Nothing could be put down and picked up again, and when a person died
    /// everything they had carried went out of the world with them - so a
    /// people that spent a season making axes had nothing to show for it the
    /// morning after the man who made them drowned.
    #[serde(default)]
    pub dropped: Vec<Dropped>,

    /// Snares set in the ground, and what has gone into them.
    ///
    /// The only way anybody reaches the lower tiers of the food web now that
    /// those are a population rather than records - see
    /// [`crate::environment::SmallLife`]. You cannot stalk a number.
    #[serde(default)]
    pub snares: Vec<crate::environment::small_life::Snare>,

    /// Fish traps and weirs set in the water, and what is in them.
    ///
    /// Stage 1 of the fishing path: "small traps and weirs, basket traps". A
    /// trap is set at a reach and left, and it fills from what that reach is
    /// carrying - a fished-out reach fills nothing - so a people that sets a
    /// few and goes round them eats off the water without standing in it.
    #[serde(default)]
    pub fish_traps: Vec<FishTrap>,

    /// Racks of poles and cord, where food is hung to dry.
    ///
    /// Stage 2 of storage: "raised racks, hanging storage". Food hung on one
    /// is off the ground and sheds the rain, dries through quicker with the
    /// air all round it, and stays where it was hung until somebody takes it
    /// down.
    #[serde(default)]
    pub racks: Vec<Position>,

    /// Boughs, brush or grass laid where somebody sleeps (#349). Off the cold
    /// ground and a bed to sleep on; it is trodden flat and gone in a month.
    #[serde(default)]
    pub bedding: Vec<Bedding>,

    /// Brush folds put up at a camp for the kept beasts to be shut in at
    /// night (#354), out of a wolf's reach, with the dung they leave.
    #[serde(default)]
    pub folds: Vec<Fold>,

    /// Rings of thorn brush round camps, laid and standing (#378).
    #[serde(default)]
    pub thorn_hedges: Vec<ThornHedge>,

    /// Households that have settled to farm (#468, #469): where each one
    /// lives and farms from, and since when.
    #[serde(default)]
    pub farmsteads: Vec<Farmstead>,
    /// Farmsteads founded, given up, moved to be nearer the fields they
    /// work, and founded or moved out on free land (#469).
    #[serde(default)]
    pub farmsteads_founded: u64,
    #[serde(default)]
    pub farmsteads_given_up: u64,
    #[serde(default)]
    pub farmsteads_moved: u64,
    #[serde(default)]
    pub farmsteads_on_free_land: u64,
    /// How many days a household's home stayed where it was rather than
    /// follow newer fields and leave field crops with nobody to bring them
    /// in (#471).
    #[serde(default)]
    pub farmstead_moves_held_for_crops: u64,
    /// And the field crops households left with nobody to bring them in
    /// when they did move (#471).
    #[serde(default)]
    pub crops_left_by_moves: u64,

    /// A camp's middens: one place set aside for its refuse, away from where
    /// it sleeps and draws water (#357).
    #[serde(default)]
    pub middens: Vec<Midden>,

    /// Latrine pits, which take a camp's leavings under the ground until
    /// they are full (#357).
    #[serde(default)]
    pub latrines: Vec<Latrine>,

    /// Pits dug in the ground, and what is keeping in them.
    ///
    /// A settlement had nowhere to put anything. The storehouse is a single
    /// global bag of counts with no position, nothing in it ever spoils, and
    /// what an agent could put by explicitly excluded food - so nothing that
    /// anybody eats was ever stored anywhere by anybody. Measured at ten
    /// thousand turns, not one of sixty-five living agents was carrying so
    /// much as a meal. A hole in the cold ground with the earth back over it
    /// is what a people this far along actually has, and it is the difference
    /// between a settlement that eats what it finds today and one that eats
    /// in February.
    #[serde(default)]
    pub pits: Vec<Pit>,

    /// Where a seam was worked out.
    ///
    /// A mined-out mineral node is genuinely gone and is taken off the map,
    /// which left no way to tell worked ground from ground that never held
    /// anything. That mattered in one place and mattered a lot: a man who
    /// honestly reported a clay seam he passed yesterday was recorded as a
    /// **liar** the moment somebody else mined it out and walked over the
    /// spot, because the spot was then indistinguishable from the invented
    /// one a liar names. A settlement of twenty-five people who would not
    /// dream of lying produced dozens of proven liars. See ISSUES_FOUND #48.
    ///
    /// Ground that has been worked looks worked. This is the world
    /// remembering that.
    #[serde(default)]
    pub where_it_was_worked_out: std::collections::BTreeSet<Position>,

    /// What has dried out in the sun since anybody last looked, and where.
    ///
    /// The world does the drying; whoever is standing near enough to see it
    /// happen is what turns it into something a person knows. Drained every
    /// turn by the simulation - see `Simulation::who_saw_that_dry`.
    #[serde(default, skip)]
    pub what_dried_in_the_sun: Vec<(Position, String)>,
    /// Food that went off before anybody ate it, where it lay and in the
    /// ground.
    ///
    /// The wasted half of whatever was spent getting it. If half the meat rots
    /// before it is eaten then half the hunt was wasted, and until this was
    /// counted every preservation change in this project had to be judged on
    /// how much was *in* the store rather than on how much of what was got was
    /// ever any use to anybody.
    #[serde(default)]
    pub food_that_rotted_where_it_lay: u64,
    #[serde(default)]
    pub food_that_rotted_in_the_ground: u64,

    /// What vermin have taken out of stores (#357).
    #[serde(default)]
    pub food_the_vermin_took: u64,

    /// Joints left on a kill when the hunter walked away from it, and
    /// joints still on one when it went to the crows (#374).
    #[serde(default)]
    pub meat_left_on_kills: u64,
    #[serde(default)]
    pub meat_the_crows_had: u64,

    /// People taken on to carry a kill home for a share, joints they put in
    /// the owner's store, and joints they kept as their pay (#374).
    #[serde(default)]
    pub carriers_taken_on: u64,
    #[serde(default)]
    pub joints_carried_for_a_share: u64,
    #[serde(default)]
    pub joints_kept_as_pay: u64,

    /// Beasts driven off a camp's ground (#377).
    #[serde(default)]
    pub beasts_driven_off: u64,

    /// Thorn rings closed round camps, and beasts they turned (#378).
    #[serde(default)]
    pub thorn_hedges_closed: u64,
    #[serde(default)]
    pub beasts_the_thorns_turned: u64,

    /// Watches of the night kept, and sleepers woken near a beast (#379).
    #[serde(default)]
    pub watches_kept: u64,
    #[serde(default)]
    pub woken_by_the_watch: u64,

    /// People a hungry hunter followed when they ran, and closed on (#437).
    #[serde(default)]
    pub people_run_down: u64,

    /// Blows and warnings from beasts, by night and by day (#379).
    #[serde(default)]
    pub beasts_struck_by_night: u64,
    #[serde(default)]
    pub beasts_struck_by_day: u64,
    #[serde(default)]
    pub beasts_warned_by_night: u64,
    #[serde(default)]
    pub beasts_warned_by_day: u64,

    /// Gathers taken sparingly from a wild stand (#380).
    #[serde(default)]
    pub sparing_harvests: u64,

    /// Fires of the country's own, lit by lightning on a dry day (#381).
    #[serde(default)]
    pub wildfires: u64,
    /// Fires somebody set on purpose to bring the stands on (#381).
    #[serde(default)]
    pub burns_set: u64,
    /// Stands a fire went over, either sort (#381).
    #[serde(default)]
    pub stands_burnt: u64,
    /// The day each camp last set a fire on purpose, by where it is, so it
    /// watches one out before setting the next (#381). Serde cannot key a
    /// map on a pair in JSON, so it is kept as a list.
    #[serde(default)]
    pub fires_set_from: Vec<((i32, i32), u32)>,
    /// Stands of wood cut back to the stool (#382).
    #[serde(default)]
    pub cuts_to_the_stool: u64,
    /// Ditches dug to water a patch of stands on dry ground (#383).
    #[serde(default)]
    pub ditches_dug: u64,
    /// The day each camp last dug a ditch, by where it is (#383).
    #[serde(default)]
    pub ditches_dug_from: Vec<((i32, i32), u32)>,
    /// Loads of compost dug out of a midden for a garden (#386).
    #[serde(default)]
    pub compost_dug: u64,
    /// Stores lined with a vessel by somebody who knew to, rather than with
    /// one they happened to have spare (#392).
    #[serde(default)]
    pub stores_lined: u64,
    /// Stores lined with a basket daubed shut with clay (#393).
    #[serde(default)]
    pub stores_sealed: u64,
    /// What fell off ripe field crops nobody brought in before their season
    /// was over (#395).
    #[serde(default)]
    pub field_crop_fallen: u64,
    /// Units of field crop that went into somebody's pack (#395).
    #[serde(default)]
    pub field_crop_brought_in: u64,
    /// Field crops that gave back less than was put into them, and crops
    /// that gave back more (#416).
    #[serde(default)]
    pub crops_that_failed: u64,
    #[serde(default)]
    pub crops_that_paid: u64,
    /// Who put work into a crop that ripened short today, one entry each
    /// (#418): what they see of it.
    #[serde(default)]
    pub crops_ripened_short_for: Vec<uuid::Uuid>,
    /// Muck carried to a worn field and spread on it, by somebody who
    /// manures fields (#419); granaries put up (#420); and fields sown with
    /// somebody's staple (#421).
    #[serde(default)]
    pub worn_fields_mucked: u64,
    #[serde(default)]
    pub granaries_built: u64,
    #[serde(default)]
    pub staple_fields_sown: u64,
    /// New ground broken, by who broke it (#423): somebody who keeps the
    /// fields they have and whose crops are paying, one who keeps them but
    /// has not had enough crops yet to say, one who keeps them though their
    /// crops are not paying, and one who does not keep them at all.
    #[serde(default)]
    pub new_ground_broken_by: [u64; 4],
    /// New ground broken more than a walk to a field from the breaker's
    /// home (#423).
    #[serde(default)]
    pub new_ground_broken_away_from_home: u64,
    /// Field crop fallen, by how far the field was from the nearest home
    /// when it fell (#424): within a walk to a field
    /// (`FIELD_WALK_RADIUS`), within two walks, and farther or with
    /// nobody living anywhere.
    #[serde(default)]
    pub field_crop_fallen_by_distance: [u64; 3],
    /// Field crop brought in, the same way (#424).
    #[serde(default)]
    pub field_crop_brought_in_by_distance: [u64; 3],
    /// Skins cut off carcasses (#444), by the beast and what came off it:
    /// "deer hides", "sheep wool". Hides, leather and wool, which are what
    /// a skin is wanted for (`the_best_prey_for_its_skin`).
    #[serde(default)]
    pub skins_off_carcasses: std::collections::BTreeMap<String, u64>,
    /// Where field crop fell today and how much, for the people's side to
    /// sort by how far it was from home (#424). Not kept: it is a day long.
    #[serde(skip)]
    pub field_crop_fallen_where: Vec<(Position, u32)>,
    /// Field crops that ripened at their full stand, and that ripened short
    /// on the last day of their season (#395).
    #[serde(default)]
    pub crops_ripened_full: u64,
    #[serde(default)]
    pub crops_ripened_short: u64,
    /// Edges closed round a clump of fields (#398).
    #[serde(default)]
    pub fields_hedged: u64,
    /// What medicine's first stage did (#399-#404): wounds washed, seared,
    /// sewn and poulticed, remedies drawn as a tea, wounds that turned,
    /// bones broken, set and knit, and births that went hard, what they
    /// cost, and how many had somebody at them who knew how to help.
    #[serde(default)]
    pub wounds_cleaned: u64,
    #[serde(default)]
    pub wounds_cauterised: u64,
    #[serde(default)]
    pub wounds_stitched: u64,
    #[serde(default)]
    pub poultices_laid: u64,
    #[serde(default)]
    pub teas_made: u64,
    #[serde(default)]
    pub wounds_turned: u64,
    #[serde(default)]
    pub bones_broken: u64,
    #[serde(default)]
    pub bones_set: u64,
    #[serde(default)]
    pub bones_knit_crooked: u64,
    #[serde(default)]
    pub bones_knit_straight: u64,
    #[serde(default)]
    pub hard_births: u64,
    #[serde(default)]
    pub children_lost_at_birth: u64,
    #[serde(default)]
    pub mothers_lost_in_childbirth: u64,
    #[serde(default)]
    pub births_with_a_midwife: u64,
    /// The social paths' first stages (#406 to #409): calls raised at a beast
    /// and the people who heard them, blows that fell on somebody a call
    /// would have warned, better hands seen bringing food in, and
    /// fields sown thin, thick and to the measure.
    #[serde(default)]
    pub calls_raised: u64,
    #[serde(default)]
    pub heard_a_call: u64,
    #[serde(default)]
    pub blows_a_call_would_have_spared: u64,
    /// Food taken out of a pit by somebody desperate before they ran from a
    /// beast (#450).
    #[serde(default)]
    pub food_grabbed_before_running: u64,
    #[serde(default)]
    pub better_hands_seen: u64,
    #[serde(default)]
    pub fields_sown_thin: u64,
    #[serde(default)]
    pub fields_sown_thick: u64,
    #[serde(default)]
    pub fields_sown_measured: u64,
    /// Where a beast warned somebody off lately, what it was, who, and
    /// whether they called it out, for
    /// whoever it strikes next to have heard of it or not (#406). Not kept:
    /// it is a day long.
    #[serde(skip)]
    pub beasts_lately_seen: Vec<((i32, i32, i32), String, u32, uuid::Uuid, bool)>,
    /// Where a ripe field crop nobody brought in began to fall, its season
    /// over, since the people about were last told (#395).
    #[serde(default)]
    pub crops_lost_to_the_season: Vec<Position>,
    /// Field crops that have come in or been lost since the people who put
    /// work into them were last told (#416): what the crop was, and who put
    /// how much into it, against how many units came off it.
    #[serde(default)]
    pub crops_settled: Vec<(ResourceType, Vec<(uuid::Uuid, f32)>, u32)>,
    /// Things a child was taught that a grown person of their camp knew
    /// (#388).
    #[serde(default)]
    pub lessons_taught: u64,

    /// What scavengers have taken out of open stores (#357).
    #[serde(default)]
    pub food_the_scavengers_took: u64,

    /// What the vermin are partway through carrying off each store, by where
    /// it is (#357).
    #[serde(default)]
    pub vermin_owed: BTreeMap<Position, f32>,

    /// Who last took from a store that it does not belong to, and how much,
    /// by where it is - found out by its owner the next time they open it
    /// (#357).
    #[serde(default)]
    pub stores_robbed: BTreeMap<Position, (uuid::Uuid, u32)>,

    /// How many growing days have gone by: the day's regrowth pass counts
    /// them, and a sleeping node remembers the first one it missed.
    #[serde(default)]
    pub days_gone_by: u32,

    /// Each growing day's weather, from the first one any sleeping node has
    /// missed. See `world::sleeping`.
    #[serde(default)]
    growing_days: std::collections::VecDeque<sleeping::AGrowingDay>,

    /// Which growing day `growing_days` starts at.
    #[serde(default)]
    first_day_logged: u32,

    /// Where the living are, as the simulation last said. Nobody has said is
    /// not the same as nobody is there: a world run on its own, with no
    /// simulation over it, has never been told, and keeps every node awake.
    #[serde(skip)]
    where_people_are: Option<Vec<(i32, i32)>>,

    /// Keep every node awake whatever: for measuring what sleeping does.
    #[serde(default)]
    pub nobody_sleeps: bool,

    /// The nodes filed by where they stand, so a question about somewhere
    /// reads only what is near it. See `world::node_index`.
    #[serde(skip)]
    where_the_nodes_are: node_index::WhereTheNodesAre,

    /// Whether anything is known to have run out since the list was last
    /// swept for worked-out seams. Not having looked - a world just built or
    /// loaded - counts as something having run out. See
    /// `remove_depleted_resources`.
    #[serde(skip)]
    pub(crate) swept_since_anything_ran_out: bool,

    /// Which sorts of strange plant feed a person in this world, by kind.
    ///
    /// Drawn once when the country is made and never shown to anybody living
    /// in it. `true` at index `k` means a strange plant of kind `k` is supper;
    /// `false` means it is not, and finding out which costs somebody their
    /// health or their life. See `ResourceType::StrangePlant`.
    #[serde(default)]
    pub what_the_strange_plants_are: Vec<bool>,

    /// How this world's ground was laid out; see `TerrainStyle`. Last, with a
    /// default, because saves are positional. A save from before the field
    /// existed was made on scattered ground, whatever the default is now.
    #[serde(default = "TerrainStyle::what_old_saves_were_made_on")]
    pub terrain_style: TerrainStyle,

    /// Which piece of ground a foot can cross each cell is on, worked out the
    /// first time anybody asks and not saved: it is the map's to say, and the
    /// map does not change what can be walked on (`World::can_walk_between`).
    #[serde(skip)]
    pieces: std::sync::OnceLock<Vec<u32>>,
}

/// Something lying on the ground where somebody left it.
///
/// A thing put down, dropped out of a full pack, thrown and not recovered, or
/// left where its owner died. It is the same item it was in the pack: a worn
/// axe on the ground is still a worn axe when the next person picks it up.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dropped {
    pub item: crate::agents::InventoryItem,
    pub where_it_is: Position,
    /// The turn it was left, which is what the weather counts from
    pub since: u32,
    /// How much sun it has had, which is the other thing the sky does to
    /// a thing lying in it.
    #[serde(default)]
    pub dried_in_the_sun: u32,
}

/// Bedding laid at a place, and when.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bedding {
    pub at: Position,
    pub laid: u32,
    /// A hide laid down rather than boughs (#353): twice as warm to lie on,
    /// and three months before it is worn through.
    #[serde(default)]
    pub of_hide: bool,
}

impl Bedding {
    /// How long bedding of boughs lasts before it is trodden flat, in ticks:
    /// a month.
    pub const HOW_LONG_IT_LASTS: u32 = 30 * crate::environment::seasons::TICKS_PER_DAY;

    /// And a hide laid down: a season.
    pub const HOW_LONG_A_HIDE_LASTS: u32 = 90 * crate::environment::seasons::TICKS_PER_DAY;

    /// How long this one lasts.
    pub fn how_long_it_lasts(&self) -> u32 {
        if self.of_hide { Self::HOW_LONG_A_HIDE_LASTS } else { Self::HOW_LONG_IT_LASTS }
    }

    /// What lying on it is worth against the cold, as insulation.
    pub fn what_it_is_worth(&self) -> f32 {
        let boughs = crate::agents::Agent::WHAT_BEDDING_IS_WORTH;
        if self.of_hide { 2.0 * boughs } else { boughs }
    }
}

/// A household that has settled to farm (#468, #469). A foraging camp moves
/// on when its ground is stripped. A household that knows how to break
/// ground, and whose camp's crops have paid, may stay and farm instead: it
/// sleeps at its farmstead every night, breaks fields only within a walk of
/// it, and moves its home to be nearest the fields it works most.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Farmstead {
    /// Where the household lives, and builds its house.
    pub at: Position,
    /// The turn it was founded.
    pub since: u32,
    /// Whose it is: the one who founded it, or who it passed to. It is
    /// their partner's too, and their children's until they pair.
    pub whose: uuid::Uuid,
}

/// A ring of cut thorn brush laid round a camp, which no beast a fox's size
/// or bigger pushes through (#378): "Thorn barriers", stage 0 of the
/// defensive path.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThornHedge {
    /// The hearth it goes round.
    pub around: Position,
    /// When the first brush was laid.
    pub started: u32,
    /// How much brush is in it so far.
    pub laid: u32,
    /// When the ring was closed, after which it keeps beasts out.
    pub closed_on: Option<u32>,
    /// Whether this is an edge round a clump of fields rather than a ring
    /// round a camp (#398): smaller, and standing a year.
    #[serde(default)]
    pub round_fields: bool,
}

impl ThornHedge {
    /// How far out from the hearth the ring goes: the camp's ground,
    /// sixty metres (`Simulation::ON_THE_CAMPS_GROUND`).
    pub const HOW_FAR_IT_GOES_ROUND: i32 = 6;

    /// How much cut brush closes the ring, in armfuls of wood. Several trips
    /// for one person, a morning for a camp.
    pub const WHAT_IT_TAKES: u32 = 24;

    /// How long a closed ring of cut thorn keeps beasts out before it has
    /// dried, sagged and been pushed through: a season.
    pub const HOW_LONG_IT_STANDS: u32 = 90 * crate::environment::seasons::TICKS_PER_DAY;

    /// And how long one begun and not closed is kept at before it is given
    /// up: a month.
    pub const HOW_LONG_ONE_IS_KEPT_AT: u32 = 30 * crate::environment::seasons::TICKS_PER_DAY;

    /// The smallest beast a ring of thorn turns: anything a fox's size or
    /// bigger. A hare goes under it.
    pub const THE_SMALLEST_IT_TURNS_KG: f32 = 6.0;

    /// How far out an edge round fields goes from the field it is laid
    /// about: a clump of five by five (#398).
    pub const HOW_FAR_A_FIELD_EDGE_GOES: i32 = 2;

    /// How much brush closes an edge round fields: a third of a camp's ring.
    pub const WHAT_A_FIELD_EDGE_TAKES: u32 = 8;

    /// How long an edge round fields stands: a year, banked as well as
    /// brushed, and seen to as the fields are.
    pub const HOW_LONG_A_FIELD_EDGE_STANDS: u32 = crate::environment::seasons::TICKS_PER_YEAR;

    /// How far out this one goes.
    pub fn how_far_it_goes(&self) -> i32 {
        if self.round_fields { Self::HOW_FAR_A_FIELD_EDGE_GOES } else { Self::HOW_FAR_IT_GOES_ROUND }
    }

    /// How much brush closes this one.
    pub fn what_it_takes(&self) -> u32 {
        if self.round_fields { Self::WHAT_A_FIELD_EDGE_TAKES } else { Self::WHAT_IT_TAKES }
    }

    /// Whether a place is inside the ring.
    pub fn takes_in(&self, at: (i32, i32)) -> bool {
        (at.0 - self.around.x).abs().max((at.1 - self.around.y).abs()) <= self.how_far_it_goes()
    }

    /// Whether it keeps anything out: closed, and still standing.
    pub fn is_closed(&self, now: u32) -> bool {
        let stands = if self.round_fields { Self::HOW_LONG_A_FIELD_EDGE_STANDS } else { Self::HOW_LONG_IT_STANDS };
        self.closed_on.is_some_and(|then| now.saturating_sub(then) < stands)
    }
}

/// A fold of brush and poles where kept beasts are shut in for the night
/// (#354), and the dung that has gathered in it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fold {
    pub at: Position,
    pub put_up: u32,
    /// Dung trodden in, in what a person carries off in an armful.
    #[serde(default)]
    pub dung: f32,
}

impl Fold {
    /// How long a fold of brush stands before it has to be put up again, in
    /// ticks: a month, as brush does.
    pub const HOW_LONG_IT_STANDS: u32 = 30 * crate::environment::seasons::TICKS_PER_DAY;

    /// How far from the fold's middle a beast in it stands, and how near a
    /// keeper must sleep for the fold to be theirs for the night.
    pub const HOW_FAR_IT_REACHES: i32 = 2;

    /// What one beast leaves in a fold in a half hour of night, in armfuls:
    /// one in about four nights.
    pub const WHAT_A_BEAST_LEAVES_IN_A_HALF_HOUR: f32 = 1.0 / 64.0;
}

/// A camp's midden: where its refuse is taken rather than left where it
/// falls (#357). It fouls its own ground, smells, draws scavengers and
/// vermin, and grows what was thrown on it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Midden {
    pub at: Position,
    pub started: u32,
    /// What has gone onto it and is still rotting down (#386).
    #[serde(default)]
    pub holds: f32,
    /// What has rotted down into compost, ready to be dug out and carried to
    /// a garden (#386).
    #[serde(default)]
    pub rotted: f32,
}

impl Midden {
    /// How fast what goes onto a midden rots down, a day: about two months
    /// from refuse to something a garden takes (#386).
    pub const HOW_FAST_IT_ROTS_DOWN_A_DAY: f32 = 1.0 / 60.0;

    /// How much of what went onto a midden one load of compost is.
    pub const WHAT_A_LOAD_OF_COMPOST_IS: f32 = 1.0;

    /// How many loads one trip to the midden carries away.
    pub const LOADS_DUG_OUT_AT_ONCE: u32 = 4;

    /// A day rotting down: a share of what it holds turns to compost.
    pub fn a_day_rotting_down(&mut self) {
        let turning = self.holds * Self::HOW_FAST_IT_ROTS_DOWN_A_DAY;
        self.holds -= turning;
        self.rotted += turning;
    }

    /// How far from where a camp sleeps its midden is put.
    pub const HOW_FAR_FROM_THE_HEARTH: i32 = 8;

    /// How near a midden somebody has to be living for their refuse to go
    /// on it.
    pub const HOW_FAR_IT_SERVES: i32 = 20;
}

/// A latrine pit (#357): leavings go into the ground and foul nothing on
/// top, until it is full and filled in.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Latrine {
    pub at: Position,
    pub dug: u32,
    /// How much it holds now
    pub holds: f32,
}

impl Latrine {
    /// How much a latrine pit takes before it is full, in what a body
    /// passes: a season of a family's.
    pub const WHAT_IT_TAKES: f32 = 60.0;
}

/// A fish trap or weir set at a reach, and how many fish are in it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FishTrap {
    /// The reach it is set in
    pub at: Position,
    pub set_by: uuid::Uuid,
    pub set_at: u32,
    /// How many fish are in it now
    pub holds: u32,
    /// Who last emptied it that was not its owner, and of how many - found
    /// out on the owner's next round.
    #[serde(default)]
    pub robbed: Option<(uuid::Uuid, u32)>,
}

impl World {
    /// What a reach carries when it is running full, for a trap - the same
    /// figure a man fishing it is measured against
    /// (`Simulation::A_GOOD_REACH`).
    pub const A_GOOD_REACH_FOR_A_TRAP: f32 = 60.0;
}

impl FishTrap {
    /// As many fish as a trap holds before it holds no more: a wicker trap
    /// is a few fish, not a reach.
    pub const WHAT_A_TRAP_HOLDS: u32 = 4;

    /// The chance in a turn that a fish goes in, on a reach running full
    /// (`Simulation::A_GOOD_REACH` or better). A trap on a full reach fills
    /// in about a day; on a thin one, when it does. A turn is one of the
    /// world's planning periods, as it is for the snares.
    pub const WHAT_A_FULL_REACH_PUTS_IN: f32 =
        Self::WHAT_A_FULL_REACH_PUTS_IN_A_DAY / crate::environment::seasons::PLANNING_PERIODS_PER_DAY as f32;

    /// Fish into a trap in a day on a reach running full: a basket trap
    /// checked morning and evening has a few in it each time.
    pub const WHAT_A_FULL_REACH_PUTS_IN_A_DAY: f32 = 4.0;
}

/// A hole in the ground with food in it.
///
/// Covered or open. Covered is what does the work: earth over the top keeps
/// the sun and the air off, and what is in there ages at a quarter the rate
/// it would in somebody's pack. Open, it is a hole with food in it, which is
/// to say it is much the same as leaving it on the grass.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pit {
    pub where_it_is: Position,
    pub holds: Vec<crate::agents::InventoryItem>,
    pub covered: bool,
    /// The turn it was dug, which is what the ground counts from
    pub dug: u32,
    /// Whose hole it is. The man with the shovel, ordinarily - see
    /// `world::belonging`. `ToNobody` for a pit nobody remembers digging,
    /// which is what a world starts with.
    #[serde(default)]
    pub belongs: crate::world::belonging::Belongs,
    /// What vermin have carried off since anybody last opened it, whole
    /// units (#392): what somebody sees when they do.
    #[serde(default)]
    pub gnawed: u32,
    /// The tick it was last opened, if it has been since it was dug (#394):
    /// what somebody opening it reckons how long its food lay there by.
    #[serde(default)]
    pub last_opened: Option<u32>,
}

impl Pit {
    /// How it is shut, as somebody opening it would name it (#394): bare
    /// earth, lined with a vessel, or sealed (a fired pot or a sealed
    /// basket), which is what vermin go by (`what_vermin_get_at`). An open
    /// hole is not a store anybody reckons by.
    pub fn how_it_is_shut(&self) -> &'static str {
        if !self.covered {
            "open"
        } else if self.is_a_granary() {
            "raised"
        } else if self.holds.iter().any(|item| item.item_id == "stoneware" || item.item_id == "sealedbasket") {
            "sealed"
        } else if self.is_lined() {
            "lined"
        } else {
            "bare"
        }
    }

    /// What vermin take of a store in a day, by how it is shut (#357).
    pub fn what_vermin_get_at(&self) -> f32 {
        if !self.covered {
            Self::VERMIN_IN_AN_OPEN_HOLE
        } else if self.is_a_granary() {
            Self::VERMIN_PAST_A_POT
        } else if self.holds.iter().any(|item| item.item_id == "stoneware" || item.item_id == "sealedbasket") {
            Self::VERMIN_PAST_A_POT
        } else if self.is_lined() {
            Self::VERMIN_PAST_A_LINING
        } else {
            Self::VERMIN_UNDER_EARTH
        }
    }

    /// A hundred and fiftieth a day out of an open hole.
    ///
    /// **A third of what these first were.** At three in a thousand a day
    /// under earth, vermin took twenty-one times what rotted across forty
    /// worlds over two years (#357's measurement): 567,199 units against
    /// 26,890. A tenth of a percent a day is about a tenth of a season's
    /// store, which is what a pit loses to them where nothing is done about
    /// it.
    pub const VERMIN_IN_AN_OPEN_HOLE: f32 = 0.0067;
    /// Under earth, one in a thousand.
    pub const VERMIN_UNDER_EARTH: f32 = 0.001;
    /// With a basket or a bowl in the way, half that.
    pub const VERMIN_PAST_A_LINING: f32 = 0.0005;
    /// In a fired pot, or a basket daubed shut with clay (#393), next to
    /// nothing.
    pub const VERMIN_PAST_A_POT: f32 = 0.00007;
    /// How near a midden brings more of them.
    pub const A_MIDDEN_DRAWS_VERMIN_FROM: u32 = 12;

    /// How much a pit holds, in the units a pack is weighed in.
    ///
    /// Generous against a pack, which is the point of digging one - a person
    /// carries fifty and a hole in the ground takes six times that.
    pub const WHAT_A_PIT_TAKES: u32 = 300;

    /// What is in there to eat, counted. The lining is not stores.
    pub fn how_much_is_in_it(&self) -> u32 {
        self.holds
            .iter()
            .filter(|item| Self::is_it_food(item))
            .map(|item| item.quantity)
            .sum()
    }

    /// Whether there is room for more.
    pub fn has_room(&self) -> bool {
        self.how_much_is_in_it() < self.what_it_takes()
    }

    /// How much this store holds: a pit's worth, or a granary's.
    pub fn what_it_takes(&self) -> u32 {
        if self.is_a_granary() {
            Self::WHAT_A_GRANARY_TAKES
        } else {
            Self::WHAT_A_PIT_TAKES
        }
    }

    /// And how much more it would take.
    pub fn how_much_room_is_left(&self) -> u32 {
        self.what_it_takes().saturating_sub(self.how_much_is_in_it())
    }

    /// What the floor of poles a granary stands on is called among what a
    /// store holds (#420): kept with it, as a lining is, and not food.
    pub const GRANARY: &'static str = "granary";

    /// A store raised on a floor of poles under a thatch, for a harvest
    /// (#420): four pits' worth.
    pub const WHAT_A_GRANARY_TAKES: u32 = 4 * Self::WHAT_A_PIT_TAKES;

    /// Whether this store is a granary (#420): up off the ground where the
    /// burrowers cannot get in and the damp does not come up, so vermin take
    /// next to nothing, as from a pot, and it keeps as a lined store does.
    pub fn is_a_granary(&self) -> bool {
        self.holds.iter().any(|item| item.item_id == Self::GRANARY)
    }

    /// Whether there is anything in it worth walking to.
    ///
    /// The vessel it is lined with does not count, and neither does an uncut
    /// haunch or a stack that has gone over. A hungry man who walks to a
    /// store and comes back with the bowl has not eaten, and no more has one
    /// who comes back with something he cannot put in his mouth.
    pub fn has_food(&self) -> bool {
        self.holds.iter().any(|item| Self::is_it_a_meal(item))
    }

    /// How many turns apart two lots of the same thing were laid down.
    ///
    /// Anything without a clock counts as of an age with anything else, so
    /// materials still stack the way they always did.
    fn how_far_apart_in_age(
        one: &crate::agents::InventoryItem,
        other: &crate::agents::InventoryItem,
    ) -> u32 {
        match (&one.food_data, &other.food_data) {
            (Some(mine), Some(theirs)) => mine.created_turn.abs_diff(theirs.created_turn),
            _ => 0,
        }
    }

    /// How close in age two lots have to be before they go in as one.
    ///
    /// A few days. Loads put by in the same week are the same load; loads put
    /// by a season apart are not, and pretending otherwise throws the older
    /// one's clock over the newer.
    const CLOSE_ENOUGH_IN_AGE_TO_JOIN: u32 =
        crate::environment::seasons::TICKS_PER_DAY * 4;

    /// And how many separate lots of one thing a hole keeps before it starts
    /// joining them up. A store is a hole in the ground, not a ledger.
    const AS_MANY_SEPARATE_LOTS_AS_A_PIT_KEEPS: usize = 6;

    /// Whether a thing in the pit is something to eat rather than the vessel
    /// it is kept in.
    ///
    /// This was the blocklist "anything that is not a bowl or a basket", which
    /// counted a spear buried by mistake as a winter's eating. It asks the
    /// same question as everything else now - see `ItemType::is_it_food`.
    fn is_it_food(item: &crate::agents::InventoryItem) -> bool {
        item.quantity > 0 && crate::world::nutrition::is_this_food(&item.item_id)
    }

    /// What is in there to eat, by name.
    ///
    /// A meal, not merely a thing that is not a basket. This used to answer
    /// with whatever was nearest the top, and a pit holding an uncut haunch
    /// or a stack that had gone over would offer it over and over to somebody
    /// who could not eat it: they picked it up, were no better fed for it,
    /// and picked it up again. One settlement in sixteen starved to death
    /// standing on its own larder doing exactly that. See ISSUES_FOUND #43.
    ///
    /// **And the most of one kind, not the first of any.** It still answered
    /// with whatever was nearest the top among the meals, and a trip to the
    /// larder takes what it is offered: `WHAT_A_PERSON_TAKES_OUT` is eight,
    /// capped at what is in that one stack. So a man standing over a pit
    /// holding two legumes and four hundred roots took **the two legumes**
    /// and walked away, and came back tomorrow for two more.
    ///
    /// Measured over three seeded settlements through the hungry gap, with no
    /// decision function called twice so that the run is the run: 1,635 trips
    /// to the store yielding **5.5 items each** against the eight asked for,
    /// and only **eighteen** of them refused for want of room - so it was not
    /// the pack that was short, it was the stack. 9,008 items came out of the
    /// ground against the 23,817 those bodies burned.
    ///
    /// A person at a larder takes a load. Which load is whichever makes the
    /// walk worth taking. See ISSUES_FOUND #232.
    pub fn something_to_eat(&self) -> Option<&str> {
        self.holds
            .iter()
            .filter(|item| Self::is_it_a_meal(item))
            .max_by_key(|item| item.quantity)
            .map(|item| item.item_id.as_str())
    }

    /// Whether a thing in the pit is something somebody could actually make a
    /// meal of, on the same terms `Agent::how_many_meals_i_have` counts by.
    fn is_it_a_meal(item: &crate::agents::InventoryItem) -> bool {
        if !Self::is_it_food(item) {
            return false;
        }
        if !crate::world::nutrition::Piece::of(&item.item_id).can_it_be_eaten() {
            return false;
        }
        match item.food_data {
            Some(ref food) => !food.is_spoiled() && !food.is_harmful(),
            None => false,
        }
    }

    /// Whether somebody put a vessel in it before they filled it.
    ///
    /// A bowl or a basket between the food and the damp is worth as much as
    /// the hole is: see `World::what_is_buried_keeps`.
    ///
    /// Asked by class rather than by name. It was `"bowl" | "basket"`, written
    /// when those were the only two vessels there were - so a settlement that
    /// had gone as far as firing pots, which is several technologies past
    /// carving a bowl, had **nothing to line a pit with** and stored its
    /// winter in bare earth. That is the whole failure mode the tag layer
    /// exists to stop: a check written against the world as it stood, which
    /// then silently stops being true as the world moves on.
    pub fn is_lined(&self) -> bool {
        self.holds.iter().any(|item| {
            crate::environment::tags::is_this_a(
                &item.item_id,
                crate::environment::tags::Tag::FoodContainer,
            )
        })
    }

    /// What being kept in this hole does to how fast food in it goes off.
    ///
    /// A modifier on the same scale as everything else that bears on keeping -
    /// [`crate::environment::tags::WHAT_A_BARE_PACK_KEEPS`] changes nothing,
    /// below that keeps, above it hastens.
    ///
    /// Bare earth with the lid on is half, which is what cool and dark are
    /// worth on their own. A vessel between the food and the ground is worth
    /// what the vessel is worth, and multiplies: what actually gets at buried
    /// food is the ground itself, and a bowl in the way of it is the
    /// difference between a store and a hole full of rot. A bowl is a half,
    /// so a lined pit is a quarter, which is what it has always been - and a
    /// people who have got as far as firing pots now line their pits better
    /// than a people who have got as far as carving bowls, which by a flat
    /// number they could not.
    ///
    /// An **open** hole is a hole with food in it and keeps nothing: earth
    /// back over the top is what does the work, and until it is there the
    /// thing is out in the air like anything else.
    ///
    /// This is what is *happening* to what is in there. What a hole is worth
    /// as somewhere to put something is `with_the_lid_on`, because covering
    /// it is the next thing the person does and not a thing they might not
    /// get round to.
    pub fn how_fast_things_go_off_in_here(&self) -> f32 {
        if !self.covered {
            return crate::environment::tags::WHAT_A_BARE_PACK_KEEPS;
        }

        self.with_the_lid_on()
    }

    /// What this hole would be worth with the earth back over it.
    ///
    /// The one number, so that what ages the food and what the decision to
    /// bury is made on cannot drift apart - two spellings of that, and the
    /// second would be the one the decision was made on.
    pub fn with_the_lid_on(&self) -> f32 {
        let lined_with = self.what_it_is_lined_with();
        // Up off the ground and out of the wet, a granary keeps at least as a
        // lined store does (#420)
        if self.is_a_granary() {
            return Self::BARE_EARTH * lined_with.min(Self::WHAT_A_GRANARY_KEEPS);
        }
        Self::BARE_EARTH * lined_with
    }

    /// What a granary's floor and thatch are worth to keeping, as a lining
    /// is: a basket's half (#420).
    const WHAT_A_GRANARY_KEEPS: f32 = 0.5;

    /// What the best thing in here is worth as a lining.
    ///
    /// One - no better than bare earth - for a hole with no vessel in it.
    /// Read off the one table of what keeps food, so a pit cannot come to a
    /// different opinion of a basket than a pack does.
    fn what_it_is_lined_with(&self) -> f32 {
        crate::environment::tags::the_best_keeping_to_hand(&|called: &str| {
            self.holds
                .iter()
                .filter(|item| item.item_id == called)
                .map(|item| item.quantity)
                .sum()
        })
    }

    /// Cool, dark, and out of the weather: what a covered hole is worth before
    /// anybody puts a vessel in it.
    const BARE_EARTH: f32 = 0.5;

    /// How many days this would still be food for, if it went in here now.
    ///
    /// Reckoned **with the lid on**, because the question is what burying a
    /// thing is worth and burying a thing means covering the hole afterwards.
    /// Asked of the hole as it stands, a freshly dug pit is worth nothing and
    /// nobody would ever fill one, which is a decision made on the state of
    /// the world half a turn before the state it is being made about.
    ///
    /// What is left of its own clock, at the pace this hole lets it run. The
    /// question nobody was asking: **a settlement buried 512 units a year and
    /// ate four of them**, because raw greens keep six days in bare earth and
    /// the land gives nothing for seventy-five. See ISSUES_FOUND.md #124.
    ///
    /// `None` for a thing with no clock on it at all, which keeps for ever.
    pub fn how_long_this_would_keep(
        &self,
        item: &crate::agents::InventoryItem,
        now: u32,
    ) -> Option<f32> {
        use crate::environment::seasons::TICKS_PER_DAY;

        let food = item.food_data.as_ref()?;
        let _ = now;

        // What is left of its own clock - see `FoodData::how_long_this_has_left`
        // - at the pace this hole lets it run.
        let left = food.how_long_this_has_left(&item.item_id);
        let in_here = self.with_the_lid_on();

        if in_here <= 0.0 {
            return None;
        }

        Some(left / in_here / TICKS_PER_DAY as f32)
    }

    /// Take some of a thing out.
    pub fn take_out(&mut self, what: &str, how_many: u32) -> u32 {
        let Some(held) = self
            .holds
            .iter_mut()
            .find(|item| item.item_id == what && item.quantity > 0)
        else {
            return 0;
        };

        let taken = how_many.min(held.quantity);
        held.quantity -= taken;
        self.holds.retain(|item| item.quantity > 0);
        taken
    }

    /// Put something in.
    pub fn put_in(&mut self, item: crate::agents::InventoryItem) {
        // A pit is not a pack, and this is where the difference tells.
        //
        // A pack has one slot per name and has to merge; `holds` is a list and
        // does not. What a person actually does with a store is put this
        // autumn's load in beside last autumn's, not tip it in on top - and
        // making a pit merge everything under one name meant a fresh load
        // inherited the clock of whatever had been down there since the last
        // harvest, went off almost at once, and the store collapsed: measured,
        // a settlement held **130 units** against 937 and rotted nearly twice
        // as much in the ground. See ISSUES_FOUND #65.
        //
        // So a load goes in beside what is already there unless there is
        // something of the same age to join, and a pit that has collected too
        // many separate lots joins the nearest rather than growing without
        // bound.
        let same_name: Vec<usize> = self
            .holds
            .iter()
            .enumerate()
            .filter(|(_, held)| held.item_id == item.item_id)
            .map(|(at, _)| at)
            .collect();

        let of_an_age = same_name.iter().copied().min_by_key(|at| {
            Self::how_far_apart_in_age(&self.holds[*at], &item)
        });

        if let Some(at) = of_an_age {
            let apart = Self::how_far_apart_in_age(&self.holds[at], &item);

            if apart <= Self::CLOSE_ENOUGH_IN_AGE_TO_JOIN
                || same_name.len() >= Self::AS_MANY_SEPARATE_LOTS_AS_A_PIT_KEEPS
            {
                self.holds[at].absorb(item);
                return;
            }
        }

        self.holds.push(item);
    }
}

/// World configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldConfig {
    pub size: (usize, usize), // Width, Height (no Z for simplicity)
    pub initial_resources: ResourceConfig,
    /// How the ground is laid out; see `TerrainStyle`.
    pub terrain: TerrainStyle,
}

/// How a world's ground is laid out.
///
/// **Smooth**, the default, is seeded relief: country a couple of kilometres
/// across, lakes and rivers with banks and fords, a coast, woods in copses, so
/// there is good land and bad and a reason to be in one place rather than
/// another (#315). It became the default once settlements did as well on it
/// as on the old ground: over two years on eight fresh big-map worlds, 43
/// births and no deaths, against 46 and 1 (#316, #317, #318).
///
/// **Scattered** is the generator every world was made with before that: each
/// tile read from a hash, so every kind of ground lies within a pace or two of
/// every other and every world has the same ground. Kept for old saves and for
/// tests that want a little of everything everywhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TerrainStyle {
    Scattered,
    #[default]
    Smooth,
}

impl TerrainStyle {
    /// What a save from before `World::terrain_style` existed was made on.
    pub fn what_old_saves_were_made_on() -> Self {
        TerrainStyle::Scattered
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceConfig {
    // Basic resources
    pub wood_nodes: usize,
    pub stone_nodes: usize,
    pub iron_nodes: usize,
    pub food_nodes: usize,
    pub water_sources: usize, // Rivers, wells, springs

    // Mineral resources (for technology progression)
    pub clay_clusters: usize,
    pub sand_clusters: usize,
    pub coal_clusters: usize,

    // Agricultural resources
    pub grain_patches: usize,
    pub flax_patches: usize,
    pub herb_patches: usize,
    pub cotton_patches: usize,

    // Gatherable resources
    pub honey_locations: usize,
    pub fish_areas: usize,

    // Whether to use naturalistic spawning (terrain-appropriate, clustered)
    pub use_naturalistic_spawning: bool,
}

impl Default for ResourceConfig {
    fn default() -> Self {
        Self {
            // Basic resources
            wood_nodes: 20,
            stone_nodes: 15,
            iron_nodes: 8,
            food_nodes: 25,
            water_sources: 15, // Rivers, wells, springs - critical for survival

            // Minerals
            clay_clusters: 4,
            sand_clusters: 3,
            coal_clusters: 3,

            // Agricultural
            grain_patches: 5,
            flax_patches: 3,
            herb_patches: 6,
            cotton_patches: 2,

            // Gatherable
            honey_locations: 4,
            // A river is a river along its length, not in five places. At five
            // areas the generator put six or seven reaches of fish on three
            // hundred and seventy-odd water tiles - too thin for anybody to
            // build a living on, and two of every three nodes were lost anyway
            // to cluster offsets landing on dry ground.
            fish_areas: 14,

            // Use naturalistic spawning by default
            use_naturalistic_spawning: true,
        }
    }
}

impl ResourceConfig {
    /// The map these counts were written for.
    ///
    /// Every number in this config is a number for a map of this many tiles.
    /// What makes a country liveable is how much wood there is within a walk
    /// of you, not how much wood there is in it altogether, so a map sixteen
    /// times the size gets sixteen times as many of everything. Without this
    /// a hundred square kilometres came out with the same three hundred and
    /// sixty-odd nodes a quarter of a square kilometre had, spread over four
    /// hundred times the ground, and a man could walk all day between bushes.
    pub const THE_MAP_THESE_WERE_WRITTEN_FOR: usize = 50 * 50;

    /// This config as it applies to a map of the given size.
    ///
    /// Rounds up rather than down, so that a small map still gets one of each
    /// thing rather than none: a map with no water on it is not a small map,
    /// it is a dead one.
    pub fn spread_over(&self, tiles: usize) -> Self {
        let over = |count: usize| -> usize {
            if count == 0 {
                return 0;
            }
            let scaled =
                (count * tiles).div_ceil(Self::THE_MAP_THESE_WERE_WRITTEN_FOR);
            scaled.max(1)
        };

        Self {
            wood_nodes: over(self.wood_nodes),
            stone_nodes: over(self.stone_nodes),
            iron_nodes: over(self.iron_nodes),
            food_nodes: over(self.food_nodes),
            water_sources: over(self.water_sources),
            clay_clusters: over(self.clay_clusters),
            sand_clusters: over(self.sand_clusters),
            coal_clusters: over(self.coal_clusters),
            grain_patches: over(self.grain_patches),
            flax_patches: over(self.flax_patches),
            herb_patches: over(self.herb_patches),
            cotton_patches: over(self.cotton_patches),
            honey_locations: over(self.honey_locations),
            fish_areas: over(self.fish_areas),
            use_naturalistic_spawning: self.use_naturalistic_spawning,
        }
    }
}

impl Default for WorldConfig {
    /// A corner of a country: a quarter of a square kilometre.
    ///
    /// Small on purpose. This is the map a test builds, and a test that has to
    /// turn a hundred square kilometres to find out whether one man ate is a
    /// test nobody runs. For the map an ecology actually needs, see
    /// [`WorldConfig::big_enough_for_an_ecology`].
    fn default() -> Self {
        Self {
            size: (50, 50),
            initial_resources: ResourceConfig::default(),
            terrain: TerrainStyle::Smooth,
        }
    }
}

impl WorldConfig {
    /// A map big enough for the ecology on it to stand up on its own.
    ///
    /// A hundred square kilometres, which is [`Grid::METRES_PER_CELL`] into a
    /// thousand cells each way. That is the size at which a wolf pack, the
    /// deer it lives on and the grass the deer live on can each hold a
    /// population without any of them being one bad winter from gone - a
    /// quarter of a square kilometre cannot, however carefully it is tuned.
    ///
    /// A square metre a cell was the other way of getting there and does not
    /// fit: a hundred million tiles at forty bytes apiece is four gigabytes
    /// before anything happens in them. Ten metres is also the unit the rest
    /// of the model already thinks in - a forage radius of 25 cells is a
    /// quarter-kilometre walk, which is about right for a morning's gathering
    /// and nonsense as 25 metres.
    pub fn big_enough_for_an_ecology() -> Self {
        let side = Grid::HOW_MANY_CELLS_ACROSS_A_COUNTRY;
        Self {
            size: (side, side),
            terrain: TerrainStyle::Smooth,
            initial_resources: ResourceConfig::default(),
        }
    }

    /// The same world on smooth, seeded ground; see `TerrainStyle`.
    pub fn with_smooth_terrain(mut self) -> Self {
        self.terrain = TerrainStyle::Smooth;
        self
    }

    /// The same world on the old scattered ground; see `TerrainStyle`.
    pub fn with_scattered_terrain(mut self) -> Self {
        self.terrain = TerrainStyle::Scattered;
        self
    }

    /// Set world size
    pub fn with_size(mut self, width: usize, height: usize) -> Self {
        self.size = (width, height);
        self
    }

    /// Set resource configuration
    pub fn with_resources(mut self, resources: ResourceConfig) -> Self {
        self.initial_resources = resources;
        self
    }

    /// Validate configuration values
    pub fn validate(&self) -> Result<(), String> {
        let (width, height) = self.size;

        // Check for zero dimensions
        if width == 0 {
            return Err("World width must be greater than 0".to_string());
        }
        if height == 0 {
            return Err("World height must be greater than 0".to_string());
        }

        // Check minimum size (must be large enough for agents to move)
        const MIN_SIZE: usize = 10;
        if width < MIN_SIZE || height < MIN_SIZE {
            return Err(format!("World dimensions must be at least {}x{} (minimum playable size)", MIN_SIZE, MIN_SIZE));
        }

        // Check maximum size (prevent memory issues)
        const MAX_SIZE: usize = 2000;
        if width > MAX_SIZE || height > MAX_SIZE {
            return Err(format!("World dimensions must not exceed {}x{} (maximum supported size)", MAX_SIZE, MAX_SIZE));
        }

        // Validate resource counts don't exceed world tiles
        let total_tiles = width * height;
        let total_resources = self.initial_resources.wood_nodes
            + self.initial_resources.stone_nodes
            + self.initial_resources.iron_nodes
            + self.initial_resources.food_nodes;

        if total_resources > total_tiles {
            return Err(format!(
                "Total resource nodes ({}) exceeds world tiles ({})",
                total_resources, total_tiles
            ));
        }

        Ok(())
    }
}

impl World {
    /// Somebody put this down, or dropped it, or died holding it.
    pub fn somebody_left_this(&mut self, item: crate::agents::InventoryItem, where_it_is: Position, turn: u32) {
        if item.quantity == 0 {
            return;
        }

        self.dropped.push(Dropped {
            item,
            where_it_is,
            since: turn,
            dried_in_the_sun: 0,
        });
    }

    /// How long a carcass lying in the open is worth going back to.
    ///
    /// Half what a joint keeps in a pack (`FoodDatabase`: raw meat ten days):
    /// out on the grass the flies, the crows and the foxes are at it as well
    /// as the air, and nobody is keeping the sun off it.
    pub const HOW_LONG_A_CARCASS_LIES: u32 = 5 * crate::environment::seasons::TICKS_PER_DAY;

    /// Somebody brought a beast down here and has not taken all of it: this
    /// many joints still on it, killed this turn.
    ///
    /// It goes on the map as a node of `Meat` - the resource the map has
    /// always had for "a kill somebody left" and nothing ever made - so that
    /// it is food like any other to whoever knows it is there: they can walk
    /// to it, weigh it against a berry patch, cut joints off it, and tell
    /// somebody else where it is. Returns its number.
    pub fn a_carcass_lies_here(&mut self, where_it_fell: Position, joints: u32, killed_on: u32) -> Option<usize> {
        if joints == 0 {
            return None;
        }
        self.meat_left_on_kills = self.meat_left_on_kills.saturating_add(u64::from(joints));
        Some(self.put_a_node_down(ResourceNode::a_carcass(where_it_fell, joints, killed_on)))
    }

    /// Carcasses lying past `HOW_LONG_A_CARCASS_LIES` are carrion, and go.
    fn carcasses_go_off(&mut self) {
        let now = self.turn;
        let mut any = false;
        for node in self.resources.iter_mut() {
            if node
                .killed_on
                .is_some_and(|then| now.saturating_sub(then) >= Self::HOW_LONG_A_CARCASS_LIES)
                && node.amount > 0
            {
                self.meat_the_crows_had = self.meat_the_crows_had.saturating_add(u64::from(node.amount));
                node.amount = 0;
                any = true;
            }
        }
        if any {
            self.swept_since_anything_ran_out = false;
        }
    }

    /// What is lying on a given tile, newest first.
    pub fn what_is_lying_at(&self, where_it_is: &Position) -> Vec<&Dropped> {
        let mut here: Vec<&Dropped> = self
            .dropped
            .iter()
            .filter(|left| left.where_it_is == *where_it_is)
            .collect();

        here.reverse();
        here
    }

    /// Take a named thing off the ground here, if it is there.
    pub fn take_off_the_ground(
        &mut self,
        where_it_is: &Position,
        called: &str,
    ) -> Option<crate::agents::InventoryItem> {
        let which = self
            .dropped
            .iter()
            .rposition(|left| left.where_it_is == *where_it_is && left.item.item_id == called)?;

        Some(self.dropped.remove(which).item)
    }

    /// How long a thing lies where it was left before the weather has it.
    ///
    /// A season and a half for anything: long enough that somebody walking the
    /// same country again finds it, short enough that a world does not silt up
    /// with everything anybody ever put down.
    ///
    /// This read 432, which *was* a season and a half - back when a season was
    /// twenty-four days. A season became ninety days and this did not follow,
    /// so it had quietly meant thirty-six days for a while, and food, which
    /// gets a quarter of it, nine. Derived from the season now, so the comment
    /// and the number cannot part company again. The same shape as
    /// `patterns::STILL_WORTH_THE_WALK`, which read 288 against a comment
    /// saying "a season".
    pub const HOW_LONG_A_THING_LIES_THERE: u32 =
        crate::environment::seasons::DAYS_PER_SEASON * 3 / 2 * crate::environment::seasons::TICKS_PER_DAY;

    /// What the weather does to what is lying about.
    ///
    /// Food goes first and goes into the ground, which is where food goes.
    /// Everything else weathers away in its own time.
    /// Cold ground with the earth back over it keeps food.
    ///
    /// What is in a hole goes off at the pace the hole allows, which is
    /// `Pit::how_fast_things_go_off_in_here` and nothing else - bare earth is
    /// a half, a lined pit a quarter, and an open hole is a hole with food in
    /// it and keeps nothing.
    ///
    /// **This used to be done by winding the food's own clock backwards**,
    /// because freshness was derived from the turn a thing was made and there
    /// was no other way to slow it down: on three turns in four the buried
    /// food's `created_turn` was pushed forward with the world. Two units met
    /// in that sentence and neither was named. The hold-back pushed the clock
    /// on by one tick and the cadence asked `now % 2`, which were the same
    /// thing while a step was a tick; once a step became thirty, a pit gave
    /// back a thirtieth of what it took - a buried meal and a carried one came
    /// out of two days at the same 0.83 - and `now % 2` was true at every
    /// step, so bare earth held nothing back at all.
    ///
    /// A rate cannot have that defect. There is no cadence to get out of step
    /// with and no second clock to wind: the hole is a number, the food is a
    /// number, and the time that passed is the time that passed.
    ///
    /// What has gone off in there rots away like anything else.
    fn what_is_buried_keeps(&mut self) {
        let now = self.turn;
        let mut buried_and_lost = 0u64;

        let shaded: std::collections::BTreeSet<Position> = self
            .pits
            .iter()
            .map(|pit| pit.where_it_is)
            .filter(|at| {
                self.grid
                    .get_tile(at)
                    .is_some_and(|tile| tile.terrain.terrain_type == TerrainType::Forest)
            })
            .collect();

        for pit in self.pits.iter_mut() {
            // A store in the cool of the trees keeps better than one out in
            // the open sun: "caches in cool shade".
            let shade = if shaded.contains(&pit.where_it_is) {
                Self::WHAT_THE_SHADE_OF_TREES_KEEPS
            } else {
                1.0
            };
            let in_here = pit.how_fast_things_go_off_in_here() * shade;

            for item in pit.holds.iter_mut() {
                item.goes_off(now, in_here);
            }

            pit.holds.retain(|item| {
                let keeps = item.quantity > 0
                    && item
                        .food_data
                        .as_ref()
                        .is_none_or(|food| food.freshness > 0.0);

                if !keeps && item.food_data.is_some() {
                    buried_and_lost += item.quantity as u64;
                }

                keeps
            });
        }

        self.food_that_rotted_in_the_ground =
            self.food_that_rotted_in_the_ground.saturating_add(buried_and_lost);
    }

    /// What vermin take of what is put by in a day (#357): mice, rats and
    /// beetles, at a share of what is in a store by how it is shut.
    ///
    /// An open hole is a larder for anything; earth over it keeps most out;
    /// a basket or bowl in it keeps out more; a fired pot, which nothing
    /// gnaws through, keeps out nearly all. And a midden beside a store
    /// doubles what comes to it.
    pub fn what_the_vermin_take(&mut self) {
        let middens: Vec<Position> = self.middens.iter().map(|midden| midden.at).collect();
        let mut taken = 0u64;
        for pit in self.pits.iter_mut() {
            let share = pit.what_vermin_get_at() * if middens
                .iter()
                .any(|at| at.distance_to(&pit.where_it_is) <= Pit::A_MIDDEN_DRAWS_VERMIN_FROM)
            {
                2.0
            } else {
                1.0
            };
            let owed = self.vermin_owed.entry(pit.where_it_is).or_insert(0.0);
            for item in pit.holds.iter_mut().filter(|item| item.food_data.is_some()) {
                // Whole units, and the odd one carried off a little at a time
                let due = item.quantity as f32 * share + *owed;
                let gone = (due.floor() as u32).min(item.quantity);
                *owed = due - gone as f32;
                item.quantity -= gone;
                taken += gone as u64;
                pit.gnawed += gone;
            }
            pit.holds.retain(|item| item.quantity > 0);
        }
        self.food_the_vermin_took = self.food_the_vermin_took.saturating_add(taken);
    }

    /// How far off a hungry scavenger smells a midden, a carcass or an open
    /// store: half a kilometre.
    pub const A_SCAVENGER_SMELLS_IT_FROM: i32 = 50;

    /// What a scavenger takes at a time, in units of food.
    pub const WHAT_A_SCAVENGER_TAKES: u32 = 3;

    /// Hungry flesh-eaters and omnivores come to what a camp leaves lying
    /// (#357): a midden, a carcass with meat on it, a store left open. They
    /// walk to it, and take from it when they are there - so waste and a
    /// careless store bring wolves and bears to a camp.
    pub fn what_draws_the_scavengers(&mut self) {
        use crate::environment::fauna::DietType;

        // What there is to come to
        let mut draws: Vec<Position> = self
            .middens
            .iter()
            .filter(|midden| self.grid.get_tile(&midden.at).is_some_and(|tile| tile.soil.is_foul()))
            .map(|midden| midden.at)
            .collect();
        draws.extend(
            self.pits
                .iter()
                .filter(|pit| !pit.covered && pit.how_much_is_in_it() > 0)
                .map(|pit| pit.where_it_is),
        );
        draws.extend(
            self.resources
                .iter()
                .filter(|node| node.resource_type == ResourceType::Meat && node.amount > 0)
                .map(|node| node.position),
        );
        if draws.is_empty() {
            return;
        }

        // Who comes, and how far each gets in a turn
        let smells = Self::A_SCAVENGER_SMELLS_IT_FROM;
        let coming: Vec<(usize, Position, i32)> = self
            .animals
            .get_all()
            .iter()
            .enumerate()
            .filter(|(_, animal)| animal.is_alive() && animal.is_wild() && !animal.is_kept())
            .filter(|(_, animal)| animal.hunger >= animal.max_hunger * 0.5)
            .filter_map(|(index, animal)| {
                let species = self.animals.get_species(&animal.species_id)?;
                if species.diet == DietType::Herbivore {
                    return None;
                }
                let at = Position::new(animal.position.0, animal.position.1);
                let nearest = draws
                    .iter()
                    .filter(|draw| (draw.x - at.x).abs().max((draw.y - at.y).abs()) <= smells)
                    .min_by_key(|draw| ((draw.x - at.x).abs().max((draw.y - at.y).abs()), draw.x, draw.y))?;
                Some((index, *nearest, animal.how_far_it_gets_in_a_turn(species)))
            })
            .collect();

        for (index, draw, pace) in coming {
            let animal = &mut self.animals.get_all_mut()[index];
            let (dx, dy) = (draw.x - animal.position.0, draw.y - animal.position.1);
            if dx.abs().max(dy.abs()) > 1 {
                animal.position.0 += dx.clamp(-pace, pace);
                animal.position.1 += dy.clamp(-pace, pace);
                continue;
            }

            // There: it eats
            let mut took = 0;
            if let Some(number) = self
                .resources
                .iter()
                .position(|node| node.position == draw && node.resource_type == ResourceType::Meat && node.amount > 0)
            {
                let node = &mut self.resources[number];
                took = Self::WHAT_A_SCAVENGER_TAKES.min(node.amount);
                node.amount -= took;
                let _ = self.did_that_empty_it(number);
            } else if let Some(pit) = self.pits.iter_mut().find(|pit| pit.where_it_is == draw && !pit.covered) {
                if let Some(food) = pit.holds.iter().find(|item| Pit::is_it_food(item)).map(|item| item.item_id.clone()) {
                    took = pit.take_out(&food, Self::WHAT_A_SCAVENGER_TAKES);
                }
                self.food_the_scavengers_took = self.food_the_scavengers_took.saturating_add(took as u64);
            } else {
                // Picking over a midden
                took = 1;
            }
            let animal = &mut self.animals.get_all_mut()[index];
            animal.feed(animal.max_hunger * 0.15 * took as f32);
        }
    }

    /// What a store in the shade of trees ages at, against one in the open.
    pub const WHAT_THE_SHADE_OF_TREES_KEEPS: f32 = 0.75;

    /// Whether a rack stands at a place, or one step off it.
    pub fn a_rack_within_reach(&self, at: Position) -> Option<Position> {
        self.racks
            .iter()
            .copied()
            .find(|rack| (rack.x - at.x).abs().max((rack.y - at.y).abs()) <= Self::WITHIN_REACH_OF_A_RACK)
    }

    /// How far off a rack can be hung from.
    pub const WITHIN_REACH_OF_A_RACK: i32 = 1;

    /// How much faster a thing dries hung up than laid on the ground, with
    /// the air all round it; and how much of the rain it takes, hung up and
    /// shedding it.
    pub const WHAT_A_RACK_DOES_FOR_DRYING: u32 = 2;
    pub const WHAT_OF_THE_RAIN_A_RACK_TAKES: f32 = 0.5;

    /// Whether a thing laid out will dry through before it turns.
    ///
    /// Strips cut off a carcass will. A berry will - it is mostly skin. A
    /// whole fish will not: the outside dries and the inside goes on being a
    /// fish, and by evening the whole of it is carrion. That is the
    /// difference a people here can actually see, and it is the only route
    /// they have to anything that keeps.
    pub fn will_this_dry(what: &str) -> bool {
        // Flesh dries once somebody has cut it, and not before. A whole beast
        // laid in the sun goes off; a joint of it takes most of a week and a
        // strip of it two days - see `nutrition::Piece`.
        if crate::world::nutrition::Piece::is_it_flesh(what) {
            return crate::world::nutrition::Piece::of(what) != crate::world::nutrition::Piece::Whole;
        }

        what.ends_with("strips")
            || what.ends_with("portions")
            || matches!(what, "food" | "berries" | "greens" | "grain" | "roots")
    }

    /// How much faster a thing goes off lying in the open than it does in a
    /// pack.
    const WHAT_THE_WEATHER_ADDS: u32 = 3;

    /// And in the shade, out of both sun and rain.
    ///
    /// Still worse than a pack, because a pack is carried indoors and out of
    /// the way of everything that eats carrion.
    const WHAT_SHADE_ADDS: u32 = 2;

    /// How much sun a thing has to sit in before it is dried through.
    ///
    /// Two days of clear weather, which on this calendar is a real wait: rain
    /// in the middle of it does not undo the drying but it does stop it, so a
    /// wet fortnight is a fortnight nothing gets preserved.
    /// Superseded by `nutrition::Piece::how_long_it_takes_to_dry`, which asks
    /// the question this constant could not: how big is the piece.
    #[allow(dead_code)]
    const HOW_LONG_DRYING_TAKES: u32 = 2 * crate::environment::seasons::TICKS_PER_DAY;

    /// How often the weathering pass runs, which is what the extra ageing is
    /// reckoned against.
    ///
    /// The fourth spelling of one cadence, and the plainest: it sat next to a
    /// `% 10` in the same file that it had to agree with, and said so in its
    /// own doc comment. Derived now, so the ageing and the running of it
    /// cannot drift apart.
    const HOW_OFTEN_THE_WEATHER_GETS_AT_IT: u32 = crate::environment::seasons::ONCE_A_DAY;

    /// What share of what a plant is carrying comes off it each pass, once
    /// the season it bears in has passed.
    ///
    /// The plant pass runs every ten turns, so at a quarter a hedgerow is
    /// four fifths bare within five days of the season turning and all but
    /// empty inside a fortnight. That is what fruit does.
    ///
    /// A first cut used a twentieth and left 472 units of berries hanging on
    /// bushes in midwinter - most of a season's crop still on the branch in
    /// the snow, which is not a lean season, it is autumn with worse weather.
    const WHAT_FALLS_OFF_A_TURN: f32 = 0.25;

    /// The pit dug on this tile, if there is one.
    pub fn pit_at(&self, where_it_is: Position) -> Option<&Pit> {
        self.pits.iter().find(|pit| pit.where_it_is == where_it_is)
    }

    /// The same, to put something in or take something out of.
    pub fn pit_at_mut(&mut self, where_it_is: Position) -> Option<&mut Pit> {
        self.pits
            .iter_mut()
            .find(|pit| pit.where_it_is == where_it_is)
    }

    /// The nearest pit with anything in it, and how far off it is.
    pub fn nearest_full_pit(&self, from: Position, within: u32) -> Option<(&Pit, u32)> {
        self.pits
            .iter()
            .filter(|pit| pit.has_food())
            .map(|pit| {
                let paces = from.distance_to(&pit.where_it_is);
                (pit, paces)
            })
            .filter(|(_, paces)| *paces <= within)
            .min_by_key(|(_, paces)| *paces)
    }

    /// How much food is in the ground about here.
    ///
    /// The whole larder within walking distance, not one hole. A person can
    /// see the pits round their own camp, and how full a store is, is a
    /// question about the store and not about whichever hole they happen to
    /// be standing over.
    pub fn how_much_is_in_the_ground_near(&self, from: Position, within: u32) -> u32 {
        self.pits
            .iter()
            .filter(|pit| from.distance_to(&pit.where_it_is) <= within)
            .map(|pit| pit.how_much_is_in_it())
            .sum()
    }

    /// The nearest pit with room in it.
    pub fn nearest_pit_with_room(&self, from: Position, within: u32) -> Option<(&Pit, u32)> {
        self.pits
            .iter()
            .filter(|pit| pit.has_room())
            .map(|pit| {
                let paces = from.distance_to(&pit.where_it_is);
                (pit, paces)
            })
            .filter(|(_, paces)| *paces <= within)
            .min_by_key(|(_, paces)| *paces)
    }

    fn what_is_lying_about_weathers(&mut self) {
        let now = self.turn;
        let mut dried: Vec<(Position, String)> = Vec::new();

        // What is lying out in the weather goes off faster than what is in
        // somebody's pack. Sun, rain and flies get at it, and until now they
        // did not: a thing picked up off the grass a fortnight after it was
        // dropped was exactly as fresh as the day it fell.
        // What the sky is doing to whatever is lying in it.
        //
        // Rain rots anything. Sun dries what is thin enough to dry - strips
        // cut off a carcass, berries - and rots what is not: a whole fish
        // left out in the sun is carrion by evening, and the same fish cut
        // down and laid out keeps for a season. That difference is the whole
        // of what a people here can learn about preserving anything, and it
        // is the world that teaches it rather than anything written down.
        // How hard it is coming down, rather than whether it is. A drizzle
        // and a thunderstorm were the same event: `WHAT_THE_WEATHER_ADDS` was
        // a constant and the intensity - which the weather has always
        // reported - was thrown away at the first comparison.
        let how_hard_it_rains = self.climate.weather.weather_type.precipitation_intensity();
        let sunny = matches!(
            self.climate.weather.weather_type,
            crate::environment::WeatherType::Clear
                | crate::environment::WeatherType::PartlyCloudy
        );

        // What is lying under a roof, which the sky cannot get at either way.
        //
        // "Nothing yet distinguishes food under a roof from food in the
        // open": shade was a constant rather than a question about where the
        // thing was lying. It is a question now, and it cuts both ways - a
        // thing under a roof does not rot in the rain and does not dry in the
        // sun either.
        let under_a_roof: std::collections::BTreeSet<Position> = self
            .buildings
            .iter()
            .map(|building| building.position)
            .collect();

        let racks: std::collections::BTreeSet<Position> = self.racks.iter().copied().collect();

        for left in self.dropped.iter_mut() {
            if left.item.food_data.is_none() {
                continue;
            }

            let sheltered = under_a_roof.contains(&left.where_it_is);
            let hung_up = racks.contains(&left.where_it_is) && !sheltered;
            let thin_enough_to_dry = Self::will_this_dry(&left.item.item_id);
            let drying = sunny && thin_enough_to_dry && !sheltered;

            // What the sky is worth as somewhere to keep a thing, on the same
            // scale as a pack or a pit: one changes nothing, and lying out in
            // weather is worse than one. A day spent drying is a day the sky
            // is doing something else, and costs no more than a day in a pack.
            let mut out_in_it = crate::environment::tags::WHAT_A_BARE_PACK_KEEPS;

            if drying {
                let air = if hung_up { Self::WHAT_A_RACK_DOES_FOR_DRYING } else { 1 };
                left.dried_in_the_sun += Self::HOW_OFTEN_THE_WEATHER_GETS_AT_IT * air;
            } else {
                // Rain gets at everything, and how much depends on how hard
                // it is coming down. Sun gets at anything too thick to dry
                // through before it turns, and at full strength - there is
                // nothing gentle about a hot afternoon and a whole carcass.
                let in_the_open = if sheltered {
                    // The sky gets at nothing under a roof. What is left is
                    // the shade case, which still costs something, because
                    // nothing keeps out of doors.
                    0.0
                } else if sunny && !thin_enough_to_dry {
                    1.0
                } else if hung_up {
                    how_hard_it_rains * Self::WHAT_OF_THE_RAIN_A_RACK_TAKES
                } else {
                    how_hard_it_rains
                };

                // Shade is the floor and the open sky is the ceiling; a
                // drizzle sits between them rather than at the top of the
                // range with a thunderstorm.
                let shade = Self::WHAT_SHADE_ADDS as f32;
                let worst = Self::WHAT_THE_WEATHER_ADDS as f32;

                out_in_it = shade + (worst - shade) * in_the_open.clamp(0.0, 1.0);
            }

            // How long it has to lie there is a question about how small it
            // was cut. This was one flat number for everything, so a joint
            // dried as fast as a strip and there was no reason on earth to
            // cut a thing into strips.
            let long_enough = left.dried_in_the_sun
                >= crate::world::nutrition::Piece::of(&left.item.item_id)
                    .how_long_it_takes_to_dry();

            // The sun's work is done before the weather's is charged, so that
            // the day a thing dries through is the first day it keeps like a
            // dried thing. `set_preparation` puts the clock at `now`, which
            // leaves nothing for the pass below to spend - the change of tag
            // takes effect from the moment it happens and does not reach
            // backwards over the fortnight it spent turning in the rain.
            if let Some(food) = left.item.food_data.as_mut() {
                if long_enough && food.preparation == crate::world::nutrition::PreparationState::Raw
                {
                    food.set_preparation(
                        crate::world::nutrition::PreparationState::Dried,
                        now,
                    );
                    dried.push((left.where_it_is, left.item.item_id.clone()));
                }
            }

            left.item.goes_off(now, out_in_it);
        }

        self.what_dried_in_the_sun.extend(dried);

        let mut wasted = 0u64;

        self.dropped.retain(|left| {
            // Food that has gone off entirely is not food any more, whatever
            // the clock says about how long it has lain there
            if left
                .item
                .food_data
                .as_ref()
                .is_some_and(|food| food.freshness <= 0.0)
            {
                wasted += left.item.quantity as u64;
                return false;
            }

            let lain = now.saturating_sub(left.since);

            // What is hung on a rack stays there until somebody takes it down
            if racks.contains(&left.where_it_is) {
                return true;
            }

            let gone = if left.item.food_data.is_some() {
                lain >= Self::HOW_LONG_A_THING_LIES_THERE / 4
            } else {
                lain >= Self::HOW_LONG_A_THING_LIES_THERE
            };

            if gone && left.item.food_data.is_some() {
                wasted += left.item.quantity as u64;
            }

            !gone
        });

        self.food_that_rotted_where_it_lay =
            self.food_that_rotted_where_it_lay.saturating_add(wasted);
    }

    /// How many different unknown plants grow in a world.
    ///
    /// Few enough that a people can get through them in a few generations,
    /// and enough that getting through them costs somebody.
    pub const HOW_MANY_STRANGE_PLANTS: u8 = 4;

    /// Which of them turn out to be food, drawn fresh for each world.
    ///
    /// Always at least one of each, so no world is a world where curiosity is
    /// simply free and none is a world where it is simply fatal.
    fn draw_the_strange_plants() -> Vec<bool> {
        use rand::seq::SliceRandom;

        let how_many = Self::HOW_MANY_STRANGE_PLANTS as usize;
        let mut what_they_are: Vec<bool> = (0..how_many).map(|i| i % 2 == 0).collect();
        what_they_are.shuffle(&mut crate::core::dice::roll());
        what_they_are
    }

    /// Whether a strange plant of this kind feeds a person.
    ///
    /// The world knows. Nobody living in it does.
    pub fn does_this_one_feed_you(&self, kind: u8) -> bool {
        self.what_the_strange_plants_are
            .get(kind as usize)
            .copied()
            .unwrap_or(false)
    }

    pub fn new(config: WorldConfig) -> Self {
        Self::made_with(config, Some(AnimalSpawnConfig::default()))
    }

    /// A world, and what fauna it opens with.
    ///
    /// `None` means a country with its foliage and its assumed lower tiers
    /// and nothing standing on it, which is what
    /// [`World::let_the_country_come_up`] starts from.
    fn made_with(config: WorldConfig, fauna: Option<AnimalSpawnConfig>) -> Self {
        let mut grid = Grid::new(config.size.0, config.size.1);
        match config.terrain {
            TerrainStyle::Scattered => grid.generate_terrain(),
            TerrainStyle::Smooth => grid.generate_smooth_terrain(),
        }

        let mut world = Self {
            grid,
            resources: Vec::new(),
            buildings: Vec::new(),
            storehouse_inventory: Inventory::new(10000), // Large capacity
            marketplace: Marketplace::new(),
            climate: ClimateManager::default(),
            heat_sources: HeatSourceRegistry::new(),
            // What a map will hold at the very outside. These are not the
            // carrying capacity - what a country will feed is a question for
            // the grass on it - they are the point past which the vectors
            // stop growing, and so they have to be a question about area
            // rather than a number somebody picked for a fifty by fifty map.
            animals: AnimalManager::new(Grid::at_the_very_outside(
                config.size.0 * config.size.1,
                Self::MOST_ANIMALS_A_SMALL_MAP_HOLDS,
            )),
            plants: PlantManager::new(Grid::at_the_very_outside(
                config.size.0 * config.size.1,
                Self::MOST_PLANTS_A_SMALL_MAP_HOLDS,
            )),
            combat_manager: combat::CombatManager::new(),
            crafting_manager: crafting::CraftingManager::new(),
            turn: 0,
            config: config.clone(),
            resource_nodes: std::collections::BTreeMap::new(),
            zone_manager: zoning::ZoneManager::new(),
            road_network: path_planning::RoadNetwork::new(),
            territory_manager: territory::TerritoryManager::new(),
            what_the_strange_plants_are: Self::draw_the_strange_plants(),
            terrain_style: config.terrain,
            pieces: std::sync::OnceLock::new(),
            dropped: Vec::new(),
            snares: Vec::new(),
            racks: Vec::new(),
            bedding: Vec::new(),
            folds: Vec::new(),
            thorn_hedges: Vec::new(),
            farmsteads: Vec::new(),
            farmsteads_founded: 0,
            farmsteads_given_up: 0,
            farmsteads_moved: 0,
            farmsteads_on_free_land: 0,
            farmstead_moves_held_for_crops: 0,
            crops_left_by_moves: 0,
            middens: Vec::new(),
            latrines: Vec::new(),
            fish_traps: Vec::new(),
            pits: Vec::new(),
            where_it_was_worked_out: std::collections::BTreeSet::new(),
            what_dried_in_the_sun: Vec::new(),
            food_that_rotted_where_it_lay: 0,
            food_that_rotted_in_the_ground: 0,
            food_the_vermin_took: 0,
            meat_left_on_kills: 0,
            meat_the_crows_had: 0,
            carriers_taken_on: 0,
            joints_carried_for_a_share: 0,
            joints_kept_as_pay: 0,
            beasts_driven_off: 0,
            thorn_hedges_closed: 0,
            beasts_the_thorns_turned: 0,
            watches_kept: 0,
            woken_by_the_watch: 0,
            people_run_down: 0,
            beasts_struck_by_night: 0,
            beasts_struck_by_day: 0,
            beasts_warned_by_night: 0,
            beasts_warned_by_day: 0,
            sparing_harvests: 0,
            wildfires: 0,
            burns_set: 0,
            stands_burnt: 0,
            fires_set_from: Vec::new(),
            cuts_to_the_stool: 0,
            ditches_dug: 0,
            ditches_dug_from: Vec::new(),
            compost_dug: 0,
            stores_lined: 0,
            stores_sealed: 0,
            field_crop_fallen: 0,
            field_crop_brought_in: 0,
            crops_that_failed: 0,
            crops_that_paid: 0,
            crops_ripened_short_for: Vec::new(),
            worn_fields_mucked: 0,
            granaries_built: 0,
            staple_fields_sown: 0,
            new_ground_broken_by: [0; 4],
            new_ground_broken_away_from_home: 0,
            field_crop_fallen_by_distance: [0; 3],
            field_crop_brought_in_by_distance: [0; 3],
            skins_off_carcasses: std::collections::BTreeMap::new(),
            field_crop_fallen_where: Vec::new(),
            crops_ripened_full: 0,
            crops_ripened_short: 0,
            fields_hedged: 0,
            wounds_cleaned: 0,
            wounds_cauterised: 0,
            wounds_stitched: 0,
            poultices_laid: 0,
            teas_made: 0,
            wounds_turned: 0,
            bones_broken: 0,
            bones_set: 0,
            bones_knit_crooked: 0,
            bones_knit_straight: 0,
            hard_births: 0,
            children_lost_at_birth: 0,
            mothers_lost_in_childbirth: 0,
            births_with_a_midwife: 0,
            calls_raised: 0,
            heard_a_call: 0,
            blows_a_call_would_have_spared: 0,
            food_grabbed_before_running: 0,
            better_hands_seen: 0,
            fields_sown_thin: 0,
            fields_sown_thick: 0,
            fields_sown_measured: 0,
            beasts_lately_seen: Vec::new(),
            crops_lost_to_the_season: Vec::new(),
            crops_settled: Vec::new(),
            lessons_taught: 0,
            food_the_scavengers_took: 0,
            vermin_owed: BTreeMap::new(),
            stores_robbed: BTreeMap::new(),
            days_gone_by: 0,
            growing_days: std::collections::VecDeque::new(),
            first_day_logged: 0,
            where_people_are: None,
            nobody_sleeps: false,
            where_the_nodes_are: node_index::WhereTheNodesAre::default(),
            swept_since_anything_ran_out: false,
        };



        // Place initial resources, as many of them as this much ground
        // should carry rather than as many as the config names - see
        // `ResourceConfig::spread_over`.
        let for_this_map = config
            .initial_resources
            .spread_over(config.size.0 * config.size.1);
        world.generate_resources(&for_this_map);

        // No building is waiting. A finished longhouse used to stand at the
        // centre of every new world; a people that arrives as hunters and
        // gatherers puts up what it can carry or find, and a longhouse is a
        // settled people's building (ISSUES_FOUND #346).

        // Stock the country with what grows on it
        world.prime_the_springs();

        world.plants.spawn_naturalistic(&world.grid);

        // Spawn initial wildlife based on terrain
        if let Some(spawn_config) = fauna {
            world.animals.spawn_naturalistic(&world.grid, &spawn_config);
        } else {
            // A country with nothing on it still has to know how big it is,
            // which is otherwise `spawn_naturalistic`'s doing.
            world.animals.knows_how_big_the_world_is(&world.grid);
        }

        // And stock the lower tiers, which are a population rather than
        // records - see `SmallLife`. A country is not empty of rabbits on the
        // morning it is made, and until this ran a world had none until its
        // first turn: anything that asked what was living on a piece of
        // ground before then was told nothing was.
        world
            .animals
            .stock_the_small_life(&world.grid, world.climate.current_season());

        world
    }

    /// The order a country comes up in: what goes on the map at each stage,
    /// and what band of grazers goes with it.
    ///
    /// The chain from the bottom, each tier admitted onto ground that will
    /// already feed it. The small predators go on first because what they
    /// live on - the assumed grazers and rodents - is a population on every
    /// hunting ground from the morning the world is made, so they need
    /// nothing put down for them. The medium browsers and the middle
    /// predators go on together, then the large herbivores, and the wolves
    /// and the lions last, onto a country that has herds in it.
    /// The size band only bites on a stage that admits `PrimaryConsumer`;
    /// the other two carry the whole band and are decided by their tier list
    /// alone, which is clearer than an inverted range doing the work
    /// silently.
    pub const THE_ORDER_A_COUNTRY_COMES_UP_IN: [(&'static [TrophicRole], (AnimalSize, AnimalSize)); 4] = [
        // The small predators, onto the assumed layers and nothing else.
        (
            &[TrophicRole::SmallPredator],
            (AnimalSize::Tiny, AnimalSize::Huge),
        ),
        // The browsers up to a deer, and what lives off them and off the
        // small life.
        (
            &[TrophicRole::PrimaryConsumer, TrophicRole::MidPredator],
            (AnimalSize::Tiny, AnimalSize::Medium),
        ),
        // Then the cattle, the elk and the mammoth.
        (
            &[TrophicRole::PrimaryConsumer],
            (AnimalSize::Large, AnimalSize::Huge),
        ),
        // And the wolves and the lions, onto a country with herds in it.
        (
            &[TrophicRole::TopPredator],
            (AnimalSize::Tiny, AnimalSize::Huge),
        ),
    ];

    /// Let a country come up in the order a country comes up in, instead of
    /// arriving whole on one morning.
    ///
    /// The specification: "start with the foliage and let it spread out,
    /// colonizing the map. Once it is established, add the assumed small
    /// creatures and small predators until they get established. Then add
    /// the medium assumed creatures and predators and let them get
    /// established before introducing the large herbivores and eventually
    /// the large predators."
    ///
    /// **What this buys is a legible failure, and that is worth more here
    /// than the realism.** A world stocked all at once and left alone for two
    /// years tells you that its kestrels are gone; it does not tell you
    /// whether they starved because the layer under them was too thin,
    /// because they were put on ground that never suited them, or because
    /// something ate them first. A tier that arrives on its own, onto a
    /// country that is already standing still, fails visibly and alone.
    ///
    /// It also gives the model a definition of *settled*, which it has never
    /// had: each stage is admitted onto ground that held its numbers through
    /// the last one, and the report says which stages did.
    ///
    /// It is not a fix for a country that will not carry a tier. If the
    /// steady state cannot feed a kestrel, this reaches nought kestrels more
    /// slowly and more legibly, and the arithmetic of what a kestrel eats is
    /// still where the answer is.
    pub fn let_the_country_come_up(
        config: WorldConfig,
        days_a_tier_gets: usize,
    ) -> (Self, Vec<HowATierCameUp>) {
        // The foliage and the assumed layers, and nothing standing on them.
        let mut world = Self::made_with(config, None);
        world.let_it_stand(days_a_tier_gets);

        let mut how_it_went = Vec::new();
        for (tiers, grazers) in Self::THE_ORDER_A_COUNTRY_COMES_UP_IN {
            let before = world.animals.how_many_are_alive();
            world
                .animals
                .spawn_naturalistic(&world.grid, &AnimalSpawnConfig::only(tiers, grazers));
            let put_down = world.animals.how_many_are_alive().saturating_sub(before);

            world.let_it_stand(days_a_tier_gets);

            how_it_went.push(HowATierCameUp {
                tiers: tiers.to_vec(),
                grazers,
                put_down,
                standing_after: world.animals.how_many_are_alive(),
            });
        }

        (world, how_it_went)
    }

    /// Leave the country to itself for a while.
    fn let_it_stand(&mut self, days: usize) {
        for _ in 0..days * crate::environment::seasons::TICKS_PER_DAY as usize {
            self.take_a_turn();
        }
    }

    /// The most animals a fifty by fifty map will hold, scaled up from there.
    ///
    /// Room, not carrying capacity. A thousand animals on a quarter of a
    /// square kilometre is already far more than the ground would feed; what
    /// this stops is a vector growing without bound if something upstream
    /// goes wrong.
    const MOST_ANIMALS_A_SMALL_MAP_HOLDS: usize = 1000;

    /// The most plants a fifty by fifty map will hold, scaled up from there.
    ///
    /// A `Plant` here is the standing growth on its cell rather than one
    /// stem - a hundred square metres of hazel is one of these - so two per
    /// cell is generous.
    const MOST_PLANTS_A_SMALL_MAP_HOLDS: usize = 5000;

    /// How many patches of each unknown plant a world carries.
    const PATCHES_OF_EACH_STRANGE_PLANT: u32 = 4;

    /// How much stands in one of them.
    const WHAT_A_STRANGE_PATCH_CARRIES: u32 = 30;

    /// Put the unknown plants about the country.
    ///
    /// On open ground, like anything else that grows, and scattered rather than
    /// clustered: the point is that a people walking about its own country
    /// keeps coming across them, and has to decide each time whether today is
    /// the day somebody tries one.
    fn scatter_the_strange_plants(
        &mut self,
        today: u32,
        taken: &mut std::collections::BTreeSet<(i32, i32)>,
    ) {
        use rand::Rng;

        let mut rng = crate::core::dice::roll();
        let width = self.grid.width as i32;
        let height = self.grid.height as i32;

        for kind in 0..Self::HOW_MANY_STRANGE_PLANTS {
            let mut placed = 0;
            let mut tries = 0;

            while placed < Self::PATCHES_OF_EACH_STRANGE_PLANT && tries < 400 {
                tries += 1;

                let where_it_is = Position::new(
                    rng.gen_range(0..width),
                    rng.gen_range(0..height),
                );

                let will_grow = self
                    .grid
                    .get_tile(&where_it_is)
                    .map(|tile| tile.terrain.can_be_tilled())
                    .unwrap_or(false);

                if !will_grow {
                    continue;
                }

                // This had a fourth spelling of "is anything standing here"
                // and walked the whole resource list to answer it, four
                // hundred times per kind of plant. It asks the register the
                // other spawners use now.
                if taken.contains(&(where_it_is.x, where_it_is.y)) {
                    continue;
                }
                taken.insert((where_it_is.x, where_it_is.y));

                let mut patch = ResourceNode::of_kind(
                    ResourceType::StrangePlant,
                    where_it_is,
                    Self::WHAT_A_STRANGE_PATCH_CARRIES,
                    kind,
                );

                // Nobody knows what these do, including when they bear - but
                // they do bear, and out of season there is nothing on them.
                // This is the *third* spawner in this project and it had its
                // own vocabulary too: it does not go through
                // `what_this_ground_carries`, so the seeding fix reached the
                // hedgerows and not these. A test written for the fix is what
                // found it.
                if !ResourceType::StrangePlant.is_it_bearing(today) {
                    patch.amount = 0;
                }

                self.resources.push(patch);
                placed += 1;
            }
        }
    }

    fn generate_resources(&mut self, config: &ResourceConfig) {
        let mut rng = crate::core::dice::roll();

        // What is standing on the plants depends on the date the world opens,
        // not only on the ground - see `what_this_ground_carries`.
        let today = self.climate.calendar.day_of_year;

        // The ground already spoken for, asked once and carried through all
        // three spawners rather than re-derived per node - see
        // `World::what_ground_is_taken`.
        let mut taken = self.what_ground_is_taken();

        // Generate basic resources (legacy method for backward compatibility)
        self.generate_basic_resources(config, today, &mut rng, &mut taken);

        // Generate additional resources using naturalistic spawning
        if config.use_naturalistic_spawning {
            self.generate_naturalistic_resources(config, today, &mut taken);
        }

        // And the things nobody has tried
        self.scatter_the_strange_plants(today, &mut taken);

        // Update resource_nodes map for spatial queries
        self.update_resource_node_map();
    }

    /// Generate basic resources (wood, stone, iron, food)
    fn generate_basic_resources(
        &mut self,
        config: &ResourceConfig,
        today: u32,
        rng: &mut impl Rng,
        taken: &mut std::collections::BTreeSet<(i32, i32)>,
    ) {
        // On smooth country, one in three of each by the water (#316): see
        // `somewhere_by_the_water`.
        let smooth = self.terrain_style == TerrainStyle::Smooth;
        let by_the_water = |n: usize| smooth && n % 3 == 0;
        let (mut waterside_trees, mut river_stone) = if smooth {
            (
                self.every_tile_of(&[TerrainType::Riverbank, TerrainType::Wetland]),
                self.every_tile_of(&[TerrainType::Riverbank, TerrainType::Beach]),
            )
        } else {
            (Vec::new(), Vec::new())
        };

        // Generate wood nodes (in forest areas)
        for n in 0..config.wood_nodes {
            let pos = if by_the_water(n) {
                Self::somewhere_by_the_water(&mut waterside_trees, taken)
            } else {
                None
            }
            .unwrap_or_else(|| self.find_random_terrain_position(TerrainType::Forest, taken));
            self.resources.push(ResourceNode::new(
                ResourceType::Wood,
                pos,
                rng.gen_range(50..150),
            ));
        }

        // Generate stone nodes (in mountain and hills areas)
        for n in 0..config.stone_nodes {
            let terrain = if rng.gen::<f32>() < 0.7 {
                TerrainType::Mountain
            } else {
                TerrainType::Hills
            };
            let pos = if by_the_water(n) {
                Self::somewhere_by_the_water(&mut river_stone, taken)
            } else {
                None
            }
            .unwrap_or_else(|| self.find_random_terrain_position(terrain, taken));
            self.resources.push(ResourceNode::new(
                ResourceType::Stone,
                pos,
                rng.gen_range(80..200),
            ));
        }

        // Generate iron nodes (rare, in mountains)
        for _ in 0..config.iron_nodes {
            let pos = self.find_random_terrain_position(TerrainType::Mountain, taken);
            self.resources.push(ResourceNode::new(
                ResourceType::Iron,
                pos,
                rng.gen_range(30..100),
            ));
        }

        // Generate food nodes (in plains and meadows).
        //
        // How much a bush carries comes from the same table the clustered
        // resources use, and how much *this* bush carries comes from the
        // ground it is rooted in. Both of those used to be a hard-coded
        // `gen_range(20..60)` sitting here, out of reach of anything that
        // thought it was setting the world's food supply - see
        // ISSUES_FOUND #57.
        for _ in 0..config.food_nodes {
            let terrain = if rng.gen::<f32>() < 0.6 {
                TerrainType::Plains
            } else {
                TerrainType::Meadow
            };
            let pos = self.find_random_terrain_position(terrain, taken);
            let (thin, heavy) =
                resource_spawning::TerrainResourceMapper::amount_range(ResourceType::Food);
            self.resources
                .push(resource_spawning::what_this_ground_carries(
                    &self.grid,
                    ResourceType::Food,
                    pos,
                    rng.gen_range(thin..=heavy),
                    today,
                ));
        }

        // Wild leaf and shoot, and the first roots. What a hedgerow gives
        // before anything has ripened - thin, plentiful and only there for
        // its own few weeks of the year. Rather more patches than there are
        // berry bushes, because a person living on greens has to pick a great
        // many of them.
        for (what, how_many) in [
            (ResourceType::Greens, config.food_nodes * 3),
            (ResourceType::Roots, config.food_nodes * 2),
            // Wild vetch and pea. Thin on the ground compared to the leaf -
            // a wild legume is not a crop until somebody sows it - but there
            // has to be some of it somewhere for anybody to find out what it
            // is, which is the same reason there is wild grain.
            (ResourceType::Legumes, config.food_nodes),
        ] {
            let (thin, heavy) = resource_spawning::TerrainResourceMapper::amount_range(what);

            for _ in 0..how_many {
                let terrain = if rng.gen::<f32>() < 0.5 {
                    TerrainType::Meadow
                } else {
                    TerrainType::Plains
                };
                let pos = self.find_random_terrain_position(terrain, taken);
                self.resources
                    .push(resource_spawning::what_this_ground_carries(
                        &self.grid,
                        what,
                        pos,
                        rng.gen_range(thin..=heavy),
                        today,
                    ));
            }
        }

        // The mast, under the trees that drop it.
        //
        // Fewer stands than there are berry bushes and far heavier ones: a
        // wood in October is one place where a great deal of food is on the
        // ground at once, for a few weeks, and how much depends on whether
        // this is a mast year - see `ResourceType::how_heavy_the_mast_is`.
        {
            let (thin, heavy) =
                resource_spawning::TerrainResourceMapper::amount_range(ResourceType::Nuts);
            let this_year = self.climate.calendar.year;

            for _ in 0..config.food_nodes {
                let terrain = if rng.gen::<f32>() < 0.75 {
                    TerrainType::Forest
                } else {
                    TerrainType::Hills
                };
                let pos = self.find_random_terrain_position(terrain, taken);
                self.resources
                    .push(resource_spawning::what_this_ground_carries_in(
                        &self.grid,
                        ResourceType::Nuts,
                        pos,
                        rng.gen_range(thin..=heavy),
                        today,
                        this_year,
                    ));
            }
        }

        // Salt: rare, and in two quite different places.
        //
        // On a flat, where a shallow sea dried up and left what was in it, it
        // can be picked up off the ground. In a seam in the hills it has to
        // be broken out. Both are scarce on purpose - a settlement that has
        // neither has to boil the sea for it or go without, and going without
        // is what most inland peoples actually did.
        for (terrain, how_many, carrying) in [
            (TerrainType::SaltFlat, Self::HOW_MANY_SALT_FLATS_CARRY, (40, 110)),
            (TerrainType::Mountain, Self::HOW_MANY_SEAMS_IN_THE_HILLS, (15, 45)),
        ] {
            for _ in 0..how_many {
                // Only where the ground for it actually exists. A world with
                // no coast has no flats, and asking for a position on terrain
                // that is not there would put salt in the middle of a wood.
                if !self.is_there_any_of_this_terrain(terrain) {
                    continue;
                }
                let pos = self.find_random_terrain_position(terrain, taken);
                self.resources.push(ResourceNode::new(
                    ResourceType::Salt,
                    pos,
                    rng.gen_range(carrying.0..carrying.1),
                ));
            }
        }

        // Flint, weathered out of the chalk: beds of it in the hills, and
        // nodules washed down into the gravels of the river banks (#373).
        // Commoner than salt and nowhere near as common as stone - a people
        // in chalk country walks past it daily and a people on a plain never
        // sees any.
        for (terrain, how_many, carrying) in [
            (TerrainType::Hills, Self::HOW_MANY_FLINT_BEDS_IN_THE_HILLS, (30, 90)),
            (TerrainType::Riverbank, Self::HOW_MANY_FLINT_GRAVELS, (10, 30)),
        ] {
            for _ in 0..how_many {
                if !self.is_there_any_of_this_terrain(terrain) {
                    continue;
                }
                let pos = self.find_random_terrain_position(terrain, taken);
                self.resources.push(ResourceNode::new(
                    ResourceType::Flint,
                    pos,
                    rng.gen_range(carrying.0..carrying.1),
                ));
            }
        }

        // Generate water sources (rivers, wells, springs)
        //
        // **Most of them where the water is.** A drink is taken at a source,
        // and the sources were put down at random on grass, meadow, wood and
        // hill, while the lakes and rivers on the map were scenery nobody
        // could drink from. While the ground was drawn tile by tile that
        // hardly showed: water and dry land were never more than a few paces
        // apart. In smooth country it killed. A people put down beside a lake
        // on one fresh world had the nearest source 40 cells off, and eight
        // of twelve died of thirst inside four days (#315). Two in three are
        // on the shore of a lake or a river now; the rest are springs and
        // wells in the hills and woods, as before. On smooth ground only, for
        // now: the scattered ground everything was tuned on keeps its springs
        // where they always were (`TerrainStyle`).
        for source in 0..config.water_sources {
            let on_the_shore = if self.terrain_style == TerrainStyle::Smooth && source % 3 != 2 {
                self.find_random_shore_position(TerrainType::Water, taken)
            } else {
                None
            };
            let pos = on_the_shore.unwrap_or_else(|| {
                let terrain = match rng.gen_range(0..4) {
                    0 => TerrainType::Plains,   // River in plains
                    1 => TerrainType::Meadow,   // Stream in meadow
                    2 => TerrainType::Forest,   // Spring in forest
                    _ => TerrainType::Hills,    // Well in hills
                };
                self.find_random_terrain_position(terrain, taken)
            });
            // Water sources are renewable and have high capacity
            self.resources.push(ResourceNode::new(
                ResourceType::Water,
                pos,
                rng.gen_range(200..500), // High capacity, water is abundant at source
            ));
        }

        // And the sea, which is water and is not a drink.
        //
        // It has to be here as a water source or nobody could ever make the
        // mistake: a thing an agent cannot reach is a thing an agent cannot
        // learn about. What stops them drinking it is not that it is
        // unreachable, it is that they know better - see
        // `Agent::would_i_drink_the_sea`, which is false for everybody who is
        // not already dying of thirst.
        for terrain in [TerrainType::Sea, TerrainType::SaltMarsh] {
            if !self.is_there_any_of_this_terrain(terrain) {
                continue;
            }
            for _ in 0..Self::HOW_MANY_PLACES_THE_SEA_CAN_BE_REACHED {
                // On the shore, where somebody can stand and reach it: out in
                // smooth sea a source is a long swim from anybody (#315)
                let pos = if self.terrain_style == TerrainStyle::Smooth {
                    self.find_random_shore_position(terrain, taken)
                } else {
                    None
                }
                .unwrap_or_else(|| self.find_random_terrain_position(terrain, taken));
                self.resources.push(ResourceNode::new(
                    ResourceType::Water,
                    pos,
                    // As much as any one source in this world carries. There
                    // is no running the sea dry, but a node is a node and
                    // nothing else in the world is allowed to be bigger.
                    rng.gen_range(400..500),
                ));
            }
        }
    }

    /// How many places along a coast a person can get down to the water.
    const HOW_MANY_PLACES_THE_SEA_CAN_BE_REACHED: u32 = 3;

    /// Work out what every spring in this world puts out, before anybody
    /// drinks from one.
    ///
    /// `regenerate_resources` sets this, and it does not run until the tenth
    /// turn. A source with no flow on it yet has no floor under it, so the
    /// founders could drink one dry in the first morning of the world - which
    /// is the whole failure this is meant to prevent, arriving ten turns early.
    fn prime_the_springs(&mut self) {
        let precipitation = self.climate.weather.weather_type.precipitation_intensity();

        for resource in &mut self.resources {
            if resource.resource_type != ResourceType::Water {
                continue;
            }

            let terrain_type = self
                .grid
                .get_tile(&resource.position)
                .map(|tile| tile.terrain.terrain_type)
                .unwrap_or(TerrainType::Plains);

            // What stops a spring is the ground freezing, not the air being
            // cold for an hour - see `ClimateManager::water_temperature`.
            let frozen = self.climate.is_the_water_frozen(resource.position, terrain_type);
            let inflow = resource.water_inflow(terrain_type, precipitation, frozen);

            resource.flow = inflow;
        }
    }

    /// Generate naturalistic resources for technology progression
    fn generate_naturalistic_resources(
        &mut self,
        config: &ResourceConfig,
        today: u32,
        taken: &mut std::collections::BTreeSet<(i32, i32)>,
    ) {
        use resource_spawning::{NaturalisticResourceConfig, NaturalisticSpawner};

        // Convert ResourceConfig to NaturalisticResourceConfig
        let nat_config = NaturalisticResourceConfig {
            clay_clusters: config.clay_clusters,
            sand_clusters: config.sand_clusters,
            coal_clusters: config.coal_clusters,
            grain_patches: config.grain_patches,
            flax_patches: config.flax_patches,
            herb_patches: config.herb_patches,
            cotton_patches: config.cotton_patches,
            honey_locations: config.honey_locations,
            fish_areas: config.fish_areas,
            nodes_per_cluster: 3,
            cluster_radius: 5,
        };

        // Use naturalistic spawner
        let mut spawner = NaturalisticSpawner::new(&self.grid, today).with_ground_taken(&taken);
        let new_resources = spawner.spawn_all(&nat_config);

        // Add spawned resources. The spawner keeps clear of the ground
        // already taken (#130), and the register hears about what it put down.
        for resource in &new_resources {
            taken.insert((resource.position.x, resource.position.y));
        }
        self.resources.extend(new_resources);

        log::info!(
            "Generated naturalistic resources: {} clay, {} sand, {} coal, {} grain, {} flax, {} herbs clusters",
            config.clay_clusters, config.sand_clusters, config.coal_clusters,
            config.grain_patches, config.flax_patches, config.herb_patches
        );
    }

    /// Update the resource_nodes map for efficient spatial queries
    fn update_resource_node_map(&mut self) {
        self.resource_nodes.clear();

        for resource in &self.resources {
            let type_name = format!("{:?}", resource.resource_type);
            let pos_tuple = (resource.position.x, resource.position.y, 0);

            self.resource_nodes
                .entry(type_name)
                .or_insert_with(Vec::new)
                .push(pos_tuple);
        }
    }

    /// Whether this world has any of a given ground in it at all.
    ///
    /// `find_random_terrain_position` falls back to *any* free tile when it
    /// cannot find the ground it was asked for, which is right for wood in a
    /// world short of forest and quite wrong for salt: it would put a salt
    /// flat in the middle of a wood. A world with no coast should simply have
    /// no flats.
    fn is_there_any_of_this_terrain(&self, terrain_type: TerrainType) -> bool {
        (0..self.grid.height).any(|y| {
            (0..self.grid.width).any(|x| {
                self.grid
                    .get_tile(&Position::new(x as i32, y as i32))
                    .is_some_and(|tile| tile.terrain.terrain_type == terrain_type)
            })
        })
    }

    /// How many patches of salt a world's flats carry.
    const HOW_MANY_SALT_FLATS_CARRY: u32 = 4;

    /// And how many seams there are in the hills, for a people with no coast.
    const HOW_MANY_SEAMS_IN_THE_HILLS: u32 = 2;

    /// How many beds of flint the hills carry, and how many river gravels
    /// hold nodules washed down from them (#373).
    const HOW_MANY_FLINT_BEDS_IN_THE_HILLS: u32 = 6;
    const HOW_MANY_FLINT_GRAVELS: u32 = 4;

    /// The ground that already has something standing on it.
    ///
    /// The same question [`World::is_position_occupied`] answers, asked once
    /// for the whole map instead of once for every node placed on it.
    ///
    /// Stocking a map places about one node per seven tiles and each placement
    /// walked the whole resource list to find out whether its spot was taken,
    /// so the cost of building a world was the square of the world. A quarter
    /// of a square kilometre took a millisecond; twenty-five square kilometres
    /// took five and a half seconds; a hundred would not finish.
    pub fn what_ground_is_taken(&self) -> std::collections::BTreeSet<(i32, i32)> {
        self.buildings
            .iter()
            .map(|building| (building.position.x, building.position.y))
            .chain(
                self.resources
                    .iter()
                    .map(|resource| (resource.position.x, resource.position.y)),
            )
            .collect()
    }

    /// Somewhere with this ground on it that nothing is standing on yet.
    ///
    /// `taken` is the ground already spoken for, and this adds to it before
    /// returning, so a caller placing a great many things in a row asks the
    /// map once rather than once a thing. It has to give the same answers as
    /// asking `is_position_occupied` afresh every time, which means every
    /// caller that puts something down at a position this did not choose has
    /// to say so - see `land_tests::stocking_a_map_leaves_no_two_things_on_a
    /// _tile`.
    /// Somewhere on dry ground beside water of this kind, not already taken:
    /// `None` if a few hundred tries find none.
    fn find_random_shore_position(
        &self,
        water: TerrainType,
        taken: &mut std::collections::BTreeSet<(i32, i32)>,
    ) -> Option<Position> {
        let mut rng = crate::core::dice::roll();
        for _ in 0..400 {
            let pos = Position::new(
                rng.gen_range(0..self.grid.width) as i32,
                rng.gen_range(0..self.grid.height) as i32,
            );
            let dry = self.grid.get_tile(&pos).is_some_and(|tile| {
                !matches!(tile.terrain.terrain_type, TerrainType::Water | TerrainType::Sea)
            });
            let beside = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                self.grid
                    .get_tile(&Position::new(pos.x + dx, pos.y + dy))
                    .is_some_and(|tile| tile.terrain.terrain_type == water)
            });
            if dry && beside && taken.insert((pos.x, pos.y)) {
                return Some(pos);
            }
        }
        None
    }

    /// Whether somebody standing at `from` could walk to `to`, or to the bank
    /// beside it if it is in the water.
    ///
    /// Every cell a foot can go on is labelled once with the piece of ground
    /// it belongs to, so this is a lookup and not a search. On scattered
    /// ground nearly everything is one piece. On smooth country a river runs
    /// for kilometres and some close round an island, and a person who had
    /// seen a spring or a fishing place on the far bank set out for it and
    /// walked at the water for the rest of the turn, and the next, because
    /// there was no way there (#321).
    ///
    /// The labels are worked out from the ground as it is on first asking.
    /// Nothing in a running world turns land to water or water to land; a test
    /// that redraws the map after asking must call `the_lie_of_the_land_changed`.
    pub fn can_walk_between(&self, from: (i32, i32), to: (i32, i32)) -> bool {
        let ours = self.pieces_at_or_beside(from);
        if ours.is_empty() {
            return true;
        }
        self.pieces_at_or_beside(to).iter().any(|piece| ours.contains(piece))
    }

    /// Forget the labels, after redrawing the map.
    pub fn the_lie_of_the_land_changed(&mut self) {
        self.pieces = std::sync::OnceLock::new();
    }

    /// The piece a cell is on, or, for a cell no foot can go on, the pieces
    /// of the ground beside it: where somebody standing in the shallows can
    /// step out to, and where a walk to the water ends.
    fn pieces_at_or_beside(&self, at: (i32, i32)) -> Vec<u32> {
        let piece = |x: i32, y: i32| -> u32 {
            let (w, h) = (self.grid.width as i32, self.grid.height as i32);
            if x < 0 || y < 0 || x >= w || y >= h {
                return 0;
            }
            self.pieces.get_or_init(|| self.label_the_pieces())[(y * w + x) as usize]
        };
        let here = piece(at.0, at.1);
        if here != 0 {
            return vec![here];
        }
        let mut beside: Vec<u32> = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)]
            .iter()
            .map(|(dx, dy)| piece(at.0 + dx, at.1 + dy))
            .filter(|&piece| piece != 0)
            .collect();
        beside.sort_unstable();
        beside.dedup();
        beside
    }

    /// Every cell's piece of ground, nought for one no foot can go on.
    fn label_the_pieces(&self) -> Vec<u32> {
        let (w, h) = (self.grid.width as i32, self.grid.height as i32);
        let walkable = |x: i32, y: i32| {
            self.grid
                .get_tile(&Position::new(x, y))
                .is_some_and(|tile| tile.terrain.is_walkable())
        };
        let mut piece = vec![0u32; (w * h) as usize];
        let mut next = 0u32;
        for start in 0..(w * h) {
            let (sx, sy) = (start % w, start / w);
            if piece[start as usize] != 0 || !walkable(sx, sy) {
                continue;
            }
            next += 1;
            piece[start as usize] = next;
            let mut to_look_at = vec![(sx, sy)];
            while let Some((x, y)) = to_look_at.pop() {
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= w || ny >= h {
                        continue;
                    }
                    let i = (ny * w + nx) as usize;
                    if piece[i] == 0 && walkable(nx, ny) {
                        piece[i] = next;
                        to_look_at.push((nx, ny));
                    }
                }
            }
        }
        piece
    }

    /// A free tile of one of these grounds, for wood and stone laid by the
    /// water on smooth country.
    ///
    /// Out in open country, wood and stone are found along the rivers. Trees
    /// grow in a belt along the banks and in the wet ground, and a river
    /// leaves cobbles on its banks and beaches, which was where most of the
    /// stone people knapped came from. On scattered ground, every kind of
    /// country was a few paces from every other, so the woods and the
    /// mountains were always near. On smooth country they are regions of
    /// their own. A people settled on open grass by a river, with fish and
    /// springs, wore out the handaxes they came with inside two months. With
    /// one stone node and no wood within a forage, nobody made another, and
    /// on two worlds of four nobody could dig a pit all year (#316).
    ///
    /// `grounds` is every free tile of those grounds, listed once by the
    /// caller, so a rare ground costs one pass over the map rather than one
    /// per node. `None` when none of them is left free.
    fn somewhere_by_the_water(
        grounds: &mut Vec<(i32, i32)>,
        taken: &mut std::collections::BTreeSet<(i32, i32)>,
    ) -> Option<Position> {
        let mut rng = crate::core::dice::roll();
        while !grounds.is_empty() {
            let at = grounds.swap_remove(rng.gen_range(0..grounds.len()));
            if taken.insert(at) {
                return Some(Position::new(at.0, at.1));
            }
        }
        None
    }

    /// Every tile of these grounds, in order.
    fn every_tile_of(&self, grounds: &[TerrainType]) -> Vec<(i32, i32)> {
        let mut found = Vec::new();
        for y in 0..self.grid.height as i32 {
            for x in 0..self.grid.width as i32 {
                if self
                    .grid
                    .get_tile(&Position::new(x, y))
                    .is_some_and(|tile| grounds.contains(&tile.terrain.terrain_type))
                {
                    found.push((x, y));
                }
            }
        }
        found
    }

    fn find_random_terrain_position(
        &self,
        terrain_type: TerrainType,
        taken: &mut std::collections::BTreeSet<(i32, i32)>,
    ) -> Position {
        use rand::seq::SliceRandom;
        let mut rng = crate::core::dice::roll();

        let claim = |pos: Position, taken: &mut std::collections::BTreeSet<(i32, i32)>| {
            taken.insert((pos.x, pos.y));
            pos
        };

        // First, try random sampling (efficient for common terrain types)
        for _ in 0..100 {
            let x = rng.gen_range(0..self.grid.width) as i32;
            let y = rng.gen_range(0..self.grid.height) as i32;
            let pos = Position::new(x, y);

            if let Some(tile) = self.grid.get_tile(&pos) {
                if tile.terrain.terrain_type == terrain_type {
                    // Check if position is not occupied
                    if !taken.contains(&(pos.x, pos.y)) {
                        return claim(pos, taken);
                    }
                }
            }
        }

        // Fallback: collect ALL valid positions and randomly select
        // This guarantees we find a valid position if one exists
        let valid_positions: Vec<Position> = (0..self.grid.width)
            .flat_map(|x| (0..self.grid.height).map(move |y| Position::new(x as i32, y as i32)))
            .filter(|pos| {
                if let Some(tile) = self.grid.get_tile(pos) {
                    tile.terrain.terrain_type == terrain_type
                        && !taken.contains(&(pos.x, pos.y))
                } else {
                    false
                }
            })
            .collect();

        if let Some(pos) = valid_positions.choose(&mut rng) {
            return claim(*pos, taken);
        }

        // Last resort: if no valid terrain exists, find ANY unoccupied position
        // of the requested type, allowing overlap with resources
        let any_matching: Vec<Position> = (0..self.grid.width)
            .flat_map(|x| (0..self.grid.height).map(move |y| Position::new(x as i32, y as i32)))
            .filter(|pos| {
                if let Some(tile) = self.grid.get_tile(pos) {
                    tile.terrain.terrain_type == terrain_type
                } else {
                    false
                }
            })
            .collect();

        if let Some(pos) = any_matching.choose(&mut rng) {
            return claim(*pos, taken);
        }

        // Absolute last resort: return center position (should never happen in a valid world)
        log::warn!(
            "Could not find any {:?} terrain in world, placing resource at center",
            terrain_type
        );
        claim(
            Position::new(self.grid.width as i32 / 2, self.grid.height as i32 / 2),
            taken,
        )
    }

    pub fn is_position_occupied(&self, pos: &Position) -> bool {
        // Check buildings
        if self.buildings.iter().any(|b| &b.position == pos) {
            return true;
        }

        // Check resources
        if self.nodes_on(*pos).next().is_some() {
            return true;
        }

        false
    }

    pub fn add_building(&mut self, building: Building) {
        let at = (building.position.x, building.position.y, 0);
        let kind = building.building_type;

        // The settlement's plan grows out of what it has built (#15). The
        // first building of a kind lays out ground for more of its kind round
        // it, and the planner, which has always read zones, draws the next
        // one there and keeps other kinds out of it. Brush that falls down
        // in a season lays out nothing: it is a night's cover, not a plan.
        if !kind.falls_apart() {
            let zoned_for_it = self
                .zone_manager
                .get_zones_at_position(at)
                .iter()
                .any(|zone| zone.is_appropriate_for_building(kind));
            let its_kind = [
                zoning::ZoneType::Residential,
                zoning::ZoneType::Industrial,
                zoning::ZoneType::Agricultural,
                zoning::ZoneType::Commercial,
            ]
            .into_iter()
            .find(|zone| zone.is_appropriate_for_building(kind));
            if let (false, Some(zone)) = (zoned_for_it, its_kind) {
                self.zone_manager.add_zone(zone, at, Self::GROUND_LAID_OUT_FOR_A_KIND);
            }
        }

        // And a man who puts up a house claims the plot round it, so that
        // nobody else builds in his yard. A claim on ground somebody else
        // holds is refused, and the house stands without a plot.
        if kind.is_residential() {
            if let crate::world::Belongs::To(whose) = &building.belongs {
                let _ = self
                    .territory_manager
                    .claim_territory(*whose, at, Self::A_HOUSE_PLOT);
            }
        }

        self.buildings.push(building);
    }

    /// How far round the first building of a kind the ground is laid out for
    /// more of it: a few houses, or a yard of workshops.
    pub const GROUND_LAID_OUT_FOR_A_KIND: i32 = 6;

    /// How far round his house a man's plot runs.
    pub const A_HOUSE_PLOT: i32 = 2;

    pub fn get_resource_at(&self, pos: &Position) -> Option<&ResourceNode> {
        self.nodes_on(*pos).next()
    }

    pub fn get_resource_at_mut(&mut self, pos: &Position) -> Option<&mut ResourceNode> {
        let number = self.node_numbers_on(*pos).first().copied()?;
        self.resources.get_mut(number)
    }

    pub fn get_building_at(&self, pos: &Position) -> Option<&Building> {
        self.buildings.iter().find(|b| &b.position == pos)
    }

    /// Whether somebody standing here is out of the weather: under a
    /// finished roof, or in among trees, which is partial shelter. What the
    /// weather does to a body asks this, and so does where people bed down
    /// for the night (#299).
    pub fn is_out_of_the_weather_at(&self, pos: &Position) -> bool {
        self.cover_at(pos).is_some_and(|cover| cover.is_a_roof())
    }

    /// The best cover at a place: the warmest finished building on it, or the
    /// trees, which count as a full roof as they always have (#349). A
    /// windbreak is cover that is not a roof.
    pub fn cover_at(&self, pos: &Position) -> Option<buildings::Cover> {
        let built = self
            .buildings
            .iter()
            .filter(|b| &b.position == pos && b.is_completed())
            .map(|b| b.building_type.cover())
            .max_by(|a, b| {
                (a.keeps_off_rain, a.warmth)
                    .partial_cmp(&(b.keeps_off_rain, b.warmth))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        let trees = self
            .grid
            .get_tile(pos)
            .is_some_and(|tile| matches!(tile.terrain.terrain_type, crate::world::TerrainType::Forest));
        match (built, trees) {
            (Some(built), true) if built.warmth >= buildings::Cover::FULL.warmth => Some(built),
            (_, true) => Some(buildings::Cover::FULL),
            (built, false) => built,
        }
    }

    /// Whether there is bedding laid at a place: boughs spread over a
    /// sleeping place, which is a pace either way of where they were laid.
    /// Counted at the one cell, everybody who lay down a pace off laid their
    /// own: 27,780 beds in forty worlds over two years, two wood apiece
    /// (#349).
    pub fn bedding_worth_at(&self, pos: &Position) -> f32 {
        self.bedding
            .iter()
            .filter(|laid| (laid.at.x - pos.x).abs() <= 1 && (laid.at.y - pos.y).abs() <= 1)
            .map(|laid| laid.what_it_is_worth())
            .fold(0.0, f32::max)
    }

    /// The midden that serves somebody living at `home`, if there is one
    /// (#357).
    pub fn midden_serving(&self, home: (i32, i32)) -> Option<usize> {
        let reach = Midden::HOW_FAR_IT_SERVES;
        self.middens
            .iter()
            .position(|midden| (midden.at.x - home.0).abs() <= reach && (midden.at.y - home.1).abs() <= reach)
    }

    /// The latrine with room that serves somebody living at `home` (#357).
    pub fn latrine_serving(&self, home: (i32, i32)) -> Option<usize> {
        let reach = Midden::HOW_FAR_IT_SERVES;
        self.latrines.iter().position(|latrine| {
            latrine.holds < Latrine::WHAT_IT_TAKES
                && (latrine.at.x - home.0).abs() <= reach
                && (latrine.at.y - home.1).abs() <= reach
        })
    }

    /// How fouled the ground is about a place: how many tiles within `reach`
    /// are foul (#357).
    pub fn foul_tiles_within(&self, at: (i32, i32), reach: i32) -> u32 {
        let mut foul = 0;
        for dx in -reach..=reach {
            for dy in -reach..=reach {
                if self
                    .grid
                    .get_tile(&Position::new(at.0 + dx, at.1 + dy))
                    .is_some_and(|tile| tile.soil.is_foul())
                {
                    foul += 1;
                }
            }
        }
        foul
    }

    /// The worst fouling within `reach` of a place, as a share of as foul
    /// as ground gets (#357): what seeps into water drawn there.
    pub fn how_foul_about(&self, at: (i32, i32), reach: i32) -> f32 {
        let mut worst = 0.0f32;
        for dx in -reach..=reach {
            for dy in -reach..=reach {
                if let Some(tile) = self.grid.get_tile(&Position::new(at.0 + dx, at.1 + dy)) {
                    worst = worst.max(tile.soil.fouling);
                }
            }
        }
        (worst / Soil::AS_FOUL_AS_IT_GETS).clamp(0.0, 1.0)
    }

    /// The fold within reach of a place, if one is standing (#354).
    /// The thorn ring round the hearth at `hearth`, closed or not.
    pub fn thorn_hedge_round(&self, hearth: (i32, i32)) -> Option<usize> {
        self.thorn_hedges.iter().position(|hedge| {
            !hedge.round_fields && (hedge.around.x - hearth.0).abs().max((hedge.around.y - hearth.1).abs()) <= 2
        })
    }

    /// Whether a closed thorn ring takes this place in.
    pub fn inside_a_thorn_hedge(&self, at: (i32, i32)) -> bool {
        self.thorn_hedges.iter().any(|hedge| hedge.is_closed(self.turn) && hedge.takes_in(at))
    }

    /// Where every wild beast big enough for thorn to turn stands, by id,
    /// while any ring is closed: what `the_thorns_turn_them` puts them back
    /// to.
    pub(crate) fn where_the_thorns_would_turn_them(&self) -> Vec<(uuid::Uuid, (i32, i32))> {
        if !self.thorn_hedges.iter().any(|hedge| hedge.is_closed(self.turn)) {
            return Vec::new();
        }
        let mut stood: Vec<(uuid::Uuid, (i32, i32))> = self
            .animals
            .get_all()
            .iter()
            .filter(|animal| animal.is_alive() && !animal.is_domesticated && !animal.is_kept())
            .filter(|animal| {
                self.animals
                    .get_species(&animal.species_id)
                    .is_some_and(|species| species.mass_kg >= ThornHedge::THE_SMALLEST_IT_TURNS_KG)
            })
            .map(|animal| (animal.id, animal.position))
            .collect();
        stood.sort_unstable_by_key(|(id, _)| *id);
        stood
    }

    /// A beast that has come inside a closed thorn ring it was outside goes
    /// back to where it stood (#378). One already inside when the ring was
    /// closed may leave, and is not shut in.
    pub(crate) fn the_thorns_turn_them(&mut self, stood: Vec<(uuid::Uuid, (i32, i32))>) {
        if stood.is_empty() {
            return;
        }
        let now = self.turn;
        let closed: Vec<ThornHedge> = self.thorn_hedges.iter().filter(|hedge| hedge.is_closed(now)).cloned().collect();
        let inside = |at: (i32, i32)| closed.iter().any(|hedge| hedge.takes_in(at));
        let mut turned = 0u64;
        for animal in self.animals.get_all_mut().iter_mut() {
            let Ok(found) = stood.binary_search_by_key(&animal.id, |(id, _)| *id) else {
                continue;
            };
            let was = stood[found].1;
            if inside(animal.position) && !inside(was) {
                animal.position = was;
                turned += 1;
            }
        }
        self.beasts_the_thorns_turned += turned;
    }

    pub fn fold_near(&self, pos: &Position) -> Option<usize> {
        let reach = Fold::HOW_FAR_IT_REACHES;
        self.folds
            .iter()
            .position(|fold| (fold.at.x - pos.x).abs() <= reach && (fold.at.y - pos.y).abs() <= reach)
    }

    /// Whether there is bedding laid at a place: see `bedding_worth_at`.
    pub fn bedding_at(&self, pos: &Position) -> bool {
        self.bedding
            .iter()
            .any(|laid| (laid.at.x - pos.x).abs() <= 1 && (laid.at.y - pos.y).abs() <= 1)
    }

    pub fn remove_depleted_resources(&mut self) {
        // A renewable node stays on the map when emptied so it can regrow;
        // deleting it would make berry patches and fish runs single-use and
        // drain the world of food permanently. Mined-out mineral deposits are
        // genuinely gone and are removed - but the ground remembers being
        // worked, which is what tells a stripped seam from a spot somebody
        // made up.
        let worked_out = &mut self.where_it_was_worked_out;
        self.resources.retain(|r| {
            let keeping = r.amount > 0 || r.is_renewable();
            if !keeping {
                worked_out.insert(r.position);
            }
            keeping
        });

        self.file_the_nodes();
        self.swept_since_anything_ran_out = true;
    }

    /// Sweep for worked-out seams, if anything has run out since the last
    /// sweep.
    ///
    /// The sweep walked every node on the map every turn - 37 ms of every
    /// simulated day on a 1,600-cell map with nobody in it (ISSUES_FOUND #249)
    /// - to find what can only be found where somebody has been digging. What
    /// renews stays when it is emptied, and nothing but a pair of hands takes
    /// the last of what does not: so the world is told when a hand empties
    /// something (`did_that_empty_it`), and sweeps then.
    fn sweep_if_anything_ran_out(&mut self) {
        if !self.swept_since_anything_ran_out {
            self.remove_depleted_resources();
            return;
        }

        debug_assert!(
            !self.resources.iter().any(|r| r.amount == 0 && !r.is_renewable()),
            "something ran out that nobody told the world about - whatever \
             emptied it has to ask `World::did_that_empty_it`"
        );
    }

    /// Whether taking from this node just now took the last of something
    /// that does not come back. If it did, the world sweeps for it at the
    /// end of the turn. Asked by whatever takes from a node.
    pub fn did_that_empty_it(&mut self, number: usize) -> bool {
        let emptied = self
            .resources
            .get(number)
            .is_some_and(|node| node.amount == 0 && !node.is_renewable());
        if emptied {
            self.swept_since_anything_ran_out = false;
        }
        emptied
    }

    // ===== Where the nodes are =====

    /// Refile the nodes by where they stand, if the file has fallen out of
    /// step with the list. See `world::node_index`.
    ///
    /// A list that has changed behind the file's back may have changed in any
    /// way at all, including something in it having run out, so it is swept
    /// as well at the end of the turn.
    pub fn file_the_nodes(&mut self) {
        if !self.where_the_nodes_are.is_it_up_to_date(&self.resources) {
            self.refile();
            self.swept_since_anything_ran_out = false;
        }
    }

    fn refile(&mut self) {
        self.where_the_nodes_are = node_index::WhereTheNodesAre::file(
            &self.resources,
            self.grid.width,
            self.grid.height,
        );
    }

    /// Put a new node on the map, and file it. Returns its number.
    pub fn put_a_node_down(&mut self, node: ResourceNode) -> usize {
        let up_to_date = self.where_the_nodes_are.is_it_up_to_date(&self.resources);
        if up_to_date {
            self.where_the_nodes_are.another(&node);
        }
        self.resources.push(node);
        let number = self.resources.len() - 1;
        self.did_that_empty_it(number);
        number
    }

    /// Take a node off the map. Every node after it moves up one, so the file
    /// is made again.
    pub fn take_a_node_up(&mut self, number: usize) -> ResourceNode {
        let node = self.resources.remove(number);
        self.refile();
        node
    }

    /// The number of every node within `reach` cells either way of `at`, in
    /// list order.
    ///
    /// A square, not a walk: whoever asks applies its own measure of distance
    /// to what comes back, as it did to the whole list.
    pub fn node_numbers_near(&self, at: Position, reach: u32) -> Vec<usize> {
        let reach = reach.min(i32::MAX as u32) as i32;
        let within = |node: &ResourceNode| {
            (node.position.x - at.x).abs() <= reach && (node.position.y - at.y).abs() <= reach
        };

        if self.where_the_nodes_are.is_it_up_to_date(&self.resources) {
            self.where_the_nodes_are
                .near_where(at.x, at.y, reach, |number| within(&self.resources[number]))
        } else {
            (0..self.resources.len())
                .filter(|&number| within(&self.resources[number]))
                .collect()
        }
    }

    /// The number of every node standing on `at`, added to `out` in list
    /// order. `node_numbers_on` without a list of its own, for asking about
    /// many tiles one after another (#290).
    pub fn add_the_node_numbers_on(&self, at: Position, out: &mut Vec<usize>) {
        let here = |number: usize| self.resources[number].position == at;
        if self.where_the_nodes_are.is_it_up_to_date(&self.resources) {
            self.where_the_nodes_are.on_into(at.x, at.y, here, out);
        } else {
            out.extend((0..self.resources.len()).filter(|&number| here(number)));
        }
    }

    /// Every node within `reach` cells either way of `at`, in list order.
    pub fn nodes_near(&self, at: Position, reach: u32) -> impl Iterator<Item = &ResourceNode> + '_ {
        self.node_numbers_near(at, reach)
            .into_iter()
            .map(move |number| &self.resources[number])
    }

    /// The number of every node standing on `at`, in list order.
    pub fn node_numbers_on(&self, at: Position) -> Vec<usize> {
        self.node_numbers_near(at, 0)
    }

    /// Every node standing on `at`, in list order.
    pub fn nodes_on(&self, at: Position) -> impl Iterator<Item = &ResourceNode> + '_ {
        self.nodes_near(at, 0)
    }

    // ===== Heat Source Management =====

    /// Build a new heat source at a position
    pub fn build_heat_source(
        &mut self,
        heat_source_type: crate::environment::HeatSourceType,
        position: (i32, i32, i32),
        builder_id: Option<uuid::Uuid>,
    ) -> Result<uuid::Uuid, String> {
        // Check if position is valid
        let (x, y, _z) = position;
        if x < 0 || y < 0 || x >= self.grid.width as i32 || y >= self.grid.height as i32 {
            return Err("Position out of bounds".to_string());
        }

        // Check if there's already a heat source at this position
        if self.heat_sources.get_at_position(position).is_some() {
            return Err("Heat source already exists at this position".to_string());
        }

        // Create the heat source
        let mut heat_source = crate::environment::HeatSource::new(
            heat_source_type,
            position,
            self.turn as u64,
        );

        if let Some(builder) = builder_id {
            heat_source = heat_source.with_builder(builder);
        }

        let id = heat_source.id;
        self.heat_sources.add(heat_source);

        Ok(id)
    }

    /// Add fuel to a heat source
    pub fn add_fuel_to_heat_source(
        &mut self,
        heat_source_id: &uuid::Uuid,
        material_id: String,
        amount: f32,
    ) -> Result<(), String> {
        if let Some(heat_source) = self.heat_sources.get_mut(heat_source_id) {
            // Default burn time based on material (could be expanded)
            let burn_time = match material_id.as_str() {
                "wood" => 100,
                "charcoal" => 200,
                "coal" => 300,
                _ => 50,
            };

            heat_source.add_fuel(material_id, amount, burn_time);
            Ok(())
        } else {
            Err("Heat source not found".to_string())
        }
    }

    /// Light a heat source
    pub fn light_heat_source(&mut self, heat_source_id: &uuid::Uuid) -> Result<(), String> {
        if let Some(heat_source) = self.heat_sources.get_mut(heat_source_id) {
            if heat_source.light() {
                Ok(())
            } else {
                Err("Cannot light heat source (no fuel)".to_string())
            }
        } else {
            Err("Heat source not found".to_string())
        }
    }

    /// Extinguish a heat source
    pub fn extinguish_heat_source(&mut self, heat_source_id: &uuid::Uuid) -> Result<(), String> {
        if let Some(heat_source) = self.heat_sources.get_mut(heat_source_id) {
            heat_source.extinguish();
            Ok(())
        } else {
            Err("Heat source not found".to_string())
        }
    }

    /// Add materials to heat/smelt
    pub fn add_to_heat_source(
        &mut self,
        heat_source_id: &uuid::Uuid,
        material_id: String,
        quantity: u32,
    ) -> Result<(), String> {
        if let Some(heat_source) = self.heat_sources.get_mut(heat_source_id) {
            heat_source.add_contents(material_id, quantity);
            Ok(())
        } else {
            Err("Heat source not found".to_string())
        }
    }

    /// Get heat source at position (2D, assumes z=0)
    pub fn get_heat_source_at(&self, x: i32, y: i32) -> Option<&crate::environment::HeatSource> {
        self.heat_sources.get_at_position((x, y, 0))
    }

    /// Get all heat sources within range of a position
    pub fn get_heat_sources_in_range(
        &self,
        position: (i32, i32, i32),
        range: f32,
    ) -> Vec<&crate::environment::HeatSource> {
        self.heat_sources.in_range(position, range)
    }

    /// Get temperature contribution from nearby heat sources
    pub fn environmental_temperature(&self, position: (i32, i32, i32), range: f32) -> f32 {
        let nearby_sources = self.get_heat_sources_in_range(position, range);

        let mut total_heat_contribution = 0.0;

        for source in nearby_sources {
            if source.is_lit {
                let dx = (source.position.0 - position.0) as f32;
                let dy = (source.position.1 - position.1) as f32;
                let dz = (source.position.2 - position.2) as f32;
                let distance = (dx * dx + dy * dy + dz * dz).sqrt().max(1.0);

                // Heat contribution falls off with distance
                let contribution = (source.current_temperature - 20.0) / distance;
                total_heat_contribution += contribution;
            }
        }

        // Base environmental temp + heat contribution
        20.0 + total_heat_contribution
    }

    // ===== Animal Management =====

    /// Spawn a wild animal at a position
    pub fn spawn_animal(
        &mut self,
        species_id: String,
        position: (i32, i32),
    ) -> Result<uuid::Uuid, String> {
        // Check if position is valid
        if position.0 < 0 || position.1 < 0 ||
           position.0 >= self.grid.width as i32 || position.1 >= self.grid.height as i32 {
            return Err("Position out of bounds".to_string());
        }

        self.animals.spawn_animal(species_id, position)
            .ok_or_else(|| "Failed to spawn animal (max population reached or invalid species)".to_string())
    }

    /// Spawn a group/herd of animals
    pub fn spawn_animal_group(
        &mut self,
        species_id: String,
        center: (i32, i32),
        count: u32,
    ) -> Result<uuid::Uuid, String> {
        // Check if center position is valid
        if center.0 < 0 || center.1 < 0 ||
           center.0 >= self.grid.width as i32 || center.1 >= self.grid.height as i32 {
            return Err("Position out of bounds".to_string());
        }

        self.animals.spawn_group(species_id, center, count)
            .ok_or_else(|| "Failed to spawn animal group".to_string())
    }

    /// Get animals within radius of a position
    pub fn get_animals_in_radius(
        &self,
        center: (i32, i32),
        radius: f32,
    ) -> Vec<&crate::environment::Animal> {
        self.animals.get_in_radius(center, radius)
    }


    /// Tame an animal (increase tame level)
    pub fn tame_animal(&mut self, animal_id: &uuid::Uuid, amount: f32) -> Result<(), String> {
        if let Some(animal) = self.animals.get_mut(animal_id) {
            animal.tame(amount);
            Ok(())
        } else {
            Err("Animal not found".to_string())
        }
    }

    /// Feed an animal (restores stamina and health)
    pub fn feed_animal(&mut self, animal_id: &uuid::Uuid, amount: f32) -> Result<(), String> {
        if let Some(animal) = self.animals.get_mut(animal_id) {
            animal.stamina = (animal.stamina + amount).min(animal.max_stamina);
            animal.heal(amount * 0.5); // Restore some health too
            Ok(())
        } else {
            Err("Animal not found".to_string())
        }
    }

    /// Damage an animal
    pub fn damage_animal(&mut self, animal_id: &uuid::Uuid, damage: f32) -> Result<bool, String> {
        if let Some(animal) = self.animals.get_mut(animal_id) {
            animal.take_damage(damage);
            let is_dead = !animal.is_alive();
            Ok(is_dead)
        } else {
            Err("Animal not found".to_string())
        }
    }

    /// Get all animals of a specific species
    pub fn get_animals_by_species(&self, species_id: &str) -> Vec<&crate::environment::Animal> {
        self.animals.get_all()
            .iter()
            .filter(|a| a.species_id == species_id)
            .collect()
    }

    /// Get all domesticated animals
    pub fn get_domesticated_animals(&self) -> Vec<&crate::environment::Animal> {
        self.animals.get_all()
            .iter()
            .filter(|a| a.is_domesticated)
            .collect()
    }

    // ===== Plant Management =====

    /// Plant a crop at a position (cultivated)
    pub fn plant_crop(
        &mut self,
        species_id: String,
        position: (i32, i32),
    ) -> Result<uuid::Uuid, String> {
        // Check if position is valid
        if position.0 < 0 || position.1 < 0 ||
           position.0 >= self.grid.width as i32 || position.1 >= self.grid.height as i32 {
            return Err("Position out of bounds".to_string());
        }

        self.plants.plant_crop(species_id, position, self.turn)
            .ok_or_else(|| "Failed to plant crop (max population reached or invalid species)".to_string())
    }

    /// Spawn a wild plant at a position
    pub fn spawn_plant(
        &mut self,
        species_id: String,
        position: (i32, i32),
    ) -> Result<uuid::Uuid, String> {
        // Check if position is valid
        if position.0 < 0 || position.1 < 0 ||
           position.0 >= self.grid.width as i32 || position.1 >= self.grid.height as i32 {
            return Err("Position out of bounds".to_string());
        }

        self.plants.spawn_plant(species_id, position, self.turn)
            .ok_or_else(|| "Failed to spawn plant (max population reached or invalid species)".to_string())
    }

    /// Spawn a patch of plants (forest, field, etc.)
    pub fn spawn_plant_patch(
        &mut self,
        species_id: String,
        center: (i32, i32),
        radius: u32,
        density: f32,
    ) -> Vec<uuid::Uuid> {
        self.plants.spawn_patch(species_id, center, radius, density, self.turn)
    }

    /// Harvest a plant
    pub fn harvest_plant(
        &mut self,
        plant_id: &uuid::Uuid,
    ) -> Result<Vec<crate::environment::PlantDrop>, String> {
        self.plants.harvest_plant(plant_id)
            .ok_or_else(|| "Failed to harvest plant (not found or not harvestable)".to_string())
    }

    /// Get harvestable plants in radius
    pub fn get_harvestable_plants(
        &self,
        center: (i32, i32),
        radius: f32,
    ) -> Vec<&crate::environment::Plant> {
        self.plants.get_harvestable_in_radius(center, radius)
    }

    /// Get all plants in radius
    pub fn get_plants_in_radius(
        &self,
        center: (i32, i32),
        radius: f32,
    ) -> Vec<&crate::environment::Plant> {
        self.plants.get_in_radius(center, radius)
    }


    /// Get all plants of a specific species
    pub fn get_plants_by_species(&self, species_id: &str) -> Vec<&crate::environment::Plant> {
        self.plants.all_plants()
            .iter()
            .filter(|p| p.species_id == species_id)
            .collect()
    }

    /// Get all cultivated plants
    pub fn get_cultivated_plants(&self) -> Vec<&crate::environment::Plant> {
        self.plants.all_plants()
            .iter()
            .filter(|p| p.is_cultivated)
            .collect()
    }

    // ===== Combat System =====





    /// Get combat statistics for an entity
    pub fn get_combat_stats(&self, entity_id: &uuid::Uuid) -> combat::CombatStatistics {
        self.combat_manager.get_combat_stats(entity_id)
    }

    /// Get recent combat log
    pub fn get_recent_combat(&self, count: usize) -> Vec<&combat::CombatResult> {
        self.combat_manager.get_recent_combat(count)
    }

    // ===== Crafting System =====

    /// Get a crafting recipe
    pub fn get_recipe(&self, recipe_id: &str) -> Option<&crafting::CraftingRecipe> {
        self.crafting_manager.get_recipe(recipe_id)
    }

    /// Get all recipes in a category
    pub fn get_recipes_by_category(&self, category: crafting::CraftingCategory) -> Vec<&crafting::CraftingRecipe> {
        self.crafting_manager.get_recipes_by_category(category)
    }




    /// Get active crafting jobs for a crafter
    pub fn get_crafter_jobs(&self, crafter_id: &uuid::Uuid) -> Vec<&crafting::CraftingJob> {
        self.crafting_manager.get_crafter_jobs(crafter_id)
    }


    // ===== Smelting System =====

    /// Get smelting recipes for a material
    pub fn get_smelting_recipes(&self, material_id: &str) -> Vec<&crate::environment::smelting::SmeltingRecipe> {
        self.heat_sources.get_smelting_recipes(material_id)
    }

    /// Check if a material can be smelted
    pub fn can_smelt_material(&self, material_id: &str) -> bool {
        self.heat_sources.can_smelt_material(material_id)
    }


    pub fn take_a_turn(&mut self) {
        // A step is a planning period, which is that many ticks. Every counter
        // in the model has to advance by the same amount or two of them
        // disagree about what day it is.
        self.turn += crate::environment::seasons::TICKS_BETWEEN_PLANS;

        // Update climate (weather, seasons, time)
        self.climate.take_a_turn();

        // Update buildings
        for building in &mut self.buildings {
            building.take_a_turn();
        }
        // Brush that has fallen down is gone, and bedding trodden flat with
        // it (#349). Nothing else in the list has ever fallen down.
        self.buildings.retain(|building| {
            let gone = building.building_type.falls_apart()
                || (building.building_type.fills_in() && !building.is_completed());
            !(gone && building.condition <= 0.0)
        });
        let now = self.turn;
        self.bedding
            .retain(|laid| now.saturating_sub(laid.laid) < laid.how_long_it_lasts());
        self.folds
            .retain(|fold| now.saturating_sub(fold.put_up) < Fold::HOW_LONG_IT_STANDS);
        self.thorn_hedges.retain(|hedge| match hedge.closed_on {
            Some(_) => hedge.is_closed(now),
            None => now.saturating_sub(hedge.started) < ThornHedge::HOW_LONG_ONE_IS_KEPT_AT,
        });

        // Update heat sources (fuel consumption, heating)
        self.heat_sources.turn_all();

        // And the weather gets at whatever is lying about
        if self.turn % crate::environment::seasons::ONCE_A_DAY == 0 {
            self.what_is_lying_about_weathers();
            self.carcasses_go_off();
            // And the mice and the beetles have their share of what is put
            // by (#357)
            self.what_the_vermin_take();
        }

        // What is under the earth keeps
        self.what_is_buried_keeps();

        // Update animals (AI, movement, aging), and what they take off the
        // ground and put back onto it.
        //
        // Two numbers here, in two different units, and they used to be one
        // number. How often a grazing pass comes round is a span of time, so
        // it is counted in ticks: once a day. How much feeding that pass
        // stands for is a count of feeding passes, because an animal burns
        // its hunger once a pass - see `Animal::turn_hunger_burning` - and
        // what it takes in has to be counted against the same passes it
        // burned it over. Forty-eight of those in a day, not fourteen hundred
        // and forty minutes.
        //
        // The note that stood here said the cadence and the amount were one
        // number, and that reading them off two separate literals was how a
        // herd ends up eating ten times what it should. It had the risk right
        // and the remedy backwards: they are one number only while a tick is
        // a pass. The moment a step began advancing the clock by thirty ticks
        // instead of one, an animal that found its forage came out thirty
        // times ahead of what it burned rather than ahead by the margin
        // `AnimalManager::what_it_reaches_for` promises - nothing starved,
        // and the herd ran to the length of the array. See ISSUES_FOUND #217.
        let how_often_the_ground_is_grazed = crate::environment::seasons::ONCE_A_DAY;
        let feeding_passes_it_stands_for = crate::environment::seasons::PLANNING_PERIODS_PER_DAY;
        let grazing_passes = if self.turn % how_often_the_ground_is_grazed == 0 {
            feeding_passes_it_stands_for as f32
        } else {
            0.0
        };
        let weather = crate::environment::GrazingWeather {
            precipitation: self.climate.weather.weather_type.precipitation_intensity(),
            now: self.turn,
            season: self.climate.current_season(),
        };
        // Where the beasts a thorn ring turns stood before they moved
        let before_the_beasts_moved = self.where_the_thorns_would_turn_them();
        self.animals.turn_in_world(
            &mut self.grid,
            &mut self.plants,
            grazing_passes,
            weather,
        );

        // And what a camp leaves lying draws what eats such things (#357)
        self.what_draws_the_scavengers();

        // And a thorn ring turns whatever came at it, the scavengers drawn
        // to a camp's midden, pits and meat with the rest. Asked before the
        // scavengers came, it let a hungry boar walk through to the refuse
        // and lie by the hearth: most blows by night were that (#379).
        self.the_thorns_turn_them(before_the_beasts_moved);

        // And what has gone into the snares, and what has come out of them
        // again. Taken and put back because the snares are the world's and
        // the small life is the fauna's, and the pass needs both.
        if !self.snares.is_empty() {
            let mut snares = std::mem::take(&mut self.snares);
            let mut rng = crate::core::dice::roll();
            self.animals.small_life.turn_the_snares(
                &mut snares,
                self.turn,
                crate::environment::fauna::AnimalManager::whose_ground,
                &mut rng,
            );
            self.snares = snares;
        }

        // And what has swum into the fish traps, out of the reach each is set
        // in: a trap takes from the water, so the reach is the less for it.
        if !self.fish_traps.is_empty() {
            use rand::Rng;
            let mut rng = crate::core::dice::roll();
            for index in 0..self.fish_traps.len() {
                if self.fish_traps[index].holds >= FishTrap::WHAT_A_TRAP_HOLDS {
                    continue;
                }
                let at = self.fish_traps[index].at;
                // The fish in the reach, not whatever else lies on the cell:
                // the first node on it was taken, and a trap on a cell with
                // stone on it took the stone, to the last of it, without
                // telling the world (#349)
                let Some(number) = self
                    .node_numbers_on(at)
                    .iter()
                    .copied()
                    .find(|&number| self.resources[number].resource_type == ResourceType::Fish)
                else {
                    continue;
                };
                let standing = self.resources[number].amount;
                if standing == 0 {
                    continue;
                }
                let thickness = (standing as f32 / Self::A_GOOD_REACH_FOR_A_TRAP).clamp(0.0, 1.0);
                if rng.gen::<f32>() < FishTrap::WHAT_A_FULL_REACH_PUTS_IN * thickness {
                    self.resources[number].amount -= 1;
                    self.fish_traps[index].holds += 1;
                }
            }
        }

        // Update plants: growth on what the ground and sky give them, and the
        // leaf fall that in time becomes more of it.
        //
        // One zone of the map in twenty-four, one of them every sixty turns,
        // so any given plant is worked out once in fourteen hundred and forty
        // turns - four months - and no single turn carries more than a
        // twenty-fourth of the map. This is the most expensive thing in a turn
        // and the one that least needs doing often: a hundred square
        // kilometres carries a quarter of a million plants and nothing a plant
        // does on its own happens inside four months.
        //
        // Ground something is standing on does not wait for its zone.
        // `AnimalManager` brings a plant up to date before it takes a bite out
        // of it - see `PlantManager::catch_up_one` - because a grazed plant
        // would otherwise lose condition a hundred and forty-four times for
        // every time it gained any.
        // The one spelling, and it lives with the plants because the plants
        // are what it is about - see `PlantManager::HOW_OFTEN_A_ZONE_COMES_ROUND`.
        use crate::environment::flora::PlantManager;
        const HOW_OFTEN_A_ZONE_COMES_ROUND: u32 = PlantManager::HOW_OFTEN_A_ZONE_COMES_ROUND;

        if self.turn % HOW_OFTEN_A_ZONE_COMES_ROUND == 0 {
            let precipitation = self.climate.weather.weather_type.precipitation_intensity();
            let season = self.climate.current_season();
            let zone = (self.turn / HOW_OFTEN_A_ZONE_COMES_ROUND) as usize
                % crate::environment::PlantManager::HOW_MANY_ZONES;

            self.plants
                .grow_a_zone(&mut self.grid, precipitation, self.turn, season, zone);
        }

        // Regenerate resources based on climate conditions (every 10 turns to reduce overhead)
        if self.turn % crate::environment::seasons::ONCE_A_DAY == 0 {
            self.a_day_goes_by_for_the_ground();
            self.regenerate_resources();
        }

        // Update crafting jobs (progress crafting)
        // Completed crafts are tracked but not auto-distributed - agents poll for their completed jobs
        // via World::get_completed_crafts_for_agent() to add items to their inventories
        self.crafting_manager.take_a_turn();

        // Remove depleted resources, if anything has been depleted
        self.sweep_if_anything_ran_out();

        // And drop the ground that has gone bare again off the visiting list.
        // Once a turn rather than on every read, so a reader may see a tile
        // that has just finished - which is why every reader asks its own
        // question of the tile as well.
        self.grid.forget_bare_ground();
    }

    /// A day goes by for the ground.
    ///
    /// Middens air out, fields age, and what came off every crop by hand since
    /// yesterday is reckoned against the field it grew on.
    ///
    /// This used to be every tile in the world, every day, rotting the leaf
    /// litter each one was born with into nutrient. Wild ground does not
    /// change now - only people change a grade - so the day costs what is
    /// happening on the map rather than what the map is: the middens on the
    /// ground register, and the fields. See ISSUES_FOUND #246.
    fn a_day_goes_by_for_the_ground(&mut self) {
        let precipitation = self.climate.weather.weather_type.precipitation_intensity();
        self.grid.a_day_of_air_for_the_middens(precipitation);
        // And what is on a midden rots down into compost (#386)
        for midden in &mut self.middens {
            midden.a_day_rotting_down();
        }
        self.what_came_off_the_fields();
        self.grid.a_day_goes_by_for_the_fields(self.turn);
    }

    /// What came off each crop by hand since yesterday, reckoned against the
    /// field it grew on - and whether its harvest is in.
    ///
    /// Every hand that takes a crop goes through `ResourceNode::harvest` and
    /// every armful handed back through `put_it_back`, so the node's counts
    /// are the net whichever path took it. Off wild ground it counts for
    /// nothing: "harvesting from a wild plant should not change the grade of
    /// the soil".
    ///
    /// This is also where a crop learns whether it is in a field, which it is
    /// for as long as the ground under it is one: a field given back to the
    /// wild gives its crop back to be picked as it stands.
    fn what_came_off_the_fields(&mut self) {
        let now = self.turn;
        for resource in self.resources.iter_mut() {
            // Asleep, it is wild ground nobody is near: nothing came off it
            // and nothing about it is a field's business.
            if resource.asleep_since.is_some() && resource.taken_by_hand == 0 {
                continue;
            }

            let taken = std::mem::take(&mut resource.taken_by_hand);
            let at = resource.position;

            resource.on_a_field = self.grid.field_at(&at).is_some();
            if !resource.on_a_field {
                resource.it_is_growing_again();
                continue;
            }

            if taken > 0 {
                self.grid.a_crop_came_off(&at, now);
            }
            // What the work put into it has brought back so far (#416)
            resource.taken_off_this_crop = resource.taken_off_this_crop.saturating_add(taken);

            let came_to_an_end = if resource.the_harvest_is_in() {
                // Three quarters of the ripe crop has come off by hand
                self.grid
                    .the_harvest_is_in(&at, resource.resource_type.feeds_the_ground(), now);
                resource.it_is_growing_again();
                true
            } else if resource.ripe_stand > 0 && resource.what_can_be_taken() == 0 {
                // Or it fell, or was eaten off, before anybody brought it in.
                // Nobody's hand took it, so it wears nothing.
                resource.it_is_growing_again();
                true
            } else {
                false
            };

            // Either way the crop is over, and what was put into it is set
            // against what came off it, for the people who put it in (#416).
            // What grows on afterwards had nothing put into it, and is
            // nobody's loss.
            if came_to_an_end && !resource.put_into_this_crop.is_empty() {
                self.crops_settled.push((
                    resource.resource_type,
                    std::mem::take(&mut resource.put_into_this_crop),
                    std::mem::take(&mut resource.taken_off_this_crop),
                ));
            } else if came_to_an_end {
                resource.taken_off_this_crop = 0;
            }
        }
    }

    /// The simulation says where the living are, once a turn before the world
    /// takes it. See `world::sleeping`.
    pub fn people_are_at(&mut self, people: Vec<(i32, i32)>) {
        self.where_people_are = Some(people);
    }

    /// Today's weather for the growing, as the whole map has it.
    fn todays_growing_day(&mut self) -> sleeping::AGrowingDay {
        let season = self.climate.current_season();
        let mut by_terrain = vec![(0.0, false); TerrainType::EVERY_KIND.len()];
        for terrain in TerrainType::EVERY_KIND {
            // The climate reads no position, only the kind of country; any
            // position will do.
            let here = Position::new(0, 0);
            by_terrain[terrain as usize] = (
                self.climate.get_temperature(here, terrain),
                self.climate.is_the_water_frozen(here, terrain),
            );
        }
        sleeping::AGrowingDay {
            today: self.climate.calendar.day_of_year,
            this_year: self.climate.calendar.year,
            season,
            season_modifier: season.plant_growth_modifier(),
            precipitation: self.climate.weather.weather_type.precipitation_intensity(),
            by_terrain,
        }
    }

    /// What a day does to a node, from what the ground is and the day's
    /// weather - the part of the regrowth pass that is the same for a node
    /// living its day now and one living over a day it slept through.
    ///
    /// `yields` is `Grid::what_it_yields_here_for`, and `kept` what the weeds
    /// leave, which is one off a field. Returns whether it was a day for
    /// growing: not water, not a fish run, and in its season - which is when
    /// a field crop can ripen.
    fn a_day_for_a_node(
        resource: &mut ResourceNode,
        terrain: TerrainType,
        yields: f32,
        kept: f32,
        day: &sleeping::AGrowingDay,
    ) -> bool {
        let (temperature, frozen_water) = day.over(terrain);

        // Water is fed by the ground it sits on and the weather over it,
        // not by growing back the way a berry patch does
        if resource.resource_type == ResourceType::Water {
            let inflow = resource.water_inflow(terrain, day.precipitation, frozen_water);

            // The rate is also the floor. What is standing in a spring is
            // this pass's flow arriving, not a barrel somebody filled, so
            // it is the one resource in this world that cannot be taken
            // away - see `ResourceNode::what_can_be_taken`.
            resource.flow = inflow;
            resource.take_inflow(inflow);
            return false;
        }

        // Fish come up the river rather than growing back out of what is
        // left of them. What arrives is what the season is running, not
        // what last year's fishing left behind, so a reach that was taken
        // down to nothing fills again - see `fish_run`.
        if resource.resource_type.grows_in_water() {
            // How long this pass stands for, so that what a *season's* run
            // is worth stays the fixed thing and the cadence is free to
            // change - see `ResourceNode::WHAT_A_FULL_RUN_BRINGS_IN_A_SEASON`.
            let run = resource.fish_run(
                terrain,
                day.season,
                frozen_water,
                crate::environment::seasons::ONCE_A_DAY,
            );
            resource.take_inflow(run);
            return false;
        }

        // A kept stand nobody keeps goes back to the wild (#380), the flush
        // after a fire goes back to old growth (#381), a coppice nobody cuts
        // grows out (#382), and a ditch nobody digs out silts up (#383),
        // asleep or not
        resource.a_day_since_it_was_seen_to();

        // A hedgerow out of season carries nothing. Growth was seasonal
        // from the beginning and what was *standing* was not, so a berry
        // bush that had grown all summer still had its berries on it in
        // February - and a settlement that could pick fruit in the snow
        // had no reason to put anything by, no lean season to be lean in,
        // and no use for a store. What is on the plant now falls off it
        // outside the weeks it bears, which is what fruit does.
        if !resource.resource_type.is_it_bearing(day.today) {
            resource.what_it_carries_falls_off(Self::WHAT_FALLS_OFF_A_TURN);
            return false;
        }

        // What a plant drinks is what the ground holds, not whether it
        // happens to be raining on it this hour
        let ground_water =
            resource.what_it_has_to_drink(crate::world::soil::Soil::humidity(terrain, day.precipitation));

        // A pass stands for exactly the ground it covers: however long it
        // has been since the last one. The rates inside are per-pass
        // numbers fitted when a pass was ten turns, and they are read
        // against that - see `ResourceNode::WHAT_THESE_RATES_WERE_FITTED_TO`.
        // A ripe crop has finished growing, and waits to be brought in.
        let ripe = resource.on_a_field && resource.ripe_stand > 0;
        if !ripe {
            resource.regenerate_in_ground(
                temperature,
                ground_water,
                day.season_modifier,
                yields,
                kept,
                crate::environment::seasons::ONCE_A_DAY as f32,
            );
        }
        true
    }

    /// And how good a year it is, which only the mast asks. A wood that stood
    /// full last autumn stands nearly bare this one, and that is the first
    /// thing in this model that makes one year different from another - see
    /// `how_heavy_the_mast_is`.
    fn the_mast(resource: &mut ResourceNode, day: &sleeping::AGrowingDay) {
        if resource.resource_type.does_it_have_mast_years() {
            let mast = ResourceType::how_heavy_the_mast_is(day.this_year);
            let this_autumn = ((resource.max_amount as f32 * mast).round() as u32).max(1);
            resource.amount = resource.amount.min(this_autumn);
        }
    }

    /// Live over the days a node slept through, from the log, one at a time,
    /// up to but not including today. It was wild ground the whole time -
    /// nothing sleeps on a field - so what it yields is what it yielded.
    fn catch_up(
        resource: &mut ResourceNode,
        terrain: TerrainType,
        yields: f32,
        log: &std::collections::VecDeque<sleeping::AGrowingDay>,
        first_day_logged: u32,
        today: u32,
    ) {
        let Some(since) = resource.asleep_since.take() else {
            return;
        };
        for missed in since..today {
            let day = &log[(missed - first_day_logged) as usize];
            if Self::a_day_for_a_node(resource, terrain, yields, 1.0, day) {
                Self::the_mast(resource, day);
            }
        }
    }

    /// Bring every sleeping node up to today, as though nobody had ever been
    /// far from it. For anything that wants the whole map current at once.
    pub fn wake_everything(&mut self) {
        let today = self.days_gone_by;
        for resource in &mut self.resources {
            let terrain = self
                .grid
                .get_tile(&resource.position)
                .map(|t| t.terrain.terrain_type)
                .unwrap_or(TerrainType::Plains);
            let yields = self.grid.what_it_yields_here_for(&resource.position, resource.resource_type);
            Self::catch_up(resource, terrain, yields, &self.growing_days, self.first_day_logged, today);
        }
        self.growing_days.clear();
        self.first_day_logged = today;
    }

    /// Bring whatever is asleep at these places up to today, as though
    /// nobody had ever been far from it.
    ///
    /// For a node somebody is about to make up their mind about from a long
    /// way off - a place they remember. It lives its missed days over from
    /// the log exactly as it would on being walked up to, so what they decide
    /// with it in mind is what they would have decided in a world where
    /// nothing slept. If nobody comes near, the next day's pass puts it back
    /// to sleep from there.
    pub fn wake_the_nodes_at(&mut self, places: impl IntoIterator<Item = Position>) {
        let today = self.days_gone_by;
        for at in places {
            for number in self.node_numbers_on(at) {
                if self.resources[number].asleep_since.is_none() {
                    continue;
                }
                let terrain = self
                    .grid
                    .get_tile(&at)
                    .map(|t| t.terrain.terrain_type)
                    .unwrap_or(TerrainType::Plains);
                let yields = self
                    .grid
                    .what_it_yields_here_for(&at, self.resources[number].resource_type);
                Self::catch_up(
                    &mut self.resources[number],
                    terrain,
                    yields,
                    &self.growing_days,
                    self.first_day_logged,
                    today,
                );
            }
        }
    }

    /// Wake every sleeping node within `reach` of `at`.
    ///
    /// What is asleep was put to sleep for being out of everybody's reach at
    /// the day's reckoning - `sleeping::FAR_ENOUGH_TO_SLEEP` - and a person
    /// walking at five kilometres an hour can be standing among it an hour
    /// later. So wherever a walk ends, the country round about is brought up
    /// to today before anybody looks at it. See `Simulation::walking`.
    pub fn wake_the_nodes_near(&mut self, at: Position, reach: u32) {
        let asleep: Vec<Position> = self
            .node_numbers_near(at, reach)
            .into_iter()
            .filter(|&number| self.resources[number].asleep_since.is_some())
            .map(|number| self.resources[number].position)
            .collect();
        if !asleep.is_empty() {
            self.wake_the_nodes_at(asleep);
        }
    }

    /// Whether this is a day dry country burns on: no rain, in the summer or
    /// the autumn, when the growth has dried off standing (#381).
    pub fn is_it_a_day_for_burning(season: crate::environment::seasons::Season, precipitation: f32) -> bool {
        use crate::environment::seasons::Season;
        precipitation <= 0.0 && matches!(season, Season::Summer | Season::Fall)
    }

    /// Whether this is a day somebody sets a fire on (#381): any day the
    /// country burns of itself, and besides those the dry days of early
    /// spring, when last year's dead growth is burnt off before the new comes
    /// through. Winter has stripped the stands by then, so a fire takes
    /// little; through the summer and the autumn they bear, and a patch near
    /// home was worth more standing than burnt nearly every day of it.
    pub fn is_it_a_day_for_setting_a_fire(day_of_year: u32, precipitation: f32) -> bool {
        use crate::environment::seasons::{Season, DAYS_PER_SEASON};
        let season = Season::from_day_of_year(day_of_year);
        let early_spring = season == Season::Spring
            && day_of_year < Season::Spring.first_day() + DAYS_PER_SEASON / 2;
        Self::is_it_a_day_for_burning(season, precipitation) || (precipitation <= 0.0 && early_spring)
    }

    /// The chance, on a day for burning, that lightning sets the country
    /// alight at any one stand that burns (#381).
    ///
    /// Lightning falls evenly over the land, so how many fires start is a
    /// matter of how much country there is. This puts each stand under a fire
    /// about once in ten years: a fire takes in ten or so stands about a camp,
    /// and there are about a hundred and fifty days for burning in a year.
    /// Twice this burnt two stands in five near home within the year, which
    /// left a camp little of its own to burn.
    pub const A_WILDFIRE_AT_A_STAND_ON_A_DRY_DAY: f32 = 6e-5;

    /// How far a fire of the country's own runs before it goes out, cells.
    pub const HOW_FAR_A_WILDFIRE_RUNS: u32 = 6;

    /// Lightning on a dry day, in the country somebody is near (#381).
    ///
    /// The climate's own lightning is not set down anywhere on the map, so
    /// this is where it strikes. A fire where nobody is within reach of it is
    /// not burnt at all: its flush would be gone before anybody came near
    /// enough to see it, and the world has eighty thousand stands, most of
    /// them a long way from anybody. Near is the reach that puts ground to
    /// sleep, but it is read off where the people are and not off whether
    /// anything sleeps, so a world that sleeps burns the same as one that
    /// never does. A world nobody has told where its people are is all of it
    /// country somebody is near.
    fn the_dry_country_burns(&mut self, day: &sleeping::AGrowingDay) {
        use rand::Rng;
        if !Self::is_it_a_day_for_burning(day.season, day.precipitation) {
            return;
        }
        let near = self
            .where_people_are
            .as_ref()
            .map(|people| sleeping::WhoIsAwake::round(people, self.grid.width, self.grid.height));
        let awake = near.as_ref();
        let what_burns: Vec<Position> = self
            .resources
            .iter()
            .filter(|node| node.is_brought_on_by_fire())
            .filter(|node| awake.is_none_or(|awake| awake.near_anybody(node.position.x, node.position.y)))
            .map(|node| node.position)
            .collect();
        if what_burns.is_empty() {
            return;
        }
        let mut rng = crate::core::dice::roll();
        let fires = what_burns.len() as f32 * Self::A_WILDFIRE_AT_A_STAND_ON_A_DRY_DAY;
        let fires = fires.trunc() as usize + usize::from(rng.gen::<f32>() < fires.fract());
        for _ in 0..fires {
            let struck = what_burns[rng.gen_range(0..what_burns.len())];
            self.wildfires += 1;
            self.burn_over(struck, Self::HOW_FAR_A_WILDFIRE_RUNS);
        }
    }

    /// A fire over the ground within `reach` of `at`: every stand it brings
    /// on is burnt off, and its flush begins (#381). Whatever is asleep there
    /// is brought up to today first, so the days it slept through are lived
    /// before the fire and not after. Returns how many stands burnt.
    pub fn burn_over(&mut self, at: Position, reach: u32) -> usize {
        self.wake_the_nodes_near(at, reach);
        let mut burnt = 0;
        let reach_squared = (reach as i64) * (reach as i64);
        for number in self.node_numbers_near(at, reach) {
            let node = &mut self.resources[number];
            let (dx, dy) = ((node.position.x - at.x) as i64, (node.position.y - at.y) as i64);
            if dx * dx + dy * dy <= reach_squared && node.is_brought_on_by_fire() {
                node.goes_up_in_flames();
                burnt += 1;
            }
        }
        self.stands_burnt += burnt as u64;
        burnt
    }

    /// How many days since the camp at `home` last set a fire on purpose, if
    /// it ever has (#381).
    pub fn days_since_this_camp_set_a_fire(&self, home: (i32, i32)) -> Option<u32> {
        self.fires_set_from
            .iter()
            .find(|(camp, _)| *camp == home)
            .map(|(_, day)| self.days_gone_by.saturating_sub(*day))
    }

    /// The camp at `home` set a fire today.
    pub fn this_camp_set_a_fire(&mut self, home: (i32, i32)) {
        let today = self.days_gone_by;
        match self.fires_set_from.iter_mut().find(|(camp, _)| *camp == home) {
            Some((_, day)) => *day = today,
            None => self.fires_set_from.push((home, today)),
        }
    }

    /// How many days since the camp at `home` last dug a ditch, if it ever
    /// has (#383).
    pub fn days_since_this_camp_dug_a_ditch(&self, home: (i32, i32)) -> Option<u32> {
        self.ditches_dug_from
            .iter()
            .find(|(camp, _)| *camp == home)
            .map(|(_, day)| self.days_gone_by.saturating_sub(*day))
    }

    /// The camp at `home` dug a ditch today.
    pub fn this_camp_dug_a_ditch(&mut self, home: (i32, i32)) {
        let today = self.days_gone_by;
        match self.ditches_dug_from.iter_mut().find(|(camp, _)| *camp == home) {
            Some((_, day)) => *day = today,
            None => self.ditches_dug_from.push((home, today)),
        }
    }

    /// What the ground at `at` holds of itself, with no rain on it: what a
    /// plant there has to drink before any ditch (#383).
    pub fn how_wet_the_ground_is_of_itself(&self, at: &Position) -> f32 {
        let terrain = self.grid.get_tile(at).map(|t| t.terrain.terrain_type).unwrap_or(TerrainType::Plains);
        crate::world::soil::Soil::humidity(terrain, 0.0)
    }

    /// Whether there is water within `reach` of `at` that a ditch could be
    /// led from (#383).
    pub fn is_there_water_to_lead_from(&self, at: Position, reach: u32) -> bool {
        self.node_numbers_near(at, reach)
            .into_iter()
            .any(|number| self.resources[number].resource_type == ResourceType::Water)
    }

    /// How many nodes are asleep.
    pub fn how_many_are_asleep(&self) -> usize {
        self.resources.iter().filter(|r| r.asleep_since.is_some()).count()
    }

    fn regenerate_resources(&mut self) {
        let day = self.todays_growing_day();
        let today = self.days_gone_by;

        // Who is near what. A world nobody has told where its people are
        // keeps everything awake - see `where_people_are`.
        let awake = match (&self.where_people_are, self.nobody_sleeps) {
            (Some(people), false) => Some(sleeping::WhoIsAwake::round(
                people,
                self.grid.width,
                self.grid.height,
            )),
            _ => None,
        };

        // The country burns now and then of itself, before today's growing
        // (#381)
        self.the_dry_country_burns(&day);

        let mut oldest_sleep = today;

        // The rings of thorn and the edges round fields standing closed today,
        // inside which beasts do not come at a crop (#398)
        let hedges_closed: Vec<ThornHedge> =
            self.thorn_hedges.iter().filter(|hedge| hedge.is_closed(self.turn)).cloned().collect();

        for resource in &mut self.resources {
            let terrain_type = self.grid.get_tile(&resource.position)
                .map(|t| t.terrain.terrain_type)
                .unwrap_or(TerrainType::Plains);

            // Broken and sown ground gets at more of what is there and
            // carries a heavier crop, and has its own day besides: weeds, and
            // ripening. It never sleeps.
            let cultivated = terrain_type == TerrainType::Farmland;

            // Nobody near: sleep through today, and catch up when somebody is.
            let nobody_near = awake.as_ref().is_some_and(|awake| {
                !awake.near_anybody(resource.position.x, resource.position.y)
            });
            if nobody_near && !cultivated && !resource.on_a_field {
                let since = *resource.asleep_since.get_or_insert(today);
                oldest_sleep = oldest_sleep.min(since);
                continue;
            }

            // What the ground makes of it: its grade, and on a field what the
            // plough does for this crop. Asked before the tile is borrowed for
            // its weeds.
            let what_the_ground_yields = self
                .grid
                .what_it_yields_here_for(&resource.position, resource.resource_type);

            // Somebody is near: live over whatever it slept through first.
            Self::catch_up(
                resource,
                terrain_type,
                what_the_ground_yields,
                &self.growing_days,
                self.first_day_logged,
                today,
            );

            let kept = if cultivated {
                let Some(tile) = self.grid.get_tile_mut(&resource.position) else {
                    continue;
                };
                // A field nobody has been near comes on in weeds and vermin.
                // This runs on the same weather the crop wants, because weeds
                // do best exactly when the wheat does.
                let ground_water =
                    crate::world::soil::Soil::humidity(terrain_type, day.precipitation);
                let growing = (day.season_modifier * ground_water).clamp(0.0, 1.0);
                let at = (resource.position.x, resource.position.y);
                let hedged = hedges_closed.iter().any(|hedge| hedge.takes_in(at));
                tile.soil.nobody_weeded_this(growing, 1.0, hedged);

                // And what is taking it before the farmer does. A field is the
                // best ground there is and everything else knows it: what a
                // crop keeps is what the weeds and the vermin leave. On
                // unbroken ground this is one - a meadow cannot get any
                // weedier than it already is.
                tile.soil.what_the_crop_keeps()
            } else {
                1.0
            };

            let ripe_before = resource.on_a_field && resource.ripe_stand > 0;
            let standing_before = resource.amount;
            let a_growing_day =
                Self::a_day_for_a_node(resource, terrain_type, what_the_ground_yields, kept, &day);
            if ripe_before && !resource.resource_type.is_it_bearing(day.today) {
                let fell = standing_before.saturating_sub(resource.amount);
                self.field_crop_fallen += u64::from(fell);
                if fell > 0 {
                    self.field_crop_fallen_where.push((resource.position, fell));
                }
                // The first day of it, which the people about see (#395)
                let yesterday = (day.today + crate::environment::seasons::DAYS_PER_YEAR - 1)
                    % crate::environment::seasons::DAYS_PER_YEAR;
                if standing_before > 0 && resource.resource_type.is_it_bearing(yesterday) {
                    self.crops_lost_to_the_season.push(resource.position);
                }
            }

            // And a field crop ripens when it comes to its full stand, or when
            // the last month of its season opens and it has to be whatever it
            // has come to, so that a short crop has its month to be brought in
            // like a full one (#473). One that comes up after that ripens on
            // the last day, as before. A bean crop that ripens has matured,
            // and raises the ground a rung.
            if a_growing_day && resource.on_a_field && !ripe_before {
                let a_full_stand = resource.how_heavy_a_crop_it_carries(what_the_ground_yields);
                let the_last_day = !resource
                    .resource_type
                    .is_it_bearing((day.today + 1) % crate::environment::seasons::DAYS_PER_YEAR);
                let the_harvest_month_opens = resource.resource_type.bearing_window().days_left(day.today)
                    == Some(ResourceNode::THE_HARVEST_MONTH);
                let come_to_it = (a_full_stand > 0 && resource.amount >= a_full_stand)
                    || ((the_last_day || the_harvest_month_opens) && resource.amount > 0);
                if come_to_it {
                    if a_full_stand > 0 && resource.amount >= a_full_stand {
                        self.crops_ripened_full += 1;
                    } else {
                        self.crops_ripened_short += 1;
                        // Seen by whoever put work into it (#418)
                        self.crops_ripened_short_for
                            .extend(resource.put_into_this_crop.iter().map(|(who, _)| *who));
                    }
                    resource.it_has_ripened();
                    if resource.resource_type.feeds_the_ground() {
                        self.grid.a_bean_crop_came_in(&resource.position, self.turn);
                    }
                }
            }

            if a_growing_day {
                Self::the_mast(resource, &day);
            }
        }

        // Keep the day, and let go of the days nobody asleep still needs.
        self.growing_days.push_back(day);
        while self.first_day_logged < oldest_sleep && !self.growing_days.is_empty() {
            self.growing_days.pop_front();
            self.first_day_logged += 1;
        }
        self.days_gone_by += 1;
    }

    /// Get statistics about the world
    pub fn stats(&self) -> WorldStats {
        let mut stats = WorldStats::default();

        stats.total_resources = self.resources.len();
        stats.total_buildings = self.buildings.len();

        for resource in &self.resources {
            match resource.resource_type {
                // Basic resources
                ResourceType::Wood => stats.wood_available += resource.amount,
                ResourceType::Stone => stats.stone_available += resource.amount,
                ResourceType::Iron => stats.iron_available += resource.amount,
                ResourceType::Food => stats.food_available += resource.amount,
                // Agricultural resources
                ResourceType::Grain => stats.grain_available += resource.amount,
                ResourceType::Flax => stats.flax_available += resource.amount,
                ResourceType::Herbs => stats.herbs_available += resource.amount,
                // Animal resources
                ResourceType::Hides => stats.hides_available += resource.amount,
                ResourceType::Wool => stats.wool_available += resource.amount,
                ResourceType::Meat => stats.meat_available += resource.amount,
                ResourceType::Fish => stats.fish_available += resource.amount,
                // Mineral resources
                ResourceType::Clay => stats.clay_available += resource.amount,
                ResourceType::Coal => stats.coal_available += resource.amount,
                // Other types not individually tracked
                _ => {}
            }
        }

        // Count storehouse inventory - basic resources
        stats.wood_stored = self.storehouse_inventory.count_item(&ItemType::Wood);
        stats.stone_stored = self.storehouse_inventory.count_item(&ItemType::Stone);
        stats.iron_stored = self.storehouse_inventory.count_item(&ItemType::Iron);
        stats.food_stored = self.storehouse_inventory.count_item(&ItemType::Food);
        // Agricultural
        stats.grain_stored = self.storehouse_inventory.count_item(&ItemType::Grain);
        // Processed materials
        stats.flour_stored = self.storehouse_inventory.count_item(&ItemType::Flour);
        stats.leather_stored = self.storehouse_inventory.count_item(&ItemType::Leather);
        stats.cloth_stored = self.storehouse_inventory.count_item(&ItemType::Cloth);
        // Finished goods
        stats.bread_stored = self.storehouse_inventory.count_item(&ItemType::Bread);
        // Count tools (any tool type)
        stats.tools_stored = self.storehouse_inventory.count_item(&ItemType::WoodenAxe)
            + self.storehouse_inventory.count_item(&ItemType::StoneAxe)
            + self.storehouse_inventory.count_item(&ItemType::IronAxe);

        // Count buildings by type
        for building in &self.buildings {
            match building.building_type {
                BuildingType::Longhouse => stats.longhouses += 1,
                BuildingType::UpgradedLonghouse => stats.longhouses += 1, // Count as longhouse
                BuildingType::SmallHouse => stats.small_houses += 1,
                BuildingType::MediumHouse => stats.medium_houses += 1,
                BuildingType::LargeHouse => stats.large_houses += 1,
                BuildingType::Manor => stats.large_houses += 1, // Count as large house
                BuildingType::Storehouse | BuildingType::TownStorage => stats.storehouses += 1,
                BuildingType::Workshop => stats.workshops += 1,
                BuildingType::Smithy | BuildingType::Forge => stats.smithies += 1,
                BuildingType::Farm => stats.farms += 1,
                // All other building types are tracked in total_buildings but not individually
                _ => {}
            }
        }

        stats
    }

    /// Process exploration for an agent at a position
    /// Returns number of new tiles discovered
    pub fn process_exploration(
        &mut self,
        agent_exploration: &mut crate::agents::ExplorationKnowledge,
        agent_position: &Position,
        vision_range: u32,
        current_turn: u32,
    ) -> usize {
        let mut new_discoveries = 0;
        let range = vision_range as i32;

        // Standing where it last looked round, seeing as far as it did then:
        // every tile in sight is one it has already explored, so the sweep
        // would find nothing. It still counts as having looked.
        if agent_exploration.looked_round_from == Some((*agent_position, vision_range)) {
            agent_exploration.last_exploration_turn = current_turn;
            return 0;
        }
        agent_exploration.looked_round_from = Some((*agent_position, vision_range));

        // Explore all tiles in vision range
        for dx in -range..=range {
            for dy in -range..=range {
                // Check if within circular vision range (not square)
                if (dx * dx + dy * dy) as f32 > (range * range) as f32 {
                    continue;
                }

                let explore_pos = Position::new(
                    agent_position.x + dx,
                    agent_position.y + dy,
                );

                // Check if position is valid
                if !self.grid.is_valid_position(&explore_pos) {
                    continue;
                }

                // Mark tile as explored if new
                if agent_exploration.explore_tile(explore_pos, current_turn) {
                    new_discoveries += 1;

                    if let Some(tile) = self.grid.get_tile(&explore_pos) {
                        // Discover terrain type
                        agent_exploration.encounter_terrain(
                            tile.terrain.terrain_type,
                            explore_pos,
                            current_turn,
                        );
                    }

                    // Check for resources at this position
                    for resource in self.nodes_on(explore_pos) {
                        if resource.amount > 0 {
                            agent_exploration.discover_resource(
                                explore_pos,
                                resource.resource_type,
                                current_turn,
                            );
                        }
                    }

                    // Check for buildings at this position
                    for building in &self.buildings {
                        if building.position == explore_pos {
                            agent_exploration.discover_building(
                                explore_pos,
                                building.building_type,
                                current_turn,
                            );
                        }
                    }
                }
            }
        }

        // Record milestone discoveries
        if new_discoveries >= 10 {
            agent_exploration.discoveries.push(crate::agents::Discovery {
                discovery_type: crate::agents::DiscoveryType::AreaExplored {
                    tiles_count: new_discoveries,
                },
                turn: current_turn,
                position: *agent_position,
            });
        }

        new_discoveries
    }

    /// Get total number of tiles in the world
    pub fn total_tiles(&self) -> usize {
        self.grid.width * self.grid.height
    }

    // ===== Helper Methods for Spatial Planning and Testing =====

    /// Place a resource node at a specific position (for testing and spatial planning)
    pub fn place_resource_node(&mut self, resource_type: &str, position: (i32, i32, i32)) {
        self.resource_nodes
            .entry(resource_type.to_string())
            .or_insert_with(Vec::new)
            .push(position);
    }

    /// Add a building at a specific position (for testing and spatial planning)
    pub fn add_building_at(&mut self, building_type: BuildingType, position: (i32, i32, i32)) {
        use crate::world::buildings::Building;
        let pos = Position::new(position.0, position.1);
        let building = Building::new(building_type, pos);
        self.buildings.push(building);
    }

    /// Check if terrain at position is passable
    pub fn is_terrain_passable(&self, position: (i32, i32, i32)) -> bool {
        // Check bounds
        if position.0 < 0 || position.1 < 0 {
            return false;
        }
        if position.0 >= self.grid.width as i32 || position.1 >= self.grid.height as i32 {
            return false;
        }

        // Check actual terrain walkability
        let pos = Position::new(position.0, position.1);
        if let Some(tile) = self.grid.get_tile(&pos) {
            tile.terrain.is_walkable()
        } else {
            false
        }
    }

    /// Mark an area as impassable (for testing terrain constraints)
    /// Sets tiles within the radius to Water terrain (which is not walkable)
    pub fn set_terrain_impassable(&mut self, center: (i32, i32, i32), radius: i32) {
        let (cx, cy, _) = center;

        // Mark all tiles within radius as impassable (Water terrain)
        for dx in -radius..=radius {
            for dy in -radius..=radius {
                let pos = Position::new(cx + dx, cy + dy);

                if let Some(tile) = self.grid.get_tile_mut(&pos) {
                    tile.terrain = Terrain::new(TerrainType::Water);
                }
            }
        }
    }

    // ===== Building Production and Maintenance =====


    /// Collect production from a specific building at a position
    /// Returns the resources collected, or empty vec if no building or no production
    pub fn collect_building_production_at(&mut self, position: Position) -> Vec<resources::Resource> {
        for building in &mut self.buildings {
            if building.position == position && building.is_completed() {
                return building.collect_production();
            }
        }
        Vec::new()
    }

    /// Get list of buildings that need maintenance (condition below 50%)
    /// Returns tuples of (position, building_type, condition)
    pub fn get_buildings_needing_maintenance(&self) -> Vec<(Position, BuildingType, f32)> {
        self.buildings
            .iter()
            .filter(|b| b.needs_maintenance())
            .map(|b| (b.position, b.building_type, b.condition))
            .collect()
    }

    /// Get list of buildings in critical condition (below 25%)
    /// Returns tuples of (position, building_type, condition)
    pub fn get_critical_buildings(&self) -> Vec<(Position, BuildingType, f32)> {
        self.buildings
            .iter()
            .filter(|b| b.is_critical_condition())
            .map(|b| (b.position, b.building_type, b.condition))
            .collect()
    }


    /// Get pending production info for display (without collecting)
    /// Returns map of position -> (building_type, resource_count)
    pub fn get_pending_production_info(&self) -> BTreeMap<Position, (BuildingType, usize)> {
        let mut info = BTreeMap::new();

        for building in &self.buildings {
            if building.is_completed() && !building.pending_production.is_empty() {
                info.insert(
                    building.position,
                    (building.building_type, building.pending_production.len())
                );
            }
        }

        info
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorldStats {
    pub total_resources: usize,
    pub total_buildings: usize,
    // Basic resources
    pub wood_available: u32,
    pub stone_available: u32,
    pub iron_available: u32,
    pub food_available: u32,
    // Extended resources
    pub clay_available: u32,
    pub coal_available: u32,
    pub grain_available: u32,
    pub herbs_available: u32,
    pub hides_available: u32,
    // Storage
    pub wood_stored: u32,
    pub stone_stored: u32,
    pub iron_stored: u32,
    pub food_stored: u32,
    // Agricultural resources
    pub grain_stored: u32,
    // Agricultural resources
    pub flax_available: u32,
    // Animal resources
    pub wool_available: u32,
    pub meat_available: u32,
    pub fish_available: u32,
    // Processed materials
    pub flour_stored: u32,
    pub leather_stored: u32,
    pub cloth_stored: u32,
    // Finished goods
    pub bread_stored: u32,
    pub tools_stored: u32,
    // Buildings
    pub longhouses: usize,
    pub small_houses: usize,
    pub medium_houses: usize,
    pub large_houses: usize,
    pub storehouses: usize,
    pub workshops: usize,
    pub smithies: usize,
    pub farms: usize,
}

// Legacy types for compatibility
pub struct GridConfig {
    /// World dimensions (width, depth, height)
    pub size: (i32, i32, i32),
    /// Size of chunks for spatial optimization
    pub chunk_size: u32,
}

impl GridConfig {
    /// Create a new grid configuration with custom size
    pub fn new(size: (i32, i32, i32)) -> Self {
        Self {
            size,
            chunk_size: 16,
        }
    }

    /// Create from a WorldSize preset
    pub fn from_world_size(world_size: WorldSize) -> Self {
        Self::new(world_size.dimensions())
    }

    /// Validate configuration
    pub fn is_valid(&self) -> bool {
        self.size.0 > 0
            && self.size.1 > 0
            && self.size.2 > 0
            && self.chunk_size > 0
            && self.chunk_size <= 64
    }

    /// Check if a position is within bounds
    pub fn is_in_bounds(&self, x: i32, y: i32, z: i32) -> bool {
        let (width, depth, height) = self.size;
        x >= -width/2 && x < width/2
            && z >= -depth/2 && z < depth/2
            && y >= 0 && y < height
    }

    /// Get total world volume
    pub fn volume(&self) -> i64 {
        self.size.0 as i64 * self.size.1 as i64 * self.size.2 as i64
    }
}

impl Default for GridConfig {
    fn default() -> Self {
        Self::from_world_size(WorldSize::Medium)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_world_size_presets() {
        assert_eq!(WorldSize::Tiny.dimensions(), (64, 64, 64));
        assert_eq!(WorldSize::Small.dimensions(), (128, 128, 96));
        assert_eq!(WorldSize::Medium.dimensions(), (256, 256, 128));
        assert_eq!(WorldSize::Large.dimensions(), (512, 512, 160));
        assert_eq!(WorldSize::Huge.dimensions(), (1024, 1024, 192));
    }

    #[test]
    fn test_custom_world_size() {
        let custom = WorldSize::Custom(100, 200, 300);
        assert_eq!(custom.dimensions(), (100, 200, 300));
    }

    #[test]
    fn test_world_size_validation() {
        assert!(WorldSize::Medium.is_valid());
        assert!(WorldSize::Custom(256, 256, 128).is_valid());
        assert!(!WorldSize::Custom(0, 256, 128).is_valid());
        assert!(!WorldSize::Custom(-10, 256, 128).is_valid());
        assert!(!WorldSize::Custom(10000, 256, 128).is_valid());
    }

    #[test]
    fn test_grid_config_creation() {
        let config = GridConfig::new((256, 256, 128));
        assert_eq!(config.size, (256, 256, 128));
        assert_eq!(config.chunk_size, 16);
    }

    #[test]
    fn test_grid_config_from_world_size() {
        let config = GridConfig::from_world_size(WorldSize::Large);
        assert_eq!(config.size, (512, 512, 160));
    }

    #[test]
    fn test_bounds_checking() {
        let config = GridConfig::new((100, 100, 64));

        // Within bounds (range is [-50, 50) for x and z, [0, 64) for y)
        assert!(config.is_in_bounds(0, 0, 0));
        assert!(config.is_in_bounds(49, 32, 49));
        assert!(config.is_in_bounds(-50, 63, -50)); // -50 is included (lower bound)
        assert!(config.is_in_bounds(-49, 0, -49));

        // Out of bounds
        assert!(!config.is_in_bounds(50, 0, 0));   // 50 is excluded (upper bound)
        assert!(!config.is_in_bounds(-51, 0, 0));  // -51 is out of bounds
        assert!(!config.is_in_bounds(0, -1, 0));   // negative y
        assert!(!config.is_in_bounds(0, 64, 0));   // y at max is excluded
    }

    #[test]
    fn test_world_volume() {
        let config = GridConfig::new((100, 100, 64));
        assert_eq!(config.volume(), 640000);
    }

    #[test]
    fn test_world_creation() {
        let world = World::new(WorldConfig::default());
        // Verify grid dimensions match config
        assert_eq!(world.grid.width, 50);
        assert_eq!(world.grid.height, 50);
        // Verify resources were generated
        assert!(!world.resources.is_empty());
    }

    #[test]
    fn test_world_position_validation() {
        let world = World::new(WorldConfig::default());
        // Valid position
        assert!(world.grid.is_valid_position(&Position::new(25, 25)));
        // Out of bounds positions
        assert!(!world.grid.is_valid_position(&Position::new(-1, 0)));
        assert!(!world.grid.is_valid_position(&Position::new(50, 25)));
        assert!(!world.grid.is_valid_position(&Position::new(25, 50)));
    }

    #[test]
    fn test_world_config() {
        let config = WorldConfig::default();
        assert_eq!(config.size, (50, 50));
        // Verify default resource counts
        assert_eq!(config.initial_resources.wood_nodes, 20);
        assert_eq!(config.initial_resources.stone_nodes, 15);
        assert_eq!(config.initial_resources.iron_nodes, 8);
        assert_eq!(config.initial_resources.food_nodes, 25);
    }

    #[test]
    fn test_custom_world_config() {
        let config = WorldConfig {
            size: (100, 80),
            terrain: crate::world::TerrainStyle::Scattered,
            initial_resources: ResourceConfig {
                wood_nodes: 30,
                stone_nodes: 20,
                iron_nodes: 10,
                food_nodes: 40,
                ..Default::default()
            },
        };
        assert_eq!(config.size, (100, 80));
        assert_eq!(config.initial_resources.wood_nodes, 30);

        // Create world with custom config and verify
        let world = World::new(config);
        assert_eq!(world.grid.width, 100);
        assert_eq!(world.grid.height, 80);
    }

    #[test]
    fn test_position_distance() {
        // Position is now 2D (x, y)
        let p1 = Position::new(0, 0);
        let p2 = Position::new(3, 4);
        // distance_to uses Manhattan distance: |3-0| + |4-0| = 7
        assert_eq!(p1.distance_to(&p2), 7);
        // For Euclidean distance (sqrt(3^2 + 4^2) = 5.0):
        assert_eq!(p1.euclidean_distance_to(&p2), 5.0);
    }

    #[test]
    fn test_estimated_memory() {
        let tiny = WorldSize::Tiny;
        let huge = WorldSize::Huge;

        assert!(tiny.estimated_memory_mb() < huge.estimated_memory_mb());
        assert!(tiny.estimated_memory_mb() < 50.0); // Tiny should be small
    }
}

// External TDD test modules
#[cfg(test)]
mod tdd_tests;

#[cfg(test)]
impl World {
    /// The same world laid to open grass end to end, for a test about
    /// walking or building that is not about the lie of the land.
    ///
    /// Terrain is smooth and each world's own now (#315), so a test that
    /// walks from (10, 10) to (12, 12) on a world it did not lay out may find
    /// a lake in the way. Tests used to get away with it because every world
    /// had the same ground.
    pub(crate) fn all_open_grass(mut self) -> Self {
        for row in self.grid.tiles.iter_mut() {
            for tile in row.iter_mut() {
                tile.terrain.terrain_type = TerrainType::Plains;
            }
        }
        self
    }
}
