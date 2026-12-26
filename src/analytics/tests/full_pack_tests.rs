// src/analytics/tests/full_pack_tests.rs
//! A mouth is not a pack.
//!
//! `Gather: Inventory full - cannot carry more` was the single largest refusal
//! in this model: **139,126 of 199,981, seven in ten of everything anybody was
//! refused**. A good share of it was somebody hungry, standing on a bush,
//! being told they could not carry it - when they were not trying to carry it.
//! Measured at the last look anybody got before they died, 61.5% had no room
//! for another armful, and they died eleven days into a three-week reserve.

use crate::agents::{AgentConfig, InventoryItem, Population};
use crate::core::DriveType;
use crate::environment::Action;
use crate::world::{Position, ResourceNode, ResourceType, World, WorldConfig};

/// Small enough that what is left over cannot hold a handful of food.
const HALF_A_HANDFUL: f32 = crate::agents::provision::WHAT_A_HANDFUL_OF_FOOD_WEIGHS / 2.0;

/// Fill the pack with stone, right up to the limit, so that not one more
/// handful of anything will go in.
///
/// A stack at a time, because `add_item` is all or nothing and an oversized
/// stack is simply refused; and then pebbles, because `take_what_fits` takes
/// as much as fits, and a pack with room for one berry left is not a pack
/// with no room at all.
fn fill_the_pack(simulation: &mut crate::analytics::Simulation, with: &str) {
    for each in [2.0_f32, HALF_A_HANDFUL] {
        while simulation.population.agents[0]
            .inventory
            .weight_capacity_remaining()
            >= each
        {
            let went_in = simulation.population.agents[0]
                .inventory
                .add_item(InventoryItem::new_with_weight(with.to_string(), 1, each));
            if !went_in {
                break;
            }
        }
    }

    let room = simulation.population.agents[0]
        .inventory
        .weight_capacity_remaining();

    assert!(
        room < crate::agents::provision::WHAT_A_HANDFUL_OF_FOOD_WEIGHS,
        "the fixture is meant to leave no room for so much as one berry, got {room}"
    );
    assert!(
        room < crate::analytics::Simulation::what_one_of_these_weighs(ResourceType::Food),
        "the fixture is meant to leave no room for an armful, got {room}"
    );
}

/// One hungry person with a pack full of rocks, standing on a berry patch.
fn a_full_pack_on_a_berry_patch() -> crate::analytics::Simulation {
    a_pack_full_of("stone")
}

/// The same, with the pack full of something the agent is holding rather than
/// something it would put down: nothing here can be set down for a meal.
fn a_pack_of_nothing_but_food_on_a_berry_patch() -> crate::analytics::Simulation {
    a_pack_full_of("meat")
}

/// One hungry person on a berry patch, with a pack full of whatever is named.
fn a_pack_full_of(filler: &str) -> crate::analytics::Simulation {
    let mut world = World::new(WorldConfig::default());

    let mut population = Population::new();
    population.spawn_agent(AgentConfig::default());
    let here = population.agents[0].state.position;

    // The one bush in the country, so that `resources[0]` is the bush and
    // nothing the generator scattered can be the thing that got picked.
    world.resources.clear();
    world.resources.push(ResourceNode::new(
        ResourceType::Food,
        Position::new(here.0, here.1),
        500,
    ));

    let mut simulation = crate::analytics::Simulation::new(world, population);

    fill_the_pack(&mut simulation, filler);

    // And make them hungry enough that a meal is the point.
    if let Some(hunger) = simulation.population.agents[0]
        .drives
        .get_mut(DriveType::Hunger)
    {
        hunger.value = 0.95;
    }

    simulation
}

