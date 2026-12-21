//! Farmsteads: a household that has settled to farm, and where its home goes
//! (#468, #469).
//!
//! A field is seed and days of work put in for a harvest months off, like a
//! store: it pays a household that will be there to bring it in. A foraging
//! camp moves on when its ground is stripped. A household that knows how to
//! break ground, and whose camp's crops have paid, may stay and farm instead
//! (#468). It is the household that settles, not the camp: the rest may move
//! on without it.
//!
//! **Where the home goes is a matter of walking (#469).** Every minute a
//! farmer spends on a field is counted to it (`Agent::worked_a_field`), and
//! the household's home goes where the walk to the fields it works most is
//! least. Until it has a house it follows them; with one, it moves only when
//! its fields have gone more than a walk from the house, and builds again.
//! Farmers spread out as land runs short: a couple whose parents farm, and a
//! household whose walk is mostly other people's fields, go out to free land.
//!
//! **A field is not left for nobody (#471).** A berry bush bears every
//! summer whoever planted it, and a field sown once stands again where it
//! was. A household weighing a move counts the field crops about its home
//! that the move would leave with nobody in reach to bring them in, and
//! stays if that is waste to it.

use crate::analytics::Simulation;
use crate::environment::Action;

impl Simulation {
    /// How far a household's home has to be from where it works before it
    /// moves there, in cells (#469). A few paces is not worth a new hearth.
    pub(in crate::analytics) const A_HOME_MOVES_FOR: i32 = 3;

    /// The field time a household puts in before its home is placed by it,
    /// in minutes (#469): half a day's work.
    pub(in crate::analytics) const FIELD_TIME_THAT_PLACES_A_HOME: f32 = 240.0;

    /// The field time that makes a field this household's own, as against
    /// one it once lent a hand on, in minutes (#469).
    pub(in crate::analytics) const FIELD_TIME_THAT_MAKES_A_FIELD_OURS: f32 = 60.0;

    /// How far a household looks for free land, in cells: a camp's reach,
    /// so the farmsteads that spread out are still neighbours (#469).
    pub(in crate::analytics) const HOW_FAR_TO_LOOK_FOR_FREE_LAND: i32 = Self::THE_REACH_OF_A_CAMP;

    /// The spacing of the places looked at for free land, in cells (#469).
    const FREE_LAND_LOOKED_AT_EVERY: usize = 6;

    /// How many field crops left with nobody to bring them in, times how
    /// much waste bothers somebody, hold their household where it is
    /// (#471): one. Most will not walk away from a single bearing field;
    /// the frugal not even that, the lazy from three.
    pub(in crate::analytics) const CROPS_LEFT_THAT_HOLD_A_HOME: f64 = 1.0;

    /// The field crops within a walk of `from` that a household moving its
    /// home to `to` would leave with nobody to bring them in (#471): not
    /// within a walk of the new home, nor of any of the `others` farmsteads.
    pub(in crate::analytics) fn crops_a_move_would_leave(&self, from: (i32, i32), to: (i32, i32), others: &[(i32, i32)]) -> u64 {
        let walk = Self::FIELD_WALK_RADIUS as i32;
        self.world
            .nodes_near(crate::world::Position::new(from.0, from.1), Self::FIELD_WALK_RADIUS)
            .filter(|crop| crop.on_a_field && Self::edible_item_for(crop.resource_type).is_some())
            .map(|crop| (crop.position.x, crop.position.y))
            .filter(|at| !Self::within(*at, to, walk) && !others.iter().any(|other| Self::within(*at, *other, walk)))
            .count() as u64
    }

    /// Whether this one would move their household's home and leave this
    /// many field crops with nobody to bring them in (#471).
    pub(in crate::analytics) fn would_this_one_leave_these_crops(agent: &crate::agents::Agent, left: u64) -> bool {
        left as f64 * agent.how_much_waste_bothers_me() < Self::CROPS_LEFT_THAT_HOLD_A_HOME
    }

