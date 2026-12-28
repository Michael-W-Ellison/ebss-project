// src/world/resources.rs
//! Resource nodes and harvestable materials.

use serde::{Deserialize, Serialize};
use crate::environment::seasons::Season;
use crate::world::{Position, TerrainType};

/// Types of resources
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
pub enum ResourceType {
    // === Basic Resources (Existing) ===
    Wood,
    Stone,
    Iron,
    Food, // Generic food (berries, generic edibles)
    Water, // Fresh water from rivers, wells, springs

    /// Something growing that nobody has tried yet.
    ///
    /// "A curious agent might taste a random plant. If the plant is edible,
    /// the agent survives and thrives. If the plant is toxic or inedible, the
    /// agent dies or starves." Whether a given kind of strange plant feeds you
    /// or kills you is a property of the world and is not written anywhere an
    /// agent can read. The only way to find out is for somebody to eat one.
    StrangePlant,

    /// Wild leafy greens and fresh shoots: what a hedgerow gives in spring.
    ///
    /// Thin stuff - almost no energy in it and a great deal of what a body
    /// needs a little of - and it is what there is to eat in the months when
    /// nothing has ripened yet.
    Greens,

    /// The first roots and pods to come on, which is what summer gives.
    ///
    /// Better than greens and nothing like a harvest.
    Roots,

    /// The mast: acorns, hazel, chestnut, walnut, whatever the wood drops.
    ///
    /// **The top of this model's own energy scale, and there was none of it
    /// anywhere in the world.** `physiology.rs` prices the nutrition database
    /// as running "from six (spring greens) to eighty (fat and nuts)" - and
    /// nothing yielded a nut, no `ItemType` held one and no plant dropped
    /// one. The best food a temperate forager had was named in a comment and
    /// existed nowhere else.
    ///
    /// What makes it worth having is not the energy alone. A nut keeps.
    /// Everything else a settlement puts by has to be dried, salted, smoked
    /// or buried, and the throughput of that is what caps the winter store -
    /// see ISSUES_FOUND.md #241. Mast wants nothing done to it: it is
    /// gathered in the autumn and it is still food in March.
    Nuts,

    /// Beans, peas, lentils, vetch: the pod crops.
    ///
    /// **The only thing in this world that gives ground back.** Every other
    /// crop draws on `Soil::nutrients` and nothing but muck, litter and what
    /// people leave behind puts any of it back, so a field halves what it
    /// holds over one summer of cropping - measured, 0.60 down to 0.27 across
    /// a hundred and twenty days. A legume fixes its own nitrogen out of the
    /// air, takes nothing from the bank, and leaves the ground better than it
    /// found it. See `feeds_the_ground`.
    ///
    /// That is what makes a rotation a thing worth knowing rather than a
    /// piece of folklore, and it is the first mechanism here where what you
    /// do this year pays in a different year.
    Legumes,

    // === Raw Materials (Agricultural) ===
    Grain,      // Wheat, barley, etc. - for flour, bread, beer
    Flax,       // For linen, rope
    Herbs,      // For medicine, dyes
    Cotton,     // For cloth

    // === Raw Materials (Animal) ===
    Hides,      // Raw animal skins - for leather
    Wool,       // From sheep - for cloth
    Meat,       // Butchered meat
    Milk,       // For cheese, butter
    Fish,       // From fishing
    Honey,      // From beekeeping

    // === Raw Materials (Mineral) ===
    Clay,       // For bricks, pottery
    Sand,       // For glass
    Coal,       // For fuel/charcoal

    /// What is left where a shallow sea dried up, and what sits in rare seams
    /// in the hills. The one thing that will keep meat through a winter
    /// without a fire and without a week of sun, and until now there was none
    /// of it anywhere in this world - so `PreparationState::Salted` was
    /// written, tested and unreachable.
    Salt,

    /// Nodules of flint, weathered out of chalk and lying in the gravels of
    /// the hills and the stream beds below them (#373).
    ///
    /// It was made and never found: `SMASH_A_CORE` broke a stone into flakes
    /// and called them flint, and nothing lay in the ground, so no map ever
    /// carried a flint bank and the innovation path's second half - "a man
    /// who knows the job, looking at a thing of a kind with what he uses for
    /// it" - could not fire (#195). A knapper who walks past a bank of it
    /// knows it for a stone like the ones he knaps.
    Flint,

    // === Processed Materials ===
    Flour,      // Grain → Miller → Flour
    Leather,    // Hides → Tanner → Leather
    Cloth,      // Flax/Wool/Cotton → Weaver → Cloth
    Linen,      // Flax → Weaver → Linen (specific cloth)
    Glass,      // Sand → Glassblower → Glass
    Bricks,     // Clay → Brickmaker → Bricks
    Charcoal,   // Wood → Charcoal Maker → Charcoal
    Rope,       // Flax → Ropemaker → Rope
    Paper,      // Various → Papermaker → Paper
    Dye,        // Herbs → Dyer → Dye

    // === Finished Goods (Food) ===
    Bread,      // Flour → Baker → Bread
    Ale,        // Grain → Brewer → Ale
    Cheese,     // Milk → Cheesemaker → Cheese

    // === Finished Goods (Items) ===
    Clothing,   // Cloth → Tailor → Clothing
    Shoes,      // Leather → Cobbler → Shoes
    Tools,      // Wood + Iron → Carpenter/Blacksmith → Tools
    Weapons,    // Wood + Iron → Bowyer/Blacksmith → Weapons
    Armor,      // Leather/Iron → Leatherworker/Armorer → Armor
    Pottery,    // Clay → Potter → Pottery
    Furniture,  // Wood → Carpenter → Furniture
    Jewelry,    // Iron/Gold → Goldsmith → Jewelry
}

/// The stretch of the year a thing carries something worth taking.
///
/// Days of the year rather than seasons, because a season is ninety days and
/// a hedgerow is not in fruit for ninety days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bearing {
    /// Not a growing thing, so it has no season: a river does not stop being
    /// a river in February, and nor does a rock stop being a rock.
    NeverStops,

    /// Carries from one day of the year to another, both included, and
    /// nothing the rest of the year. A window that closes before it opens has
    /// run round the turn of the year, which is legal and is why this is not
    /// a range.
    Between { opens: u32, closes: u32 },
}

impl Bearing {
    /// A window written the way the calendar talks: from one part of a season
    /// to another.
    pub fn from(
        opens: (crate::environment::seasons::Season, crate::environment::seasons::PartOfSeason),
        closes: (crate::environment::seasons::Season, crate::environment::seasons::PartOfSeason),
    ) -> Self {
        use crate::environment::seasons::{first_day_of, last_day_of};
        Bearing::Between {
            opens: first_day_of(opens.0, opens.1),
            closes: last_day_of(closes.0, closes.1),
        }
    }

    /// Whether this day of the year falls inside the window.
    pub fn covers(&self, day_of_year: u32) -> bool {
        let day = day_of_year % crate::environment::seasons::DAYS_PER_YEAR;
        match *self {
            Bearing::NeverStops => true,
            Bearing::Between { opens, closes } if opens <= closes => {
                day >= opens && day <= closes
            }
            // Round the turn of the year
            Bearing::Between { opens, closes } => day >= opens || day <= closes,
        }
    }

    /// How many days of the window are left after this one, if it is open on
    /// it (#395): nought on its last day.
    pub fn days_left(&self, day_of_year: u32) -> Option<u32> {
        use crate::environment::seasons::DAYS_PER_YEAR;
        let day = day_of_year % DAYS_PER_YEAR;
        match *self {
            Bearing::NeverStops => None,
            Bearing::Between { closes, .. } if self.covers(day) => Some((closes + DAYS_PER_YEAR - day) % DAYS_PER_YEAR),
            Bearing::Between { .. } => None,
        }
    }

    /// How many days of the year this window covers.
    pub fn how_many_days(&self) -> u32 {
        use crate::environment::seasons::DAYS_PER_YEAR;
        match *self {
            Bearing::NeverStops => DAYS_PER_YEAR,
            Bearing::Between { opens, closes } if opens <= closes => closes - opens + 1,
            Bearing::Between { opens, closes } => DAYS_PER_YEAR - opens + closes + 1,
        }
    }
}

impl ResourceType {
    /// How well this crop repays being sown rather than found.
    ///
    /// "They need to discover which plants are suitable for farming." Not every
    /// plant is. Grain was made out of a grass by people who kept putting the
    /// heaviest heads back in the ground, and it answers a plough with several
    /// times what it gives wild. A berry bush set in rows is still a berry
    /// bush. A stand of herbs is worth nothing more for being weeded.
    ///
    /// Nobody is told which is which. An agent sows what it has in its pack,
    /// walks back at harvest, and finds out.
    pub fn takes_to_the_plough(&self) -> f32 {
        match self {
            ResourceType::Grain => 3.0,
            ResourceType::Flax | ResourceType::Cotton => 1.6,
            ResourceType::Food => 1.15,
            ResourceType::Herbs => 1.0,
            _ => 1.0,
        }
    }

    /// The kind of thing a name asks for.
    ///
    /// The names are the ones an inventory carries and an `Action::Gather`
    /// asks by, so that a chain of makings can say "flax" and have the
    /// gathering path go and find some.
    pub fn called(name: &str) -> Option<Self> {
        Some(match name {
            "wood" => ResourceType::Wood,
            "stone" => ResourceType::Stone,
            "iron" => ResourceType::Iron,
            "food" => ResourceType::Food,
            "water" => ResourceType::Water,
            "flax" => ResourceType::Flax,
            "cotton" => ResourceType::Cotton,
            "hides" => ResourceType::Hides,
            "wool" => ResourceType::Wool,
            _ => return None,
        })
    }

    /// How strongly this gives itself away by smell where it lies untouched,
    /// as a fraction of an agent's full smelling range.
    ///
    /// Human noses are poor. Berries on the bush and standing grain are close
    /// to odourless until you are almost on top of them - they are found by
    /// looking, not by sniffing. Flesh carries further. Nothing raw on the
    /// ground competes with cooking or with rot, which are what a nose is
    /// actually good for.
    ///
    /// The list this was written as had drifted off the list of what food is,
    /// and the world only has one smell for a thing to eat: everything with a
    /// scent that is not water is given off as `ScentType::Food`. So it named
    /// **herbs**, which nobody in this model can eat, and did not name
    /// **greens or roots**, which are most of what anybody eats. A starving
    /// agent smelling herbs walks to them and gathers nothing, over and over,
    /// and never gets as far as deciding the country is finished with - which
    /// is ISSUES #229. Herbs no doubt smell of something; they do not smell of
    /// dinner, and until there is a scent for what they are they are better
    /// off smelling of nothing than of food that is not there.
    ///
    /// So this asks `is_it_food` rather than keeping a second list. What is
    /// left here is only how far a thing carries.
    /// The strongest smell anything lying on the ground gives off, which is
    /// how far off it is worth asking what a nose can smell.
    pub const THE_STRONGEST_RAW_SMELL: f32 = 0.24;

