// src/analytics/between_us/threat.rs
//! Fear, anger, and the four answers to a thing in the way.
//!
//! What a threat comes to when it is added up, whether there is anywhere to
//! run, how poor the way out is, and which of fight, flee, freeze and stand
//! this one settles on. A beast counts as somebody here: what matters is that
//! it is not you and it is in the way.
//!
//! Part of how one agent stands towards another - see [`super`].

use super::super::Simulation;
use crate::environment::Action;

impl Simulation {
    /// Head off in the opposite direction, far enough not to arrive back where
    /// you started worrying.
    pub(in crate::analytics) fn put_ground_between(from: (i32, i32, i32), away_from: (i32, i32)) -> Action {
        let dx = from.0 - away_from.0;
        let dy = from.1 - away_from.1;

        // Standing on top of it, which should not happen, is still a reason to
        // be somewhere else
        let span = ((dx * dx + dy * dy) as f32).sqrt();
        let (dx, dy, span) = if span < 1.0 { (1, 0, 1.0) } else { (dx, dy, span) };

        let far = Self::FAR_ENOUGH_AWAY as f32;
        Action::Move {
            target: (
                from.0 + (dx as f32 / span * far) as i32,
                from.1 + (dy as f32 / span * far) as i32,
                from.2,
            ),
        }
    }


    /// How much an agent has to resent one particular person before it will do
    /// anything about it.
    ///
    /// Read per person rather than off the total, because `should_attack` sums
    /// every source: three mild grudges of 0.2 read as a man ready to fight,
    /// and there is nobody he is actually ready to fight.
    pub(in crate::analytics) const ENOUGH_TO_ROUND_ON_SOMEBODY: f32 = 0.5;

    /// Square up to the people you resent, or shrink from them.
    ///
    /// A grudge is the reason; whether it comes out as standing up or backing
    /// down is the same appraisal a wolf gets. Measured before this existed,
    /// anger at people ran at 0.806 for every agent that read as ready to
    /// fight and anger at creatures at 0.025 - so nearly all the anger in the
    /// model was a grudge against somebody, held against them for life,
    /// decaying at one per cent a turn and with no way to be acted on at all.
    ///
    /// The grudge itself is not touched. Only which feeling it comes out as.
    pub(in crate::analytics) fn square_up_to_the_people_i_resent(&mut self) {
        let standing: Vec<(uuid::Uuid, (i32, i32, i32), f32, bool)> = self
            .population
            .agents
            .iter()
            .map(|agent| {
                (
                    agent.id,
                    agent.state.position,
                    agent.own_strength(),
                    agent.state.is_alive,
                )
            })
            .collect();

        for index in 0..self.population.agents.len() {
            let (mine, from) = {
                let agent = &self.population.agents[index];
                if !agent.state.is_alive {
                    continue;
                }
                (agent.own_strength(), agent.state.position)
            };

            let resented: Vec<(uuid::Uuid, f32)> = {
                let agent = &self.population.agents[index];
                agent
                    .emotions
                    .anger_at_people()
                    .into_iter()
                    .filter(|(_, held)| *held >= Self::ENOUGH_TO_ROUND_ON_SOMEBODY)
                    .collect()
            };

            for (who, held) in resented {
                let Some((_, where_they_are, theirs, alive)) =
                    standing.iter().copied().find(|(id, ..)| *id == who)
                else {
                    continue;
                };
                if !alive {
                    continue;
                }

                let paces = (where_they_are.0 - from.0)
                    .abs()
                    .max((where_they_are.1 - from.1).abs());

                let agent = &mut self.population.agents[index];

                // Out of sight is not out of mind - the grudge stands - but
                // there is nothing to shrink from, and leaving the fear
                // standing would keep the agent running from an empty field
                // and keep it below the bar for ever squaring up to anybody.
                if paces > Self::CLOSE_ENOUGH_TO_WORRY_ABOUT {
                    agent
                        .emotions
                        .set_fear(crate::agents::EmotionSource::Agent(who), 0.0);
                    continue;
                }

                if theirs > mine {
                    // You cannot take them. What you feel about them is the
                    // same; what you will do about it is get out of the way.
                    let nearness = 1.0
                        - (paces as f32 / (Self::CLOSE_ENOUGH_TO_WORRY_ABOUT as f32 + 1.0));
                    agent.emotions.set_fear(
                        crate::agents::EmotionSource::Agent(who),
                        held * nearness,
                    );
                } else {
                    // You can, so it stays anger and stays where it was
                    agent
                        .emotions
                        .set_fear(crate::agents::EmotionSource::Agent(who), 0.0);
                }
            }
        }
    }

