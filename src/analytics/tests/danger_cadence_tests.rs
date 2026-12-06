// src/analytics/tests/danger_cadence_tests.rs
//! Tests that somebody with something on them decides minute by minute.
//!
//! "Every 30 turns/minutes agents should have the option of making a decision.
//! This does not apply if an agent encounters a dangerous situation, as they
//! must then make decisions minute by minute to enhance their survival odds."
//!
//! Note on the fixtures: it is not enough to write a fright into somebody's
//! emotions and turn. Fear and anger are re-appraised from what is actually
//! there every turn - see ISSUES #260 - so a wolf that does not exist is
//! forgotten before anybody acts on it, which is right. A test about being in
//! danger has to put something in the world to be in danger of.

use crate::agents::{AgentConfig, LifeStage, Population};
use crate::analytics::Simulation;
use crate::environment::seasons::MINUTES_PER_TURN;
use crate::world::{World, WorldConfig};

fn an_empty_country() -> World {
    let mut world = World::new(WorldConfig::default());
    world.animals.get_all_mut().clear();
    world
}

fn one_person_alone() -> Simulation {
    let mut population = Population::new();
    population.spawn_agent(AgentConfig::default());
    let mut simulation = Simulation::new(an_empty_country(), population);
    simulation.population.agents[0].state.position = (30, 30, 0);
    simulation.population.agents[0].state.life_stage = LifeStage::Adult;
    simulation
}

/// A man already hurt, with a wolf at his elbow.
///
/// The hurt is not decoration. A sound adult sizes up one wolf and comes out
/// angry rather than frightened - measured at 0.21 against a gate of 0.43 -
/// so he is in no danger by the model's reckoning, and he is right: he can
/// face it. It takes four wolves to anger him past the gate, and that sits
/// within a hundredth of it, which is no place to rest a test. A man at forty
/// health reads the same wolf as more than he can cope with and comes out at
/// the fear ceiling of 0.700, in every run, at every count of wolves. That is
/// the appraisal doing exactly what it is for, and it is also the case the
/// minute clock exists to serve: the one who cannot simply turn and deal
/// with the thing.
fn one_person_and_a_wolf() -> Simulation {
    let mut world = an_empty_country();
    world
        .spawn_animal("wolf".to_string(), (30, 31))
        .expect("a wolf should spawn");

    let mut population = Population::new();
    population.spawn_agent(AgentConfig::default());
    let mut simulation = Simulation::new(world, population);
    simulation.population.agents[0].state.position = (30, 30, 0);
    simulation.population.agents[0].state.life_stage = LifeStage::Adult;
    simulation.population.agents[0].state.health = HURT_ENOUGH_TO_BE_AFRAID;
    simulation
}

/// What a man has left when a wolf is more than he can manage.
const HURT_ENOUGH_TO_BE_AFRAID: f32 = 40.0;

/// An ordinary turn is one decision. Nobody gets the fast clock for nothing.
#[test]
fn an_untroubled_turn_is_one_decision() {
    let mut simulation = one_person_alone();

    for _ in 0..6 {
        simulation.take_a_turn();
    }

    assert_eq!(
        simulation.minutes_spent_in_danger, 0,
        "nothing was on anybody, so nobody needed the minutes"
    );
}

/// Something on somebody puts them on the minute clock.
#[test]
fn a_man_with_a_wolf_on_him_is_asked_more_than_once() {
    let mut simulation = one_person_and_a_wolf();

    for _ in 0..8 {
        simulation.take_a_turn();
    }

    assert!(
        simulation.minutes_spent_in_danger > 0,
        "eight turns beside a wolf and nobody ever had to think twice"
    );
}

/// And the danger has to be the reason, not the man merely being hurt.
///
/// The same wolf, the same hurt man, the same eight turns - but the wolf put
/// across the valley instead of at his elbow. Nothing is on him, so nothing
/// changes about his turn: the fast clock is about what is there, not about
/// the state he is in.
#[test]
fn a_wolf_across_the_country_is_not_a_danger() {
    let mut world = an_empty_country();
    world
        .spawn_animal("wolf".to_string(), (5, 5))
        .expect("a wolf should spawn");

    let mut population = Population::new();
    population.spawn_agent(AgentConfig::default());
    let mut simulation = Simulation::new(world, population);
    simulation.population.agents[0].state.position = (30, 30, 0);
    simulation.population.agents[0].state.life_stage = LifeStage::Adult;
    simulation.population.agents[0].state.health = HURT_ENOUGH_TO_BE_AFRAID;

    for _ in 0..8 {
        simulation.take_a_turn();
    }

    assert_eq!(
        simulation.minutes_spent_in_danger, 0,
        "the wolf was a day's walk away and the man spent the half hour on it"
    );
}