/// The gather is not refused: what will not go in the pack goes in the mouth.
///
/// The pack here is full of meat, which is to say full of things nobody would
/// put on the grass for a handful of berries. A pack full of stone is a
/// different case and has its own test below: the stone goes down.
#[test]
fn a_hungry_man_with_a_full_pack_eats_where_he_stands() {
    let mut simulation = a_pack_of_nothing_but_food_on_a_berry_patch();

    // One turn first, so the body has a reserve and a stomach to put
    // anything in: `now_a_body_of` runs on the turn, and a fixture that has
    // never turned has a body that has never been sized. The turn is a whole
    // turn, though - he may set something down or eat something in it - so
    // the pack is filled again afterwards, and it is the second filling that
    // the gather is put to.
    simulation.take_a_turn();
    fill_the_pack(&mut simulation, "meat");

    let in_the_belly_before = simulation.population.agents[0]
        .state
        .physiology
        .in_the_stomach();
    let carried_before = simulation.population.agents[0].food_put_by();

    let result = simulation.execute_action(
        &Action::Gather {
            resource_type: "food".to_string(),
        },
        0,
    );

    assert!(
        result.success,
        "a hungry man on a berry patch was refused for want of room: {:?}",
        result.message
    );

    let in_the_belly_after = simulation.population.agents[0]
        .state
        .physiology
        .in_the_stomach();
    let carried_after = simulation.population.agents[0].food_put_by();

    assert!(
        in_the_belly_after > in_the_belly_before,
        "the gather succeeded and nothing went down:          {in_the_belly_before} then {in_the_belly_after}"
    );

    // And it went down rather than into the pack, because there was no room
    // in the pack - which is the whole point.
    assert_eq!(
        carried_after, carried_before,
        "there was no room, so nothing should have been carried off"
    );
}

/// And the decision layer lets him go, rather than refusing before the
/// executor can offer the meal.
#[test]
fn the_gate_lets_a_hungry_man_at_a_bush_he_cannot_carry() {
    let simulation = a_full_pack_on_a_berry_patch();
    let agent = simulation.population.agents[0].clone();

    assert!(
        simulation.could_this_gather_come_to_anything(&agent, agent.state.position, "food"),
        "a full pack stopped the decision before the meal could be offered"
    );
}

/// A full pack still cannot carry stone, hungry or not: only the mouth is
/// exempt from the pack, and only for food.
#[test]
fn a_full_pack_still_cannot_carry_rocks() {
    let mut simulation = a_full_pack_on_a_berry_patch();

    let here = simulation.population.agents[0].state.position;
    simulation.world.resources.push(ResourceNode::new(
        ResourceType::Stone,
        Position::new(here.0, here.1),
        500,
    ));

    let agent = simulation.population.agents[0].clone();
    assert!(
        !simulation.could_this_gather_come_to_anything(&agent, agent.state.position, "stone"),
        "a man with no room took up more stone"
    );
}

/// A pack full of stone makes room for the berries, and the stone stays on
/// the ground where it was set down.
///
/// This is the other half of the same refusal. `Gather: Inventory full` was
/// 139,126 of 199,981 - seven in ten of everything anybody was ever refused -
/// and it was not that these packs were overloaded. They were exactly full,
/// year round, and the carrying invariant has nothing to say about a pack
/// that is exactly full. Fifty-five per cent of that weight was raw material
/// and about one per cent was food.
#[test]
fn a_full_pack_of_stone_makes_room_for_the_berries() {
    let mut simulation = a_full_pack_on_a_berry_patch();

    simulation.take_a_turn();
    fill_the_pack(&mut simulation, "stone");

    let stone_before = simulation.population.agents[0]
        .inventory
        .get_item("stone")
        .map(|item| item.quantity)
        .unwrap_or(0);
    let on_the_ground_before = simulation.world.dropped.len();

    let result = simulation.execute_action(
        &Action::Gather {
            resource_type: "food".to_string(),
        },
        0,
    );

    assert!(
        result.success,
        "a man with a pack of stone was refused the berries: {:?}",
        result.message
    );

    assert!(
        simulation.population.agents[0].food_put_by() > 0,
        "the berries went nowhere: the pack is still all stone"
    );

    let stone_after = simulation.population.agents[0]
        .inventory
        .get_item("stone")
        .map(|item| item.quantity)
        .unwrap_or(0);
    assert!(
        stone_after < stone_before,
        "nothing was set down: {stone_before} stone then {stone_after}"
    );

    assert!(
        simulation.world.dropped.len() > on_the_ground_before,
        "the stone was destroyed rather than set down"
    );
}

