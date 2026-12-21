// src/analytics/tests/settling_tests.rs
//! A household settles to farm instead of moving on (#468), its home goes
//! where it works (#469), and it does not leave field crops for nobody (#471).
//!
//! A field is an investment, like a store: seed and days of work put in for
//! a harvest months off, which pays only a household that will be there to
//! bring it in. A foraging camp moves on when its ground is stripped. A
//! household that knows how to break ground, and whose camp's crops have
//! paid, may stay and farm instead, and only a settled household breaks
//! fields. Its home goes where the walk to the fields it works most is
//! least, and farmers spread out as land runs short.
//!
//! - a household that can farm settles instead of moving on, and one that
//!   cannot moves on
//! - a camp moves to clearly better farmland rather than settle on poor
//!   ground; somebody who likes new country moves for ground as good
//! - a household that would settle stays and farms when the camp moves on
//!   without it
//! - a foraging household breaks no ground, and a settled one only within a
//!   walk of its farmstead
//! - a settled household sleeps at its farmstead, while the foragers about
//!   it drift after their forage
//! - a settled household stays while its camp's crops pay, and goes when
//!   they fail, unless whoever decides is stubborn; going, it gives its
//!   farmstead up
//! - the time a farmer spends on each field is counted, and fades
//! - a household's home goes to the fields it works most; with a house, only
//!   once those fields are more than a walk from it
//! - a household wants a house by its farmstead, not one it left behind
//! - a couple from a farming family goes out to free land, and so does a
//!   household hemmed in by other people's fields
//! - a farmstead passes to the holder's partner or grown child, and is given
//!   up with nobody to hold it or when its holder has gone
//! - a farmer who takes the camp to better ploughland settles there
//! - a home does not follow newer fields, nor go out to free land, if that
//!   would leave a field crop with nobody in reach to bring it in; a crop a
//!   neighbour's farmstead reaches does not hold it, and the lazy leave one

use crate::agents::{AgentConfig, Population};
use crate::analytics::Simulation;
use crate::environment::Action;
use crate::world::{BuildingType, Farmstead, Position, ResourceNode, ResourceType, Terrain, TerrainType, World, WorldConfig};

const HOME: (i32, i32) = (20, 20);
const THE_VALLEY: (i32, i32) = (60, 20);

