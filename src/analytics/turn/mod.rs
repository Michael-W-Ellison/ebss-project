// src/analytics/turn/mod.rs
//! A turn of the world, in the order it happens.
//!
//! `turn` was 852 lines, and its actual shape - a run of world phases, then
//! everybody taking a turn, then a second run of world phases - was buried
//! under six hundred and seventy lines of per-agent decision code sitting in
//! the middle of it. The order of the phases is argued over in the comments
//! below, and several of those arguments were bought with a measurement: the
//! beasts look before they move rather than after, the world is turned once
//! rather than twice, what a body has to pass goes back on the ground before
//! anybody smells it. None of that could be read while the middle of the
//! function was longer than the whole of anything else in the file.
//!
//! - [`each_one`] holds one person's turn: the goals, the choosing, what the
//!   choice takes, and what came of it.
//! - The world phases stay named methods on `Simulation`, called from here in
//!   the order the model needs them.
//!
//! Nothing about what the model does changed in the move: three seeds run six
//! hundred turns give byte-identical worlds either side of it.

pub mod each_one;

use super::Simulation;
use log::{debug, warn};

impl Simulation {
    /// Execute one simulation turn
    /// Half an hour: the world's turn, and everybody's own half hour within
    /// it, a minute at a time.
    pub fn take_a_turn(&mut self) {
        loop {
            self.take_a_minute();
            if self.minute_of_the_half_hour == 0 {
                break;
            }
        }
    }

    /// One minute of the half hour.
    ///
    /// For something showing the world as it goes: the half hour's deciding
    /// is spread over its thirty minutes, each person at their own, so a
    /// display that steps a minute at a time never has the whole of it land
    /// in one frame. The world itself - weather, beasts, bodies - turns on the
    /// half hour, at its first and last minutes.
    pub fn take_a_minute(&mut self) {
        let minute = self.minute_of_the_half_hour;
        if minute == 0 {
            self.the_half_hour_begins();
            self.everybody_takes_a_turn();
        }

        let began = self.current_turn;
        let positions = std::mem::take(&mut self.where_everybody_stood);
        self.this_minute(began + minute, &positions);
        self.where_everybody_stood = positions;

        self.minute_of_the_half_hour = (minute + 1) % crate::environment::seasons::MINUTES_PER_TURN;
        if self.minute_of_the_half_hour == 0 {
            self.the_half_hour_ends();
        }
    }

