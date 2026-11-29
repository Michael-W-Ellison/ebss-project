// src/analytics/tests/carrying_tests.rs
//! Tests for what a person can actually carry home.
//!
//! `Inventory::add_item` enforces the weight limit and returns `false`.
//! Butchering ignored what it returned. So a deer that came to more than a man
//! could carry was **silently deleted** — every time, counted nowhere, and
//! invisible to the waste ledger built one commit ago. A hunter walked away
//! from three quarters of an animal and the world behaved as though the animal
//! had been that size.
//!
//! Which makes carrying capacity the quiet third term in the whole
//! preservation argument. Rot is the wasted half of a hunt; so is a carcass
//! left in a field because it would not fit in the pack, and until now only
//! the first of those existed. Drying takes the water out, so a hunter who
//! dries a kill before walking home carries more of the animal home: preserving
//! buys carrying capacity as well as time, and they are the same thing seen
//! from different ends.

use crate::agents::{AgentConfig, InventoryItem, Population};
use crate::analytics::Simulation;
use crate::world::nutrition::{FoodDatabase, PreparationState};
use crate::world::{ItemType, Position, World, WorldConfig};

fn a_meal(of: ItemType, called: &str, how_many: u32, each: f32, how: PreparationState) -> InventoryItem {
    let database = FoodDatabase::new();
    let mut meal = InventoryItem::new_with_weight(called.to_string(), how_many, each);
    let mut food = database.create_food_data(&of, 0).expect("that is food");
    food.preparation = how;
    meal.food_data = Some(food);
    meal
}

fn one_person() -> Simulation {
    let mut world = World::new(WorldConfig::default());
    world.animals.get_all_mut().clear();
    world.buildings.clear();
    let mut population = Population::new();
    population.spawn_agent(AgentConfig::default());
    let mut simulation = Simulation::new(world, population);
    crate::analytics::tests::everybody_with_the_kit_before_stage_zero(&mut simulation);
    simulation.population.agents[0].state.position = (25, 25, 0);
    simulation.population.agents[0]
        .inventory
        .get_all_items_mut()
        .clear();    simulation
}

// --------------------------------------------------------------------------
// What a thing weighs
// --------------------------------------------------------------------------

/// Drying takes the water out, and water is most of what meat weighs.
#[test]
fn dried_meat_weighs_less_than_the_meat_it_was() {
    let raw = a_meal(ItemType::Meat, "meatstrips", 10, 2.0, PreparationState::Raw);
    let dried = a_meal(ItemType::Meat, "meatstrips", 10, 2.0, PreparationState::Dried);

    assert!(
        dried.total_weight() < raw.total_weight(),
        "{} against {}",
        dried.total_weight(),
        raw.total_weight()
    );
}

/// Smoking takes out less, and cooking less again.
#[test]
fn the_drier_it_is_the_lighter_it_is() {
    let each = |how| a_meal(ItemType::Meat, "meatstrips", 10, 2.0, how).total_weight();

    assert!(each(PreparationState::Dried) < each(PreparationState::Smoked));
    assert!(each(PreparationState::Smoked) < each(PreparationState::Cooked));
    assert!(each(PreparationState::Cooked) < each(PreparationState::Raw));
}

/// Salt puts back about what it draws out, so salting buys keeping and not
/// carrying. The two preserving verbs are not interchangeable.
#[test]
fn salting_buys_keeping_and_not_carrying() {
    let raw = a_meal(ItemType::Meat, "meatstrips", 10, 2.0, PreparationState::Raw);
    let salted = a_meal(ItemType::Meat, "meatstrips", 10, 2.0, PreparationState::Salted);

    assert_eq!(salted.total_weight(), raw.total_weight());
}

/// A stone is a stone however you look at it.
#[test]
fn what_is_not_food_weighs_what_it_weighs() {
    let stone = InventoryItem::new_with_weight("stone".to_string(), 4, 3.0);
    assert_eq!(stone.total_weight(), 12.0);
}

/// And drying a pack of meat makes the pack lighter, which is the point.
#[test]
fn drying_what_is_in_the_pack_lightens_the_pack() {
    let mut simulation = one_person();
    let agent = &mut simulation.population.agents[0];

    agent.inventory.add_item(a_meal(
        ItemType::Meat,
        "meatstrips",
        10,
        2.0,
        PreparationState::Raw,
    ));    let laden = agent.inventory.current_weight();

    if let Some(item) = agent.inventory.get_item_mut("meatstrips") {
        if let Some(food) = item.food_data.as_mut() {
            food.preparation = PreparationState::Dried;
        }
    }
    assert!(
        agent.inventory.current_weight() < laden,
        "{} against {laden}",
        agent.inventory.current_weight()
    );
}

