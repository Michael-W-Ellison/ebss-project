// src/analytics/tests/sacrifice_tests.rs
//! Tests for laying down your life for your own.
//!
//! Two forms, and the specification asks for both: standing between a threat
//! and somebody who cannot deal with it, and going without food you need
//! yourself so that somebody who needs it more gets it.
//!
//! The first is the only place in the model where an agent knowingly takes
//! the worse of two options — the whole fight-or-flight tree is about picking
//! the better one, and a parent with a wolf standing over their child is not
//! picking anything. The second is a gift that costs: `somebody_to_give_to`
//! hands over what is spare, and what is spare is by definition not a
//! sacrifice.

use crate::agents::{AgentConfig, EmotionSource, InventoryItem, LifeStage, Population};
use crate::agents::emotions::{Relationship, RelationshipType};
use crate::analytics::Simulation;
use crate::environment::Action;
use crate::world::nutrition::FoodDatabase;
use crate::world::{ItemType, World, WorldConfig};

/// A meal that the nutrition machinery recognises as one.
fn supper(how_many: u32) -> InventoryItem {
    let database = FoodDatabase::new();
    let mut meal = InventoryItem::new_with_weight("food".to_string(), how_many, 0.5);
    meal.food_data = database.create_food_data(&ItemType::Food, 0);
    meal
}

fn an_empty_country() -> World {
    let mut world = World::new(WorldConfig::default());
    world.animals.get_all_mut().clear();
    world
}

/// A parent and a small child, standing together.
fn a_parent_and_a_child(world: World) -> Simulation {
    let mut population = Population::new();
    population.spawn_agent(AgentConfig::default());
    population.spawn_agent(AgentConfig::default());

    let mut simulation = Simulation::new(world, population);

    let parent = simulation.population.agents[0].id;
    let child = simulation.population.agents[1].id;

    simulation.population.agents[0].state.position = (30, 30, 0);
    simulation.population.agents[0].state.life_stage = LifeStage::Adult;
    simulation.population.agents[0].state.health = 60.0;
    simulation.population.agents[0].state.energy = 100.0;

    simulation.population.agents[1].state.position = (31, 30, 0);
    // A child of an age to be on its own feet, as `LifeStage::Child` is: a
    // younger one is carried off by whoever keeps it (#308).
    simulation.population.agents[1].state.now_this_many_years_old(8);
    simulation.population.agents[1].state.life_stage = LifeStage::Child;
    simulation.population.agents[1].parent_ids = vec![parent];

    simulation.population.agents[0]
        .relationships
        .add_relationship(Relationship::new(child, RelationshipType::Child));
    simulation.population.agents[1]
        .relationships
        .add_relationship(Relationship::new(parent, RelationshipType::Parent));

    simulation
}

fn empty_the_pack(simulation: &mut Simulation, who: usize) {
    simulation.population.agents[who]
        .inventory
        .get_all_items_mut()
        .clear();}

// --------------------------------------------------------------------------
// Standing in the way
// --------------------------------------------------------------------------

/// A wolf standing over a child brings the parent, whatever the odds are.
#[test]
fn a_parent_stands_between_the_wolf_and_the_child() {
    let mut world = an_empty_country();
    // Four of them, which the parent could not beat and would otherwise run
    // from — see `threat_tests::a_man_who_would_fight_one_wolf_runs_from_four`
    for at in [(32, 30), (32, 31), (31, 31), (32, 29)] {
        world
            .spawn_animal("wolf".to_string(), at)
            .expect("a wolf should spawn");
    }

    let mut simulation = a_parent_and_a_child(world);
    simulation.feel_about_what_stands_in_the_way();

    let here = simulation.population.agents[0].state.position;
    let answer = simulation
        .how_this_one_answers_a_threat(&simulation.population.agents[0], here)
        .expect("wolves at his elbow want an answer");

    assert!(
        matches!(answer, Action::Fight { .. } | Action::Move { .. }),
        "he goes at them, he does not go: {answer:?}"
    );
}