/// The half hour is a ceiling: nobody gets more minutes than the turn holds.
///
/// The minutes taken one at a time come out of the half hour, not on top of
/// it: at most every minute of it.
#[test]
fn nobody_gets_more_minutes_than_the_turn_holds() {
    let mut simulation = one_person_and_a_wolf();

    let turns = 8;
    for _ in 0..turns {
        simulation.take_a_turn();
    }

    let ceiling = turns * MINUTES_PER_TURN as u64;
    assert!(
        simulation.minutes_spent_in_danger <= ceiling,
        "{turns} turns cannot hold more than {ceiling} extra minutes, got {}",
        simulation.minutes_spent_in_danger
    );
}

/// And a settlement with nothing after it never pays for the mechanism.
#[test]
fn the_fast_clock_costs_nothing_where_there_is_no_danger() {
    let mut quiet = one_person_alone();
    for _ in 0..12 {
        quiet.take_a_turn();
    }

    assert_eq!(
        quiet.minutes_spent_in_danger, 0,
        "the minute clock is for danger and there was none"
    );
}

/// A small child takes no minutes of its own.
///
/// It takes no turn either: it is carried, and goes where its people go. The
/// minute clock asked it every minute what it would do about the beast, it
/// did nothing, and the beast had a strike at it every one of those minutes.
/// An infant left on the spot where its people had stood was struck four
/// times in a half hour and died of it (#325).
#[test]
fn a_small_child_is_not_given_the_minutes() {
    let mut simulation = one_person_and_a_wolf();
    let child = &mut simulation.population.agents[0];
    child.state.age = 0;
    child.state.life_stage = LifeStage::Infant;

    let mut ever_afraid = false;
    for _ in 0..8 {
        simulation.take_a_turn();
        ever_afraid |= simulation.population.agents[0].emotions.in_danger();
    }

    assert!(ever_afraid, "the child is meant to be frightened of the wolf");
    assert_eq!(
        simulation.minutes_spent_in_danger, 0,
        "a child who cannot act was given minutes to act in"
    );
}

/// Everybody decides once a half hour, and not all at the same minute.
///
/// "Agents should have their 30 minute decision ticks separated out to
/// prevent lag spikes if every agent was forced to make decisions at the
/// exact same time."
#[test]
fn everybody_keeps_their_own_half_hour() {
    let mut population = Population::new();
    for _ in 0..12 {
        population.spawn_agent(AgentConfig::default());
    }
    let mut simulation = Simulation::new(an_empty_country(), population);
    for agent in simulation.population.agents.iter_mut() {
        agent.state.position = (30, 30, 0);
        agent.state.life_stage = LifeStage::Adult;
    }

    simulation.take_a_turn();

    let began = simulation.current_turn;
    let mut minutes = std::collections::BTreeSet::new();
    for agent in &simulation.population.agents {
        let mine = Simulation::my_minute_of_the_half_hour(agent.id);
        minutes.insert(mine);
        assert_eq!(
            agent.state.next_decision_at,
            began + mine + MINUTES_PER_TURN,
            "decided once, at their own minute, and next in half an hour"
        );
    }
    assert!(minutes.len() > 1, "twelve people all deciding at the same minute");
}

/// Hunger and thirst are answered on the half hour, with every other need.
///
/// The fear of going without used to count as danger, so somebody parched
/// took the half hour a minute at a time, and a beast beside them had a
/// strike at them every minute (#325).
#[test]
fn going_without_is_answered_on_the_half_hour() {
    let mut simulation = one_person_alone();
    let agent = &mut simulation.population.agents[0];
    for need in [crate::core::DriveType::Thirst, crate::core::DriveType::Hunger] {
        if let Some(drive) = agent.drives.get_mut(need) {
            drive.value = 1.0;
        }
    }

    for _ in 0..6 {
        simulation.take_a_turn();
    }

    assert_eq!(
        simulation.minutes_spent_in_danger, 0,
        "nothing was after anybody, however thirsty they were"
    );
}

fn a_starving_wolf(simulation: &mut Simulation) {
    for animal in simulation.world.animals.get_all_mut() {
        animal.hunger = animal.max_hunger;
    }
}

/// Struck in their sleep, a sleeper wakes and answers it.
///
/// "Agents should not be peacefully sleeping while being attacked."
#[test]
fn a_sleeper_who_is_struck_wakes_and_decides_now() {
    let mut simulation = one_person_and_a_wolf();
    a_starving_wolf(&mut simulation);
    simulation.current_turn = 600;
    let agent = &mut simulation.population.agents[0];
    agent.state.health = 100.0;
    agent.fatigue.is_sleeping = true;
    agent.busy_until = 10_000;
    agent.state.next_decision_at = 10_000;

    let mut struck = false;
    for _ in 0..500 {
        simulation.predators_try_their_luck_at(0);
        if simulation.population.agents[0].state.health < 100.0 {
            struck = true;
            break;
        }
    }

    assert!(struck, "the wolf is meant to strike");
    let agent = &simulation.population.agents[0];
    assert_eq!(agent.busy_until, 0, "still asleep under the wolf");
    assert!(agent.state.next_decision_at <= simulation.current_turn, "and left to decide later");
}

