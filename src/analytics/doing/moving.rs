// src/analytics/doing/moving.rs
//! Going somewhere, or staying put.
//!
//! Walking, seeking shelter, mounting and dismounting, exploring, sleeping
//! and waiting.
//!
//! One method per `Action` variant, called from the dispatcher in
//! [`super::execute_action`]. The bodies are as they were when all fifty-two
//! lived in one five-thousand-line `match`; what changed is that a verb can
//! now be found, read and altered without scrolling past the other fifty-one.

use super::super::Simulation;
use crate::core::DriveType;
use crate::environment::ActionResult;
use log::debug;
use rand::Rng;

impl Simulation {
    /// `Action::Sleep`.
    pub(in crate::analytics) fn sleeping(&mut self, duration: &u32, agent_index: usize) -> ActionResult {
        let current_turn = self.current_turn;
        let has_shelter = self.agent_has_shelter(agent_index);
        let on_bedding = {
            let at = self.population.agents[agent_index].state.position;
            self.world.bedding_at(&crate::world::Position::new(at.0, at.1))
        };
        let agent = &mut self.population.agents[agent_index];

        // Sleep quality depends on the agent's circumstances: a bed is a roof
        // over you, or bedding under you (#349)
        let quality_factors = crate::agents::fatigue::SleepQualityFactors {
            has_shelter,
            has_bed: has_shelter || on_bedding,
            safety: 1.0 - agent.emotions.fear.min(1.0),
            health: (agent.state.health / 100.0).clamp(0.0, 1.0),
            hunger: agent
                .drives
                .get(DriveType::Hunger)
                .map(|d| d.value)
                .unwrap_or(0.0),
            comfort: 0.5,
        };

        // Actually recover fatigue rather than only topping up energy;
        // without this the agent's fatigue never falls, so an exhausted
        // agent re-selects Sleep every turn and never does anything else.
        let energy_before = agent.state.energy;
        let mut fatigue_recovered = 0.0;
        // **On the minute clock, the minute it has.** Somebody with something
        // after them decides again at the next minute, and is woken then if
        // it is still there, so a sleep there is held only the minute it has
        // (`one_persons_turn`) and gives back that minute's worth. It gave
        // back all of its turns every minute, so a half hour of one-minute
        // sleeps was credited as thirty whole sleeps (#453, #455).
        let on_the_minute = agent.state.deciding_by_the_minute;
        let share = Self::its_share_of_the_half_hour(&agent.state);
        if on_the_minute {
            fatigue_recovered += agent.sleep_part_of_a_turn(current_turn, &quality_factors, share);
        } else {
            for _ in 0..(*duration).max(1) {
                fatigue_recovered += agent.sleep_turn(current_turn, &quality_factors);
            }
        }
        // A Sleep holds its sleeper a turn for each step above (see
        // `AgentState::how_long_this_takes`), and all of it pays back what is
        // owed (#298, #299).
        let minutes_slept = if on_the_minute {
            (share * crate::environment::seasons::MINUTES_PER_TURN as f32).round() as u32
        } else {
            (*duration).max(1) * crate::environment::seasons::MINUTES_PER_TURN
        };
        agent.fatigue.slept_for(minutes_slept, quality_factors.calculate_quality());
        // **And asleep until the night is over, not until this turn is.** The
        // sleep is reckoned here all at once, and this woke the sleeper on the
        // spot, so through every turn of the night that followed the body
        // was awake to everything that asked: it mended at a waking man's
        // rate, a fifth of a sleeper's, and tired as though it were up and
        // about. Measured on a big-map seed, not one turn in 71,852 of grown
        // people's had anybody asleep in it. They wake when the hold the
        // sleep put on them is over, or when danger breaks it - see
        // `one_persons_turn`. See ISSUES_FOUND #310.

        let energy_restored = agent.state.energy - energy_before;

        ActionResult::success()
            .with_drive_change(DriveType::Rest, -0.5 * share)
            .with_message(format!(
                "Slept for {} turns, recovered {:.2} fatigue and {:.1} energy",
                duration, fatigue_recovered, energy_restored
            ))
    }