    /// Where a household moving its home leaves from, and the farmsteads
    /// that would still be about when it has gone (#471): its own
    /// farmstead and every other one, or, with none of its own, where it
    /// lives and every farmstead.
    fn where_a_household_leaves_from(&self, agent: &crate::agents::Agent) -> ((i32, i32), Vec<(i32, i32)>) {
        let own = self.our_own_farmstead(agent);
        let from = own
            .map(|index| (self.world.farmsteads[index].at.x, self.world.farmsteads[index].at.y))
            .unwrap_or_else(|| Self::where_this_one_lives(agent));
        let others = self
            .world
            .farmsteads
            .iter()
            .enumerate()
            .filter(|(index, _)| Some(*index) != own)
            .map(|(_, farmstead)| (farmstead.at.x, farmstead.at.y))
            .collect();
        (from, others)
    }

    /// The farmstead this one's own household holds: theirs, or their
    /// partner's (#469).
    pub(in crate::analytics) fn our_own_farmstead(&self, agent: &crate::agents::Agent) -> Option<usize> {
        let partner = agent.my_partner();
        self.world
            .farmsteads
            .iter()
            .position(|farmstead| farmstead.whose == agent.id || Some(farmstead.whose) == partner)
    }

    /// Where this one's household lives and farms from, if it has settled
    /// (#468, #469): their own farmstead or their partner's, or, while they
    /// have no partner, a parent's. A grown son or daughter works the family
    /// fields until they pair, and then the couple wants land of its own.
    pub(in crate::analytics) fn the_farmstead_of(&self, agent: &crate::agents::Agent) -> Option<(i32, i32)> {
        if let Some(index) = self.our_own_farmstead(agent) {
            let at = self.world.farmsteads[index].at;
            return Some((at.x, at.y));
        }
        if agent.my_partner().is_some() {
            return None;
        }
        self.world
            .farmsteads
            .iter()
            .find(|farmstead| agent.parent_ids.contains(&farmstead.whose))
            .map(|farmstead| (farmstead.at.x, farmstead.at.y))
    }

    /// How much better ploughland the ground a camp would move to has to be
    /// before this one would rather move there than settle here (#468). Half
    /// as good again, as a farmer moving to farmland wants
    /// (`FARMLAND_WORTH_MOVING_FOR`). Somebody who likes new country moves for
    /// any ground as good; somebody stubborn wants it more than twice as good.
    pub(in crate::analytics) fn better_farmland_it_takes_to_move_on(agent: &crate::agents::Agent) -> f32 {
        use crate::core::traits::Trait;
        if agent.traits.has(Trait::Explorer) {
            1.0
        } else if agent.traits.has(Trait::Stubborn) {
            Self::FARMLAND_WORTH_MOVING_FOR * Self::FARMLAND_WORTH_MOVING_FOR
        } else {
            Self::FARMLAND_WORTH_MOVING_FOR
        }
    }

    /// Whether this one's household would stay and farm where it lives
    /// rather than move on to `there` (#468, #469). The choice is made when
    /// the camp would move, by somebody who knows how to break ground, whose
    /// camp's crops have paid, with ground here a plough will take and none
    /// clearly better where the move would go.
    pub(in crate::analytics) fn would_this_household_settle_here(
        &self,
        agent: &crate::agents::Agent,
        lives: (i32, i32),
        there: (i32, i32),
    ) -> bool {
        if !agent.knows_how_to_do("TillSoil") || !self.do_the_camps_crops_pay(agent) {
            return false;
        }
        let here = self.what_this_ground_is_worth_to_a_farmer(lives);
        if here <= 0.0 {
            return false;
        }
        self.what_this_ground_is_worth_to_a_farmer(there) < here * Self::better_farmland_it_takes_to_move_on(agent)
    }

    /// Note a farmstead for the turn to carry out (#468, #469).
    pub(in crate::analytics) fn propose_a_farmstead(&self, agent: &crate::agents::Agent, at: (i32, i32), on_free_land: bool) {
        *self.farmstead_proposed.borrow_mut() = Some((agent.id, at, on_free_land));
    }