/// A beast that is about and does no harm comes to frighten less, and a blow
/// from one makes it a stranger again.
///
/// "An unknown animal or situation might cause fear at first only to
/// eventually be ignored as an agent adjusts to it."
#[test]
fn a_beast_that_does_no_harm_comes_to_frighten_less() {
    let mut simulation = one_person_and_a_wolf();

    simulation.feel_about_what_stands_in_the_way();
    let at_first = simulation.population.agents[0].emotions.fear;
    for _ in 0..200 {
        simulation.feel_about_what_stands_in_the_way();
    }
    let after_a_while = simulation.population.agents[0].emotions.fear;
    assert!(at_first > 0.6, "a stranger at the elbow is meant to frighten: {at_first}");
    assert!(
        after_a_while < at_first / 2.0,
        "four days beside it and no harm done, and still {after_a_while} against {at_first}"
    );

    a_starving_wolf(&mut simulation);
    let before = simulation.population.agents[0].state.health;
    for _ in 0..500 {
        simulation.predators_try_their_luck_at(0);
        if simulation.population.agents[0].state.health < before {
            break;
        }
    }
    assert!(
        simulation.population.agents[0].familiar_with.is_empty(),
        "bitten, and still used to it: {:?}",
        simulation.population.agents[0].familiar_with
    );
}

/// A beast that would kill sooner than thirst is answered before thirst.
///
/// "Primary Drive demand should be determined by whichever drive results in
/// the largest threat to the continued survival of the agent."
#[test]
fn what_kills_first_is_answered_first() {
    let mut simulation = one_person_and_a_wolf();
    simulation.feel_about_what_stands_in_the_way();
    if let Some(thirst) = simulation.population.agents[0].drives.get_mut(crate::core::DriveType::Thirst) {
        thirst.value = 1.0;
    }

    let the_wolf = simulation
        .minutes_before_what_is_after_me_kills_me(0)
        .expect("the wolf is after him");
    let the_thirst = Simulation::minutes_before_want_kills_me(&simulation.population.agents[0]);
    assert!(the_wolf < the_thirst, "the wolf in {the_wolf} minutes, thirst in {the_thirst}");
}

fn one_person_beside(species: &str, years: u32) -> Simulation {
    let mut world = an_empty_country();
    world.spawn_animal(species.to_string(), (30, 31)).expect("it should spawn");
    let mut population = Population::new();
    population.spawn_agent(AgentConfig::default());
    let mut simulation = Simulation::new(world, population);
    let agent = &mut simulation.population.agents[0];
    agent.state.position = (30, 30, 0);
    agent.state.now_this_many_years_old(years);
    agent.state.health = HURT_ENOUGH_TO_BE_AFRAID;
    simulation
}

fn afraid_or_angry_at_a_beast(simulation: &Simulation) -> bool {
    let emotions = &simulation.population.agents[0].emotions;
    emotions.what_frightens_me_most().is_some() || emotions.what_angers_me_most().is_some()
}

/// A beast that never strikes frightens nobody, and nobody fights it.
///
/// An elk turns on a man who hunts it and on nobody else, and a frightened
/// man with a loved one two paces from a beast that would never have touched
/// them stood over them and fought it; nine fought a mammoth at once, and one
/// died of it (#327). The mammoth was the case then; it keeps its ground now
/// (#368), and the elk is the beast that never strikes.
#[test]
fn a_beast_that_never_strikes_frightens_nobody() {
    let mut simulation = one_person_beside("elk", 30);
    simulation.feel_about_what_stands_in_the_way();

    assert!(!afraid_or_angry_at_a_beast(&simulation), "a hurt man beside an elk");
    assert!(!simulation.something_is_after_me(0));
}

/// A beast that keeps its ground is something to be wary of up close, and
/// nothing from across the field (#368).
#[test]
fn a_beast_that_keeps_its_ground_is_feared_only_up_close() {
    let mut beside = one_person_beside("mammoth", 30);
    beside.feel_about_what_stands_in_the_way();
    assert!(afraid_or_angry_at_a_beast(&beside), "a hurt man a pace from a mammoth");

    let mut across = one_person_beside("mammoth", 30);
    across.population.agents[0].state.position =
        (30 + Simulation::NEAR_ENOUGH_TO_BE_WARY_OF_IT + 3, 31, 0);
    across.feel_about_what_stands_in_the_way();
    assert!(!afraid_or_angry_at_a_beast(&across), "nor across the field from one");
}

