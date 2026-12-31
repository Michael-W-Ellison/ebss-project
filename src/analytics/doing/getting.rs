// src/analytics/doing/getting.rs
//! Taking what the country has.
//!
//! Gathering, harvesting, fishing, hunting, what a living beast gives, and
//! digging.
//!
//! One method per `Action` variant, called from the dispatcher in
//! [`super::execute_action`]. The bodies are as they were when all fifty-two
//! lived in one five-thousand-line `match`; what changed is that a verb can
//! now be found, read and altered without scrolling past the other fifty-one.

use super::super::Simulation;
use crate::agents::physiology;
use crate::core::DriveType;
use crate::environment::ActionResult;
use log::debug;
use rand::Rng;

impl Simulation {
    /// Whether somebody who cannot carry what they picked would eat it where
    /// they stand: there is room in them for it, and they are hungry or
    /// would keep the meal (#459). What `Eat` asks of food carried, asked
    /// of food in the hand.
    pub(in crate::analytics) fn would_this_one_eat_it_here(agent: &crate::agents::Agent) -> bool {
        let hungry = agent
            .drives
            .get(DriveType::Hunger)
            .is_some_and(|hunger| hunger.is_active());
        agent.state.physiology.room_for_another_mouthful()
            && (hungry || agent.state.physiology.would_a_sitting_be_banked())
    }

    /// Whether a gather of `named` would pick food this one can neither carry
    /// nor eat: the pack has no room for a handful of what the gather would
    /// take, nothing in it would be set down for food, and they would not
    /// eat it where they stood (#459). The executor would put it back on
    /// the bush and fail. Anything that is not food, or nothing to take at
    /// all, is left to the executor to answer.
    pub(in crate::analytics) fn would_this_gather_come_to_nothing(&self, agent_index: usize, named: &str) -> bool {
        use crate::world::ResourceType;

        let Some(asked) = Self::what_a_gather_asks_for(named) else {
            return false;
        };
        let Some((node, _)) = self.the_node_this_gather_takes(agent_index, asked) else {
            return false;
        };
        let found = match self.world.resources[node].resource_type {
            ResourceType::StrangePlant => ResourceType::Food,
            found => found,
        };
        if Self::edible_item_for(found).is_none() {
            return false;
        }
        let agent = &self.population.agents[agent_index];
        !agent.could_i_take_another_handful(Self::what_one_of_these_weighs(found))
            && !Self::would_this_one_eat_it_here(agent)
    }

    /// Set down what is worth less than food, to make room for food.
    ///
    /// The carrying invariant - `what_nobody_can_carry_any_more` - only fires
    /// on a pack that is *over* its limit, and trims it back to exactly the
    /// limit. So a pack equilibrates at a hundred per cent full and stays
    /// there: measured across a run, packs sat at 97-110% of capacity all
    /// year, **fifty-five per cent raw material by weight and about one per
    /// cent food**, and refused every armful anybody was standing over.
    ///
    /// Being full is not being overloaded, and what to carry is a decision
    /// rather than a law. This is the decision: food is worth more than the
    /// fourth stone, so the stone goes down. What goes down is what
    /// `what_i_would_set_down` ranks - the heaviest thing that is not food,
    /// not a tool this one works with, and not the thing it carries its load
    /// in - and only as much of it as the room wants. It stays where the
    /// agent is standing, to be picked up by them or by anybody else.
    ///
    /// Returns how much room was actually made, which is nothing at all for
    /// somebody whose pack is all food and tools.
    ///
    /// Note what this is *not*: shedding down to a standing reserve, whether
    /// there is anything to pick up or not. That was tried - a blanket
    /// "limit less a day's food" - and cost **five per cent of a settlement's
    /// person-days over 160 worlds**, because a man drops his firewood in the
    /// middle of the moor and goes back for more. This fires only with a crop
    /// in the hand that will not fit, so what goes down goes down beside what
    /// it was swapped for.
    pub(in crate::analytics) fn set_down_what_is_worth_less_than_food(
        &mut self,
        agent_index: usize,
        room_wanted: f32,
    ) -> f32 {
        self.set_down_to_make_room(agent_index, room_wanted, &[])
    }

    /// The same, never putting down anything in `keep`: what a making wants
    /// goes in ahead of what is worth least in the pack, but not ahead of the
    /// rest of what the same making wants.
    pub(in crate::analytics) fn set_down_to_make_room(
        &mut self,
        agent_index: usize,
        room_wanted: f32,
        keep: &[&str],
    ) -> f32 {
        use crate::world::Position;

        let here = {
            let at = self.population.agents[agent_index].state.position;
            Position::new(at.0, at.1)
        };
        let now = self.current_turn;
        let started_with = self.population.agents[agent_index]
            .inventory
            .weight_capacity_remaining();

        loop {
            let room = self.population.agents[agent_index]
                .inventory
                .weight_capacity_remaining();
            let still_wanted = room_wanted - (room - started_with).max(0.0);
            if still_wanted <= 0.0 {
                break;
            }

            let Some(what) = self.population.agents[agent_index].what_i_would_set_down_keeping(keep) else {
                break;
            };

            let how_many =
                self.population.agents[agent_index].how_much_of_this_makes_room(&what, still_wanted);
            if how_many == 0 {
                break;
            }

            let Some(mut down) = self.population.agents[agent_index]
                .inventory
                .get_item(&what)
                .cloned()
            else {
                break;
            };
            down.quantity = how_many;

            self.population.agents[agent_index]
                .inventory
                .remove_item(&what, how_many);
            self.world.somebody_left_this(down, here, now);

            debug!(
                "Agent {} set down {how_many} {what} to make room for food",
                self.population.agents[agent_index].id
            );
        }

        (self.population.agents[agent_index]
            .inventory
            .weight_capacity_remaining()
            - started_with)
            .max(0.0)
    }

    /// What a trip to a food plant brings back.
    ///
    /// A forager strips a bush; they do not pick a single fruit and walk
    /// home. Every edible thing used to come back one at a time - a trip to a
    /// berry patch was one berry, where a trip for flax was already an armful
    /// - so a settlement gathered its whole year one portion at a time and
    /// never had a surplus to store. The Preparedness drive knew perfectly
    /// well it wanted a winter store, `putting_food_by` knew how to bury one,
    /// and there was never anything in a pack to bury.
    ///
    /// What actually limits a trip is what a person can carry, and
    /// `Inventory::add_item` already refuses what will not fit, so this is a
    /// ceiling on the picking and not on the carrying.
    ///
    /// A basket inside the window the thing bears in, and pickings outside
    /// it: a day spent on a hedge in full fruit is not the same day's work as
    /// one spent on a picked-over one.
    ///
    /// One function because it was two: the Gather branch was taught the
    /// armful and the Eat branch was not, which cost a settlement every meal
    /// it ever carried home - see the reasoning on `eating_food`. The same
    /// lesson written down twice and applied once is this document's defect
    /// number three, and the answer to it is to write it down once.
    pub(in crate::analytics) fn what_a_trip_brings_back(
        what: crate::world::ResourceType,
        today: u32,
        rng: &mut rand::rngs::StdRng,
    ) -> u32 {
        if what.is_it_bearing(today) {
            rng.gen_range(8..=14)
        } else {
            rng.gen_range(1..=3)
        }
    }

    /// The node a gather for this would take from, and how far off it is:
    /// the best food patch within foraging reach for a request for food, by
    /// what the trip is worth, and the nearest worthwhile one of anything else.
    ///
    /// Asked by `gathering` to do the gather and by `what_trade_this_asks_for`
    /// to know what it will be done with - a request for food at a carcass is
    /// knife work, not picking (#331).
    pub(in crate::analytics) fn the_node_this_gather_takes(
        &self,
        agent_index: usize,
        resource_type_enum: crate::world::ResourceType,
    ) -> Option<(usize, u32)> {
        use crate::world::{Position, ResourceType};

        let agent = &self.population.agents[agent_index];
        let agent_pos = Position::new(agent.state.position.0, agent.state.position.1);

        // Look for resources within a 25-tile radius. A request for
        // food accepts anything edible, so foraging is not limited to
        // generic berries when grain or fish is what is growing here.
        let gathering_food = resource_type_enum == ResourceType::Food;

        let mut nearest_resource: Option<(usize, u32)> = None;
        let mut best_worth_gathering: f32 = 0.0;
        // What this particular person will accept as food. Everybody
        // takes berries; only somebody who has seen a strange plant
        // eaten and survived will pick one.
        let knows_it_is_food = |resource: &crate::world::ResourceNode| {
            resource.resource_type == ResourceType::StrangePlant
                && self.population.agents[agent_index].is_that_plant_food(resource.kind)
        };

        // And whether this one would put its face in it. The decision
        // layer already leaves the sea alone; this is the same
        // question asked again here, because the executor takes the
        // *nearest* water and a man walking to a stream should not
        // end up at the sea because the sea was closer.
        let would_drink_the_sea =
            self.population.agents[agent_index].would_i_drink_the_sea();
        // And whether it is foul about, to somebody who knows to choose
        // their water (#391), when they know of clean water within reach:
        // with nothing clean to go to, a drink is a drink.
        let fouled = |resource: &crate::world::ResourceNode| {
            self.world
                .how_foul_about((resource.position.x, resource.position.y), Self::WHAT_SEEPS_INTO_WATER)
                > 0.0
        };
        // And clean water is water they would drink: the sea is clean, and
        // somebody who will not drink it has nothing clean to go to. Counting
        // it left a camp passing by the foul spring at its feet for a sea it
        // would not touch, and three of them died of thirst there (#405).
        let salt = |resource: &crate::world::ResourceNode| {
            !would_drink_the_sea
                && self
                    .world
                    .grid
                    .get_tile(&resource.position)
                    .is_some_and(|tile| tile.terrain.is_the_water_salt())
        };
        let passes_by_foul_water = resource_type_enum == ResourceType::Water
            && self.population.agents[agent_index].knows_the_way("clean_water")
            && self
                .nodes_this_one_knows_of(&self.population.agents[agent_index], agent_pos, Self::FORAGE_RADIUS)
                .into_iter()
                .any(|i| {
                    let resource = &self.world.resources[i];
                    resource.resource_type == ResourceType::Water
                        && resource.anything_to_take()
                        && agent_pos.distance_to(&resource.position) <= Self::FORAGE_RADIUS
                        && !fouled(resource)
                        && !salt(resource)
                });
        // A harvest takes the ripe crop it walked to (#465). Bringing a
        // harvest in (#395) walks somebody to the crop and asks for it by its
        // gathered name, which for roots or grain takes only that crop. For
        // berries the name is "food", the one request that takes anything
        // edible, and the best trip in reach always beat a berry: 60,752
        // times somebody standing on a ripe berry field had a food patch
        // chosen for them, and never that field.
        //
        // Only a harvest: when the harvest rule would bring in a crop right
        // here, it is that crop. Anybody else standing on a field, hungry or
        // not yet minding the season, weighs the trip as before. Taking the
        // crop underfoot for every request for food put the stands near
        // home out of mind: sparing harvests fell from 953,016 to 211,308
        // and cuts to the stool by half, in every one of 80 runs.
        if gathering_food
            && self
                .a_harvest_to_bring_in(agent, agent.state.position)
                .is_some_and(|(at, _)| at == agent_pos)
        {
            let underfoot = self
                .nodes_this_one_knows_of(&self.population.agents[agent_index], agent_pos, 0)
                .into_iter()
                .filter(|&i| {
                    let resource = &self.world.resources[i];
                    resource.position == agent_pos
                        && resource.on_a_field
                        && resource.ripe_stand > 0
                        && resource.anything_to_take()
                        && Self::edible_item_for(resource.resource_type).is_some()
                })
                .max_by_key(|&i| self.world.resources[i].what_can_be_taken());
            if let Some(i) = underfoot {
                return Some((i, 0));
            }
        }

        let a_drink_this_one_would_take = |resource: &crate::world::ResourceNode| {
            if resource.resource_type != ResourceType::Water {
                return true;
            }
            if passes_by_foul_water && fouled(resource) {
                return false;
            }
            !salt(resource)
        };

        for i in self.nodes_this_one_knows_of(
            &self.population.agents[agent_index],
            agent_pos,
            Self::FORAGE_RADIUS,
        ) {
            let resource = &self.world.resources[i];
            let matches_request = (resource.resource_type == resource_type_enum
                || (gathering_food
                    && (Self::edible_item_for(resource.resource_type).is_some()
                        || knows_it_is_food(resource))))
                && a_drink_this_one_would_take(resource);

            if matches_request && resource.anything_to_take() {
                let distance = agent_pos.distance_to(&resource.position);
                if distance <= Self::FORAGE_RADIUS {
                    // A trip for food is worth what it brings back.
                    //
                    // The same reckoning the Eat branch makes: leaf is
                    // worth a quarter of ordinary forage and a root
                    // more than one, so a root patch across the meadow
                    // fills a pack that a nearer patch of greens does
                    // not. Anything that is not food is picked by
                    // nearness as before - a request for wood wants
                    // the nearest wood.
                    let worth = if gathering_food {
                        let energy = Self::edible_item_for(resource.resource_type)
                            .and_then(|kind| self.food_database.get(&kind))
                            .map(|t| t.base_nutrition.energy)
                            .unwrap_or(physiology::ENERGY_OF_ORDINARY_FOOD)
                            * Self::portions_in_one_off(resource.resource_type);
                        let costs = crate::agents::provision::what_foraging_costs(
                            distance,
                            physiology::how_much_work_this_food_is(energy),
                        );
                        Self::what_this_patch_is_worth(
                            energy,
                            resource.amount,
                            distance,
                            costs,
                        )
                    } else {
                        // A request for wood wants the nearest wood,
                        // but not the last stick of it: a seam with
                        // something in it beats one with a scraping.
                        let standing =
                            (resource.amount as f32).min(Self::AS_MUCH_AS_ONE_TRIP_TAKES);
                        standing / (distance as f32 + 1.0)
                    };

                    if worth > best_worth_gathering {
                        best_worth_gathering = worth;
                        nearest_resource = Some((i, distance));
                    }
                }
            }
        }

        nearest_resource
    }