/// The gate and the executor weigh a stone the same.
///
/// They did not. The executor charged five for a stone, eight for iron and
/// two for wood, and the gate asked only whether there was one unit of room -
/// so a pack with a unit and a half left passed the gate for stone and was
/// refused by `take_what_fits` the instant the turn was spent, and passed it
/// again the next turn, and the next. Measured over eight seeded world-years,
/// `Gather: Inventory full` came to **241,191 refusals, 79.7% of every
/// refusal in the model**, against 23,293 person-days: ten of the forty-eight
/// turns in everybody's day.
#[test]
fn the_gate_weighs_a_stone_the_same_as_the_pack_does() {
    let mut simulation = a_full_pack_on_a_berry_patch();

    let here = simulation.population.agents[0].state.position;
    simulation.world.resources.push(ResourceNode::new(
        ResourceType::Stone,
        Position::new(here.0, here.1),
        500,
    ));

    // Room for an item and a half, which is a unit and a half - enough for
    // the old gate and never enough for a stone.
    let room_for_no_stone = crate::analytics::Simulation::what_one_of_these_weighs(
        ResourceType::Stone,
    ) - 0.5;
    let load = simulation.population.agents[0].inventory.max_weight - room_for_no_stone;
    // Loaded with real weight rather than by writing the total down: there is
    // no total to write any more, and forging one is what #214 was.
    simulation.population.agents[0]
        .inventory
        .get_all_items_mut()
        .insert(
            "ballast".to_string(),
            crate::agents::InventoryItem::new_with_weight("ballast".to_string(), 1, load),
        );

    let agent = simulation.population.agents[0].clone();
    assert!(
        !simulation.could_this_gather_come_to_anything(&agent, agent.state.position, "stone"),
        "the decision let him set off for a stone he had no room for"
    );

    // And the executor agrees, which is the point: one table, two readers.
    let result = simulation.execute_action(
        &Action::Gather {
            resource_type: "stone".to_string(),
        },
        0,
    );
    assert!(
        !result.success,
        "the executor took a stone the decision said would not fit"
    );
}

