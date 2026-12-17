// src/analytics/tests/gift_tests.rs
//! A gift is the thing that was offered.
//!
//! The gift named the first thing in the pack, mapped the name onto wood,
//! stone, iron, food or bread, took anything else for wood, and then took
//! *wood* out of the pack: a basket offered was wood given, or, with no wood
//! about them, nothing. And whether it went into the other pack was thrown
//! away, so a gift to somebody with no room for it stopped existing (#462).

use crate::agents::{AgentConfig, InventoryItem, Population};
use crate::analytics::Simulation;
use crate::world::{World, WorldConfig};

/// Two people side by side who love each other, the first carrying two
/// baskets and nothing else, the second carrying nothing, with a pack that
/// takes `room`.
fn two_close_with_baskets(room: f32) -> Simulation {
    let mut world = World::new(WorldConfig::default());
    world.animals.get_all_mut().clear();
    let mut population = Population::new();
    population.spawn_agent(AgentConfig::default());
    population.spawn_agent(AgentConfig::default());
    let mut simulation = Simulation::new(world, population);
    simulation.population.agents[0].state.position = (30, 30, 0);
    simulation.population.agents[1].state.position = (31, 30, 0);
    let them = simulation.population.agents[1].id;

    let giver = &mut simulation.population.agents[0];
    giver.inventory.get_all_items_mut().clear();
    giver.inventory.max_weight = 500.0;
    assert!(giver.inventory.add_item(InventoryItem::new_with_weight("basket".to_string(), 2, 1.0)));
    let bond = giver.relationships.get_or_create_relationship(them, 10);
    bond.affinity = 1.0;
    bond.bond_strength = 0.9;

    let taker = &mut simulation.population.agents[1];
    taker.inventory.get_all_items_mut().clear();
    taker.inventory.max_weight = room;
    simulation
}

/// Keep company until a gift is tried, and say how it went.
fn until_a_gift_is_tried(simulation: &mut Simulation) -> String {
    let them = simulation.population.agents[1].id;
    let mut rng = crate::core::dice::roll();
    for _ in 0..2_000 {
        let result = simulation.socialising(&them, 0, &mut rng, 10);
        let said = result.message.clone().unwrap_or_default();
        if said.starts_with("Gave") || said.contains("give") || said.contains("room") {
            return said;
        }
    }
    panic!("no gift was tried in two thousand sittings");
}

/// The basket offered is the basket given. Fails with the change taken out:
/// the gift went looking for wood.
#[test]
fn a_basket_offered_is_a_basket_given() {
    let mut simulation = two_close_with_baskets(500.0);

    let said = until_a_gift_is_tried(&mut simulation);

    assert!(said.starts_with("Gave 1 basket"), "{said}");
    assert_eq!(simulation.population.agents[0].how_many_i_have("basket"), 1);
    assert_eq!(simulation.population.agents[1].how_many_i_have("basket"), 1);
    assert_eq!(simulation.population.agents[1].how_many_i_have("wood"), 0);
}

/// A gift with no room for it stays with the giver.
#[test]
fn a_gift_with_no_room_for_it_stays_with_the_giver() {
    let mut simulation = two_close_with_baskets(0.5);

    let said = until_a_gift_is_tried(&mut simulation);

    assert_eq!(said, "They had no room for it");
    assert_eq!(simulation.population.agents[0].how_many_i_have("basket"), 2);
    assert_eq!(simulation.population.agents[1].how_many_i_have("basket"), 0);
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