    /// `Action::Gather`.
    pub(in crate::analytics) fn gathering(&mut self, resource_type: &String, agent_index: usize, rng: &mut rand::rngs::StdRng, turn_now: u32) -> ActionResult {
        use crate::world::ResourceType;
        use crate::agents::InventoryItem;

        let resource_type_enum = Self::what_a_gather_asks_for(resource_type);

        if resource_type_enum.is_none() {
            return ActionResult::failure(format!("Unknown resource type: {}", resource_type));
        }
        let resource_type_enum = resource_type_enum.unwrap();

        let nearest_resource = self.the_node_this_gather_takes(agent_index, resource_type_enum);

        if let Some((resource_index, _)) = nearest_resource {
            // The harvested node may be an edible substitute for a
            // generic food request, so classify by what was found.
            // A strange plant somebody has established is food is
            // food from here on: it goes in the pack and feeds people
            // like anything else that grows.
            let resource_type_enum = match self.world.resources[resource_index].resource_type
            {
                ResourceType::StrangePlant => ResourceType::Food,
                found => found,
            };

            // What an ordinary pair of hands brings back in a trip
            let today = self.world.climate.calendar.day_of_year;
            let ordinary = match resource_type_enum {
                ResourceType::Wood => rng.gen_range(1..=3),
                // An armful at a time, like wood: a garment's worth of
                // flax one stem per trip is a week's work
                ResourceType::Flax | ResourceType::Cotton => rng.gen_range(1..=3),
                ResourceType::Stone => rng.gen_range(1..=2),
                // A few nodules picked out of the gravel (#373)
                ResourceType::Flint => rng.gen_range(2..=4),
                ResourceType::Iron => 1,

                // Food by the armful too, which is the whole of
                // whether a settlement can lay anything by.
                //
                // Every edible thing came back one at a time: a trip
                // to a berry patch was one berry, where a trip for
                // flax was already an armful on exactly the reasoning
                // written above it. A forager strips a bush, they do
                // not pick a single fruit and walk home, and a day
                // that brings back a third of a meal cannot feed
                // anybody, let alone put anything by for a winter. A
                // settlement gathered its whole year one portion at a
                // time and never had a surplus to store: the
                // Preparedness drive knew perfectly well it wanted a
                // winter store, `putting_food_by` knew how to bury
                // one, and there was never anything in a pack to bury.
                //
                // What actually limits a trip is what a person can
                // carry, and `Inventory::add_item` already refuses
                // what will not fit - so this is a ceiling on the
                // picking, not on the carrying.
                //
                // And a basket rather than an armful inside the window
                // the thing actually bears in, which is what
                // `what_a_trip_brings_back` weighs. This is the whole
                // margin a settlement has: at an armful a trip, a band
                // spending three quarters of its turns on food could
                // feed itself and never bank a winter.
                ResourceType::Food
                | ResourceType::Greens
                | ResourceType::Roots
                | ResourceType::Nuts
                | ResourceType::Legumes
                | ResourceType::Grain
                | ResourceType::Herbs => {
                    Self::what_a_trip_brings_back(resource_type_enum, today, rng)
                }

                // A carcass is cut, not picked, and the edge is the
                // trade's - see `trade_for_gathering`.
                ResourceType::Meat => Self::JOINTS_A_TURN_OF_CUTTING_TAKES,

                _ => 1,
            };

            // And what these particular hands make of it. The comment
            // here used to say "based on resource type and skill" and
            // the skill was not consulted: a lifetime of farming
            // brought back exactly what a first day did. A practised
            // hand knows which plants are worth stripping and how to
            // take a crop without ruining what is left, and brings
            // back up to twice what a beginner does.
            let trade = Self::trade_for_gathering(resource_type_enum);
            let hand = self.population.agents[agent_index].skills.hand_for(trade);

            // And what he has in his hands while he does it. A stone
            // axe was, until now, a thing an agent counted and nothing
            // else: a man carrying one felled timber at exactly the
            // rate of a man with his bare hands.
            //
            // The *yield* channel, which is blind to how worn the tool is: a
            // better edge wastes less of what it takes, and a blunt one takes
            // just as much but takes longer about it. What being blunt costs
            // is charged below, against what the trip costs to make.
            let tool = self.population.agents[agent_index].how_much_my_tools_bring_back(trade);

            // And how fast the same pair of hands gets through it, which is
            // where a worn edge tells. "An agent can slowly gather reeds by
            // hand but gathers them faster with a flint knife. The more
            // durable (sharper) the knife, the faster the gathering." A turn
            // is a fixed slice of a day in this model and has no clock inside
            // it, so the only currency "faster" has here is what the trip
            // takes out of a body - and until now a gathering trip cost a
            // flat ten whether the agent stripped the bush with a fresh flake
            // or with its fingernails.
            let how_fast_it_goes = self.population.agents[agent_index]
                .how_fast_my_tools_make_this_go(trade);

            // And how old the hands are. A six-year-old strips a bush at
            // three tenths of what his father does, which is the working half
            // of `what_a_body_this_age_can_do` - and until now a child
            // gathered exactly what a grown man gathered while eating a fifth
            // as much.
            let years = self.population.agents[agent_index].state.what_i_can_do_for_my_age();

            let worth = ordinary as f32 * hand * tool * years;

            // Carry the fraction as a chance rather than rounding it
            // away, so that a small difference in skill still tells
            // over a season of trips
            let whole = worth.floor();
            let harvest_amount =
                (whole as u32) + u32::from(rng.gen::<f32>() < worth - whole);
            let harvest_amount = harvest_amount.max(1);

            // A look at the crop before it is picked, which is when a man can
            // see how heavy it stands
            self.looking_at_the_crop(agent_index, resource_index);

            // Taken sparingly from a stand somebody comes back to, if they
            // know to (#380): a quarter of what stands is left, and the stand
            // is the better kept for it
            let sparing = self.would_this_one_harvest_sparingly(agent_index, resource_index);
            let (harvest_amount, sparing) = if sparing {
                let node = &self.world.resources[resource_index];
                let leave = (node.amount as f32 * crate::world::ResourceNode::WHAT_A_SPARING_HARVEST_LEAVES).ceil() as u32;
                let spared = harvest_amount.min(node.amount.saturating_sub(leave));
                if spared > 0 { (spared, true) } else { (harvest_amount, false) }
            } else {
                (harvest_amount, false)
            };
            let a_stand_near_home = self.is_this_a_stand_near_home(agent_index, resource_index);
            let wood_near_home = self.is_this_wood_near_home(agent_index, resource_index);
            let to_the_stool = wood_near_home && self.population.agents[agent_index].knows_the_way("coppice");
            let dry_by_water =
                a_stand_near_home && self.would_a_ditch_water_this(&self.world.resources[resource_index]);
            let on_burnt_ground =
                self.world.resources[resource_index].burnt >= Self::BURNT_WITHIN_THE_YEAR;

            // Harvest resource
            let where_it_grew = self.world.resources[resource_index].position;
            let killed_on = self.world.resources[resource_index].killed_on;
            // Read before the harvest: an emptied stand is taken up
            // (`did_that_empty_it`) and its index goes to another node
            let sown_by = self.world.resources[resource_index].sown_by;
            // A ripe field crop, which seed can be saved off: what it was bred
            // from, and whether it stood full, which is the stand somebody
            // choosing would save from (#396, #397)
            let off_a_field = self.world.resources[resource_index].on_a_field;
            let sown_thin_by = self.world.resources[resource_index].sown_thin_by;
            let seed_off_it = {
                let node = &self.world.resources[resource_index];
                (node.on_a_field && node.ripe_stand > 0 && node.resource_type == ResourceType::Grain).then(|| {
                    let full = node.how_heavy_a_crop_it_carries(
                        self.world.grid.what_it_yields_here_for(&node.position, node.resource_type),
                    );
                    (node.bred, full > 0 && node.ripe_stand >= full)
                })
            };
            let harvested = {
                let node = &mut self.world.resources[resource_index];
                let taken = node.harvest(harvest_amount);
                if sparing && taken > 0 {
                    node.tended = (node.tended + crate::world::ResourceNode::WHAT_A_SPARING_HARVEST_KEEPS).min(1.0);
                    self.world.sparing_harvests += 1;
                }
                // Cut back to the stool, by somebody who knows to, near home
                // (#382)
                if to_the_stool && taken > 0 {
                    node.coppiced = (node.coppiced + crate::world::ResourceNode::WHAT_A_CUT_TO_THE_STOOL_DOES).min(1.0);
                    self.world.cuts_to_the_stool += 1;
                }

                // A spring down to its springline still gives a drink:
                // you take it from the water coming out of the ground
                // rather than from the pool, so the pool does not move
                // and nobody is turned away from a running spring.
                if taken == 0 {
                    node.a_mouthful_from_the_flow()
                } else {
                    taken
                }
            };
            self.world.did_that_empty_it(resource_index);

            // What everybody standing here can see about this patch.
            // Stripping the last of something is not a private fact:
            // whoever is near enough watches the ground go bare, and
            // that is what stops a settlement walking back to it every
            // morning for the rest of the season.
            // Nothing left a hand can take: bare, or a field whose harvest is in
            let picked_out = !self.world.resources[resource_index].anything_to_take();
            let now = self.current_turn;
            if harvested > 0 {
                self.population.agents[agent_index]
                    .exploration_knowledge
                    .found_some_at(where_it_grew);

                // **And he has now had it out of the ground here.**
                //
                // The firmest of the three footings a map memory can stand
                // on, and the only one earned with the hands: watching is not
                // using, and using a kind of stuff is not working a bank. The
                // specification gives this three years and another for every
                // trip back, against a year for knowing what the stuff is for
                // and a week for having watched somebody else. See
                // `core::memory::HowIKnow`.
                //
                // A man who walks onto a patch and strips it without ever
                // having filed it has nothing to promote, which is the
                // ordinary case and why this says nothing about failure.
                let kind = if Self::edible_item_for(resource_type_enum).is_some() {
                    crate::core::memory::SpatialMemoryType::Food
                } else {
                    crate::core::memory::SpatialMemoryType::Resource
                };
                self.population.agents[agent_index]
                    .memory
                    .i_have_worked_this_place(kind, (where_it_grew.x, where_it_grew.y, 0));
            }
            if picked_out {
                for watcher in self.population.agents.iter_mut() {
                    if !watcher.state.is_alive {
                        continue;
                    }
                    let paces = (watcher.state.position.0 - where_it_grew.x)
                        .abs()
                        .max((watcher.state.position.1 - where_it_grew.y).abs());
                    if paces <= Self::CLOSE_ENOUGH_TO_SEE_IT_COME_UP {
                        watcher
                            .exploration_knowledge
                            .found_none_at(where_it_grew, now);
                    }
                }
            }

            // Coming back to the same stands near home, season after season,
            // is how anybody notices that the ones not stripped come back best
            // (#380)
            if harvested > 0 && a_stand_near_home {
                let agent = &mut self.population.agents[agent_index];
                agent.skills.made_one(crate::agents::Agent::A_STAND_NEAR_HOME_GATHERED);
                if agent.skills.times_made(crate::agents::Agent::A_STAND_NEAR_HOME_GATHERED)
                    >= crate::agents::Agent::RETURNS_BEFORE_SPARING
                    && agent.it_comes_to_me("know:selective_harvest", crate::agents::Agent::RETURNS_BEFORE_SPARING)
                {
                    debug!("Agent {} thought of leaving the young plants standing", agent.id);
                }
            }

            // Coming back to cut the same wood near home is how anybody sees
            // the stumps sprout, and thinks to cut to the stool (#382)
            if harvested > 0 && wood_near_home {
                let agent = &mut self.population.agents[agent_index];
                agent.skills.made_one(crate::agents::Agent::WOOD_CUT_NEAR_HOME);
                if agent.skills.times_made(crate::agents::Agent::WOOD_CUT_NEAR_HOME)
                    >= crate::agents::Agent::CUTS_BEFORE_COPPICING
                    && agent.it_comes_to_me("know:coppice", crate::agents::Agent::CUTS_BEFORE_COPPICING)
                {
                    debug!("Agent {} thought of cutting to the stool", agent.id);
                }
            }

            // Gathering often enough from stands near home on dry ground, with
            // the water right there, is how anybody thinks to lead it to them
            // (#383)
            if harvested > 0 && dry_by_water {
                let agent = &mut self.population.agents[agent_index];
                agent.skills.made_one(Self::GATHERED_DRY_BY_WATER);
                if agent.skills.times_made(Self::GATHERED_DRY_BY_WATER) >= Self::GATHERED_DRY_BY_WATER_BEFORE_DITCHING
                    && agent.it_comes_to_me("do:DigDitch", Self::GATHERED_DRY_BY_WATER_BEFORE_DITCHING)
                {
                    debug!("Agent {} thought of leading the water to the stands", agent.id);
                }
            }

            // Gathering often enough where a fire went over, in the flush that
            // came up after, is how anybody thinks to set one (#381)
            if harvested > 0 && on_burnt_ground {
                let agent = &mut self.population.agents[agent_index];
                agent.skills.made_one(Self::GATHERED_ON_BURNT_GROUND);
                if agent.skills.times_made(Self::GATHERED_ON_BURNT_GROUND) >= Self::BURNT_GROUND_GATHERED_BEFORE_BURNING
                    && agent.it_comes_to_me("do:BurnOff", Self::BURNT_GROUND_GATHERED_BEFORE_BURNING)
                {
                    debug!("Agent {} thought of setting the dry growth alight", agent.id);
                }
            }

            // What a stand you sowed yourself teaches: that sowing on purpose
            // works (Stage 1), and, often enough, that the ground could be
            // broken for it (Stage 2, `GATHERED_FROM_SOWN_BEFORE_GARDENS`).
            if harvested > 0 && sown_by == Some(self.population.agents[agent_index].id) {
                let agent = &mut self.population.agents[agent_index];
                agent
                    .practices
                    .record_outcome(crate::agents::practices::Practice::Sowing, true);
                agent.skills.made_one(crate::agents::Agent::A_SOWN_STAND_GATHERED);
                if agent.skills.times_made(crate::agents::Agent::A_SOWN_STAND_GATHERED)
                    >= crate::agents::Agent::GATHERED_FROM_SOWN_BEFORE_GARDENS
                    && agent.knows_how_to_do("ScatterSeed")
                    && agent.it_comes_to_me("do:TillSoil", crate::agents::Agent::GATHERED_FROM_SOWN_BEFORE_GARDENS)
                {
                    agent
                        .practices
                        .saw_it_work(crate::agents::practices::Practice::Farming);
                    debug!("Agent {} thought of breaking ground for what it sows", agent.id);
                }
            }

            // What a crop off broken ground teaches. Nobody is born
            // believing that seed put in the ground on purpose comes
            // back as food; carrying an armful home off a field is the
            // evidence that settles it.
            if harvested > 0
                && self
                    .world
                    .grid
                    .get_tile(&where_it_grew)
                    .map(|tile| tile.terrain.is_cultivated())
                    .unwrap_or(false)
            {
                // And a crop off worn ground, often enough, by somebody who
                // knows muck does something for a field, is how anybody
                // thinks to carry it to the worn ones on purpose (#419)
                let worn = self
                    .world
                    .grid
                    .field_at(&where_it_grew)
                    .is_some_and(|field| field.grade < field.natural);
                let agent = &mut self.population.agents[agent_index];
                if worn && agent.knows_how_to_do("SpreadMuck") {
                    agent.skills.made_one(crate::agents::Agent::A_CROP_OFF_WORN_GROUND);
                    if agent.skills.times_made(crate::agents::Agent::A_CROP_OFF_WORN_GROUND)
                        >= crate::agents::Agent::CROPS_OFF_WORN_GROUND_BEFORE_MANURING
                    {
                        agent.it_comes_to_me(
                            "know:manure_fields",
                            crate::agents::Agent::CROPS_OFF_WORN_GROUND_BEFORE_MANURING,
                        );
                    }
                }
                agent
                    .practices
                    .record_outcome(crate::agents::practices::Practice::Farming, true);

                // And which plant it was that repaid the work. This is
                // the whole of how a people finds out that grain is
                // worth sowing and a berry bush is not: it sowed both
                // and kept count of what it carried home.
                if let Some((called, _, _)) = Self::what_can_be_sown()
                    .into_iter()
                    .find(|(_, crop, _)| *crop == resource_type_enum)
                {
                    agent
                        .lessons
                        .record_particular(&format!("sow:{called}"), true);
                }
            }

            // Stone and wood go quickly, and a trip out for timber is
            // one more trip an axe will not make again.
            if harvested > 0 && tool > 1.0 {
                if let Some(broke) =
                    self.population.agents[agent_index].wear_what_i_worked_with(trade)
                {
                    debug!(
                        "Agent {} wore out a {broke}",
                        self.population.agents[agent_index].id
                    );
                }
            }

            if harvested > 0 {
                // Water is consumed immediately (drinking), not stored
                if resource_type_enum == ResourceType::Water {
                    // And whether it is water worth drinking is a
                    // question about the ground it is standing on.
                    // Every drop in this world was fresh until now: a
                    // river, a spring and the sea were one terrain
                    // and one drink.
                    let salt = self
                        .world
                        .grid
                        .get_tile(&self.world.resources[resource_index].position)
                        .is_some_and(|tile| tile.terrain.is_the_water_salt());

                    let agent = &mut self.population.agents[agent_index];

                    // Satisfy thirst drive
                    if let Some(thirst) = agent.drives.get_mut(DriveType::Thirst) {
                        thirst.partial_satisfy(0.5);
                    }

                    // Reset dehydration counter
                    agent.state.last_drank_turn = self.current_turn;
                    agent.state.turns_without_water = 0;

                    // Salt water goes down like any other drink, and the body
                    // finds out what it was over the days it takes to get the
                    // salt back out - see `Agent::turn_salt` and
                    // `WHAT_A_MOUTHFUL_OF_THE_SEA_COSTS`. That is the one
                    // place the cost of the sea is reckoned.
                    //
                    // **This took a sixth of a body off on the spot and gave
                    // nothing back**, which is a second answer to the question
                    // `turn_salt` already answers, and a harsher one than
                    // either docstring described: a man who drank the sea was
                    // not slowly poisoned, he was immediately a sixth drier
                    // for it. Sea water does put water into a body. What it
                    // does not do is leave it there.
                    agent.state.physiology.drink(physiology::A_DRINK_IS_WORTH);

                    if salt {
                        // "Even if it seems to temporarily satiate
                        // it." The thirst goes down on the turn and
                        // comes back worse for days, which is the
                        // whole shape of the mistake.
                        agent.drank_salt_water(self.current_turn);

                        return ActionResult::success()
                            .with_drive_change(DriveType::Thirst, -0.5)
                            .with_energy_cost(5.0)
                            .with_message("Drank salt water".to_string());
                    }

                    // Water drawn beside fouled ground carries the fouling
                    // in it (#357): a camp living on its own spring sickens
                    // off it.
                    let drawn_at = self.world.resources[resource_index].position;
                    let foul = self.world.how_foul_about((drawn_at.x, drawn_at.y), Self::WHAT_SEEPS_INTO_WATER);
                    let agent = &mut self.population.agents[agent_index];
                    if foul > 0.0 && !agent.is_ailing() && {
                        use rand::Rng;
                        rng.gen_bool((Self::HOW_OFTEN_FOUL_WATER_TELLS * foul as f64).clamp(0.0, 1.0))
                    } {
                        agent.taken_ill_with(crate::agents::Agent::OFF_FOUL_WATER, 0.3 + 0.4 * foul, self.current_turn);
                        agent.what_filth_teaches();
                    }

                    // Fill containers if agent has any
                    let filled = agent.inventory.fill_containers(harvested as f32);

                    debug!(
                        "Agent {} drank water and filled {:.1} units into containers",
                        agent.id, filled
                    );

                    return ActionResult::success()
                        .with_drive_change(DriveType::Thirst, -0.5)
                        .with_energy_cost(5.0)
                        .with_message(format!("Drank water, filled {:.1} into containers", filled));
                }

                // Add to agent inventory (non-water resources).
                //
                // One table, shared with the decision that goes
                // looking for the stuff. There were two before, and
                // they had drifted: greens and roots have been going
                // into packs as "generic" since the day they were
                // added, and clay would have done the same.
                let item_id = Self::gathered_as(resource_type_enum).unwrap_or("generic");

                // One table for what a thing weighs, shared with the decision
                // that asks whether there is room for it - see
                // `what_one_of_these_weighs`. There were two, and the gate's
                // said one for everything.
                let mut item = InventoryItem::new_with_weight(
                    item_id.to_string(),
                    harvested,
                    Self::what_one_of_these_weighs(resource_type_enum),
                );

                // Gathered food carries nutrition and spoils over time -
                // and a joint off a carcass is as old as the kill, not as
                // the cutting.
                if let Some(item_type) = Self::edible_item_for(resource_type_enum) {
                    item.food_data = self
                        .food_database
                        .create_food_data(&item_type, killed_on.unwrap_or(self.current_turn));
                }

                let it_is_food = item.food_data.is_some();
                // As much as will go, rather than all or nothing: an armful
                // offered as one lump to a pack with room for half of it used
                // to be refused entire. See #118.
                let mut took = self.take_what_fits(agent_index, &item);

                // And a pack that is merely full puts the stone down.
                //
                // The carrying invariant only fires on a pack that is *over*
                // its limit, and trims it to exactly the limit - so packs sit
                // at a hundred per cent, year round, **fifty-five per cent
                // raw material by weight and about one per cent food**, and
                // refuse every armful anybody stands over. That is the whole
                // of `Gather: Inventory full`: 139,126 refusals of 199,981.
                //
                // Being full is not the same as being overloaded, and it is a
                // decision rather than a law: what is worth carrying is what
                // you are going to need, and a man on a berry patch in autumn
                // needs the berries more than he needs the fourth stone.
                // So food, and only food, is worth setting something down
                // for, and what goes down is what `what_i_would_set_down`
                // already ranks lowest - never food, never a tool he works
                // with, never the thing he carries his load in. It stays
                // where he was standing, for him or anybody else.
                if it_is_food && took < harvested {
                    let each = item.what_one_of_them_weighs();
                    let short = (harvested - took) as f32 * each;
                    if self.set_down_what_is_worth_less_than_food(agent_index, short) > 0.0 {
                        let mut the_rest = item.clone();
                        the_rest.quantity = harvested - took;
                        took += self.take_what_fits(agent_index, &the_rest);
                    }
                }

                // And what a making wants, the same way: a man short two stone
                // for a knife puts down the iron he has no use for, not the
                // flax the knife's cord is going to be twisted from (#332).
                if !it_is_food && took < harvested {
                    let makings = self.population.agents[agent_index].what_my_makings_want();
                    if makings.contains(&item_id) {
                        let each = item.what_one_of_them_weighs();
                        let short = (harvested - took) as f32 * each;
                        if self.set_down_to_make_room(agent_index, short, &makings) > 0.0 {
                            let mut the_rest = item.clone();
                            the_rest.quantity = harvested - took;
                            took += self.take_what_fits(agent_index, &the_rest);
                        }
                    }
                }
                let took = took;
                if killed_on.is_some() {
                    self.cut_for_somebody_else(agent_index, where_it_grew, took);
                }
                let went_in_the_pack = took > 0;
                // Seed kept back off the harvest itself, by somebody who saves
                // seed on purpose (#396)
                if let (true, Some((bred, stood_full))) = (went_in_the_pack, seed_off_it) {
                    self.population.agents[agent_index].save_seed_off(bred, took, stood_full);
                }
                // A harvest off a field one sowed thin oneself, three times, is
                // how sowing by the measure comes to mind (#409)
                if went_in_the_pack && sown_thin_by == Some(self.population.agents[agent_index].id) {
                    let agent = &mut self.population.agents[agent_index];
                    agent.skills.made_one(Self::A_THIN_FIELD_GATHERED);
                    if agent.skills.times_made(Self::A_THIN_FIELD_GATHERED) >= Self::THIN_FIELDS_BEFORE_A_MEASURE {
                        agent.it_comes_to_me("know:measured_sowing", Self::THIN_FIELDS_BEFORE_A_MEASURE);
                    }
                }
                if went_in_the_pack && off_a_field {
                    self.world.field_crop_brought_in += took as u64;
                    let band = self.how_far_from_home((where_it_grew.x, where_it_grew.y));
                    self.world.field_crop_brought_in_by_distance[band] += took as u64;
                }
                if it_is_food {
                    self.food_items_into_packs += took as u64;
                }
                // What nobody kept goes back on the bush, once, put there by
                // whoever did not keep it.
                //
                // This line used to run for every gather, and the two branches
                // below then put the same crop back a second time - `harvested
                // - eaten` for a man who ate it where he stood, and the whole
                // `harvested` for a thing nobody can eat. So a bush handed a
                // man his dinner and still had it, and a quarry gained a load
                // every time somebody with a full pack asked it for one.
                //
                // Every fixture in `full_pack_tests` built a node at
                // `amount == max_amount`, where `put_it_back`'s clamp swallows
                // the whole of it, which is why it stood so long. On a node
                // anybody has already been at - which is nearly every node in
                // a settled country - it is food and stone out of nothing, on
                // the branch #236 measured taking 84% of every armful.
                if went_in_the_pack && took < harvested {
                    self.world.resources[resource_index].put_it_back(harvested - took);
                }
                // An armful of food brought in is seen by whoever is near (#407)
                if went_in_the_pack
                    && Self::trade_for_gathering(resource_type_enum) == crate::agents::SkillType::Herbalism
                {
                    self.a_hand_seen_at_work(agent_index, crate::agents::SkillType::Herbalism);
                }
                let agent = &mut self.population.agents[agent_index];
                if went_in_the_pack {
                    // Grant skill XP based on resource type
                    let skill_type = Self::trade_for_gathering(resource_type_enum);
                    // A trip out is the commonest thing anybody does
                    // and the whole of some people's trade, so it is
                    // what the climb is sized against
                    agent.skills.practise(skill_type, 8, turn_now);

                    debug!(
                        "Agent {} gathered {} {} (total weight: {:.1}/{:.1})",
                        agent.id, harvested, item_id,
                        agent.inventory.current_weight(), agent.inventory.max_weight
                    );

                    ActionResult::success()
                        .with_drive_change(DriveType::Industry, -0.15)
                        .with_energy_cost(
                            Self::WHAT_A_GATHERING_TRIP_COSTS
                                * Self::what_the_tool_saves_on_a_trip(trade, how_fast_it_goes),
                        )
                        .with_message(format!("Gathered {} {}", harvested, resource_type))
                } else {
                    // What you cannot carry stays where it fell.
                    //
                    // The harvest came off the node before anything
                    // asked whether it would fit, so a full pack did
                    // not merely refuse the trip - it destroyed what
                    // had been picked. Gathering by the armful with
                    // full packs was quietly deleting most of the food
                    // a settlement took: twenty-eight thousand items
                    // gathered over a run left six hundred in a pit and
                    // a hundred and fifty in packs, and the rest went
                    // nowhere at all. ISSUES #165 states this principle
                    // and never reached this branch.
                    // Except that a mouth is not a pack.
                    //
                    // This was the single largest refusal in the model -
                    // **139,126 of 199,981, seven in ten of everything anybody
                    // was refused** - and a good share of it was somebody
                    // hungry, standing on a bush, being told they could not
                    // carry it. They were not trying to carry it. Measured at
                    // the last look before death: 61.5% of the dying had no
                    // room for another armful, and they died eleven days into
                    // a three-week reserve.
                    //
                    // So food picked by somebody who cannot carry it is eaten
                    // where it stands, and only what is left over goes back on
                    // the bush. Nothing else changes: a full pack still cannot
                    // carry wood, and a man who is not hungry still cannot
                    // pick up what he has no room for.
                    //
                    // **Nor eat it.** This was asked of anybody at all, and
                    // somebody fed with a full pack, sent to a bush for
                    // something else, ate where they stood every time they
                    // were sent: 1,991 times in four worlds' first 120 days,
                    // 1,984 of them by somebody whose hunger was not up, 1,436
                    // with no room in the stomach for it, and 182 times in an
                    // afternoon by one person, ten energy a time (#453, #459).
                    // A meal eaten by a body that is not hungry and would not
                    // keep it is thrown away (#235), so it stays on the bush.
                    if it_is_food && Self::would_this_one_eat_it_here(&self.population.agents[agent_index]) {
                        if let Some(kind) = Self::edible_item_for(resource_type_enum) {
                            let (eaten, went_in, nutrition) =
                                self.a_sitting_from_the_hand(agent_index, kind, harvested);
                            self.population.agents[agent_index].by_what_way = Some(format!(
                                "{:?}",
                                crate::analytics::wanting::strategy::Strategy::GatherWildFood
                            ));

                            self.world.resources[resource_index]
                                .put_it_back(harvested.saturating_sub(eaten));

                            return ActionResult::success()
                                .with_drive_change(
                                    DriveType::Hunger,
                                    -crate::analytics::WHAT_A_FULL_SITTING_ANSWERS
                                        * self.population.agents[agent_index]
                                            .state
                                            .physiology
                                            .what_this_meal_answers_here(went_in),
                                )
                                .with_energy_cost(10.0)
                                .with_message(format!(
                                    "Ate {eaten} {resource_type} where it stood, \
                                     having no room to carry any ({:.1} energy)",
                                    nutrition.energy
                                ));
                        }
                    }

                    self.world.resources[resource_index].put_it_back(harvested);
                    ActionResult::failure("Inventory full - cannot carry more".to_string())
                }
            } else {
                // Including a spring that has given what it has this
                // hour. Exempting water from this - on the reasoning
                // that a spring is running again in ten turns and
                // should not be written off for half a season - was
                // measured and was **worse**: the failure rate went up
                // rather than down, because a man who does not
                // remember the spring was low walks back to it and is
                // refused again. Remembering where the water was not
                // is what sends him to the next one.
                {
                    let now = self.current_turn;
                    self.population.agents[agent_index]
                        .exploration_knowledge
                        .found_none_at(where_it_grew, now);
                }
                ActionResult::failure("Resource source was empty".to_string())
            }
        } else {
            // No source in range. Water can still be drunk from a
            // waterskin, which is the whole point of carrying one -
            // an agent crossing dry ground should not go thirsty with
            // a full flask on its belt.
            if resource_type_enum == ResourceType::Water {
                let current_turn = self.current_turn;
                let agent = &mut self.population.agents[agent_index];

                if agent.inventory.available_water() > 0.0 {
                    let drunk = agent.drink_water(1.0);

                    if drunk {
                        agent.state.drink(current_turn);

                        debug!("Agent {} drank from its own container", agent.id);

                        return ActionResult::success()
                            .with_drive_change(DriveType::Thirst, -0.2)
                            .with_energy_cost(1.0)
                            .with_message("Drank from a carried container".to_string());
                    }
                }
            }

            // A place that has just been looked at and had nothing in it is
            // not where the food is, nor where the water is. Water was left
            // out of this, which was harmless while a memory lasted four hours
            // and is not harmless now that one lasts a fortnight.
            match resource_type_enum {
                ResourceType::Food => self.forget_nearby_food_memories(agent_index),
                ResourceType::Water => self.forget_what_is_not_there(
                    agent_index,
                    crate::core::memory::SpatialMemoryType::Water,
                ),
                _ => {}
            }

            ActionResult::failure(format!("No {} sources nearby", resource_type))
        }
    }

