// src/analytics/tests/settling_tests.rs
//! A camp settles to farm instead of moving on (#468).
//!
//! A field is an investment, like a store: seed and days of work put in for
//! a harvest months off, which pays only a people who will be there to bring
//! it in. A foraging camp moves on when its ground is stripped. A camp that
//! knows how to break ground, and whose crops have paid, may settle where it
//! is instead, and only a settled camp breaks fields.
//!
//! - a camp that knows how to break ground settles instead of moving on, and
//!   one that does not moves on
//! - a camp moves to clearly better farmland rather than settle on poor
//!   ground; somebody who likes new country moves for ground as good
//! - a foraging camp breaks no ground, and a settled one only within a walk
//!   of where it settled
//! - a settled camp sleeps where it settled, however far its people forage
//! - a settled camp stays while its crops pay, and gives the place up when
//!   they fail, unless whoever decides is stubborn
//! - a settlement nobody lives by any more is given up
//! - a camp taken to better ploughland settles there

use crate::agents::{AgentConfig, Population};
use crate::analytics::Simulation;
use crate::environment::Action;
use crate::world::{Position, ResourceNode, ResourceType, Settlement, Terrain, TerrainType, World, WorldConfig};

const HOME: (i32, i32) = (20, 20);
const THE_VALLEY: (i32, i32) = (60, 20);

/// Open ploughland with nothing on it, and a camp of twelve grown people
/// living at home.
fn a_camp_at_home() -> Simulation {
    let mut world = World::new(WorldConfig::default().with_size(100, 100)).all_open_grass();
    world.animals.get_all_mut().clear();
    world.resources.clear();
    world.thorn_hedges.clear();
    let mut population = Population::new();
    for _ in 0..12 {
        population.spawn_agent(AgentConfig::default());
    }
    let mut simulation = Simulation::new(world, population);
    for agent in &mut simulation.population.agents {
        agent.state.now_this_many_years_old(30);
        agent.state.position = (HOME.0, HOME.1, 0);
        agent.hearth = Some(HOME);
        agent.traits = crate::core::traits::TraitSet::new();
    }
    simulation
}

fn put_food(simulation: &mut Simulation, at: (i32, i32), how_much: u32) {
    let mut patch = ResourceNode::new(ResourceType::Food, Position::new(at.0, at.1), how_much.max(1));
    patch.amount = how_much;
    simulation.world.resources.push(patch);
}

/// A handful of berries at home, and a valley of them forty tiles off that
/// the camp knows of: ground stripped, and somewhere better to go.
fn stripped_ground_and_a_valley(simulation: &mut Simulation) {
    put_food(simulation, (HOME.0 + 1, HOME.1), 8);
    put_food(simulation, THE_VALLEY, 400);
    for agent in &mut simulation.population.agents {
        agent
            .exploration_knowledge
            .discover_resource(Position::new(THE_VALLEY.0, THE_VALLEY.1), ResourceType::Food, 0);
    }
}

fn settle_at_home(simulation: &mut Simulation) {
    simulation.world.settlements = vec![Settlement { at: Position::new(HOME.0, HOME.1), since: 0 }];
}

fn heads_for_the_valley(action: Option<Action>) -> bool {
    matches!(action, Some(Action::Move { target }) if (target.0 - THE_VALLEY.0).abs() <= 1 && (target.1 - THE_VALLEY.1).abs() <= 1)
}

/// Stripped ground: a camp that knows how to break ground settles where it
/// is, and one that does not moves on to the valley.
#[test]
fn a_camp_that_can_farm_settles_instead_of_moving_on() {
    let mut simulation = a_camp_at_home();
    stripped_ground_and_a_valley(&mut simulation);
    let at = simulation.population.agents[0].state.position;

    let forager = simulation.population.agents[0].clone();
    assert!(heads_for_the_valley(simulation.moving_on(&forager, at)), "a forager moves on");
    assert_eq!(*simulation.camp_settle_proposed.borrow(), None);

    simulation.population.agents[0].found_out_how_to("do:TillSoil");
    let farmer = simulation.population.agents[0].clone();
    assert_eq!(simulation.moving_on(&farmer, at), None, "somebody who can farm stays");
    assert_eq!(*simulation.camp_settle_proposed.borrow(), Some((farmer.id, HOME)));

    simulation.the_camp_settles(HOME);
    assert_eq!(simulation.world.settlements.len(), 1);
    assert_eq!(simulation.world.camps_settled, 1);
    assert_eq!(simulation.the_settlement_of(&farmer), Some(HOME));
}