    pub fn raw_scent_strength(&self) -> f32 {
        // Damp ground and vegetation, faintly. Not food, and the one other
        // thing a nose is for in this world.
        if *self == ResourceType::Water {
            return 0.12;
        }

        // Wood, stone and ore have no smell worth the name
        if !self.is_it_food() {
            return 0.0;
        }

        match self {
            // Flesh gives itself away from further off
            ResourceType::Meat | ResourceType::Fish => Self::THE_STRONGEST_RAW_SMELL,

            // Barely detectable: you have to be standing among them
            _ => 0.08,
        }
    }
    /// When this thing bears something a person can eat.
    ///
    /// Growth was seasonal from the beginning and what was *standing* was
    /// not, so a berry bush that had grown all summer still had its berries
    /// on it in February. A hedgerow does not work like that. It carries
    /// nothing at all for most of the year and then, for a few weeks,
    /// everything at once.
    ///
    /// That last sentence was written when a season was twenty-four days
    /// long, and the code under it never said it: bearing was a set of
    /// seasons, so a thing came on for the first day of a season and went
    /// over on the last. At ninety days to a season that is a three-month
    /// flat step, and it made a year of four long uniform blocks - three
    /// months of leaf, three months of leaf, three months of harvest, three
    /// months of nothing - which is not a year anybody has ever foraged in.
    ///
    /// A window is written in the vocabulary the calendar already keeps:
    /// early, deep and late, two weeks at each end of a season and eight in
    /// the middle. So a thing opens in late spring and closes in deep autumn
    /// and those are real dates, and a season can hold the end of one food
    /// and the beginning of another.
    ///
    /// The year, as this world keeps it:
    ///
    /// - **Greens** run the whole growing year, and are the thinnest thing
    ///   in it. There is always leaf while anything grows.
    /// - **Roots** open with the greens and run past them into early winter.
    ///   Last year's root in the hungry gap, this year's swollen root in
    ///   autumn, and the winter dig out of cold ground - which is what a
    ///   root is *for*, and why it is the food that ends the year.
    /// - **Fruit** comes on at midsummer, not in September. Three months of
    ///   high summer with nothing ripe on any bush was the plainest thing
    ///   wrong with the old table.
    /// - **Grain** is a harvest: late summer into deep autumn, and weeks
    ///   rather than a season.
    /// - **Winter**, past its first fortnight, gives nothing whatever. That
    ///   is the whole point of a store and it does not move.
    ///
    /// Anything that is not a growing thing - stone, clay, water - never
    /// bears, so it never stops.
    pub fn bearing_window(&self) -> Bearing {
        use crate::environment::seasons::PartOfSeason::{Deep, Early, Late};
        use crate::environment::seasons::Season::{Fall, Spring, Summer, Winter};

        match self {
            // Leaf and shoot come with the first warmth and go over with the
            // frosts. The longest window in the year and the thinnest food in
            // it: a body living on greens alone is eating four times the
            // volume for the same energy.
            ResourceType::Greens => Bearing::from((Spring, Early), (Fall, Deep)),

            // Cattail and dandelion are dug when the top growth is young and
            // the root still holds last year's store - which is exactly what
            // makes them worth digging before anything has ripened - and they
            // are dug again out of hard ground when there is nothing else.
            // What they ask for is legs: a root patch is dug out and does not
            // come back this year, so a people living on them moves on.
            ResourceType::Roots => Bearing::from((Spring, Early), (Winter, Early)),

            // Wild fruit: strawberry and the first soft fruit at midsummer,
            // then the autumn glut of bramble, elder, sloe and haw.
            ResourceType::Food => Bearing::from((Summer, Deep), (Fall, Late)),

            // A harvest, and everybody knows when it is
            ResourceType::Grain => Bearing::from((Summer, Late), (Fall, Deep)),

            // The mast. Later than the grain and shorter than any of it: the
            // wood drops in a few weeks and then the pigs and the squirrels
            // and the deer have it. Whoever is there in those weeks eats all
            // winter and whoever is not does not - which is what makes an
            // autumn in a wood worth being in.
            ResourceType::Nuts => Bearing::from((Fall, Early), (Fall, Late)),

            // A pod is later than a leaf and earlier than a harvest, and it
            // goes on bearing for as long as it is picked, which is what a
            // bean row does. Sown in spring and picked from midsummer to the
            // first frosts.
            ResourceType::Legumes => Bearing::from((Summer, Early), (Fall, Deep)),

            // A colony has built something worth robbing by midsummer, and by
            // late autumn it is defended and dwindling
            ResourceType::Honey => Bearing::from((Summer, Deep), (Fall, Early)),

            // Fibre and physic are cut green, before the stem goes woody
            ResourceType::Flax | ResourceType::Cotton | ResourceType::Herbs => {
                Bearing::from((Spring, Deep), (Summer, Late))
            }

            // Nobody has any idea what these do, including when they bear
            ResourceType::StrangePlant => Bearing::from((Fall, Early), (Fall, Late)),

            // Everything that is not a growing thing. Wood off a standing
            // tree, stone out of the ground, water in a river, fish coming up
            // it: none of it bears, so none of it stops.
            _ => Bearing::NeverStops,
        }
    }

    /// Whether a ripe field crop of this is picked as it comes, over the
    /// whole of its season, rather than brought in when the season is nearly
    /// out (#472). Soft fruit is: a bush is picked over and over from
    /// midsummer on. Grain, pulse and roots stand in the field until they
    /// are brought in. Berries by a farmstead used to stand ripe for about
    /// 140 days and wait for the last month, so a household with more
    /// bushes than a month's picking could clear lost the rest when the
    /// season closed.
    pub fn picked_all_season(&self) -> bool {
        matches!(self, ResourceType::Food)
    }

    /// Whether a ripe field crop of this is brought in as soon as it is
    /// ripe, rather than left standing until its season is nearly out
    /// (#485). Grain is. It used to wait for its last month, and most of the
    /// days that people lived near ripe grain fell before that month began,
    /// when the harvest search would not send anyone to it (#484). Pulse and
    /// roots still wait for the last month.
    pub fn brought_in_as_soon_as_ripe(&self) -> bool {
        matches!(self, ResourceType::Grain)
    }