/// A man standing on his own larder, with a pack that has room for half a
/// root and not a whole one.
///
/// `room` is what is left in the pack, and it is left as *food*, because
/// `what_i_would_set_down` never offers food or kit - so there is genuinely
/// nothing he could put down to make room, and the gate has to answer on the
/// weight alone.
fn a_starving_man_on_a_pit_of_roots(room: f32) -> crate::analytics::Simulation {
    let mut world = World::new(WorldConfig::default());
    // No bush anywhere: a bush underfoot beats the larder, and rightly, so
    // the country has to be bare for the store branch to be the one on trial.
    world.resources.clear();

    let mut population = Population::new();
    population.spawn_agent(AgentConfig::default());

    let mut simulation = crate::analytics::Simulation::new(world, population);

    // Where he actually ended up, read *after* the world is built rather than
    // before: `Simulation::new` places people, so a position taken at spawn
    // is not where the pit wants digging. The whole point of this fixture is
    // that he is standing on it.
    let here = simulation.population.agents[0].state.position;

    // Roots, at what the model says a root weighs - which is the `_ => 1.0`
    // arm, twice what `WHAT_A_HANDFUL_OF_FOOD_WEIGHS` calls a handful. Taken
    // from the table rather than written down here, so the fixture cannot
    // drift away from the thing it is testing.
    let each = crate::analytics::Simulation::what_one_of_these_weighs(ResourceType::Roots);
    let mut buried = InventoryItem::new_with_weight("roots".to_string(), 150, each);
    buried.food_data = simulation
        .food_database
        .create_food_data(&crate::world::ItemType::Roots, 0);

    let mut pit = crate::world::Pit { gnawed: 0, last_opened: None,
        where_it_is: Position::new(here.0, here.1),
        holds: Vec::new(),
        covered: true,
        dug: 0,
        belongs: crate::world::Belongs::ToNobody,
    };
    pit.put_in(buried);
    simulation.world.pits.push(pit);

    simulation.population.agents[0]
        .memory
        .remember_how_much_is_there(
            crate::core::memory::SpatialMemoryType::Storage,
            (here.0, here.1, 0),
            150,
        );

    // Load the pack with food until exactly `room` is left. The starting kit
    // goes out first, so that what is left is exactly what was put in and
    // there is nothing of somebody else's in the way.
    simulation.population.agents[0]
        .inventory
        .get_all_items_mut()
        .clear();
    let fill = simulation.population.agents[0].inventory.max_weight - room;
    let mut ballast = InventoryItem::new_with_weight("meat".to_string(), 1, fill);
    ballast.food_data = simulation
        .food_database
        .create_food_data(&crate::world::ItemType::Meat, 0);
    simulation.population.agents[0]
        .inventory
        .get_all_items_mut()
        .insert("meat".to_string(), ballast);

    let left = simulation.population.agents[0]
        .inventory
        .weight_capacity_remaining();
    assert!(
        (left - room).abs() < 0.01,
        "the fixture meant to leave {room} of room and left {left}"
    );
    assert!(
        simulation.population.agents[0]
            .what_i_would_set_down()
            .is_none(),
        "the fixture meant to leave him nothing he would put down"
    );

    // Starving, which is what opens a store at all.
    if let Some(hunger) = simulation.population.agents[0]
        .drives
        .get_mut(DriveType::Hunger)
    {
        hunger.value = 1.0;
    }
    simulation.population.agents[0].state.physiology.four_days_without_food();

    simulation
}

/// The gate weighs what is in the pit, not a notional handful.
///
/// It asked `could_i_take_another_handful(WHAT_A_HANDFUL_OF_FOOD_WEIGHS)` - a
/// half - while the executor needed room for a whole unit of the thing, and
/// in `what_one_of_these_weighs` only the generic `Food` is priced at a half.
/// Roots, legumes, greens, nuts, fish, grain and meat all fall through to
/// `_ => 1.0`, and those are four-fifths of what is ever in a pit.
///
/// So a pack with between a half and a whole unit of room passed the gate and
/// was refused by the executor - and because the store branch sits above
/// every drive there is, he spent the turn on it and came back next turn to
/// be refused again. Measured over eight worlds and two years: **264,453
/// refusals of "No room in the pack for what is in the store", 98.7% of every
/// `PickUp` anybody chose.** See #215.
#[test]
fn the_gate_weighs_what_is_in_the_pit_and_not_a_handful() {
    let simulation = a_starving_man_on_a_pit_of_roots(0.75);
    let agent = simulation.population.agents[0].clone();
    let here = agent.state.position;

    if let Some(Action::PickUp { .. }) = simulation.something_out_of_the_store(&agent, here) {
        panic!(
            "he was sent to a pit of roots with room for three-quarters of one: \
             the gate asked about a handful and the store hands out whole roots"
        );
    }
}

/// And with room for a whole root he is sent, and served.
///
/// The other half of the same question: a gate that answers "no" to
/// everything would pass the test above and starve him. What is wanted is
/// that the gate and the executor agree, not that the gate is timid.
#[test]
fn a_man_with_room_for_a_root_is_offered_the_pit_and_gets_one() {
    let mut simulation = a_starving_man_on_a_pit_of_roots(1.5);
    let agent = simulation.population.agents[0].clone();
    let here = agent.state.position;

    let what = simulation.something_out_of_the_store(&agent, here);
    let Some(Action::PickUp { what }) = what else {
        panic!("a starving man standing on a pit of roots with room for one was not offered it: {what:?}");
    };

    let result = simulation.execute_action(&Action::PickUp { what }, 0);
    assert!(
        result.success,
        "the decision sent him to the pit and the executor refused him: {:?}",
        result.message
    );
    assert!(
        simulation.population.agents[0]
            .inventory
            .get_item("roots")
            .is_some_and(|got| got.quantity > 0),
        "the executor said yes and no roots arrived"
    );
}