    /// The fields this one's household has worked, and the minutes each
    /// (#469): theirs and their partner's, still under the plough.
    pub(in crate::analytics) fn the_fields_this_household_works(&self, agent: &crate::agents::Agent) -> Vec<((i32, i32), f32)> {
        let partner = agent
            .my_partner()
            .and_then(|partner| self.population.agents.iter().find(|them| them.id == partner && them.state.is_alive));
        let mut worked: Vec<((i32, i32), f32)> = Vec::new();
        for (at, minutes) in agent
            .time_on_fields
            .iter()
            .chain(partner.into_iter().flat_map(|them| them.time_on_fields.iter()))
        {
            let still_a_field = self
                .world
                .grid
                .get_tile(&crate::world::Position::new(at.0, at.1))
                .is_some_and(|tile| tile.terrain.is_cultivated());
            if !still_a_field {
                continue;
            }
            match worked.iter_mut().find(|(field, _)| field == at) {
                Some((_, spent)) => *spent += minutes,
                None => worked.push((*at, *minutes)),
            }
        }
        worked
    }

    /// Where this one's household would live to walk least to the fields it
    /// works, weighted by the time it spends on each (#469): the weighted
    /// middle of them, east-west and north-south, on the nearest dry ground
    /// that is not itself a field. None until it has put in enough time to
    /// say (`FIELD_TIME_THAT_PLACES_A_HOME`).
    pub(in crate::analytics) fn where_this_household_works(&self, agent: &crate::agents::Agent) -> Option<(i32, i32)> {
        let worked = self.the_fields_this_household_works(agent);
        let total: f32 = worked.iter().map(|(_, minutes)| minutes).sum();
        if total < Self::FIELD_TIME_THAT_PLACES_A_HOME {
            return None;
        }
        let the_middle = |along: fn(&(i32, i32)) -> i32| {
            let mut by: Vec<(i32, f32)> = worked.iter().map(|(at, minutes)| (along(at), *minutes)).collect();
            by.sort_by_key(|(at, _)| *at);
            let mut so_far = 0.0;
            for (at, minutes) in &by {
                so_far += minutes;
                if so_far * 2.0 >= total {
                    return *at;
                }
            }
            by.last().map(|(at, _)| *at).unwrap_or(0)
        };
        self.a_place_to_live_by((the_middle(|at| at.0), the_middle(|at| at.1)))
    }

    /// The nearest dry ground to a place that is not a field, within a few
    /// paces of it: where a hearth and a house can go (#469).
    pub(in crate::analytics) fn a_place_to_live_by(&self, at: (i32, i32)) -> Option<(i32, i32)> {
        let fit = |place: (i32, i32)| {
            self.world
                .grid
                .get_tile(&crate::world::Position::new(place.0, place.1))
                .is_some_and(|tile| tile.terrain.is_walkable() && !tile.terrain.is_aquatic() && !tile.terrain.is_cultivated())
        };
        for reach in 0..=Self::A_HOME_MOVES_FOR {
            for dx in -reach..=reach {
                for dy in -reach..=reach {
                    if dx.abs().max(dy.abs()) != reach {
                        continue;
                    }
                    let place = (at.0 + dx, at.1 + dy);
                    if fit(place) {
                        return Some(place);
                    }
                }
            }
        }
        None
    }

    /// Where a household that settles now would put its home: where it
    /// works, if it has worked fields enough to say, or else where it lives
    /// (#469).
    pub(in crate::analytics) fn where_this_household_would_settle(&self, agent: &crate::agents::Agent) -> (i32, i32) {
        self.where_this_household_works(agent)
            .unwrap_or_else(|| Self::where_this_one_lives(agent))
    }