/// And the same man, with no child there, goes.
#[test]
fn the_same_man_alone_runs() {
    let mut world = an_empty_country();
    for at in [(32, 30), (32, 31), (31, 31), (32, 29)] {
        world
            .spawn_animal("wolf".to_string(), at)
            .expect("a wolf should spawn");
    }

    let mut simulation = a_parent_and_a_child(world);
    // The child is somewhere else entirely
    simulation.population.agents[1].state.position = (10, 10, 0);
    simulation.feel_about_what_stands_in_the_way();

    let here = simulation.population.agents[0].state.position;
    let answer = simulation
        .how_this_one_answers_a_threat(&simulation.population.agents[0], here)
        .expect("wolves at his elbow want an answer");

    assert!(
        matches!(answer, Action::FleeFrom { .. }),
        "with nobody to stand for, he takes the better of the two: {answer:?}"
    );
}

/// Wolves at a child, and the parent already struck down to forty with the
/// wound still open: one more go could be the last, and the parent breaks
/// off (#429). People stood over their own against a lion and went again
/// and again until they fell.
fn wolves_at_the_child_and_the_parent_at_forty(opened: f32) -> Simulation {
    let mut world = an_empty_country();
    for at in [(32, 30), (32, 31), (31, 31), (32, 29)] {
        world
            .spawn_animal("wolf".to_string(), at)
            .expect("a wolf should spawn");
    }
    let mut simulation = a_parent_and_a_child(world);
    simulation.population.agents[0].state.health = 40.0;
    simulation.population.agents[0].state.an_open_wound = opened;
    simulation
}

fn what_the_parent_does(simulation: &mut Simulation) -> (&'static str, Option<Action>) {
    simulation.feel_about_what_stands_in_the_way();
    let here = simulation.population.agents[0].state.position;
    simulation.what_this_threat_comes_to(&simulation.population.agents[0], here)
}

#[test]
fn a_parent_beaten_down_breaks_off() {
    let mut simulation = wolves_at_the_child_and_the_parent_at_forty(0.6);
    simulation.population.agents[0].traits = crate::core::TraitSet::new();
    let (branch, answer) = what_the_parent_does(&mut simulation);
    assert_eq!(branch, "beaten down, breaks off");
    assert!(matches!(answer, Some(Action::FleeFrom { .. })), "{answer:?}");
}

/// The same parent with no legs left to run on covers up over the child
/// instead of trading blows to the last (#434).
#[test]
fn a_parent_beaten_down_with_no_legs_covers_up_over_the_child() {
    let mut simulation = wolves_at_the_child_and_the_parent_at_forty(0.6);
    simulation.population.agents[0].traits = crate::core::TraitSet::new();
    simulation.population.agents[0].state.energy = 0.0;
    let (branch, answer) = what_the_parent_does(&mut simulation);
    assert_eq!(branch, "beaten down over its own, covers up");
    assert!(matches!(answer, Some(Action::Freeze)), "{answer:?}");
}

/// Without a wound open, a parent with no legs left is not beaten down, and
/// stands over the child as before. The legs are taken rather than the
/// energy: somebody with no energy left covers up over their own (#457).
#[test]
fn a_parent_with_no_legs_and_no_wound_still_stands_over_the_child() {
    let mut simulation = wolves_at_the_child_and_the_parent_at_forty(0.0);
    simulation.population.agents[0].traits = crate::core::TraitSet::new();
    for leg in [
        crate::agents::body::BodyPartType::LeftLeg,
        crate::agents::body::BodyPartType::RightLeg,
    ] {
        if let Some(limb) = simulation.population.agents[0].body.get_part_mut(leg) {
            limb.status = crate::agents::body::BodyPartStatus::Disabled;
        }
    }
    let (branch, _) = what_the_parent_does(&mut simulation);
    assert_eq!(branch, "stands over one of its own");
}

/// The same parent with no energy left, struck or not, covers up over the
/// child instead of going at the wolves (#457).
#[test]
fn a_parent_with_nothing_left_covers_up_over_the_child() {
    let mut simulation = wolves_at_the_child_and_the_parent_at_forty(0.0);
    simulation.population.agents[0].traits = crate::core::TraitSet::new();
    simulation.population.agents[0].state.energy = 1.0;
    let (branch, answer) = what_the_parent_does(&mut simulation);
    assert_eq!(branch, "spent over its own, covers up");
    assert!(matches!(answer, Some(Action::Freeze)), "{answer:?}");
}