/// Open ploughland with nothing on it, and a camp of twelve grown people
/// living at home.
fn a_camp_at_home() -> Simulation {
    let mut world = World::new(WorldConfig::default().with_size(100, 100)).all_open_grass();
    world.animals.get_all_mut().clear();
    world.resources.clear();
    world.thorn_hedges.clear();
    world.buildings.clear();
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
        agent.parent_ids.clear();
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

/// The household of `who` settled at `at`.
fn a_farmstead(simulation: &mut Simulation, who: usize, at: (i32, i32)) {
    let whose = simulation.population.agents[who].id;
    simulation.world.farmsteads.push(Farmstead { at: Position::new(at.0, at.1), since: 0, whose });
}

fn the_farmsteads(simulation: &Simulation) -> Vec<(i32, i32)> {
    simulation.world.farmsteads.iter().map(|farmstead| (farmstead.at.x, farmstead.at.y)).collect()
}

/// Ground under the plough at a place.
fn a_field_at(simulation: &mut Simulation, at: (i32, i32)) {
    if let Some(tile) = simulation.world.grid.get_tile_mut(&Position::new(at.0, at.1)) {
        tile.terrain = Terrain::new(TerrainType::Farmland);
    }
}

/// A field at a place with berry bushes on it, bearing.
fn a_crop_at(simulation: &mut Simulation, at: (i32, i32)) {
    a_field_at(simulation, at);
    let mut bushes = ResourceNode::new(ResourceType::Food, Position::new(at.0, at.1), 80);
    bushes.on_a_field = true;
    simulation.world.resources.push(bushes);
}

fn a_couple(simulation: &mut Simulation, one: usize, other: usize) {
    let (a, b) = (simulation.population.agents[one].id, simulation.population.agents[other].id);
    simulation.population.agents[one].pair_with(b, 0);
    simulation.population.agents[other].pair_with(a, 0);
}

fn heads_for_the_valley(action: Option<Action>) -> bool {
    matches!(action, Some(Action::Move { target }) if (target.0 - THE_VALLEY.0).abs() <= 1 && (target.1 - THE_VALLEY.1).abs() <= 1)
}

/// Stripped ground: somebody who knows how to break ground has their
/// household settle where it is, and somebody who does not moves on.
#[test]
fn a_household_that_can_farm_settles_instead_of_moving_on() {
    let mut simulation = a_camp_at_home();
    stripped_ground_and_a_valley(&mut simulation);
    let at = simulation.population.agents[0].state.position;

    let forager = simulation.population.agents[0].clone();
    assert!(heads_for_the_valley(simulation.moving_on(&forager, at)), "a forager moves on");
    assert_eq!(*simulation.farmstead_proposed.borrow(), None);

    simulation.population.agents[0].found_out_how_to("do:TillSoil");
    let farmer = simulation.population.agents[0].clone();
    assert_eq!(simulation.moving_on(&farmer, at), None, "somebody who can farm stays");
    assert_eq!(*simulation.farmstead_proposed.borrow(), Some((farmer.id, HOME, false)));

    simulation.a_farmstead_is_founded(farmer.id, HOME, false);
    assert_eq!(the_farmsteads(&simulation), vec![HOME]);
    assert_eq!(simulation.world.farmsteads_founded, 1);
    assert_eq!(simulation.the_farmstead_of(&farmer), Some(HOME));
    let neighbour = simulation.population.agents[1].clone();
    assert_eq!(simulation.the_farmstead_of(&neighbour), None, "the household settles, not the camp");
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
    assert_eq!(*simulation.farmstead_proposed.borrow(), None);

    // Ground as good both ways: most settle, an explorer goes
    let mut simulation = a_camp_at_home();
    stripped_ground_and_a_valley(&mut simulation);
    simulation.population.agents[0].found_out_how_to("do:TillSoil");
    simulation.population.agents[0].traits.add_trait(crate::core::traits::Trait::Explorer);
    let explorer = simulation.population.agents[0].clone();
    assert!(heads_for_the_valley(simulation.moving_on(&explorer, at)), "an explorer moves on");
}

/// The camp moves on to the valley. A household that would rather farm
/// here stays and settles, partner and all; the rest go.
#[test]
fn a_household_stays_to_farm_when_the_camp_moves_on() {
    let mut simulation = a_camp_at_home();
    simulation.population.agents[1].found_out_how_to("do:TillSoil");
    a_couple(&mut simulation, 1, 2);
    let decider = simulation.population.agents[0].id;
    simulation.the_camp_moves(crate::analytics::wanting::camp::CampMove {
        who: decider,
        to: THE_VALLEY,
        feeds: None,
        why: "better ground",
    });

    let farmer = simulation.population.agents[1].clone();
    assert_eq!(the_farmsteads(&simulation), vec![HOME]);
    assert_eq!(simulation.world.farmsteads.first().map(|farmstead| farmstead.whose), Some(farmer.id));
    assert_eq!(simulation.population.agents[1].hearth, Some(HOME), "the farmer stays");
    assert_eq!(simulation.population.agents[2].hearth, Some(HOME), "and their partner");
    assert_eq!(simulation.population.agents[3].hearth, Some(THE_VALLEY), "the foragers go");

    // And a settled household is not taken along when the camp next moves
    let partner = simulation.population.agents[2].id;
    for agent in &mut simulation.population.agents {
        agent.hearth = Some(HOME);
    }
    simulation.the_camp_moves(crate::analytics::wanting::camp::CampMove {
        who: decider,
        to: THE_VALLEY,
        feeds: None,
        why: "better ground",
    });
    let hearth_of = |id| simulation.population.agents.iter().find(|agent| agent.id == id).and_then(|agent| agent.hearth);
    assert_eq!(hearth_of(farmer.id), Some(HOME));
    assert_eq!(hearth_of(partner), Some(HOME));
}

/// A foraging household breaks no ground. A settled one breaks it within a
/// walk of its farmstead, and not a pace past it.
#[test]
fn only_a_settled_household_breaks_ground_and_only_within_a_walk() {
    let mut simulation = a_camp_at_home();
    simulation.population.agents[0].found_out_how_to("do:TillSoil");
    let farmer = simulation.population.agents[0].clone();
    let walk = Simulation::FIELD_WALK_RADIUS as i32;

    assert!(simulation.too_far_out_to_break(&farmer, HOME), "a foraging household breaks no ground");

    a_farmstead(&mut simulation, 0, HOME);
    assert!(!simulation.too_far_out_to_break(&farmer, HOME));
    assert!(!simulation.too_far_out_to_break(&farmer, (HOME.0 + walk, HOME.1)), "a walk out");
    assert!(simulation.too_far_out_to_break(&farmer, (HOME.0 + walk + 1, HOME.1)), "a pace past");
}

/// A settled household sleeps at its farmstead, however far it is
/// foraging; the foragers of the camp drift after theirs.
#[test]
fn a_settled_household_sleeps_at_its_farmstead() {
    let mut simulation = a_camp_at_home();
    for agent in &mut simulation.population.agents {
        agent.state.position = (HOME.0 + 15, HOME.1, 0);
    }
    assert_eq!(simulation.where_this_one_sleeps(0), Some((HOME.0 + 15, HOME.1)), "a foraging camp drifts");

    a_farmstead(&mut simulation, 0, HOME);
    assert_eq!(simulation.where_this_one_sleeps(0), Some(HOME), "a settled household does not");
    assert_eq!(simulation.where_this_one_sleeps(1), Some((HOME.0 + 15, HOME.1)), "its neighbours still do");

    // Under its own roof, within a walk of the farmstead
    simulation.world.add_building_at(BuildingType::SmallHouse, (HOME.0 + 3, HOME.1, 0));
    let whose = simulation.population.agents[0].id;
    simulation.world.buildings[0].now_belongs_to(crate::world::Belongs::To(whose));
    assert_eq!(simulation.where_this_one_sleeps(0), Some((HOME.0 + 3, HOME.1)));
}

/// A settled household on stripped ground stays while its camp's crops
/// pay. When they have failed it moves on, unless whoever would decide is
/// stubborn.
#[test]
fn a_settled_household_stays_while_its_crops_pay() {
    let mut simulation = a_camp_at_home();
    stripped_ground_and_a_valley(&mut simulation);
    a_farmstead(&mut simulation, 0, HOME);
    let at = simulation.population.agents[0].state.position;

    simulation.population.agents[0].crops_lately = vec![true, true, false, true];
    let paying = simulation.population.agents[0].clone();
    assert_eq!(simulation.moving_on(&paying, at), None, "crops that pay hold the household");

    simulation.population.agents[0].crops_lately = vec![false, false, false, true];
    let failing = simulation.population.agents[0].clone();
    assert!(heads_for_the_valley(simulation.moving_on(&failing, at)), "failing crops do not");

    simulation.population.agents[0].traits.add_trait(crate::core::traits::Trait::Stubborn);
    let stubborn = simulation.population.agents[0].clone();
    assert_eq!(simulation.moving_on(&stubborn, at), None, "the stubborn hold on");
}

/// A settled household that moves the camp on gives its farmstead up, and
/// its partner goes with it.
#[test]
fn a_settled_household_that_moves_on_gives_its_farmstead_up() {
    let mut simulation = a_camp_at_home();
    a_farmstead(&mut simulation, 0, HOME);
    a_couple(&mut simulation, 0, 1);
    let decider = simulation.population.agents[0].id;
    simulation.the_camp_moves(crate::analytics::wanting::camp::CampMove {
        who: decider,
        to: THE_VALLEY,
        feeds: None,
        why: "better ground",
    });
    assert!(simulation.world.farmsteads.is_empty());
    assert_eq!(simulation.world.farmsteads_given_up, 1);
    assert_eq!(simulation.population.agents[1].hearth, Some(THE_VALLEY), "the partner goes too");
}

/// The minutes a farmer spends on each field are counted to it, and fade
/// by about half in a month.
#[test]
fn a_farmers_time_on_each_field_is_counted_and_fades() {
    let mut simulation = a_camp_at_home();
    let day = crate::environment::seasons::TICKS_PER_DAY;
    let agent = &mut simulation.population.agents[0];
    agent.worked_a_field((1, 1), 100.0, 0);
    agent.worked_a_field((1, 1), 20.0, 0);
    agent.worked_a_field((2, 2), 30.0, 0);
    assert_eq!(agent.time_on_fields, vec![((1, 1), 120.0), ((2, 2), 30.0)]);

    agent.worked_a_field((3, 3), 10.0, 35 * day);
    let first = agent.time_on_fields.iter().find(|(at, _)| *at == (1, 1)).map(|(_, minutes)| *minutes).unwrap();
    assert!((55.0..65.0).contains(&first), "a month on, the first field's time is about half: {first}");
}

/// The household's home goes to the middle of the fields it works, by the
/// time it spends on each: here most of it on the fields to the south-east.
#[test]
fn a_households_home_goes_where_it_works() {
    let mut simulation = a_camp_at_home();
    a_farmstead(&mut simulation, 0, HOME);
    let east = (HOME.0 + 10, HOME.1 + 8);
    for field in [east, (east.0 + 1, east.1), (HOME.0 - 5, HOME.1)] {
        a_field_at(&mut simulation, field);
    }
    let agent = &mut simulation.population.agents[0];
    agent.worked_a_field(east, 200.0, 0);
    agent.worked_a_field((east.0 + 1, east.1), 200.0, 0);
    agent.worked_a_field((HOME.0 - 5, HOME.1), 100.0, 0);

    simulation.the_farmsteads_are_kept();
    let [at] = the_farmsteads(&simulation)[..] else { panic!("one farmstead") };
    assert!(Simulation::within(at, east, 2), "the home went to the fields worked most: {at:?}");
    let tile = simulation.world.grid.get_tile(&Position::new(at.0, at.1)).unwrap();
    assert!(!tile.terrain.is_cultivated(), "not on a field");
    assert_eq!(simulation.world.farmsteads_moved, 1);

    // And not again for a few paces
    simulation.the_farmsteads_are_kept();
    assert_eq!(simulation.world.farmsteads_moved, 1);
}

/// With a house by the farmstead, the home stays put while the fields
/// worked most are within a walk of the house, and goes once they are not.
#[test]
fn a_home_with_a_house_moves_only_when_its_fields_are_past_a_walk() {
    let mut simulation = a_camp_at_home();
    a_farmstead(&mut simulation, 0, HOME);
    simulation.world.add_building_at(BuildingType::SmallHouse, (HOME.0, HOME.1, 0));
    let whose = simulation.population.agents[0].id;
    simulation.world.buildings[0].now_belongs_to(crate::world::Belongs::To(whose));

    let near = (HOME.0 + 8, HOME.1);
    a_field_at(&mut simulation, near);
    simulation.population.agents[0].worked_a_field(near, 400.0, 0);
    simulation.the_farmsteads_are_kept();
    assert_eq!(the_farmsteads(&simulation), vec![HOME], "a walk from the house is no reason to move");

    let far = (HOME.0 + 20, HOME.1);
    a_field_at(&mut simulation, far);
    simulation.population.agents[0].worked_a_field(far, 4000.0, 0);
    simulation.the_farmsteads_are_kept();
    let [at] = the_farmsteads(&simulation)[..] else { panic!("one farmstead") };
    assert!(Simulation::within(at, far, 2), "fields past a walk from the house: {at:?}");

    // And there the household wants a house again, the old one being more
    // than a walk off
    let farmer = simulation.population.agents[0].clone();
    assert_eq!(simulation.the_roof_this_one_wants(&farmer), Some(BuildingType::SmallHouse));
}

/// A household with a farmstead wants a house by it; with one finished
/// there, no other roof.
#[test]
fn a_settled_household_wants_a_house_by_its_farmstead() {
    let mut simulation = a_camp_at_home();
    let forager = simulation.population.agents[0].clone();
    assert_eq!(simulation.the_roof_this_one_wants(&forager), Some(BuildingType::SkinTent));

    a_farmstead(&mut simulation, 0, HOME);
    let farmer = simulation.population.agents[0].clone();
    assert_eq!(simulation.the_roof_this_one_wants(&farmer), Some(BuildingType::SmallHouse));

    simulation.world.add_building_at(BuildingType::SmallHouse, (HOME.0 + 2, HOME.1, 0));
    simulation.world.buildings[0].now_belongs_to(crate::world::Belongs::To(farmer.id));
    assert_eq!(simulation.the_roof_this_one_wants(&farmer), None);
}

/// A couple, one of whom grew up on a farmstead, goes out to free land of
/// their own: not within a walk of the family's, and the couple's hearths
/// go with them. Unpaired, the son or daughter works the family's fields.
#[test]
fn a_couple_from_a_farming_family_goes_out_to_free_land() {
    let mut simulation = a_camp_at_home();
    a_farmstead(&mut simulation, 0, HOME);
    let parent = simulation.population.agents[0].id;
    simulation.population.agents[1].parent_ids = vec![parent];
    simulation.population.agents[1].found_out_how_to("do:TillSoil");

    let unpaired = simulation.population.agents[1].clone();
    assert_eq!(simulation.the_farmstead_of(&unpaired), Some(HOME), "the family's fields");
    assert_eq!(simulation.free_land_this_household_would_go_to(&unpaired), None);

    a_couple(&mut simulation, 1, 2);
    let paired = simulation.population.agents[1].clone();
    assert_eq!(simulation.the_farmstead_of(&paired), None, "a couple wants land of its own");
    let there = simulation.free_land_this_household_would_go_to(&paired).expect("free land about");
    assert!(!Simulation::within(there, HOME, Simulation::FIELD_WALK_RADIUS as i32), "{there:?}");
    assert!(Simulation::within(there, HOME, Simulation::THE_REACH_OF_A_CAMP), "still neighbours: {there:?}");
    assert_eq!(
        simulation.free_land_this_household_would_go_to(&paired),
        None,
        "once a day is enough to look"
    );

    simulation.a_farmstead_is_founded(paired.id, there, true);
    let partner = simulation.population.agents[2].clone();
    assert_eq!(simulation.the_farmstead_of(&partner), Some(there));
    assert_eq!(simulation.population.agents[1].hearth, Some(there));
    assert_eq!(simulation.population.agents[2].hearth, Some(there));
    assert_eq!(simulation.world.farmsteads_on_free_land, 1);
    assert_eq!(simulation.world.farmsteads.len(), 2);
}

/// A household whose walk holds as many fields as a household wants, most
/// of them other people's, goes out to free land; one that works half of
/// them does not.
#[test]
fn a_household_hemmed_in_by_other_fields_goes_out_to_free_land() {
    let mut simulation = a_camp_at_home();
    a_farmstead(&mut simulation, 0, HOME);
    simulation.population.agents[0].found_out_how_to("do:TillSoil");
    let fields: Vec<(i32, i32)> = (0..Simulation::FIELDS_WANTED as i32).map(|n| (HOME.0 - 6 + 2 * n, HOME.1 + 4)).collect();
    for field in &fields {
        a_field_at(&mut simulation, *field);
    }
    simulation.population.agents[0].worked_a_field(fields[0], 300.0, 0);
    let farmer = simulation.population.agents[0].clone();
    assert!(simulation.is_this_farmstead_hemmed_in(&farmer, HOME));
    let there = simulation.free_land_this_household_would_go_to(&farmer).expect("free land about");

    simulation.a_farmstead_is_founded(farmer.id, there, true);
    assert_eq!(the_farmsteads(&simulation), vec![there], "the farmstead moved, not a second one");
    assert_eq!(simulation.world.farmsteads_moved, 1);
    assert!(simulation.population.agents[0].time_on_fields.is_empty(), "the old fields no longer place the home");

    let mut simulation = a_camp_at_home();
    a_farmstead(&mut simulation, 0, HOME);
    for field in &fields {
        a_field_at(&mut simulation, *field);
    }
    for field in &fields[..3] {
        simulation.population.agents[0].worked_a_field(*field, 300.0, 0);
    }
    let farmer = simulation.population.agents[0].clone();
    assert!(!simulation.is_this_farmstead_hemmed_in(&farmer, HOME), "half of them are theirs");
}

/// A farmstead passes to its holder's partner when they die, or failing
/// one to their eldest grown child; with nobody, it is given up. So is one
/// whose holder has gone to live out of reach of it.
#[test]
fn a_farmstead_passes_on_or_is_given_up() {
    let mut simulation = a_camp_at_home();
    a_farmstead(&mut simulation, 0, HOME);
    a_couple(&mut simulation, 0, 1);
    let holder = simulation.population.agents[0].id;
    simulation.population.agents[2].parent_ids = vec![holder];
    simulation.population.agents[0].state.is_alive = false;
    simulation.the_farmsteads_are_kept();
    assert_eq!(simulation.world.farmsteads[0].whose, simulation.population.agents[1].id, "to the partner");

    simulation.population.agents[1].state.is_alive = false;
    simulation.population.agents[2].parent_ids = vec![simulation.population.agents[1].id];
    simulation.the_farmsteads_are_kept();
    assert_eq!(simulation.world.farmsteads[0].whose, simulation.population.agents[2].id, "to the child");

    simulation.population.agents[2].hearth = Some((HOME.0 + 50, HOME.1));
    simulation.the_farmsteads_are_kept();
    assert!(simulation.world.farmsteads.is_empty(), "gone to live elsewhere");
    assert_eq!(simulation.world.farmsteads_given_up, 1);

    let mut simulation = a_camp_at_home();
    a_farmstead(&mut simulation, 0, HOME);
    simulation.population.agents[0].state.is_alive = false;
    simulation.the_farmsteads_are_kept();
    assert!(simulation.world.farmsteads.is_empty(), "nobody to hold it");
}

/// A farmer who takes the camp to better ploughland means to farm it: their
/// household settles there.
#[test]
fn a_farmer_who_takes_the_camp_to_ploughland_settles_there() {
    let mut simulation = a_camp_at_home();
    let decider = simulation.population.agents[0].id;
    simulation.the_camp_moves(crate::analytics::wanting::camp::CampMove {
        who: decider,
        to: (HOME.0 + 50, HOME.1),
        feeds: None,
        why: "ploughland",
    });
    assert_eq!(the_farmsteads(&simulation), vec![(HOME.0 + 50, HOME.1)]);
    assert_eq!(simulation.world.farmsteads[0].whose, decider);
}

/// A home that would follow its newer fields stays while that would leave
/// a crop with nobody in reach to bring it in, and goes once a neighbour's
/// farmstead reaches the crop.
#[test]
fn a_home_does_not_follow_new_fields_and_leave_a_crop_for_nobody() {
    let mut simulation = a_camp_at_home();
    a_farmstead(&mut simulation, 0, HOME);
    let bushes = (HOME.0 - 6, HOME.1);
    a_crop_at(&mut simulation, bushes);
    let far = (HOME.0 + 20, HOME.1);
    a_field_at(&mut simulation, far);
    simulation.population.agents[0].worked_a_field(far, 4000.0, 0);

    simulation.the_farmsteads_are_kept();
    assert_eq!(the_farmsteads(&simulation), vec![HOME], "the bushes hold the home");
    assert_eq!(simulation.world.farmstead_moves_held_for_crops, 1);
    assert_eq!(simulation.world.farmsteads_moved, 0);

    // A neighbour settles within a walk of the bushes: somebody is there to
    // pick them, and the home goes to the fields
    let neighbours = (HOME.0 - 14, HOME.1);
    a_farmstead(&mut simulation, 5, neighbours);
    simulation.the_farmsteads_are_kept();
    let mine = the_farmsteads(&simulation)[0];
    assert!(Simulation::within(mine, far, 2), "{mine:?}");
    assert_eq!(simulation.world.farmsteads_moved, 1);
    assert_eq!(simulation.world.crops_left_by_moves, 0);
}

/// How much waste bothers whoever decides: the lazy walk away from a field
/// of bushes, the frugal do not.
#[test]
fn the_lazy_leave_a_crop_behind_and_the_frugal_do_not() {
    use crate::core::traits::Trait;
    for (way, moves) in [(Trait::Lazy, true), (Trait::Frugal, false)] {
        let mut simulation = a_camp_at_home();
        simulation.population.agents[0].traits.add_trait(way);
        a_farmstead(&mut simulation, 0, HOME);
        a_crop_at(&mut simulation, (HOME.0 - 6, HOME.1));
        let far = (HOME.0 + 20, HOME.1);
        a_field_at(&mut simulation, far);
        simulation.population.agents[0].worked_a_field(far, 4000.0, 0);

        simulation.the_farmsteads_are_kept();
        assert_eq!(the_farmsteads(&simulation) != vec![HOME], moves, "{way:?}");
        assert_eq!(simulation.world.crops_left_by_moves, u64::from(moves), "{way:?}");
    }
}

/// A household hemmed in by other people's fields stays rather than go out
/// to free land and leave its own bushes with nobody; a couple leaving the
/// family farmstead leaves its bushes to the family.
#[test]
fn a_household_does_not_go_out_to_free_land_and_leave_its_crops() {
    let mut simulation = a_camp_at_home();
    a_farmstead(&mut simulation, 0, HOME);
    simulation.population.agents[0].found_out_how_to("do:TillSoil");
    let fields: Vec<(i32, i32)> = (0..Simulation::FIELDS_WANTED as i32).map(|n| (HOME.0 - 6 + 2 * n, HOME.1 + 4)).collect();
    for field in &fields {
        a_field_at(&mut simulation, *field);
    }
    a_crop_at(&mut simulation, fields[0]);
    simulation.population.agents[0].worked_a_field(fields[0], 300.0, 0);
    let farmer = simulation.population.agents[0].clone();
    assert!(simulation.is_this_farmstead_hemmed_in(&farmer, HOME));
    assert_eq!(simulation.free_land_this_household_would_go_to(&farmer), None, "the bushes hold it");
    assert_eq!(simulation.free_land_held_for_crops.get(), 1);

    let mut simulation = a_camp_at_home();
    a_farmstead(&mut simulation, 0, HOME);
    a_crop_at(&mut simulation, (HOME.0 + 3, HOME.1));
    let parent = simulation.population.agents[0].id;
    simulation.population.agents[1].parent_ids = vec![parent];
    simulation.population.agents[1].found_out_how_to("do:TillSoil");
    a_couple(&mut simulation, 1, 2);
    let paired = simulation.population.agents[1].clone();
    let there = simulation.free_land_this_household_would_go_to(&paired).expect("the family keeps the bushes");
    simulation.a_farmstead_is_founded(paired.id, there, true);
    assert_eq!(simulation.world.crops_left_by_moves, 0);
}