    /// Everything the world does at the start of the half hour, before
    /// anybody decides anything.
    fn the_half_hour_begins(&mut self) {
        // Every question about what is near somebody reads the nodes by where
        // they stand, which is only right while the file agrees with the list.
        // The world keeps it so as it goes; this catches a world just built or
        // loaded, or a list somebody changed by hand. See `world::node_index`.
        self.world.file_the_nodes();

        // Food does not sit on a fire forever: it is taken off, or it burns
        // away. Either way the smell of cooking is a passing thing, so old
        // contents are cleared before scents are worked out.
        self.clear_finished_cooking();

        // Let agents smell nearby food and water before they perceive and act,
        // so world resources reach the percept/memory pipeline this turn.
        self.emit_scents();

        // Process population lifecycle (aging, starvation, deaths, reproduction)
        // This also increments the turn counter and updates all agents
        self.population.take_a_turn();
        // Births that went hard in it, into the world's count (#403)
        self.count_the_hard_births();

        // Sync simulation turn with population turn
        self.current_turn = self.population.current_turn;

        // Let agents look around them. Sight needs both the population and the
        // world, which only exist together here, so this is the one place it
        // can happen - and until it did, agents found food by smell alone.
        self.population.process_exploration_with_world(&mut self.world);

        // Looking around fills a head faster than talking does, so what
        // nobody has a use for goes out of it again after the looking rather
        // than before
        {
            let now = self.current_turn;
            for agent in self.population.agents.iter_mut() {
                if agent.state.is_alive {
                    agent.forget_what_does_not_matter(now);
                    // And a farmer keeps seed back from the pot (#365)
                    agent.keep_seed_back();
                }
            }
        }

        // World systems - climate, fauna, flora - are turned by World::take_a_turn
        // further down this function. Turning them here as well ran the whole
        // living world at double speed: animals aged, starved, bred and grazed
        // twice for every turn an agent lived through.

        // A man sitting at a fire with a bright stone in his hand may notice
        // what the fire does to it
        self.somebody_notices_something();

        // And the other way of finding something out: not an accident over a
        // fire, but a man who knows a job looking at a thing of a kind with
        // what he uses for it. See `somebody_puts_two_and_two_together`.
        self.somebody_puts_two_and_two_together();

        // And the ground they fouled last season comes up in berries
        self.what_was_dropped_comes_up();

        // Grain carried through a wet season starts growing in the pack, and
        // what is dropped out of a pack takes root where it falls
        self.what_got_wet_sprouts();
        self.what_was_dropped_takes_root();

        // Let hungry predators try their luck with the people
        self.process_predator_attacks();

        // Update exposure damage for all agents
        self.update_agent_exposure();

        // Anybody struck, by a beast just now or a man last turn, cries out,
        // and whoever is in earshot hears it before reading the situation
        self.let_the_cries_carry();

        // Tell each agent what the world around it is doing, so that next
        // turn its drives rise on the conditions the design document gives
        // them rather than on a clock
        self.read_the_situation();

        // Put back on the ground what came off it
        self.return_what_the_living_and_the_dead_leave();

        // And feel about whatever is standing in the way
        self.feel_about_what_stands_in_the_way();
        self.square_up_to_the_people_i_resent();

        // The same question from the other side. A beast has two drives worth
        // the name - eat, and do not be eaten - and until now it had neither
        // opinion about us: a deer stood placidly in a field while somebody
        // walked up to it with a spear.
        // Everybody takes in what is round them first: what would eat them,
        // and who else is about.
        //
        // Before the beasts move, not after. The first cut ran this at the
        // end of the turn and it saw almost nothing: a wolf pack that has
        // just been frightened off by the man it walked up to is nine paces
        // away by the time anybody looks, so the man never learned there were
        // wolves there at all.
        self.what_everybody_saw_that_frightened_them();
        self.who_everybody_saw();

        // Whoever has a kill they cannot get home in time asks those about
        // them for a hand with it, for a share (#374)
        self.hands_for_the_carrying();

        self.what_the_beasts_make_of_us();
        self.the_beasts_act_on_it();

        // And whoever was standing near enough to watch a thing dry out in
        // the sun now knows something they did not
        self.who_saw_that_dry();
        // And whoever had food to dry on a day of rain is a day nearer
        // thinking of a rack
        self.who_was_rained_off_drying();
        self.who_went_thirsty_far_from_water();
        self.what_the_fire_hardened();
        self.who_came_back_to_look();

        // And whoever has been living on a midden or beside a body may be
        // about to find out what that costs
        self.what_the_ground_underfoot_does();

        // And whoever has been sitting at a fire with clay in their pack may
        // be about to find out what a fire does to clay
        self.what_the_embers_did();

        // And whoever has weakened under a load they could carry last month
        // sets down what they can no longer hold. Before the turn, so that
        // somebody who wakes overloaded has room to gather with by the time
        // they choose to.
        self.what_nobody_can_carry_any_more();



        debug!("=== Turn {} ===", self.current_turn);

        // And then everybody in it takes their half hour, a minute at a
        // time - see `take_a_minute` and `turn::each_one`.
    }

