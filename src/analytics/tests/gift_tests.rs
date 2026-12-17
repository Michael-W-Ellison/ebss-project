// src/analytics/tests/gift_tests.rs
//! A gift is the thing that was offered, and it is something worth giving.
//!
//! The gift named the first thing in the pack, mapped the name onto wood,
//! stone, iron, food or bread, took anything else for wood, and then took
//! *wood* out of the pack: a basket offered was wood given, or, with no wood
//! about them, nothing. And whether it went into the other pack was thrown
//! away, so a gift to somebody with no room for it stopped existing (#462).
//!
//! And what was offered was the first thing in the pack by name that there
//! were two of: clay and baskets as often as food, and a pot for somebody
//! hungry. A gift is what a person would hand the other over anything else
//! - the same answer as `giving_to` (#463).

use crate::agents::{AgentConfig, InventoryItem, Population};
use crate::analytics::Simulation;
use crate::core::DriveType;
use crate::world::{World, WorldConfig};

/// Two people side by side who love each other. The first carries `mine`,
/// the second nothing, with a pack that takes `room`.
fn two_close(mine: &[(&str, u32)], room: f32) -> Simulation {
    let mut world = World::new(WorldConfig::default());
    world.animals.get_all_mut().clear();
    let mut population = Population::new();
    population.spawn_agent(AgentConfig::default());
    population.spawn_agent(AgentConfig::default());
    let mut simulation = Simulation::new(world, population);
    simulation.population.agents[0].state.position = (30, 30, 0);
    simulation.population.agents[1].state.position = (31, 30, 0);
    let them = simulation.population.agents[1].id;

    let food_data = simulation
        .food_database
        .create_food_data(&crate::world::ItemType::Food, 0);
    let giver = &mut simulation.population.agents[0];
    giver.inventory.get_all_items_mut().clear();
    giver.inventory.max_weight = 500.0;
    for (what, how_many) in mine {
        let mut item = if *what == "food" {
            let mut food = InventoryItem::new_with_weight("food".to_string(), *how_many, 0.5);
            food.food_data = food_data.clone();
            food
        } else {
            InventoryItem::new_with_weight(what.to_string(), *how_many, 1.0)
        };
        item.quantity = *how_many;
        assert!(giver.inventory.add_item(item));
    }
    let bond = giver.relationships.get_or_create_relationship(them, 10);
    bond.affinity = 1.0;
    bond.bond_strength = 0.9;

    let taker = &mut simulation.population.agents[1];
    taker.inventory.get_all_items_mut().clear();
    taker.inventory.max_weight = room;
    simulation
}

/// What a sitting said, if it was a gift: "Gave" and a number of things,
/// and not "Gave a compliment".
fn a_gift(said: &str) -> bool {
    said.strip_prefix("Gave ").is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        || said.contains("give")
        || said.contains("room")
}

/// Keep company until a gift is tried, and say how it went.
fn until_a_gift_is_tried(simulation: &mut Simulation) -> String {
    let them = simulation.population.agents[1].id;
    let mut rng = crate::core::dice::roll();
    for _ in 0..2_000 {
        let result = simulation.socialising(&them, 0, &mut rng, 10);
        let said = result.message.clone().unwrap_or_default();
        if a_gift(&said) {
            return said;
        }
    }
    panic!("no gift was tried in two thousand sittings");
}

/// What a person has plenty of and the other has none of is what goes, and
/// half of what they can spare of it. Fails with the old choice: the first
/// thing by name that there were two of was a basket.
#[test]
fn a_lover_gives_what_they_have_plenty_of() {
    let mut simulation = two_close(&[("basket", 3), ("stone", 10)], 500.0);

    let said = until_a_gift_is_tried(&mut simulation);

    assert!(said.starts_with("Gave 2 stone"), "{said}");
    assert_eq!(simulation.population.agents[0].how_many_i_have("basket"), 3);
    assert_eq!(simulation.population.agents[0].how_many_i_have("stone"), 8);
    assert_eq!(simulation.population.agents[1].how_many_i_have("stone"), 2);
    assert_eq!(simulation.population.agents[1].how_many_i_have("wood"), 0);
}

/// Somebody hungry with nothing to eat is given food, not a basket. Fails
/// with the old choice.
#[test]
fn a_hungry_loved_one_with_nothing_to_eat_is_given_food() {
    let mut simulation = two_close(&[("basket", 3), ("food", 40)], 500.0);
    if let Some(hunger) = simulation.population.agents[1].drives.get_mut(DriveType::Hunger) {
        hunger.value = 1.0;
    }

    let said = until_a_gift_is_tried(&mut simulation);

    assert!(said.starts_with("Gave") && said.contains(" food "), "{said}");
    assert_eq!(simulation.population.agents[0].how_many_i_have("basket"), 3);
    assert!(simulation.population.agents[1].how_many_meals_i_have() > 0);
    assert!(
        simulation.population.agents[0].how_many_meals_i_have()
            >= Simulation::what_a_day_of_food_is(),
        "the giver was left short"
    );
}

/// Nothing spare, nothing given: two baskets are what a person carries, not
/// a surplus. Fails with the old choice, which gave one of the two.
#[test]
fn nobody_gives_away_what_they_have_no_more_of_than_they_need() {
    let mut simulation = two_close(&[("basket", 2)], 500.0);
    let them = simulation.population.agents[1].id;
    let mut rng = crate::core::dice::roll();

    for _ in 0..2_000 {
        let result = simulation.socialising(&them, 0, &mut rng, 10);
        let said = result.message.clone().unwrap_or_default();
        assert!(!a_gift(&said), "{said}");
    }
    assert_eq!(simulation.population.agents[0].how_many_i_have("basket"), 2);
    assert_eq!(simulation.population.agents[1].how_many_i_have("basket"), 0);
}

/// A gift with no room for it stays with the giver.
#[test]
fn a_gift_with_no_room_for_it_stays_with_the_giver() {
    let mut simulation = two_close(&[("stone", 10)], 0.5);

    let said = until_a_gift_is_tried(&mut simulation);

    assert_eq!(said, "They had no room for it");
    assert_eq!(simulation.population.agents[0].how_many_i_have("stone"), 10);
    assert_eq!(simulation.population.agents[1].how_many_i_have("stone"), 0);
}

/// A gift is priced as its kind where its name has one, and as an ordinary
/// thing where it has not.
#[test]
fn a_gift_is_priced_by_what_it_is() {
    use crate::agents::{calculate_gift_value, what_a_gift_is_worth};
    use crate::world::ItemType;
    assert_eq!(what_a_gift_is_worth("wood", 10), calculate_gift_value(&ItemType::Wood, 10));
    assert_eq!(what_a_gift_is_worth("basket", 1), 2.0);
}