    /// How far from where water is drawn fouled ground seeps into it (#357).
    pub(in crate::analytics) const WHAT_SEEPS_INTO_WATER: i32 = 3;

    /// How often a drink drawn beside the foulest ground there is makes
    /// somebody ill: one in a hundred. It was one in twenty-five, and with a
    /// drink several times a day that laid people up 5,630 times in forty
    /// worlds over two years - most of a fortnight a year each (#357).
    pub(in crate::analytics) const HOW_OFTEN_FOUL_WATER_TELLS: f64 = 0.01;

    /// `Action::Hunt`.
    pub(in crate::analytics) fn hunting(&mut self, animal_id: &uuid::Uuid, weapon: &Option<String>, agent_index: usize, rng: &mut rand::rngs::StdRng, turn_now: u32) -> ActionResult {
        // Get species data first (clone to avoid borrow issues)
        let species = {
            if let Some(animal) = self.world.animals.get(animal_id) {
                if !animal.is_alive() {
                    return ActionResult::failure("Animal is already dead".to_string());
                }
                if animal.is_domesticated || animal.is_kept() {
                    return ActionResult::failure("Cannot hunt somebody's kept beast".to_string());
                }

                // You have to be near enough to throw something at it.
                // Without this an agent could kill a deer on the far
                // side of the map without leaving where it stood.
                let agent_position = self.population.agents[agent_index].state.position;
                let reach = (animal.position.0 - agent_position.0)
                    .abs()
                    .max((animal.position.1 - agent_position.1).abs());

                if reach > Self::HUNT_REACH {
                    return ActionResult::failure(format!(
                        "Too far to hunt: {} tiles away",
                        reach
                    ));
                }

                let species_id = animal.species_id.clone();
                match self.world.animals.get_species(&species_id) {
                    Some(s) => s.clone(),
                    None => return ActionResult::failure("Unknown animal species".to_string()),
                }
            } else {
                return ActionResult::failure("Animal not found".to_string());
            }
        };

        // Asked again where the hunt is made: one chosen at full health can
        // come round again after a blow, from a plan or a way already in
        // hand, and a hunter at thirty-six health went after a mammoth a
        // second time and died of it (#327).
        if !Self::fit_to_take_it_on(&self.population.agents[agent_index], &species) {
            return ActionResult::failure(format!("Not fit to take on a {}", species.name));
        }

        // And never one that hunts people, however it came to be chosen: from
        // a plan, a way already in hand, or as whatever stood nearest
        // (`one_that_hunts_people`).
        if Self::one_that_hunts_people(&species) {
            return ActionResult::failure(format!("Not going after a {}", species.name));
        }

        // Now get mutable reference to animal
        if let Some(animal) = self.world.animals.get_mut(animal_id) {

            // Calculate success based on agent skill, weapon, and mount.
            //
            // This used to read MeleeCombat and have no floor, which
            // made hunting self-defeating: an untrained agent has that
            // skill at -10 and 0.5 + (-10 x 0.05) is zero, so the first
            // kill an agent ever made created the skill and left it
            // unable to hunt for the rest of its life. It reads the
            // Hunting skill now, which existed and had no callers, and
            // never falls below a fifth.
            let agent = &self.population.agents[agent_index];
            let spear = agent.how_fast_my_tools_make_this_go(crate::agents::skills::SkillType::Hunting);
            let throwing = agent.own_strength();

            // Something in the hand, for anything bigger than a hare.
            //
            // "Hunting any larger animal requires at least a spear...
            // Stones can be used to kill small animals, but slings
            // make stones more efficient." So there is a size below
            // which bare hands and a thrown stone will do, and above
            // which they will not, and it was not being asked at all:
            // an agent with nothing in its hands could bring down an
            // ox by walking up to it.
            if !Self::could_bring_it_down(agent, &species) {
                return ActionResult::failure(format!(
                    "Nothing in hand to bring down a {}",
                    species.name
                ))
                .with_energy_cost(2.0);
            }
            // Get mounted combat bonus (hunting from horseback is advantageous!)
            let mount_bonus = agent.transport.mounted_combat_bonus();

            // Hunting is slow work. It used to land six throws in ten
            // for anybody at all, which made a deer a thing you walked
            // up to rather than a thing you stalked; a stone-age hunt
            // is mostly missing. What makes the difference is the
            // spear and the hand that throws it, not the walking up.
            let success_prob = Self::how_often_a_throw_tells(agent, weapon.is_some());

            if rng.gen_bool(success_prob as f64) {
                // Successful hunt - damage the animal.
                //
                // As much as the arm and the point put into it, so that a
                // better point brings the beast down in fewer throws and a
                // bigger beast takes more; see `what_a_throw_takes_off`.
                // It was a third of whatever it hit, whatever hit it: three
                // throws for a rabbit or a mammoth, with a stone or a flint
                // spear (#329).
                let base_damage = Self::what_a_throw_takes_off(throwing, spear);
                let combat_multiplier = 1.0 + mount_bonus;
                let damage = base_damage * combat_multiplier;
                animal.take_damage(damage);
                // A throw at a deer is one more throw the shaft will
                // not take. Twenty-five or so, and it is firewood.
                let wore_out = spear > 1.0;

                // If killed, get drops
                if !animal.is_alive() {
                    let fell_at = animal.position;
                    let items_gained = self.the_carcass_is_cut_up(agent_index, &species, rng);
                    let agent = &mut self.population.agents[agent_index];

                    // The spear is one throw further through its life
                    if wore_out {
                        agent.wear_what_i_worked_with(
                            crate::agents::skills::SkillType::Hunting,
                        );
                    }

                    // And a young one of the herd left standing by it follows
                    // the hunter home (#354)
                    let taken = self.a_young_one_left_behind(agent_index, &species, fell_at);

                    // A kill brought down is seen by whoever is near (#407)
                    self.a_hand_seen_at_work(agent_index, crate::agents::skills::SkillType::Hunting);

                    // Increase hunting skill
                    let agent = &mut self.population.agents[agent_index];
                    agent
                        .skills
                        .practise(crate::agents::skills::SkillType::Hunting, 30, turn_now);

                    let mut result = ActionResult::success()
                        .with_drive_change(DriveType::Hunger, -0.4)
                        .with_energy_cost(Self::WHAT_A_THROW_COSTS)
                        .with_experience(5.0)
                        .with_message(if taken {
                            format!("Successfully hunted {}, and a young one followed", species.name)
                        } else {
                            format!("Successfully hunted {} and obtained materials", species.name)
                        });

                    // Add all items gained
                    for item in items_gained {
                        result = result.with_item_gained(item);
                    }
                    result
                } else {
                    let agent = &mut self.population.agents[agent_index];
                    if wore_out {
                        agent.wear_what_i_worked_with(
                            crate::agents::skills::SkillType::Hunting,
                        );
                    }
                    agent
                        .skills
                        .practise(crate::agents::skills::SkillType::Hunting, 10, turn_now);

                    // A wounded animal is not a meal. It used to
                    // answer a tenth of a hunger for nothing at all,
                    // which is a hunt that pays whether or not it
                    // works.
                    ActionResult::success()
                        .with_energy_cost(Self::WHAT_A_THROW_COSTS)
                        .with_message(format!("Wounded {} but it escaped", species.name))
                }
            } else {
                // You learn something from the ones that get away
                self.population.agents[agent_index]
                    .skills
                    .practise(crate::agents::skills::SkillType::Hunting, 10, turn_now);

                // And a throw that misses is a spear on the ground
                // somewhere out past where the animal was. Half the
                // time it is close enough to walk over and pick up
                // and half the time it is in the bracken; either way
                // it is not in the hand any more, which is what makes
                // a missed throw cost something besides the walk.
                //
                // This is the state-change half of `throw` in the verb
                // matrix: what leaves the hand goes somewhere.
                if spear > 1.0 && rng.gen_bool(Self::HOW_OFTEN_A_MISS_LOSES_THE_SHAFT) {
                    let stood = self.population.agents[agent_index].state.position;
                    let fell = crate::world::Position::new(
                        stood.0 + rng.gen_range(-3..=3),
                        stood.1 + rng.gen_range(-3..=3),
                    );

                    let thrown = self.population.agents[agent_index]
                        .inventory
                        .get_item("spear")
                        .cloned();

                    if let Some(mut thrown) = thrown {
                        thrown.quantity = 1;
                        self.population.agents[agent_index]
                            .inventory
                            .remove_item("spear", 1);
                        self.world.somebody_left_this(thrown, fell, turn_now);

                        debug!(
                            "Agent {} threw and missed; the spear is at {fell:?}",
                            self.population.agents[agent_index].id
                        );
                    }
                }

                // A rabbit runs. A boar turns round.
                if Self::fights_back(&species) {
                    // What gets through what is in the hunter's hands, as with
                    // any other blow. The hunt was weighed against exactly this
                    // (`worth_hunting` asks `could_i_fight_at_all`, which asks
                    // `what_a_blow_costs_me`), and the whole blow landed instead:
                    // a hunter with a spear and forty-odd health went after a
                    // mammoth and was killed by the one blow the reckoning said
                    // he could take (#327).
                    let agent = &mut self.population.agents[agent_index];
                    let landed = agent.what_a_blow_costs_me(species.attack_damage);
                    agent.take_damage(landed);

                    return ActionResult::failure(format!(
                        "{} turned on the hunter ({:.0} damage)",
                        species.name, landed
                    ))
                    .with_energy_cost(Self::WHAT_A_THROW_COSTS);
                }

                ActionResult::failure(format!("{} escaped", species.name))
                    .with_energy_cost(Self::WHAT_A_THROW_COSTS)
            }
        } else {
            ActionResult::failure("Animal not found".to_string())
        }
    }