    /// `Action::Move`: walk at five kilometres an hour for as much of the half
    /// hour as is left, or until there.
    ///
    /// The whole way is planned first, round whatever is in the way
    /// (`the_way_there`), and walked a cell at a time; a walk that cannot find
    /// a way takes steps towards the target instead, as every walk used to.
    /// On the way:
    ///
    /// - whatever is in any snare within reach is taken
    ///   (`take_what_is_in_the_snares_about`);
    /// - a beast that would frighten the walker, coming into sight, stops the
    ///   walk, and the place is remembered as trouble;
    /// - a place the walker remembers trouble at is not walked into, unless
    ///   the walk began there - or unless the walker is hungry, thirsty or
    ///   cold, in which case they go where the need is. A remembered fright
    ///   was a wall at first, and it kept people out of reach of their own
    ///   pits all winter (ISSUES_FOUND #276).
    ///
    /// The walk costs the minutes it took and leaves the rest of the half
    /// hour for whatever is done on arriving (`everybody_takes_a_turn`). On
    /// arriving the country round about is brought up to today and the
    /// walker looks about.
    pub(in crate::analytics) fn walking(&mut self, target: &(i32, i32, i32), agent_index: usize) -> ActionResult {
        use crate::world::pace;

        let turn = crate::environment::seasons::MINUTES_PER_TURN as f32;
        let cells_a_minute = pace::CELLS_IN_A_HALF_HOUR_OF_WALKING as f32 / turn;

        // What is left of the half hour. Nothing left is the danger loop's
        // minute at a time.
        let left = {
            let minutes = self.population.agents[agent_index].state.minutes_left_this_turn;
            if minutes > 0.0 { minutes } else { 1.0 }
        };
        let can_cover = ((left * cells_a_minute).floor() as u32).max(1);

        // **Somewhere there is no way to is not walked at.** With no route,
        // a walk took single steps towards the place, and against a river
        // they went one way and back again, each step a success, until the
        // turn was spent, and the next turn the same (#321). On seed 2 that
        // was a walk in six. It is refused now, before a step is taken, so
        // whatever chose it hears that it came to nothing.
        let from = self.population.agents[agent_index].state.position;
        if !self.world.can_walk_between((from.0, from.1), (target.0, target.1)) {
            *self
                .what_a_threat_came_to
                .entry("walk: no way there".to_string())
                .or_insert(0) += 1;
            if std::env::var("WALK_DETAIL").is_ok() {
                let why = match self.population.agents[agent_index].errand.as_ref() {
                    Some(errand) => format!("errand for {:?}", errand.for_drive),
                    None => format!("no errand, pressing {:?}", self.population.agents[agent_index].what_presses_hardest()),
                };
                *self.what_a_threat_came_to.entry(format!("walk: no way there, {why}")).or_insert(0) += 1;
            }
            // And an errand to there is over. It holds its place across
            // turns, so it would have been refused again every turn until it
            // ran out of patience: thirty-nine and two hundred times, on two
            // worlds, for one errand (#321).
            let agent = &mut self.population.agents[agent_index];
            if agent.errand.as_ref().is_some_and(|errand| {
                !self.world.can_walk_between((from.0, from.1), (errand.going_to.0, errand.going_to.1))
            }) {
                agent.errand = None;
                *self
                    .what_a_threat_came_to
                    .entry("errand: no way there".to_string())
                    .or_insert(0) += 1;
            }
            return ActionResult::failure(format!(
                "No way from ({}, {}) to ({}, {})",
                from.0, from.1, target.0, target.1
            ));
        }

        let mut last = self.a_step_toward(target, agent_index);
        if !last.success {
            // Going nowhere: the rest of the half hour goes on it.
            self.population.agents[agent_index].state.minutes_left_this_turn = 0.0;
            return last;
        }
        let start = self.population.agents[agent_index].state.position;
        if (start.0, start.1) == (target.0, target.1) {
            self.population.agents[agent_index].state.minutes_left_this_turn = 0.0;
            return last;
        }

        let load = Self::what_this_load_costs(&self.population.agents[agent_index]);
        let mut walked = 1u32;
        self.take_what_is_in_the_snares_about(agent_index);

        // What along the way would frighten this one, gathered once, and
        // which of it was in sight when they set off. A walk that ends within
        // sight of where it began passes nothing that was not in sight at the
        // start, so there is nothing to gather.
        let sees = Self::AS_FAR_AS_ANYBODY_SEES_A_BEAST;
        let how_far = (target.0 - start.0).abs().max((target.1 - start.1).abs());
        let dangers = if how_far > sees {
            self.what_would_frighten(agent_index, (can_cover as i32).min(how_far) + sees)
        } else {
            Vec::new()
        };
        let in_sight_already: Vec<bool> = dangers
            .iter()
            .map(|(x, y)| (start.0 - x).abs().max((start.1 - y).abs()) <= sees)
            .collect();

        let now = self.current_turn;
        let how_bad_is_it = |sim: &Self, at: (i32, i32, i32)| {
            sim.population.agents[agent_index]
                .exploration_knowledge
                .how_bad_is_it_there(crate::world::Position::new(at.0, at.1), now)
        };
        let began_somewhere_bad = how_bad_is_it(self, start) > Self::BAD_ENOUGH_TO_GO_ROUND;
        let in_need = {
            let agent = &self.population.agents[agent_index];
            let asking = |d: DriveType| agent.drives.get(d).is_some_and(|drive| drive.is_active());
            asking(DriveType::Hunger)
                || asking(DriveType::Thirst)
                || agent.body_temperature.is_too_cold()
                || agent.state.is_starving()
        };

        let mut the_way = self
            .the_way_there((start.0, start.1), (target.0, target.1), Self::AS_FAR_AS_A_ROUTE_IS_LOOKED_FOR)
            .map(|route| route.into_iter().collect::<std::collections::VecDeque<_>>());
        if the_way.is_none() {
            *self
                .what_a_threat_came_to
                .entry("walk: no route found".to_string())
                .or_insert(0) += 1;
        }
        let mut saw_trouble_at: Option<(i32, i32)> = None;

        while walked < can_cover {
            let here = self.population.agents[agent_index].state.position;
            if here == *target {
                break;
            }
            let step = match the_way.as_mut() {
                Some(route) => match route.pop_front() {
                    // **Never a foot on ground nobody can stand on.** The
                    // route may end on its goal whatever the goal is; a walk
                    // to the water stops on the bank (#295).
                    Some(cell) if !self.is_passable_tile(cell.0, cell.1) => break,
                    // **Nor into a beast's ground.** A boar or a mammoth seen
                    // twenty metres off is walked round or waited out; warned
                    // off and backed away, people walked straight back in and
                    // were charged nine and twelve times over (#372).
                    Some(cell) if self.does_this_one_stop_short(agent_index, (here.0, here.1), cell) => break,
                    Some(cell) => {
                        let agent = &mut self.population.agents[agent_index];
                        agent.stepped_from = Some((here.0, here.1));
                        agent.state.position = (cell.0, cell.1, here.2);
                        ActionResult::success()
                            .with_message(format!("Walked to ({}, {})", cell.0, cell.1))
                    }
                    None => break,
                },
                None => self.a_step_toward(target, agent_index),
            };
            if !step.success {
                break;
            }
            walked += 1;
            last = step;

            if walked % Self::CLOSE_ENOUGH_TO_A_SNARE as u32 == 0 {
                self.take_what_is_in_the_snares_about(agent_index);
            }

            let here = self.population.agents[agent_index].state.position;
            if !in_need && !began_somewhere_bad && how_bad_is_it(self, here) > Self::BAD_ENOUGH_TO_GO_ROUND {
                break;
            }
            if let Some(danger) = dangers.iter().enumerate().find_map(|(which, (x, y))| {
                (!in_sight_already[which] && (here.0 - x).abs().max((here.1 - y).abs()) <= sees)
                    .then_some((*x, *y))
            }) {
                saw_trouble_at = Some(danger);
                break;
            }
        }
        self.take_what_is_in_the_snares_about(agent_index);

        if let Some((x, y)) = saw_trouble_at {
            self.population.agents[agent_index]
                .exploration_knowledge
                .saw_danger(crate::world::Position::new(x, y), "something", 1.0, now);
        }

        let minutes = (walked as f32 / cells_a_minute).clamp(1.0, left);
        let (id, at, sight) = {
            let agent = &mut self.population.agents[agent_index];
            agent.state.minutes_left_this_turn = (left - minutes).max(0.0);
            agent.state.minutes_walked += minutes;
            agent.state.walking_effort += minutes * pace::WHAT_WALKING_BURNS * load;
            agent.state.walked_with_time_to_spare = agent.state.minutes_left_this_turn > 0.0;
            (agent.id, agent.state.position, agent.sight_range())
        };
        // Whatever the rest of the half hour can reach from here is read as it
        // stands today: as far as the walker sees, or as far as a turn of
        // gathering reaches, whichever is further. Waking asks only after the
        // nodes that are asleep, so it is cheap; looking about again is not,
        // and is only worth it somewhere the turn's own sight pass did not
        // already see from where the walk began.
        let reach = (sight.max(1) as u32).max(Self::FORAGE_RADIUS) + 2;
        self.world
            .wake_the_nodes_near(crate::world::Position::new(at.0, at.1), reach);
        let came = (at.0 - start.0).abs().max((at.1 - start.1).abs());
        if came > sees {
            self.population.process_exploration_of(&mut self.world, Some(id));
        }

        // Paid for by the minute in the body's bill, not as an action
        last.energy_cost = 0.0;
        last
    }

