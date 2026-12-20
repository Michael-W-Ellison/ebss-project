// src/analytics/wanting/mod.rs
//! Wanting: given a drive, what would answer it?
//!
//! This is the layer the whole model turns on, and until now it was scattered
//! through a sixteen-thousand-line file with no boundary at all - the ladder in
//! one place, what hunger asks for eight hundred lines further down, what the
//! errand machinery does with the answer three thousand lines after that.
//!
//! The ladder is here in this file. Everything below it is one question per
//! module, named for what it is about rather than for the drive that happens to
//! ask it, because more than one drive asks most of them:
//!
//! - [`food`] - hunger and thirst, the two that kill
//! - [`quarry`] - hunting and fishing
//! - [`ground`] - working the soil before there is anything on it to take
//! - [`store`] - putting by, and taking out again
//! - [`shelter`] - keeping warm and dry
//! - [`camp`] - whether to stay, and where to go instead
//! - [`errands`] - turning a want into a step somebody can actually take
//!
//! **Nothing in here does anything.** Every function answers a question and
//! hands the answer back; the doing is in [`crate::analytics::doing`] and the
//! order of a turn is in [`crate::analytics::turn`]. That separation is the
//! point of the boundary: a change to what hunger asks for cannot now quietly
//! change what eating does.
//!
//! The move was behaviour-neutral, and proved so: three seeds run six hundred
//! turns give byte-identical worlds either side of it.

pub mod afforded;
pub mod night;
pub mod goal;
pub mod strategy;
pub mod camp;
pub mod errands;
pub mod farmstead;
pub mod food;
pub mod ground;
pub mod herd;
pub mod journey;
pub mod quarry;
pub mod roles;
pub mod shelter;
pub mod store;
pub mod wounds;

use super::Simulation;
use crate::agents::practices::Circumstance;
use crate::core::DriveType;
use crate::environment::Action;

impl Simulation {
    /// Generate an action based on recent percepts (if high-salience percepts exist)
    /// Returns None if no percept warrants immediate action
    pub(in crate::analytics) fn generate_action_from_percepts(
        recent_percepts: &[(u32, crate::agents::sensory_processing::Percept)],
        agent_drives: &crate::core::DriveState,
        agent_position: (i32, i32, i32),
    ) -> Option<Action> {
        use crate::agents::sensory_processing::{Percept, calculate_salience};

        if recent_percepts.is_empty() {
            return None;
        }

        // Find the most salient recent percept
        let most_salient = recent_percepts.iter()
            .max_by(|(_, a), (_, b)| {
                let sal_a = calculate_salience(a, agent_drives);
                let sal_b = calculate_salience(b, agent_drives);
                sal_a.partial_cmp(&sal_b).unwrap_or(std::cmp::Ordering::Equal)
            });

        if let Some((_, percept)) = most_salient {
            let salience = calculate_salience(percept, agent_drives);

            // Only override drive-based actions if salience is high (> 0.7)
            if salience > 0.7 {
                match percept {
                    Percept::DangerDetected { threat_type: _, position, severity } => {
                        // High-priority: flee from danger
                        //
                        // Danger on the tile underfoot has no direction in it:
                        // `dx` and `dy` are both nought, so the flee target
                        // comes out as the agent's own position and the turn
                        // is spent walking nowhere. Somewhere - anywhere - is
                        // the answer to a thing you are standing on, and the
                        // branch below already knows how to pick one. See
                        // ISSUES_FOUND #234.
                        let underfoot = position
                            .is_some_and(|at| at.0 == agent_position.0 && at.1 == agent_position.1);

                        if let Some(danger_pos) = position.filter(|_| !underfoot) {
                            // Move away from danger position
                            let dx = agent_position.0 - danger_pos.0;
                            let dy = agent_position.1 - danger_pos.1;

                            // Normalize and extend to flee further
                            let distance = ((dx * dx + dy * dy) as f32).sqrt().max(1.0);
                            let flee_distance = (severity * 15.0) as i32;

                            let flee_x = agent_position.0 + ((dx as f32 / distance) * flee_distance as f32) as i32;
                            let flee_y = agent_position.1 + ((dy as f32 / distance) * flee_distance as f32) as i32;

                            return Some(Action::Move {
                                target: (flee_x, flee_y, agent_position.2),
                            });
                        } else {
                            // Unknown danger location - move to random safe spot
                            use rand::Rng;
                            let mut rng = crate::core::dice::roll();
                            let safe_x = agent_position.0 + rng.gen_range(-10..=10);
                            let safe_y = agent_position.1 + rng.gen_range(-10..=10);

                            return Some(Action::Move {
                                target: (safe_x, safe_y, agent_position.2),
                            });
                        }
                    }
                    Percept::ResourceDetected {  position, .. } => {
                        // High-salience resource (usually means high hunger/thirst)
                        // Move towards it - unless it is the ground underfoot.
                        //
                        // The sight and smell passes report what is at the
                        // agent's own feet along with everything else, and
                        // this answered every one of them with a walk. A walk
                        // to where you are standing costs the whole turn and
                        // returns *success*, so it was in no refusal tally
                        // anywhere: see the counter in `Simulation::walking`
                        // and ISSUES_FOUND #234.
                        //
                        // Standing aside rather than turning it into a
                        // `Gather`: this is the "follow your own nose" path,
                        // reached only when no drive had an answer, and a
                        // gather proposed here would not have been through
                        // `could_this_gather_come_to_anything`. The plan and
                        // the goal below get the turn instead.
                        if position.0 == agent_position.0 && position.1 == agent_position.1 {
                            return None;
                        }

                        return Some(Action::Move {
                            target: *position,
                        });
                    }
                    Percept::AgentDetected { agent_id,  .. } => {
                        // High-salience agent (usually means high social drive)
                        // Attempt social interaction
                        return Some(Action::Socialize {
                            target_agent_id: *agent_id,
                        });
                    }
                    _ => {
                        // Other percepts don't warrant action override
                        return None;
                    }
                }
            }
        }

        None
    }

    /// Find the nearest agent to use as a social interaction target
    /// Returns None if no suitable target is found
    pub(in crate::analytics) fn find_nearest_social_target(
        agent_id: uuid::Uuid,
        position: (i32, i32, i32),
        agents: &[(uuid::Uuid, (i32, i32, i32))],
    ) -> Option<uuid::Uuid> {
        agents
            .iter()
            .filter(|(id, _)| *id != agent_id) // Exclude self
            // Near enough to say it to. Without this the nearest person *on
            // the map* was the answer, however far off that was - see
            // `Simulation::WITHIN_TALKING_DISTANCE`.
            .filter(|(_, pos)| Self::near_enough_to_talk(position, *pos))
            .min_by_key(|(_, pos)| {
                let dx = (pos.0 - position.0).abs();
                let dy = (pos.1 - position.1).abs();
                dx + dy // Manhattan distance
            })
            .map(|(id, _)| *id)
    }

    /// Resolve a nil UUID in an action to an actual nearby agent
    pub(in crate::analytics) fn resolve_action_target(
        action: Action,
        agent_id: uuid::Uuid,
        position: (i32, i32, i32),
        nearby_agents: &[(uuid::Uuid, (i32, i32, i32))],
    ) -> Action {
        match action {
            Action::Socialize { target_agent_id } if target_agent_id.is_nil() => {
                if let Some(target) = Self::find_nearest_social_target(agent_id, position, nearby_agents) {
                    Action::Socialize { target_agent_id: target }
                } else {
                    // No nearby agents, fall back to waiting
                    Action::Wait
                }
            }
            Action::ShareInformation { target_agent_id } if target_agent_id.is_nil() => {
                if let Some(target) = Self::find_nearest_social_target(agent_id, position, nearby_agents) {
                    Action::ShareInformation { target_agent_id: target }
                } else {
                    Action::Wait
                }
            }
            Action::Mate { target_agent_id } if target_agent_id.is_nil() => {
                if let Some(target) = Self::find_nearest_social_target(agent_id, position, nearby_agents) {
                    Action::Mate { target_agent_id: target }
                } else {
                    Action::Wait
                }
            }
            other => other, // Return unchanged
        }
    }

    /// How much a gift counts for, beside telling and talking, for somebody
    /// of no particular leaning with something to give. Above them, because a
    /// gift says more; not so far above that a gossip still hands things over
    /// before saying anything.
    pub(in crate::analytics) const WHAT_A_GIFT_WEIGHS: f32 = 1.5;

    /// How much readier to take than to trade somebody has to be before they
    /// look at taking first.
    pub(in crate::analytics) const SOONER_TAKE_THAN_TRADE: f32 = 1.5;

