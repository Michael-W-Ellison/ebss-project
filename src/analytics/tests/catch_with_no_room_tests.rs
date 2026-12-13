// src/analytics/tests/catch_with_no_room_tests.rs
//! A hungry person with a full pack goes for food, not to a snare whose catch
//! would not go in.
//!
//! A catch at your feet sat at the head of the hunger chain. With the pack
//! full of kit and nothing in it worth less than food, the check was refused
//! ("No room in the pack for the catch"), the rabbit went back in the snare,
//! and hunger never got as far as the bush they stood on. Two people wasting
//! on a fifth of their reserve were refused at their snares 178 and 213 times
//! in their last three weeks, and starved (#461).

use crate::agents::{AgentConfig, InventoryItem, Population};
use crate::analytics::Simulation;
use crate::core::DriveType;
use crate::environment::Action;
use crate::world::{Position, ResourceNode, ResourceType, World, WorldConfig};

/// One hungry person standing on a berry bush and on their own snare, which
/// holds a catch. Their pack holds one hand axe, weighing `axe` against a
/// pack that takes ten.
fn hungry_by_a_full_snare(axe: f32) -> Simulation {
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
    simulation.world.snares.push(crate::environment::small_life::Snare {
        at: (25, 25),
        set_by: simulation.population.agents[0].id,
        set_at: 0,
        caught_at: Some(1),
    });

    let agent = &mut simulation.population.agents[0];
    agent.inventory.get_all_items_mut().clear();
    agent.inventory.max_weight = 10.0;
    assert!(agent.inventory.add_item(InventoryItem::new_with_weight("handaxe".to_string(), 1, axe)));
    if let Some(hunger) = agent.drives.get_mut(DriveType::Hunger) {
        hunger.value = 0.95;
    }
    agent.recent_percepts.clear();
    assert!(agent.state.physiology.room_for_another_mouthful());
    simulation
}

/// With the axe filling the pack, the catch would not go in, and they go for
/// the berries instead. Fails with the change taken out: they are sent to
/// the snare.
#[test]
fn a_hungry_person_with_no_room_for_the_catch_goes_for_food() {
    let simulation = hungry_by_a_full_snare(10.0);
    let agent = simulation.population.agents[0].clone();
    assert!(!Simulation::would_a_catch_go_in(&agent));

    let (action, _) = simulation.generate_non_emotional_action(&agent, agent.state.position);

    assert!(
        matches!(&action, Action::Eat { .. })
            || matches!(&action, Action::Gather { resource_type } if resource_type == "food"),
        "they should go for the berries, and did {action:?}"
    );
}

/// And what they were sent to do, they can: the bush feeds them.
#[test]
fn and_the_bush_feeds_them() {
    let mut simulation = hungry_by_a_full_snare(10.0);
    let agent = simulation.population.agents[0].clone();
    let before = agent.state.physiology.in_the_stomach();

    let (action, _) = simulation.generate_non_emotional_action(&agent, agent.state.position);
    let result = simulation.execute_action(&action, 0);

    assert!(result.success, "{action:?}: {:?}", result.message);
    assert!(simulation.population.agents[0].state.physiology.in_the_stomach() > before);
    assert!(simulation.world.snares[0].is_holding_something(), "the catch waits");
}

/// With room for it, the catch at their feet still comes first.
#[test]
fn a_hungry_person_with_room_takes_the_catch() {
    let simulation = hungry_by_a_full_snare(1.0);
    let agent = simulation.population.agents[0].clone();
    assert!(Simulation::would_a_catch_go_in(&agent));

    let (action, _) = simulation.generate_non_emotional_action(&agent, agent.state.position);

    assert!(matches!(action, Action::CheckSnares), "they should take the catch, and did {action:?}");
}

/// A pack with every kind of thing it can hold takes no meat, however light,
/// unless meat is one of them.
#[test]
fn a_pack_full_of_kinds_takes_meat_only_where_meat_is() {
    let simulation = hungry_by_a_full_snare(1.0);
    let mut agent = simulation.population.agents[0].clone();
    agent.inventory.max_weight = 500.0;
    let mut n = 0;
    while agent.inventory.get_all_items().len() < agent.inventory.max_slots {
        assert!(agent.inventory.add_item(InventoryItem::new_with_weight(format!("handaxe{n}"), 1, 0.1)));
        n += 1;
    }
    assert!(!Simulation::would_a_catch_go_in(&agent));

    agent.inventory.get_all_items_mut().remove("handaxe0");
    assert!(agent.inventory.add_item(InventoryItem::new_with_weight("meat".to_string(), 1, 1.2)));
    assert!(Simulation::would_a_catch_go_in(&agent));
}