/// With a little left in them, the same parent stands over the child as
/// before (#457).
#[test]
fn a_parent_with_a_little_left_still_stands_over_the_child() {
    let mut simulation = wolves_at_the_child_and_the_parent_at_forty(0.0);
    simulation.population.agents[0].traits = crate::core::TraitSet::new();
    simulation.population.agents[0].state.energy = 1.5;
    let (branch, _) = what_the_parent_does(&mut simulation);
    assert_eq!(branch, "stands over one of its own");
}

/// The same protector, struck at forty by a blow of twenty-three, knows the
/// next one would leave them at seventeen, past their three tenths, and
/// breaks off before it lands rather than after (#435).
#[test]
fn a_protector_breaks_off_before_the_blow_that_would_finish_them() {
    let mut simulation = wolves_at_the_child_and_the_parent_at_forty(0.6);
    let mut traits = crate::core::TraitSet::new();
    traits.add_trait(crate::core::Trait::Protector);
    simulation.population.agents[0].traits = traits;
    simulation.population.agents[0].state.the_hardest_blow_in_it = 23.0;
    let (branch, answer) = what_the_parent_does(&mut simulation);
    assert_eq!(branch, "beaten down, breaks off");
    assert!(matches!(answer, Some(Action::FleeFrom { .. })), "{answer:?}");
}

/// Struck by something light, the same protector at forty still stands:
/// another blow of five would leave them at thirty-five (#435).
#[test]
fn a_protector_struck_lightly_at_forty_still_stands() {
    let mut simulation = wolves_at_the_child_and_the_parent_at_forty(0.6);
    let mut traits = crate::core::TraitSet::new();
    traits.add_trait(crate::core::Trait::Protector);
    simulation.population.agents[0].traits = traits;
    simulation.population.agents[0].state.the_hardest_blow_in_it = 5.0;
    let (branch, _) = what_the_parent_does(&mut simulation);
    assert_eq!(branch, "stands over one of its own");
}

/// A parent beaten down who broke off and still has the wolves within a
/// strike has been run down, and covers up rather than turn their back
/// again (#436).
#[test]
fn a_parent_run_down_after_breaking_off_covers_up() {
    let mut simulation = wolves_at_the_child_and_the_parent_at_forty(0.6);
    simulation.population.agents[0].traits = crate::core::TraitSet::new();
    let now = simulation.current_turn;
    simulation.population.agents[0].state.ran_beaten_down_at = Some(now);
    let (branch, answer) = what_the_parent_does(&mut simulation);
    assert_eq!(branch, "beaten down and run down, covers up");
    assert!(matches!(answer, Some(Action::Freeze)), "{answer:?}");
}

/// A run long over is not being run down: the same parent breaks off again
/// (#436).
#[test]
fn a_run_long_over_is_not_being_run_down() {
    let mut simulation = wolves_at_the_child_and_the_parent_at_forty(0.6);
    simulation.population.agents[0].traits = crate::core::TraitSet::new();
    simulation.current_turn += 10 * crate::environment::seasons::MINUTES_PER_TURN;
    let long_ago = simulation.current_turn - 5 * crate::environment::seasons::MINUTES_PER_TURN;
    simulation.population.agents[0].state.ran_beaten_down_at = Some(long_ago);
    let (branch, _) = what_the_parent_does(&mut simulation);
    assert_eq!(branch, "beaten down, breaks off");
}

/// The hardest blow is kept with the wound it went into, and starts again
/// once that wound has closed (#435).
#[test]
fn the_hardest_blow_is_kept_with_its_wound() {
    let mut state = crate::agents::AgentState::new();
    state.take_damage(10.0);
    state.take_damage(23.0);
    state.take_damage(5.0);
    assert_eq!(state.the_hardest_blow_in_it, 23.0);
    state.an_open_wound = 0.0;
    state.take_damage(5.0);
    assert_eq!(state.the_hardest_blow_in_it, 5.0);
}

/// The same parent, a protector, stands longer: forty is not yet down far
/// enough for them.
#[test]
fn a_protector_at_forty_still_stands_over_the_child() {
    let mut simulation = wolves_at_the_child_and_the_parent_at_forty(0.6);
    let mut traits = crate::core::TraitSet::new();
    traits.add_trait(crate::core::Trait::Protector);
    simulation.population.agents[0].traits = traits;
    let (branch, _) = what_the_parent_does(&mut simulation);
    assert_eq!(branch, "stands over one of its own");
}