    /// Which of the ways open to a want this one goes about it by.
    ///
    /// Each way's own weight (nought where it cannot be done here) times how
    /// readily this person reaches for it (`TraitSet::how_readily_i`), and one
    /// drawn in proportion: what somebody is like tilts what they do without
    /// deciding it outright, so a kind man still sometimes just talks.
    pub(in crate::analytics) fn the_way_this_one_goes_about_it(
        agent: &crate::agents::Agent,
        ways: &[(crate::core::traits::AWay, f32)],
    ) -> crate::core::traits::AWay {
        use rand::Rng;
        let weighed: Vec<(crate::core::traits::AWay, f32)> = ways
            .iter()
            .map(|(way, open)| (*way, open * agent.traits.how_readily_i(*way)))
            .collect();
        let total: f32 = weighed.iter().map(|(_, weight)| weight).sum();
        let mut roll = crate::core::dice::roll().gen::<f32>() * total;
        for (way, weight) in &weighed {
            if roll < *weight {
                return *way;
            }
            roll -= weight;
        }
        weighed.last().map(|(way, _)| *way).unwrap_or(crate::core::traits::AWay::Talk)
    }

    /// Generate an action based on drive type and position
    pub(in crate::analytics) fn generate_action_for_drive(drive_type: DriveType, position: (i32, i32, i32)) -> Action {
        use rand::Rng;
        let mut rng = crate::core::dice::roll();

        // Map drive type to a representative action
        match drive_type {
            DriveType::Hunger => Action::Eat { food_type: "generic".to_string() },
            DriveType::Thirst => Action::Gather { resource_type: "water".to_string() },
            DriveType::Rest => Action::Sleep { duration: 10 },
            DriveType::Shelter => Action::Gather { resource_type: "hides".to_string() },
            // Building with nothing to build from is the commonest wasted
            // turn in the model - the drive path above checks the pack first.
            // A trip out for timber is what this falls back to.
            DriveType::Construction => Action::Gather { resource_type: "wood".to_string() },
            DriveType::Industry => Action::Gather { resource_type: "generic".to_string() },
            // Answered by going to the children, which needs to know where
            // they are - see `protective_action`. On its own it comes to
            // waiting where they last were.
            DriveType::Protection => Action::Wait,
            DriveType::Curiosity => {
                // Explore by moving to a random distant location
                let target_x = position.0 + rng.gen_range(-20..=20);
                let target_y = position.1 + rng.gen_range(-20..=20);
                Action::Move { target: (target_x, target_y, position.2) }
            },
            DriveType::Social => {
                // 50% chance to share information, 50% to socialize
                if rng.gen_bool(0.5) {
                    Action::ShareInformation { target_agent_id: uuid::Uuid::nil() }
                } else {
                    Action::Socialize { target_agent_id: uuid::Uuid::nil() }
                }
            },
            DriveType::Utility => Action::Craft { item_type: "spear".to_string() },
            // Putting something by needs something to put by, which this
            // ladder cannot see - the drive path above names a real thing out
            // of the agent's own pack. A trip out is the honest fallback.
            DriveType::Preparedness => Action::Gather { resource_type: "wood".to_string() },
            DriveType::Sustenance => Action::Gather { resource_type: "food".to_string() },
            // The fear drive, when the branch above could name neither the
            // thing nor anywhere to get behind: put ground between yourself
            // and where you are.
            DriveType::Safety => {
                let target_x = position.0 + rng.gen_range(-5..=5);
                let target_y = position.1 + rng.gen_range(-5..=5);
                Action::Move { target: (target_x, target_y, position.2) }
            },
            // The anger drive. It has no fallback worth the name: turning
            // round is something you do to a particular thing, and if the
            // branch above could not find the thing there is nothing here to
            // be angry at. Standing still is the honest answer, and it is
            // what stops this becoming a man swinging at the air.
            DriveType::Aggression => Action::Wait,
            // Proposing to whoever is nearest is how Mate came to be a fifth
            // of everything a settlement did and to fail 99.9% of the time.
            // The drive path above finds somebody who could actually have a
            // child and whom this agent trusts.
            DriveType::Reproduction => Action::Wait,
            DriveType::Luxury => Action::Gather { resource_type: "luxury".to_string() },
        }
    }

    /// Generate an action based on an active goal
    pub(in crate::analytics) fn generate_action_for_goal(
        goal: &crate::core::goals::Goal,
        position: (i32, i32, i32),
        _fallback_drive: DriveType,
    ) -> Option<Action> {
        use crate::core::goals::{InternalGoal, ExternalGoal};
        use crate::core::EmotionType;

        // Check if it's an internal goal
        if let Some(internal) = &goal.internal {
            match internal {
                InternalGoal::IncreaseEmotion(emotion_type, _target) => {
                    // Map emotions to actions that satisfy them
                    match emotion_type {
                        EmotionType::Happiness => Some(Action::Socialize { target_agent_id: uuid::Uuid::nil() }),
                        EmotionType::Curiosity => Some(Action::Move {
                            target: (position.0 + 10, position.1 + 10, position.2)
                        }),
                        _ => None,
                    }
                },
                InternalGoal::DecreaseEmotion(emotion_type, _target) => {
                    match emotion_type {
                        EmotionType::Fear => Some(Action::SeekShelter),
                        EmotionType::Anger => Some(Action::Sleep { duration: 10 }),
                        EmotionType::Sadness => Some(Action::Socialize { target_agent_id: uuid::Uuid::nil() }),
                        _ => None,
                    }
                },
                InternalGoal::MaintainWellBeing(_threshold) => {
                    Some(Action::Sleep { duration: 10 })
                },
                InternalGoal::ReduceStress => {
                    Some(Action::Sleep { duration: 10 })
                },
                InternalGoal::SeekEntertainment => {
                    Some(Action::Socialize { target_agent_id: uuid::Uuid::nil() })
                },
            }
        // Check if it's an external goal
        } else if let Some(external) = &goal.external {
            match external {
                ExternalGoal::OwnHouse => {
                    Some(Action::Build {
                        structure_type: "house".to_string(),
                        position,
                    })
                },
                ExternalGoal::StockHouseFood(_amount) => {
                    Some(Action::Gather { resource_type: "food".to_string() })
                },
                ExternalGoal::ContributeFoodToStorehouse(amount) => {
                    Some(Action::Store {
                        item_type: "food".to_string(),
                        amount: *amount,
                    })
                },
                ExternalGoal::ObtainProtection => {
                    Some(Action::Craft { item_type: "leatherarmor".to_string() })
                },
                ExternalGoal::CraftItem(item_name) => {
                    Some(Action::Craft { item_type: item_name.clone() })
                },
                ExternalGoal::BuildStructure(structure_name) => {
                    Some(Action::Build {
                        structure_type: structure_name.clone(),
                        position,
                    })
                },
                ExternalGoal::GatherResource(resource_name, _amount) => {
                    Some(Action::Gather { resource_type: resource_name.clone() })
                },
                ExternalGoal::LearnSkill(skill_name) => {
                    // Learning happens through practice - map skill to relevant action
                    let skill_lower = skill_name.to_lowercase();
                    if skill_lower.contains("mining") {
                        Some(Action::Gather { resource_type: "stone".to_string() })
                    } else if skill_lower.contains("woodcutting") || skill_lower.contains("carpentry") {
                        Some(Action::Gather { resource_type: "wood".to_string() })
                    } else if skill_lower.contains("crafting") || skill_lower.contains("metalworking") {
                        Some(Action::Craft { item_type: "tool".to_string() })
                    } else if skill_lower.contains("construction") || skill_lower.contains("masonry") {
                        Some(Action::Build { structure_type: "structure".to_string(), position })
                    } else if skill_lower.contains("farming") || skill_lower.contains("herbalism") {
                        Some(Action::Gather { resource_type: "food".to_string() })
                    } else if skill_lower.contains("cooking") || skill_lower.contains("smelting") {
                        Some(Action::Craft { item_type: "processed".to_string() })
                    } else if skill_lower.contains("hunting") || skill_lower.contains("combat") || skill_lower.contains("archery") {
                        Some(Action::Hunt { animal_id: uuid::Uuid::nil(), weapon: None })
                    } else if skill_lower.contains("fishing") {
                        Some(Action::Gather { resource_type: "fish".to_string() })
                    } else if skill_lower.contains("social") {
                        Some(Action::Socialize { target_agent_id: uuid::Uuid::nil() })
                    } else if skill_lower.contains("navigation") {
                        Some(Action::Explore { direction: (1, 0, 0) })
                    } else {
                        // Default: generic crafting to practice skills
                        Some(Action::Craft { item_type: "practice".to_string() })
                    }
                },
                ExternalGoal::FormRelationship(_relationship_type) => {
                    Some(Action::Socialize { target_agent_id: uuid::Uuid::nil() })
                },
                ExternalGoal::CompleteJob(_job_name) => {
                    // Jobs are complex, fall back to drive-based action
                    None
                },
                ExternalGoal::ContributeMaterialsToStorehouse(amount) => {
                    Some(Action::Store {
                        item_type: "resource".to_string(),
                        amount: *amount,
                    })
                },
                ExternalGoal::EnsureToolsAvailable(_count) => {
                    Some(Action::Craft { item_type: "spear".to_string() })
                },
            }
        } else {
            // Goal has neither internal nor external set (shouldn't happen)
            None
        }
    }