// --------------------------------------------------------------------------
// What will not fit
// --------------------------------------------------------------------------

/// What will not go in the pack stays where it fell, rather than ceasing to
/// exist. This is the whole of it.
#[test]
fn what_will_not_fit_stays_where_it_fell() {
    let mut simulation = one_person();
    let here = Position::new(25, 25);

    // A deer's worth, well past what anybody carries
    let carcass = vec![a_meal(
        ItemType::Meat,
        "meat",
        200,
        2.0,
        PreparationState::Raw,
    )];

    let left = simulation.into_the_pack_or_on_the_ground(0, carcass, here);

    assert!(left > 0, "two hundred joints went into a pack");
    assert!(
        simulation.population.agents[0].how_many_i_have("meat") > 0,
        "he carried what he could"
    );

    let on_the_ground: u32 = simulation
        .world
        .what_is_lying_at(&here)
        .iter()
        .map(|dropped| dropped.item.quantity)
        .sum();

    assert_eq!(
        on_the_ground + simulation.population.agents[0].how_many_i_have("meat"),
        200,
        "every joint is either in the pack or on the grass, and none of it \
         stopped existing"
    );
}

/// And it is counted, because it is exactly as wasted as a joint that rotted.
#[test]
fn what_will_not_fit_is_counted() {
    let mut simulation = one_person();
    let here = Position::new(25, 25);

    assert_eq!(simulation.what_would_not_fit_in_the_pack, 0);

    simulation.into_the_pack_or_on_the_ground(
        0,
        vec![a_meal(ItemType::Meat, "meat", 200, 2.0, PreparationState::Raw)],
        here,
    );

    assert!(simulation.what_would_not_fit_in_the_pack > 0);
}

/// A small kill goes in whole and nothing is left.
#[test]
fn a_small_kill_goes_in_whole() {
    let mut simulation = one_person();
    let here = Position::new(25, 25);

    let left = simulation.into_the_pack_or_on_the_ground(
        0,
        vec![a_meal(ItemType::Meat, "meat", 2, 2.0, PreparationState::Raw)],
        here,
    );

    assert_eq!(left, 0);
    assert!(simulation.world.what_is_lying_at(&here).is_empty());
    assert_eq!(simulation.population.agents[0].how_many_i_have("meat"), 2);
}

/// Somebody with a bag carries more of the same animal home.
#[test]
fn somebody_with_a_bag_carries_more_of_it_home() {
    let carried_home = |bag: bool| {
        let mut simulation = one_person();
        let here = Position::new(25, 25);

        if bag {
            simulation.population.agents[0].inventory.add_item(
                InventoryItem::new_with_weight("leatherbag".to_string(), 1, 0.5),
            );
            // On the back, not merely in the pack. A carrier raises what you
            // can hold once it is taken up, and nowhere else - see
            // `Inventory::effective_max_weight`. Without this the bag was
            // half a kilo of dead weight and the agent carried *less*.
            simulation.population.agents[0].take_up_the_cart();
        }

        simulation.into_the_pack_or_on_the_ground(
            0,
            vec![a_meal(ItemType::Meat, "meat", 200, 2.0, PreparationState::Raw)],
            here,
        );

        simulation.population.agents[0].how_many_i_have("meat")
    };

    assert!(
        carried_home(true) > carried_home(false),
        "{} against {}",
        carried_home(true),
        carried_home(false)
    );
}

// --------------------------------------------------------------------------
// What a bag is
// --------------------------------------------------------------------------

/// A leather bag holds more than a flax basket, and costs an animal and the
/// scraping of a hide.
#[test]
fn a_leather_bag_holds_more_than_a_basket() {
    use crate::agents::transport::TransportType;

    // Asked of the transport table, which owns what a carrier holds. It used
    // to be asked of two constants on `Inventory` that added their capacity a
    // second time on top of this one - see `Inventory::effective_max_weight`.
    assert!(
        TransportType::LargeBackpack.weight_capacity()
            > TransportType::Backpack.weight_capacity(),
        "otherwise nobody would ever kill anything for one"
    );

    let sewing = crate::environment::making::how_to_work("weave", "leather")
        .expect("leather sews into a bag");
    assert_eq!(sewing.makes, "leatherbag");
    assert_eq!(
        sewing.hands,
        crate::agents::SkillType::Crafting,
        "sewing is making; the leatherworking is the scraping, one step back"
    );

    // And what actually gates it is the material: a hide is not leather until
    // somebody has scraped it to rawhide and smoked that soft over a fire
    // (#353).
    let scraping = crate::environment::making::how_to_work("scrape", "hides")
        .expect("a hide scrapes into rawhide");
    assert_eq!(scraping.makes, "rawhide");
    assert_eq!(scraping.hands, crate::agents::SkillType::Leatherworking);
    let tanning = crate::environment::making::how_to_work("fire", "rawhide")
        .expect("rawhide tans into leather");
    assert_eq!(tanning.makes, "leather");
    assert_eq!(tanning.hands, crate::agents::SkillType::Leatherworking);
}