/// How often this one is struck in so many passes of the strike, put back
/// to full health before each.
fn struck_in(simulation: &mut Simulation, passes: u32) -> u32 {
    // Put back where they stood each pass: a warned person backs off the
    // beast's ground (#372), and this asks what happens to somebody who keeps
    // walking back into it.
    let stood = simulation.population.agents[0].state.position;
    let mut struck = 0;
    for _ in 0..passes {
        simulation.population.agents[0].state.position = stood;
        simulation.population.agents[0].state.health = 100.0;
        if let Some(beast) = simulation.world.animals.get_all_mut().first_mut() {
            beast.hunger = 0.0;
        }
        simulation.predators_try_their_luck_at(0);
        if simulation.population.agents[0].state.health < 100.0 {
            struck += 1;
        }
    }
    struck
}

/// A bear or a boar charges whoever walks into its ground, fed or not; a
/// cow does not, and nobody is charged from outside the ground (#368).
#[test]
fn a_beast_charges_whoever_comes_too_near() {
    for kind in ["bear", "boar", "mammoth"] {
        let mut simulation = one_person_beside(kind, 30);
        assert!(struck_in(&mut simulation, 40) > 0, "a {kind} a pace off, fed, never charged");

        let mut simulation = one_person_beside(kind, 30);
        simulation.population.agents[0].state.position =
            (30 + Simulation::A_BEASTS_GROUND + 2, 31, 0);
        assert_eq!(struck_in(&mut simulation, 40), 0, "a {kind} charged from outside its ground");
    }

    let mut simulation = one_person_beside("cow", 30);
    assert_eq!(struck_in(&mut simulation, 40), 0, "a cow charged");
}

/// And a hunter too small to take a grown person frightens only the small.
///
/// An eagle takes a child and not a man, and grown people squared up to
/// eagles, kestrels and herons hundreds of times a year (#327).
#[test]
fn an_eagle_frightens_a_child_and_not_a_grown_person() {
    let mut grown = one_person_beside("eagle", 30);
    grown.feel_about_what_stands_in_the_way();
    assert!(!afraid_or_angry_at_a_beast(&grown), "a grown man squaring up to an eagle");

    let mut child = one_person_beside("eagle", 4);
    child.feel_about_what_stands_in_the_way();
    assert!(afraid_or_angry_at_a_beast(&child), "but a child of four is meant to be afraid of it");
}

/// Warned off, a person backs out of the beast's ground (#372). Left standing
/// there whatever they were about, they were struck nearly every time, since
/// the beast is asked every minute: each boar's dead took four or five charges.
#[test]
fn a_warned_person_backs_off_the_beasts_ground() {
    for kind in ["bear", "boar", "mammoth"] {
        let mut simulation = one_person_beside(kind, 30);
        simulation.population.agents[0].state.health = 100.0;
        if let Some(beast) = simulation.world.animals.get_all_mut().first_mut() {
            beast.hunger = 0.0;
        }
        let beast = simulation.world.animals.get_all()[0].position;
        simulation.predators_try_their_luck_at(0);
        let here = simulation.population.agents[0].state.position;
        let apart = (here.0 - beast.0).abs().max((here.1 - beast.1).abs());
        assert!(apart > Simulation::A_BEASTS_GROUND, "warned by a {kind} and still {apart} paces off it");
        assert_eq!(simulation.population.agents[0].state.health, 100.0, "and not struck");
        for _ in 0..30 {
            simulation.predators_try_their_luck_at(0);
        }
        assert_eq!(
            simulation.population.agents[0].state.health,
            100.0,
            "a {kind} struck somebody who had backed off its ground"
        );
    }
}

/// But not one that has turned to run (#438). A boar fleeing a person
/// charged them on its way, and that was most of what boars ever struck.
#[test]
fn a_fleeing_beast_does_not_charge() {
    for kind in ["bear", "boar", "mammoth"] {
        let mut simulation = one_person_beside(kind, 30);
        let beast = simulation.world.animals.get_all()[0].position;
        let fleeing = crate::environment::fauna::AnimalState::Fleeing { from_position: (beast.0 - 1, beast.1) };
        let mut struck = 0;
        for _ in 0..40 {
            simulation.world.animals.get_all_mut()[0].state = fleeing.clone();
            struck += struck_in(&mut simulation, 1);
        }
        assert_eq!(struck, 0, "a fleeing {kind} charged");
        // Nor stops short of them: it is not warning anybody off.
        assert!(
            simulation.population.agents[0].emotions.what_last_struck_me.is_none(),
            "a fleeing {kind} came at somebody"
        );
    }
}

/// A boar roots for its living and takes a rabbit when it finds one: it
/// charges whoever comes into its ground, and does not hunt people (#372).
#[test]
fn a_boar_charges_but_does_not_hunt_people() {
    let simulation = one_person_beside("boar", 30);
    let boar = simulation.world.animals.get_species("boar").expect("boars");
    assert!(Simulation::would_it_charge(boar));
    assert!(!Simulation::could_it_take(boar, 30), "a hungry boar stalking a grown man");
    let wolf = simulation.world.animals.get_species("wolf").expect("wolves");
    assert!(Simulation::could_it_take(wolf, 30), "a starving wolf still will");
}