    /// `Action::HarvestPlant`.
    pub(in crate::analytics) fn harvesting_a_plant(&mut self, plant_id: &uuid::Uuid, agent_index: usize, rng: &mut rand::rngs::StdRng, turn_now: u32) -> ActionResult {
        // Get species data first (clone to avoid borrow issues)
        let species = {
            if let Some(plant) = self.world.plants.get(plant_id) {
                if !plant.is_harvestable {
                    return ActionResult::failure("Plant is not ready for harvest".to_string());
                }
                if plant.has_been_harvested && !plant.is_cultivated {
                    return ActionResult::failure("Plant has already been harvested".to_string());
                }

                let species_id = plant.species_id.clone();
                match self.world.plants.get_species(&species_id) {
                    Some(s) => s.clone(),
                    None => return ActionResult::failure("Unknown plant species".to_string()),
                }
            } else {
                return ActionResult::failure("Plant not found".to_string());
            }
        };

        // Now get mutable reference to plant
        if let Some(plant) = self.world.plants.get_mut(plant_id) {

            // Harvest the plant
            let drops = plant.harvest(&species);

            if !drops.is_empty() {
                let mut items_gained = Vec::new();

                // Generate items from drops
                for drop in &drops {
                    let quantity = rng.gen_range(drop.min_quantity..=drop.max_quantity);
                    items_gained.push(crate::environment::ItemStack::new(
                        drop.material_id.clone(),
                        quantity,
                    ));
                }

                // Add to agent inventory.
                //
                // Anything edible off a plant carries a clock, the
                // same as anything edible picked off the ground. This
                // path did not attach one, so a settlement that
                // harvested its own plants filled up with food that
                // could never go off - and, worse, one such stack
                // swallowed every honest one that was merged into it.
                // See ISSUES_FOUND #61.
                let now = self.current_turn;
                let clocks: Vec<Option<crate::world::nutrition::FoodData>> = items_gained
                    .iter()
                    .map(|stack| {
                        crate::agents::storage_integration::id_to_item_type(
                            &stack.material_id,
                        )
                        .and_then(|kind| self.food_database.create_food_data(&kind, now))
                    })
                    .collect();

                let agent = &mut self.population.agents[agent_index];
                for (item_stack, clock) in items_gained.iter().zip(clocks) {
                    use crate::agents::InventoryItem;
                    let mut item = InventoryItem::new_with_weight(
                        item_stack.material_id.clone(),
                        item_stack.quantity,
                        1.5, // Plant materials weight
                    );
                    item.food_data = clock;
                    agent.inventory.add_item(item);
                }

                // Practice farming skill if cultivated, gathering otherwise
                let agent = &mut self.population.agents[agent_index];
                if plant.is_cultivated {
                    agent.skills.practise(crate::agents::skills::SkillType::Farming, 2, turn_now);
                } else {
                    agent.skills.practise(crate::agents::skills::SkillType::Mining, 2, turn_now);
                }

                let items_str = items_gained.iter()
                    .map(|i| format!("{} {}", i.quantity, i.material_id))
                    .collect::<Vec<_>>()
                    .join(", ");

                let mut result = ActionResult::success()
                    .with_drive_change(DriveType::Industry, -0.2)
                    .with_energy_cost(8.0)
                    .with_experience(3.0)
                    .with_message(format!("Harvested {} from {}", items_str, species.name));

                // Add all harvested items
                for item in items_gained {
                    result = result.with_item_gained(item);
                }
                result
            } else {
                ActionResult::failure("Plant yielded nothing".to_string())
            }
        } else {
            ActionResult::failure("Plant not found".to_string())
        }
    }

