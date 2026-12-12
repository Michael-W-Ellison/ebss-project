// src/analytics/tests/not_food_tests.rs
//! Nobody eats a fishing rod.
//!
//! Curiosity tries eating each thing carried, and the eat never read the name
//! it was handed: a try at eating a fishing rod ate the food in the pack, or
//! foraged off the nearest bush, and came back "Ate fishingrod and restored
//! 45.0 energy" (#460).

use crate::agents::{AgentConfig, InventoryItem, Population};
use crate::analytics::Simulation;
use crate::core::DriveType;
use crate::environment::Action;
use crate::world::nutrition::FoodDatabase;
use crate::world::{ItemType, Position, ResourceNode, ResourceType, World, WorldConfig};

/// One hungry person on a berry bush, carrying a fishing rod and three
/// handfuls of food.
fn hungry_with_a_rod_and_food() -> Simulation {
    let mut world = World::new(WorldConfig::default());
    world.animals.get_all_mut().clear();
    world.resources.clear();
    let mut population = Population::new();
    population.spawn_agent(AgentConfig::default());
    let mut simulation = Simulation::new(world, population);
    simulation.population.agents[0].state.position = (25, 25, 0);
    simulation
        .world
        .resources
        .push(ResourceNode::new(ResourceType::Food, Position::new(25, 25), 100));

    let agent = &mut simulation.population.agents[0];
    agent.inventory.get_all_items_mut().clear();
    agent.inventory.max_weight = 500.0;
    agent.inventory.add_item(InventoryItem::new("fishingrod".to_string(), 1));
    let mut food = InventoryItem::new_with_weight("food".to_string(), 3, 0.5);
    food.food_data = FoodDatabase::new().create_food_data(&ItemType::Food, 0);
    agent.inventory.add_item(food);
    if let Some(hunger) = agent.drives.get_mut(DriveType::Hunger) {
        hunger.value = 0.95;
    }
    assert!(agent.state.physiology.room_for_another_mouthful());
    simulation
}

/// Asked to eat the fishing rod, they eat nothing: not the rod, not the food
/// they carry, not the bush.
#[test]
fn nobody_eats_a_fishing_rod() {
    let mut simulation = hungry_with_a_rod_and_food();
    let before = simulation.population.agents[0].state.physiology.in_the_stomach();

    let result = simulation.execute_action(&Action::Eat { food_type: "fishingrod".to_string() }, 0);

    let agent = &simulation.population.agents[0];
    assert!(!result.success, "{:?}", result.message);
    assert_eq!(agent.state.physiology.in_the_stomach(), before);
    assert_eq!(agent.how_many_i_have("fishingrod"), 1);
    assert_eq!(agent.how_many_i_have("food"), 3);
    assert_eq!(simulation.world.resources[0].amount, 100, "the bush is not touched");
}

/// Asked to eat the food they carry, they eat it.
#[test]
fn asked_to_eat_the_food_they_carry_they_eat_it() {
    let mut simulation = hungry_with_a_rod_and_food();
    let before = simulation.population.agents[0].state.physiology.in_the_stomach();

    let result = simulation.execute_action(&Action::Eat { food_type: "food".to_string() }, 0);

    let agent = &simulation.population.agents[0];
    assert!(result.success, "{:?}", result.message);
    assert!(agent.state.physiology.in_the_stomach() > before);
    assert!(agent.how_many_i_have("food") < 3);
}

/// And a meal not naming anything goes on as before.
#[test]
fn a_meal_of_whatever_is_carried_is_eaten() {
    let mut simulation = hungry_with_a_rod_and_food();
    let result = simulation.execute_action(&Action::Eat { food_type: "generic".to_string() }, 0);
    assert!(result.success, "{:?}", result.message);
    assert_eq!(simulation.population.agents[0].how_many_i_have("fishingrod"), 1);
}
