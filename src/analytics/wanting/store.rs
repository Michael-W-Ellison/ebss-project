// src/analytics/wanting/store.rs
//! Putting by, and taking out again.
//!
//! Whether a load is worth carrying home, whether the store still wants
//! filling, and whether this ground will take a pit.
//!
//! Part of the decision layer - see [`super`]. Nothing here does anything: it
//! answers what would be worth doing, and hands that answer back up the ladder.

use super::super::Simulation;
use crate::environment::Action;

impl Simulation {
    /// Whether what this agent is carrying is a harvest rather than supper.
    ///
    /// True only in autumn, only when there is somewhere within reach to put
    /// it, only while the load is still short of a proper one, and only for
    /// somebody who is not in real trouble. A man who will be dead by morning
    /// eats what is in his hand and the store can wait - that is the same
    /// line `would_i_take_it` uses, and for the same reason.
    pub(in crate::analytics) fn is_this_lot_for_the_store(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> bool {
        use crate::world::Position;

        if !matches!(
            self.world.climate.current_season(),
            crate::environment::seasons::Season::Fall
        ) {
            return false;
        }

        if agent.state.is_starving() || agent.nutrition.is_starving() {
            return false;
        }

        // And a man who is properly hungry eats what is in his hand.
        //
        // The first cut used the desperation line - the same 0.85 that decides
        // whether somebody will rob a neighbour - and that is far too late.
        // It had agents carrying food past their own mouths until they were
        // nearly done for, and burials went from 13.8 a world to 17.9 for it.
        // Being a bit peckish is the price of eating in February. Being
        // hungry is not.
        if Self::how_hungry_is_this_one(agent) > Self::WHAT_HUNGER_STOPS_A_HARVEST {
            return false;
        }

        // Once the load is big enough it stops being worth adding to and
        // starts being worth carrying home
        if Self::how_much_food_is_in_the_pack(agent) >= Self::WHAT_A_HARVEST_TRIP_IS {
            return false;
        }

        let here = Position::new(agent_position.0, agent_position.1);

        // And a store that already holds a lean season's eating does not want
        // any more put in it
        if !self.does_the_store_still_want_filling_to(agent, here) {
            return false;
        }

        self.world
            .nearest_pit_with_room(here, Self::WORTH_WALKING_TO_THE_STORE)
            .is_some()
    }

    /// How many days running the hedgerows give nothing at all.
    ///
    /// Read off the bearing year rather than named, so that retuning the year
    /// retunes the store with it: this is the longest run of days on which not
    /// one growing thing a person can eat is carrying anything. Fish and meat
    /// are left out on purpose - they never stop, and sizing a winter store on
    /// the assumption that everybody will be fishing is the optimism that
    /// produced the number this replaces. As the year stands it is the
    /// seventy-five days from the last root out of the cold ground to the
    /// first leaf.
    pub(in crate::analytics) fn how_long_the_hedgerows_give_nothing() -> u32 {
        crate::agents::provision::how_long_the_land_gives_nothing()
    }

    /// Whether anything a person can eat is growing anywhere on this day.
    ///
    /// The hedgerows only. Fish and meat never stop, and a store sized or
    /// opened on the assumption that everybody will be fishing is the optimism
    /// this whole entry is about - `Fish` is refused ninety-three times in a
    /// hundred.
    pub(in crate::analytics) fn are_the_hedgerows_bearing_on(day_of_year: u32) -> bool {
        Self::edible_resources()
            .into_iter()
            .map(|(what, _)| what)
            .filter(|what| what.is_it_grown())
            .any(|what| what.is_it_bearing(day_of_year))
    }

    /// The same question about today.
    pub(in crate::analytics) fn are_the_hedgerows_bearing(&self) -> bool {
        Self::are_the_hedgerows_bearing_on(self.world.climate.calendar.day_of_year)
    }

    /// How much one mouth wants put by to see it through the lean season.
    ///
    /// The store exists to cover the stretch the hedgerows give nothing. Past
    /// that it is not a store, it is a hole that food is lost in: measured at
    /// thirty-two worlds, a settlement once kept **479 units** in the ground
    /// and **rotted 520 more**, and what was in there was almost all dried
    /// food in lined pits - the very best the model can do. It was not the
    /// wrong food. It was four years of it.
    ///
    /// That entry is why this was a small number, and the small number was
    /// then sized off "a person gets through about a hundred units in ten
    /// thousand turns" - a figure from the body this model had before the
    /// starvation clock was corrected, and out by something over two orders of
    /// magnitude against the body it has now. It came to **seven items a mouth
    /// for a winter**, which is half a day's food. Twelve people wanted
    /// eighty-four items put by, a settlement reached that in its first
    /// autumn, and every branch behind this gate - burying, walking to a pit,
    /// digging another, and going out to gather for the store at all - shut
    /// down for the rest of the year. Measured over sixteen worlds: the pits
    /// never held more than **fourteen items** at any point in a year, and
    /// **7,794 items were dropped back on the bush for want of room in a
    /// pack**, against 1,472 that were carried home. Five thrown away for
    /// every one kept.
    ///
    /// Derived now, from the two things it is actually about: what a body eats
    /// in a day, and how many days the land gives it nothing.
    /// Asked of a grown mouth. The breeding gate asks the same question about
    /// a newborn, so the arithmetic lives in `provision` and both come here
    /// for it - two spellings of one sum gave 864 and 865 for the same thing.
    pub(in crate::analytics) fn what_one_mouth_wants_put_by() -> u32 {
        crate::agents::provision::what_one_mouth_this_age_wants_put_by(
            crate::agents::agent::Agent::WHAT_AGE_A_PERSON_IS_UNLESS_TOLD,
        )
    }

    /// What a settlement fills its store to, for each mouth about it.
    ///
    /// One mouth's winter was the whole of it, and that leaves nothing over
    /// for the child anybody needs to provide for: the breeding gate asks for a
    /// parent's winter and a newborn's put by, `(1 + a newborn's share)` of
    /// what this was sized at. A settlement that did everything asked of it
    /// filled its pits to one winter a head, stopped, and could never breed
    /// at all - whoever wanted a child had to be hoarding privately on top.
    /// See ISSUES_FOUND #254.
    ///
    /// So the store is filled to a winter a head and a child's winter on top,
    /// and a quarter again, because it is counted in items and an item of
    /// spring leaf is a quarter of an item of anything else, and because what
    /// is buried is not all still food by February.
    pub(in crate::analytics) fn what_a_store_is_filled_to_a_mouth() -> u32 {
        let a_winter = Self::what_one_mouth_wants_put_by() as f32;
        let and_a_child = 1.0 + crate::agents::agent::what_a_body_this_age_eats(0);
        (a_winter * and_a_child * Self::WHAT_A_STORE_LOSES_BY_FEBRUARY).ceil() as u32
    }

    /// The margin a store is filled with, over what it is meant to feed.
    pub(in crate::analytics) const WHAT_A_STORE_LOSES_BY_FEBRUARY: f32 = 1.25;

    /// Whether burying this now would still be food when the land has nothing.
    ///
    /// Burying went ahead of every way of preserving a thing, on the reasoning
    /// that burying is one turn and preserving is several, and that is right
    /// about the cost and wrong about what is bought. **A settlement buried
    /// 512 units a year and ate four of them**: 98.4% rotted in the ground,
    /// and 86% of what went in went in raw. Raw greens keep six days in bare
    /// earth and twelve with a bowl over them; the land gives nothing for
    /// seventy-five days running. A hole full of leaf is a hole full of rot in
    /// a fortnight.
    ///
    /// So the question is not "is there a hole" but "will this still be food
    /// when it is wanted", and where the answer is no there are several turns
    /// spare to make it yes - which is what the drying and salting branches
    /// below are for. See ISSUES_FOUND.md #124.
    /// A pit with room to carry something spare to, if walking would help.
    ///
    /// **Not the one underfoot, and not past one with room in it.** This
    /// asked for the nearest pit with room, which for somebody standing on
    /// one is that pit, and the branch above has already declined to bury
    /// the thing in it because it would not keep the winter there. So the
    /// answer was a walk to the cell they stood on, and they took it, turn
    /// after turn, for as long as putting by was the loudest thing they
    /// wanted. Over a year of seed 1 that was **10,081 of 24,499 walks**, all
    /// of them out of Preparedness, and through a winter it was what a
    /// parent at a tenth of their reserve did beside a pit of legumes (#301).
    /// A hole with room here and a thing not worth burying in it is a thing
    /// not worth burying, and another hole further off will not change that.
    pub(in crate::analytics) fn a_pit_worth_the_walk(
        &self,
        here: crate::world::Position,
    ) -> Option<crate::world::Position> {
        if self.world.pit_at(here).is_some_and(|pit| pit.has_room()) {
            return None;
        }
        self.world
            .nearest_pit_with_room(here, Self::WORTH_WALKING_TO_THE_STORE)
            .filter(|(_, paces)| *paces > 0)
            .map(|(pit, _)| pit.where_it_is)
    }

    pub(in crate::analytics) fn is_it_worth_burying(
        &self,
        agent: &crate::agents::Agent,
        what: &str,
        here: crate::world::Position,
    ) -> bool {
        let Some(pit) = self.world.pit_at(here) else {
            return false;
        };

        let Some(item) = agent.inventory.get_item(what) else {
            return false;
        };

        match pit.how_long_this_would_keep(item, self.current_turn) {
            // No clock on it: it keeps as long as anybody needs it to.
            None => true,
            Some(days) => days >= Self::how_long_the_hedgerows_give_nothing() as f32,
        }
    }

    /// Whether the larder round here still wants filling.
    ///
    /// Not "is there room in the hole" - a hole takes three hundred and a
    /// whole settlement eats about a hundred in a winter, so room was never
    /// once the binding question and a people went on burying until the
    /// ground was full of food nobody would live long enough to eat.
    ///
    /// What is asked instead is whether there is already a lean season's
    /// eating in the ground for the people about, which is a thing somebody
    /// standing in their own camp can see.
    pub(in crate::analytics) fn does_the_store_still_want_filling_to(
        &self,
        agent: &crate::agents::Agent,
        here: crate::world::Position,
    ) -> bool {
        let mouths = self.how_many_mouths_about(here).max(1);
        self.what_i_reckon_is_put_by(agent, here) < mouths * Self::what_a_store_is_filled_to_a_mouth()
    }

    /// What this one reckons is in the ground near here (#408). Somebody who
    /// keeps a tally reads it off the tally, and it is what is there; anybody
    /// else goes by what they last saw in the pits they know of, which is
    /// what was there then, before the vermin and the rot and everybody
    /// else's suppers, and nothing at all of a pit they never saw.
    pub(in crate::analytics) fn what_i_reckon_is_put_by(
        &self,
        agent: &crate::agents::Agent,
        here: crate::world::Position,
    ) -> u32 {
        use crate::core::memory::SpatialMemoryType;

        if Self::would_keep_a_tally(agent) {
            self.stores_reckoned_by_tally.set(self.stores_reckoned_by_tally.get() + 1);
            return self.world.how_much_is_in_the_ground_near(here, Self::WORTH_WALKING_TO_THE_STORE);
        }
        agent
            .memory
            .recall_locations(SpatialMemoryType::Storage)
            .into_iter()
            .filter(|pit| {
                here.distance_to(&crate::world::Position::new(pit.position.0, pit.position.1))
                    <= Self::WORTH_WALKING_TO_THE_STORE
            })
            .map(|pit| pit.value.max(0.0) as u32)
            .sum()
    }

    /// Whether this one keeps the tally, knowing how: anybody but the lazy,
    /// who cannot be bothered to cut a notch for every basket (#408).
    pub(in crate::analytics) fn would_keep_a_tally(agent: &crate::agents::Agent) -> bool {
        agent.knows_the_way("tally") && !agent.traits.has(crate::core::traits::Trait::Lazy)
    }

    /// Whether there is a lean season's eating in the ground near here, by
    /// what is there: what a tally says. The tests ask it of the ground; the
    /// people ask `does_the_store_still_want_filling_to` of their reckoning.
    #[cfg(test)]
    pub(in crate::analytics) fn does_the_store_still_want_filling(&self, here: crate::world::Position) -> bool {
        let mouths = self.how_many_mouths_about(here).max(1);
        let put_by = self
            .world
            .how_much_is_in_the_ground_near(here, Self::WORTH_WALKING_TO_THE_STORE);

        put_by < mouths * Self::what_a_store_is_filled_to_a_mouth()
    }

    /// How much more this settlement's pits could take, within reach.
    ///
    /// The other half of "is there enough store": what is in the ground says
    /// how far along the settlement is, and this says how much further the
    /// holes it has already dug will carry it.
    pub(in crate::analytics) fn how_much_room_is_left_near(
        &self,
        here: crate::world::Position,
    ) -> u32 {
        self.world
            .pits
            .iter()
            .filter(|pit| here.distance_to(&pit.where_it_is) <= Self::WORTH_WALKING_TO_THE_STORE)
            .map(|pit| {
                pit.how_much_room_is_left()
            })
            .sum()
    }

    /// Whether there is a hole underfoot that is not worth adding to.
    ///
    /// Two paces, the same spacing roofs keep. A settlement that digs a second
    /// pit beside a half-empty first one has spent a morning for nothing, and
    /// without this the branch above would dig one every turn for ever.
    pub(in crate::analytics) fn is_there_a_hole_going_spare(
        &self,
        here: crate::world::Position,
    ) -> bool {
        self.world.pits.iter().any(|pit| {
            here.distance_to(&pit.where_it_is) <= Self::HOW_CLOSE_TWO_HOLES_GET && pit.has_room()
        })
    }

    /// How near one hole goes to another.
    pub(in crate::analytics) const HOW_CLOSE_TWO_HOLES_GET: u32 = 2;

    /// Whether this body is living on itself rather than on its food.
    ///
    /// A quarter of the reserve. `is_starving` is three days into it, which is
    /// far too late to be the line at which a man goes to the larder rather
    /// than to the roof: measured, only 30.6% of the turns taken by a body
    /// under a quarter of its reserve were `is_starving`, so a rule written on
    /// that line leaves the other seven turns in ten to whatever else is
    /// pressing.
    ///
    /// A quarter is the same line every measurement in ISSUES #173 through
    /// #178 is drawn at, which is the point of naming it here: one line, read
    /// by the decision and by the instrument that judges it.
    ///
    /// **Of its own reserve, and this asked against a grown man's.** An
    /// infant's reserve capacity is a fifth of an adult's, so a completely
    /// full infant - reserve at capacity, nothing drawn on at all - came out
    /// at 0.20 and read as living on itself. Every infant in the model, every
    /// turn of its infancy, for ever. Probed on a settlement's last winter:
    /// `what_this_body_has_spare` **1.00**, `days_into_the_reserve` **0.0**,
    /// and this returning true. That matters because the branch it guards
    /// sits above every drive there is.
    ///
    /// `what_this_body_has_spare` is the answer the physiology already gives,
    /// and its own note says why: "a child with a full small reserve is as
    /// well-found as its father with a full large one". The same file has
    /// `room_for_another_mouthful` asked of this body's stomach rather than a
    /// grown one's, and `how_fast_this_body_burns` scaled by this body's
    /// capacity, for the same reason. This was the one that was not.
    /// See ISSUES_FOUND #228.
    pub(in crate::analytics) fn is_the_body_eating_itself(agent: &crate::agents::Agent) -> bool {
        agent.state.physiology.what_this_body_has_spare()
            < Self::WHAT_IS_LEFT_WHEN_A_BODY_IS_LIVING_ON_ITSELF
    }

    /// Whether this one has a small child of their own, fed through their
    /// body, getting less than a whole share of it.
    pub(in crate::analytics) fn a_child_of_mine_is_going_short(&self, agent: &crate::agents::Agent) -> bool {
        let belly = agent.state.physiology.what_this_body_has_spare();
        if Self::what_share_a_small_child_gets(belly) >= 1.0 {
            return false;
        }

        self.population.agents.iter().any(|child| {
            child.state.is_alive
                && child.parent_ids.contains(&agent.id)
                && child.state.years_old() <= Self::FED_WITHOUT_ASKING_UNTIL
        })
    }

    /// The share of a reserve below which a body is spending itself.
    pub(in crate::analytics) const WHAT_IS_LEFT_WHEN_A_BODY_IS_LIVING_ON_ITSELF: f32 = 0.25;

    /// How many living people this store has to see through the winter.
    pub(in crate::analytics) fn how_many_mouths_about(&self, here: crate::world::Position) -> u32 {
        self.population
            .agents
            .iter()
            .filter(|other| other.state.is_alive)
            .filter(|other| {
                let there =
                    crate::world::Position::new(other.state.position.0, other.state.position.1);
                here.distance_to(&there) <= Self::WORTH_WALKING_TO_THE_STORE
            })
            .count() as u32
    }

    /// How much food a person will get through before it goes off on them.
    ///
    /// Not how much they can carry — that is a question about weight and it is
    /// the wrong one. A load of berries a fortnight's eating deep is not a
    /// fortnight's eating, it is a few days' eating and a fortnight's rot.
    ///
    /// Sized well above what anybody needs for a day and well below what a
    /// pack holds, so it bites on somebody standing at a full river and not on
    /// somebody with supper about them.
    /// Three days, and it was **eight items** - two thirds of a day, which is
    /// not "well above what anybody needs for a day", it is under it. The
    /// number was right for the body this model had before the starvation
    /// clock was corrected, and has since been an anti-hoarding cap that fires
    /// on a man with supper in his bag.
    ///
    /// Built off the store gate rather than beside it, so that the ordering
    /// the two have to keep - somebody who would not open the store must not
    /// also be barred from foraging - holds by construction rather than being
    /// a relation between two picked numbers that has to be tested for. It was
    /// tested for, and that test is what caught this.
    pub(in crate::analytics) fn what_a_person_gets_through() -> u32 {
        Self::enough_not_to_open_the_store()
            + crate::agents::provision::WHAT_A_BODY_EATS_IN_A_DAY.ceil() as u32
    }

    /// Whether there is already more food about this person than they will eat
    /// before it spoils.
    ///
    /// The demand half of ISSUES_FOUND #43. That entry stopped a settlement
    /// burying four years of food into a hole by asking what the camp would
    /// eat before winter; nothing asked the same question of a pack. Putting
    /// the world's resources back to what the config actually specified then
    /// cost **eight points of efficiency** — doubling what there is to gather
    /// does not double what anybody eats, it doubles what rots in a pack and
    /// on the grass. See ISSUES_FOUND #49 and #57.
    ///
    /// It counts food rather than meals on purpose. A pack of whole fish
    /// nobody has taken a knife to is the single largest thing that rots on
    /// anybody in this model — 1,398 units in a world against 2,250 of
    /// everything foraged put together — and it is food by weight, by bulk and
    /// by the smell it gives off. What it is not is supper, and going back to
    /// the river for more of it is the mistake this stops.
    pub(in crate::analytics) fn more_food_than_he_will_get_through(agent: &crate::agents::Agent) -> bool {
        agent.how_much_good_food_i_have() >= Self::what_a_person_gets_through()
    }

    /// Whether this agent is carrying a load worth taking to the store.
    pub(in crate::analytics) fn is_the_load_worth_carrying_home(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<Action> {
        use crate::world::Position;

        if !matches!(
            self.world.climate.current_season(),
            crate::environment::seasons::Season::Fall | crate::environment::seasons::Season::Summer
        ) {
            return None;
        }

        if agent.state.is_starving() || agent.nutrition.is_starving() {
            return None;
        }

        // A hungry man eats the load rather than carrying it home
        if Self::how_hungry_is_this_one(agent) > Self::WHAT_HUNGER_STOPS_A_HARVEST {
            return None;
        }

        if Self::how_much_food_is_in_the_pack(agent) < Self::WHAT_A_HARVEST_TRIP_IS {
            return None;
        }

        let here = Position::new(agent_position.0, agent_position.1);

        if !self.does_the_store_still_want_filling_to(agent, here) {
            return None;
        }

        let (pit, paces) = self
            .world
            .nearest_pit_with_room(here, Self::WORTH_WALKING_TO_THE_STORE)?;

        if paces > 0 {
            return Some(Action::Move {
                target: (pit.where_it_is.x, pit.where_it_is.y, agent_position.2),
            });
        }

        // Standing on it. Dry it first if it is worth drying, because a hole
        // makes a thing keep four times as long and drying makes it keep
        // twenty.
        let what = agent.what_food_i_can_spare().map(|(what, _)| what)?;

        if agent.is_it_worth_drying(&what) {
            return Some(Action::Dry { what });
        }

        // And a load that will not keep and cannot be dried is not a load for
        // the store. Better in a pack, where it will at least be eaten.
        if !self.is_it_worth_burying(agent, &what, here) {
            return None;
        }

        Some(Action::Cover { what })
    }

    /// Digging a store, filling it, or going out for something to fill it
    /// with.
    ///
    /// Three steps and the drive picks whichever it is up to. A person with
    /// more food than they can eat and a pit to hand buries it; a person with
    /// more food than they can eat and no pit digs one; a person with a pit
    /// that has room and nothing to put in it goes and gets something. That
    /// last is the one that matters, and it is the only reason anybody in this
    /// model ever gathers food they are not about to eat.
    pub(in crate::analytics) fn putting_food_by(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<Action> {
        use crate::world::Position;

        let here = Position::new(agent_position.0, agent_position.1);

        // Work taken on for somebody else's store comes before one's own, and
        // before cutting anything down: what was promised is joints (#374).
        if let Some(carrying) = self.the_carrying_i_took_on(agent, agent_position) {
            return Some(carrying);
        }

        let spare = agent.what_food_i_can_spare();

        // Cut it down small before you do anything else with it.
        //
        // This is the difference between a joint and a strip and it is the
        // only reason anybody would bother: a joint takes most of a week in
        // the sun and a strip is dry in two days. Somebody putting food by
        // for a winter has the time and a reason to spend it, where somebody
        // who is simply hungry does not - which is why this sits here and not
        // in `food_action`.
        //
        // The first cut of the portioning work left this out and made strips
        // a second step off a joint with nobody to take it, so a settlement
        // cut three hundred carcasses up a world and made almost no strips at
        // all - the preservation chain built the batch before had quietly
        // lost its way in.
        if let Some((verb, to)) = agent.what_i_would_cut_down_for_keeping() {
            return Some(Action::Work { verb, to });
        }

        // If there is a hole right here with room in it, use it.
        //
        // This goes first, ahead of every way of preserving a thing, and the
        // ordering is the whole lesson of this batch. Burying is one turn and
        // it is what actually gets food through to February. Preserving is
        // several turns and only pays if the food is somewhere it will keep.
        // With the preservation branches in front, a settlement spent some
        // two thousand turns a world cutting, boiling, salting and drying,
        // and put a third as much in the ground as it had before any of it
        // existed - all the machinery working, and the settlement worse off.
        if let Some((what, _)) = spare.clone() {
            if self.world.pit_at(here).is_some_and(|pit| pit.has_room())
                && self.is_it_worth_burying(agent, &what, here)
            {
                return Some(Action::Cover { what });
            }
        }

        // Meat lying in the wood that nobody has to kill.
        //
        // "Why are few agents going for free meat? It increases future
        // survival odds at almost no cost or risk. Preparation should drive
        // the utilization of free meat for at least some agents." A kill
        // somebody else made, or told of, was reached only by hunger - and
        // weighed as one meal against a berry bush - so a fed man who had
        // heard of a deer lying a short walk off did nothing about it and the
        // deer went to the crows on the fifth day. Fetched now and dried or
        // buried, it is a week of winter eating.
        //
        // In any season, not only the autumn: a kill does not wait for the
        // year to turn. Above salting and drying, because what is in the pack
        // keeps a day and the carcass does not.
        if let Some(fetch) = self.a_kill_worth_fetching(agent, agent_position) {
            return Some(fetch);
        }

        // Salt it, if there is salt for it.
        //
        // Salting is the third way of keeping a thing and the only one that
        // needs neither a week of sun nor a fire kept going - which makes it
        // the answer in a wet autumn, when the drying branch below simply
        // never comes good. It sits above drying because salt in the pack is
        // salt already paid for: leaving it there while food turns is waste.
        //
        // Put down in brine, by somebody who knows to and has the water for
        // it: the same salt, keeping better than rubbed in (#348).
        if agent.how_many_i_have("salt") >= Self::WHAT_IT_TAKES_TO_SALT_A_LOT {
            if let Some((what, _)) = agent.what_i_could_salt() {
                if agent.knows_how_to_do("Brine")
                    && agent.how_much_water_i_carry() >= Self::WHAT_A_BRINE_TAKES
                {
                    return Some(Action::Brine { what });
                }
                return Some(Action::Salt { what });
            }
        }

        // And go and make some, if there is a sea to make it out of and a
        // fire to make it over. Only in autumn and only with food worth
        // keeping: boiling the sea in June is a way of spending a day.
        //
        // And only when the sky will not do it for nothing. Drying costs a
        // turn and a fortnight of weather; boiling costs a turn, a fire and
        // the wood to keep it going. Nobody boils the sea on a clear day in
        // October - the first cut left this out and a settlement boiled the
        // sea three hundred and eighty times a world.
        if agent.how_many_i_have("salt") < Self::WHAT_IT_TAKES_TO_SALT_A_LOT
            && spare.is_some()
            && !self.is_the_sky_clear()
            && matches!(
                self.world.climate.current_season(),
                crate::environment::seasons::Season::Fall
            )
            && self.salt_water_within_reach(agent_position).is_some()
            && Self::something_to_boil_it_in(agent).is_some()
            && self
                .nearest_fire_from(agent_position, Self::WITHIN_REACH_OF_THE_HEARTH, true)
                .is_some()
        {
            return Some(Action::Boil);
        }

        // Dry it before you bury it. A hole in the ground makes a thing keep
        // four times as long; drying makes it keep twenty. Doing both is what
        // a store is actually for, and doing neither is why nothing anybody
        // put by ever lasted the winter.
        //
        // Asked of everything in the pack rather than of the one biggest
        // stack. The first cut of this used `what_food_i_can_spare`, which
        // picks by size, and a settlement carries more whole fish than
        // anything else - so the drying branch spent its life being handed a
        // whole fish. That worked, and it should not have: laying a whole
        // fish in the sun turns it. Once whole flesh was correctly refused,
        // the branch went quiet altogether and the winter store fell by a
        // quarter, because a settlement's entire preservation output had been
        // built on drying fish that ought to have rotted.
        //
        // **Not in the rain** (#348). A wet autumn used to be no different
        // from a dry one, because laying food out worked in any weather.
        // Smoke is what does it in the wet, for whoever has found that out;
        // a rack keeps the worst of the wet off and dries it twice as fast.
        if let Some(taking_down) = self.what_has_dried_on_a_rack(agent_position) {
            return Some(taking_down);
        }
        if let Some((what, _)) = agent.what_i_could_dry() {
            if agent.knows_how_to_do("HangUp") && self.world.a_rack_within_reach(here).is_some() {
                return Some(Action::HangUp { what });
            }
            if !self.too_wet_to_dry_here(agent_position) {
                return Some(Action::Dry { what });
            }
            if agent.knows_how_to_do("Smoke")
                && self
                    .nearest_fire_from(agent_position, Self::WITHIN_REACH_OF_THE_HEARTH, true)
                    .is_some()
            {
                return Some(Action::Smoke { what });
            }
        }

        // And a rack at home, for whoever has thought of one and has the
        // poles and cord, if there is none within a walk of the store.
        if agent.knows_how_to_do("PutUpRack")
            && agent.how_many_i_have("wood") >= Self::WOOD_TO_A_RACK
            && agent.how_many_i_have("lashing") >= Self::LASHING_TO_A_RACK
            && !self
                .world
                .racks
                .iter()
                .any(|rack| (rack.x - here.x).abs().max((rack.y - here.y).abs()) <= Self::WORTH_WALKING_TO_THE_STORE as i32)
        {
            let home = Self::where_this_one_lives(agent);
            if (home.0 - here.x).abs().max((home.1 - here.y).abs()) <= Self::CLOSE_ENOUGH_TO_HOME_FOR_A_RACK {
                return Some(Action::PutUpRack);
            }
        }

        // The branch that used to sit here laid food on the ground so that
        // somebody might notice what the sun does to it, because nobody was
        // born knowing. Everybody is born knowing now - see
        // `Agent::what_anybody_is_born_knowing` - so the drying branch above
        // always catches it first and this could never fire again. A branch
        // that cannot fire is worse than no branch, so it is gone.

        // Something to bury, and somewhere to bury it - and a store that is
        // not already full of a winter nobody will get to
        if let Some((what, _)) = spare.clone().filter(|_| self.does_the_store_still_want_filling_to(agent, here))
        {
            if self.world.pit_at(here).is_some_and(|pit| pit.has_room())
                && self.is_it_worth_burying(agent, &what, here)
            {
                return Some(Action::Cover { what });
            }

            // A hole with room in it is not the same as enough hole for a
            // winter, and only the first of those was ever asked.
            //
            // Digging sat behind "is there any pit anywhere within reach with
            // any room in it", so a settlement with one pit a third full never
            // dug a second, however far short of the winter it was. What that
            // came to, measured at month nine over eight seeded world-years:
            // **6.5 pits a settlement, 78.8% of them full to the brim**, and a
            // larder capped at 1,950 items. `does_the_store_still_want_filling`
            // - three lines up, and read every time anybody decides to gather
            // for the store - correctly asks for a mouth's winter eating times
            // the mouths, which at eight mouths is about **7,200**. The
            // settlement knew what it needed and the digging decision never
            // asked. Every world empties between day 315 and day 350 with its
            // pits full.
            //
            // So: walk to a pit with room only while the ground round here
            // holds enough to be worth walking to. Past that the answer is
            // another hole.
            let enough_hole_for_the_winter = self
                .world
                .how_much_is_in_the_ground_near(here, Self::WORTH_WALKING_TO_THE_STORE)
                + self.how_much_room_is_left_near(here)
                >= self.how_many_mouths_about(here).max(1) * Self::what_a_store_is_filled_to_a_mouth();

            if enough_hole_for_the_winter {
                if let Some(pit) = self.a_pit_worth_the_walk(here) {
                    return Some(Action::Move {
                        target: (pit.x, pit.y, agent_position.2),
                    });
                }
            }

            // Dig - but only where a hole will go, and not on top of one that
            // is still half empty. The first cut asked for one wherever
            // somebody happened to be standing, and the executor refused most
            // of them: measured at 100 attempts a world for 1.7 pits, which is
            // ninety-eight turns spent trying to dig a hole in a lake.
            if !self.is_there_a_hole_going_spare(here) {
                if self.is_ground_a_pit_will_go_in(here) {
                    if let Some(dig) = self.a_dig_or_what_it_wants_first(agent) {
                        return Some(dig);
                    }
                }
                if self.a_cairn_would_go_here(agent, here) {
                    return Some(Action::Cache);
                }
                if let Some(ground) = self.ground_a_pit_will_go_in_near(here) {
                    return Some(Action::Move {
                        target: (ground.x, ground.y, agent_position.2),
                    });
                }
            }

            if let Some(pit) = self.a_pit_worth_the_walk(here) {
                return Some(Action::Move {
                    target: (pit.x, pit.y, agent_position.2),
                });
            }
        }

        // And when nothing above has answered - it will not dry, there is no
        // hole and none to dig - fetch salt where it lies: a salt flat, a seam
        // in the hills, within a forage (#352). Above drying and burying it
        // took the place of both wherever a flat lay near. There were four flats and two seams in a
        // world and nothing ever sent anybody to them, so salt was made by
        // boiling the sea or not at all - one boiling in forty worlds.
        if agent.how_many_i_have("salt") < Self::WHAT_IT_TAKES_TO_SALT_A_LOT && spare.is_some() {
            let salt_lies_here = self.nearest_resource_within(agent, agent_position, Self::FORAGE_RADIUS, |node| {
                node.resource_type == crate::world::ResourceType::Salt
            });
            if salt_lies_here.is_some() {
                return Some(Action::Gather { resource_type: "salt".to_string() });
            }
        }

        // A store with room in it, and nothing to fill it with. This is the
        // one that makes a settlement gather more than it eats - and it is
        // the one that has to be kept to its season.
        //
        // The first cut of this ran all year. A settlement dug and foraged
        // for a larder in the middle of summer with berries on every bush,
        // spent 351 trips a world on it, and came out ten people smaller for
        // the effort. Nobody puts food by in June. What a person does in
        // autumn, with the year turning and the harvest in, is exactly this.
        if !matches!(
            self.world.climate.current_season(),
            crate::environment::seasons::Season::Fall
        ) {
            return None;
        }

        if self
            .world
            .nearest_pit_with_room(here, Self::WORTH_WALKING_TO_THE_STORE)
            .is_some()
        {
            // A beast in sight worth more than the best patch is the better
            // load for the store; failing a patch worth the trip, the water
            // or the game seen lately (#370).
            if let Some(hunt) = self.a_hunt_that_beats_the_hedgerow(agent, agent_position) {
                return Some(hunt);
            }
            if self.the_best_food_anywhere_and_its_worth(agent, agent_position).is_some() {
                return Some(Action::Gather {
                    resource_type: "food".to_string(),
                });
            }
            if let Some(out) = self.going_out_for_food_to_put_by(agent, agent_position) {
                return Some(out);
            }
        }

        // No store anywhere, and the year turning. Dig one.
        //
        // This is what was missing, and it was a circle: digging a pit wanted
        // a surplus in hand, and gathering a surplus for the store wanted a
        // pit to put it in. Neither could happen first. So the moment the
        // land actually went bare in winter the larder stopped being used
        // altogether - burials fell from 10.8 a world to 1.8 exactly when a
        // store was worth most - because the only thing that had ever filled
        // it was food somebody happened to be carrying.
        //
        // Autumn with nowhere to put anything is reason enough to dig.
        if self.is_ground_a_pit_will_go_in(here) {
            if let Some(dig) = self.a_dig_or_what_it_wants_first(agent) {
                return Some(dig);
            }
        }
        if self.a_cairn_would_go_here(agent, here) {
            return Some(Action::Cache);
        }
        if let Some(ground) = self.ground_a_pit_will_go_in_near(here) {
            return Some(Action::Move {
                target: (ground.x, ground.y, agent_position.2),
            });
        }

        // And with nothing at all to put by, the trip is still worth making
        // pay. Both of these sit at the *bottom* of this branch on purpose.
        //
        // The first cut of them sat at the top, and it cost a settlement half
        // its winter store and tripled its refused turns: an agent that wanted
        // a bowl and had nothing to carve with returned a refused `Work` every
        // turn instead of burying, drying or storing anything at all. A branch
        // that can refuse must never stand in front of the branches that
        // cannot.
        //
        // Taking what can be carried while standing here anyway. "I am
        // going here or doing this action anyway - is there anything I can do
        // which decreases the time to satisfy a drive without detracting from
        // the current one?" The trip out is the expensive part and the load is
        // nearly free, so somebody standing on a salt flat takes what they can
        // carry rather than what they need today.
        if let Some(what) = self.what_i_should_take_while_i_am_here(agent, agent_position) {
            return Some(Action::Gather {
                resource_type: what,
            });
        }

        None
    }

    /// Going out for food to put by: a hunt or the water.
    ///
    /// "Preparedness should lead to hunting and fishing. These are methods of
    /// getting food." The Preparedness arm could bury, dry, salt, dig, walk a
    /// trapline and set traps in the water, and the only food it ever went
    /// out for was a gather for the store in autumn - so somebody short of a
    /// week's food in spring, with a river beside the camp and deer on the
    /// hill, was moved by Preparedness to nothing at all (#266, #370).
    ///
    /// A beast in sight first, because a carcass is the most food a turn
    /// buys, and then the water (`a_hunt_for_the_store` says what game). Any
    /// season the larder is short of the month, and in autumn whatever it is
    /// short of. Only with room in the pack to bring it home, because what
    /// comes home is what the drive is reckoned from: the catch in the pack
    /// and in the pit is what makes Preparedness fall again.
    ///
    /// The lessons still have their say - somebody whose record says the
    /// water never pays does not go to the water - and the hungry man's hunt
    /// and fishing stay where they were, under hunger.
    pub(in crate::analytics) fn going_out_for_food_to_put_by(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<Action> {
        use crate::agents::provision::HowLongTheFoodLasts;

        if agent.state.years_old() < crate::agents::Agent::OLD_ENOUGH_TO_KEEP_A_KIT {
            return None;
        }
        if !agent.could_i_take_another_handful(Self::WHAT_A_JOINT_WEIGHS) {
            return None;
        }

        let short_of_the_month = agent.state.what_the_larder_says.is_some_and(|larder| {
            matches!(
                larder.rung,
                HowLongTheFoodLasts::NotTheDay
                    | HowLongTheFoodLasts::NotTheWeek
                    | HowLongTheFoodLasts::NotTheMonth
            )
        });
        let autumn = matches!(
            self.world.climate.current_season(),
            crate::environment::seasons::Season::Fall
        );
        if !short_of_the_month && !autumn {
            return None;
        }

        if let Some(hunt) = self.a_hunt_for_the_store(agent, agent_position) {
            return Some(hunt);
        }
        self.going_fishing(agent, agent_position)
    }

    /// The health below which nobody goes hunting for the store: three
    /// quarters of a whole body.
    const FIT_TO_HUNT_FOR_THE_STORE: f32 = 75.0;

    /// A hunt for the store, which is a more careful thing than a hungry
    /// man's.
    ///
    /// Hunger takes what is there; putting by can wait for better odds.
    /// Wired to the hungry man's hunt it doubled the hunts and the deaths by
    /// blows rose from three to thirteen over forty settlements in two years
    /// (#370): goats turned on hunters a dozen times in a fortnight, health
    /// running down five a blow, and a long walk to where game was last seen
    /// put people among the beasts that strike. So:
    /// - nothing that comes after you - no boar, bear or mammoth;
    /// - nothing that fights back unless the body is three quarters whole;
    /// - only game in sight, not a walk to where it was lately seen.
    fn a_hunt_for_the_store(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<Action> {
        use crate::agents::practices::Undertaking;
        use crate::environment::AnimalBehavior;

        if !agent.lessons.worth_trying(Undertaking::Hunting) {
            return None;
        }
        let sight = Self::how_far_a_hunter_looks(agent) as i32;
        let (animal_id, at, _) = self.the_best_prey_to_eat(agent, agent_position, sight)?;
        let species = self
            .world
            .animals
            .get(&animal_id)
            .and_then(|animal| self.world.animals.get_species(&animal.species_id))?;
        if matches!(species.behavior, AnimalBehavior::Aggressive | AnimalBehavior::Territorial) {
            return None;
        }
        if Self::fights_back(species) && agent.state.health < Self::FIT_TO_HUNT_FOR_THE_STORE {
            return None;
        }
        if let Some(getting_one) = self.what_a_hunt_wants_first(agent) {
            return Some(getting_one);
        }
        let reach = (at.0 - agent_position.0).abs().max((at.1 - agent_position.1).abs());
        if reach <= Self::HUNT_REACH {
            return Some(Action::Hunt {
                animal_id,
                weapon: agent.equipment.get_weapon().map(|weapon| weapon.name.clone()),
            });
        }
        Some(Action::Move { target: (at.0, at.1, agent_position.2) })
    }

    /// A beast in sight that is worth more than the best patch of food this
    /// one knows of, in the coin `food_action` weighs them in (#330).
    fn a_hunt_that_beats_the_hedgerow(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<Action> {
        let sight = Self::how_far_a_hunter_looks(agent) as i32;
        let (_, _, hunt_worth) = self.the_best_prey_to_eat(agent, agent_position, sight)?;
        let beats = self
            .the_best_food_anywhere_and_its_worth(agent, agent_position)
            .is_none_or(|(_, patch_worth)| hunt_worth > patch_worth);
        beats.then(|| self.a_hunt_for_the_store(agent, agent_position)).flatten()
    }

    /// A kill this one knows of with meat still on it, worth going for and
    /// with room in the pack to bring some back: `Gather` it where it lies
    /// within reach, and walk to it where it does not.
    ///
    /// Priced the way a patch of food is priced (`what_this_patch_is_worth`),
    /// so that a deer across the valley does not beat a winter's work, and
    /// only while there is time to get there before it turns.
    pub(in crate::analytics) fn a_kill_worth_fetching(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<Action> {
        use crate::world::Position;

        if agent.state.years_old() < crate::agents::Agent::OLD_ENOUGH_TO_KEEP_A_KIT {
            return None;
        }
        if agent.inventory.weight_capacity_remaining() < Self::WHAT_A_JOINT_WEIGHS {
            return None;
        }

        let here = Position::new(agent_position.0, agent_position.1);
        let now = self.current_turn;
        let energy = self
            .food_database
            .get(&crate::world::ItemType::Meat)
            .map(|template| template.base_nutrition.energy)
            .unwrap_or(crate::agents::physiology::ENERGY_OF_ORDINARY_FOOD)
            * Self::portions_in_one_off(crate::world::ResourceType::Meat);

        let (there, paces, _) = self
            .nodes_known_to(agent, here, u32::MAX)
            .filter(|node| node.is_a_carcass() && node.anything_to_take())
            .filter_map(|node| {
                let paces = here.distance_to(&node.position);
                // Time to walk there with a day of it left to cut
                let left = node.killed_on.map(|then| {
                    (then + crate::world::World::HOW_LONG_A_CARCASS_LIES).saturating_sub(now)
                })?;
                let walking = crate::world::pace::turns_to_walk(paces)
                    * crate::environment::seasons::TICKS_BETWEEN_PLANS as f32;
                if (left as f32) < walking + crate::environment::seasons::TICKS_PER_DAY as f32 {
                    return None;
                }
                if !self.world.can_walk_between(
                    (here.x, here.y),
                    (node.position.x, node.position.y),
                ) {
                    return None;
                }

                let costs = crate::agents::provision::what_foraging_costs(
                    paces,
                    crate::agents::physiology::how_much_work_this_food_is(energy),
                );
                let worth = Self::what_this_patch_is_worth(energy, node.amount, paces, costs);
                (worth > 0.0).then_some((node.position, paces, worth))
            })
            .max_by(|(_, _, a), (_, _, b)| a.total_cmp(b))?;

        if paces <= Self::FORAGE_RADIUS {
            return Some(Action::Gather {
                resource_type: "meat".to_string(),
            });
        }

        Some(Action::Move {
            target: (there.x, there.y, agent_position.2),
        })
    }

    /// Whether this agent should go and draw on the store rather than the
    /// land.
    ///
    /// A pit within reach with something in it beats walking out to a berry
    /// bush, which is the whole of what a larder buys.
    pub(in crate::analytics) fn something_out_of_the_store(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<Action> {

        // Somebody with a proper meal about them does not open the store.
        //
        // *A* meal is not a proper meal: this asked for an empty pack, and
        // `Cover` hands a person one unit back on its way past, so the
        // condition was never once met by anybody who had just filled a pit.
        //
        // And it counts meals rather than food, which is not the same thing.
        // `is_food` answers yes to an uncut haunch, a stack that has gone
        // over, and raw flesh this one has been ill off - none of which is
        // supper. Counting those shuts the store on exactly the people who
        // most need it open: a man carrying a rotten carcass reads as
        // provisioned.
        if agent.how_many_meals_i_have() >= Self::enough_not_to_open_the_store() {
            return None;
        }

        // And a store is for the stretch when the land gives nothing.
        //
        // Nothing asked this, so a pit within reach was simply the nearest
        // food and a settlement drew on its winter store in July. That is this
        // entry's title: laid down and eaten at the same rate, so it is never
        // a winter store. Measured over a year, the pits held between seven
        // and fourteen items from one end of it to the other and never
        // accumulated - a settlement's whole larder was under one person-day
        // of food, in a model where a body eats fifteen items a day.
        //
        // Somebody genuinely in trouble still opens it, in any month. A man
        // three days into his reserve does not keep larder discipline, and a
        // rule that let him starve beside a full pit would be a worse fault
        // than the one it fixed.
        // **And "genuinely in trouble" is the line this module already draws.**
        // It asked `is_starving`, which is an *acute* reading - nothing in the
        // stomach and nothing in the gut, about thirty hours since the last
        // bite - and used it for a *chronic* question. The two come apart
        // exactly where it matters. Probed through a settlement's last winter,
        // the adults run down their reserve day by day and are never once
        // caught with an empty gut at the moment of asking:
        //
        // | day | reserve left | days into it | gut | opens the store |
        // |---|---|---|---|---|
        // | 279 | 0.60 | 8.5 | 500 | no |
        // | 281 | 0.55 | 9.4 | 525 | no |
        // | 283 | 0.51 | 10.3 | 50 | no |
        // | 284 | 0.48 | 10.9 | 600 | no |
        //
        // A man ten days into a three-week reserve, thirteen paces from a pit
        // with eight thousand units in it, kept out of it because he had a
        // berry this morning.
        //
        // `is_the_body_eating_itself` is the line this module draws for
        // exactly this decision, and its own note says why: "`is_starving` is
        // three days into it, which is far too late to be the line at which a
        // man goes to the larder rather than to the roof: measured, only 30.6%
        // of the turns taken by a body under a quarter of its reserve were
        // `is_starving`". That argument was written about this decision and
        // then this decision went on asking the other question.
        //
        // Added to the two acute readings rather than put in their place. The
        // two answer a different question - `state::is_starving` takes an
        // `energy` arm as well, which is a thing a body can be short of
        // without having spent its reserve - and a gate that lets somebody in
        // should not be narrowed while widening it. Nobody the store was open
        // to is shut out by this.
        //
        // **And it moves nothing in a settlement's winter**, which is worth
        // recording because it is what sent me looking further: by the time
        // these people are in trouble the hedgerows are already bare, so this
        // gate has already let them through and something else is taking the
        // turn. See ISSUES_FOUND #228.
        //
        // **And a body that is wasting is in trouble**, which is the line the
        // physiology draws and this did not: under half its reserve a body
        // loses health every turn (`Physiology::is_wasting`), and the store
        // stayed shut to it until a quarter. Traced through a third summer:
        // two adults feeding five small children between them, at 0.43 to
        // 0.69 of their reserve and losing health, beside pits holding 7,932
        // items that did not move by one from day 30 to day 210 - and both
        // dead of hunger with them still full. See ISSUES_FOUND #255.
        //
        // **And nor is a parent whose small child is going short.** A child
        // under six is fed through its parent's body and gets less than a
        // full share as soon as the parent is under four-fifths of their own
        // reserve (`what_share_a_small_child_gets`). A parent eating for two
        // or three off the hedgerows sits there all autumn: traced, eleven
        // adults with eleven small children between them at 0.69 to 0.76 of
        // their reserve, beside 10,962 items in the ground, and the children
        // on three-quarter rations dying of it through the winter. A larder
        // is exactly what feeding a child is for. See ISSUES_FOUND #255.
        if self.are_the_hedgerows_bearing()
            && !Self::is_the_body_eating_itself(agent)
            && !agent.state.physiology.is_wasting()
            && !self.a_child_of_mine_is_going_short(agent)
            && !agent.state.is_starving()
            && !agent.nutrition.is_starving()
        {
            return None;
        }

        // Any pit anywhere, not one within fourteen paces.
        //
        // A larder is food, and there is no more reason to stop looking for
        // it at the edge of a circle than for a hedgerow. Measured over
        // thirty-two worlds, at the last look anybody got before they died
        // the settlement's pits held **eight hundred items among under seven
        // mouths** - ten days of food for everybody - and the nearest pit
        // with something in it was a median of eighteen paces off, so **six
        // starving person-days in ten had a full larder that this line could
        // not see.** The `?` returned before any other gate was reached.
        //
        // Widening it is worth nothing on its own - swept at fourteen,
        // twenty-five and forty over thirty-two seeded worlds, person-days
        // came out 97,521 / 97,537 / 97,529, which is a spread of one part in
        // six thousand. It is here because a man who knows where the store is
        // should not forget it at fifteen paces, not because it feeds
        // anybody. What stops him is measured next door.
        // A pit this one has actually seen, rather than whichever pit exists.
        //
        // This asked the world - `nearest_full_pit` - which is omniscience:
        // an agent walked to a larder it had never laid eyes on. It reads the
        // agent's own memory now. `SpatialMemoryType::Storage` had a reader
        // and no writer until the sight pass was taught to notice a pit, and
        // the omniscience here is precisely what hid that.
        // **And the nearest one he remembers is not always the one that
        // answers.** This took the head of the list and stopped there, and a
        // memory is a record of what *was* in a hole: a man standing on one he
        // or somebody else has already emptied got `None` from the whole
        // branch, though he might remember three more with food in them.
        //
        // Measured across a settlement's winter, over the samples where a body
        // under a quarter of its own reserve was carrying nothing: the branch
        // answered 38 times and came back empty 13, and **in every one of
        // those 13 the man remembered a pit that had food in it.** A quarter
        // of the turns a starving man got out of his own larder, thrown away
        // on the first hole in the list. See ISSUES_FOUND #228.
        //
        // The order is unchanged - his own and his kin's before a stranger's,
        // nearer before further - so the first pit that answers is still the
        // one he would have walked to. He simply goes on to the next when it
        // does not.
        for (where_it_is, paces) in self.pits_i_remember(agent, agent_position) {
            if let Some(action) = self.what_this_pit_offers(agent, agent_position, where_it_is, paces) {
                return Some(action);
            }
        }

        None
    }

    /// What one remembered pit is worth to this one: a handful out of it, a
    /// walk to it, or nothing.
    ///
    /// Split out of `something_out_of_the_store` so that the branch can ask it
    /// of each pit in turn. Everything in it was already there.
    fn what_this_pit_offers(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
        where_it_is: crate::world::Position,
        paces: u32,
    ) -> Option<Action> {
        // What is actually in it is a thing you find out by opening it. The
        // memory says a pit was worth walking to; the pit says what is in it
        // now, and if the walk was wasted the sight pass corrects the memory
        // on arrival.
        let standing_on_it = self.world.pit_at(where_it_is);
        if paces == 0 {
            let pit = standing_on_it?;
            let what = pit.something_to_eat()?.to_string();

            // And a pack that will not take it. The executor asks this and
            // used to be the only one asking - see
            // `could_i_take_another_handful`. Offering a man his own larder
            // and then refusing him is worse than not offering, because this
            // branch sits above every drive there is and he spends the turn on
            // it either way.
            //
            // So it is asked about **what is in this pit, at what that
            // weighs**, and not about a notional handful. It used to ask for
            // room for `WHAT_A_HANDFUL_OF_FOOD_WEIGHS`, which is a half, while
            // the executor needed room for a whole unit of the thing - and in
            // `what_one_of_these_weighs` only the generic `Food` is priced at
            // a half. Roots, legumes, greens, nuts, fish, grain and meat all
            // fall through to `_ => 1.0`, and those are four-fifths of what is
            // ever in a pit: measured over eight worlds and two years, Roots
            // 201,192, Legumes 168,388, Greens 100,092 against Food 113,953.
            //
            // A pack with between a half and a whole unit of room therefore
            // passed the gate and was refused by the executor, every turn, for
            // ever: **264,453 refusals of "No room in the pack for what is in
            // the store", 98.7% of every `PickUp` anybody chose.** See #215.
            let each = pit
                .holds
                .iter()
                .find(|held| held.item_id == what)
                .map(|held| held.what_one_of_them_weighs())
                .unwrap_or(crate::agents::provision::WHAT_A_HANDFUL_OF_FOOD_WEIGHS);

            if !agent.could_i_take_another_handful(each) {
                return None;
            }

            return Some(Action::PickUp { what });
        }

        // And not a walk to a pit for somebody whose pack would not take a
        // unit out of it when they got there, even making room. A walk does
        // not empty a pack. Standing on one pit that would not let him in,
        // the branch sent him to the next he remembered, and from there back:
        // eight of the nine people who starved in forty worlds after skills
        // were made to keep (#410) spent their last week walking between two
        // larders a stone's throw apart, two hundred and fifty walks a day,
        // with a pack full of spare tools (#411). #252 was the same walk with
        // a pack full of rotten legumes.
        if !agent.could_i_take_another_handful(Self::WHAT_MOST_OF_WHAT_IS_IN_A_PIT_WEIGHS) {
            return None;
        }

        Some(Action::Move {
            target: (where_it_is.x, where_it_is.y, agent_position.2),
        })
    }

    /// What a unit of nearly anything in a pit weighs: roots, legumes,
    /// greens, nuts, fish, grain and meat are a whole unit each, and only the
    /// generic food a half (`what_one_of_these_weighs`, #215).
    pub(in crate::analytics) const WHAT_MOST_OF_WHAT_IS_IN_A_PIT_WEIGHS: f32 = 1.0;

    /// The nearest pit this one remembers having food in it.
    ///
    /// Memory, not the world. A settlement's pits are the one place its food
    /// reliably is - measured, between 334 and 1,176 items in the ground at
    /// every level of individual starvation - and until the sight pass was
    /// taught to notice one, nobody had ever remembered where a pit was. The
    /// decision covered for it by asking the world directly, which is how a
    /// dead store keeps a reader for a year without anybody noticing.
    pub(in crate::analytics) fn nearest_pit_i_remember(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<(crate::world::Position, u32)> {
        self.pits_i_remember(agent, agent_position)
            .into_iter()
            .next()
    }

    /// Every pit this one remembers having food in it, in the order it would
    /// try them.
    ///
    /// The same order `nearest_pit_i_remember` takes the head of, and for the
    /// same reasons - how far off it is, with somebody else's hole counted
    /// further. It exists
    /// because the nearest remembered pit is not always the one that answers:
    /// a memory is a record of what *was* there, and a hole somebody has
    /// since emptied stops the whole branch when it is the only one asked.
    /// See `something_out_of_the_store` and ISSUES_FOUND #228.
    /// How much further a pit that is not one's own counts for, in paces:
    /// three hundred metres. A man goes to his own, his kin's or the
    /// settlement's first, and to somebody else's when it saves him that.
    pub(in crate::analytics) const A_STRANGERS_HOLE_IS_FURTHER_BY: u32 = 30;

    pub(in crate::analytics) fn pits_i_remember(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Vec<(crate::world::Position, u32)> {
        use crate::core::memory::SpatialMemoryType;
        use crate::world::Position;

        let here = Position::new(agent_position.0, agent_position.1);

        // Whose hole it is, before how far off it is.
        //
        // **This is the first place in the model where access decides
        // anything.** A pit belongs to whoever dug it, or to the settlement
        // where it was dug under the common roof - see `world::belonging` -
        // and a man walks to his own, his kin's, or the settlement's before he
        // walks to one somebody else sank. Nothing is refused: a stranger's
        // pit is still the answer when it is the only one he remembers,
        // because a rule that let a man starve beside a full larder over whose
        // hole it was would cost more than it bought. It is an order, not a
        // gate.
        let remembered = agent
            .memory
            .recall_locations(SpatialMemoryType::Storage)
            .into_iter()
            .filter(|remembered| remembered.value > 0.0)
            .map(|remembered| {
                let there = Position::new(remembered.position.0, remembered.position.1);
                let paces = here.distance_to(&there);
                let somebody_elses = self
                    .world
                    .pit_at(there)
                    .map(|pit| !agent.may_i_use(&pit.belongs).is_mine_to_use())
                    .unwrap_or(false);
                (there, paces, somebody_elses)
            })
            .collect::<Vec<_>>();

        // Whose it is counts as a walk, not as a wall. Sorted on whose it
        // was before how far, a man walked past a stranger's full pit at his
        // elbow to his own across the country, however far (#252): a pit
        // that is not his counts as `A_STRANGERS_HOLE_IS_FURTHER_BY` further
        // off than it is, so his own wins unless the other is a long way
        // nearer.
        let mut remembered = remembered;
        remembered.sort_by_key(|(_, paces, somebody_elses)| {
            (
                *paces + if *somebody_elses { Self::A_STRANGERS_HOLE_IS_FURTHER_BY } else { 0 },
                *somebody_elses,
            )
        });
        remembered
            .into_iter()
            .map(|(there, paces, _)| (there, paces))
            .collect()
    }

    /// How much food in the pack is enough that a person leaves the store
    /// shut.
    ///
    /// Two days' worth, which is what it always said it was and is now what it
    /// is: at four items it was under a third of a day, so anybody with a
    /// morning's food about them still opened the pit, and the store was eaten
    /// at very nearly the rate it was laid down. That is the other half of
    /// this entry's title.
    ///
    /// It has to be more than `WHAT_A_PERSON_KEEPS_ON_THEM`, or somebody who
    /// has just filled a pit is locked out of it by the one meal burying
    /// handed them back - which is still true, by a wide margin, now that it
    /// is counted in days.
    pub(in crate::analytics) fn enough_not_to_open_the_store() -> u32 {
        (crate::agents::provision::WHAT_A_BODY_EATS_IN_A_DAY * 2.0).ceil() as u32
    }

    /// Whether a hole will go in here.
    ///
    /// The same question a field asks, and for the same reason: you cannot dig
    /// a pit in a lake or in bare rock. Asked in the decision as well as in
    /// the executor, because an agent standing on the wrong ground would
    /// otherwise ask for a pit every turn for the rest of its life.
    /// Whether this one would pile a cache here: ground a pit will not go
    /// into, no store here already, and the stones to do it with.
    pub(in crate::analytics) fn a_cairn_would_go_here(
        &self,
        agent: &crate::agents::Agent,
        here: crate::world::Position,
    ) -> bool {
        self.world.pit_at(here).is_none()
            && !self.is_ground_a_pit_will_go_in(here)
            && agent.knows_how_to_do("Cache")
            && agent.how_many_i_have("stone") >= Self::STONES_TO_A_CAIRN
            && self.world.grid.get_tile(&here).is_some_and(|tile| tile.terrain.is_walkable())
    }

    /// What has dried on a rack within reach, to take down: picked up if the
    /// rack is underfoot, walked to if it is a step off.
    pub(in crate::analytics) fn what_has_dried_on_a_rack(&self, agent_position: (i32, i32, i32)) -> Option<Action> {
        let here = crate::world::Position::new(agent_position.0, agent_position.1);
        let rack = self.world.a_rack_within_reach(here)?;
        let dried = self.world.what_is_lying_at(&rack).into_iter().find(|left| {
            left.item.food_data.as_ref().is_some_and(|food| {
                food.preparation != crate::world::nutrition::PreparationState::Raw
                    && !food.is_spoiled()
            })
        })?;
        if rack == here {
            Some(Action::PickUp { what: dried.item.item_id.clone() })
        } else {
            Some(Action::Move { target: (rack.x, rack.y, agent_position.2) })
        }
    }

    /// How near home a rack is put up: the camp, not the far side of a
    /// day's foraging.
    pub(in crate::analytics) const CLOSE_ENOUGH_TO_HOME_FOR_A_RACK: i32 = 3;

    pub(in crate::analytics) fn is_ground_a_pit_will_go_in(&self, here: crate::world::Position) -> bool {
        if self.world.pit_at(here).is_some() {
            return false;
        }

        self.world
            .grid
            .get_tile(&here)
            .map(|tile| tile.terrain.can_be_tilled() || tile.terrain.is_cultivated())
            .unwrap_or(false)
    }

    /// The nearest ground a pit will go in, within a short walk of here.
    ///
    /// Digging asked only of the ground underfoot. While every kind of ground
    /// lay within a pace or two of every other, that was always near enough;
    /// in smooth country a camp sleeps under the trees, the forest floor will
    /// not take a hole, and a settlement on one fresh world dug eight pits in
    /// its first two months and none in the next ten, with sixteen thousand
    /// of food standing round it and a store too small to breed on (#315).
    ///
    /// On smooth ground only for now; on the scattered ground everything was
    /// tuned on, digging asks of the ground underfoot as it always did
    /// (`TerrainStyle`).
    pub(in crate::analytics) fn ground_a_pit_will_go_in_near(
        &self,
        here: crate::world::Position,
    ) -> Option<crate::world::Position> {
        use crate::world::Position;

        if self.world.terrain_style != crate::world::TerrainStyle::Smooth {
            return None;
        }

        let reach = Self::FIELD_WALK_RADIUS as i32;
        (1..=reach).find_map(|ring| {
            (-ring..=ring)
                .flat_map(|dx| (-ring..=ring).map(move |dy| (dx, dy)))
                .filter(|(dx, dy)| dx.abs() == ring || dy.abs() == ring)
                .map(|(dx, dy)| Position::new(here.x + dx, here.y + dy))
                .find(|there| self.is_ground_a_pit_will_go_in(*there))
        })
    }

    /// Salt water close enough to dip a pot in.
    /// A dig, by somebody with something to dig with; the next step towards
    /// a digging stick, by somebody without; or nothing, by somebody who can
    /// take no step towards one (#126).
    ///
    /// The verb matrix has always wanted a digging tool for `excavate`, and
    /// the store offered the dig without asking, so the matrix refused it and
    /// the turn went - 73 to 99 per cent of digs, measured across later
    /// entries. The executor's note that a hole can be dug with the fingers
    /// was from before the matrix.
    pub(in crate::analytics) fn a_dig_or_what_it_wants_first(
        &self,
        agent: &crate::agents::Agent,
    ) -> Option<Action> {
        use crate::agents::skills::SkillType;
        if agent.what_i_have_to_work_with(SkillType::Mining).is_some() {
            return Some(Action::Excavate);
        }
        self.what_this_trade_wants_first(agent, SkillType::Mining)
    }

    pub(in crate::analytics) fn salt_water_within_reach(&self, from: (i32, i32, i32)) -> Option<crate::world::Position> {
        use crate::world::Position;

        for dy in -Self::AS_FAR_AS_A_POT_GETS_CARRIED..=Self::AS_FAR_AS_A_POT_GETS_CARRIED {
            for dx in -Self::AS_FAR_AS_A_POT_GETS_CARRIED..=Self::AS_FAR_AS_A_POT_GETS_CARRIED {
                let there = Position::new(from.0 + dx, from.1 + dy);
                if self
                    .world
                    .grid
                    .get_tile(&there)
                    .is_some_and(|tile| tile.terrain.is_the_water_salt())
                {
                    return Some(there);
                }
            }
        }

        None
    }

    /// How far somebody will carry a pot of sea water to a fire.
    ///
    /// Not far. Water is heavy, and the point of boiling the sea is that you
    /// are standing beside it.
    pub(in crate::analytics) const AS_FAR_AS_A_POT_GETS_CARRIED: i32 = 4;

    /// What one pot of the sea leaves behind when the water has gone.
    ///
    /// Two. This is why salt is dear and why a settlement that has a flat or
    /// a seam within reach uses that instead: boiling is the answer for
    /// people who have neither.
    pub(in crate::analytics) const WHAT_A_POT_OF_THE_SEA_LEAVES: u32 = 2;

    /// How much salt it takes to keep one lot of food.
    pub(in crate::analytics) const WHAT_IT_TAKES_TO_SALT_A_LOT: u32 = 1;
}

impl Simulation {
    /// Somebody desperate for food, standing on a pit with food in it, takes
    /// some before they run from the beast.
    ///
    /// Losing health to hunger, a person walks into a beast's ground for the
    /// store (#448), and on arriving runs from what is there: on smooth seed
    /// 19 a man was on a pit under a bear's ground 193 times, ran on arriving
    /// 143 of them, never took from it on the 25 turns he began on it, and
    /// took from it once in all. He walked back within the half hour each
    /// time, which is what the bear strikes, and was struck three times and
    /// died of it (#449).
    ///
    /// So the run waits on one `PickUp`: what the store offers somebody short
    /// of a proper meal and standing on the pit, which is a day's food for
    /// their household. One, because somebody who has taken from a store in
    /// the last half hour runs. Only a run (`FleeFrom`) gives way: covering
    /// up, fighting and standing over one's own are left as they are.
    pub(in crate::analytics) fn grab_it_and_run(&mut self, agent_index: usize, action: Action) -> Action {
        if !matches!(action, Action::FleeFrom { .. }) {
            return action;
        }
        let agent = &self.population.agents[agent_index];
        let just_took_some = agent.took_from_the_store_at.is_some_and(|at| {
            self.current_turn.saturating_sub(at) <= crate::environment::seasons::MINUTES_PER_TURN
        });
        if agent.state.life_stage == crate::agents::LifeStage::Infant
            || just_took_some
            || !Self::too_hungry_to_turn_back(&agent.state)
        {
            return action;
        }
        match self.something_out_of_the_store(agent, agent.state.position) {
            Some(grab @ Action::PickUp { .. }) => {
                self.world.food_grabbed_before_running += 1;
                grab
            }
            _ => action,
        }
    }
}