    /// How heavy the mast is this year, nought to rather more than one.
    ///
    /// **A mast year is a real and famous thing.** An oak wood does not drop
    /// the same weight of acorns every autumn: it drops next to nothing for
    /// two or three years and then, all the trees of a district agreeing
    /// somehow, floods the ground. The pigs, the deer, the squirrels and the
    /// people all live or do not live on that, and it is the sharpest
    /// year-to-year swing in a temperate forager's food supply - sharper
    /// than the weather.
    ///
    /// Nothing else in this world varies between years at all. The seasons
    /// turn, the weather blows, and every autumn is otherwise the same
    /// autumn; a settlement that got through last winter knows exactly what
    /// this one holds. A mast year is the first thing in the model that makes
    /// one year worth more than another, which is what a store is *for*.
    ///
    /// Worked out from the year alone and not rolled, so that every wood in a
    /// country agrees - which is the part that matters, because a district
    /// where half the woods bore would be no gamble at all. A cheap integer
    /// hash rather than the dice: it must not depend on how many other things
    /// have drawn a number this turn, which is ISSUES_FOUND.md #132's whole
    /// family of trouble.
    pub fn how_heavy_the_mast_is(year: u32) -> f32 {
        // A splitmix64 finaliser, which is what it takes to get a
        // well-spread number out of a small counter. The obvious thing -
        // Knuth's multiplicative constant and the top bits of the product -
        // does not work here: over the first twenty years it alternates
        // 0.000, 0.503, 0.006, 0.510, 0.013, ... because a single multiply
        // leaves the high bits of a small input linear in it, and the wood
        // never floods once. The shift-xor-multiply rounds below break that
        // up; over two hundred years this lands 76 lean, 90 ordinary and 34
        // mast against the 80/80/40 asked for.
        let mut spread = (year as u64).wrapping_add(0x9E37_79B9_7F4A_7C15);
        spread = (spread ^ (spread >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        spread = (spread ^ (spread >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        spread ^= spread >> 31;
        let roll = (spread % 1000) as f32 / 1000.0;

        // Two years in five are lean, two are ordinary, one in five is a
        // mast year and the wood is knee deep in it.
        if roll < Self::HOW_OFTEN_A_WOOD_BEARS_NOTHING {
            Self::WHAT_A_LEAN_YEAR_DROPS
        } else if roll < 1.0 - Self::HOW_OFTEN_A_WOOD_FLOODS {
            1.0
        } else {
            Self::WHAT_A_MAST_YEAR_DROPS
        }
    }

    /// How often a wood drops next to nothing.
    const HOW_OFTEN_A_WOOD_BEARS_NOTHING: f32 = 0.4;
    /// And how often it floods.
    const HOW_OFTEN_A_WOOD_FLOODS: f32 = 0.2;
    /// What a lean year is worth against an ordinary one: a bad autumn, and
    /// not an empty one - there is always something under a tree.
    const WHAT_A_LEAN_YEAR_DROPS: f32 = 0.25;
    /// And a mast year, which is why anybody remembers them.
    const WHAT_A_MAST_YEAR_DROPS: f32 = 2.5;

    /// Whether a thing's yield swings from one year to the next.
    ///
    /// Only the mast does. A hedge bears what it bears.
    pub fn does_it_have_mast_years(&self) -> bool {
        matches!(self, ResourceType::Nuts)
    }

    /// Whether growing this leaves the ground better than it found it.
    ///
    /// Every other crop taken off a field wears it down a rung for each whole
    /// crop's worth - see `Field::a_crop_came_off`. A pod crop is the
    /// exception, and it is not a fudge: a legume fixes nitrogen out of the
    /// air through the bacteria in its roots, so it takes nothing from the
    /// ground, and a bean crop that comes to maturity raises the ground a
    /// rung. This is the one thing that makes rotation worth knowing: a bean
    /// crop after a cereal holds a field where it was.
    ///
    /// It is a fact about the plant, so it lives on the plant - and it is one
    /// answer rather than a list repeated at each of the places that asks: the
    /// day's field reckoning, the growing pass, the ploughing-in, and the
    /// sowing choice.
    /// How many times what the same plant yields wild, this yields on broken
    /// ground.
    ///
    /// Four for everything - "wild plants produce yields 1/4th that of plants
    /// in tilled farmland" - and ten for grain, which is the plant farming was
    /// invented for. Ten keeps what grain had over a berry bush in rows before
    /// the soil ladder, three against 1.15; and it is what makes a rotation
    /// worth running. Per day of growing, a bean crop gives 0.035 x 45 of food
    /// energy and grain 0.015 x 60, so on the same four-to-one beans out-yield
    /// grain and build the ground while grain wears it, and nobody would ever
    /// sow wheat. At ten, grain gives 9.0 to the beans' 6.3: the crop that
    /// feeds you and the crop that feeds the ground. See ISSUES_FOUND #247.
    pub fn what_the_plough_does_for_it(&self) -> f32 {
        match self {
            ResourceType::Grain => 10.0,
            _ => crate::world::soil::WHAT_BROKEN_GROUND_YIELDS_OVER_WILD,
        }
    }

    pub fn feeds_the_ground(&self) -> bool {
        matches!(self, ResourceType::Legumes)
    }

    /// Whether there is anything on it to take, on this day of the year.
    pub fn is_it_bearing(&self, day_of_year: u32) -> bool {
        self.bearing_window().covers(day_of_year)
    }

    /// Whether this is a thing that grows out of the ground, and so a thing
    /// the ground's condition has a say in.
    ///
    /// Every kind of resource there is.
    ///
    /// Wanted by anything that has to ask a question of the whole set - which
    /// day of the year anything is bearing, for one. The exhaustive match in
    /// `every_resource_is_listed` below fails to compile if a variant is added
    /// and not put here, so this cannot quietly fall behind the enum.
    pub fn all() -> [ResourceType; 46] {
        [
        ResourceType::Nuts,
        ResourceType::Legumes,
        ResourceType::Wood,
        ResourceType::Stone,
        ResourceType::Iron,
        ResourceType::Food,
        ResourceType::Water,
        ResourceType::StrangePlant,
        ResourceType::Greens,
        ResourceType::Roots,
        ResourceType::Grain,
        ResourceType::Flax,
        ResourceType::Herbs,
        ResourceType::Cotton,
        ResourceType::Hides,
        ResourceType::Wool,
        ResourceType::Meat,
        ResourceType::Milk,
        ResourceType::Fish,
        ResourceType::Honey,
        ResourceType::Clay,
        ResourceType::Sand,
        ResourceType::Coal,
        ResourceType::Salt,
        ResourceType::Flint,
        ResourceType::Flour,
        ResourceType::Leather,
        ResourceType::Cloth,
        ResourceType::Linen,
        ResourceType::Glass,
        ResourceType::Bricks,
        ResourceType::Charcoal,
        ResourceType::Rope,
        ResourceType::Paper,
        ResourceType::Dye,
        ResourceType::Bread,
        ResourceType::Ale,
        ResourceType::Cheese,
        ResourceType::Clothing,
        ResourceType::Shoes,
        ResourceType::Tools,
        ResourceType::Weapons,
        ResourceType::Armor,
        ResourceType::Pottery,
        ResourceType::Furniture,
        ResourceType::Jewelry,
        ]
    }

    /// How fast a patch of this comes back once something has been taken off
    /// it, in units per growing pass before the weather and the ground have
    /// their say. Nought means it does not come back at all.
    ///
    /// **This is the one owner of what renews.** `is_renewable` used to keep
    /// its own list of the same question and `remove_depleted_resources`
    /// leaned on it to decide what to delete off the map when it was emptied -
    /// and both lists had the same hole. Greens and Roots came in with the
    /// rebuilt bearing year and neither list learned about them, so **63.6% of
    /// the food on a map** - 3,308 units of greens and 1,550 of roots against
    /// 2,784 of fish, with no berries and no grain standing at the turn of the
    /// year - grew at nought a day *and was deleted from the world the moment
    /// somebody finished a patch*. The comment on
    /// `World::remove_depleted_resources` states the case against exactly what
    /// it was doing: "deleting it would make berry patches and fish runs
    /// single-use and drain the world of food permanently."
    ///
    /// Measured before: an empty map produced three units a day where a person
    /// eats 11.5, twelve founders ate the country from 7,641 units down to 886
    /// in a hundred days, and nine of the twelve were dead by the end of
    /// spring. It was never a winter problem.
    pub fn how_fast_it_comes_back(&self) -> f32 {
        match self {
            // Renewable resources
            ResourceType::Wood => 0.01,       // Trees grow slowly
            ResourceType::Food => 0.025,      // Berries and fruit, in their own time

            // Leaf, which is the quickest thing there is and the reason
            // there is anything to eat in April.
            //
            // This and `Roots` below were **not in this table at all**, and
            // fell through to `_ => 0.0` with the minerals. They are 63% of
            // the food on a map - 3,308 units of greens and 1,550 of roots
            // against 2,784 of fish and, at the turn of the year, no berries
            // and no grain standing at all - so nearly two thirds of what a
            // settlement lives on was a **stock that never came back**. Eaten
            // once and gone for good.
            //
            // Measured: a map with nobody on it produced 3 units a day where a
            // person eats 11.5, and twelve founders ate the country from 7,641
            // units down to 886 in a hundred days and went from twelve people
            // to two and a half doing it. That is not a winter problem and
            // never was; the ground simply did not grow anything.
            //
            // The cause is the one this project keeps finding: a hand-written
            // list that did not learn about a variant added elsewhere. Greens
            // and Roots came in with the bearing year - see
            // `ResourceType::bearing_window` - and this match was written
            // before them. `raw_scent_strength` had the same hole in the same
            // week. The guard is below in `every_food_grows_back`.
            ResourceType::Greens => 0.04,

            // And a root is a season's work, so slower than a berry.
            ResourceType::Roots => 0.02,

            // The mast. Quick, because the whole of it is on the ground
            // inside one six-week window and `regenerate_in_ground` only
            // runs inside that window - a slow rate here would mean a wood
            // that never filled before the leaves came off it. How much it
            // fills to is `how_heavy_the_mast_is`, not this.
            //
            // Nuts fell through to `_ => 0.0` when they were added, which
            // made every nut node non-renewable: it spawned empty out of
            // season, `remove_depleted_resources` deleted all twenty-five of
            // them on the first turn, and no autumn ever came. That is the
            // third time this exact match has swallowed a new food - see the
            // Greens and Roots note above - and the guard that note promised
            // had never been written. It is `every_food_grows_back` now.
            ResourceType::Nuts => 0.03,

            // A pod row cropped over is picking again in a fortnight, which
            // is most of why it is worth the ground.
            ResourceType::Legumes => 0.035,

            ResourceType::StrangePlant => 0.025, // Whatever they are, they grow
            ResourceType::Grain => 0.015,     // Wild grain is thin stuff
            ResourceType::Herbs => 0.04,      // Herbs grow quickly
            ResourceType::Flax => 0.03,
            ResourceType::Cotton => 0.03,
            ResourceType::Honey => 0.02,      // Bees produce honey steadily

            // Slow renewable
            ResourceType::Fish => 0.02,       // Fish populations regenerate

            // Water is fed by what carries it, which is worked out from the
            // ground it sits on rather than from a flat rate - see
            // `water_inflow`.
            ResourceType::Water => 0.0,

            // Non-renewable (mineral resources don't regenerate)
            ResourceType::Stone |
            ResourceType::Iron |
            ResourceType::Clay |
            ResourceType::Sand |
            ResourceType::Coal => 0.0,

            // Processed/finished goods don't regenerate naturally
            _ => 0.0,
        }
    }

    /// Whether a person can eat this.
    ///
    /// The same nine the decision layer forages for. It lived there as
    /// `edible_resources`, which is analytics-private, so anything outside
    /// that layer wanting to know what counts as food had to write its own
    /// list - and a second list is a list that drifts. What is edible is a
    /// fact about a resource, so it lives on the resource.
    pub fn is_it_food(&self) -> bool {
        matches!(
            self,
            ResourceType::Food
                | ResourceType::Grain
                | ResourceType::Greens
                | ResourceType::Roots
                | ResourceType::Nuts
                | ResourceType::Legumes
                | ResourceType::Fish
                | ResourceType::Meat
                // Wild honey (#120): placed in woods and meadows with a
                // season of its own, and nobody could eat any of it.
                | ResourceType::Honey
        )
    }

    /// A seam of clay does not care how rich the topsoil over it is; a
    /// hedgerow does.
    pub fn is_it_grown(&self) -> bool {
        matches!(
            self,
            ResourceType::Food
                | ResourceType::Grain
                | ResourceType::Greens
                | ResourceType::Roots
                | ResourceType::Nuts
                | ResourceType::Legumes
                | ResourceType::Herbs
                | ResourceType::Flax
                | ResourceType::Cotton
                | ResourceType::StrangePlant
                | ResourceType::Wood
        )
    }

    /// Whether an agent can eat this straight from the land.
    ///
    /// Which is [`ResourceType::is_it_food`] under another name. Both claimed
    /// to be the single answer to "is this food" and both wrote the six out by
    /// hand, so the promise was kept by nothing but the two of them happening
    /// to agree. Now one of them asks the other.
    pub fn is_edible(&self) -> bool {
        self.is_it_food()
    }

    /// Get ASCII character for rendering
    pub fn ascii_char(&self) -> char {
        match self {
            // Something nobody has tried
            ResourceType::StrangePlant => '?',
            ResourceType::Greens => 'v',
            ResourceType::Nuts => '*',
            ResourceType::Legumes => 'o',
            ResourceType::Roots => 'r',
            ResourceType::Salt => '*',
            ResourceType::Flint => 'f',

            // Basic
            ResourceType::Wood => 't',
            ResourceType::Stone => 's',
            ResourceType::Iron => 'i',
            ResourceType::Food => 'f',
            ResourceType::Water => 'w',

            // Agricultural
            ResourceType::Grain => 'g',
            ResourceType::Flax => 'x',
            ResourceType::Herbs => 'h',
            ResourceType::Cotton => 'c',

            // Animal
            ResourceType::Hides => 'H',
            ResourceType::Wool => 'W',
            ResourceType::Meat => 'm',
            ResourceType::Milk => 'M',
            ResourceType::Fish => '~',
            ResourceType::Honey => 'y',

            // Mineral
            ResourceType::Clay => 'C',
            ResourceType::Sand => 'd',
            ResourceType::Coal => 'o',

            // Processed
            ResourceType::Flour => 'F',
            ResourceType::Leather => 'L',
            ResourceType::Cloth => 'l',
            ResourceType::Linen => 'n',
            ResourceType::Glass => 'G',
            ResourceType::Bricks => 'B',
            ResourceType::Charcoal => 'k',
            ResourceType::Rope => 'r',
            ResourceType::Paper => 'p',
            ResourceType::Dye => 'D',

            // Finished Food
            ResourceType::Bread => 'b',
            ResourceType::Ale => 'a',
            ResourceType::Cheese => 'e',

            // Finished Items
            ResourceType::Clothing => 'T',
            ResourceType::Shoes => 'S',
            ResourceType::Tools => 'O',
            ResourceType::Weapons => 'w',
            ResourceType::Armor => 'A',
            ResourceType::Pottery => 'P',
            ResourceType::Furniture => 'R',
            ResourceType::Jewelry => 'J',
        }
    }

    /// Get color code for terminal rendering
    pub fn color_code(&self) -> &'static str {
        match self {
            ResourceType::StrangePlant => "\x1b[35m",  // Magenta: unknown
            ResourceType::Greens => "\x1b[92m",        // Bright green: new leaf
            ResourceType::Nuts => "\x1b[38;5;130m",     // Husk brown
            ResourceType::Legumes => "\x1b[38;5;107m",  // Pod green
            ResourceType::Roots => "\x1b[33m",         // Yellow/brown
            ResourceType::Salt => "\x1b[97m",          // Bright white
            ResourceType::Flint => "\x1b[90m",         // Dark grey

            // Basic - Original colors
            ResourceType::Wood => "\x1b[33m",      // Yellow/Brown
            ResourceType::Stone => "\x1b[37;1m",   // Bright White
            ResourceType::Iron => "\x1b[90m",      // Dark Gray
            ResourceType::Food => "\x1b[92m",      // Bright Green
            ResourceType::Water => "\x1b[96m",     // Bright Cyan (water)

            // Agricultural - Green shades
            ResourceType::Grain => "\x1b[93m",     // Bright Yellow (wheat)
            ResourceType::Flax => "\x1b[36m",      // Cyan
            ResourceType::Herbs => "\x1b[32m",     // Green
            ResourceType::Cotton => "\x1b[97m",    // Bright White

            // Animal - Brown/Red shades
            ResourceType::Hides => "\x1b[33m",     // Yellow/Brown
            ResourceType::Wool => "\x1b[37m",      // White
            ResourceType::Meat => "\x1b[31m",      // Red
            ResourceType::Milk => "\x1b[97m",      // Bright White
            ResourceType::Fish => "\x1b[96m",      // Bright Cyan
            ResourceType::Honey => "\x1b[93m",     // Bright Yellow

            // Mineral - Gray/Brown shades
            ResourceType::Clay => "\x1b[33m",      // Yellow/Brown
            ResourceType::Sand => "\x1b[93m",      // Bright Yellow
            ResourceType::Coal => "\x1b[90m",      // Dark Gray

            // Processed - Varied colors
            ResourceType::Flour => "\x1b[97m",     // Bright White
            ResourceType::Leather => "\x1b[33m",   // Yellow/Brown
            ResourceType::Cloth => "\x1b[36m",     // Cyan
            ResourceType::Linen => "\x1b[37m",     // White
            ResourceType::Glass => "\x1b[96m",     // Bright Cyan
            ResourceType::Bricks => "\x1b[31m",    // Red
            ResourceType::Charcoal => "\x1b[90m",  // Dark Gray
            ResourceType::Rope => "\x1b[33m",      // Yellow/Brown
            ResourceType::Paper => "\x1b[97m",     // Bright White
            ResourceType::Dye => "\x1b[35m",       // Magenta

            // Finished Food - Warm colors
            ResourceType::Bread => "\x1b[33m",     // Yellow/Brown
            ResourceType::Ale => "\x1b[93m",       // Bright Yellow
            ResourceType::Cheese => "\x1b[93m",    // Bright Yellow

            // Finished Items - Various
            ResourceType::Clothing => "\x1b[36m",  // Cyan
            ResourceType::Shoes => "\x1b[33m",     // Yellow/Brown
            ResourceType::Tools => "\x1b[37m",     // White
            ResourceType::Weapons => "\x1b[37;1m", // Bright White
            ResourceType::Armor => "\x1b[37;1m",   // Bright White
            ResourceType::Pottery => "\x1b[33m",   // Yellow/Brown
            ResourceType::Furniture => "\x1b[33m", // Yellow/Brown
            ResourceType::Jewelry => "\x1b[93m",   // Bright Yellow
        }
    }


    /// Check if this is a raw/harvestable resource (found in world)
    pub fn is_harvestable(&self) -> bool {
        matches!(
            self,
            ResourceType::Wood | ResourceType::Stone | ResourceType::Iron | ResourceType::Food |
            ResourceType::Water | // Water from rivers, wells, springs
            ResourceType::Grain | ResourceType::Flax | ResourceType::Herbs | ResourceType::Cotton |
            ResourceType::Clay | ResourceType::Sand | ResourceType::Coal |
            ResourceType::Fish | ResourceType::Honey
        )
    }

    /// Whether this grows in water rather than out of the ground it sits beside.
    ///
    /// A fish is not grown from the bank it is caught on. It is grown in the
    /// sea and in the whole catchment above, and it swims into a settlement's
    /// reach under its own power. That makes a fishery the one food a
    /// settlement can take without the land paying for it - and, once the
    /// leavings go on a field, the one food that brings the land something
    /// from outside.
    ///
    /// Before this, fish drew nutrient out of the riverbank exactly as a crop
    /// draws it out of a field, which had the ground feeding the river.
    pub fn grows_in_water(&self) -> bool {
        matches!(self, ResourceType::Fish)
    }




    /// Check if this is food/consumable
    pub fn is_consumable(&self) -> bool {
        matches!(
            self,
            ResourceType::Food | ResourceType::Bread | ResourceType::Ale |
            ResourceType::Cheese | ResourceType::Meat | ResourceType::Fish | ResourceType::Honey |
            ResourceType::Greens | ResourceType::Roots
        )
    }

    /// Get category description
    pub fn category(&self) -> &'static str {
        match self {
            ResourceType::StrangePlant => "Unidentified",
            ResourceType::Wood | ResourceType::Stone | ResourceType::Iron | ResourceType::Food | ResourceType::Water => "Basic Resource",
            ResourceType::Grain | ResourceType::Flax | ResourceType::Herbs | ResourceType::Cotton => "Agricultural",
            ResourceType::Nuts => "Agricultural",
            ResourceType::Legumes => "Agricultural",
            ResourceType::Greens | ResourceType::Roots => "Agricultural",
            ResourceType::Hides | ResourceType::Wool | ResourceType::Meat | ResourceType::Milk => "Animal Product",
            ResourceType::Fish | ResourceType::Honey => "Animal Product",
            ResourceType::Clay | ResourceType::Sand | ResourceType::Coal | ResourceType::Salt | ResourceType::Flint => "Mineral",
            ResourceType::Flour | ResourceType::Leather | ResourceType::Cloth | ResourceType::Linen |
            ResourceType::Glass | ResourceType::Bricks | ResourceType::Charcoal | ResourceType::Rope |
            ResourceType::Paper | ResourceType::Dye => "Processed Material",
            ResourceType::Bread | ResourceType::Ale | ResourceType::Cheese => "Finished Food",
            ResourceType::Clothing | ResourceType::Shoes | ResourceType::Tools | ResourceType::Weapons |
            ResourceType::Armor | ResourceType::Pottery | ResourceType::Furniture | ResourceType::Jewelry => "Finished Good",
        }
    }
}

/// A resource node in the world
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceNode {
    pub resource_type: ResourceType,
    pub position: Position,
    pub amount: u32,
    pub max_amount: u32,

    /// Fraction of a unit carried over between regeneration passes, so a
    /// trickle eventually amounts to something
    #[serde(default)]
    pub inflow_carried: f32,

    /// Which sort of thing this is, where the sort matters and the resource
    /// type does not say. Only strange plants use it: two patches of
    /// `StrangePlant` with different kinds are different plants, one of which
    /// may be supper and the other of which may not.
    #[serde(default)]
    pub kind: u8,

    /// What a spring puts out between one pass of the resource turn and the
    /// next, and the least that can be standing in it.
    ///
    /// Water is the one thing here that is a **flow and not a stock**. A
    /// spring does not hold a set amount of water: it recharges, steadily, out
    /// of a catchment that is not in this model, and what limits what you can
    /// draw from it in an afternoon is its rate. Twelve people cannot drain a
    /// decent spring, and this is the sentence in the code that says so.
    ///
    /// Kept on the node because the number is worked out from terrain in
    /// `World::regenerate_resources`, which knows what tile a source is
    /// standing on, and spent in `harvest`, which does not.
    ///
    /// Zero on everything that is not water, and on a water source nobody has
    /// regenerated yet, in which case it is simply not yet a floor.
    #[serde(default)]
    pub flow: f32,

    /// Units taken off this by somebody's hand and not yet reckoned against
    /// the ground it stands on.
    ///
    /// A field goes down a rung once a whole crop's worth has been taken off
    /// it, and crops are taken in four places - gathering, foraging a meal,
    /// tasting, taking a cutting - three of which hand some of it straight
    /// back. Counted here, where every one of them already goes through
    /// `harvest` and `put_it_back`, the count nets itself whatever path took
    /// it; the day's field pass reads it and clears it. Nothing but a hand
    /// calls `harvest`, so a beast grazing or fruit falling never counts.
    #[serde(default)]
    pub taken_by_hand: u32,

    /// Whether this is a crop in a field, which it is for as long as the
    /// ground under it is one. Set by the day's field reckoning.
    ///
    /// A field crop is picked ripe or not at all: "crops must finish
    /// growing". Wild growth is picked as it stands.
    #[serde(default)]
    pub on_a_field: bool,

    /// What the crop stood at when it ripened, while it is ripe; nought while
    /// it is still growing.
    ///
    /// A crop ripens when it comes to its full stand, or when its season is at
    /// its last day and it has to be whatever it has come to. Ripe, it stops
    /// growing, and three quarters of it is the harvest.
    #[serde(default)]
    pub ripe_stand: u32,

    /// Units taken off this ripe crop by hand, net of what was handed back.
    ///
    /// When it comes to three quarters of the ripe stand the harvest is in:
    /// nothing more comes off, the field goes down a rung, and what is left
    /// is the plant. Counted apart from `taken_by_hand`, which is cleared
    /// every day.
    #[serde(default)]
    pub taken_since_it_ripened: u32,

    /// The harvest of this crop is in for the season (#475). Grain, pulse and
    /// roots are reaped once a year: what is left on a reaped field is
    /// stubble, and it neither grows nor ripens again until the season is out.
    /// A berry bush picked over grows on and ripens again
    /// (`ResourceType::picked_all_season`), so it is never reaped. It used to
    /// be the same for all of them, and the quarter left on a reaped field
    /// grew back, ripened short on the last day of the season and fell the
    /// next: 45% of what could have been picked of the field crop that fell
    /// near home (#474).
    #[serde(default)]
    pub reaped: bool,

    /// The first day this has not been brought up to date, if nobody is near
    /// enough to need it - counted in the world's growing days. See
    /// `world::sleeping`.
    #[serde(default)]
    pub asleep_since: Option<u32>,

    /// The turn the beast this was came down, for a carcass; `None` for
    /// everything that grows or flows.
    ///
    /// A kill is the one food on the map that is not a stand of anything: it
    /// was alive this morning and it will be carrion in a few days, and what
    /// is cut off it is as old as it is - see `World::a_carcass_lies_here`.
    #[serde(default)]
    pub killed_on: Option<u32>,

    /// Who scattered the seed this stand grew from, if anybody did.
    ///
    /// Stage 1 of the agricultural path is "broadcast sowing of gathered
    /// seed": a handful thrown on good ground near camp, which comes up as a
    /// stand like any other. Gathering from a stand you sowed yourself is the
    /// evidence that sowing on purpose works, and enough of it is what leads
    /// on to breaking ground for a garden (ISSUES_FOUND #346).
    #[serde(default)]
    pub sown_by: Option<uuid::Uuid>,

    /// Whose kill this carcass is, which is who may take people on to carry
    /// it home (`agents::hire`, #374).
    #[serde(default)]
    pub killed_by: Option<uuid::Uuid>,

    /// How well kept this wild stand is, from nothing to one (#380).
    ///
    /// "Selective harvesting" and "Larger stands of desired grains, nuts,
    /// berries, and tubers", stage 1 of the agricultural path: a stand
    /// picked sparingly, the young plants and the seed left, season after
    /// season, comes to carry more and come back faster than one stripped
    /// whenever anybody passes. Fades when nobody keeps it.
    #[serde(default)]
    pub tended: f32,

    /// How fresh the growth is that a fire brought on here, from nothing to
    /// one, one the day it burnt (#381).
    ///
    /// "Controlled burning", stage 1 of the agricultural path: old growth
    /// burnt off in the dry season comes back as a flush of young shoots,
    /// seed and fruit, the ash feeding it, which is why people who lived by
    /// gathering set fire to the country round them. Fades over a year.
    #[serde(default)]
    pub burnt: f32,

    /// How well this stand of wood is coppiced, from nothing to one (#382).
    ///
    /// "Coppicing and pruning of useful trees/shrubs", stage 1 of the
    /// agricultural path: wood cut back to the stool, near home, again and
    /// again, sends up a crown of straight poles that comes back far faster
    /// than a tree grows from seed. A stool left uncut grows out, slowly:
    /// overstood coppice is still coppice for years.
    #[serde(default)]
    pub coppiced: f32,

    /// How well a ditch waters this stand, from nothing to one (#383).
    ///
    /// "Water diversion on a very small scale", stage 1 of the agricultural
    /// path: a ditch scratched from a stream or a spring to a patch of wild
    /// seed and roots on dry ground, as the Paiute watered the wild grasses
    /// of Owens Valley. Silts up over half a year unless it is dug out again.
    #[serde(default)]
    pub watered: f32,

    /// How far the seed this stand came of has been bred from the wild, from
    /// nothing to one (#397).
    ///
    /// "Selection for larger seeds/fruits, non-shattering grain heads,
    /// reduced bitterness, uniform ripening", stage 3 of the agricultural
    /// path, taken together as one figure: seed kept back from the heaviest
    /// stands, year on year, comes to carry more than the wild seed it began
    /// as. Wild ground, and anything sown of grain off a wild stand, is
    /// nought.
    #[serde(default)]
    pub bred: f32,

    /// When this stand was sown, if somebody sowed it (#395): which part of
    /// its season it was put in at, which is what a crop sown too late shows
    /// when it ripens thin.
    #[serde(default)]
    pub sown_on: Option<u32>,
    /// Who sowed this field thin, at a guess, if it was sown thin: a field
    /// sown with seed thrown by the eye rather than by the measure, too little
    /// of it for the ground, carries less (#409).
    #[serde(default)]
    pub sown_thin_by: Option<uuid::Uuid>,
    /// What each person has put into the crop standing here, in a body's
    /// energy: the turns spent breaking the ground and sowing it and weeding
    /// it, and the seed that went in the ground instead of into somebody
    /// (#416). A crop is an investment of time and food against a return, and
    /// this is the investment. Settled, and cleared, when the crop comes in or
    /// is lost - see `World::what_came_off_the_fields`.
    #[serde(default)]
    pub put_into_this_crop: Vec<(uuid::Uuid, f32)>,
    /// Units taken off the crop by hand since the work above began to go into
    /// it, which is the return (#416).
    #[serde(default)]
    pub taken_off_this_crop: u32,
}

impl ResourceNode {
    /// What is left of a beast where it fell: this many joints of meat on it,
    /// killed this turn.
    pub fn a_carcass(position: Position, joints: u32, killed_on: u32) -> Self {
        Self {
            killed_on: Some(killed_on),
            ..Self::new(ResourceType::Meat, position, joints)
        }
    }

    /// Whether this is a carcass with meat still on it.
    pub fn is_a_carcass(&self) -> bool {
        self.killed_on.is_some()
    }

    /// What wild ground of ordinary grade carries of what a plant of this kind
    /// could carry at most.
    ///
    /// Half, which is where the old nutrient model put open plains, so wild
    /// food stands about where it stood. Everything else is a multiple of
    /// this: very rich wild ground carries the whole of `max_amount`, and a
    /// field four times what the same ground would carry wild.
    pub const WHAT_ORDINARY_WILD_GROUND_CARRIES: f32 = 0.5;

    /// Put back what would not fit in somebody's pack.
    ///
    /// A harvest comes off the node before anything asks whether the person
    /// picking it has room, so this is how it goes back on. What you cannot
    /// carry stays where it fell - see ISSUES #165, which states the principle
    /// and never reached the gathering branch.
    ///
    /// Not clamped to `max_amount`. A field carries up to four times what the
    /// same plant does wild, so a crop can stand well over it, and clamping
    /// here would destroy whatever of an armful took it past. It used to be
    /// clamped, and the clamp is what hid #238 - the crop handed back twice -
    /// for as long as it stood. What comes back is what was taken.
    pub fn put_it_back(&mut self, how_much: u32) {
        self.amount += how_much;
        self.taken_by_hand = self.taken_by_hand.saturating_sub(how_much);
        if self.on_a_field && self.ripe_stand > 0 {
            self.taken_since_it_ripened = self.taken_since_it_ripened.saturating_sub(how_much);
        }
    }
    pub fn new(resource_type: ResourceType, position: Position, amount: u32) -> Self {
        Self {
            resource_type,
            position,
            amount,
            max_amount: amount,
            inflow_carried: 0.0,
            kind: 0,
            flow: 0.0,
            taken_by_hand: 0,
            on_a_field: false,
            ripe_stand: 0,
            taken_since_it_ripened: 0,
            reaped: false,
            asleep_since: None,
            killed_on: None,
            sown_by: None,
            killed_by: None,
            tended: 0.0,
            burnt: 0.0,
            coppiced: 0.0,
            watered: 0.0,
            bred: 0.0,
            sown_on: None,
            sown_thin_by: None,
            put_into_this_crop: Vec::new(),
            taken_off_this_crop: 0,
        }
    }

    /// Somebody put this much of their own energy into the crop here (#416).
    pub fn somebody_put_into_the_crop(&mut self, who: uuid::Uuid, energy: f32) {
        if energy <= 0.0 {
            return;
        }
        match self.put_into_this_crop.iter_mut().find(|(them, _)| *them == who) {
            Some((_, theirs)) => *theirs += energy,
            None => self.put_into_this_crop.push((who, energy)),
        }
    }

    /// The same, for one of the several sorts of strange plant
    pub fn of_kind(
        resource_type: ResourceType,
        position: Position,
        amount: u32,
        kind: u8,
    ) -> Self {
        Self {
            kind,
            ..Self::new(resource_type, position, amount)
        }
    }

    /// Harvest resource from this node
    pub fn harvest(&mut self, amount: u32) -> u32 {
        let harvested = amount.min(self.what_can_be_taken());
        self.amount -= harvested;
        self.taken_by_hand += harvested;
        if self.on_a_field && self.ripe_stand > 0 {
            self.taken_since_it_ripened += harvested;
        }
        harvested
    }

    /// How much of what is standing here can actually be taken away.
    ///
    /// All of it, for everything that is a stock. A berry patch stripped bare
    /// is bare, a seam mined out is mined out, and that is what those things
    /// are.
    ///
    /// Not water. A spring cannot be drunk below what it puts out, because
    /// what is standing in it is not a barrel of water but this pass's flow
    /// arriving - so drawing it down to nothing would be drawing tomorrow's
    /// water out of it today. Twelve people at a spring take twelve people's
    /// worth and the spring goes on running.
    ///
    /// Before this, a settlement drank eight of its twenty-one sources down to
    /// two units out of four hundred and left them there for the rest of the
    /// world's life. See ISSUES_FOUND #46 and #53.
    pub fn what_can_be_taken(&self) -> u32 {
        // A field crop is picked ripe or not at all, and only the harvest of
        // it: three quarters of what it ripened at. What is left is not
        // gleanings to be scraped up - it is the plant, and it grows on.
        if self.on_a_field {
            if self.ripe_stand == 0 {
                return 0;
            }
            // The harvest less what has come off it, and never into the
            // quarter that is the plant - however the rest went, by hand or
            // fallen or grazed.
            let the_plant = self.ripe_stand - self.the_harvest();
            return self
                .the_harvest()
                .saturating_sub(self.taken_since_it_ripened)
                .min(self.amount.saturating_sub(the_plant));
        }

        if self.resource_type != ResourceType::Water {
            return self.amount;
        }

        self.amount.saturating_sub(self.springline())
    }

    /// Whether a hand could take anything here at all.
    ///
    /// The one question for anything choosing where to gather or eat. It was
    /// asked as `amount > 0` in a score of places, which says yes to a field
    /// of green wheat - and a decision that says yes to what the executor will
    /// refuse is a walk for nothing.
    ///
    /// Water keeps its own answer: a spring down to its springline still gives
    /// a drink from what is coming out of the ground, which is why `harvest`
    /// lets it, so anything standing in it at all is worth the walk.
    pub fn anything_to_take(&self) -> bool {
        if self.resource_type == ResourceType::Water {
            return self.amount > 0;
        }
        self.what_can_be_taken() > 0
    }

    /// Three quarters of the ripe stand: what comes off a field before the
    /// harvest is in.
    pub fn the_harvest(&self) -> u32 {
        self.ripe_stand * Self::THE_HARVEST_IS_IN_AT.0 / Self::THE_HARVEST_IS_IN_AT.1
    }

    /// Three quarters of a ripe crop is a harvest.
    pub const THE_HARVEST_IS_IN_AT: (u32, u32) = (3, 4);

    /// Whether three quarters of the ripe crop has come off by hand.
    pub fn the_harvest_is_in(&self) -> bool {
        self.ripe_stand > 0 && self.taken_since_it_ripened >= self.the_harvest()
    }

    /// The crop has ripened at what it stands at now.
    pub fn it_has_ripened(&mut self) {
        self.ripe_stand = self.amount;
        self.taken_since_it_ripened = 0;
    }

    /// The crop is not ripe any more: fallen, or no longer a crop in a field
    /// at all, or a berry bush picked over. What stands grows on.
    pub fn it_is_growing_again(&mut self) {
        self.ripe_stand = 0;
        self.taken_since_it_ripened = 0;
        self.reaped = false;
    }

    /// The harvest is in (#475). A crop picked all season grows on; any other
    /// is reaped, and stands as stubble until its season is out.
    pub fn the_harvest_came_in(&mut self) {
        self.it_is_growing_again();
        self.reaped = !self.resource_type.picked_all_season();
    }

    /// A drink taken from the flow itself, at a spring that is down to its
    /// springline.
    ///
    /// The pool is what has gathered; the springline is what is arriving. A
    /// man kneeling at a spring that is down to its springline is not looking
    /// at a dry hole - he is looking at water coming out of the ground - and
    /// what he does is drink it as it comes. So he gets his mouthful and the
    /// pool does not move.
    ///
    /// This is the difference between a spring having a *rate* and a spring
    /// having a *closing time*. Without it the flow model put the failure rate
    /// up by half a point on its own and left "Gather: Resource source was
    /// empty" as the fourth largest refusal in the model, which is a strange
    /// thing to be able to say about a running spring.
    pub fn a_mouthful_from_the_flow(&self) -> u32 {
        if self.resource_type != ResourceType::Water {
            return 0;
        }

        // A source that has run right down to nothing has nothing arriving
        // either - a frozen seep in February, say - and there is genuinely
        // no drink to be had there.
        u32::from(self.amount > 0 && self.flow >= 1.0)
    }

    /// What a water source keeps back, so that tomorrow's water is not drunk
    /// today.
    ///
    /// A source whose flow fills its whole bed between one pass and the next
    /// keeps back **nothing**, because there is nothing to protect: a reach of
    /// running water is full again by morning whatever was taken out of it.
    /// Getting this wrong is worth writing down - the first cut set the
    /// springline to the flow for every source, and a river's flow is larger
    /// than its bed, so **rivers became undrinkable** and the failure rate
    /// went up rather than down.
    ///
    /// A spring or a pool, whose flow is a fraction of its bed, keeps back one
    /// pass's worth. That is the sentence that says twelve people cannot drain
    /// a spring.
    fn springline(&self) -> u32 {
        let flow = self.flow.max(0.0);

        if flow >= self.max_amount as f32 {
            return 0;
        }

        flow as u32
    }

    /// Shed what is on it, because the season it bears in has gone by.
    ///
    /// Fruit falls, leaf goes over, and a seed head that nobody cut shatters.
    /// Always takes at least one, so a patch actually empties rather than
    /// creeping down by fractions for ever.
    ///
    /// It falls and is gone. It used to go into the ground as litter, which
    /// was what kept wild ground from being mined out by its own plants
    /// (#127); wild ground neither gives nor takes now, so there is nothing to
    /// balance. See ISSUES_FOUND #246.
    pub fn what_it_carries_falls_off(&mut self, share: f32) {
        if self.amount == 0 {
            return;
        }

        let falling = (((self.amount as f32) * share).ceil() as u32)
            .max(1)
            .min(self.amount);
        self.amount -= falling;
    }

    /// Check if node is depleted
    pub fn is_depleted(&self) -> bool {
        self.amount == 0
    }

    /// Get percentage remaining
    pub fn percentage_remaining(&self) -> f32 {
        if self.max_amount == 0 {
            return 0.0;
        }
        (self.amount as f32 / self.max_amount as f32) * 100.0
    }

    /// Whether this resource regrows on its own once harvested
    pub fn is_renewable(&self) -> bool {
        // A river is not used up by the people drinking from it, and it is
        // fed by `water_inflow` rather than by growing, so it is the one
        // thing that renews without a growth rate.
        self.resource_type == ResourceType::Water
            || self.resource_type.how_fast_it_comes_back() > 0.0
    }

    /// Take in a fractional amount of water, carrying the remainder over.
    ///
    /// Inflow is a rate, not a whole number of units: a pool on open ground
    /// gains a tenth of a unit a pass and would otherwise never gain anything
    /// at all, because resource amounts are integers.
    pub fn take_inflow(&mut self, amount: f32) {
        if self.amount >= self.max_amount {
            self.inflow_carried = 0.0;
            return;
        }

        self.inflow_carried += amount;

        let whole = self.inflow_carried.floor();
        if whole >= 1.0 {
            self.inflow_carried -= whole;
            self.amount = (self.amount + whole as u32).min(self.max_amount);
        }
    }

    /// The most this can be carrying at once, on ground that yields
    /// `what_the_ground_yields` - see `Grid::what_it_yields_here`.
    ///
    /// A straight multiple: the grade's multiplier, times four on broken
    /// ground, times what ordinary wild ground carries. So very rich wild
    /// ground carries all of `max_amount`, ordinary wild ground half of it,
    /// and a field of ordinary loam twice it.
    ///
    /// There used to be a floor here - "the odd volunteer plant living off
    /// what blows in" - and a separate factor per crop for what the plough did
    /// for it: three for grain, a little over one for berries. The ladder is
    /// the floor now, exhausted ground carrying an eighth, and the plough does
    /// the same for everything. See ISSUES_FOUND #246.
    pub fn how_heavy_a_crop_it_carries(&self, what_the_ground_yields: f32) -> u32 {
        ((self.max_amount as f32)
            * Self::WHAT_ORDINARY_WILD_GROUND_CARRIES
            * what_the_ground_yields.max(0.0)
            * self.what_is_done_for_it())
        .round() as u32
    }

    /// How much more a stand carries, and how much faster it comes back, for
    /// being well kept: twice, kept as well as a stand can be (#380).
    pub const A_KEPT_STAND_CARRIES: f32 = 1.0;

    /// How much one sparing harvest does for how well a stand is kept: a
    /// season of somebody coming back to it every few days.
    pub const WHAT_A_SPARING_HARVEST_KEEPS: f32 = 0.05;

    /// How much of what stands a sparing harvest leaves: a quarter, the young
    /// plants and the seed.
    pub const WHAT_A_SPARING_HARVEST_LEAVES: f32 = 0.25;

    /// How fast a kept stand goes back to the wild when nobody keeps it, a
    /// day: about two hundred days from as kept as it gets.
    pub const HOW_FAST_KEEPING_FADES_A_DAY: f32 = 0.005;

    /// What being kept does for this stand: one for the wild, up to twice
    /// for one kept as well as it can be.
    pub fn what_keeping_it_does(&self) -> f32 {
        1.0 + self.tended.clamp(0.0, 1.0) * Self::A_KEPT_STAND_CARRIES
    }

    /// How much more a stand carries, and how much faster it comes back, the
    /// season after a fire went over it: twice, fresh from the burn (#381).
    pub const WHAT_A_BURN_BRINGS_ON: f32 = 1.0;

    /// How fast the flush a fire brought on goes, a day: a year from the burn
    /// to the old growth again.
    pub const HOW_FAST_A_BURN_FADES_A_DAY: f32 = 1.0 / 365.0;

    /// What the last fire to go over it does for this stand: one long after,
    /// up to twice the day after it burnt.
    pub fn what_the_fire_did(&self) -> f32 {
        1.0 + self.burnt.clamp(0.0, 1.0) * Self::WHAT_A_BURN_BRINGS_ON
    }

    /// How much more a stand of wood carries, and how much faster it comes
    /// back, coppiced: twice, cut to the stool as often as it will bear
    /// (#382).
    pub const A_COPPICE_CARRIES: f32 = 1.0;

    /// How much one cut to the stool does for how well a stand is coppiced:
    /// a stool is made over a few seasons of cutting, not at one.
    pub const WHAT_A_CUT_TO_THE_STOOL_DOES: f32 = 0.05;

    /// How fast a coppice nobody cuts grows out, a day: about three years
    /// from as well coppiced as it gets.
    pub const HOW_FAST_A_COPPICE_GROWS_OUT_A_DAY: f32 = 1.0 / (3.0 * 365.0);

    /// What being coppiced does for this stand: one for wood never cut to the
    /// stool, up to twice for a coppice cut as often as it will bear.
    pub fn what_coppicing_does(&self) -> f32 {
        1.0 + self.coppiced.clamp(0.0, 1.0) * Self::A_COPPICE_CARRIES
    }

    /// Everything done for this stand: how well it is kept, how lately a
    /// fire went over it, and how well it is coppiced.
    pub fn what_is_done_for_it(&self) -> f32 {
        self.what_keeping_it_does()
            * self.what_the_fire_did()
            * self.what_coppicing_does()
            * self.what_breeding_does()
            * self.what_the_sowing_did()
    }

    /// What a field sown thin carries of what one sown to the measure does:
    /// seven tenths (#409). Gaps in the rows, where the weeds come in.
    pub const A_THIN_SOWN_FIELD_CARRIES: f32 = 0.7;

    /// What the sowing did for this stand: a thin sowing carries less.
    pub fn what_the_sowing_did(&self) -> f32 {
        if self.sown_thin_by.is_some() {
            Self::A_THIN_SOWN_FIELD_CARRIES
        } else {
            1.0
        }
    }

    /// How much more a stand of seed bred as far as it goes carries, and how
    /// much faster it comes on, than the wild seed it began as: half again
    /// (#397). Fuller heads that hold their seed, on a plant that ripens all
    /// at once.
    pub const A_BRED_CROP_CARRIES: f32 = 0.5;

    /// What the seed it came of does for this stand: one for wild seed, up to
    /// half again for seed bred as far as it goes.
    pub fn what_breeding_does(&self) -> f32 {
        1.0 + self.bred.clamp(0.0, 1.0) * Self::A_BRED_CROP_CARRIES
    }

    /// What the ground under a stand holds when a ditch waters it as well as
    /// a ditch can: the middle of what a plant does best on (#383).
    pub const WHAT_A_DITCH_BRINGS: f32 = 0.6;

    /// Below this, the ground is drier than a plant does best on: hills,
    /// mountain, desert and salt flat, whatever the sky does - see
    /// `regenerate_in_ground`.
    pub const DRIER_THAN_A_PLANT_LIKES: f32 = 0.4;

    /// How fast a ditch nobody digs out silts up, a day: half a year from
    /// new.
    pub const HOW_FAST_A_DITCH_SILTS_A_DAY: f32 = 1.0 / 180.0;

    /// What this stand has to drink, from what the ground holds of itself:
    /// a ditch brings dry ground up towards `WHAT_A_DITCH_BRINGS`, by how
    /// well it waters it, and does nothing for ground already wet enough.
    pub fn what_it_has_to_drink(&self, ground_water: f32) -> f32 {
        let brought = Self::WHAT_A_DITCH_BRINGS - ground_water;
        if brought <= 0.0 {
            return ground_water;
        }
        ground_water + brought * self.watered.clamp(0.0, 1.0)
    }

    /// Whether this is a stand of wood, which is what can be coppiced.
    pub fn is_a_stand_of_wood(&self) -> bool {
        !self.on_a_field && self.resource_type == ResourceType::Wood
    }

    /// A day gone by for what was done for this stand: the keeping, the
    /// flush and the coppice all go back towards the wild, and the ditch
    /// silts up.
    pub fn a_day_since_it_was_seen_to(&mut self) {
        if self.tended > 0.0 {
            self.tended = (self.tended - Self::HOW_FAST_KEEPING_FADES_A_DAY).max(0.0);
        }
        if self.burnt > 0.0 {
            self.burnt = (self.burnt - Self::HOW_FAST_A_BURN_FADES_A_DAY).max(0.0);
        }
        if self.coppiced > 0.0 {
            self.coppiced = (self.coppiced - Self::HOW_FAST_A_COPPICE_GROWS_OUT_A_DAY).max(0.0);
        }
        if self.watered > 0.0 {
            self.watered = (self.watered - Self::HOW_FAST_A_DITCH_SILTS_A_DAY).max(0.0);
        }
    }

    /// Whether a fire through the grass and the brush burns this and brings
    /// it on: a wild stand of something people eat, but not the nut trees,
    /// which a ground fire passes under.
    pub fn is_brought_on_by_fire(&self) -> bool {
        self.is_a_wild_food_stand() && self.resource_type != ResourceType::Nuts
    }

    /// A fire goes over it: what stood is burnt off, and the flush begins.
    pub fn goes_up_in_flames(&mut self) {
        self.amount = 0;
        self.burnt = 1.0;
    }

    /// Whether this is a wild stand of something people eat, which is what
    /// can be kept by harvesting it sparingly.
    pub fn is_a_wild_food_stand(&self) -> bool {
        !self.on_a_field
            && matches!(
                self.resource_type,
                ResourceType::Food
                    | ResourceType::Greens
                    | ResourceType::Roots
                    | ResourceType::Nuts
                    | ResourceType::Legumes
                    | ResourceType::Grain
                    | ResourceType::Herbs
            )
    }

    /// How fast this water refills, given the ground it sits on and the
    /// weather over it.
    ///
    /// Water does not grow back the way berries do. A river carries it in from
    /// somewhere upstream and is effectively bottomless; a spring in the hills
    /// keeps giving whatever the weather does; a pool on open ground is
    /// standing water and lives on the rain. It used to regenerate at nothing
    /// at all and was not counted as renewable, so every drink took a unit out
    /// of the world for good and a lake drunk dry was deleted. A world lost
    /// more than half its water in fifteen thousand turns.
    ///
    /// Returns units per regeneration pass, which runs every ten world turns.
    /// What a reach of running water gives back in a pass: all of it.
    ///
    /// Not a number so much as a statement that a river is not a stock. It is
    /// larger than any water source's `max_amount`, so `take_inflow` fills the
    /// source and drops the rest.
    pub const WHATEVER_WAS_DRAWN: f32 = 1000.0;

    pub fn water_inflow(&self, terrain: TerrainType, precipitation: f32, freezing: bool) -> f32 {
        if self.resource_type != ResourceType::Water {
            return 0.0;
        }

        // What the ground itself brings. Water sources are scattered across
        // the map rather than sitting on water tiles - they are the streams,
        // springs and ponds of the country they are in, and what feeds them
        // depends on which.
        //
        // These are reckoned per pass of the resource turn, which comes round
        // once every ten turns, and they have to be read against what a
        // settlement draws: a drink is a unit or two, and forty people drink
        // something like thirty units in the time between two passes. The
        // first cut of this had a spring giving back **1.5**, which is a
        // twentieth of that. Measured over six thousand turns, eight of a
        // world's twenty-one sources were drawn down to 2 units out of four
        // hundred and stayed there, and "no water sources nearby" was the
        // single largest refusal in the model - a settlement standing in the
        // middle of its own dry springs, walking further every year for a
        // drink.
        //
        // A stream is a flow and not a stock. What limits what you can draw
        // from a spring in an afternoon is the spring's rate, and that rate is
        // why a village sits on one.
        let source = match terrain {
            // Running water: whatever is drawn is replaced from upstream.
            // The comment said this before the numbers did.
            TerrainType::Water | TerrainType::Riverbank => Self::WHATEVER_WAS_DRAWN,

            // Springs and snowmelt come off high ground, and will carry a
            // camp
            TerrainType::Mountain | TerrainType::Hills => 20.0,

            // Seeps and marsh hold what they get, which is less
            TerrainType::Wetland | TerrainType::Forest => 12.0,

            // Anywhere else it is standing water, and lives mostly on the sky
            _ => 6.0,
        };

        // Rain tops everything up; a dry spell is felt most by the pools
        let rain = precipitation.clamp(0.0, 1.0);
        let from_sky = rain * 6.0;

        // Frozen ground gives nothing up, and the rain falls as snow
        let flow = source + from_sky;
        if freezing {
            flow * 0.25
        } else {
            flow
        }
    }

    /// What the run brings into a reach of water, per pass of the resource
    /// turn (one pass every ten turns, as `water_inflow` is also reckoned).
    ///
    /// Fish do not grow back the way a berry patch grows back. A berry patch
    /// regrows out of what is left of itself, in the ground it stands in, so
    /// fishing a reach out would end it the way harvesting a field to nothing
    /// ends the field. Fish arrive: they are spawned upstream and fed at sea,
    /// and they come back up the rivers under their own power whatever was
    /// taken out of this particular pool last year.
    ///
    /// So the run does not depend on how many are left here. That is what
    /// makes a fishery worth having and what makes it nearly inexhaustible:
    /// it is fed from outside the country a settlement can see, by water that
    /// is not the settlement's to use up. What bounds a catch is the season,
    /// the reach, and how many hours somebody is willing to stand in a river.
    ///
    /// The runs are the point of the year in a fishing people's calendar.
    /// Spring and autumn are heavy; high summer is thin because the run is
    /// past; winter is thinnest of all, and a frozen river gives up almost
    /// nothing.
    pub fn fish_run(
        &self,
        terrain: TerrainType,
        season: Season,
        freezing: bool,
        how_long_this_pass_stands_for: u32,
    ) -> f32 {
        if !self.resource_type.grows_in_water() {
            return 0.0;
        }

        // How much water this reach connects to. A river carries a run; a
        // beach gets what comes along the shore; a pond gets whatever
        // wandered in.
        let reach = match terrain {
            TerrainType::Water | TerrainType::Riverbank => 1.0,
            TerrainType::Beach => 0.7,
            TerrainType::Wetland => 0.4,
            _ => 0.2,
        };

        // The run itself
        let run = match season {
            Season::Spring => 1.0,
            Season::Fall => 0.85,
            Season::Summer => 0.4,
            Season::Winter => 0.15,
        };

        let flow = Self::what_a_pass_of_full_run_brings(how_long_this_pass_stands_for) * reach * run;

        if freezing {
            flow * 0.2
        } else {
            flow
        }
    }

    /// What a full run brings in one pass, given how long the pass stands for.
    ///
    /// The season is the thing that is fixed and the pass is whatever the
    /// world happens to schedule, so the division goes this way round. See
    /// [`Self::WHAT_A_FULL_RUN_BRINGS_IN_A_SEASON`].
    fn what_a_pass_of_full_run_brings(how_long_this_pass_stands_for: u32) -> f32 {
        use crate::environment::seasons::{DAYS_PER_SEASON, TICKS_PER_DAY};

        let a_season = (DAYS_PER_SEASON * TICKS_PER_DAY) as f32;
        let passes_in_a_season = a_season / how_long_this_pass_stands_for.max(1) as f32;

        if passes_in_a_season <= 0.0 {
            return 0.0;
        }

        Self::WHAT_A_FULL_RUN_BRINGS_IN_A_SEASON / passes_in_a_season
    }

    /// What a full spring run brings into one reach of river, across the
    /// whole season.
    ///
    /// **A season, not a pass.** The run is a thing that happens to a river
    /// once in the spring and once in the autumn; how many times the world
    /// happens to look at the river while it is happening is an implementation
    /// detail of the tick, and the fish do not know about it.
    ///
    /// This was `FISH_PER_PASS_AT_FULL_RUN = 1.0`, fitted when the pass came
    /// round every ten turns on a twelve-turn day - so a spring of twenty-four
    /// days was twenty-eight or nine passes, and a full run brought
    /// twenty-eight or nine fish. The note under it reasoned from that to the
    /// shape the fishery is for: "a reach fished down to nothing is full again
    /// inside a year, most of it arriving in the two runs".
    ///
    /// Then a season became ninety days and a pass became a day, and the
    /// per-pass number went on saying one. A full spring brought ninety into a
    /// reach that holds sixty, high summer brought thirty-six on its own, and
    /// the river was never empty enough to be worth leaving - which is the
    /// opposite of the thing a fishing people arrange their year around. The
    /// number had not changed and what it meant had.
    ///
    /// Stated as a season's worth, it survives both: what a year brings is
    /// 28.8 in the spring, 24.5 in the autumn, 11.5 across high summer and 4.3
    /// through the winter - sixty-nine into a reach of sixty, three quarters of
    /// it in the two runs. That is the sentence the original note wrote down,
    /// and now the arithmetic says it too.
    ///
    /// The fraction is not a tuning knob; it is the old fit carried over
    /// exactly. Twenty-eight point eight is twenty-four days of twenty-hour
    /// passes at one fish each, which is what this was.
    pub const WHAT_A_FULL_RUN_BRINGS_IN_A_SEASON: f32 = 28.8;

    /// Regenerate on ordinary wild ground, over one pass of the length the
    /// rates were fitted to. Returns the amount regenerated.
    pub fn regenerate(&mut self, temperature: f32, precipitation: f32, season_modifier: f32) -> u32 {
        self.regenerate_in_ground(
            temperature,
            precipitation,
            season_modifier,
            crate::world::soil::SoilGrade::Ordinary.multiplier(),
            1.0,
            Self::WHAT_THESE_RATES_WERE_FITTED_TO,
        )
    }

    /// Regenerate, drawing on the ground, where `precipitation` is how wet
    /// that ground is rather than whether it happens to be raining.
    ///
    /// Plants drink from the soil, not from the sky directly. Passing the
    /// hour's rainfall in here meant every plant in the world was in drought on
    /// any day it was not actively raining, which cut growth to a fifth
    /// wherever a marsh and a dune were treated alike.
    /// The cadence these rates were fitted against: one pass every ten world
    /// turns, when a turn was two hours and `World::take_a_turn` said `% 10`.
    ///
    /// **Twenty hours, and it has to be stated as twenty hours.** The number
    /// below was `10.0` - ten of a unit that was two hours when it was written
    /// and is one minute now. The caller passes `ONCE_A_DAY`, so the ratio
    /// this makes was 1.2 at the twelve-turn day, which is right (a day
    /// against a twenty-hour reference), then 4.8 at the half-hour turn, and
    /// 144 once a tick became a minute: wild food came back a hundred and
    /// twenty times faster than the rate anybody measured. Written in hours,
    /// it cannot drift again. See ISSUES_FOUND #218.
    ///
    /// The rates in `how_fast_it_comes_back` and `water_inflow` are
    /// hand-fitted numbers *per pass*, and how long a pass stood for lived as
    /// a literal in another file. Three spellings of one cadence, in three
    /// modules, and none of them derived from the calendar: shorten the turn
    /// and wild food quietly comes back at a fraction of the rate it was
    /// balanced at, with nothing to say so. This is what lets the pass be
    /// scheduled on the calendar while the rates stay the ones that were
    /// measured. See ISSUES_FOUND #205.
    pub const WHAT_THESE_RATES_WERE_FITTED_TO: f32 =
        20.0 * crate::environment::seasons::MINUTES_PER_HOUR as f32;

    /// `what_the_ground_yields` is `Grid::what_it_yields_here` for the tile
    /// this stands on - the grade's multiplier, and four times it on broken
    /// ground - and `kept` is what the weeds and vermin leave of it, which is
    /// one off a field.
    ///
    /// Nothing is drawn from the ground and nothing put back. A field is worn
    /// by what is taken off it and built by what is done to it, which is
    /// counted elsewhere; growing is only growing.
    pub fn regenerate_in_ground(
        &mut self,
        temperature: f32,
        precipitation: f32,
        season_modifier: f32,
        what_the_ground_yields: f32,
        kept: f32,
        turns_this_pass_stands_for: f32,
    ) -> u32 {
        let capacity = self.how_heavy_a_crop_it_carries(what_the_ground_yields);
        if self.amount >= capacity {
            return 0; // As heavy a crop as this ground will carry
        }

        // Base regeneration rate per turn (0-1 units).
        //
        // Wild food comes back slowly: a hedge of berries feeds a few people
        // and no more, which is what a settlement of a dozen lives on and what
        // a settlement of forty starves against. Ground that has been broken
        // and sown is a different matter - see `cultivated_multiplier`.
        // This is the flow, and the standing crop above is only a buffer on
        // top of it - which is why thinning the hedgerows by half, a world's
        // edible standing crop from 7,413 to 3,944, changed **nothing
        // measurable** at thirty-two worlds a side. A patch tops out sooner
        // and goes on producing at the same pace.
        //
        // Halving these numbers as well was measured and **reverted**. It did
        // not make a winter bite: the population did not move, and efficiency
        // went from 0.74 to 0.70 (t = -3.0) with more rotting in packs and
        // more left on the ground. Scarcer food did not make a settlement
        // careful, it made it range further and hoard worse. The waste in this
        // model is a behaviour and not a supply artefact, and starving people
        // does not fix a behaviour. See ISSUES_FOUND #57.
        let base_rate = self.resource_type.how_fast_it_comes_back();

        if base_rate == 0.0 {
            return 0;
        }

        // Apply temperature modifier (most resources prefer moderate temps)
        let temp_modifier = match self.resource_type {
            ResourceType::Food
            | ResourceType::Grain
            | ResourceType::Greens
            | ResourceType::Roots
            | ResourceType::Nuts
            | ResourceType::Legumes
            | ResourceType::Herbs
            | ResourceType::StrangePlant => {
                // Plants prefer 15-25°C
                if temperature >= 15.0 && temperature <= 25.0 {
                    1.5 // Ideal conditions
                } else if temperature >= 5.0 && temperature <= 35.0 {
                    1.0 // Acceptable
                } else if temperature < -10.0 || temperature > 40.0 {
                    0.1 // Extreme temps slow growth severely
                } else {
                    0.5 // Suboptimal
                }
            },
            ResourceType::Wood => {
                // Trees are hardier
                if temperature >= -5.0 && temperature <= 30.0 {
                    1.0
                } else {
                    0.3
                }
            },
            ResourceType::Cotton => {
                // Cotton prefers warmer climates
                if temperature >= 20.0 && temperature <= 30.0 {
                    1.5
                } else if temperature >= 15.0 {
                    1.0
                } else {
                    0.3
                }
            },
            _ => 1.0, // No temperature preference
        };

        // Apply precipitation modifier (water availability)
        let precip_modifier = match self.resource_type {
            ResourceType::Food
            | ResourceType::Grain
            | ResourceType::Greens
            | ResourceType::Roots
            | ResourceType::Nuts
            | ResourceType::Legumes
            | ResourceType::Herbs
            | ResourceType::Flax => {
                // Most crops need moderate precipitation
                if precipitation >= 0.4 && precipitation <= 0.8 {
                    1.5 // Good rainfall
                } else if precipitation >= 0.2 {
                    1.0 // Adequate
                } else if precipitation < 0.1 {
                    0.2 // Drought
                } else {
                    0.7 // Too dry or too wet
                }
            },
            ResourceType::Wood => {
                // Trees need regular water
                if precipitation >= 0.3 {
                    1.2
                } else {
                    0.5
                }
            },
            ResourceType::Cotton => {
                // Cotton prefers drier conditions
                if precipitation >= 0.2 && precipitation <= 0.5 {
                    1.3
                } else if precipitation > 0.8 {
                    0.6 // Too wet
                } else {
                    0.8
                }
            },
            _ => 1.0,
        };

        // What the ground makes of it. Ordinary wild ground grows at half the
        // pace a plant of this kind can manage, which is where the old model
        // had open plains; very rich wild ground at the whole of it; and a
        // field at four times what the same ground does wild. That last is not
        // capped at the plant's own best pace, as the old uptake factor was:
        // "wild plants produce yields 1/4th that of plants in tilled farmland",
        // and a yield is a crop over a season, which is the pace.
        let ground_factor = Self::WHAT_ORDINARY_WILD_GROUND_CARRIES * what_the_ground_yields;

        if ground_factor <= 0.0 {
            return 0;
        }


        // Calculate total regeneration
        let how_long_a_pass_is_now =
            turns_this_pass_stands_for / Self::WHAT_THESE_RATES_WERE_FITTED_TO;
        let regen_amount = how_long_a_pass_is_now
            * base_rate
            * temp_modifier
            * precip_modifier
            * season_modifier
            * ground_factor
            * kept
            * self.what_is_done_for_it();

        // Carry the fraction over rather than rounding it away: wild food
        // regrows slowly enough that rounding to whole units each pass loses most
        // of it
        self.inflow_carried += regen_amount * 100.0;
        let regen_units = self.inflow_carried.floor();
        self.inflow_carried -= regen_units;

        // Add regenerated amount, capped at what this ground will carry
        let headroom = capacity.saturating_sub(self.amount);
        let actual_regen = (regen_units as u32).min(headroom);
        self.amount += actual_regen;

        actual_regen
    }
}

/// Resource for tracking what's needed
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Resource {
    pub resource_type: ResourceType,
    pub amount: u32,
}

impl Resource {
    pub fn new(resource_type: ResourceType, amount: u32) -> Self {
        Self {
            resource_type,
            amount,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resource_node_creation() {
        let pos = Position::new(5, 5);
        let node = ResourceNode::new(ResourceType::Wood, pos, 100);

        assert_eq!(node.resource_type, ResourceType::Wood);
        assert_eq!(node.position, pos);
        assert_eq!(node.amount, 100);
        assert_eq!(node.max_amount, 100);
    }

    #[test]
    fn test_resource_harvest() {
        let pos = Position::new(5, 5);
        let mut node = ResourceNode::new(ResourceType::Wood, pos, 100);

        let harvested = node.harvest(30);
        assert_eq!(harvested, 30);
        assert_eq!(node.amount, 70);

        // Try to harvest more than available
        let harvested = node.harvest(100);
        assert_eq!(harvested, 70); // Only 70 left
        assert_eq!(node.amount, 0);
        assert!(node.is_depleted());
    }

    #[test]
    fn test_resource_percentage() {
        let pos = Position::new(5, 5);
        let mut node = ResourceNode::new(ResourceType::Stone, pos, 100);

        assert!((node.percentage_remaining() - 100.0).abs() < 0.1);

        node.harvest(50);
        assert!((node.percentage_remaining() - 50.0).abs() < 0.1);

        node.harvest(50);
        assert!((node.percentage_remaining() - 0.0).abs() < 0.1);
    }
}

#[cfg(test)]
mod all_resources_tests {
    use super::ResourceType;

    /// `ResourceType::all()` has to list every variant, and nothing but a
    /// match the compiler checks can promise that. Adding a variant to the
    /// enum without adding it to `all()` fails to compile here.
    #[test]
    fn every_resource_is_listed() {
        fn exhaustive(what: ResourceType) {
            match what {
            ResourceType::Wood => {}
            ResourceType::Stone => {}
            ResourceType::Iron => {}
            ResourceType::Food => {}
            ResourceType::Water => {}
            ResourceType::StrangePlant => {}
            ResourceType::Greens => {}
            ResourceType::Nuts => {}
            ResourceType::Legumes => {}
            ResourceType::Roots => {}
            ResourceType::Grain => {}
            ResourceType::Flax => {}
            ResourceType::Herbs => {}
            ResourceType::Cotton => {}
            ResourceType::Hides => {}
            ResourceType::Wool => {}
            ResourceType::Meat => {}
            ResourceType::Milk => {}
            ResourceType::Fish => {}
            ResourceType::Honey => {}
            ResourceType::Clay => {}
            ResourceType::Sand => {}
            ResourceType::Coal => {}
            ResourceType::Salt => {}
            ResourceType::Flint => {}
            ResourceType::Flour => {}
            ResourceType::Leather => {}
            ResourceType::Cloth => {}
            ResourceType::Linen => {}
            ResourceType::Glass => {}
            ResourceType::Bricks => {}
            ResourceType::Charcoal => {}
            ResourceType::Rope => {}
            ResourceType::Paper => {}
            ResourceType::Dye => {}
            ResourceType::Bread => {}
            ResourceType::Ale => {}
            ResourceType::Cheese => {}
            ResourceType::Clothing => {}
            ResourceType::Shoes => {}
            ResourceType::Tools => {}
            ResourceType::Weapons => {}
            ResourceType::Armor => {}
            ResourceType::Pottery => {}
            ResourceType::Furniture => {}
            ResourceType::Jewelry => {}
            }
        }

        let all = ResourceType::all();
        for what in all {
            exhaustive(what);
        }

        let mut seen = all.to_vec();
        seen.sort_by_key(|what| format!("{what:?}"));
        seen.dedup();
        assert_eq!(seen.len(), all.len(), "a resource is listed twice in all()");
    }

    /// The guard `how_fast_it_comes_back` has promised since the Greens and
    /// Roots hole and never had.
    ///
    /// Three foods have now fallen through that match to `_ => 0.0`. A food
    /// with no regrowth rate is not renewable, and a resource that is not
    /// renewable is **deleted the moment it is empty** - so a hedgerow that
    /// is bare out of its season is deleted on the first turn of the world
    /// and never comes back. Nuts spawned twenty-five stands to a map and had
    /// none by turn one.
    ///
    /// Nothing in the world says "this is food" in one place, so the only way
    /// to hold the two lists together is to walk `all()` and ask both.
    #[test]
    fn every_food_grows_back() {
        for what in ResourceType::all() {
            // A carcass is the one food that is genuinely used up. It is a
            // kill somebody left, not a stand of anything, and deleting it
            // once it is eaten is the right thing - see
            // `remove_depleted_resources`.
            if !what.is_it_food() || what == ResourceType::Meat {
                continue;
            }
            assert!(
                what.how_fast_it_comes_back() > 0.0,
                "{what:?} is food and does not grow back, so the world deletes \
                 every one of them the first time it is out of season"
            );
        }
    }

    /// And the other half of it: a thing that comes up out of the ground is
    /// grown, so what a patch of it carries follows the soil under it.
    ///
    /// Meat and fish are food and are not grown - they walk and swim - and
    /// nor is honey, which bees make; so this asks only of the ones the
    /// ground puts up.
    #[test]
    fn every_food_that_comes_out_of_the_ground_is_grown() {
        for what in ResourceType::all() {
            if !what.is_it_food() || matches!(what, ResourceType::Meat | ResourceType::Fish | ResourceType::Honey) {
                continue;
            }
            assert!(
                what.is_it_grown(),
                "{what:?} is picked off the ground and does not read the soil, \
                 so a stand on worked-out ground carries as much as one on a \
                 river meadow"
            );
            assert!(
                (0..crate::environment::seasons::DAYS_PER_YEAR).any(|day| what.is_it_bearing(day)),
                "{what:?} is food and bears on no day of the year, so it is \
                 food nobody can ever pick"
            );
        }
    }
}