    /// Turn on the person you resent, if they are within arm's reach.
    ///
    /// Gated on the grudge against that one person rather than on total anger,
    /// and on the agent reckoning it can take them - which the appraisal above
    /// has already decided by turning the hopeless cases into fear.
    pub(in crate::analytics) fn round_on_whoever_angers_me(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<Action> {
        let (who, held) = agent.emotions.who_angers_me_most()?;
        if held < Self::ENOUGH_TO_ROUND_ON_SOMEBODY {
            return None;
        }
        // Once a day, however much it still rankles (#296).
        if agent.emotions.have_we_had_it_out(who, self.current_turn) {
            return None;
        }

        let them = self
            .population
            .agents
            .iter()
            .find(|other| other.id == who && other.state.is_alive)?;

        // Nobody raises a hand to a child, and nobody to their own parent
        if them.state.life_stage == crate::agents::LifeStage::Infant
            || them.state.life_stage == crate::agents::LifeStage::Child
            || them.parent_ids.contains(&agent.id)
            || agent.parent_ids.contains(&who)
        {
            return None;
        }

        // **Within reach of a blow, measured the way the blow measures it.**
        // This asked for two paces either way, corners counting as one; the
        // blow itself lands within the weapon's reach counting both ways, and
        // bare hands reach one. So somebody with a grudge stood two paces off,
        // or one off on the slant, swinging at the air every turn: 899
        // refusals of "Target too far away" in one settlement's first
        // quarter, nearly all of them one man at one other (#296).
        let paces = (them.state.position.0 - agent_position.0).abs()
            + (them.state.position.1 - agent_position.1).abs();
        if paces as f32 > agent.equipment.weapon_range() {
            return None;
        }

        Some(Action::Attack {
            target_agent_id: who,
            weapon: agent.equipment.get_weapon().map(|held| held.name.clone()),
        })
    }

    /// Get away from the person you are afraid of.
    pub(in crate::analytics) fn run_from_whoever_frightens_me(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<Action> {
        let (who, _) = agent.emotions.who_frightens_me_most()?;
        let them = self
            .population
            .agents
            .iter()
            .find(|other| other.id == who && other.state.is_alive)?;

        let where_they_are = them.state.position;
        let paces = (where_they_are.0 - agent_position.0)
            .abs()
            .max((where_they_are.1 - agent_position.1).abs());
        if paces > Self::CLOSE_ENOUGH_TO_WORRY_ABOUT {
            return None;
        }

        Some(self.away_on_this_side(
            agent,
            agent_position,
            (where_they_are.0, where_they_are.1),
            Self::put_ground_between(agent_position, (where_they_are.0, where_they_are.1)),
        ))
    }

    /// A walk away from something, kept to ground this one can walk.
    ///
    /// Running away is worked out as a straight line, and a straight line
    /// runs into the river as readily as anywhere. Where its end is on the
    /// far bank there is no way there, and the walk was refused at its first
    /// step: on two worlds, three and five hundred turns a year of somebody
    /// frightened standing still (#323). Then it is the best way out that a
    /// bolt would take, which only lands where it can be walked back from
    /// (`where_this_one_would_run`), walked rather than bolted.
    pub(in crate::analytics) fn away_on_this_side(
        &self,
        agent: &crate::agents::Agent,
        from: (i32, i32, i32),
        away_from: (i32, i32),
        straight: Action,
    ) -> Action {
        if self.can_this_be_got_to(from, &straight) {
            return straight;
        }
        self.where_this_one_would_run(&agent.exploration_knowledge, from, away_from)
            .map(|target| Action::Move { target })
            .unwrap_or(straight)
    }

    /// The whole answer to a thing that would kill you, in the order the
    /// specification gives it.
    ///
    /// > if this threat seems like something he can overcome, the man attacks.
    /// > if not, the man flees in fear. if fleeing does not seem like an
    /// > option, then the only alternative is to fight. if fighting does not
    /// > seem like an option, then the only alternative is to flee. if the
    /// > agent cannot select between one of those two options, they freeze.
    ///
    /// The appraisal has already answered the first question: it comes out as
    /// anger where the thing can be overcome and fear where it cannot - see
    /// `Agent::appraise_what_is_there`. What was missing was everything after
    /// it. An agent who could not overcome the thing ran, and if there was
    /// nowhere to run it simply went back to gathering berries with a wolf at
    /// its elbow; an agent who could overcome it fought, and if its arms were
    /// gone it did the same. Neither of the two cornered cases existed, and
    /// nor did the third answer.
    ///
    /// A wrapper over [`Self::what_this_threat_comes_to`] that drops the branch
    /// name. Nothing in the live path calls it - the tree itself is called
    /// directly, because the tally wants the name - so this exists for the
    /// tests, which ask the tree a question and do not care which branch
    /// answered. Two names for one question; see ISSUES_FOUND.md #99.
    pub(in crate::analytics) fn how_this_one_answers_a_threat(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<Action> {
        self.what_this_threat_comes_to(agent, agent_position).1
    }

    /// The thing to get away from, and where it is.
    ///
    /// The fear drive needs this and the fight-or-flee tree did not provide
    /// it: that tree runs off what the agent has *named* in its emotions, and
    /// an agent can be plainly frightened - something with teeth eight paces
    /// off - without having named anything yet. So fear had nothing to run
    /// from and offered `SeekShelter` or nothing at all.
    ///
    /// Nearest rather than worst, because what you run from is what is close.
    ///
    /// Not from a hunter that has run this one down already (#437): while it
    /// has them they cover up, and once it has let up, or further off, they
    /// run from it no more and get nothing here
    /// (`walks_on_past_what_ran_me_down`).
    pub(in crate::analytics) fn what_to_run_from(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<Action> {
        let closest = self.the_beast_i_could_not_face(agent, agent_position)?;

        if self.run_down_by_it_already(agent, closest) {
            return Self::it_still_has_me(closest, agent, agent_position).then_some(Action::Freeze);
        }

        Some(Action::FleeFrom {
            away_from: (closest.position.0, closest.position.1, agent_position.2),
        })
    }

    /// Whether the nearest thing this one could not face is a hunter that
    /// has run them down already and has not got them: then they go about
    /// what they were doing at a walk. Kept covered up while one was anywhere
    /// within its reach, a wounded person lay five days with lions about and
    /// died of the wounds and thirst (#437).
    pub(in crate::analytics) fn walks_on_past_what_ran_me_down(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> bool {
        self.the_beast_i_could_not_face(agent, agent_position).is_some_and(|closest| {
            self.run_down_by_it_already(agent, closest) && !Self::it_still_has_me(closest, agent, agent_position)
        })
    }

    /// Whether a hunter that has run this one down still has them: near
    /// enough to strike, and standing over them or hunting them.
    ///
    /// Near enough alone kept them down for as long as one stayed. Fed lions
    /// that had let up lay idle or ranged about a pace off a wounded person,
    /// who stayed covered up for four days and died of the wounds and thirst;
    /// another lay three days a pace off a polar bear squared up to somebody
    /// else, and died the same (#437). Once it has let up, or has somebody
    /// else, they get up and walk away from it, which is not running and does
    /// not set it off again.
    pub(in crate::analytics) fn it_still_has_me(
        animal: &crate::environment::fauna::Animal,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> bool {
        use crate::environment::fauna::AnimalState;

        let on_me = match animal.state {
            AnimalState::Attacking { target_id } => target_id == agent.id,
            AnimalState::Hunting { target_id } => target_id == Some(agent.id),
            _ => false,
        };
        on_me && Self::within_its_strike(animal, agent_position)
    }

    /// Whether a beast is near enough to strike somebody standing here.
    pub(in crate::analytics) fn within_its_strike(
        animal: &crate::environment::fauna::Animal,
        agent_position: (i32, i32, i32),
    ) -> bool {
        (animal.position.0 - agent_position.0)
            .abs()
            .max((animal.position.1 - agent_position.1).abs())
            <= Self::PREDATOR_STRIKE_RANGE
    }

    /// The nearest living wild thing, within a fright's carry, that this
    /// one could not face.
    fn the_beast_i_could_not_face(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<&crate::environment::fauna::Animal> {
        let here = (agent_position.0, agent_position.1);

        self
            .world
            .animals
            .get_in_radius(here, Self::HOW_FAR_A_FRIGHT_CARRIES)
            .into_iter()
            .filter(|animal| animal.is_alive() && !animal.is_domesticated)
            .filter(|animal| {
                // Only what this one could not face. A hare has an
                // `attack_damage` above nought and is not a reason to run.
                self.world
                    .animals
                    .get_species(&animal.species_id)
                    .map(|species| {
                        species.attack_damage > 0.0
                            && !agent.could_i_fight_at_all(species.attack_damage)
                    })
                    .unwrap_or(false)
            })
            .min_by_key(|animal| {
                (animal.position.0 - here.0).abs() + (animal.position.1 - here.1).abs()
            })
    }

    /// How far off something has to be before it stops being worth running
    /// from.
    pub(in crate::analytics) const HOW_FAR_A_FRIGHT_CARRIES: f32 = 12.0;

    /// What this one has to hand for a fight, by name.
    ///
    /// From `environment::making`, which is the vocabulary the model actually
    /// stocks. It used to come from `agent.equipment`, which nothing has ever
    /// put a weapon into, so the field was `None` in every fight this model
    /// has ever run - see ISSUES_FOUND.md #100.
    pub(in crate::analytics) fn what_is_in_hand_for_this(
        agent: &crate::agents::Agent,
    ) -> Option<String> {
        agent
            .what_i_have_to_work_with(crate::agents::skills::SkillType::Hunting)
            .map(|tool| tool.called.to_string())
    }

    /// The same tree, and the name of the branch it came out of.
    ///
    /// Every way of declining used to look like `None` from outside, which is
    /// why #66 could measure `Freeze` at zero in sixty-four worlds and say
    /// nothing about whether the tree was working or idle. The name is what
    /// `Simulation::what_a_threat_came_to` counts.
    pub(in crate::analytics) fn what_this_threat_comes_to(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> (&'static str, Option<Action>) {
        let answer = self.what_this_threat_comes_to_at_first(agent, agent_position);

        // Every way of getting away from a hunter that has already run this
        // one down, and is still within reach of them, is the next chase.
        // While it has them they cover up where they are; once it has let up,
        // or further off, they go about what they were doing at a walk
        // (#437).
        if let (_, Some(Action::FleeFrom { away_from })) = answer {
            let the_one_that_ran_me_down = self.world.animals.get_all().iter().find(|animal| {
                animal.is_alive()
                    && (animal.position.0 - away_from.0).abs().max((animal.position.1 - away_from.1).abs()) <= 1
                    && self.run_down_by_it_already(agent, animal)
            });
            if let Some(hunter) = the_one_that_ran_me_down {
                if Self::it_still_has_me(hunter, agent, agent_position) {
                    return ("run down, covers up", Some(Action::Freeze));
                }
                return ("run down, walks on", None);
            }
        }
        answer
    }

    /// The tree as it stands before asking whether a run is any use.
    fn what_this_threat_comes_to_at_first(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> (&'static str, Option<Action>) {
        // What it is, where it is, and how hard it hits
        let named = agent
            .emotions
            .what_frightens_me_most()
            .map(|(kind, _)| (kind, false))
            .or_else(|| {
                agent
                    .emotions
                    .what_angers_me_most()
                    .map(|(kind, _)| (kind, true))
            });

        // Frightened or angry enough to act, and not at any creature. A
        // grudge against a neighbour comes out here: the branches below this
        // one deal with people.
        let Some((kind, standing)) = named else {
            return ("nothing named", None);
        };

        // It named something that is not about. The feeling outlasts the
        // thing by however long the decay takes.
        let Some((which, where_it_is, paces)) = self.nearest_of_kind(kind, agent_position) else {
            return ("named, but not about", None);
        };

        let coming = self
            .world
            .animals
            .get_all()
            .iter()
            .find(|animal| animal.id == which)
            .and_then(|animal| self.world.animals.get_species(&animal.species_id))
            .map(|species| species.attack_damage)
            .unwrap_or(0.0);

        // Standing your ground is something you do to what is in front of
        // you. Nobody crosses a field to pick a fight with a wolf, and an
        // agent that is not afraid of a thing four paces off has no business
        // with it at all - it gets on with its day.
        if standing && paces > Self::WITHIN_A_STEP_OR_TWO {
            return ("not worth crossing to", None);
        }

        let could_fight = agent.could_i_fight_at_all(coming);

        // Whether it hunts people at all. A beast that only keeps its ground
        // threatens nobody who steps back out of it, and everybody it warns
        // does (#372): standing over a loved one in a camp, where somebody
        // loved is always within two paces, set people against boars and
        // mammoths, and it was a quarter of what the dead of blows lost.
        let a_hunter_of_people = self
            .world
            .animals
            .get_all()
            .iter()
            .find(|animal| animal.id == which)
            .and_then(|animal| self.world.animals.get_species(&animal.species_id))
            .is_some_and(|species| Self::a_hunter(species));

        // Somebody of this agent's own, in the way of the thing, who cannot
        // deal with it themselves. A person does not run from a wolf that is
        // standing over their child, whatever the odds are - and the odds are
        // exactly what this sets aside. It is the one place in the model
        // where an agent knowingly takes the worse of two options.
        //
        // Until it has beaten them down. Somebody struck down to where they
        // would no longer stand, and with somewhere to go, breaks off rather
        // than go at it again: people stood over their own against a lion
        // or polar bear and went again and again the same day until they
        // fell, and six of the thirteen who did died of it (#428, #429).
        let breaks_off = || {
            Self::beaten_down(agent)
                && agent.could_i_run_at_all(Self::NOTHING_LEFT)
                && self.is_there_anywhere_to_run(
                    &agent.exploration_knowledge,
                    agent_position,
                    where_it_is,
                )
        };
        let run = || Action::FleeFrom {
            away_from: (where_it_is.0, where_it_is.1, agent_position.2),
        };

        // Run down. Somebody beaten down who ran from a hunter and has it
        // within a strike of them still has not got away, and a second run
        // is a back to it: they cover up where they are instead. Whatever it
        // does then, it does without a lost exchange of theirs adding a blow
        // (#431), and they get their breath back (#433) (#436).
        if a_hunter_of_people
            && paces <= Self::PREDATOR_STRIKE_RANGE
            && Self::beaten_down(agent)
            && agent.state.ran_beaten_down_at.is_some_and(|at| {
                self.current_turn.saturating_sub(at) <= crate::environment::seasons::MINUTES_PER_TURN
            })
        {
            return ("beaten down and run down, covers up", Some(Action::Freeze));
        }

        if could_fight && a_hunter_of_people && self.somebody_of_mine_is_in_the_way(agent, where_it_is, coming) {
            if breaks_off() {
                return ("beaten down, breaks off", Some(run()));
            }
            // And beaten down with no legs left or nowhere to go, it stops
            // trading blows over them, as a cornered person does (#431): it
            // covers up where it stands. The one death by a blow left after
            // #433 was a parent over their own against a lion, four blows
            // of twenty-three without a step back (#434).
            if Self::beaten_down(agent) {
                return ("beaten down over its own, covers up", Some(Action::Freeze));
            }
            // And with nothing left in them, struck or not, it covers up over
            // them too, as somebody spent and cornered does (#456): a step
            // at a beast is no rest, and lying still over them is.
            if Self::spent(agent) {
                return ("spent over its own, covers up", Some(Action::Freeze));
            }
            return (
                "stands over one of its own",
                Some(if paces <= Self::HUNT_REACH {
                    Action::Fight {
                        animal_id: which,
                        weapon: Self::what_is_in_hand_for_this(agent),
                    }
                } else {
                    Action::Move {
                        target: (where_it_is.0, where_it_is.1, agent_position.2),
                    }
                }),
            );
        }

        // Anything left in the legs will do. This asked for what a run costs,
        // fourteen, which nobody ever lacked while every meal refilled
        // stamina. Once a day's work could tire a man (#70), people at the end
        // of a long day stood and were struck: blows went from one death in
        // forty worlds to eight, and about nine tenths of the health they took
        // came off people under fourteen (#366). Fear finds the legs a tired
        // man did not know he had; the run still costs what it costs.
        let could_run = agent.could_i_run_at_all(Self::NOTHING_LEFT)
            && self.is_there_anywhere_to_run(
                &agent.exploration_knowledge,
                agent_position,
                where_it_is,
            );

        let fight = || {
            if paces <= Self::HUNT_REACH {
                Action::Fight {
                    animal_id: which,
                    weapon: Self::what_is_in_hand_for_this(agent),
                }
            } else {
                // Close the last pace or two, and no further
                Action::Move {
                    target: (where_it_is.0, where_it_is.1, agent_position.2),
                }
            }
        };

        // Angry is not a reason to stand in front of something that outweighs
        // you. Somebody who could get away, and has nobody of their own in
        // the way of it (above), backs off.
        //
        // With people walking kilometres and animals at their own paces, a
        // lion or a bear came into a settlement's country every few days, and
        // an angry man stood and fought it once a minute for the rest of the
        // half hour: blows and wounds killed one person a settlement every
        // two years (ISSUES_FOUND #274). Reckoned the way the sight pass
        // reckons a beast, a spear counted.
        let outweighs_me = self
            .world
            .animals
            .get_all()
            .iter()
            .find(|animal| animal.id == which)
            .and_then(|animal| {
                let species = self.world.animals.get_species(&animal.species_id)?;
                let armed = agent
                    .what_i_have_to_work_with(crate::agents::SkillType::MeleeCombat)
                    .is_some();
                // And in what shape. The beast's worth is scaled by its wounds
                // and a person's was not, so a man at a sixth of his health
                // stood up to a boar as if whole: every death by a blow traced
                // in #374 was somebody at seventeen or eighteen standing their
                // ground against a boar by a fold.
                let i_am_worth = Self::WHAT_A_PERSON_IS_WORTH_TO_A_BEAST
                    * if armed { Self::WHAT_A_SPEAR_ADDS } else { 1.0 }
                    * Self::what_shape_i_am_in(agent);
                let worth = Self::what_a_beast_is_worth_in_a_fight(
                    animal.current_health,
                    species.health,
                    species.attack_damage,
                );
                Some(worth > i_am_worth)
            })
            .unwrap_or(false);
        if outweighs_me && standing && could_run {
            return ("backs away from something bigger", Some(run()));
        }

        match (standing, could_fight, could_run) {
            // What it wanted to do, and it can - unless it has been beaten
            // down to where it would not stand, and can get away
            (true, true, true) if Self::beaten_down(agent) => {
                ("beaten down, breaks off", Some(run()))
            }

            // And beaten down with nowhere to go, it stops trading blows all
            // the same. It cannot get away, so it covers up where it stands:
            // the thing may still come at it, but a lost exchange no longer
            // adds a blow of its own. Cornered fights went on to the last
            // blow as standing over one's own did before #429 - a woolly
            // mammoth took a person from 78 to nothing in one afternoon, two
            // of the five blows in exchanges they went on trading at 33
            // (#430, #431). Afraid or angry, it is the same corner.
            (_, true, false) if Self::beaten_down(agent) => {
                ("beaten down and cornered, covers up", Some(Action::Freeze))
            }
            // And with nothing left in them, it covers up too, whether or not
            // it has been struck. Cornered for want of legs, somebody with no
            // energy turned on whatever was there: a fed person at nothing
            // fought a polar bear that had let them go (#453), and another
            // made for one of three woolly mammoths every minute for
            // seventeen half hours, struck by none of them, at nothing the
            // whole time because a step at a mammoth is no rest (#455).
            // Covered up, a beast keeping its ground lets up on them, and
            // they get their breath back (`freezing`). Afraid or angry, it is
            // the same: nobody spent picks a fight.
            (_, true, false) if Self::spent(agent) => {
                ("spent and cornered, covers up", Some(Action::Freeze))
            }
            (true, true, _) => ("stands its ground", Some(fight())),
            (false, _, true) => ("runs", Some(run())),

            // Cornered: it wanted to run and there is nowhere to go, so it
            // turns and fights. Or it wanted to fight and cannot lift an arm,
            // so it goes.
            (false, true, false) => ("cornered, so fights", Some(fight())),
            (true, false, true) => ("cannot fight, so runs", Some(run())),

            // Neither. This is the case the decision never had an answer for.
            (_, false, false) => ("freezes", Some(Action::Freeze)),
        }
    }

    /// Whether this one has been beaten down: struck, with the wound still
    /// open, and down to the shape it would no longer stand in.
    ///
    /// Read off the body rather than the fight. A blow is the one thing that
    /// opens a wound (`take_damage`), so a person low from hunger or a fever
    /// with no wound on them is not beaten down, and stands over their own
    /// as before; one a lion has opened up twice is. How far down that is
    /// depends on who they are (`the_shape_this_one_breaks_off_at`).
    ///
    /// And it is reckoned by where the next blow would leave them, not where
    /// the last one did. A person who has been hit knows how hard (the
    /// hardest blow in the wound). Read off what was left, a parent who
    /// breaks off at three tenths stood over their own against a lion at
    /// 30.8, eight thousandths above the line, and the fourth blow of 23
    /// killed them: the line was only ever crossed one blow from death, and
    /// it was the one death by a blow left (#434, #435).
    pub(in crate::analytics) fn beaten_down(agent: &crate::agents::Agent) -> bool {
        agent.state.an_open_wound > 0.0
            && Self::where_the_next_blow_leaves_me(agent) <= Self::the_shape_this_one_breaks_off_at(agent)
    }

    /// Whether this one has nothing left in them: no more energy than it
    /// takes to run at all (`NOTHING_LEFT`), the line below which they
    /// cannot run. Somebody spent covers up rather than fight (#456).
    pub(in crate::analytics) fn spent(agent: &crate::agents::Agent) -> bool {
        agent.state.energy <= Self::NOTHING_LEFT
    }

    /// The shape this one would be in after another blow like the hardest
    /// already in their wound.
    pub(in crate::analytics) fn where_the_next_blow_leaves_me(agent: &crate::agents::Agent) -> f32 {
        (agent.state.health - agent.state.the_hardest_blow_in_it) / 100.0
    }

    /// How far down somebody is struck before they break off a fight: half
    /// a whole body for most people. A protector, the brave and the stubborn
    /// stand longer; the anxious and a coward go sooner. Every trait that
    /// bears on it counts, kept within reason so that nobody stands to the
    /// last blow and nobody breaks off whole.
    pub(in crate::analytics) fn the_shape_this_one_breaks_off_at(agent: &crate::agents::Agent) -> f32 {
        use crate::core::Trait;
        let leaning = agent
            .traits
            .get_traits()
            .iter()
            .map(|what| match what {
                Trait::Protector => 0.6,
                Trait::Brave => 0.7,
                Trait::Stubborn => 0.8,
                Trait::Anxious => 1.2,
                Trait::Coward => 1.4,
                _ => 1.0,
            })
            .product::<f32>();
        (Self::BEATEN_DOWN * leaning).clamp(0.15, 0.85)
    }

    /// Half a whole body: where most people break off a fight they are
    /// losing.
    pub(in crate::analytics) const BEATEN_DOWN: f32 = 0.5;

    /// How much of a whole body this one has left to fight with: health on
    /// the scale it starts at, never less than a tenth.
    pub(in crate::analytics) fn what_shape_i_am_in(agent: &crate::agents::Agent) -> f32 {
        (agent.state.health / 100.0).clamp(0.1, 1.0)
    }

    /// Whether somebody this agent loves is in the way of the thing, and could
    /// not deal with it themselves.
    ///
    /// The paradigm case, and the reason this exists: a wolf standing over a
    /// child. The child cannot fight it and very likely cannot outrun it, and
    /// the parent is the only thing between them. What comes of that is a
    /// fight the parent may well lose, which is the point - the specification
    /// asks for agents that can lay down their lives for their family, and an
    /// agent that only ever fights what it can beat cannot do that.
    pub(in crate::analytics) fn somebody_of_mine_is_in_the_way(
        &self,
        agent: &crate::agents::Agent,
        where_it_is: (i32, i32),
        coming: f32,
    ) -> bool {
        self.population
            .agents
            .iter()
            .filter(|them| them.id != agent.id && them.state.is_alive)
            .filter(|them| {
                agent
                    .relationships
                    .get_relationship(&them.id)
                    .is_some_and(|bond| bond.is_loved_one())
            })
            // In the way of it: nearer the thing than a person would choose
            // to be
            .filter(|them| {
                (them.state.position.0 - where_it_is.0)
                    .abs()
                    .max((them.state.position.1 - where_it_is.1).abs())
                    <= Self::STANDING_OVER_THEM
            })
            // **And not one this agent carries off with them.** A child under
            // six is kept wherever its keeper is (`the_small_stay_with_their_people`),
            // so a parent who runs takes the child along, and there is nobody
            // left standing in the thing's way. Read as in the way, an infant
            // in arms made every lion that came within two paces of its
            // parent a fight the parent had to have: on one big-map seed a
            // mother of forty-three stood over hers thirty-three times in an
            // afternoon at the same two paces. See ISSUES_FOUND #308.
            .filter(|them| {
                them.state.years_old() >= crate::agents::LifeStage::KEPT_WITH_A_PARENT_UNTIL
                    || self.who_a_small_child_is_kept_with(them) != Some(agent.id)
            })
            // And unable to do anything about it. Somebody who can fight it
            // themselves is not being protected, they are being joined
            .any(|them| !them.could_i_fight_at_all(coming))
    }

    /// How near the thing somebody has to be before they count as being in
    /// its way.
    pub(in crate::analytics) const STANDING_OVER_THEM: i32 = 2;

    /// Whether there is any ground to run to, away from the thing.
    ///
    /// Half the answer to "fleeing does not seem like an option": a man with
    /// his back to a cliff has nowhere to go however much he would like to.
    /// The other half is the body, and belongs to the agent - see
    /// `Agent::could_i_run_at_all`.
    ///
    /// It asks the running itself, rather than asking the same question in
    /// its own words. It used to have its own: three ways out at three
    /// paces, where the running tried three ways out at nineteen. A man
    /// three paces from a shoreline with the thing inland has somewhere to
    /// go at three paces and nothing but water at nineteen, so the decision
    /// said run and the running said there was nowhere to run - and nothing
    /// about the next turn was different, so it said it again. One measured
    /// world produced 76,644 of those refusals, three quarters of every turn
    /// taken in the settlement. Two vocabularies for one question is the
    /// recurring defect; this is the fifth time it has cost something.
    pub(in crate::analytics) fn is_there_anywhere_to_run(
        &self,
        remembers: &crate::agents::exploration::ExplorationKnowledge,
        from: (i32, i32, i32),
        away_from: (i32, i32),
    ) -> bool {
        self.where_this_one_would_run(remembers, from, away_from)
            .is_some()
    }

    /// Where a frightened person actually goes, if anywhere.
    ///
    /// Eight ways out rather than three, and each of them tried at the full
    /// bolt first and then at every shorter distance down to a single pace.
    /// Both of those are the same point: the ways out that exist are not
    /// always the ways out somebody would choose, and a person hemmed in by
    /// water on three sides does not stand still because the gap is narrow.
    /// Behind is in the list too - running past the thing is a poor answer,
    /// and the scoring says so, but it beats being caught standing.
    pub(in crate::analytics) fn where_this_one_would_run(
        &self,
        remembers: &crate::agents::exploration::ExplorationKnowledge,
        from: (i32, i32, i32),
        away_from: (i32, i32),
    ) -> Option<(i32, i32, i32)> {
        let dx = from.0 - away_from.0;
        let dy = from.1 - away_from.1;
        let span = (((dx * dx + dy * dy) as f32).sqrt()).max(1.0);

        // **And when the thing is standing on you, any way is away.** Away
        // was worked out from where it stood, and from the very tile you are
        // on there is no away: all eight ways out came to nought, every
        // landing was the tile itself, and there was nowhere to run on open
        // ground. On one big-map seed that froze people 28,622 turns in a
        // year, mostly with a lion or a camel underfoot - and a frozen child
        // is a child its parent stands over, so four parents fought a lion
        // and died of it. Any one of the eight is as far from the thing as
        // another, so where to land is left to the scoring below. See
        // ISSUES_FOUND #308.
        let straight = if dx == 0 && dy == 0 {
            (1.0, 0.0)
        } else {
            (dx as f32 / span, dy as f32 / span)
        };

        // Straight away, then an eighth-turn either side, then a quarter,
        // and so round to behind. Listed nearest-to-away first, so that
        // where the scoring cannot separate two landings the one that was
        // asked about first wins.
        let ways = [0i32, 1, -1, 2, -2, 3, -3, 4].map(|eighths| {
            let (sin, cos) = (eighths as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            (
                straight.0 * cos - straight.1 * sin,
                straight.0 * sin + straight.1 * cos,
            )
        });

        let bolt = Self::HOW_FAR_A_FRIGHTENED_PERSON_GETS;
        let a_way_back = self.where_a_walk_gets_from((from.0, from.1), bolt + Self::A_WAY_ROUND);

        ways.iter()
            .filter_map(|(wx, wy)| {
                // The furthest this way goes. Getting clear is the point of
                // running, so a short bolt is a fallback and not a choice.
                (1..=bolt).rev().find_map(|paces| {
                    let landed = (
                        (from.0 as f32 + wx * paces as f32).round() as i32,
                        (from.1 as f32 + wy * paces as f32).round() as i32,
                        from.2,
                    );

                    let moved = landed.0 != from.0 || landed.1 != from.1;

                    (moved && a_way_back((landed.0, landed.1))).then_some(landed)
                })
            })
            .min_by(|one, other| {
                self.how_poor_a_way_out(remembers, from, away_from, *one)
                    .partial_cmp(&self.how_poor_a_way_out(remembers, from, away_from, *other))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    }

    /// How far out of their way a runner will go to get back to where they
    /// bolted from: see `where_a_walk_gets_from`.
    pub(in crate::analytics) const A_WAY_ROUND: i32 = 16;

    /// The ground a walk from `from` reaches without going further than
    /// `reach` from it, as a question: can this cell be walked back from?
    ///
    /// **A bolt may not clear a river it cannot walk back over.** A frightened
    /// person used to run over whatever was in the way, water included, and
    /// the landing only had to open onto 256 cells of ground: whatever was
    /// after them was on the other bank, and stopping every bolt at the water
    /// measured a fifteenth fewer person-days over sixteen worlds (#295). On
    /// scattered ground a river was a tile or two and the way back was a few
    /// paces round it. On smooth country a river runs for kilometres, and
    /// some close on themselves round an island with no ford. Ten of a people
    /// put down on such an island bolted off it and dug their pits on the far
    /// bank; the two who did not, and one who bolted back, walked at the
    /// water for days on the way to those pits and starved (#317).
    ///
    /// So a runner lands only where they could walk back to where they stood,
    /// going no further than `reach` from it. A river with a way round inside
    /// that is still a river between you and the wolves. It also keeps
    /// anybody off the rock in the sea that #295 found.
    pub(in crate::analytics) fn where_a_walk_gets_from(
        &self,
        from: (i32, i32),
        reach: i32,
    ) -> impl Fn((i32, i32)) -> bool {
        let side = 2 * reach + 1;
        let mut reached = vec![false; (side * side) as usize];
        let slot = move |at: (i32, i32)| -> Option<usize> {
            let (x, y) = (at.0 - from.0 + reach, at.1 - from.1 + reach);
            (x >= 0 && y >= 0 && x < side && y < side).then(|| (y * side + x) as usize)
        };
        if let Some(i) = slot(from) {
            reached[i] = true;
        }
        let mut to_look_at = std::collections::VecDeque::from([from]);
        while let Some(here) = to_look_at.pop_front() {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let next = (here.0 + dx, here.1 + dy);
                let Some(i) = slot(next) else { continue };
                if !reached[i] && self.is_passable_tile(next.0, next.1) {
                    reached[i] = true;
                    to_look_at.push_back(next);
                }
            }
        }
        move |at| slot(at).is_some_and(|i| reached[i])
    }

    /// What is wrong with running that way.
    ///
    /// Two things, and they pull against each other: what this one remembers
    /// happening where it would land, and how much ground it puts between
    /// itself and the thing. Running headlong into the wood where the pack
    /// lives is how somebody gets away from one animal and into four.
    pub(in crate::analytics) fn how_poor_a_way_out(
        &self,
        remembers: &crate::agents::exploration::ExplorationKnowledge,
        from: (i32, i32, i32),
        away_from: (i32, i32),
        landed: (i32, i32, i32),
    ) -> f32 {
        let bad = remembers.how_bad_is_it_there(
            crate::world::Position::new(landed.0, landed.1),
            self.current_turn,
        );

        let off = |where_it_is: (i32, i32)| {
            let dx = (where_it_is.0 - away_from.0) as f32;
            let dy = (where_it_is.1 - away_from.1) as f32;
            (dx * dx + dy * dy).sqrt()
        };

        let gained =
            (off((landed.0, landed.1)) - off((from.0, from.1))) / Self::HOW_FAR_A_FRIGHTENED_PERSON_GETS as f32;

        bad - Self::WHAT_GETTING_CLEAR_IS_WORTH * gained.clamp(-1.0, 1.0)
    }

    /// What a full bolt's worth of ground is worth against a place somebody
    /// remembers going badly.
    ///
    /// Less than the worst thing that can be remembered and more than the
    /// least, which is the whole of what it has to be: a wood a man was
    /// mauled in is not worth running into to gain nineteen paces, and a
    /// field he once went hungry in is not worth staying put for.
    pub(in crate::analytics) const WHAT_GETTING_CLEAR_IS_WORTH: f32 = 0.5;

    /// What share of what an agent has left counts as having got off lightly
    pub(in crate::analytics) const A_SCRATCH: f32 = 0.25;

    /// Feel about whatever is standing between an agent and what it needs.
    ///
    /// The specification, in two questions. Does a thing threaten my ability
    /// to satisfy my drives - and if so, can I fight it? Did a thing prevent
    /// it - and if so, can I fight *that*? Where the answer is yes it comes
    /// out as anger and the agent stands its ground; where it is no it comes
    /// out as fear and the agent goes.
    ///
    /// `ThreatAssessment` has always turned coping potential into one or the
    /// other, and `respond_to_threat` has always called it. What was missing
    /// was anything to call `respond_to_threat` except the resolution of a
    /// blow that had already landed: a wolf ten paces off and closing
    /// produced no feeling at all until it bit somebody. Measured over three
    /// worlds, mean fear ran at 0.01 to 0.06 and mean anger at exactly zero,
    /// and not one agent in a hundred and seventy ever reached the 0.6 that
    /// `should_flee` wants - so the branch of `generate_action` that lets an
    /// agent run or fight never once fired.
    pub(in crate::analytics) fn feel_about_what_stands_in_the_way(&mut self) {
        // What is out there, and how much of a match each one is
        self.what_menaces = self
            .world
            .animals
            .get_all()
            .iter()
            .filter(|animal| animal.is_alive() && !animal.is_domesticated)
            .filter_map(|animal| {
                let species = self.world.animals.get_species(&animal.species_id)?;

                let temper = species.behavior.how_much_it_menaces_you();
                if temper <= 0.0 || species.attack_damage <= 0.0 {
                    return None;
                }

                // **Only what strikes menaces anybody.** An elk or a cow
                // never strikes anybody of its own accord, and a man
                // frightened of a mammoth, with a loved one two paces from
                // it, stood over them and fought it, at forty a blow (#327).
                // A beast that keeps its ground does strike, but only
                // somebody who walks into it, so it menaces only somebody
                // about to.
                let hunts = Self::a_hunter(species);
                let charges = Self::would_it_charge(species);
                if !hunts && !charges {
                    return None;
                }

                let condition = (animal.current_health / species.health.max(1.0)).clamp(0.0, 1.0);
                let menace = (species.attack_damage / 20.0).clamp(0.1, 2.0) * temper;

                Some(crate::analytics::Menace {
                    at: (animal.position.0, animal.position.1),
                    strength: condition * menace,
                    name: species.name.clone(),
                    species: animal.species_id.clone(),
                    damage: species.attack_damage,
                    only_takes_the_small: Self::too_small_for_the_grown(species) && !charges,
                    reach: if hunts {
                        Self::CLOSE_ENOUGH_TO_WORRY_ABOUT
                    } else {
                        Self::NEAR_ENOUGH_TO_BE_WARY_OF_IT
                    },
                })
            })
            .collect();

        for at in 0..self.population.agents.len() {
            self.feel_again_about_what_is_round(at);
            self.get_used_to_what_is_round(at);
        }
    }

    /// How much a half hour beside a kind of beast that does no harm takes
    /// off the fright of it: a little, so that a stranger is still frightening
    /// for a day, and something that has been about all week without touching
    /// anybody is hardly noticed.
    const GETTING_USED_TO_IT: f32 = 0.016;

    /// The most anybody gets used to anything that can kill them.
    const AS_USED_TO_IT_AS_ANYBODY_GETS: f32 = 0.95;

    /// And how much of that is lost for every half hour it is not about,
    /// which is about half of it in a month.
    const OUT_OF_THE_HABIT: f32 = 0.0005;

    /// Once a half hour: what is about and has done no harm counts for a
    /// little less, and what is not about is slowly forgotten.
    pub(in crate::analytics) fn get_used_to_what_is_round(&mut self, at: usize) {
        let Some(agent) = self.population.agents.get_mut(at) else {
            return;
        };
        if !agent.state.is_alive {
            return;
        }
        let (x, y, _) = agent.state.position;
        let grown = agent.state.years_old() >= Self::TOO_BIG_FOR_A_SMALL_HUNTER;
        let about: std::collections::BTreeSet<&String> = self
            .what_menaces
            .iter()
            .filter(|menace| !(grown && menace.only_takes_the_small))
            .filter(|menace| {
                (menace.at.0 - x).abs().max((menace.at.1 - y).abs()) <= menace.reach
            })
            .map(|menace| &menace.name)
            .collect();

        for kind in &about {
            let used_to = agent.familiar_with.entry((*kind).clone()).or_insert(0.0);
            *used_to = (*used_to + (1.0 - *used_to) * Self::GETTING_USED_TO_IT)
                .min(Self::AS_USED_TO_IT_AS_ANYBODY_GETS);
        }
        agent.familiar_with.retain(|kind, used_to| {
            if !about.contains(kind) {
                *used_to *= 1.0 - Self::OUT_OF_THE_HABIT;
            }
            *used_to > 0.01
        });
    }

    /// The same, for one person, against the beasts as they stand this half
    /// hour.
    ///
    /// Asked at the start of the half hour for everybody, and again at each
    /// person's own decision: somebody who has walked since the half hour
    /// began may have walked into sight of something, and the minute clock
    /// is for exactly that.
    pub(in crate::analytics) fn feel_again_about_what_is_round(&mut self, at: usize) {
        let Some(agent) = self.population.agents.get_mut(at) else {
            return;
        };
        if !agent.state.is_alive {
            return;
        }

        let (x, y, _) = agent.state.position;
        let grown = agent.state.years_old() >= Self::TOO_BIG_FOR_A_SMALL_HUNTER;

        // And only one that could take this one: an eagle takes a child and
        // not a man, and a man squaring up to an eagle is fighting the air.
        let closing: Vec<(f32, &String)> = self
            .what_menaces
            .iter()
            .filter(|menace| !(grown && menace.only_takes_the_small))
            .filter_map(|menace| {
                let ((hx, hy), strength, what) = (menace.at, menace.strength, &menace.name);
                // Less of a fright for being familiar; see `familiar_with`.
                let strength =
                    strength * (1.0 - agent.familiar_with.get(what).copied().unwrap_or(0.0));
                let paces = (hx - x).abs().max((hy - y).abs());
                if paces > menace.reach {
                    return None;
                }

                let nearness = 1.0 - (paces as f32 / (menace.reach as f32 + 1.0));

                Some((strength * nearness, what))
            })
            .collect();

        let worst = closing
            .iter()
            .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(_, what)| (*what).clone());

        match worst {
            Some(what) => {
                let all: Vec<f32> = closing.iter().map(|(strength, _)| *strength).collect();
                let pack = crate::agents::ThreatAssessment::a_pack_of(&all);

                agent.appraise_what_is_there(
                    pack,
                    crate::agents::EmotionSource::Creature(what),
                );
            }
            None => {
                agent.emotions.nothing_is_stalking_me();
            }
        }

        // **And whatever has just struck you is a threat, whatever you made
        // of it.** A confident adult could size up a boar as nothing to fear
        // or fight, and go on sizing it up so while it bit them: somebody
        // parched far from camp went on gathering and tilling and was struck
        // seven times in a half hour (#325). Struck within the half hour, by
        // a kind of thing still in sight, they are at least angry enough to
        // face it - or, in no state to face anything, afraid enough to go.
        let now = self.current_turn;
        let struck_by = agent
            .emotions
            .what_last_struck_me
            .clone()
            .filter(|_| {
                now.saturating_sub(agent.emotions.last_attack_turn)
                    <= crate::environment::seasons::MINUTES_PER_TURN
            });
        if let Some(crate::agents::EmotionSource::Creature(species)) = struck_by {
            let in_sight = self.what_menaces.iter().find(|menace| {
                menace.species == species
                    && (menace.at.0 - x).abs().max((menace.at.1 - y).abs())
                        <= Self::AS_FAR_AS_ANYBODY_SEES_A_BEAST
            });
            if let Some(menace) = in_sight {
                let face_it = agent.could_i_fight_at_all(menace.damage)
                    && agent.emotions.fear < crate::agents::EmotionState::TOO_FRIGHTENED_TO_STAND;
                agent.emotions.struck_by(
                    crate::agents::EmotionSource::Creature(menace.name.clone()),
                    face_it,
                );
            }
        }
    }
}