    /// How bad a remembered place has to look before a walk goes no further
    /// into it.
    pub(in crate::analytics) const BAD_ENOUGH_TO_GO_ROUND: f32 = 0.5;

    /// One step towards `target`: the whole of what a walk was when a turn
    /// was a cell.
    pub(in crate::analytics) fn a_step_toward(&mut self, target: &(i32, i32, i32), agent_index: usize) -> ActionResult {
        use crate::world::grid::Position;

        // Get agent current position
        let agent = &self.population.agents[agent_index];
        let current_pos = agent.state.position;
        let current_2d = Position::new(current_pos.0, current_pos.1);

        // Target position
        let target_2d = Position::new(target.0, target.1);

        // Check if already at target (including Z-axis)
        if current_2d == target_2d && current_pos.2 == target.2 {
            // Counted, because a walk to where you are standing is a turn
            // that bought nothing and is invisible to every other
            // instrument: it is booked as a `Move` and it succeeds.
            // **Counted, because nothing else could see it.**
            //
            // A walk to the tile the agent is already standing on is booked
            // as a `Move`, costs the whole turn, and returns *success* - so
            // it appears in no refusal tally anywhere. It is the one wasted
            // turn in this model that no instrument reached, which is why six
            // passes over the turn budget went past it.
            //
            // Measured over three seeded settlements across the hungry gap,
            // by this counter, which writes to a tally nothing reads for
            // behaviour and so does not move the run: **15,296 of 99,046
            // person-turns - 15.4% of them** - against `Eat` at 3.6% and the
            // store at 1.6%. The other half of the same reading: a body
            // covers ten paces a person-day and nets 1.9, so five paces in
            // six are undone.
            //
            // By whether the agent was on an errand at the time: no errand
            // 6,910, Rest 4,171, Preparedness 1,948, Curiosity 1,049,
            // Reproduction 828.
            //
            // See ISSUES_FOUND #234. The counter stays whatever is done about
            // the waste, because a thing that cannot be seen comes back.
            let label = match self.population.agents[agent_index].errand.as_ref() {
                Some(errand) => format!("move: already there, errand for {:?}", errand.for_drive),
                None => "move: already there, no errand".to_string(),
            };
            *self.what_a_threat_came_to.entry(label).or_insert(0) += 1;
            *self
                .what_a_threat_came_to
                .entry("move: already there".to_string())
                .or_insert(0) += 1;
            return ActionResult::success()
                .with_message("Already at destination".to_string());
        }

        // Calculate movement distance (3D Manhattan distance)
        let dx = target.0 - current_pos.0;
        let dy = target.1 - current_pos.1;
        let dz = target.2 - current_pos.2;

        // Normalize to -1, 0, or 1 for each axis
        let step_x = if dx > 0 { 1 } else if dx < 0 { -1 } else { 0 };
        let step_y = if dy > 0 { 1 } else if dy < 0 { -1 } else { 0 };
        let step_z = if dz > 0 { 1 } else if dz < 0 { -1 } else { 0 };

        // Determine next step - prioritize horizontal movement, then vertical
        // This models climbing/descending as slower than horizontal movement
        //
        // Candidates are ordered best-first: the direct step, then the
        // other axis, then a sidestep. Without the fallbacks an agent
        // whose direct route runs into a lake retries the same blocked
        // step forever, which strands it (and, if it was on its way to
        // food, starves it).
        let mut candidates: Vec<(i32, i32, i32)> = Vec::new();
        let push = |candidate: (i32, i32, i32), candidates: &mut Vec<(i32, i32, i32)>| {
            if candidate != current_pos && !candidates.contains(&candidate) {
                candidates.push(candidate);
            }
        };

        let x_step = (current_pos.0 + step_x, current_pos.1, current_pos.2);
        let y_step = (current_pos.0, current_pos.1 + step_y, current_pos.2);
        let z_step = (current_pos.0, current_pos.1, current_pos.2 + step_z);

        if dx.abs() >= dy.abs() && dx.abs() >= dz.abs() {
            push(x_step, &mut candidates);
            push(y_step, &mut candidates);
            push(z_step, &mut candidates);
        } else if dy.abs() >= dz.abs() {
            push(y_step, &mut candidates);
            push(x_step, &mut candidates);
            push(z_step, &mut candidates);
        } else {
            push(z_step, &mut candidates);
            push(x_step, &mut candidates);
            push(y_step, &mut candidates);
        }

        // Sidesteps perpendicular to the blocked direction, so agents
        // can work their way around an obstacle rather than stall
        for (side_x, side_y) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            push(
                (current_pos.0 + side_x, current_pos.1 + side_y, current_pos.2),
                &mut candidates,
            );
        }