/// Forty from a fever or a lean month is not being beaten down. With no
/// wound open the parent stands over the child as before.
#[test]
fn a_parent_low_without_a_wound_still_stands_over_the_child() {
    let mut simulation = wolves_at_the_child_and_the_parent_at_forty(0.0);
    simulation.population.agents[0].traits = crate::core::TraitSet::new();
    let (branch, _) = what_the_parent_does(&mut simulation);
    assert_eq!(branch, "stands over one of its own");
}

/// Somebody who could fight it themselves is not being protected.
#[test]
fn nobody_lays_down_their_life_for_a_grown_man() {
    let mut world = an_empty_country();
    for at in [(32, 30), (32, 31), (31, 31), (32, 29)] {
        world
            .spawn_animal("wolf".to_string(), at)
            .expect("a wolf should spawn");
    }

    let mut simulation = a_parent_and_a_child(world);
    // The "child" is a grown adult who can look after himself
    simulation.population.agents[1].state.life_stage = LifeStage::Adult;
    simulation.population.agents[1].state.health = 100.0;
    simulation.feel_about_what_stands_in_the_way();

    let here = simulation.population.agents[0].state.position;
    let answer = simulation
        .how_this_one_answers_a_threat(&simulation.population.agents[0], here)
        .expect("wolves at his elbow want an answer");

    assert!(
        matches!(answer, Action::FleeFrom { .. }),
        "that is somebody being joined, not somebody being protected: {answer:?}"
    );
}

/// And a man who cannot lift an arm does not stand in the way either. There
/// is a difference between a sacrifice and a gesture.
#[test]
fn a_man_who_cannot_fight_still_cannot_fight() {
    use crate::agents::body::{BodyPartStatus, BodyPartType};

    let mut world = an_empty_country();
    world
        .spawn_animal("wolf".to_string(), (31, 30))
        .expect("a wolf should spawn");

    let mut simulation = a_parent_and_a_child(world);
    for part in [BodyPartType::LeftArm, BodyPartType::RightArm] {
        if let Some(arm) = simulation.population.agents[0].body.get_part_mut(part) {
            arm.status = BodyPartStatus::Disabled;
        }
    }
    simulation.feel_about_what_stands_in_the_way();

    let here = simulation.population.agents[0].state.position;
    let answer = simulation
        .how_this_one_answers_a_threat(&simulation.population.agents[0], here)
        .expect("a wolf at his elbow wants an answer");

    assert!(
        !matches!(answer, Action::Fight { .. }),
        "he has nothing to fight it with: {answer:?}"
    );
}

// --------------------------------------------------------------------------
// Going without
// --------------------------------------------------------------------------

/// A parent with food and a starving child hands it over.
#[test]
fn a_parent_goes_without_for_a_starving_child() {
    let mut simulation = a_parent_and_a_child(an_empty_country());
    empty_the_pack(&mut simulation, 0);
    empty_the_pack(&mut simulation, 1);

    let _ = simulation.population.agents[0].inventory.add_item(supper(2));

    simulation.population.agents[1].nutrition.energy_reserves = 2.0;

    let here = simulation.population.agents[0].state.position;
    let for_them = simulation
        .somebody_of_mine_who_needs_it_more(&simulation.population.agents[0], here)
        .expect("his child is dying and he has supper in his pack");

    assert_eq!(for_them, simulation.population.agents[1].id);
}

/// And the food actually changes hands.
#[test]
fn what_is_gone_without_ends_up_with_them() {
    let mut simulation = a_parent_and_a_child(an_empty_country());
    empty_the_pack(&mut simulation, 0);
    empty_the_pack(&mut simulation, 1);

    let _ = simulation.population.agents[0].inventory.add_item(supper(2));

    let for_them = simulation.population.agents[1].id;
    let result = simulation.execute_action(&Action::GoWithout { for_them }, 0);

    assert!(result.success, "{:?}", result.message);
    assert_eq!(
        simulation.population.agents[0].how_many_i_have("food"),
        1,
        "he gave one of his two away"
    );
    assert_eq!(
        simulation.population.agents[1].how_many_i_have("food"),
        1,
        "and the child has it"
    );
}