/// And both of them actually raise what a person can carry.
#[test]
fn a_bag_raises_what_a_person_can_carry() {
    // Built here rather than taken from `one_person`, whose founder arrives
    // with a stone-age start that already includes a basket - so "bare" was
    // forty-two and the test was comparing a basket with a basket.
    let mut agent = crate::agents::Agent::new(crate::agents::AgentConfig::default());
    agent.state.now_this_many_years_old(30);
    let agent = &mut agent;

    let bare = agent.inventory.effective_max_weight();

    // A basket in the pack does nothing until it is on the back. It used to
    // raise capacity the moment it entered the inventory *and* again when
    // `take_up_the_cart` equipped it, which is where the double count came
    // from - see `Inventory::effective_max_weight`. Taking it up is a thing
    // that happens, and it happens every turn.
    agent
        .inventory
        .add_item(InventoryItem::new_with_weight("basket".to_string(), 1, 0.5));
    let carried_but_not_taken_up = agent.inventory.effective_max_weight();
    assert_eq!(
        carried_but_not_taken_up, bare,
        "a basket you have not put on your back is a thing you are carrying"
    );

    agent.take_up_the_cart();
    let with_a_basket = agent.inventory.effective_max_weight();

    agent.inventory.add_item(InventoryItem::new_with_weight(
        "leatherbag".to_string(),
        1,
        0.5,
    ));
    agent.take_up_the_cart();
    let with_both = agent.inventory.effective_max_weight();

    assert!(with_a_basket > bare, "{with_a_basket} against {bare}");
    assert!(
        with_both > with_a_basket,
        "a leather bag beats a basket, so it is what gets taken up: \
         {with_both} against {with_a_basket}"
    );
}

// --------------------------------------------------------------------------
// In the running world
// --------------------------------------------------------------------------

/// A hunter who kills something too big to carry leaves the rest of it in the
/// field, and it is there afterwards.
#[test]
fn a_kill_too_big_to_carry_leaves_meat_in_the_field() {
    let mut simulation = one_person();
    let here = Position::new(25, 25);

    // Fill the pack first, so nothing at all will go in
    {
        let agent = &mut simulation.population.agents[0];
        let full = agent.inventory.effective_max_weight();
        agent
            .inventory
            .add_item(InventoryItem::new_with_weight("stone".to_string(), 1, full));    }

    simulation.into_the_pack_or_on_the_ground(
        0,
        vec![a_meal(ItemType::Meat, "meat", 12, 2.0, PreparationState::Raw)],
        here,
    );

    let on_the_ground: u32 = simulation
        .world
        .what_is_lying_at(&here)
        .iter()
        .map(|dropped| dropped.item.quantity)
        .sum();

    assert_eq!(on_the_ground, 12, "he could not take a single joint of it");
}


/// A basket is worth what a basket is worth, once.
///
/// `take_up_the_cart` puts a basket on the back as `TransportType::Backpack`
/// and `total_additional_capacity` adds that to `max_weight`;
/// `effective_max_weight` then counted the same basket a second time off the
/// inventory. Thirty as a thing on your back and twenty as a thing in your
/// pack: fifty from one basket. See ISSUES #116.
#[test]
fn a_basket_is_counted_once() {
    use crate::agents::transport::TransportType;
    use crate::agents::{Agent, AgentConfig};

    let mut agent = Agent::new(AgentConfig::default());
    agent.state.now_this_many_years_old(30);
    let bare = agent.inventory.max_weight;

    agent
        .inventory
        .add_item(InventoryItem::new_with_weight("basket".to_string(), 1, 0.5));
    agent.take_up_the_cart();

    assert_eq!(
        agent.inventory.max_weight,
        bare + TransportType::Backpack.weight_capacity(),
        "a basket adds exactly what the transport table says it adds"
    );

    // And the two answers to "how much can this person hold" are one answer.
    assert_eq!(
        agent.inventory.effective_max_weight(),
        agent.inventory.max_weight,
        "`add_item` gates on the first and every report reads the second; \
         while they differed, agents loaded against the loose figure and were \
         measured against the tight one, and walked at half speed for it"
    );
}