        // Take the direct step when it is clear; otherwise search for a
        // route around whatever is in the way before falling back to a
        // sidestep, so agents do not oscillate against an obstacle.
        //
        // **But not straight back onto the tile just left.** The direct step
        // and the search do not agree about which way to go round something,
        // and taking whichever is open first let them take turns: on one
        // tile the direct step was clear and stepped west, on the next it was
        // blocked and the search said the way round lay back east. Traced
        // through a winter, somebody on half their reserve walked between two
        // tiles a pace apart for two days on the way to a pit nine paces
        // off, until they starved. Where the direct step would undo the last
        // one, the search decides, and it decides the same way from both
        // tiles. See ISSUES_FOUND #254.
        let came_off = self.population.agents[agent_index].stepped_from;
        let direct_step = candidates
            .first()
            .copied()
            .filter(|candidate| self.is_passable_tile(candidate.0, candidate.1))
            .filter(|candidate| came_off != Some((candidate.0, candidate.1)));

        let step = direct_step
            // The search may offer its goal whatever the goal is; nobody is
            // put on water by it (#295).
            .or_else(|| {
                self.next_step_toward(current_pos, *target)
                    .filter(|step| self.is_passable_tile(step.0, step.1))
            })
            .or_else(|| {
                candidates
                    .iter()
                    .copied()
                    .find(|candidate| self.is_passable_tile(candidate.0, candidate.1))
            });