    /// What an agent does when nothing has frightened it, in order:
    ///
    /// 1. stay alive - eat, drink, sleep
    /// 2. put on or make clothing, if it can be done where it stands
    /// 3. get out of the weather
    /// 4. cook what it is carrying
    /// 5. go after an animal, for the meat or the skin
    /// 6. go and get the material to clothe itself
    /// 7. act on something it can see or smell
    /// 8. carry on with a plan
    /// 9. work towards a goal
    /// 10. whatever its most pressing drive suggests
    /// What an agent does, when nothing has frightened or angered it.
    ///
    /// This used to be thirteen fixed priorities with the drives consulted at
    /// the thirteenth, which meant the drives decided almost nothing: seventy-
    /// nine per cent of everything a settlement did was foraging chosen off
    /// the ladder before a drive was ever asked, and `Action::Build` and
    /// `Action::Socialize` were chosen zero times in seven hundred and
    /// seventy-seven agent-lives. Giving every agent a personality changed
    /// nothing measurable for the same reason: personality reaches the drives,
    /// and the drives reached nothing.
    ///
    /// It is the other way round now. Two things pre-empt, because they are
    /// emergencies rather than wants; after that the needs are ranked by how
    /// hard each is pressing - see `Agent::how_hard_it_presses` - and the
    /// first that can actually be answered here and now takes the turn.
    pub(in crate::analytics) fn generate_non_emotional_action(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> (Action, bool) {
        // A child of one's own in trouble. Not a want: a parent goes, and the
        // Protection *drive* underneath is a tertiary disposition that waits
        // its turn like anything else.
        if let Some(action) = self.protective_action(agent, agent_position) {
            return (action, false);
        }

        // And a beast settled on the camp's ground, which those about could
        // drive off together (#377). Not a want either: nobody gets on with
        // their evening with a boar lying by the fire.
        if let Some(action) = self.a_beast_on_our_ground(agent, agent_position) {
            return (action, false);
        }

        // A child of one's own that is hungry, and food to spare in the pack.
        //
        // Not a want either, and the ordinary counterpart of the sacrifice
        // override in `each_one`: that one waits until somebody is starving
        // and hands over food the giver needs itself. This is what a parent
        // does long before that, and nothing did it - a child in this model
        // foraged for itself from the day it could walk or went without.
        if let Some(to) = self.a_child_of_mine_to_feed(agent, agent_position) {
            return (Action::GiveTo { to }, false);
        }

        // And anybody at all standing here with nothing to eat, when there is
        // more than a day's food in this pack. Not only one's own: a band
        // feeds the man beside it. See
        // `somebody_beside_me_with_nothing_to_eat`.
        if let Some(to) = self.somebody_beside_me_with_nothing_to_eat(agent, agent_position) {
            return (Action::GiveTo { to }, false);
        }

        // And somebody too young to be this far from anybody grown, heading
        // back. `LifeStage` has described the three bands of this in prose
        // since the lifecycle was written and nothing ever read them: with a
        // parent under six, in sight of one under eleven, an errand's walk
        // under sixteen. It sits below fear, which is right - a frightened
        // child runs first - and above every want, which is also right.
        if let Some(action) = self.keeping_close_to_somebody_grown(agent, agent_position) {
            return (action, false);
        }

        // Before that: a body eating into its own reserve, with a store it can
        // find.
        //
        // The shelter override below outranks every drive there is, Hunger
        // included, and it fires on `needs_shelter` - being cold at all - so
        // from the first frost it answers the turn for everybody, for ever.
        // Measured over the 103,498 turns taken by a body under a quarter of
        // its reserve: **the store branch has an answer ready in 72.1% of
        // them, and what those bodies actually do is SeekShelter 44.7% and
        // Eat 0.4%.**
        //
        // Narrowing the override itself was tried before the memory fix of
        // #176 and made things worse - see the note below it, which is kept.
        // That result does not carry, because its premise is gone: at the time
        // **0.6% of those bodies could remember where a store was**, so taking
        // the turn off shelter only freed it to wander to a bare hedgerow.
        // With `SpatialMemoryType::Storage` no longer forgotten in an
        // afternoon, 75.6% of them now know where a store is and the distances
        // they remember match the real pits almost exactly.
        //
        // So this is not a weakening of the shelter rule; it is a narrow
        // exception to it, on the drive hierarchy's own terms - "rank the
        // primary drives by how fast each would kill". A man merely cold and
        // fed still goes to the roof. A man a few days from starving, who
        // knows where the food is, goes and gets it.
        // The pack first, then the store. Somebody with supper about them does
        // not open the larder for more of it - he eats what he has, which is
        // the ladder this whole line of work is about and is `food_action`'s
        // job a few lines down.
        //
        // Without this the override sent a man standing on a pit to `PickUp`
        // every turn whether or not he had anything to eat and whether or not
        // his pack could take another handful, and the executor refused him:
        // **168,915 refusals of "No room in the pack for what is in the
        // store", 76.5% of every refusal in the model.** A decision that
        // promises what the executor will not do is the fault this project
        // keeps finding, and it is worse when the decision sits above every
        // drive there is.
        //
        // Something to eat is also a whole fish or joint that comes apart in
        // the hands: `Eat` tears it (#300), and nothing reaches `Eat` that is
        // not offered it (#301). These two overrides asked only whether
        // anything in the pack was edible as it stood, and sent somebody with
        // three whole fish and no knife to the store instead, every turn,
        // until the reserve ran out (#411).
        let something_to_eat = agent.has_edible_food() || agent.could_pull_apart_by_hand();
        if Self::is_the_body_eating_itself(agent) && !something_to_eat {
            if let Some(from_the_store) = self.something_out_of_the_store(agent, agent_position) {
                return (from_the_store, false);
            }
        }

        // And somebody hungry eats before he huddles.
        //
        // The line above waits for the last quarter of the reserve, and in the
        // hungry gap everybody is cold every turn - so above that line the
        // override below took every turn a body had, and it took them from a
        // man with supper in his pack as readily as from one with nothing.
        // Eating is a turn and it can be done under a roof; the cold does not
        // go away while he waits. Traced through a settlement's winter after
        // the rot was taken out of its packs (#252): a man on 28% of his
        // reserve walked to a pit, arrived, and was sent to the roof before he
        // could lift anything out of it, turn after turn, until the line
        // above caught him three days from the end.
        //
        // So a body whose hunger is up eats what it carries, or, with nothing
        // to eat, gets something out of a store it knows of - the store's own
        // rules still decide whether it is the season for opening it - and
        // only then goes in out of the cold. See ISSUES_FOUND #252.
        let hungry = agent
            .drives
            .get(DriveType::Hunger)
            .is_some_and(|hunger| hunger.is_active());
        if hungry && agent.state.physiology.room_for_another_mouthful() {
            if something_to_eat {
                return (
                    Action::Eat {
                        food_type: "generic".to_string(),
                    },
                    false,
                );
            }
            if let Some(from_the_store) = self.something_out_of_the_store(agent, agent_position) {
                return (from_the_store, false);
            }
        }

        // And freezing, where there is a roof within reach.
        //
        // *Freezing*, not cold. This asked `needs_shelter`, which is
        // `is_critical() || !active_exposures.is_empty()` - that is, being cold
        // at all - and it sits above every drive there is, Hunger included. In
        // winter every agent is cold every turn, so from the first frost this
        // line answered the turn for everybody, for ever, and **the Hunger
        // drive was never reached again**.
        //
        // Measured over eight seeded world-years, over the 204,003 turns taken
        // by a body under a quarter of its reserve: the hunger drive was
        // active in 97.7% of them and `food_action` had an answer ready in
        // **83.5%**. What those bodies actually did was Move 49.3% and
        // SeekShelter 34.7%. **They ate in 0.2%.** Every settlement emptied
        // between day 315 and day 350 with food still in the ground.
        //
        // Narrowing it to `is_critical` was tried and is **not** kept. Over 32
        // seeded worlds it moved SeekShelter from 34.7% of a thin body's turns
        // to 16.5% and did not move Eat at all - it stayed at 0.2% - while the
        // weather went from 18.5% of deaths to 23.6% and person-days fell
        // 98,769 to 94,879. The override is not what stands between a starving
        // man and his supper; being unable to reach the store is. Left as it
        // was, with the measurement recorded so nobody spends the afternoon on
        // it again.
        //
        // **Tried again at #228 and at #233, and it is still not kept - but
        // not for the reason #228 gave, which was wrong and is corrected
        // here.**
        //
        // #228 narrowed it to `is_too_cold` on **one seed** and recorded
        // births 1 to 0 and `ready to breed` 368 to 6 as a result. It is not
        // one: `needs_shelter` and `is_too_cold` are measured at **28.3% of
        // gap person-turns each - the same turns** - so that ablation barely
        // changed when this fires at all, and a birth count of one falling to
        // nought on a single settlement is a coin. Do not cite those numbers.
        //
        // What #233 measured instead, over six seeded settlement-years:
        // skipping this override for somebody **already under shelter** -
        // which is what the Shelter drive below has always done - costs a
        // settlement. Emptied 0 of 6 to 1 of 6, births 8 to 7, person-turns
        // flat. So it is reverted, and the oddity it was aimed at is recorded
        // rather than fixed: a roof is within half a pace on 97.6% of those
        // turns and the agent is already under one on 24.1% of them, so
        // almost every `SeekShelter` is a huddle rather than a walk - and
        // since `needs_shelter` reads the exposure *list*, which hypothermia
        // sits on for as long as the body is cold, the action cannot end the
        // condition that chose it. See ISSUES_FOUND #233.
        if agent.needs_shelter() && self.nearest_shelter_from(agent_position).is_some() {
            return (Action::SeekShelter, false);
        }

        // And chilly, with a coat to pull on or the makings of one about him.
        // See `dressing_on_the_spot`.
        if let Some(dressing) = Self::dressing_on_the_spot(agent) {
            return (dressing, false);
        }

        // Everything else the agent wants, in the order it wants it
        let mut ranked: Vec<(DriveType, f32)> = DriveType::all()
            .into_iter()
            .map(|drive_type| (drive_type, agent.how_hard_it_presses(drive_type)))
            .filter(|(_, pressing)| *pressing > 0.0)
            .collect();

        ranked.sort_by(|a, b| {
            b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal)
        });

        // What the world is doing, once, for the whole of this turn's
        // deliberation: every drive's answer is judged against the same
        // afternoon.
        let here = self.what_it_is_like_here(agent, agent_position);

        for (drive_type, _) in ranked {
            if let Some(action) =
                self.how_this_agent_answers(drive_type, agent, agent_position, &here)
            {
                // And before setting out on it: is there a need that outranks
                // this one and will start asking before it is finished? If so,
                // that need is answered now, and this is taken up afterwards
                // with a clear run at it. See `what_will_not_wait_for`.
                if let Some(sooner) =
                    self.what_this_will_not_outlast(agent, agent_position, drive_type, &action, &here)
                {
                    return (sooner, false);
                }

                return (action, false);
            }
        }

        // Nothing is pressing and nothing is wanted, which is when an agent
        // gets to follow its own nose: what it has just noticed, then what it
        // had planned, then what it was working towards.
        let recent_percepts: Vec<(u32, crate::agents::sensory_processing::Percept)> =
            agent.recent_percepts.iter().cloned().collect();

        // Not something just noticed on the far bank, either (#323), nor in
        // the water at the walker's feet (#324)
        if let Some(percept_action) = Self::generate_action_from_percepts(
            &recent_percepts,
            &agent.drives,
            agent_position,
        )
        .filter(|action| self.can_this_be_got_to(agent_position, action))
        {
            return (percept_action, false);
        }

        if agent.should_execute_plan() {
            if let Some(plan_action) = agent.get_plan_action() {
                return (plan_action, true);
            }
        }

        if let Some(goal) = agent.goals.highest_priority_goal() {
            let fallback_drive = agent
                .what_presses_hardest()
                .unwrap_or(DriveType::Curiosity);

            // Not a gather of food this one can neither carry nor eat.
            // Stocking the house with food is a goal hunger sets, and it
            // outlives the hunger: fed, with a pack of food and tools and
            // nothing to set down, they were sent to the bush, refused, and
            // sent again, 1,107 times in one day by one person (#459).
            let comes_to_nothing = |action: &Action| match action {
                Action::Gather { resource_type } => self
                    .population
                    .agents
                    .iter()
                    .position(|them| them.id == agent.id)
                    .is_some_and(|index| self.would_this_gather_come_to_nothing(index, resource_type)),
                _ => false,
            };
            if let Some(goal_action) =
                Self::generate_action_for_goal(&goal, agent_position, fallback_drive)
                    .filter(|action| !comes_to_nothing(action))
            {
                return (goal_action, false);
            }
        }

        // **A turn nobody wanted, spent on something that will be wanted.**
        //
        // Layer 2's one goal that nothing else asks: water about him, and not
        // only water in him. Last of all, so it can never displace a pressing
        // need - a goal that outranks a drive is a drive, and this layer is
        // not for making more of those. See `wanting::goal`.
        if let Some(topping_up) = self.top_up_before_you_need_it(agent, agent_position) {
            return (topping_up, false);
        }

        (Action::Wait, false)
    }