/// And does not walk back into it: a walk stops at the edge of a charging
/// beast's ground (#372). Backed off, people walked straight back to what
/// they had been about and were charged nine and twelve times over.
#[test]
fn a_walk_stops_short_of_a_beasts_ground() {
    let mut simulation = one_person_beside("boar", 30);
    simulation.population.agents[0].state.health = 100.0;
    let boar = simulation.world.animals.get_all()[0].position;
    simulation.population.agents[0].state.position = (boar.0 - 10, boar.1, 0);
    simulation.execute_action(
        &crate::environment::Action::Move { target: (boar.0 + 6, boar.1, 0) },
        0,
    );
    let here = simulation.population.agents[0].state.position;
    let apart = (here.0 - boar.0).abs().max((here.1 - boar.1).abs());
    assert!(apart > Simulation::A_BEASTS_GROUND, "walked {apart} paces from a boar, inside its ground");
}

/// Except somebody starving, who goes in and takes the chance. A boar that
/// settled on a camp's hearth kept two people out of their own camp and
/// store until they starved three cells from it (#376).
#[test]
fn somebody_starving_walks_into_a_beasts_ground() {
    let mut simulation = one_person_beside("boar", 30);
    simulation.population.agents[0].state.health = 100.0;
    simulation.population.agents[0].state.physiology.four_days_without_food();
    assert!(simulation.population.agents[0].state.is_starving());
    let boar = simulation.world.animals.get_all()[0].position;
    simulation.population.agents[0].state.position = (boar.0 - 10, boar.1, 0);
    simulation.execute_action(
        &crate::environment::Action::Move { target: (boar.0 + 1, boar.1, 0) },
        0,
    );
    let here = simulation.population.agents[0].state.position;
    let apart = (here.0 - boar.0).abs().max((here.1 - boar.1).abs());
    assert!(apart <= Simulation::A_BEASTS_GROUND, "a starving man stopped {apart} paces off, short of his supper");
}

/// And somebody losing health to hunger who is not starving, because a root
/// a day keeps their gut from emptying: six people wasted for weeks a cell
/// off a pit under a bear's ground and starved there (#447).
#[test]
fn somebody_wasting_walks_into_a_beasts_ground() {
    let mut simulation = one_person_beside("boar", 30);
    simulation.population.agents[0].state.health = 100.0;
    {
        let body = &mut simulation.population.agents[0].state.physiology;
        body.reserve = body.reserve_capacity * 0.2;
        body.eat(1.0, 1.0);
    }
    assert!(simulation.population.agents[0].state.physiology.is_wasting());
    assert!(
        !simulation.population.agents[0].state.is_starving(),
        "the fixture wants a body with something in it, which is not starving"
    );
    let boar = simulation.world.animals.get_all()[0].position;
    simulation.population.agents[0].state.position = (boar.0 - 10, boar.1, 0);
    simulation.execute_action(
        &crate::environment::Action::Move { target: (boar.0 + 1, boar.1, 0) },
        0,
    );
    let here = simulation.population.agents[0].state.position;
    let apart = (here.0 - boar.0).abs().max((here.1 - boar.1).abs());
    assert!(apart <= Simulation::A_BEASTS_GROUND, "a man eating himself stopped {apart} paces off, short of his supper");
}

/// And somebody down to the last of their water, for the same reason: two
/// people died of thirst three cells from a stream with a boar's ground
/// between (#376).
#[test]
fn somebody_dying_of_thirst_walks_into_a_beasts_ground() {
    let mut simulation = one_person_beside("boar", 30);
    simulation.population.agents[0].state.health = 100.0;
    simulation.population.agents[0].state.physiology.hydration = 0.1;
    let boar = simulation.world.animals.get_all()[0].position;
    simulation.population.agents[0].state.position = (boar.0 - 10, boar.1, 0);
    simulation.execute_action(
        &crate::environment::Action::Move { target: (boar.0 + 1, boar.1, 0) },
        0,
    );
    let here = simulation.population.agents[0].state.position;
    let apart = (here.0 - boar.0).abs().max((here.1 - boar.1).abs());
    assert!(apart <= Simulation::A_BEASTS_GROUND, "a man dying of thirst stopped {apart} paces off");
}

/// Somebody who has covered up is let be by a beast that only wants them off
/// its ground (#432). It charged a person too tired to run who had covered
/// up in a mammoth's ground twice more where they lay (#431).
#[test]
fn a_beast_lets_up_on_somebody_who_has_covered_up() {
    for kind in ["bear", "boar", "mammoth"] {
        let mut simulation = one_person_beside(kind, 30);
        let now = simulation.current_turn;
        simulation.population.agents[0].state.covered_up_at = Some(now);
        assert_eq!(struck_in(&mut simulation, 40), 0, "a {kind} charged somebody who had covered up");
    }
}