        let (next_x, next_y, next_z) = match step {
            Some(step) => step,
            None => {
                // Say which, because "no passable route" was being read as a
                // pathfinding failure and it is not one. The direct step, a
                // breadth-first search of four thousand tiles and all four
                // neighbours have all been tried by this point, so there is
                // no route because **there is nowhere to put a foot**: this
                // agent is boxed in on every side. The only question worth
                // asking is what it is boxed in by, and by standing on what.
                let standing_on = self
                    .world
                    .grid
                    .get_tile(&Position::new(current_pos.0, current_pos.1))
                    .map(|tile| format!("{:?}", tile.terrain.terrain_type))
                    .unwrap_or_else(|| "off the map".to_string());
                let can_stand_here = self.is_passable_tile(current_pos.0, current_pos.1);
                let ways_out = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .filter(|(dx, dy)| self.is_passable_tile(current_pos.0 + dx, current_pos.1 + dy))
                    .count();

                return ActionResult::failure(format!(
                    "No passable route toward destination                      (standing on {standing_on}, which is {}, with {ways_out} ways out)",
                    if can_stand_here { "walkable" } else { "not walkable" }
                ));
            }
        };

        // Get movement speed multiplier from leg health
        let agent = &self.population.agents[agent_index];
        let body_speed = agent.body.movement_speed_multiplier() * agent.what_my_bones_leave();

        // Get transport speed multiplier (mounts provide speed boost!)
        let transport_speed = agent.transport.effective_speed_modifier();

        // Combined movement speed (body health * transport bonus)
        let movement_speed = body_speed * transport_speed;

        // Base energy cost (modified by speed and distance)
        let base_energy_cost = 2.0;
        let actual_energy_cost = if movement_speed > 0.1 {
            // And by what is on the agent's back. Carrying was free
            // until now: a man walked as easily under sixty pounds of
            // stone as under nothing, which made a full pack pure
            // gain and a basket a thing with no cost at all. A load
            // is paid for with every step taken under it - which is
            // what `verbs::CARRY` had always claimed and nothing had
            // ever made true.
            base_energy_cost * Self::what_this_load_costs(agent) / movement_speed
        } else {
            // Legs too damaged, can't move
            return ActionResult::failure("Too injured to move (legs crippled)".to_string());
        };

        // Not into a beast's ground (#372): the step is not taken
        if self.does_this_one_stop_short(agent_index, (current_pos.0, current_pos.1), (next_x, next_y)) {
            let beast = self.whose_ground_is_this((next_x, next_y)).unwrap_or_default();
            return ActionResult::success()
                .with_energy_cost(0.0)
                .with_message(format!("Stopped short of the {beast}'s ground"));
        }