    /// How this agent would go about answering that need, if it can at all.
    ///
    /// `None` means this particular need has no answer available here and now -
    /// a wish to build with nowhere to build, a wish for company with nobody
    /// about - and the turn passes to whatever is pressing next. That is the
    /// part the old ladder could not do: it had one fixed order for everybody
    /// and no way for a need to stand aside.
    pub(in crate::analytics) fn how_this_agent_answers(
        &self,
        drive_type: DriveType,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
        here: &[Circumstance],
    ) -> Option<Action> {
        // "When an action fails to satisfy a drive, its odds of repeating
        // should decrease. Inversely, when an action satisfies a drive, its
        // odds of repeating should increase."
        //
        // Every attempt has been recorded against the particular thing tried
        // since `Lessons` was written, and nothing but hunting ever read it
        // back. So a settlement that could not put a roof up went on trying
        // to for fifteen thousand turns, and one whose thirsty men were
        // nowhere near water asked for it a hundred and thirty thousand times.
        //
        // A drive that offers something this agent has learned does not work
        // stands aside and lets the next drive have the turn. It is a
        // slackening rather than a ban - see `Lessons::NEVER_QUITE_GIVES_UP` -
        // so a man who has failed at something forty times still tries it now
        // and again, which is how he finds out the world has changed.
        let answer = self.what_this_drive_offers(drive_type, agent, agent_position)?;

        // And judged where it stands, not in the abstract. What an agent has
        // worked out about the circumstances moves this either way: a thing
        // that mostly fails is still worth doing on the afternoon it works,
        // and a thing that mostly pays is not worth doing on the afternoon it
        // does not - see `Lessons::how_likely_to_try_this_here`. Where the
        // agent has worked out nothing, which is every agent to begin with,
        // this is exactly the flat belief it was before.
        // And a gather with nothing to gather is refused before the turn is
        // spent on it rather than after - see
        // `could_this_gather_come_to_anything`.
        if let Action::Gather { resource_type } = &answer {
            if !self.could_this_gather_come_to_anything(agent, agent_position, resource_type) {
                return None;
            }
        }

        // And so does a walk to somewhere there is no way to, before it is
        // refused at the water's edge (#323).
        if !self.can_this_be_got_to(agent_position, &answer) {
            return None;
        }

        if agent
            .lessons
            .will_try_this_here(&crate::agents::Agent::what_was_tried(&answer), here)
        {
            Some(answer)
        } else {
            None
        }
    }


    /// Whether this is somewhere this one could walk to, if it is a walk at
    /// all.
    ///
    /// The far bank of a river is in sight and in mind, and many decisions
    /// pick a place without asking what is known to be there: a day's trip to
    /// the best ground, somewhere to meet, a step out of curiosity. Each such
    /// walk was refused at the start (#321) and then decided again, and on one
    /// world that was 680 turns a year. Asked here, where a decision is still
    /// being made, the next answer gets the turn instead (#323).
    ///
    /// **Nor a walk that ends where it began.** A walk to the water a pace
    /// off ends on the bank, which is where the walker is standing, and so
    /// does a walk to the ground underfoot. Either "succeeded", went nowhere
    /// and spent the turn, booked as "move: already there"; one decided at
    /// the start of an errand spent the next turn arriving. Something seen in
    /// the shallows was walked at like this a hundred turns in two years on
    /// one world (#324).
    ///
    /// **Judged where the walk will end**, which is where it is judged when it
    /// is walked. Water with this bank beside it is somewhere to get to, but
    /// where the route there is too long to find, the walk ends on whichever
    /// ground beside it is nearest, and that can be the far bank: somebody
    /// running from an attacker straight at a river was refused 117 times in a
    /// year on one world, with open ground to run to all round (#324).
    pub(in crate::analytics) fn can_this_be_got_to(&self, from: (i32, i32, i32), doing: &Action) -> bool {
        match doing {
            Action::Move { target } => {
                if !self.world.can_walk_between((from.0, from.1), (target.0, target.1)) {
                    return false;
                }
                let end = self.where_a_walk_can_end(from, *target);
                (end.0, end.1) != (from.0, from.1)
                    && self.world.can_walk_between((from.0, from.1), (end.0, end.1))
            }
            _ => true,
        }
    }