/// For as long as they stay down. Half an hour on, a cover-up nobody has
/// renewed is not one, and the beast drives them off as before.
#[test]
fn a_cover_up_long_over_is_charged_again() {
    for kind in ["bear", "boar", "mammoth"] {
        let mut simulation = one_person_beside(kind, 30);
        simulation.current_turn = 10 * crate::environment::seasons::MINUTES_PER_TURN;
        simulation.population.agents[0].state.covered_up_at = Some(0);
        assert!(struck_in(&mut simulation, 40) > 0, "a {kind} let up on a cover-up long over");
    }
}

/// Freezing beaten down is covering up; freezing whole is fright, and goes
/// on the record as nothing (#432).
#[test]
fn freezing_beaten_down_is_what_covering_up_is() {
    let mut simulation = one_person_beside("mammoth", 30);
    simulation.population.agents[0].traits = crate::core::TraitSet::new();
    simulation.population.agents[0].state.health = 30.0;
    simulation.population.agents[0].state.an_open_wound = 0.6;
    simulation.execute_action(&crate::environment::Action::Freeze, 0);
    assert_eq!(
        simulation.population.agents[0].state.covered_up_at,
        Some(simulation.current_turn)
    );

    let mut simulation = one_person_beside("mammoth", 30);
    simulation.population.agents[0].state.an_open_wound = 0.0;
    simulation.execute_action(&crate::environment::Action::Freeze, 0);
    assert_eq!(simulation.population.agents[0].state.covered_up_at, None);
}

/// Covered up, a person gets their breath back, and with it the legs to
/// break off (#433). Covering up at nothing used to be a corner nobody left:
/// freezing cost stamina and gave none back.
#[test]
fn covered_up_a_person_gets_the_legs_to_go() {
    let mut simulation = one_person_beside("mammoth", 30);
    simulation.population.agents[0].traits = crate::core::TraitSet::new();
    simulation.population.agents[0].state.health = 30.0;
    simulation.population.agents[0].state.an_open_wound = 0.6;
    simulation.population.agents[0].state.energy = 0.0;
    assert!(!simulation.population.agents[0].could_i_run_at_all(Simulation::NOTHING_LEFT));

    let mut minutes = 0;
    while !simulation.population.agents[0].could_i_run_at_all(Simulation::NOTHING_LEFT) {
        let done = simulation.execute_action(&crate::environment::Action::Freeze, 0);
        assert_eq!(done.energy_cost, 0.0, "lying still costs nothing");
        minutes += 1;
        assert!(minutes <= crate::environment::seasons::MINUTES_PER_TURN, "still no legs after half an hour");
    }
}

/// Frozen with fright, whole and with something left in them, it is not
/// resting: freezing costs what it did. (With nothing left, it is covering
/// up, and is rest: `threat_tests::covering_up_with_nothing_left_is_rest`,
/// #456.)
#[test]
fn freezing_whole_is_not_rest() {
    let mut simulation = one_person_beside("mammoth", 30);
    simulation.population.agents[0].state.an_open_wound = 0.0;
    simulation.population.agents[0].state.energy = 20.0;
    let done = simulation.execute_action(&crate::environment::Action::Freeze, 0);
    assert!(done.energy_cost > 0.0);
    assert_eq!(simulation.population.agents[0].state.energy, 20.0);
    assert_eq!(simulation.population.agents[0].state.covered_up_at, None);
}

/// A bear beside a person standing on a pit of food, and the person losing
/// health to hunger with nothing to eat about them: the bear's pit on smooth
/// seed 19 (#449).
fn wasting_on_a_pit_beside_a_bear() -> Simulation {
    use crate::agents::InventoryItem;
    use crate::world::{Belongs, Pit, Position};

    let mut simulation = one_person_beside("bear", 30);
    simulation.population.agents[0].state.life_stage = LifeStage::Adult;
    simulation.world.climate.calendar.day_of_year = 340;
    {
        let body = &mut simulation.population.agents[0].state.physiology;
        body.reserve = body.reserve_capacity * 0.2;
    }
    assert!(simulation.population.agents[0].state.physiology.is_wasting());
    let ids: Vec<String> = simulation.population.agents[0].inventory.get_all_items().keys().cloned().collect();
    for id in ids {
        let n = simulation.population.agents[0].inventory.get_item(&id).map(|it| it.quantity).unwrap_or(0);
        simulation.population.agents[0].inventory.remove_item(&id, n);
    }

    let here = simulation.population.agents[0].state.position;
    let mut buried = InventoryItem::new_with_weight("food".to_string(), 150, 0.5);
    buried.food_data = simulation.food_database.create_food_data(&crate::world::ItemType::Food, 0);
    let mut pit = Pit { gnawed: 0, last_opened: None,
        where_it_is: Position::new(here.0, here.1),
        holds: Vec::new(),
        covered: true,
        dug: 0,
        belongs: Belongs::ToNobody,
    };
    pit.put_in(buried);
    simulation.world.pits.push(pit);
    simulation.population.agents[0].memory.remember_how_much_is_there(
        crate::core::memory::SpatialMemoryType::Storage,
        here,
        150,
    );
    simulation
}