/// Nobody goes without for a stranger. That is what a gift is for.
#[test]
fn nobody_goes_without_for_a_stranger() {
    let mut simulation = a_parent_and_a_child(an_empty_country());
    empty_the_pack(&mut simulation, 0);
    empty_the_pack(&mut simulation, 1);

    let _ = simulation.population.agents[0].inventory.add_item(supper(2));

    simulation.population.agents[1].nutrition.energy_reserves = 2.0;
    // No longer anybody's child
    simulation.population.agents[0].relationships =
        crate::agents::emotions::RelationshipMap::new();

    let here = simulation.population.agents[0].state.position;

    assert!(
        simulation
            .somebody_of_mine_who_needs_it_more(&simulation.population.agents[0], here)
            .is_none(),
        "you go hungry for your own, not for anybody who happens to be standing there"
    );
}

/// And a man already past bearing keeps what he has. Two dead people is not
/// better than one.
#[test]
fn a_man_already_dying_keeps_his_supper() {
    let mut simulation = a_parent_and_a_child(an_empty_country());
    empty_the_pack(&mut simulation, 0);
    empty_the_pack(&mut simulation, 1);

    let _ = simulation.population.agents[0].inventory.add_item(supper(2));

    simulation.population.agents[1].nutrition.energy_reserves = 2.0;

    simulation.population.agents[0].state.gone_without_food_for(2000);
    simulation.population.agents[0].state.physiology.four_days_without_food();
    simulation.population.agents[0].nutrition.energy_reserves = 1.0;

    let here = simulation.population.agents[0].state.position;

    assert!(
        simulation
            .somebody_of_mine_who_needs_it_more(&simulation.population.agents[0], here)
            .is_none(),
        "two dead people is not better than one"
    );
}

/// Somebody who has food of their own is not going without anything.
#[test]
fn nobody_goes_without_for_somebody_with_a_full_pack() {
    let mut simulation = a_parent_and_a_child(an_empty_country());
    empty_the_pack(&mut simulation, 0);
    empty_the_pack(&mut simulation, 1);

    for who in 0..2 {
        let _ = simulation.population.agents[who].inventory.add_item(supper(2));
    }

    simulation.population.agents[1].nutrition.energy_reserves = 2.0;

    let here = simulation.population.agents[0].state.position;

    assert!(
        simulation
            .somebody_of_mine_who_needs_it_more(&simulation.population.agents[0], here)
            .is_none(),
        "the child has supper of its own"
    );
}

/// Going without counts for more with the person it was done for than an
/// ordinary gift does.
#[test]
fn going_without_counts_for_more_than_a_gift() {
    assert!(
        Simulation::WHAT_GOING_WITHOUT_IS_WORTH > Simulation::WHAT_A_GIFT_IS_WORTH,
        "a thing somebody could spare is not the same as a thing they could not"
    );
}

/// An infant in arms is carried off, not stood over.
///
/// A child under six is kept wherever its keeper is, so a parent who runs
/// takes it along. Read as somebody left in the way, an infant made every
/// lion that came near its parent a fight the parent had to have, and four
/// parents on one big-map seed died of them in an autumn. See ISSUES_FOUND
/// #308.
#[test]
fn a_parent_runs_with_the_infant_in_arms() {
    let mut world = an_empty_country();
    for at in [(32, 30), (32, 31), (31, 31), (32, 29)] {
        world
            .spawn_animal("wolf".to_string(), at)
            .expect("a wolf should spawn");
    }

    let mut simulation = a_parent_and_a_child(world);
    // An infant, on its parent's own tile, as one is kept
    simulation.population.agents[1].state.now_this_many_years_old(1);
    simulation.population.agents[1].state.life_stage = LifeStage::Infant;
    simulation.population.agents[1].state.position = simulation.population.agents[0].state.position;
    simulation.feel_about_what_stands_in_the_way();

    let here = simulation.population.agents[0].state.position;
    let answer = simulation
        .how_this_one_answers_a_threat(&simulation.population.agents[0], here)
        .expect("wolves at his elbow want an answer");

    assert!(
        matches!(answer, Action::FleeFrom { .. }),
        "with the child in his arms he can take it away, and fought instead: {answer:?}"
    );
}