    /// A household settles to farm (#468, #469). On free land, it moves there:
    /// the couple and their children not yet grown, and the time they spent
    /// on the fields they left is no longer what places their home.
    pub(in crate::analytics) fn a_farmstead_is_founded(&mut self, who: uuid::Uuid, at: (i32, i32), on_free_land: bool) {
        let Some(index) = self.population.agents.iter().position(|agent| agent.id == who && agent.state.is_alive) else {
            return;
        };
        let now = self.current_turn;
        if on_free_land {
            let (from, others) = self.where_a_household_leaves_from(&self.population.agents[index]);
            self.world.crops_left_by_moves += self.crops_a_move_would_leave(from, at, &others);
        }
        match self.our_own_farmstead(&self.population.agents[index]) {
            Some(_) if !on_free_land => return,
            Some(farmstead) => {
                self.world.farmsteads[farmstead].at = crate::world::Position::new(at.0, at.1);
                self.world.farmsteads_moved += 1;
            }
            None => {
                self.world.farmsteads.push(crate::world::Farmstead {
                    at: crate::world::Position::new(at.0, at.1),
                    since: now,
                    whose: who,
                });
                self.world.farmsteads_founded += 1;
            }
        }
        if !on_free_land {
            return;
        }
        self.world.farmsteads_on_free_land += 1;
        let partner = self.population.agents[index].my_partner();
        for agent in self.population.agents.iter_mut().filter(|agent| agent.state.is_alive) {
            let ours = agent.id == who || Some(agent.id) == partner;
            let a_child_of_ours = !agent.state.life_stage.can_reproduce()
                && agent.parent_ids.iter().any(|parent| *parent == who || Some(*parent) == partner);
            if ours || a_child_of_ours {
                agent.hearth = Some(at);
                agent.hearth_moved_at = now;
            }
            if ours {
                agent.time_on_fields.clear();
            }
        }
    }

    /// The farmsteads are kept, once a day (#469). One whose holder has died
    /// passes to their partner, or else to their eldest grown child; one
    /// with nobody to pass to, or whose holder has gone to live out of reach
    /// of it, is given up. And a home goes where the household works: until
    /// it has a house there, to the fields it works most; with one, only
    /// once those fields are more than a walk from it. Either way not if it
    /// would leave field crops with nobody to bring them in (#471).
    pub(in crate::analytics) fn the_farmsteads_are_kept(&mut self) {
        let walk = Self::FIELD_WALK_RADIUS as i32;
        let farmsteads = std::mem::take(&mut self.world.farmsteads);
        let where_they_were: Vec<(i32, i32)> = farmsteads.iter().map(|farmstead| (farmstead.at.x, farmstead.at.y)).collect();
        let mut kept: Vec<crate::world::Farmstead> = Vec::with_capacity(farmsteads.len());
        for (number, mut farmstead) in farmsteads.into_iter().enumerate() {
            let alive = |id: uuid::Uuid| self.population.agents.iter().position(|agent| agent.id == id && agent.state.is_alive);
            let holder = alive(farmstead.whose).or_else(|| {
                let partner = self
                    .population
                    .agents
                    .iter()
                    .position(|agent| agent.state.is_alive && agent.are_we_a_pair(farmstead.whose));
                partner.or_else(|| {
                    self.population
                        .agents
                        .iter()
                        .enumerate()
                        .filter(|(_, agent)| {
                            agent.state.is_alive
                                && agent.state.life_stage.can_reproduce()
                                && agent.parent_ids.contains(&farmstead.whose)
                        })
                        .max_by_key(|(_, agent)| (agent.state.years_old(), std::cmp::Reverse(agent.id)))
                        .map(|(index, _)| index)
                })
            });
            let Some(holder) = holder else {
                self.world.farmsteads_given_up += 1;
                continue;
            };
            let agent = &self.population.agents[holder];
            farmstead.whose = agent.id;

            let at = (farmstead.at.x, farmstead.at.y);
            if !Self::within(Self::where_this_one_lives(agent), at, Self::THE_REACH_OF_A_CAMP) {
                self.world.farmsteads_given_up += 1;
                continue;
            }

            if let Some(works) = self.where_this_household_works(agent) {
                if !Self::within(works, at, Self::A_HOME_MOVES_FOR) {
                    let moves = match self.a_house_of_ours_by(agent, at) {
                        Some(house) => !Self::within(works, house, walk),
                        None => true,
                    };
                    if moves {
                        // The farmsteads still about: those kept today, and
                        // those not yet come to
                        let others: Vec<(i32, i32)> = kept
                            .iter()
                            .map(|other| (other.at.x, other.at.y))
                            .chain(where_they_were[number + 1..].iter().copied())
                            .collect();
                        let left = self.crops_a_move_would_leave(at, works, &others);
                        if Self::would_this_one_leave_these_crops(agent, left) {
                            farmstead.at = crate::world::Position::new(works.0, works.1);
                            self.world.farmsteads_moved += 1;
                            self.world.crops_left_by_moves += left;
                        } else {
                            self.world.farmstead_moves_held_for_crops += 1;
                        }
                    }
                }
            }
            kept.push(farmstead);
        }
        self.world.farmsteads = kept;
    }