    /// Whether an answer is one there is nothing to find out about.
    ///
    /// Eating what you are carrying and taking a rabbit out of the snare you
    /// are standing on both cost no walk and cannot come back empty. There is
    /// no experiment to run on them, and passing over one to go and try
    /// something else is not curiosity, it is starving with your dinner in
    /// your hand.
    ///
    /// A meal is in his hand when it is in his pack. A bite off the ground
    /// is `Eat` too, and was taken first on that word, before a two-turn
    /// walk to a pit and whatever the bite was worth: the dying of seed 1's
    /// ninth spring ate leaf within reach while their larder share read six
    /// thousand units (#301). It is ranked with the other ways now, at what
    /// it would put in.
    fn is_it_already_in_his_hand(doing: &Action, agent: &crate::agents::Agent) -> bool {
        match doing {
            Action::Eat { .. } => {
                agent.find_best_food_to_eat().is_some() || agent.could_pull_apart_by_hand()
            }
            Action::CheckSnares | Action::CheckFishTraps => true,
            _ => false,
        }
    }

    /// How long a need goes unanswered before an agent stops taking its own
    /// first answer and tries the next thing down the list.
    ///
    /// Two days of the world's calendar of asking and not being fed.
    pub(in crate::analytics) const LONG_ENOUGH_TO_TRY_SOMETHING_ELSE: f32 =
        2.0 * crate::environment::seasons::TICKS_PER_DAY as f32;

    /// And the most of his turns a man will ever spend on the other thing.
    ///
    /// He does not abandon what he knows: he keeps doing it most of the time
    /// and spends the rest finding out whether something else would have been
    /// better. Set low on purpose - the habit is usually right, and an agent
    /// that spends half its winter experimenting starves in a different way.
    pub(in crate::analytics) const WHAT_SHARE_OF_TURNS_GO_ON_TRYING_SOMETHING_ELSE: f32 = 0.3;

    /// How far past its habit a drive looks this turn.
    ///
    /// **This is the whole of "try something else when what you are doing is
    /// not working", and until now there was nothing of it anywhere.** Every
    /// drive answers with an ordered list and always took the first rung that
    /// would answer, for ever, however badly that rung was going. `Lessons`
    /// could slacken a *particular* thing until the drive stood aside
    /// altogether - which makes a man do less, not differently - and the
    /// coarse `Undertaking` book could not see the difference between two
    /// rungs of the same list at all.
    ///
    /// What decides it is how long the need has been asking without being
    /// met. `DriveState::denied_turns` has counted exactly that since drives
    /// were given pressure, and nothing had ever read it except to make the
    /// drive shout louder. Shouting louder does not help a man whose hedgerow
    /// is bare; walking past it to the river does.
    ///
    /// Whether that action is the verb a learned run or a plan step names.
    ///
    /// Through `just_the_verb`, so that both sides speak the vocabulary the
    /// pattern layer uses: a run that says `craft` is answered by a turn spent
    /// carving or knapping or scraping, which is the point of giving the
    /// shaping verbs one name - see `making::what_making_is_called`.
    fn is_that_the_verb(doing: &Action, verb: &str) -> bool {
        crate::agents::Agent::just_the_verb(&crate::agents::Agent::what_was_tried(doing)) == verb
    }

    /// It is a share of turns rather than a switch, so what he knows stays
    /// what he mostly does, and the trying is a thing he keeps doing until it
    /// pays - which is what makes it a search and not a tantrum.
    pub(in crate::analytics) fn how_far_down_the_list_to_look(
        agent: &crate::agents::Agent,
        drive_type: DriveType,
    ) -> usize {
        use rand::Rng;

        let Some(drive) = agent.drives.get(drive_type) else {
            return 0;
        };

        let denied = drive.denied_turns() as f32;
        if denied < Self::LONG_ENOUGH_TO_TRY_SOMETHING_ELSE {
            return 0;
        }

        // How restless this has made him, up to the cap. A man three days
        // hungry tries the other thing oftener than one who missed lunch.
        let restless = ((denied / Self::LONG_ENOUGH_TO_TRY_SOMETHING_ELSE - 1.0) * 0.5)
            .clamp(0.0, Self::WHAT_SHARE_OF_TURNS_GO_ON_TRYING_SOMETHING_ELSE);

        // And a curious man tries the other thing sooner, which is what
        // curiosity is for and the one place a personality bears on a search.
        let leaning = if agent.traits.has(crate::core::traits::Trait::Curious) {
            1.5
        } else {
            1.0
        };

        if crate::core::dice::roll().gen::<f32>() < restless * leaning {
            1
        } else {
            0
        }
    }

    /// How many turns this piece of work would take, as near as the agent can
    /// tell before starting it.
    ///
    /// A walk is its own length; a making is the length of the chain that is
    /// left, which `how_many_turns_to_make` already counts along the same
    /// steps the agent will actually walk. Everything else is one turn, which
    /// is to say it cannot be interrupted half way and does not need to be
    /// thought about.
    pub(in crate::analytics) fn how_long_this_would_take(
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
        action: &Action,
    ) -> u32 {
        match action {
            Action::Move { target } => crate::world::pace::whole_turns_to_walk(
                (target.0 - agent_position.0)
                    .abs()
                    .max((target.1 - agent_position.1).abs()) as u32,
            ),

            Action::Craft { item_type } => {
                let holding = |what: &str| agent.how_many_i_have(what);
                let knows =
                    |step: &crate::environment::making::Making| agent.knows_how_to(step);
                crate::environment::making::how_many_turns_to_make(item_type, &holding, &knows)
                    .unwrap_or(1)
                    .max(1)
            }

            _ => 1,
        }
    }

    /// The shortest piece of work there is: one turn, and nothing can be
    /// dropped half way through it.
    const AS_SHORT_AS_A_JOB_GETS: u32 = 1;

    /// What to do instead, when the thing this drive is asking for would be
    /// interrupted before it was finished.
    ///
    /// The order of a day was: answer whatever presses hardest this minute,
    /// and find out afterwards that the walk could not be finished. Measured,
    /// **more than half of every undertaking a settlement began was dropped
    /// for something else** - 1,818 of 3,445 over six worlds, against 1,454
    /// that got where they were going.
    ///
    /// So the question is asked in front: this is `turns` long, and there is a
    /// need that outranks it and starts asking in fewer than `turns`. Answer
    /// that one now, while it is small, and come back to this with a clear run
    /// at it.
    ///
    /// Two guards, and both matter. The substitute has to be something the
    /// agent can actually do - a need nobody can answer is not a reason to
    /// drop what you are doing - and it has to be *shorter* than the thing it
    /// displaces, or this has traded one interrupted job for another and
    /// called it planning.
    pub(in crate::analytics) fn what_this_will_not_outlast(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
        serving: DriveType,
        action: &Action,
        here: &[Circumstance],
    ) -> Option<Action> {
        let turns = Self::how_long_this_would_take(agent, agent_position, action);
        if turns <= Self::AS_SHORT_AS_A_JOB_GETS {
            return None;
        }

        let sooner = agent.what_will_not_wait_for(serving, turns)?;
        let instead = self.how_this_agent_answers(sooner, agent, agent_position, here)?;

        if Self::how_long_this_would_take(agent, agent_position, &instead) >= turns {
            return None;
        }

        Some(instead)
    }

    /// How much has to be on somebody before running is worth the turn.
    ///
    /// A quarter of what the appraisal can read. Below this the thing is a
    /// hare or a fox at the edge of a field, and a man who drops what he is
    /// doing for one of those never eats.
    pub(in crate::analytics) const A_FRIGHT_WORTH_THE_NAME: f32 = 0.25;

    /// And how much dread has to be on a need before fear of it is worth a
    /// turn of its own.
    ///
    /// Below this an agent is merely a bit short, and being a bit short is
    /// the ordinary condition of everybody in this world.
    pub(in crate::analytics) const WORTH_DREADING: f32 = 0.3;