    /// `Action::Excavate`.
    pub(in crate::analytics) fn excavating(&mut self, agent_index: usize, turn_now: u32) -> ActionResult {
        use crate::world::{Pit, Position};

        let here = {
            let at = self.population.agents[agent_index].state.position;
            Position::new(at.0, at.1)
        };

        if self.world.pit_at(here).is_some() {
            return ActionResult::failure("There is already a pit here".to_string());
        }

        // Ground you can break. The same question a field asks, and
        // for the same reason: you cannot dig a hole in a lake or in
        // bare rock.
        let will_dig = self
            .world
            .grid
            .get_tile(&here)
            .map(|tile| tile.terrain.can_be_tilled() || tile.terrain.is_cultivated())
            .unwrap_or(false);

        if !will_dig {
            return ActionResult::failure("Nothing to dig here".to_string());
        }

        // Whose hole it is: the man with the shovel. Nothing refuses anybody
        // a pit on the strength of this - see `world::belonging` - but it is
        // what lets a man tell his own store from the one across the camp,
        // and it is the first claim anybody in this model has ever made on
        // anything.
        let whose = self.population.agents[agent_index].id;

        self.world.pits.push(Pit { gnawed: 0, last_opened: None,
            where_it_is: here,
            holds: Vec::new(),
            covered: false,
            dug: turn_now,
            belongs: crate::world::Belongs::To(whose),
        });

        // What comes out of a hole. The matrix says excavating changes
        // the ground and what is held, and this is the second half.
        let agent = &mut self.population.agents[agent_index];

        // And a man knows where he dug. Seeing a pit is one way to learn of
        // one - see the sight pass in `Population` - but it is not the way you
        // learn about your own: you were there with the shovel. Without this a
        // digger who walked away and came back would have to catch sight of
        // his own larder again to remember it.
        agent.memory.remember_location(
            crate::core::memory::SpatialMemoryType::Storage,
            (here.x, here.y, 0),
        );
        agent.inventory.add_item(crate::agents::InventoryItem::new_with_weight(
            "stone".to_string(),
            Self::WHAT_COMES_OUT_OF_A_HOLE,
            1.0,
        ));
        agent
            .skills
            .practise(crate::agents::SkillType::Mining, 20, turn_now);

        debug!("Agent {} dug a pit at {here:?}", agent.id);

        // And what it cost, which depends on what was in the hand: the verb
        // matrix will not let a hole be dug without something to dig with,
        // and a better one digs it for less.
        let shovel = self.population.agents[agent_index]
            .how_fast_my_tools_make_this_go(crate::agents::SkillType::Mining);
        if shovel > 1.0 {
            self.population.agents[agent_index]
                .wear_what_i_worked_with(crate::agents::SkillType::Mining);
        }

        ActionResult::success()
            .with_drive_change(DriveType::Preparedness, -0.3)
            .with_energy_cost(Self::WHAT_DIGGING_A_PIT_COSTS / shovel.max(0.1))
            .with_message("Dug a pit".to_string())
    }