        // Update agent position (including Z-axis)
        let agent = &mut self.population.agents[agent_index];
        agent.stepped_from = Some((current_pos.0, current_pos.1));
        agent.state.position = (next_x, next_y, next_z);

        // Calculate remaining 3D distance
        let remaining_distance = ((target.0 - next_x).abs() + (target.1 - next_y).abs() + (target.2 - next_z).abs()) as u32;

        debug!(
            "Agent {} moved from ({}, {}, {}) to ({}, {}, {}) (distance to target: {}, speed: {:.2}x, mounted: {})",
            agent.id, current_pos.0, current_pos.1, current_pos.2, next_x, next_y, next_z,
            remaining_distance, movement_speed,
            if agent.transport.is_mounted() { "yes" } else { "no" }
        );

        // Determine drive satisfaction based on purpose (Safety or Curiosity)
        let drive_type = if remaining_distance <= 5 {
            Some(DriveType::Safety) // Moving to nearby location (fleeing or seeking safety)
        } else {
            Some(DriveType::Curiosity) // Exploring distant location
        };

        let mut result = ActionResult::success()
            .with_energy_cost(actual_energy_cost)
            .with_message(format!("Moved to ({}, {}, {}), {} steps to goal", next_x, next_y, next_z, remaining_distance));

        if let Some(drive) = drive_type {
            result = result.with_drive_change(drive, -0.05);
        }