/// Nobody is over their own limit the moment they take up a carrier.
///
/// The double count let an agent fill to a hundred and twenty-five per cent of
/// its stated capacity, and `movement_speed_at_turn` reads
/// `weight_percentage` straight off that - so a settlement that could never
/// get under its own limit walked slowly for the whole of every run.
#[test]
fn a_full_pack_is_full_by_the_same_figure_that_fills_it() {
    use crate::agents::{Agent, AgentConfig};

    let mut agent = Agent::new(AgentConfig::default());
    agent.state.now_this_many_years_old(30);
    agent
        .inventory
        .add_item(InventoryItem::new_with_weight("basket".to_string(), 1, 0.5));
    agent.take_up_the_cart();

    // Fill it right up through the door everything else uses.
    for _ in 0..500 {
        agent
            .inventory
            .add_item(InventoryItem::new_with_weight("stone".to_string(), 1, 1.0));
    }

    assert!(
        agent.inventory.weight_percentage() <= 1.0,
        "filled through `add_item`, a pack cannot end up over its own limit: {:.0}%",
        100.0 * agent.inventory.weight_percentage()
    );
    assert!(!agent.inventory.is_overweight());
}


/// An armful offered to a pack with room for half of it leaves half behind,
/// not all of it.
///
/// `Inventory::add_item` is all or nothing, which is right for a tool and
/// wrong for twenty berries. Butchering had worked this out and computed what
/// fits; the two paths that bring food home called `add_item` bare, so a man
/// with room for ten offered fourteen took none. See ISSUES #118.
#[test]
fn what_fits_goes_in_and_the_rest_is_left() {
    let mut simulation = one_person();
    let here = Position::new(25, 25);

    // Fill the pack to within four items of its limit.
    let agent = &mut simulation.population.agents[0];
    agent.take_up_the_cart();
    let room = agent.inventory.weight_capacity_remaining();
    let leave_room_for = 4.0 * 0.5;
    let ballast = ((room - leave_room_for) / 1.0).floor() as u32;
    agent
        .inventory
        .add_item(InventoryItem::new_with_weight("stone".to_string(), ballast, 1.0));

    let spare = simulation.population.agents[0]
        .inventory
        .weight_capacity_remaining();
    assert!(
        (3.0..=5.0).contains(&(spare / 0.5)),
        "the fixture wants about four items of room, got {:.1}",
        spare / 0.5
    );

    // Now offer ten.
    let left = simulation.into_the_pack_or_on_the_ground(
        0,
        vec![a_meal(ItemType::Food, "food", 10, 0.5, PreparationState::Raw)],
        here,
    );

    let carried = simulation.population.agents[0].how_many_i_have("food");
    assert!(
        carried > 0,
        "a pack with room for four should take four, not refuse the lot"
    );
    assert_eq!(
        carried + left,
        10,
        "and what did not go in is left where it fell, not lost"
    );
}

// --------------------------------------------------------------------------
// Making room for the hides (#446)
// --------------------------------------------------------------------------

/// A pack packed to the brim with firewood: `pieces` of a kilo each, and
/// less than a kilo of room left over.
fn a_pack_full_of_wood(simulation: &mut Simulation) -> u32 {
    let room = simulation.population.agents[0]
        .inventory
        .weight_capacity_remaining();
    let pieces = room.floor() as u32;
    assert!(
        simulation.population.agents[0]
            .inventory
            .add_item(InventoryItem::new_with_weight("wood".to_string(), pieces, 1.0)),
        "the fixture's wood went in"
    );
    pieces
}

fn hides(how_many: u32) -> InventoryItem {
    InventoryItem::new_with_weight("hides".to_string(), how_many, 2.0)
}

fn lying_here(simulation: &Simulation, here: &Position, called: &str) -> u32 {
    simulation
        .world
        .what_is_lying_at(here)
        .iter()
        .filter(|left| left.item.item_id == called)
        .map(|left| left.item.quantity)
        .sum()
}

/// A hunter whose pack is full of wood puts wood down to carry the hides,
/// and the wood stays where the beast fell rather than ceasing to exist.
#[test]
fn a_hunter_puts_down_wood_to_carry_the_hides() {
    let mut simulation = one_person();
    let here = Position::new(25, 25);
    let wood = a_pack_full_of_wood(&mut simulation);
    assert!(wood >= 6, "the fixture wants a pack that holds some wood");

    let left = simulation.into_the_pack_or_on_the_ground(0, vec![hides(3)], here);

    let agent = &simulation.population.agents[0];
    assert_eq!(left, 0, "no hide was left behind");
    assert_eq!(agent.how_many_i_have("hides"), 3);
    assert_eq!(
        agent.how_many_i_have("wood") + lying_here(&simulation, &here, "wood"),
        wood,
        "every piece of wood is in the pack or on the grass"
    );
    assert!(lying_here(&simulation, &here, "wood") > 0);
    assert_eq!(
        simulation.wood_put_down_for_hides,
        lying_here(&simulation, &here, "wood") as u64
    );
}