/// Somebody losing health to hunger, on a pit with food in it, takes some
/// before running from the bear. On smooth seed 19 a man walked onto a pit
/// under a bear's ground 193 times and took from it once, running each time
/// and coming back within the half hour to be struck (#449).
#[test]
fn somebody_desperate_grabs_the_food_before_they_run() {
    let mut simulation = wasting_on_a_pit_beside_a_bear();
    let bear = simulation.world.animals.get_all()[0].position;
    let run = crate::environment::Action::FleeFrom { away_from: (bear.0, bear.1, 0) };

    let done = simulation.grab_it_and_run(0, run.clone());
    assert!(matches!(done, crate::environment::Action::PickUp { .. }), "they ran from a full pit: {done:?}");

    // And with it in the pack, the next decision is the run.
    let result = simulation.execute_action(&done, 0);
    assert!(result.success, "the grab failed: {:?}", result.message);
    let then = simulation.grab_it_and_run(0, run);
    assert!(matches!(then, crate::environment::Action::FleeFrom { .. }), "they stayed for more: {then:?}");
}

/// Somebody not losing health to hunger runs as before.
#[test]
fn somebody_fed_runs_from_the_pit() {
    let mut simulation = wasting_on_a_pit_beside_a_bear();
    {
        let body = &mut simulation.population.agents[0].state.physiology;
        body.reserve = body.reserve_capacity * 0.9;
    }
    let bear = simulation.world.animals.get_all()[0].position;
    let run = crate::environment::Action::FleeFrom { away_from: (bear.0, bear.1, 0) };
    let done = simulation.grab_it_and_run(0, run);
    assert!(matches!(done, crate::environment::Action::FleeFrom { .. }), "somebody fed stopped to dig: {done:?}");
}

/// Only a run gives way to the grab: covering up is left alone.
#[test]
fn covering_up_is_not_given_up_for_the_pit() {
    let mut simulation = wasting_on_a_pit_beside_a_bear();
    let done = simulation.grab_it_and_run(0, crate::environment::Action::Freeze);
    assert!(matches!(done, crate::environment::Action::Freeze), "{done:?}");
}

/// On the half-hour clock an action is charged the whole of its price, the
/// half hour it is priced at, after a walk as before it.
#[test]
fn the_half_hour_clock_charges_an_action_whole() {
    let simulation = one_person_alone();
    let mut state = simulation.population.agents[0].state.clone();
    state.deciding_by_the_minute = false;
    state.minutes_left_this_turn = MINUTES_PER_TURN as f32;
    assert_eq!(Simulation::its_share_of_the_half_hour(&state), 1.0);
    state.minutes_left_this_turn = 12.0;
    assert_eq!(Simulation::its_share_of_the_half_hour(&state), 1.0);
}

/// On the minute clock an action is charged for the minute it has (#453).
#[test]
fn the_minute_clock_charges_an_action_its_minute() {
    let simulation = one_person_alone();
    let mut state = simulation.population.agents[0].state.clone();
    state.deciding_by_the_minute = true;
    state.minutes_left_this_turn = 1.0;
    let share = Simulation::its_share_of_the_half_hour(&state);
    assert!((share - 1.0 / MINUTES_PER_TURN as f32).abs() < 1e-6, "{share}");
    state.minutes_left_this_turn = 0.0;
    assert_eq!(Simulation::its_share_of_the_half_hour(&state), 0.0);
}

/// Somebody a polar bear has run down, with it three paces off: they cover
/// up a minute at a time for as long as it is there (#437).
fn run_down_beside_a_polar_bear() -> Simulation {
    let mut world = an_empty_country();
    world.spawn_animal("polar_bear".to_string(), (30, 33)).expect("it should spawn");
    let mut population = Population::new();
    population.spawn_agent(AgentConfig::default());
    let mut simulation = Simulation::new(world, population);
    let agent = &mut simulation.population.agents[0];
    agent.state.position = (30, 30, 0);
    agent.state.now_this_many_years_old(30);
    agent.state.chased_by = Some("polar_bear".to_string());
    agent.state.chased_at = Some(0);
    simulation
}