    /// `Action::Fish`.
    pub(in crate::analytics) fn fishing(&mut self, agent_index: usize, rng: &mut rand::rngs::StdRng, turn_now: u32) -> ActionResult {
        // Whether it worked is recorded by `Agent::learn_from`, off
        // this arm's own success, along with every other undertaking.
        let agent_position = self.population.agents[agent_index].state.position;

        let Some(reach) = self.reach_within_cast(agent_position) else {
            return ActionResult::failure("No water in reach".to_string());
        };

        // What the agent brings to it. A rod is worth having and a
        // practised hand is worth more, but a river in the run will
        // feed somebody who has neither.
        let skill = self.population.agents[agent_index]
            .skills
            .get_skill_if_exists(crate::agents::SkillType::Fishing)
            .map(|skill| skill.level)
            .unwrap_or(-10) as f32;
        // A rod used to be looked for here by name, and given a fifth
        // of a chance of its own. That was written when nothing in the
        // making chain produced one, so the branch had never fired;
        // now that a fishing rod is a tool like any other it is
        // counted twice, and counting it twice put the rod *above* the
        // net - "net fishing is even better" - which is the
        // duplicated-vocabulary defect inverting a ladder. The tool
        // table is the one place that says what fishing tackle is
        // worth.

        let standing = self
            .world
            .nodes_on(reach)
            .next()
            .map(|resource| resource.amount)
            .unwrap_or(0);

        if standing == 0 {
            return ActionResult::failure("The reach is empty".to_string());
        }

        // How thick the water is decides most of it. A run is a run:
        // anybody standing in it comes out with something, which is
        // exactly why a fishery is worth building a life beside and a
        // deer is not. It is still slow: standing in cold water
        // waiting for something to come within reach of a thrust is
        // most of a morning for a couple of fish.
        let thickness = (standing as f32 / Self::A_GOOD_REACH).clamp(0.0, 1.0);

        // A spear is what a people with no line fishes with, and it
        // is slow work: standing in the shallows waiting for
        // something to come within reach of a thrust.
        let spear = self.population.agents[agent_index]
            .how_fast_my_tools_make_this_go(crate::agents::SkillType::Fishing);

        let odds = Self::odds_of_a_cast(skill, spear, thickness);

        if spear > 1.0 {
            self.population.agents[agent_index]
                .wear_what_i_worked_with(crate::agents::SkillType::Fishing);
        }

        if rng.gen::<f32>() > odds {
            return ActionResult::failure("Nothing took".to_string())
                .with_energy_cost(Self::WHAT_A_THRUST_COSTS);
        }

        // And how many come out of the water when one does.
        //
        // In proportion to the tackle, rather than in two steps. The
        // odds of a cast are capped at nine tenths, so past a certain
        // point better tackle cannot land more *often* - and "net
        // fishing is even better" than a pole has to mean something.
        // What a net does that a line cannot is take several at once.
        let caught = ((Self::FISH_PER_CAST as f32 * spear).round() as u32).max(1);

        let taken = {
            let resource = self.world.get_resource_at_mut(&reach);
            match resource {
                Some(resource) => {
                    let taken = caught.min(resource.amount);
                    resource.amount -= taken;
                    taken
                }
                None => 0,
            }
        };
        if let Some(&number) = self.world.node_numbers_on(reach).first() {
            self.world.did_that_empty_it(number);
        }

        if taken == 0 {
            return ActionResult::failure("The reach is empty".to_string());
        }

        // A fish is not all meat. The guts and heads go straight to
        // waste, and that waste is the richest thing a farming people
        // beside a river ever get their hands on - it came out of the
        // sea rather than out of their own fields.
        let food_data = self
            .food_database
            .create_food_data(&crate::world::inventory::ItemType::Fish, self.current_turn);

        // A catch is seen by whoever is near (#407)
        self.a_hand_seen_at_work(agent_index, crate::agents::SkillType::Fishing);

        let mut catch =
            crate::agents::InventoryItem::new_with_weight("fish".to_string(), taken, 0.8);
        catch.food_data = food_data;

        // What will not go in the pack goes back in the water. This was a
        // bare `add_item`, whose refusal nobody read, after the fish had
        // already left the reach: a full pack speared fish out of the river
        // and into nothing (#493). The traps leave theirs in the trap, and
        // gathering puts back on the bush; this is the same.
        let kept = self.take_what_fits(agent_index, &catch);
        let back = taken - kept;
        if back > 0 {
            if let Some(resource) = self.world.get_resource_at_mut(&reach) {
                resource.amount += back;
            }
        }

        let agent = &mut self.population.agents[agent_index];
        agent
            .skills
            .practise(crate::agents::SkillType::Fishing, 12, turn_now);
        if kept == 0 {
            return ActionResult::failure("No room for a fish".to_string())
                .with_energy_cost(Self::WHAT_A_THRUST_COSTS);
        }
        let taken = kept;
        agent.state.waste_carried +=
            taken as f32 * crate::world::Soil::WHAT_A_FISH_LEAVES * Self::OFFAL_SHARE;

        debug!("Agent {} took {} fish from {:?}", agent.id, taken, reach);

        ActionResult::success()
            .with_drive_change(DriveType::Hunger, -0.15)
            .with_drive_change(DriveType::Sustenance, -0.2)
            .with_energy_cost(Self::WHAT_A_THRUST_COSTS)
            .with_message(format!("Took {} fish out of the water", taken))
    }