/// And rot is not ballast.
///
/// The fixture above fills the pack with fresh meat, which is rightly kept.
/// The same pack full of meat that has gone over was kept too, because
/// `what_i_would_set_down` never offered food of any kind - and traced through
/// a settlement's winter that was a man with seventy-eight spoiled legumes and
/// no room, walking between two full pits a pace apart until he starved. What
/// cannot be eaten is the first thing to go. See ISSUES_FOUND #252.
#[test]
fn a_pack_full_of_rot_makes_room_for_the_larder() {
    let mut simulation = a_starving_man_on_a_pit_of_roots(0.5);
    if let Some(meat) = simulation.population.agents[0]
        .inventory
        .get_all_items_mut()
        .get_mut("meat")
    {
        if let Some(ref mut food) = meat.food_data {
            food.freshness = 0.0;
        }
    }

    assert_eq!(
        simulation.population.agents[0].what_i_would_set_down().as_deref(),
        Some("meat"),
        "a stack gone past eating should be the first thing out of the pack"
    );

    let agent = simulation.population.agents[0].clone();
    let here = agent.state.position;
    let what = simulation.something_out_of_the_store(&agent, here);
    let Some(Action::PickUp { what }) = what else {
        panic!("standing on a pit of roots with a pack of rot, he was not offered the pit: {what:?}");
    };

    let result = simulation.execute_action(&Action::PickUp { what }, 0);
    assert!(result.success, "and the executor refused him: {:?}", result.message);
    assert!(
        simulation.population.agents[0]
            .inventory
            .get_item("roots")
            .is_some_and(|got| got.quantity > 0),
        "the rot went and no roots came in"
    );
}

/// And the bush does not grow back what he ate off it.
///
/// `gathering` takes the crop off the node before it asks whether there is
/// anywhere to put it, so everything it does not keep it has to hand back.
/// It hands it back twice. The first `put_it_back(harvested - took)` runs for
/// every gather, carried or not; then the branch for a pack with no room runs
/// its own `put_it_back(harvested - eaten)`, and the one for a thing that is
/// not food runs `put_it_back(harvested)` on top of that.
///
/// On a bush that is standing at its full amount the clamp to `max_amount`
/// hides it entirely, which is why it has gone unseen: the fixtures all build
/// a node with `amount == max_amount`. On a bush anybody has already been at
/// it is food out of nothing - and this is the branch that #236 measured
/// firing on 84% of every armful taken in a settlement, so it is not a corner.
#[test]
fn what_he_ate_where_he_stood_does_not_grow_back_on_the_bush() {
    let mut simulation = a_pack_of_nothing_but_food_on_a_berry_patch();

    simulation.take_a_turn();
    fill_the_pack(&mut simulation, "meat");

    // A bush somebody has already been at, which is what nearly every bush in
    // a settled country is. The clamp to `max_amount` would otherwise absorb
    // the whole of this.
    simulation.world.resources[0].amount = 100;
    let on_the_bush_before = simulation.world.resources[0].amount;

    let result = simulation.execute_action(
        &Action::Gather {
            resource_type: "food".to_string(),
        },
        0,
    );

    assert!(
        result.success,
        "a hungry man on a berry patch was refused for want of room: {:?}",
        result.message
    );

    let on_the_bush_after = simulation.world.resources[0].amount;

    assert!(
        on_the_bush_after < on_the_bush_before,
        "he ate off the bush and the bush did not lose what he ate: \
         {on_the_bush_before} then {on_the_bush_after}"
    );
}