        result
    }

    /// `Action::SeekShelter`.
    pub(in crate::analytics) fn seeking_shelter(&mut self, agent_index: usize) -> ActionResult {
        // Find nearest shelter (completed building or forest)
        let agent_tuple_pos = self.population.agents[agent_index].state.position;
        let agent_pos = crate::world::Position::new(agent_tuple_pos.0, agent_tuple_pos.1);

        // Check if already in shelter
        let in_building = self.world.buildings.iter().any(|b| {
            b.position == agent_pos && b.is_a_roof()
        });

        let in_forest = self.world.grid.get_tile(&agent_pos)
            .map(|t| matches!(t.terrain.terrain_type, crate::world::TerrainType::Forest))
            .unwrap_or(false);

        if in_building || in_forest {
            // Already in shelter - recover from exposure, and huddle.
            //
            // The huddle is what makes the turn worth spending. A roof warms
            // a body at the sheltered rate wherever it stands, and this did
            // nothing beyond that, so it could never end the cold that
            // chose it: a cold man stood under his roof turn after turn,
            // 28% of every turn in the hungry gap, until the weather turned
            // (#233). Curled up and shivering, and against others doing the
            // same, a body warms faster than standing - the weather pass
            // gives it back (`WHAT_HUDDLING_IS_WORTH`).
            let agent = &mut self.population.agents[agent_index];
            agent.exposure_status.recover(0.05);
            agent.state.huddled = true;

            return ActionResult::success()
                .with_drive_change(DriveType::Safety, -0.3)
                .with_energy_cost(0.0)
                .with_message(format!(
                    "Taking shelter (exposure: {:.2})",
                    agent.exposure_status.exposure_damage
                ));
        }

        let nearest_shelter = self.nearest_shelter_from(agent_tuple_pos);

        // Move towards nearest shelter, routing around obstacles.
        // Stepping straight at it stalls against the first lake or
        // building in the way, which strands the agent in the weather
        // it was trying to escape.
        if let Some(shelter_pos) = nearest_shelter {
            let target = (shelter_pos.x, shelter_pos.y, agent_tuple_pos.2);

            match self.next_step_toward(agent_tuple_pos, target) {
                Some(step) => {
                    let agent = &mut self.population.agents[agent_index];
                    agent.state.position = step;

                    ActionResult::success()
                        .with_drive_change(DriveType::Safety, -0.1)
                        .with_energy_cost(5.0)
                        .with_message(format!(
                            "Moving towards shelter at ({}, {})",
                            shelter_pos.x, shelter_pos.y
                        ))
                }
                None => ActionResult::failure("Path to shelter blocked".to_string()),
            }
        } else {
            ActionResult::failure("No shelter found nearby".to_string())
        }
    }

    /// `Action::Mount`.
    pub(in crate::analytics) fn mounting(&mut self, transport_id: &uuid::Uuid, agent_index: usize) -> ActionResult {
        let agent = &mut self.population.agents[agent_index];

        // Try to mount the transport
        match agent.transport.mount_transport(transport_id) {
            Ok(()) => {
                debug!("Agent {} mounted transport {}", agent.id, transport_id);

                ActionResult::success()
                    .with_drive_change(DriveType::Utility, -0.1)
                    .with_energy_cost(2.0)
                    .with_message("Successfully mounted".to_string())
            }
            Err(err) => ActionResult::failure(err),
        }
    }

    /// `Action::Dismount`.
    pub(in crate::analytics) fn dismounting(&mut self, agent_index: usize) -> ActionResult {
        let agent = &mut self.population.agents[agent_index];

        if !agent.transport.is_mounted() {
            return ActionResult::failure("Not currently mounted".to_string());
        }

        agent.transport.dismount_current();
        debug!("Agent {} dismounted", agent.id);

        ActionResult::success()
            .with_energy_cost(1.0)
            .with_message("Dismounted from transport".to_string())
    }

    /// `Action::Wait`.
    pub(in crate::analytics) fn waiting(&mut self, agent_index: usize, rng: &mut rand::rngs::StdRng) -> ActionResult {
        // Wait/rest action - restores energy, calms emotions
        let agent = &mut self.population.agents[agent_index];

        // Restore a small amount of energy (resting)
        let energy_restored = rng.gen_range(3.0..6.0);
        agent.state.energy = (agent.state.energy + energy_restored).min(100.0);

        // Reduce negative emotions slightly (calming effect)
        agent.emotions.anger = (agent.emotions.anger - 0.02).max(0.0);
        agent.emotions.fear = (agent.emotions.fear - 0.02).max(0.0);

        debug!(
            "Agent {} waited, restored {:.1} energy, reduced stress",
            agent.id, energy_restored
        );

        ActionResult::success()
            .with_drive_change(DriveType::Rest, -0.15) // Satisfies rest drive
            .with_message(format!("Rested and recovered {:.1} energy", energy_restored))
    }

    /// `Action::Explore`.
    pub(in crate::analytics) fn exploring(&mut self, direction: &(i32, i32, i32), agent_index: usize, turn_now: u32) -> ActionResult {
        // Exploration action - move and discover new areas
        let current_pos = self.population.agents[agent_index].state.position;

        // Calculate target position in exploration direction
        let target_x = current_pos.0 + direction.0;
        let target_y = current_pos.1 + direction.1;
        let target_z = current_pos.2 + direction.2;

        // Looking about is still walking, and this was the one way of walking
        // that asked nothing about where it was going: no bounds, no water,
        // no building. An agent exploring at the edge stepped off the map and
        // was stranded there for the rest of its life - see the reasoning on
        // the newborn in `agents::reproduction`. Somebody who cannot go that
        // way has still spent the turn looking, and looks from where they
        // stand.
        let (target_x, target_y) = if self.is_passable_tile(target_x, target_y) {
            (target_x, target_y)
        } else {
            (current_pos.0, current_pos.1)
        };
        let target_pos = (target_x, target_y, target_z);

        // What is really out here, before anybody's opinion of it
        let exploration_radius = 3; // Can see 3 tiles in each direction
        let really_here: std::collections::BTreeSet<crate::world::Position> = self
            .world
            .nodes_near(
                crate::world::Position::new(target_x, target_y),
                exploration_radius as u32,
            )
            .filter(|resource| {
                (resource.position.x - target_x).abs() <= exploration_radius
                    && (resource.position.y - target_y).abs() <= exploration_radius
            })
            .map(|resource| {
                crate::world::Position::new(resource.position.x, resource.position.y)
            })
            .collect();

        let worked_out = &self.world.where_it_was_worked_out;

        let agent = &mut self.population.agents[agent_index];
        let agent_id = agent.id;

        // Move agent to new position
        agent.state.position = target_pos;

        // Mark tiles as explored in a radius around new position
        let mut newly_explored_count = 0;

        for dx in -exploration_radius..=exploration_radius {
            for dy in -exploration_radius..=exploration_radius {
                let explore_pos = crate::world::Position::new(
                    target_x + dx,
                    target_y + dy,
                );

                if agent.exploration_knowledge.explore_tile(explore_pos, self.current_turn) {
                    newly_explored_count += 1;
                }
            }
        }

        // And the area takes an impression. Once a day, however long anybody
        // stands in it - see `agents::whereabouts`. This is the general half
        // of the map: what a place leaves behind by being lived in, as
        // against the places that answered something, which are kept for
        // years and separately.
        agent.whereabouts.looked_at(
            crate::agents::whereabouts::Area::holding(target_pos),
            crate::agents::Agent::what_day_it_is(self.current_turn),
        );

        // Seeing for yourself.
        //
        // An agent's knowledge of where things are is fed both by
        // looking and by being told, and the two went into the same
        // map with nothing to tell them apart. So a man walked to the
        // place he had been told about, found bare ground, and read
        // his own hearsay back off the map as confirmation - which
        // made every lie verify as true and left the whole
        // lie-detection apparatus unable to detect anything.
        //
        // This is the moment a lie is found out, and the only moment
        // it can be: the agent is standing on the spot and there is
        // nothing there. Sweeping a buffer of remembered claims every
        // hundred turns caught almost none of them, because a claim
        // had to survive the buffer *and* the agent had to happen to
        // walk to it inside the same window.
        let centre = crate::world::Position::new(target_x, target_y);
        let found_out = agent.exploration_knowledge.hearsay_in_view(
            centre,
            exploration_radius,
            &really_here,
        );

        // What is not there when you are standing on it is not there
        agent
            .exploration_knowledge
            .known_resources
            .retain(|where_it_is, _| {
                let in_view = (where_it_is.x - centre.x).abs() <= exploration_radius
                    && (where_it_is.y - centre.y).abs() <= exploration_radius;
                !in_view || really_here.contains(where_it_is)
            });
        agent
            .exploration_knowledge
            .who_told_me
            .retain(|where_it_is, _| {
                let in_view = (where_it_is.x - centre.x).abs() <= exploration_radius
                    && (where_it_is.y - centre.y).abs() <= exploration_radius;
                !in_view || really_here.contains(where_it_is)
            });

        for (where_it_is, said, what_they_said) in found_out {
            if said.who == agent_id {
                continue;
            }
            let subject = format!("{:?}", what_they_said).to_lowercase();

            // Ground that has been worked looks worked, and somebody
            // else stripping a seam between the telling and the walk
            // is not evidence against the man who told you about it.
            if said.does_bare_ground_convict_him(
                self.current_turn,
                worked_out.contains(&where_it_is),
            ) {
                agent.found_out_i_was_lied_to(said.who, &subject, self.current_turn);
            } else {
                agent.found_out_they_were_out_of_date(said.who);
            }
        }

        // And what he was told was here, and is. Both copies of this
        // sweep only ever asked whether a claim had failed - see
        // ISSUES_FOUND #48 for why there are two of them - so a man's
        // standing could only ever fall.
        let borne_out = agent.exploration_knowledge.hearsay_borne_out(
            centre,
            exploration_radius,
            &really_here,
        );

        for (where_it_is, said) in borne_out {
            agent.exploration_knowledge.who_told_me.remove(&where_it_is);

            let how_much = self
                .world
                .nodes_on(where_it_is)
                .next()
                .map(|resource| resource.amount)
                .unwrap_or(0);
            agent
                .exploration_knowledge
                .saw_it_again(where_it_is, how_much, self.current_turn);

            if said.who != agent_id {
                agent.found_out_they_were_right(said.who);
            }
        }

        // Discover nearby resources (within exploration radius)
        let mut discoveries = Vec::new();
        for resource in self.world.nodes_near(
            crate::world::Position::new(target_x, target_y),
            exploration_radius as u32,
        ) {
            let resource_pos = crate::world::Position::new(
                resource.position.x,
                resource.position.y,
            );
            let dx = (resource_pos.x - target_x).abs();
            let dy = (resource_pos.y - target_y).abs();

            if dx <= exploration_radius && dy <= exploration_radius {
                if agent.exploration_knowledge.discover_resource(
                    resource_pos,
                    resource.resource_type,
                    self.current_turn,
                ) {
                    discoveries.push(format!("{:?}", resource.resource_type));
                }
            }
        }


        // Construct message about exploration results
        let mut message = format!(
            "Explored new area, discovered {} tiles",
            newly_explored_count
        );
        if !discoveries.is_empty() {
            message.push_str(&format!(", found: {}", discoveries.join(", ")));
        }

        debug!(
            "Agent {} explored to ({}, {}, {}), discovered {} new tiles",
            agent_id, target_x, target_y, target_z, newly_explored_count
        );

        // Grant Navigation XP for exploration (more for new discoveries)
        let agent = &mut self.population.agents[agent_index];
        let nav_xp = if newly_explored_count > 0 { 2 } else { 1 };
        agent.skills.practise(crate::agents::skills::SkillType::Navigation, nav_xp, turn_now);

        // Exploration is rewarding
        let curiosity_satisfaction = if newly_explored_count > 0 { 0.3 } else { 0.1 };

        ActionResult::success()
            .with_drive_change(DriveType::Curiosity, -curiosity_satisfaction)
            .with_energy_cost(5.0) // Exploration takes energy
            .with_message(message)
    }
}