    /// A house of this household's, finished or going up, within a walk of
    /// a place (#469).
    pub(in crate::analytics) fn a_house_of_ours_by(&self, agent: &crate::agents::Agent, at: (i32, i32)) -> Option<(i32, i32)> {
        let walk = Self::FIELD_WALK_RADIUS as i32;
        self.world
            .buildings
            .iter()
            .filter(|roof| roof.building_type == crate::world::BuildingType::SmallHouse)
            .filter(|roof| Self::is_this_roof_ours(agent, roof.belongs()))
            .map(|roof| (roof.position.x, roof.position.y))
            .filter(|house| Self::within(*house, at, walk))
            .min_by_key(|house| ((house.0 - at.0).abs().max((house.1 - at.1).abs()), *house))
    }

    /// Where somebody of a farmstead sleeps (#469): under a finished roof of
    /// their household's within a walk of it, or failing that any roof
    /// within a walk, or at the farmstead itself.
    pub(in crate::analytics) fn where_a_farmstead_sleeps(&self, agent: &crate::agents::Agent, at: (i32, i32)) -> (i32, i32) {
        let walk = Self::FIELD_WALK_RADIUS as i32;
        let ours = self
            .world
            .buildings
            .iter()
            .filter(|roof| roof.is_a_roof() && roof.is_completed() && !roof.building_type.falls_apart())
            .filter(|roof| Self::is_this_roof_ours(agent, roof.belongs()))
            .map(|roof| (roof.position.x, roof.position.y))
            .filter(|roof| Self::within(*roof, at, walk))
            .min_by_key(|roof| ((roof.0 - at.0).abs().max((roof.1 - at.1).abs()), *roof));
        ours.or_else(|| self.a_roof_by(at, walk)).unwrap_or(at)
    }

    /// Whether a household's farmstead is hemmed in by other people's
    /// fields (#469): as many fields within a walk of it as a household
    /// wants, and fewer than half of them ones it works itself.
    pub(in crate::analytics) fn is_this_farmstead_hemmed_in(&self, agent: &crate::agents::Agent, at: (i32, i32)) -> bool {
        let walk = Self::FIELD_WALK_RADIUS as i32;
        let fields = self.fields_within((at.0, at.1, 0), Self::FIELD_WALK_RADIUS);
        if fields < Self::FIELDS_WANTED {
            return false;
        }
        let ours = self
            .the_fields_this_household_works(agent)
            .iter()
            .filter(|(field, minutes)| *minutes >= Self::FIELD_TIME_THAT_MAKES_A_FIELD_OURS && Self::within(*field, at, walk))
            .count();
        ours * 2 < fields
    }