/// The same for a thing nobody can eat, where there is no meal to muddle it.
///
/// A pack with no room for stone gets `Inventory full - cannot carry more`,
/// and the quarry gains a load every time it is asked.
#[test]
fn a_quarry_does_not_gain_stone_from_being_refused() {
    let mut simulation = a_full_pack_on_a_berry_patch();

    let here = simulation.population.agents[0].state.position;
    let mut quarry = ResourceNode::new(ResourceType::Stone, Position::new(here.0, here.1), 500);
    quarry.amount = 100;
    simulation.world.resources.push(quarry);
    let which = simulation.world.resources.len() - 1;

    let on_the_ground_before = simulation.world.resources[which].amount;

    let _ = simulation.execute_action(
        &Action::Gather {
            resource_type: "stone".to_string(),
        },
        0,
    );

    assert!(
        simulation.world.resources[which].amount == on_the_ground_before,
        "a refused gather left more stone in the ground than it found: \
         {on_the_ground_before} then {}",
        simulation.world.resources[which].amount
    );
}

/// The same man on the same bush, fed: not hungry, and his reserve full, so a
/// meal would not be kept. He does not eat it where he stands, and it stays
/// on the bush. Sent to the bush for something else, a person fed with a
/// full pack ate where they stood every time they were sent: 182 times in
/// one afternoon, ten energy a time (#453, #459).
#[test]
fn a_fed_man_with_a_full_pack_leaves_the_bush_be() {
    let mut simulation = a_pack_of_nothing_but_food_on_a_berry_patch();
    simulation.take_a_turn();
    fill_the_pack(&mut simulation, "meat");
    simulation.world.resources[0].amount = 100;

    let agent = &mut simulation.population.agents[0];
    if let Some(hunger) = agent.drives.get_mut(DriveType::Hunger) {
        hunger.value = 0.0;
    }
    agent.state.physiology.reserve = agent.state.physiology.reserve_capacity;
    assert!(
        !crate::analytics::Simulation::would_this_one_eat_it_here(agent),
        "the fixture is meant to be somebody fed"
    );

    let in_the_belly_before = agent.state.physiology.in_the_stomach();
    let carried_before = agent.food_put_by();
    let energy_before = agent.state.energy;

    let result = simulation.execute_action(
        &Action::Gather {
            resource_type: "food".to_string(),
        },
        0,
    );

    assert!(!result.success, "{:?}", result.message);
    let agent = &simulation.population.agents[0];
    assert_eq!(agent.state.physiology.in_the_stomach(), in_the_belly_before);
    assert_eq!(agent.food_put_by(), carried_before);
    assert_eq!(agent.state.energy, energy_before);
    assert_eq!(simulation.world.resources[0].amount, 100, "it stays on the bush");
}

/// Not hungry, but with half his reserve gone, a meal would be kept: he eats
/// it where he stands, as a hungry man does (#459).
#[test]
fn a_man_who_would_keep_the_meal_still_eats_where_he_stands() {
    let mut simulation = a_pack_of_nothing_but_food_on_a_berry_patch();
    simulation.take_a_turn();
    fill_the_pack(&mut simulation, "meat");

    let agent = &mut simulation.population.agents[0];
    if let Some(hunger) = agent.drives.get_mut(DriveType::Hunger) {
        hunger.value = 0.0;
    }
    agent.state.physiology.reserve = agent.state.physiology.reserve_capacity / 2.0;
    assert!(
        crate::analytics::Simulation::would_this_one_eat_it_here(agent),
        "the fixture is meant to be somebody who would keep a meal"
    );
    let in_the_belly_before = agent.state.physiology.in_the_stomach();

    let result = simulation.execute_action(
        &Action::Gather {
            resource_type: "food".to_string(),
        },
        0,
    );

    assert!(result.success, "{:?}", result.message);
    assert!(simulation.population.agents[0].state.physiology.in_the_stomach() > in_the_belly_before);
}