    /// `Action::ForageShallows`: picking over the shallows by hand.
    ///
    /// Stage 0 of the fishing path - "hand gathering of shellfish, collecting
    /// stranded fish, harvest of crabs, mollusks, frogs, turtles and aquatic
    /// plants". No tool and no skill to speak of: a person wading the edge of
    /// a reach with something in it comes out with a little most of the time.
    /// It takes from the reach like any fishing does.
    pub(in crate::analytics) fn picking_over_the_shallows(&mut self, agent_index: usize, rng: &mut rand::rngs::StdRng, turn_now: u32) -> ActionResult {
        let agent_position = self.population.agents[agent_index].state.position;
        let Some(reach) = self.reach_within_cast(agent_position) else {
            return ActionResult::failure("No water in reach".to_string());
        };

        let standing = self.world.nodes_on(reach).next().map(|r| r.amount).unwrap_or(0);
        if standing == 0 {
            return ActionResult::failure("The shallows are picked over".to_string());
        }

        let thickness = (standing as f32 / Self::A_GOOD_REACH).clamp(0.0, 1.0);
        if rng.gen::<f32>() > Self::odds_in_the_shallows(thickness) {
            return ActionResult::failure("Nothing in the shallows".to_string())
                .with_energy_cost(Self::WHAT_A_THRUST_COSTS);
        }

        let taken = match self.world.get_resource_at_mut(&reach) {
            Some(resource) if resource.amount > 0 => {
                resource.amount -= 1;
                1
            }
            _ => 0,
        };
        if let Some(&number) = self.world.node_numbers_on(reach).first() {
            self.world.did_that_empty_it(number);
        }
        if taken == 0 {
            return ActionResult::failure("The shallows are picked over".to_string());
        }

        let food_data = self
            .food_database
            .create_food_data(&crate::world::inventory::ItemType::Fish, self.current_turn);
        let agent = &mut self.population.agents[agent_index];
        let mut picked = crate::agents::InventoryItem::new_with_weight("fish".to_string(), taken, 0.8);
        picked.food_data = food_data;
        if !agent.inventory.add_item(picked) {
            return ActionResult::failure("No room for it".to_string());
        }
        agent.state.waste_carried +=
            taken as f32 * crate::world::Soil::WHAT_A_FISH_LEAVES * Self::OFFAL_SHARE;
        agent.skills.practise(crate::agents::SkillType::Fishing, 4, turn_now);

        // Nothing comes off hunger for it: picking something up is not
        // eating it. Measured with a tenth off hunger here and on the traps,
        // a settlement emptying its traps seventeen thousand times in two
        // years felt fed by the emptying and starved: nine deaths of hunger
        // in nine worlds against one.
        ActionResult::success()
            .with_drive_change(DriveType::Sustenance, -0.05)
            .with_energy_cost(Self::WHAT_A_THRUST_COSTS)
            .with_message("Picked something out of the shallows".to_string())
    }

    /// How many fish traps one person keeps in the water: a handful, not a
    /// fence across the river.
    pub(in crate::analytics) const TRAPS_IN_THE_WATER: usize = 3;

    /// `Action::SetFishTrap`: a trap from the pack set in the reach in cast.
    pub(in crate::analytics) fn setting_a_fish_trap(&mut self, agent_index: usize, turn_now: u32) -> ActionResult {
        let agent_id = self.population.agents[agent_index].id;
        let agent_position = self.population.agents[agent_index].state.position;

        if self.population.agents[agent_index].how_many_i_have("fishtrap") == 0 {
            return ActionResult::failure("No trap to set".to_string());
        }
        let Some(reach) = self.reach_within_cast(agent_position) else {
            return ActionResult::failure("No water in reach".to_string());
        };
        let mine = self.world.fish_traps.iter().filter(|trap| trap.set_by == agent_id).count();
        if mine >= Self::TRAPS_IN_THE_WATER {
            return ActionResult::failure("As many traps as I can keep".to_string());
        }
        if self.world.fish_traps.iter().any(|trap| trap.at == reach) {
            return ActionResult::failure("There is a trap in this reach already".to_string());
        }

        self.population.agents[agent_index].inventory.remove_item("fishtrap", 1);
        self.world.fish_traps.push(crate::world::FishTrap {
            at: reach,
            set_by: agent_id,
            set_at: turn_now,
            holds: 0,
            robbed: None,
        });
        self.population.agents[agent_index]
            .skills
            .practise(crate::agents::SkillType::Fishing, 4, turn_now);

        ActionResult::success()
            .with_drive_change(DriveType::Preparedness, -0.1)
            .with_energy_cost(Self::WHAT_A_THRUST_COSTS)
            .with_message("Set a fish trap".to_string())
    }

    /// `Action::CheckFishTraps`: take what is in this one's traps within a
    /// cast. What will not fit stays in the trap.
    pub(in crate::analytics) fn going_round_the_traps(&mut self, agent_index: usize, turn_now: u32) -> ActionResult {
        let agent_id = self.population.agents[agent_index].id;
        let at = self.population.agents[agent_index].state.position;
        let reach = Self::CLOSE_ENOUGH_TO_A_SNARE;

        let within: Vec<usize> = (0..self.world.fish_traps.len())
            .filter(|&i| {
                let trap = &self.world.fish_traps[i];
                trap.set_by == agent_id
                    && (trap.at.x - at.0).abs().max((trap.at.y - at.1).abs()) <= reach
            })
            .collect();
        if within.is_empty() {
            return ActionResult::failure("No trap of mine within reach".to_string());
        }

        // A trap somebody else emptied is found out on the round. In a band
        // this size everybody knows everybody's tracks, and the fish that
        // should have been there are as good as a witness.
        for &i in &within {
            if let Some((thief, how_many)) = self.world.fish_traps[i].robbed.take() {
                self.population.agents[agent_index]
                    .found_out_they_took_something_of_mine(thief, "fish", how_many, turn_now);
            }
        }

        let mut took = 0;
        for &i in &within {
            let holds = self.world.fish_traps[i].holds;
            if holds == 0 {
                continue;
            }
            let food_data = self
                .food_database
                .create_food_data(&crate::world::inventory::ItemType::Fish, self.current_turn);
            let mut catch = crate::agents::InventoryItem::new_with_weight("fish".to_string(), holds, 0.8);
            catch.food_data = food_data;
            if self.population.agents[agent_index].inventory.add_item(catch) {
                self.world.fish_traps[i].holds = 0;
                took += holds;
                self.population.agents[agent_index].state.waste_carried +=
                    holds as f32 * crate::world::Soil::WHAT_A_FISH_LEAVES * Self::OFFAL_SHARE;
            }
        }

        let agent = &mut self.population.agents[agent_index];
        agent.skills.practise(crate::agents::SkillType::Fishing, 3, turn_now);
        if took == 0 {
            return ActionResult::failure("The traps are empty".to_string())
                .with_energy_cost(Self::WHAT_A_ROUND_COSTS);
        }
        // Food put by, not food eaten - see `picking_over_the_shallows`.
        ActionResult::success()
            .with_drive_change(DriveType::Sustenance, -0.15)
            .with_energy_cost(Self::WHAT_A_ROUND_COSTS)
            .with_message(format!("Took {took} fish out of the traps"))
    }

    /// `Action::RobFishTrap`: empty somebody else's trap within reach.
    ///
    /// Theft, and it is treated as theft: whoever stands close enough sees it
    /// (`seen_taking`), and the owner finds out on the next round whether
    /// anybody saw or not. A fed band has little to quarrel about, and this
    /// is the thing about a trap that gives it something.
    pub(in crate::analytics) fn robbing_a_fish_trap(&mut self, whose: uuid::Uuid, agent_index: usize, turn_now: u32) -> ActionResult {
        let at = self.population.agents[agent_index].state.position;
        let reach = Self::CLOSE_ENOUGH_TO_A_SNARE;
        let Some(i) = (0..self.world.fish_traps.len()).find(|&i| {
            let trap = &self.world.fish_traps[i];
            trap.set_by == whose
                && trap.holds > 0
                && (trap.at.x - at.0).abs().max((trap.at.y - at.1).abs()) <= reach
        }) else {
            return ActionResult::failure("No trap of theirs with anything in it".to_string());
        };

        let holds = self.world.fish_traps[i].holds;
        let food_data = self
            .food_database
            .create_food_data(&crate::world::inventory::ItemType::Fish, self.current_turn);
        let mut catch = crate::agents::InventoryItem::new_with_weight("fish".to_string(), holds, 0.8);
        catch.food_data = food_data;
        if !self.population.agents[agent_index].inventory.add_item(catch) {
            return ActionResult::failure("No room for it".to_string());
        }

        self.world.fish_traps[i].holds = 0;

        // An owner standing close enough sees it like anybody else and holds
        // it against the thief there and then; otherwise the trap keeps it
        // for the owner's next round.
        let owner_saw_it = self
            .population
            .agents
            .iter()
            .find(|them| them.id == whose && them.state.is_alive)
            .is_some_and(|them| {
                (them.state.position.0 - at.0).abs().max((them.state.position.1 - at.1).abs())
                    <= Self::CLOSE_ENOUGH_TO_SEE_IT_COME_UP
            });
        self.seen_taking(agent_index, None, "robfishtrap", "fish", holds, turn_now);
        if !owner_saw_it {
            let thief = self.population.agents[agent_index].id;
            let trap = &mut self.world.fish_traps[i];
            let already = trap.robbed.map_or(0, |(_, n)| n);
            trap.robbed = Some((thief, already + holds));
        }

        ActionResult::success()
            .with_drive_change(DriveType::Sustenance, -0.1)
            .with_energy_cost(Self::WHAT_A_ROUND_COSTS)
            .with_message(format!("Took {holds} fish out of somebody else's trap"))
    }

    /// How many snares one person keeps going.
    ///
    /// A line, not a snare. One snare on full ground takes something about
    /// once in five days, so a man living off one would starve; a dozen is a
    /// morning's round and a rabbit most days. It is capped because a line is
    /// only worth what you can walk, and an uncapped one would let a
    /// settlement carpet the country in string and never go out again.
    pub(in crate::analytics) const A_LINE_OF_SNARES: usize = 12;

    /// How far from a snare an agent has to be to take what is in it.
    ///
    /// Forty metres, not ten. A round is a *round*: a man who stops to look
    /// at one snare looks at the others he set near it, because that is the
    /// only reason to set them near each other. At one cell it was not a
    /// round at all, it was one snare, and a settlement recovered a catch in
    /// six - the rest robbed while its owner stood two fields away with no
    /// reason to walk over.
    ///
    /// It is not free: the round still costs the turn and
    /// `WHAT_A_ROUND_COSTS` of energy, whether there are twelve snares in
    /// reach or one.
    pub(in crate::analytics) const CLOSE_ENOUGH_TO_A_SNARE: i32 = 4;

    /// What setting one costs.
    pub(in crate::analytics) const WHAT_SETTING_A_SNARE_COSTS: f32 = 1.5;

    /// And what walking the line costs, which is the walk rather than the work.
    pub(in crate::analytics) const WHAT_A_ROUND_COSTS: f32 = 3.0;