/// A half hour taken a minute at a time is charged as one half hour of what
/// was done in it, not one for every minute. Thirty minutes covered up are a
/// half hour of covering up; they were charged as thirty (#453).
#[test]
fn a_half_hour_decided_by_the_minute_is_charged_as_one() {
    let a_half_hour_covered_up = run_down_beside_a_polar_bear()
        .execute_action(&crate::environment::Action::Freeze, 0)
        .energy_cost;
    assert!(a_half_hour_covered_up > 0.0);

    let mut simulation = run_down_beside_a_polar_bear();
    let mut seen = false;
    for _ in 0..4 {
        let minutes = simulation.minutes_spent_in_danger;
        let froze = simulation.actions_taken.get("Freeze").copied().unwrap_or(0);
        simulation.take_a_turn();
        let minutes = simulation.minutes_spent_in_danger - minutes;
        let froze = simulation.actions_taken.get("Freeze").copied().unwrap_or(0) - froze;
        if minutes == MINUTES_PER_TURN as u64 && froze == MINUTES_PER_TURN as u64 {
            let charged = simulation.population.agents[0].state.effort_this_turn;
            assert!(
                (charged - a_half_hour_covered_up).abs() < 1e-4,
                "thirty minutes covered up were charged {charged}, and a half hour of it costs {a_half_hour_covered_up}"
            );
            seen = true;
        }
    }
    assert!(seen, "nobody spent a whole half hour covered up a minute at a time");
}

/// What one Sleep gave back: energy, fatigue, sleep debt, and the Rest drive.
fn what_a_sleep_gives_back(on_the_minute: bool, duration: u32) -> (f32, f32, f32, f32) {
    let mut simulation = one_person_alone();
    {
        let agent = &mut simulation.population.agents[0];
        agent.state.energy = 20.0;
        agent.fatigue.level = 80.0;
        agent.fatigue.sleep_debt = 8.0;
        agent.state.deciding_by_the_minute = on_the_minute;
        agent.state.minutes_left_this_turn = if on_the_minute { 1.0 } else { MINUTES_PER_TURN as f32 };
    }
    let result = simulation.execute_action(&crate::environment::Action::Sleep { duration }, 0);
    let agent = &simulation.population.agents[0];
    let rest = result.drive_changes.get(&crate::core::DriveType::Rest).copied().unwrap_or(0.0);
    (agent.state.energy - 20.0, 80.0 - agent.fatigue.level, 8.0 - agent.fatigue.sleep_debt, -rest)
}

/// A sleep decided on the minute clock gives back the minute it has, not
/// its whole length: a thirtieth of a half hour's sleep, however long a
/// sleep was chosen. It gave back all of a ten-turn sleep every minute
/// (#453, #455). On the half-hour clock a sleep gives back what it did.
#[test]
fn a_sleep_on_the_minute_clock_gives_back_its_minute() {
    let a_half_hour = what_a_sleep_gives_back(false, 1);
    assert!(a_half_hour.0 > 0.0 && a_half_hour.1 > 0.0 && a_half_hour.2 > 0.0 && a_half_hour.3 > 0.0);

    let a_minute = what_a_sleep_gives_back(true, 10);
    let thirtieth = 1.0 / MINUTES_PER_TURN as f32;
    for (what, minute, half_hour) in [
        ("energy", a_minute.0, a_half_hour.0),
        ("fatigue", a_minute.1, a_half_hour.1),
        ("sleep debt", a_minute.2, a_half_hour.2),
        ("rest", a_minute.3, a_half_hour.3),
    ] {
        assert!(
            (minute - half_hour * thirtieth).abs() < 1e-4,
            "a minute's sleep gave back {minute} of {what}, and a half hour's {half_hour}"
        );
    }

    // And on the half-hour clock, ten turns of sleep are ten turns of it.
    let ten_turns = what_a_sleep_gives_back(false, 10);
    assert!((ten_turns.0 - 10.0 * a_half_hour.0).abs() < 1e-3, "{} against {}", ten_turns.0, a_half_hour.0);
    assert!((ten_turns.2 - 10.0 * a_half_hour.2).abs() < 1e-3, "{} against {}", ten_turns.2, a_half_hour.2);
}

/// And it holds them the minute it has, so they decide again at the next:
/// held for all ten turns they would be asleep five hours with one minute
/// of it given back (#455). Anything else, and a sleep on the half-hour
/// clock, holds them as long as it did.
#[test]
fn a_sleep_on_the_minute_clock_holds_them_its_minute() {
    use crate::environment::Action;
    let simulation = one_person_alone();
    let mut state = simulation.population.agents[0].state.clone();
    let a_sleep = Action::Sleep { duration: 10 };

    state.deciding_by_the_minute = true;
    state.minutes_left_this_turn = 1.0;
    let share = Simulation::its_share_of_the_half_hour(&state);
    assert_eq!(Simulation::how_long_it_holds_them(&a_sleep, &state, share, 0), 1);
    assert_eq!(
        Simulation::how_long_it_holds_them(&Action::Freeze, &state, share, 0),
        crate::agents::AgentState::how_long_this_takes(&Action::Freeze)
    );

    state.deciding_by_the_minute = false;
    state.minutes_left_this_turn = MINUTES_PER_TURN as f32;
    assert_eq!(Simulation::how_long_it_holds_them(&a_sleep, &state, 1.0, 0), 10 * MINUTES_PER_TURN);
}