/// Somebody curious, a pack with room for three quarters of a unit, on a
/// patch of berries and a patch of roots. Nobody has fermented fruit, so
/// food is something nobody has tried.
fn curious_beside_berries(and_roots: bool) -> crate::analytics::Simulation {
    let mut world = World::new(WorldConfig::default());
    world.animals.get_all_mut().clear();
    world.resources.clear();
    let mut population = Population::new();
    population.spawn_agent(AgentConfig::default());
    let mut simulation = crate::analytics::Simulation::new(world, population);
    simulation.population.agents[0].state.position = (25, 25, 0);
    let here = Position::new(25, 25);
    simulation.world.resources.push(ResourceNode::new(ResourceType::Food, here, 500));
    if and_roots {
        simulation.world.resources.push(ResourceNode::new(ResourceType::Roots, here, 500));
    }
    let pack = &mut simulation.population.agents[0].inventory;
    pack.get_all_items_mut().clear();
    pack.max_weight = pack.current_weight() + 0.75;
    simulation
}

/// With only the berries, the berries fit, and curiosity sends them (#369).
#[test]
fn curiosity_sends_somebody_for_berries_that_fit() {
    let simulation = curious_beside_berries(false);
    let agent = &simulation.population.agents[0];
    assert_eq!(
        simulation
            .something_nobody_has_tried_within_reach(agent, agent.state.position)
            .as_deref(),
        Some("food")
    );
}

/// With the roots there too, a gather of food takes the roots, a whole unit
/// apiece, and they do not fit: curiosity does not send them. Priced as the
/// berries, at half a unit, it sent them every half hour, and they ate the
/// roots on the spot each time (#459).
#[test]
fn curiosity_does_not_send_somebody_for_food_the_gather_could_not_carry() {
    let simulation = curious_beside_berries(true);
    let (node, _) = simulation
        .the_node_this_gather_takes(0, ResourceType::Food)
        .expect("a gather of food takes something here");
    assert_eq!(
        simulation.world.resources[node].resource_type,
        ResourceType::Roots,
        "the fixture is meant to have the gather take the roots"
    );

    let agent = &simulation.population.agents[0];
    assert_eq!(
        simulation.something_nobody_has_tried_within_reach(agent, agent.state.position),
        None
    );
}

/// Fed, nothing pressing, standing on the bush, with stocking the house with
/// food as the one goal: the goal hunger sets, outliving the hunger. With
/// `full`, the pack is all meat, so nothing in it would go down for berries.
fn fed_and_set_on_stocking_the_house(full: bool) -> crate::analytics::Simulation {
    let mut simulation = a_pack_of_nothing_but_food_on_a_berry_patch();
    simulation.take_a_turn();
    // Nothing they came with, either: a spare point is something that
    // would go down for a handful.
    simulation.population.agents[0].inventory.get_all_items_mut().clear();
    if full {
        fill_the_pack(&mut simulation, "meat");
    }
    simulation.world.resources[0].amount = 100;

    let agent = &mut simulation.population.agents[0];
    for drive in DriveType::all() {
        if let Some(it) = agent.drives.get_mut(drive) {
            it.value = 0.0;
        }
    }
    agent.state.physiology.reserve = agent.state.physiology.reserve_capacity;
    agent.recent_percepts.clear();
    agent.goals.goals.clear();
    agent.goals.add_goal(crate::core::goals::Goal::new_external(
        crate::core::ExternalGoal::StockHouseFood(20),
        0.8,
        0,
    ));
    simulation
}

/// With room in the pack, the goal sends them to the bush.
#[test]
fn the_goal_to_stock_food_sends_somebody_with_room_to_the_bush() {
    let simulation = fed_and_set_on_stocking_the_house(false);
    let agent = simulation.population.agents[0].clone();
    assert!(!simulation.would_this_gather_come_to_nothing(0, "food"));
    let (action, _) = simulation.generate_non_emotional_action(&agent, agent.state.position);
    assert!(
        matches!(&action, Action::Gather { resource_type } if resource_type == "food"),
        "they should go for food, and did {action:?}"
    );
}