    /// Whether this one's household would go out to free land to farm, and
    /// where (#469). A couple neither of whom holds a farmstead, where a
    /// parent of either farms, wants land of its own; so does a household
    /// whose farmstead is hemmed in by other people's fields. Only somebody
    /// grown, who knows how to break ground, whose camp's crops pay, and
    /// once a day at most: it is a search of the country about. And not if
    /// going would leave field crops with nobody to bring them in (#471).
    pub(in crate::analytics) fn free_land_this_household_would_go_to(&self, agent: &crate::agents::Agent) -> Option<(i32, i32)> {
        if !agent.state.life_stage.can_reproduce() || !agent.knows_how_to_do("TillSoil") {
            return None;
        }
        let wants_land = match self.our_own_farmstead(agent) {
            Some(index) => {
                let at = self.world.farmsteads[index].at;
                self.is_this_farmstead_hemmed_in(agent, (at.x, at.y))
            }
            None => {
                let partner = agent.my_partner();
                partner.is_some() && {
                    let theirs = partner
                        .and_then(|partner| self.population.agents.iter().find(|them| them.id == partner))
                        .map(|them| them.parent_ids.clone())
                        .unwrap_or_default();
                    self.world
                        .farmsteads
                        .iter()
                        .any(|farmstead| agent.parent_ids.contains(&farmstead.whose) || theirs.contains(&farmstead.whose))
                }
            }
        };
        if !wants_land {
            return None;
        }
        {
            let day = crate::environment::seasons::TICKS_PER_DAY;
            let mut looked = self.looked_for_land.borrow_mut();
            if looked.get(&agent.id).is_some_and(|at| self.current_turn.saturating_sub(*at) < day) {
                return None;
            }
            looked.insert(agent.id, self.current_turn);
        }
        if !self.do_the_camps_crops_pay(agent) {
            return None;
        }
        let place = self.free_land_from(Self::where_this_one_lives(agent))?;
        let (from, others) = self.where_a_household_leaves_from(agent);
        if !Self::would_this_one_leave_these_crops(agent, self.crops_a_move_would_leave(from, place, &others)) {
            self.free_land_held_for_crops.set(self.free_land_held_for_crops.get() + 1);
            return None;
        }
        Some(place)
    }

    /// The best free land within reach of a place (#469): ground a plough
    /// will take, with no other farmstead within a walk of it and fewer than
    /// half the fields a household wants already broken there. The better
    /// the ground the better, and the nearer the better.
    pub(in crate::analytics) fn free_land_from(&self, from: (i32, i32)) -> Option<(i32, i32)> {
        let walk = Self::FIELD_WALK_RADIUS as i32;
        let reach = Self::HOW_FAR_TO_LOOK_FOR_FREE_LAND;
        let mut best: Option<(f32, (i32, i32))> = None;
        for dx in (-reach..=reach).step_by(Self::FREE_LAND_LOOKED_AT_EVERY) {
            for dy in (-reach..=reach).step_by(Self::FREE_LAND_LOOKED_AT_EVERY) {
                let Some(place) = self.a_place_to_live_by((from.0 + dx, from.1 + dy)) else {
                    continue;
                };
                if self.world.farmsteads.iter().any(|farmstead| Self::within((farmstead.at.x, farmstead.at.y), place, walk)) {
                    continue;
                }
                if self.fields_within((place.0, place.1, 0), Self::FIELD_WALK_RADIUS) * 2 >= Self::FIELDS_WANTED {
                    continue;
                }
                let worth = self.what_this_ground_is_worth_to_a_farmer(place);
                if worth <= 0.0 {
                    continue;
                }
                let far = (place.0 - from.0).abs().max((place.1 - from.1).abs()) as f32;
                let score = worth / (1.0 + far / reach as f32);
                if best.is_none_or(|(was, at)| score > was || (score == was && place < at)) {
                    best = Some((score, place));
                }
            }
        }
        best.map(|(_, place)| place)
    }

    /// Whether an action is work on a field, counted to it (#469).
    pub(in crate::analytics) fn is_this_field_work(action: &Action) -> bool {
        matches!(
            action,
            Action::TillSoil
                | Action::TendField
                | Action::SpreadMuck
                | Action::HedgeAField
                | Action::DigDitch
                | Action::ScatterSeed
                | Action::PlantCutting
                | Action::Gather { .. }
        )
    }

    /// The farmsteads, a day's worth at a time (#469).
    pub(in crate::analytics) fn time_to_keep_the_farmsteads(&self) -> bool {
        self.current_turn % crate::environment::seasons::ONCE_A_DAY == 0
    }
}