    pub(in crate::analytics) fn what_this_drive_offers(
        &self,
        drive_type: DriveType,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<Action> {
        match drive_type {
            // Water first of the two, always, because it runs out first - but
            // that is now decided by the clocks in `how_hard_it_presses`
            // rather than written down here
            // The first drive to go through the strategy layer. Which way a
            // thirsty man answers it - the skin, the water in front of him, or
            // a walk to water he knows - is now a thing he can be right or
            // wrong about and learn from, rather than the order these were
            // typed in. See `analytics::wanting::strategy` and
            // `SATISFACTION.md`.
            //
            // `water_action` is still the tail: nowhere known to drink, and
            // striking out blind when it has come to that. Those are not
            // strategies anybody chooses between, they are what is left.
            DriveType::Thirst => self
                .the_way_to_answer(DriveType::Thirst, agent, agent_position)
                .map(|way| way.doing)
                .or_else(|| {
                    self.water_action(agent, agent_position, agent.state.is_dehydrated())
                }),

            // Eat what is carried, go and get what is not, and failing both
            // stand in a river or go after an animal
            //
            // **Hunger's ways are declared in `strategy` and this arm is not
            // wired to them yet, on purpose.** What is below is not only a
            // ladder: it carries the plan reader, the composition reader and
            // the search that #188 to #190 measured into it, and putting a
            // fresh ranker in front of all that would throw those away to buy
            // an ordering. Moving hunger over means moving them over with it,
            // which is its own piece of work and its own measurement.
            // Every way a hungry man has, costed against the others, with
            // the plan and the run deciding over the top of the costs.
            //
            // This was the longest arm in the model and the last to move: it
            // carried the in-hand pre-empt, the plan reader and the composition
            // reader, and none of those were about hunger. They were about
            // choosing among things you could do, which is what
            // `analytics::wanting::strategy` is, so they went with it and
            // thirst and shelter got them too - neither could hold a plan or
            // follow a run before.
            //
            // What is lost is the early exit. The old arm asked each rung only
            // until enough had answered, so a man doing what he always does
            // paid for one lookup; a ranking has to price everything it ranks,
            // so now he pays for all of them. That is the cost of the ordering
            // being a consequence of anything.
            DriveType::Hunger => self
                .the_way_to_answer(DriveType::Hunger, agent, agent_position)
                .map(|way| way.doing),

            DriveType::Rest => {
                // Something for it first, and then lie down. A remedy costs a
                // turn and eases the week; it is the one thing a person can
                // do about being ill besides waiting, and until now there was
                // nothing at all - see ISSUES_FOUND.md #202.
                if agent.wants_something_for_it() && agent.what_i_have_for_it().is_some() {
                    Some(Action::Treat { who: None })
                } else if agent.wants_something_for_it() && !agent.fatigue.is_sleeping {
                    // Ill and nothing in the pack. **Measured: without this,
                    // the whole of the treatment machinery never fired once
                    // in twelve worlds** - nobody carries herbs unless
                    // something sends them for herbs, so a settlement with a
                    // hedgerow full of mint never touched it. Going for it is
                    // what somebody ill and on their feet does.
                    Some(Action::Gather { resource_type: "herbs".to_string() })
                } else if agent.fatigue.is_sleeping {
                    None
                } else if let Some(clean) = self.somewhere_that_does_not_stink(agent_position) {
                    // "Waste should smell unpleasant and repulse the agents."
                    // Nobody lies down in it. This is the repulsion: a man who
                    // wants to sleep and is standing on a midden moves off it
                    // first, which over a settlement's life is what puts the
                    // midden at the edge of the camp rather than in it.
                    Some(Action::Move { target: clean })
                } else {
                    Some(Action::Sleep { duration: 10 })
                }
            }

            // The fear drive: get away from the thing, get behind something,
            // or put ground between yourself and where you are standing.
            //
            // It used to offer `SeekShelter` and otherwise `None`, so a
            // frightened agent with no roof within reach did nothing about
            // being frightened - the drive could win the turn and produce no
            // behaviour at all, which is the specification's "drives must
            // result in actions" failing on the one drive that most obviously
            // has to. Running is first now, because running is what fear is
            // for; the roof is what you make for when you know where one is;
            // and moving off is what is left.
            DriveType::Safety => {
                // Something worth being frightened of, and not merely
                // something with teeth in the same field.
                //
                // `predator_near` is true of a rabbit - it has an
                // `attack_damage` above nought, which is all that flag ever
                // meant - and running from rabbits is not free: this branch
                // now always offers *something*, so where it used to return
                // `None` and let the ladder fall through to eating, it spends
                // the turn. Measured over thirty-two settlements, that alone
                // took the ones still standing at four thousand turns from
                // nineteen to fourteen.
                let worth_running_from = agent.surroundings.what_is_on_me
                    >= Self::A_FRIGHT_WORTH_THE_NAME
                    && !agent.surroundings.could_face_it;

                // Past a hunter that has run them down, not close enough
                // to strike, they run no more: they go about what they
                // were doing (#437).
                let walking_on = self.walks_on_past_what_ran_me_down(agent, agent_position);

                if walking_on || (!worth_running_from && !agent.surroundings.recently_hurt) {
                    // Nothing in the field. But this drive also rises on the
                    // fear with no adversary in it - being a week off
                    // starving - and a drive that rises has to end in an
                    // action. What a man does about that fear is answer the
                    // need it is about, so the offer here is whatever that
                    // need offers.
                    //
                    // Delegated rather than written out, which is the whole
                    // point: fear pushes in the same direction as the need
                    // instead of building a second, competing way to look for
                    // food. `what_i_dread` can only name a need with a death
                    // clock on it, and Safety has none, so this cannot come
                    // back round to itself.
                    let (dread, about) = agent.what_i_dread();

                    if dread >= Self::WORTH_DREADING {
                        if let Some(need) = about {
                            return self.what_this_drive_offers(need, agent, agent_position);
                        }
                    }

                    return None;
                }

                self.what_to_run_from(agent, agent_position)
                    .or_else(|| {
                        self.nearest_shelter_from(agent_position)
                            .map(|_| Action::SeekShelter)
                    })
                    .or(Some(Action::FleeFrom {
                        away_from: agent_position,
                    }))
            }

            // The anger drive, and it has exactly one answer: the thing that
            // raised it.
            //
            // `what_this_threat_comes_to` is the tree that decides which of
            // fighting, running, freezing and standing over one's own is
            // available - it is reached from here rather than duplicated,
            // because it is already the model's answer to "what does this one
            // do about the thing in front of it".
            DriveType::Aggression => {
                if !agent.surroundings.could_face_it {
                    return None;
                }

                self.how_this_one_answers_a_threat(agent, agent_position)
            }

            // Everything that puts food on next year's table
            DriveType::Sustenance => self
                .cooking_action(agent, agent_position)
                .or_else(|| self.muck_action(agent, agent_position))
                .or_else(|| self.compost_to_dig(agent, agent_position))
                .or_else(|| self.harvest_action(agent, agent_position))
                .or_else(|| self.moving_to_farmland(agent, agent_position))
                .or_else(|| self.farming_action(agent, agent_position))
                .or_else(|| self.hedging_action(agent, agent_position))
                .or_else(|| self.sowing_action(agent, agent_position))
                .or_else(|| self.a_patch_to_burn(agent, agent_position))
                .or_else(|| self.a_ditch_to_dig(agent, agent_position))
                .or_else(|| self.transplanting_action(agent, agent_position))
                .or_else(|| self.a_young_one_to_catch(agent, agent_position))
                // A trap of one's own at hand with fish in it is emptied
                // before the day's walk to better ground, not left for the
                // walk back. Below the walk, it never was: the walk went out,
                // and on the better ground, with no better ground from there,
                // the full trap was the next thing on this list and called
                // him home - to be sent out again before he reached for it.
                // Six legs of thirty-odd tiles a turn, and the burn doubled
                // until he starved with food in his pack (#412).
                .or_else(|| self.a_trap_of_mine_at_hand(agent, agent_position))
                .or_else(|| self.moving_on(agent, agent_position))
                .or_else(|| self.fishing_action(agent, agent_position)),

            // A coat is shelter you carry, and it comes before walking to a
            // roof: an agent that goes indoors every time it feels the wind
            // never gets around to dressing itself. Walking to a roof is worth
            // a turn only when the weather is actually doing something.
            DriveType::Shelter => self
                .clothing_action(agent, agent_position, true)
                // Then the ways of getting under a roof, costed against each
                // other - see `analytics::wanting::strategy`. Clothing stays in
                // front of it: putting a coat on is not one of the ways of
                // finding shelter, it is the other answer to being cold.
                .or_else(|| {
                    self.the_way_to_answer(DriveType::Shelter, agent, agent_position)
                        .map(|way| way.doing)
                })
                .or_else(|| {
                    let worth_going_in = agent.needs_shelter()
                        || agent.body_temperature.is_too_cold()
                        || agent.surroundings.foul_weather;

                    if worth_going_in && !agent.surroundings.under_shelter {
                        self.nearest_shelter_from(agent_position)
                            .map(|_| Action::SeekShelter)
                    } else {
                        None
                    }
                })
                .or_else(|| self.clothing_action(agent, agent_position, false)),

            // A roof, when there is anything to make one from
            DriveType::Construction => self.raising_a_roof(agent, agent_position),

            // Looking after somebody of your own
            DriveType::Protection => self.protective_action(agent, agent_position),

            // Children, and only when this agent could actually have one and
            // expects to be able to feed it. Without this an agent proposes to
            // the empty air a third of every life - it was the single
            // commonest thing anybody did.
            DriveType::Reproduction => {
                if !agent.should_attempt_reproduction() {
                    return None;
                }

                // **And only on a day a child could come of it** (#375).
                // A pair can conceive on one day a cycle, the carrier's, and
                // partnered adults coupled about 1.4 times a day every day of
                // it (#338): twenty-nine days in thirty spent on a turn that
                // could come to nothing. On the other days the wish waits,
                // and the turn goes to whatever presses next.
                //
                // **But partners still go to each other when they are far
                // apart** (#376). The walk halfway came with the wish, and the
                // wish came about daily, so it was what kept a pair in one
                // place. Kept to the fertile day, partners were twice as far
                // apart (28 cells against 14 over eight settlement-pairs) and
                // more than fifty cells apart on 6,758 days against 2,910;
                // the two who starved on smooth seed 3 had partners two
                // hundred cells off.
                let partner = agent.my_partner()?;
                let them = self
                    .population
                    .agents
                    .iter()
                    .find(|them| them.id == partner && them.state.is_alive)?;
                if !crate::agents::reproduction::could_these_two_conceive_today(agent, them, self.current_turn) {
                    let (x, y, _) = them.state.position;
                    let paces = (x - agent_position.0).abs().max((y - agent_position.1).abs());
                    if paces <= Self::A_PARTNER_IS_MISSED_FROM {
                        return None;
                    }
                    let halfway = ((x + agent_position.0).div_euclid(2), (y + agent_position.1).div_euclid(2));
                    return Some(Action::Move { target: (halfway.0, halfway.1, agent_position.2) });
                }

                self.somebody_to_have_a_child_with(agent, agent_position)
                    .map(|them| Action::Mate {
                        target_agent_id: them,
                    })
                    // A partner out of reach is gone to (#338) - halfway.
                    //
                    // Walking to where the partner stood, when the partner
                    // wanted the same thing, sent each to where the other had
                    // been: they passed, and did it again, a hundred times a
                    // day, and the walking starved one of them (#347). Two
                    // who each go halfway meet; one going halfway to a partner
                    // who stays put is there in a few walks.
                    .or_else(|| {
                        let partner = agent.my_partner()?;
                        let them = self
                            .population
                            .agents
                            .iter()
                            .find(|them| them.id == partner && them.state.is_alive)?;
                        let (x, y, _) = them.state.position;
                        let paces = (x - agent_position.0).abs().max((y - agent_position.1).abs());
                        if paces <= Self::CLOSE_ENOUGH_TO_COURT {
                            return None;
                        }
                        let target = if paces <= 2 * Self::CLOSE_ENOUGH_TO_COURT {
                            (x, y)
                        } else {
                            ((x + agent_position.0).div_euclid(2), (y + agent_position.1).div_euclid(2))
                        };
                        Some(Action::Move { target: (target.0, target.1, agent_position.2) })
                    })
                    // And with nobody to have one with, keep company with
                    // whoever might become somebody (#338)
                    .or_else(|| {
                        self.somebody_to_court(agent, agent_position)
                            .map(|them| Action::Socialize { target_agent_id: them })
                    })
            }

            // Making a thing needs something to make it out of, and a step
            // that the makings in the pack will actually carry. Asking for a
            // wooden axe was asking for a technology these people have not
            // got: every one of those turns came back
            // `missing technology 'wooden_tools'`.
            // Reducing first, then assembling: a core has to be broken before
            // there is a flake to haft. What each of these wants in the hand
            // is the matrix's business and is enforced before it runs.
            // Working whatever is in the pack into whatever it makes, first.
            //
            // I moved this to the *bottom* of the chain on the reasoning that
            // being equipped ought to come before pottering, since it is
            // undirected and nearly always answerable. Measured, that cost a
            // settlement **two thirds of its vessels** (t = -4.6) and put its
            // rot up (t = 2.1), and the reason is worth writing down: the
            // undirected working is *where bowls come from*. `carve:wood` is a
            // working, so the pottering is the only route to a vessel anybody
            // actually takes. Demoting it did not redirect the turns, it
            // deleted the thing they were producing.
            //
            // Reverted. What survives from that attempt is the two things that
            // were good on their own terms and are kept below: not naming a
            // step that cannot be taken, and getting the hammerstone out
            // before trying to use it.
            DriveType::Utility => agent
                .what_i_would_work_on_with(
                    self.nearest_fire_from(agent_position, Self::FIRE_REACH, true).is_some(),
                )
                .map(|(verb, to)| Action::Work { verb, to })
                .or_else(|| {
                    agent
                        .what_i_have_to_work_with(crate::agents::SkillType::Crafting)?;
                    agent
                        .what_vessel_i_would_rather_have_with(
                            self.nearest_fire_from(agent_position, Self::FIRE_REACH, true).is_some(),
                        )
                        .map(|(verb, to)| Action::Work {
                            verb: verb.to_string(),
                            to: to.to_string(),
                        })
                })
                // And what the kit is short of: an edge for somebody with
                // none, and the cord for the next one while there is flax to
                // twist it from (#332).
                //
                // After the pottering and not before it. Put first, it cost
                // the settlement its first winter's store: on scattered seed 3
                // the larder at the year's end was 13,479 against 64,965 with
                // the edge here, and the breeding gate - which reads the
                // larder - stayed shut all year. The pottering is where bowls
                // come from, and a bowl is what a larder is kept in (#333).
                .or_else(|| {
                    agent
                        .what_my_kit_is_short_of()
                        .and_then(|kit| self.how_i_would_come_by(kit, agent))
                })
                .or_else(|| {
                    agent
                        .what_i_would_make(
                            self.nearest_fire_from(agent_position, Self::FIRE_REACH, true)
                                .is_some(),
                        )
                        .map(|item_type| Action::Craft { item_type })
                })
                // Something to carry water in. This belongs here, beside the
                // tools, because it is the same kind of thing: a thing a
                // person would rather have than not.
                //
                // Nothing in this world had ever wanted one. `what_i_would_make`
                // asks only after tools - something to hunt with, to cut wood
                // with, to work a hide with - so a bowl and a fired pot both
                // declared what they hold and neither was ever made by
                // anybody. No agent could carry water, so every drink was a
                // walk to the river; and `Boil` was refused for want of
                // something to hold the sea in two hundred and fifty times a
                // world, which put salt out of reach on the same account.
                //
                // The first cut of this put it at the head of the provisioning
                // branch, where it cost a settlement half its winter store and
                // tripled its refused turns - an agent that wanted a bowl and
                // had nothing to carve with returned a refused `Work` every
                // turn instead of burying or drying anything. A branch that
                // can refuse must not stand in front of branches that cannot.
                // Somebody who would sooner help themselves than bargain
                // looks first at who has it (#338). For everybody else taking
                // is the last thing tried, below.
                .or_else(|| {
                    use crate::core::traits::AWay;
                    let sooner_take = agent.traits.how_readily_i(AWay::Take)
                        > agent.traits.how_readily_i(AWay::Trade) * Self::SOONER_TAKE_THAN_TRADE;
                    if !sooner_take {
                        return None;
                    }
                    self.somebody_to_take_from(agent, agent_position)
                        .map(|from| Action::TakeFrom { from })
                })
                .or_else(|| {
                    // Somebody standing here with the thing, who wants what is
                    // going spare. A trade is quicker than a walk.
                    self.somebody_to_trade_with(agent, agent_position)
                        .map(|with| Action::Trade { with })
                })
                // And a thing already lying on the ground is quicker than
                // either: stooping is where scavenging belongs, beside going
                // out to fetch a thing rather than ahead of making one out of
                // what is already in the pack.
                .or_else(|| self.something_worth_stooping_for(agent, agent_position))
                // And failing all of that, somebody standing here who has it.
                // Last, because it is the answer nobody reaches for first.
                .or_else(|| {
                    self.somebody_to_take_from(agent, agent_position)
                        .map(|from| Action::TakeFrom { from })
                })
                .or_else(|| {
                    agent
                        .what_i_must_find()
                        .map(|resource_type| Action::Gather { resource_type })
                }),

            // Putting something by needs something to put by
            // Putting something by, which until now could not mean food.
            // `what_i_can_spare` explicitly excludes anything anybody eats,
            // and the only place to put anything was a global bag of counts
            // with no position that nothing ever spoiled in - so a settlement
            // stored materials it rarely needed and never once stored a meal.
            // A hole in the cold ground is what a people this far along has.
            DriveType::Preparedness => self
                .putting_food_by(agent, agent_position)
                .or_else(|| {
                    agent.what_i_can_spare().map(|(what, how_many)| Action::Store {
                        item_type: what,
                        amount: how_many,
                    })
                })
                // And the camp's bare stores lined, by somebody who has seen
                // what they lose and minds it (#394)
                .or_else(|| self.a_store_to_line(agent, agent_position))
                // And a granary raised over the camp's fullest store, by a
                // farmer who has seen even lined stores gnawed (#420)
                .or_else(|| self.a_granary_to_raise(agent, agent_position))
                // A line of snares is food put by that you do not have to
                // carry or keep from spoiling: it stays alive in the wood
                // until you want it, which is what makes trapping the
                // stone-age answer to a larder.
                //
                // Last, though, and that was measured. In front of storing,
                // a man with a surplus in his pack sets string instead of
                // putting the surplus by, and what he does not put by he has
                // not got in February: six worlds went from 23,733
                // person-days to 20,126, with the deaths in the winter
                // quarter. Trapping is what you do when there is nothing
                // better to do with the turn, and that is the honest place
                // for it - a supplement, which is what a trapline was.
                // And walking the line you have comes before making it
                // longer, which is the order a trapper does them in and the
                // order the yield asks for: a twelfth snare is worth nothing
                // if the eleven are never visited.
                .or_else(|| self.going_round_is_due(agent, agent_position))
                .or_else(|| self.lengthening_the_line(agent, agent_position))
                // And the same in the water, with a trap that has to be made
                // and carried there first.
                .or_else(|| self.putting_traps_in_the_water(agent, agent_position))
                // And with nothing else to do about a short larder, go and
                // get food for it: hunting and fishing are ways of putting
                // food by too (#370).
                .or_else(|| self.going_out_for_food_to_put_by(agent, agent_position)),

            // Nothing in the world is fine enough to want yet - see
            // ISSUES_FOUND.md #5. Until something is, this need has no answer
            // and stands aside rather than spending the turn walking after a
            // resource that does not exist.
            DriveType::Luxury => None,

            // A curious man picks up the bright stone he walked past.
            //
            // Nothing else in the model ever puts iron in a pack: no drive
            // asks for it, because nobody yet knows what it is for. It gets
            // picked up because it glitters, which is the only way anybody
            // ever came to be holding one at a fire.
            DriveType::Curiosity => {
                // First, doing again the thing he has just worked out how to
                // do. There is no use in mind for what comes out of it; that
                // is the point. Nobody can want a metal knife until somebody
                // has held a metal blade, and nobody holds one until somebody
                // does the trick a second time for its own sake.
                // Something growing underfoot that nobody has ever tried.
                // This is where a people's larder comes from and where some
                // of its people go: the only way to find out whether a plant
                // is food is for somebody to eat one.
                if let Some(action) = self.tasting_action(agent, agent_position) {
                    return Some(action);
                }

                // Turning over something in the pack that might be for
                // something. Cheaper than any other experiment - it costs the
                // turn and nothing else.
                if let Some(what) = agent.what_i_would_look_at() {
                    return Some(Action::Examine { what });
                }

                // Asking somebody about a thing of theirs you have never
                // seen the like of.
                //
                // First, because it is the cheapest way anybody ever finds
                // anything out - somebody else has already spent the season
                // finding it out the hard way - and because it is the only
                // route a discovery has ever had out of the head that made it.
                if let Some((who, what)) =
                    self.somebody_to_ask_about_something(agent, agent_position)
                {
                    return Some(Action::AskAbout { who, what });
                }

                // What happens if I leave this here.
                //
                // The oldest kind of experiment there is and the only one in
                // this model whose answer does not arrive in the turn it was
                // asked: put a thing down, remember what it was like, and walk
                // back in a day or two to see what became of it - see
                // `who_came_back_to_look`.
                if let Some(what) = agent.what_i_would_leave_out() {
                    return Some(Action::PutDown { what });
                }

                // Going to get a handful of something nobody here has ever
                // done anything with.
                //
                // Every material in the chain is gathered by somebody who
                // already wants the thing it makes - and nobody can want the
                // thing until somebody has made one. Clay had been spawning
                // on every riverbank in every world since the project began
                // and no agent had ever picked any of it up, so
                // `ResourceType::Clay`, `Pottery` and `Bricks` were three
                // enum variants with nothing whatever behind them.
                //
                // Curiosity is the right drive for it: this is fetching a
                // material for no reason except that nobody has tried it.
                if let Some(what) = self.something_nobody_has_tried_within_reach(agent, agent_position)
                {
                    return Some(Action::Gather { resource_type: what });
                }

                // Doing something to a thing to see what it turns into. The
                // cheapest kind of experiment there is: the materials are in
                // the pack and the tool is in the hand either way.
                let a_fire_is_to_hand = self
                    .nearest_fire_from(agent_position, Self::FIRE_REACH, true)
                    .is_some();
                // At the pace ideas come (#389): the thought of doing it comes
                // as seldom as any other
                if let Some((verb, to)) = agent.what_working_i_would_try_out(a_fire_is_to_hand) {
                    if crate::core::discovery::does_it_occur_now(1) {
                        return Some(Action::Work { verb, to });
                    }
                }

                // And putting the wrong thing where a part goes, which is
                // how a people gets past the things it already knows how to
                // make. Rare, because it costs the materials whether or not
                // anything comes of it.
                let feeling_experimental = {
                    use rand::Rng;
                    crate::core::dice::roll()
                        .gen_bool(crate::core::discovery::at_this_pace(Self::HOW_OFTEN_ANYBODY_TRIES_A_SWAP))
                };

                if feeling_experimental {
                    if let Some((instead_of_making, instead_of, put_in)) =
                        agent.what_i_would_swap()
                    {
                        return Some(Action::TrySwapping {
                            instead_of_making,
                            instead_of,
                            put_in,
                        });
                    }
                }

                if let Some(what) = agent.what_i_would_try_out() {
                    // The conditions are checked here and not only in the
                    // executor, because an agent that keeps asking for a thing
                    // it cannot do here learns not to ask for it at all - see
                    // `Lessons::will_try_this_again` - and would give up on
                    // metalworking after a dozen turns spent away from a fire.
                    let wants_a_fire = crate::environment::making::how_to_make(&what)
                        .is_some_and(|step| step.over_a_fire);

                    let can_do_it_here = !wants_a_fire
                        || self
                            .nearest_fire_from(agent_position, Self::FIRE_REACH, true)
                            .is_some();

                    if can_do_it_here {
                        return Some(Action::Craft { item_type: what });
                    }
                }

                // Only once a bright stone could come to anything in this
                // one's hands: before a pot has been fired it is a heavy stone
                // to carry about and nothing more (#336).
                let agent_has_none = agent.how_many_i_have("iron") < 2;
                let could_come_to_something = agent.knows_how_to_make("shinylump")
                    || agent.knows_what_comes_before("shinylump");
                if agent_has_none && could_come_to_something && agent.have_i_seen("iron") {
                    return Some(Action::Gather {
                        resource_type: "iron".to_string(),
                    });
                }

                // And when no particular experiment suggests itself: whatever
                // there is to do here that this one has done least of.
                //
                // Everything above is a *named* experiment with consequences
                // of its own - a taste can kill you, a thing left out opens a
                // question whose answer arrives in a week. This is the general
                // case underneath them, and it is the whole of what curiosity
                // is: the verb matrix says what could be done here holding
                // this, `how_new_is_this` says which of it has been done
                // least, and neither asks whether any of it pays. See
                // `wanting::afforded`.
                //
                // What it replaces is `generate_action_for_drive`, which
                // answered curiosity with wandering - the one thing a curious
                // man can do that cannot teach him anything about what he is
                // holding.
                //
                // The loop closes without anybody closing it. Every action an
                // agent takes is written down under the key novelty reads -
                // see `learn_from_this_here`, called on every turn's result -
                // so a thing tried is a thing that is one less new, and the
                // next reach falls somewhere else. `Lessons::fade` brings it
                // back round in a season.
                if let Some((verb, key)) = self.what_i_have_tried_least_here(agent) {
                    if let Some(action) = self.an_action_for(verb, &key, agent) {
                        let so_far = self.how_often_curiosity_reached_for_something_new.get();
                        self.how_often_curiosity_reached_for_something_new.set(so_far + 1);
                        return Some(action);
                    }
                }

                Some(Self::generate_action_for_drive(drive_type, agent_position))
            }

            // Company needs somebody to keep it
            DriveType::Social => {
                if !agent.surroundings.company {
                    return None;
                }

                // The drive says somebody's company is wanted. What sort of
                // person this is says what they do with it (#338): a generous
                // one hands something over, a gossip tells what they know, an
                // extrovert simply talks. Giving was taken first by everybody
                // with anything to give and anybody to give it to, and the
                // rest was a coin between telling and talking - so an
                // Altruist gave less often than a Cruel man (#337).
                use crate::core::traits::AWay;
                let give_to = self.somebody_to_give_to(agent, agent_position);
                let ways = [
                    (AWay::Give, if give_to.is_some() { Self::WHAT_A_GIFT_WEIGHS } else { 0.0 }),
                    (AWay::Share, 1.0),
                    (AWay::Talk, 1.0),
                ];
                let chosen = Self::the_way_this_one_goes_about_it(agent, &ways);

                Some(match chosen {
                    AWay::Give => Action::GiveTo { to: give_to? },
                    AWay::Share => Action::ShareInformation { target_agent_id: uuid::Uuid::nil() },
                    _ => Action::Socialize { target_agent_id: uuid::Uuid::nil() },
                })
            }

            // The rest keep the simple mapping they had
            other => Some(Self::generate_action_for_drive(other, agent_position)),
        }
    }
}