/// Fed, with a pack of meat and nothing to set down, the gather would put the
/// berries back on the bush and fail: the goal does not send them. It did,
/// and they were refused 1,107 times in one day by one person (#459).
#[test]
fn the_goal_to_stock_food_does_not_send_somebody_who_could_not_take_any() {
    let simulation = fed_and_set_on_stocking_the_house(true);
    let agent = simulation.population.agents[0].clone();
    assert!(
        !crate::analytics::Simulation::would_this_one_eat_it_here(&agent),
        "the fixture is meant to be somebody fed"
    );
    assert!(simulation.would_this_gather_come_to_nothing(0, "food"));
    let (action, _) = simulation.generate_non_emotional_action(&agent, agent.state.position);
    assert!(
        !matches!(&action, Action::Gather { resource_type } if resource_type == "food"),
        "they should leave the bush be, and did {action:?}"
    );
}

/// Hungry with the same full pack, they would eat it where they stood, so
/// the gather is not for nothing.
#[test]
fn a_gather_somebody_would_eat_comes_to_something() {
    let mut simulation = fed_and_set_on_stocking_the_house(true);
    simulation.population.agents[0].state.physiology.reserve =
        simulation.population.agents[0].state.physiology.reserve_capacity / 2.0;
    assert!(!simulation.would_this_gather_come_to_nothing(0, "food"));
}

/// The seed somebody keeps back is not set down to make room for berries
/// (#481), though what is over it is, and a body over its limit can still
/// put it down.
///
/// Seed is not food, so it went on the grass for a handful of berries like
/// any stone: traced over two years, 95% of all seed grain was set down to
/// make room for food, and nobody had any in the spring to sow (#480).
#[test]
fn the_seed_kept_back_is_not_set_down_for_berries() {
    use crate::agents::Agent;

    let mut simulation = a_full_pack_on_a_berry_patch();
    simulation.take_a_turn();

    // A pack of nothing but the seed this one keeps back, full to the limit
    let kept = simulation.population.agents[0].how_much_seed_i_keep();
    assert!(kept > 0);
    let agent = &mut simulation.population.agents[0];
    agent.inventory.get_all_items_mut().clear();
    let each = agent.inventory.weight_capacity_remaining() / kept as f32;
    agent
        .inventory
        .get_all_items_mut()
        .insert(Agent::SEED.to_string(), InventoryItem::new_with_weight(Agent::SEED.to_string(), kept, each));
    assert!(agent.inventory.weight_capacity_remaining() < HALF_A_HANDFUL, "the fixture is a full pack");

    let agent = &simulation.population.agents[0];
    assert_eq!(agent.what_i_would_set_down_keeping(&[]), None, "the kept seed does not go for food");
    assert_eq!(agent.how_much_of_this_makes_room(Agent::SEED, 1_000.0), 0);
    assert!(!agent.could_i_take_another_handful(each), "and nothing else would make room");
    assert_eq!(
        agent.what_i_would_set_down().as_deref(),
        Some(Agent::SEED),
        "over the limit, the seed can still go (#126)"
    );

    simulation.execute_action(&Action::Gather { resource_type: "food".to_string() }, 0);
    assert_eq!(
        simulation.population.agents[0].how_many_i_have(Agent::SEED),
        kept,
        "gathering berries set the kept seed down"
    );

    // Three over what is kept: those three can go
    let agent = &mut simulation.population.agents[0];
    agent.inventory.get_all_items_mut().clear();
    agent
        .inventory
        .get_all_items_mut()
        .insert(Agent::SEED.to_string(), InventoryItem::new_with_weight(Agent::SEED.to_string(), kept + 3, each));
    let agent = &simulation.population.agents[0];
    assert_eq!(agent.what_i_would_set_down_keeping(&[]).as_deref(), Some(Agent::SEED));
    assert_eq!(agent.how_much_of_this_makes_room(Agent::SEED, 1_000.0), 3, "what is over the kept seed");
}