/// No more wood than the hides need: six kilos of hide is at most six
/// pieces, and fewer if the pack had a little room already.
#[test]
fn only_as_much_wood_as_the_hides_need_is_put_down() {
    let mut simulation = one_person();
    let here = Position::new(25, 25);
    let room_before = {
        a_pack_full_of_wood(&mut simulation);
        simulation.population.agents[0]
            .inventory
            .weight_capacity_remaining()
    };

    simulation.into_the_pack_or_on_the_ground(0, vec![hides(3)], here);

    let put_down = lying_here(&simulation, &here, "wood");
    assert_eq!(put_down, (6.0 - room_before).ceil() as u32);
    assert!(
        simulation.population.agents[0]
            .inventory
            .weight_capacity_remaining()
            < 1.0,
        "one piece fewer would not have carried them"
    );
}

/// Wood that would not buy even one hide is kept.
#[test]
fn wood_that_will_not_make_room_for_a_hide_is_kept() {
    let mut simulation = one_person();
    let here = Position::new(25, 25);

    let room = simulation.population.agents[0]
        .inventory
        .weight_capacity_remaining();
    // Fill it with stone, then a single half-kilo stick on top
    let stone = ((room - 0.5) / 1.0).floor() as u32;
    simulation.population.agents[0]
        .inventory
        .add_item(InventoryItem::new_with_weight("stone".to_string(), stone, 1.0));
    simulation.population.agents[0]
        .inventory
        .add_item(InventoryItem::new_with_weight("wood".to_string(), 1, 0.5));
    let spare = simulation.population.agents[0]
        .inventory
        .weight_capacity_remaining();
    assert!(spare + 0.5 < 2.0, "the fixture leaves no room for a hide even with the stick put down");

    let left = simulation.into_the_pack_or_on_the_ground(0, vec![hides(1)], here);

    assert_eq!(left, 1);
    assert_eq!(simulation.population.agents[0].how_many_i_have("wood"), 1);
    assert_eq!(lying_here(&simulation, &here, "wood"), 0);
    assert_eq!(simulation.wood_put_down_for_hides, 0);
}

/// Wood is put down for hides and nothing else: the meat off the same beast
/// is left as it always was.
#[test]
fn wood_is_not_put_down_for_meat() {
    let mut simulation = one_person();
    let here = Position::new(25, 25);
    let wood = a_pack_full_of_wood(&mut simulation);

    let left = simulation.into_the_pack_or_on_the_ground(
        0,
        vec![a_meal(ItemType::Meat, "meat", 5, 2.0, PreparationState::Raw)],
        here,
    );

    assert_eq!(left, 5);
    assert_eq!(simulation.population.agents[0].how_many_i_have("wood"), wood);
    assert_eq!(lying_here(&simulation, &here, "wood"), 0);
}

/// When all the wood would carry only some of the hides, the hunter carries
/// those and leaves the rest, and puts down all the wood to do it.
#[test]
fn not_enough_wood_carries_what_it_can() {
    let mut simulation = one_person();
    let here = Position::new(25, 25);

    let room = simulation.population.agents[0]
        .inventory
        .weight_capacity_remaining();
    let stone = (room - 4.0).floor() as u32;
    simulation.population.agents[0]
        .inventory
        .add_item(InventoryItem::new_with_weight("stone".to_string(), stone, 1.0));
    simulation.population.agents[0]
        .inventory
        .add_item(InventoryItem::new_with_weight("wood".to_string(), 4, 1.0));
    let spare = simulation.population.agents[0]
        .inventory
        .weight_capacity_remaining();
    let can_carry = ((spare + 4.0) / 2.0).floor() as u32;
    assert!(can_carry < 10);

    let left = simulation.into_the_pack_or_on_the_ground(0, vec![hides(10)], here);

    let agent = &simulation.population.agents[0];
    assert_eq!(agent.how_many_i_have("hides"), can_carry);
    assert_eq!(left, 10 - can_carry);
    assert_eq!(agent.how_many_i_have("stone"), stone, "only wood is put down");
    assert_eq!(
        agent.how_many_i_have("wood") + lying_here(&simulation, &here, "wood"),
        4
    );
}