/// A camp on poor ground moves to clearly better farmland rather than
/// settle; somebody who likes new country moves for ground as good.
#[test]
fn a_camp_moves_to_better_farmland_rather_than_settle() {
    let mut simulation = a_camp_at_home();
    stripped_ground_and_a_valley(&mut simulation);
    // Rock about home, but for a strip a plough will take
    for x in HOME.0 - 12..=HOME.0 + 12 {
        for y in HOME.1 - 12..=HOME.1 + 12 {
            if (y - HOME.1).abs() > 2 {
                if let Some(tile) = simulation.world.grid.get_tile_mut(&Position::new(x, y)) {
                    tile.terrain = Terrain::new(TerrainType::Mountain);
                }
            }
        }
    }
    simulation.population.agents[0].found_out_how_to("do:TillSoil");
    let at = simulation.population.agents[0].state.position;
    let farmer = simulation.population.agents[0].clone();
    assert!(heads_for_the_valley(simulation.moving_on(&farmer, at)), "the valley is better ploughland");
    assert_eq!(*simulation.camp_settle_proposed.borrow(), None);

    // Ground as good both ways: most settle, an explorer goes
    let mut simulation = a_camp_at_home();
    stripped_ground_and_a_valley(&mut simulation);
    simulation.population.agents[0].found_out_how_to("do:TillSoil");
    simulation.population.agents[0].traits.add_trait(crate::core::traits::Trait::Explorer);
    let explorer = simulation.population.agents[0].clone();
    assert!(heads_for_the_valley(simulation.moving_on(&explorer, at)), "an explorer moves on");
}

/// A foraging camp breaks no ground. A settled one breaks it within a walk
/// of where it settled, and not a pace past it.
#[test]
fn only_a_settled_camp_breaks_ground_and_only_within_a_walk() {
    let mut simulation = a_camp_at_home();
    simulation.population.agents[0].found_out_how_to("do:TillSoil");
    let farmer = simulation.population.agents[0].clone();
    let walk = Simulation::FIELD_WALK_RADIUS as i32;

    assert!(simulation.too_far_out_to_break(&farmer, HOME), "a foraging camp breaks no ground");

    settle_at_home(&mut simulation);
    assert!(!simulation.too_far_out_to_break(&farmer, HOME));
    assert!(!simulation.too_far_out_to_break(&farmer, (HOME.0 + walk, HOME.1)), "a walk out");
    assert!(simulation.too_far_out_to_break(&farmer, (HOME.0 + walk + 1, HOME.1)), "a pace past");
}

/// A settled camp sleeps where it settled, however far its people are
/// foraging; a foraging camp drifts to them.
#[test]
fn a_settled_camp_sleeps_where_it_settled() {
    let mut simulation = a_camp_at_home();
    for agent in &mut simulation.population.agents {
        agent.state.position = (HOME.0 + 15, HOME.1, 0);
    }
    assert_eq!(simulation.where_this_one_sleeps(0), Some((HOME.0 + 15, HOME.1)), "a foraging camp drifts");

    settle_at_home(&mut simulation);
    assert_eq!(simulation.where_this_one_sleeps(0), Some(HOME), "a settled camp does not");
}

/// A settled camp on stripped ground stays while its crops pay. When they
/// have failed it moves on, unless whoever would decide is stubborn.
#[test]
fn a_settled_camp_stays_while_its_crops_pay() {
    let mut simulation = a_camp_at_home();
    stripped_ground_and_a_valley(&mut simulation);
    settle_at_home(&mut simulation);
    let at = simulation.population.agents[0].state.position;

    simulation.population.agents[0].crops_lately = vec![true, true, false, true];
    let paying = simulation.population.agents[0].clone();
    assert_eq!(simulation.moving_on(&paying, at), None, "crops that pay hold the camp");

    simulation.population.agents[0].crops_lately = vec![false, false, false, true];
    let failing = simulation.population.agents[0].clone();
    assert!(heads_for_the_valley(simulation.moving_on(&failing, at)), "failing crops do not");

    simulation.population.agents[0].traits.add_trait(crate::core::traits::Trait::Stubborn);
    let stubborn = simulation.population.agents[0].clone();
    assert_eq!(simulation.moving_on(&stubborn, at), None, "the stubborn hold on");
}

/// A settlement nobody lives by any more is given up.
#[test]
fn an_empty_settlement_is_given_up() {
    let mut simulation = a_camp_at_home();
    settle_at_home(&mut simulation);
    simulation.give_up_empty_settlements();
    assert_eq!(simulation.world.settlements.len(), 1, "people live there");

    for agent in &mut simulation.population.agents {
        agent.hearth = Some((HOME.0 + 50, HOME.1));
    }
    simulation.give_up_empty_settlements();
    assert!(simulation.world.settlements.is_empty());
    assert_eq!(simulation.world.settlements_given_up, 1);
}

/// A farmer who takes the camp to better ploughland means to farm it: the
/// camp settles there, and the place it left is given up.
#[test]
fn a_camp_taken_to_ploughland_settles_there() {
    let mut simulation = a_camp_at_home();
    settle_at_home(&mut simulation);
    let decider = simulation.population.agents[0].id;
    simulation.the_camp_moves(crate::analytics::wanting::camp::CampMove {
        who: decider,
        to: (HOME.0 + 50, HOME.1),
        feeds: None,
        why: "ploughland",
    });
    assert_eq!(
        simulation.world.settlements.iter().map(|settled| (settled.at.x, settled.at.y)).collect::<Vec<_>>(),
        vec![(HOME.0 + 50, HOME.1)]
    );
    assert_eq!(simulation.world.settlements_given_up, 1);
}