    /// And everything it does once the half hour's deciding is done.
    fn the_half_hour_ends(&mut self) {

        // What everybody makes of their provisions, and the winter coming
        self.reckon_what_is_put_by();

        // Process environmental damage (exposure, falling, disease)
        self.process_environmental_damage();

        // Process building production collection (every 50 turns)
        // Agents near production buildings automatically collect resources
        if self.current_turn % crate::environment::seasons::ONCE_EVERY_FEW_DAYS == 0 {
            self.process_building_production_collection();
        }

        // Process building maintenance (every 100 turns)
        // Generate maintenance tasks for buildings in poor condition
        if self.current_turn % crate::environment::seasons::ONCE_A_WEEK == 0 {
            self.process_building_maintenance();
        }

        // Lies are found out by walking to the place - see the sight pass in
        // `Population::process_exploration_with_world`.
        //
        // There used to be a second path here: a sweep every hundred turns
        // over remembered claims, checking each with `verify_resource_claim`.
        // That reads the agent's own map as though it were ground truth, and
        // an agent's map holds what it has been told as well as what it has
        // seen, so the check confirmed hearsay against itself. Measured with
        // lying switched off entirely, it still accused every agent of being
        // a proven liar to twenty-seven others - every one of those
        // accusations false, and none of them from the sight pass, which
        // fired not once. It is retired rather than repaired: standing on the
        // spot is the honest test and the sweep cannot be made into one.
        // Process pregnancies and births
        self.process_pregnancies_and_births();

        // Process nursing for infants
        // The small children are fed out of their parents before anybody
        // nurses, because for a child of five and under that is where the food
        // comes from: "child agents automatically receive their food/water
        // from their parent agent's internal food energy and water".
        // And before that, the small ones are where their people are: the
        // specification makes "must remain with a parent agent at all times" a
        // fact about the child's position, and the feeding pass below reads
        // position. See `the_small_stay_with_their_people`.
        self.hand_the_small_ones_over();
        self.the_small_stay_with_their_people();
        self.feed_the_small_children();
        self.process_nursing();
        // And the young are taught what their camp knows (#388), and the camp
        // takes notice of whoever came to something first (#390)
        self.the_young_are_taught();
        self.what_the_camp_makes_of_it();
        // And the camp sees what its fields lost to the turn of the season
        // (#395)
        self.what_the_fields_lost();
        self.where_the_field_crop_fell();
        // And what each crop came to, against what was put into it (#416)
        self.what_the_crops_came_to();
        self.what_ripened_short();
        // And what happened to anybody's body is seen by the people round
        // them (#399, #402)
        self.what_the_camp_saw_of_bodies();

        // Turn world (building construction progress, etc.) - having told it
        // where the living are, so that ground nobody is near can sleep. See
        // `world::sleeping`.
        let where_people_are = self
            .population
            .agents
            .iter()
            .filter(|agent| agent.state.is_alive)
            .map(|agent| (agent.state.position.0, agent.state.position.1))
            .collect();
        self.world.people_are_at(where_people_are);
        self.world.take_a_turn();

        // And what the wild things do about the people in it. Nothing in the
        // fauna module knew agents existed except the predator pass, so a deer
        // stood where it stood while a settlement walked up to it - which is
        // most of why a hunt was a matter of finding an animal rather than of
        // stalking one. See ISSUES_FOUND #57.
        {
            let people: Vec<(i32, i32)> = self
                .population
                .agents
                .iter()
                .filter(|agent| agent.state.is_alive)
                .map(|agent| (agent.state.position.0, agent.state.position.1))
                .collect();

            self.world.animals.shy_away_from(&people);
        }

        // And the kept ones stay by their keepers, and are folded at night
        // (#354).
        self.the_kept_stay_by_their_keepers();

        // And the hunters note where the game is (#358)
        self.the_hunters_note_the_game();

        // The farmsteads are kept, and homes go where the farming is (#469)
        if self.time_to_keep_the_farmsteads() {
            self.the_farmsteads_are_kept();
        }

        // Apply religious building effects to agent happiness
        self.apply_religious_effects();

        // Log statistics every 10 turns
        if self.current_turn % crate::environment::seasons::ONCE_A_DAY == 0 {
            self.log_statistics();
        }

        // Check if autosave should trigger
        if let Err(e) = self.check_autosave() {
            warn!("Auto-save failed: {}", e);
        }
    }
}