    /// Take whatever is in any snare within reach of where this one stands.
    ///
    /// Anybody's snare: a line is the settlement's, and a catch left for its
    /// owner is a catch the foxes have by morning. What this is for is the
    /// walk. A person going two kilometres to the water passes the line on
    /// the way, and "an agent should easily be capable of walking a kilometer
    /// in half an hour while accomplishing other tasks such as checking
    /// traps": a snare nobody walked to in particular is emptied by whoever
    /// walked by it. Before, 93% of what went into a snare was robbed before
    /// anybody came (ISSUES_FOUND #268).
    ///
    /// Stops at the first catch that will not go in the pack; the rest stay
    /// where they are.
    pub(in crate::analytics) fn take_what_is_in_the_snares_about(&mut self, agent_index: usize) {
        if self.world.snares.is_empty() {
            return;
        }
        let (grown, at) = {
            let agent = &self.population.agents[agent_index];
            (
                agent.state.is_alive
                    && agent.state.years_old() >= crate::agents::LifeStage::KEPT_WITH_A_PARENT_UNTIL,
                agent.state.position,
            )
        };
        if !grown {
            return;
        }

        let each = Self::WHAT_A_CATCH_WEIGHS;
        let mut took = 0u32;
        for snare in self.world.snares.iter_mut() {
            if snare.caught_at.is_none() {
                continue;
            }
            if (snare.at.0 - at.0).abs().max((snare.at.1 - at.1).abs()) > Self::CLOSE_ENOUGH_TO_A_SNARE {
                continue;
            }
            if self.population.agents[agent_index].inventory.weight_capacity_remaining() < each {
                break;
            }
            let mut catch = crate::agents::InventoryItem::new_with_weight("meat".to_string(), 1, each);
            catch.food_data = self
                .food_database
                .create_food_data(&crate::world::inventory::ItemType::Meat, self.current_turn);
            if !self.population.agents[agent_index].inventory.add_item(catch) {
                break;
            }
            snare.caught_at = None;
            took += 1;
        }

        if took > 0 {
            self.world.animals.small_life.snare_tally.taken += took as u64;
            self.population.agents[agent_index]
                .lessons
                .record(crate::agents::practices::Undertaking::Trapping, true);
        }
    }

    /// What one head out of a snare weighs in the pack.
    pub(in crate::analytics) const WHAT_A_CATCH_WEIGHS: f32 = 1.2;

    /// Set a snare where the agent is standing.
    ///
    /// This is the agent's way into the abstracted tier and there is no other:
    /// the small life is a population, and you cannot stalk a number. It is
    /// also what people actually did - a stone-age settlement got far more
    /// meat off a trapline than off spears - so making it the interface costs
    /// nothing in truthfulness.
    pub(in crate::analytics) fn setting_a_snare(
        &mut self,
        agent_index: usize,
        turn_now: u32,
    ) -> ActionResult {
        let agent_id = self.population.agents[agent_index].id;
        let at = self.population.agents[agent_index].state.position;
        let here = (at.0, at.1);

        let mine = self
            .world
            .snares
            .iter()
            .filter(|snare| snare.set_by == agent_id)
            .count();

        if mine >= Self::A_LINE_OF_SNARES {
            return ActionResult::failure("The line is as long as I can walk".to_string());
        }

        if self.world.snares.iter().any(|snare| snare.at == here) {
            return ActionResult::failure("There is one here already".to_string());
        }

        // Ground nothing lives on takes nothing. A snare on a salt flat is a
        // piece of string in the sand, and an agent that sets one there has
        // learnt something - which is why this is a failure it can learn
        // from rather than a refusal it never sees.
        let ground = crate::environment::fauna::AnimalManager::whose_ground(here);
        if self.world.animals.small_life.here(ground).would_carry <= 0.0 {
            return ActionResult::failure("Nothing lives on this ground".to_string())
                .with_energy_cost(Self::WHAT_SETTING_A_SNARE_COSTS);
        }

        self.world.snares.push(crate::environment::small_life::Snare {
            at: here,
            set_by: agent_id,
            set_at: turn_now,
            caught_at: None,
        });

        let agent = &mut self.population.agents[agent_index];
        agent
            .skills
            .practise(crate::agents::SkillType::Hunting, 6, turn_now);

        ActionResult::success()
            .with_drive_change(DriveType::Preparedness, -0.1)
            .with_energy_cost(Self::WHAT_SETTING_A_SNARE_COSTS)
            .with_message("Set a snare".to_string())
    }

    /// Walk the line and take what has gone into it.
    ///
    /// What comes back depends on the ground, and that is the whole point of
    /// the exercise: a wood that has been worked all winter has empty snares
    /// in it, and a wood that has not is a living. What an agent cannot see
    /// is the other half - a catch it did not get to in time was taken by
    /// something, and it never learns which snares those were, only that its
    /// round came back light.
    pub(in crate::analytics) fn going_round_the_line(
        &mut self,
        agent_index: usize,
        turn_now: u32,
    ) -> ActionResult {
        let agent_id = self.population.agents[agent_index].id;
        let at = self.population.agents[agent_index].state.position;

        let mut took = 0u32;
        let mut walked_to = 0u32;

        for snare in self.world.snares.iter_mut() {
            if snare.set_by != agent_id {
                continue;
            }

            let reach = (snare.at.0 - at.0).abs().max((snare.at.1 - at.1).abs());
            if reach > Self::CLOSE_ENOUGH_TO_A_SNARE {
                continue;
            }

            walked_to += 1;
            if snare.caught_at.take().is_some() {
                took += 1;
            }

        }

        if walked_to == 0 {
            return ActionResult::failure("No snare of mine within reach".to_string());
        }

        self.world.animals.small_life.snare_tally.taken += took as u64;

        if took == 0 {
            let agent = &mut self.population.agents[agent_index];
            agent
                .skills
                .practise(crate::agents::SkillType::Hunting, 3, turn_now);
            // An empty round is evidence about the rhythm too, and the
            // important half of it: a line walked too often comes back empty.
            agent.that_is_done(
                crate::agents::practices::Undertaking::Trapping,
                turn_now,
                0.0,
            );
            return ActionResult::failure("Empty".to_string())
                .with_energy_cost(Self::WHAT_A_ROUND_COSTS);
        }

        let food_data = self
            .food_database
            .create_food_data(&crate::world::inventory::ItemType::Meat, self.current_turn);

        // Room for it before the snares are emptied, and only as much as
        // there is room for. **`add_item` returns whether the thing went in
        // and this threw the answer away**, so a man with a full pack took
        // the catch out of the snare and it stopped existing - the same
        // defect as the store in #180, at the call site that entry named and
        // did not fix. What will not fit stays in the snare, where it is at
        // least still there when he comes back with room.
        let each = Self::WHAT_A_CATCH_WEIGHS;
        let _ = self.set_down_what_is_worth_less_than_food(agent_index, each * took as f32);
        let agent = &mut self.population.agents[agent_index];
        let room = agent.inventory.weight_capacity_remaining();
        let carrying = took.min((room / each).floor().max(0.0) as u32);

        if carrying == 0 {
            // Put them back: the snare held it and the snare can go on
            // holding it.
            let mut left = took;
            for snare in self.world.snares.iter_mut() {
                if left == 0 {
                    break;
                }
                if snare.set_by == agent_id && snare.caught_at.is_none() {
                    let reach = (snare.at.0 - at.0).abs().max((snare.at.1 - at.1).abs());
                    if reach <= Self::CLOSE_ENOUGH_TO_A_SNARE {
                        snare.caught_at = Some(turn_now);
                        left -= 1;
                    }
                }
            }
            self.world.animals.small_life.snare_tally.taken -= (took - left) as u64;
            return ActionResult::failure("No room in the pack for the catch".to_string())
                .with_energy_cost(Self::WHAT_A_ROUND_COSTS);
        }

        let agent = &mut self.population.agents[agent_index];
        let mut catch =
            crate::agents::InventoryItem::new_with_weight("meat".to_string(), carrying, each);
        catch.food_data = food_data;
        let went_in = agent.inventory.add_item(catch);

        // And if it still will not go in, it goes back in the snare.
        //
        // The room above is measured in *weight*, and weight is not the only
        // thing `add_item` refuses on: a pack already holding its full number
        // of kinds of thing turns away a new kind however light it is. So the
        // line above asserted an invariant it did not have, and the assertion
        // was right to fire - a man with a full pack of kinds took the catch
        // out of the snare and it stopped existing, which is exactly the
        // defect the comment forty lines up says it was fixing, one step
        // further in and still there. Same answer as no room at all: what
        // will not fit stays where it was caught.
        if !went_in {
            let mut left = took;
            for snare in self.world.snares.iter_mut() {
                if left == 0 {
                    break;
                }
                if snare.set_by == agent_id && snare.caught_at.is_none() {
                    let reach = (snare.at.0 - at.0).abs().max((snare.at.1 - at.1).abs());
                    if reach <= Self::CLOSE_ENOUGH_TO_A_SNARE {
                        snare.caught_at = Some(turn_now);
                        left -= 1;
                    }
                }
            }
            self.world.animals.small_life.snare_tally.taken -= (took - left) as u64;
            return ActionResult::failure("No room in the pack for the catch".to_string())
                .with_energy_cost(Self::WHAT_A_ROUND_COSTS);
        }

        let agent = &mut self.population.agents[agent_index];
        agent
            .skills
            .practise(crate::agents::SkillType::Hunting, 12, turn_now);

        // And what the round brought back, which is what the rhythm is
        // climbing. See `crate::agents::rhythm`.
        agent.that_is_done(
            crate::agents::practices::Undertaking::Trapping,
            turn_now,
            carrying as f32,
        );

        ActionResult::success()
            .with_drive_change(DriveType::Hunger, -0.15)
            .with_drive_change(DriveType::Sustenance, -0.1)
            .with_energy_cost(Self::WHAT_A_ROUND_COSTS)
            .with_message(format!("Took {carrying} out of the snares"))
    }
}

impl Simulation {
    /// Whether this node is a wild food stand within a forage of this one's
    /// home: a stand they come back to (#380).
    pub(in crate::analytics) fn is_this_a_stand_near_home(&self, agent_index: usize, resource_index: usize) -> bool {
        let node = &self.world.resources[resource_index];
        let home = Self::where_this_one_lives(&self.population.agents[agent_index]);
        node.is_a_wild_food_stand()
            && Self::within((node.position.x, node.position.y), home, Self::FORAGE_RADIUS as i32)
    }

    /// Whether this node is a stand of wood within a forage of this one's
    /// home: wood they come back to cut (#382).
    pub(in crate::analytics) fn is_this_wood_near_home(&self, agent_index: usize, resource_index: usize) -> bool {
        let node = &self.world.resources[resource_index];
        let home = Self::where_this_one_lives(&self.population.agents[agent_index]);
        node.is_a_stand_of_wood() && Self::within((node.position.x, node.position.y), home, Self::FORAGE_RADIUS as i32)
    }

    /// Whether this one takes from this stand sparingly (#380): they know
    /// selective harvesting, it is a stand near home they come back to, and
    /// they are not starving, when a man takes what is there.
    pub(in crate::analytics) fn would_this_one_harvest_sparingly(&self, agent_index: usize, resource_index: usize) -> bool {
        let agent = &self.population.agents[agent_index];
        agent.knows_the_way("selective_harvest")
            && !agent.state.is_starving()
            && self.is_this_a_stand_near_home(agent_index, resource_index)
    }
}
