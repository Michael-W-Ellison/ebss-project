// src/analytics/wanting/shelter.rs
//! Keeping warm and dry.
//!
//! A roof, a hole in the ground, and something to wear - and the arithmetic
//! of whether what is worn is already enough.
//!
//! Part of the decision layer - see [`super`]. Nothing here does anything: it
//! answers what would be worth doing, and hands that answer back up the ladder.


/// Whose roof a body is looking for.
///
/// Four kinds, and between them they are exactly what `is_shelter_tile`
/// already accepted - a completed building or a wood - so naming them takes
/// no cover away from anybody. See `world::belonging`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WhoseRoof {
    /// His own: he put it up.
    HisOwn,
    /// A parent's, a child's, a sibling's or a partner's.
    AKinsmans,
    /// The settlement's, or nobody's - which come to the same thing to walk
    /// into.
    TheSettlements,
    /// No roof at all: a wood, which is what cover was before anybody built
    /// anything.
    Natural,
}

use super::super::Simulation;
use crate::environment::Action;

impl Simulation {
    /// Whether the agent is bare enough, and pressed enough, to want another
    /// layer.
    ///
    /// **The Shelter drive decides this, not the thermometer.** It used to be
    /// "am I cold at this instant, and am I bare", which made the drive a
    /// router rather than a cause: `DriveType::Shelter` sent the turn here and
    /// this line sent it straight back unless the body was already below its
    /// ideal. Nobody made a coat in autumn, because in autumn nobody is
    /// shivering yet - and the coat that is wanted in December has to be cut,
    /// carried and sewn in October.
    ///
    /// Being cold now still counts, and counts on its own: a body under its
    /// ideal wants a layer whatever a drive says about it. What is new is the
    /// second way in - a Shelter drive over its own threshold, which is what
    /// the drive layer means by "this one is exposed and it matters", and
    /// which rises on the weather and the season rather than on the current
    /// reading of one body.
    ///
    /// Bareness is the same test as before and is the harder half: somebody
    /// already carrying `ENOUGH_INSULATION` wants nothing more however cold it
    /// is or however hard the drive presses, which is what stops a settlement
    /// spending the winter sewing.
    pub(in crate::analytics) fn wants_more_clothing(agent: &crate::agents::Agent) -> bool {
        if agent.body.total_cold_insulation() >= Self::ENOUGH_INSULATION {
            return false;
        }

        let cold_now = agent.body_temperature.current
            < agent.body_temperature.ideal - Self::CHILLY_MARGIN;

        let the_drive_is_pressing = agent
            .drives
            .get(crate::core::DriveType::Shelter)
            .map(|drive| drive.value >= crate::core::DriveType::Shelter.default_threshold())
            .unwrap_or(false);

        cold_now || the_drive_is_pressing
    }

    /// Dressing, where it can be done on the spot: pulling on a garment
    /// already carried, or making one out of what is in the pack.
    ///
    /// Somebody chilly wants a coat (`wants_more_clothing`), and the only way
    /// to one ran through the Shelter drive - which being chilly does not
    /// carry over its threshold by day, and which a roof puts to nothing by
    /// night. A man with the flax and the awl on him, wanting a coat, made
    /// one only when some other drive happened to wander past it: over 96
    /// worlds a median of seventeen days, and sixteen still bare at fifty
    /// (#341). A garment made is a turn's work and it is done with, so it
    /// sits here with eating what is carried, below anything that kills.
    pub(in crate::analytics) fn dressing_on_the_spot(agent: &crate::agents::Agent) -> Option<Action> {
        if !Self::wants_more_clothing(agent) {
            return None;
        }

        if let Some(garment) = Self::garment_to_put_on(agent) {
            return Some(Action::WearClothing { garment });
        }

        Self::garment_to_make(agent).map(|garment| Action::MakeClothing { garment })
    }

    /// Whether this one of mine is bare enough that I should clothe it.
    ///
    /// A child cannot clothe itself - it cannot gather flax, has no skill to
    /// sew, and until now nobody made it anything. The model already knew
    /// this: `update_agent_exposure` has a paragraph explaining that a child
    /// left to the weather runs two or three degrees colder than the adults
    /// round it and dies of that, and it works around it by counting a carer
    /// standing nearby *as shelter*. That is a plaster over the hole rather
    /// than the thing itself, and it only holds while somebody is stood next
    /// to them.
    ///
    /// So clothing hangs off Protection as well as Shelter, which is what a
    /// parent is for.
    pub(in crate::analytics) fn one_of_mine_who_is_bare(
        &self,
        agent: &crate::agents::Agent,
    ) -> Option<uuid::Uuid> {
        use crate::agents::LifeStage;

        self.population
            .agents
            .iter()
            .filter(|child| child.state.is_alive)
            .filter(|child| child.parent_ids.contains(&agent.id))
            .filter(|child| {
                matches!(child.state.life_stage, LifeStage::Infant | LifeStage::Child)
            })
            .filter(|child| child.body.total_cold_insulation() < Self::ENOUGH_INSULATION)
            // Near enough to hand it over. A gift is a thing you put in
            // somebody's hands, not a thing you post.
            .filter(|child| {
                let (x, y, _) = child.state.position;
                let (mx, my, _) = agent.state.position;
                (x - mx).abs().max((y - my).abs()) <= Self::WITHIN_SIGHT
            })
            .map(|child| child.id)
            .next()
    }

    /// What an agent of this much practice turns a given material into.
    ///
    /// The generic skill quality curve puts every untrained agent at Crude,
    /// and skills start ten levels below untrained, so a first cloak was worth
    /// half of nothing and no agent ever cooked or sewed often enough to climb
    /// out. A first attempt here is crude but wearable, and practice tells.
    pub(in crate::analytics) fn expected_garment_quality(agent: &crate::agents::Agent) -> crate::agents::skills::Quality {
        use crate::agents::skills::Quality;

        let practice = agent
            .skills
            .get_skill_if_exists(crate::agents::SkillType::Leatherworking)
            .map(|skill| skill.level)
            .unwrap_or(-10);

        match practice {
            level if level < 0 => Quality::Poor,
            0..=3 => Quality::Common,
            4..=6 => Quality::Good,
            7..=8 => Quality::Fine,
            _ => Quality::Masterwork,
        }
    }

    /// How warm a garment of this recipe and quality is
    pub(in crate::analytics) fn garment_warmth(
        recipe: &crate::agents::equipment::GarmentRecipe,
        quality: crate::agents::skills::Quality,
    ) -> f32 {
        recipe.warmth() * quality.modifier()
    }

    /// How warm the agent is already, in that slot
    pub(in crate::analytics) fn warmth_worn(agent: &crate::agents::Agent, slot: crate::agents::equipment::EquipmentSlot) -> f32 {
        agent
            .body
            .equipment
            .get(&slot)
            .map(|worn| worn.cold_insulation())
            .unwrap_or(0.0)
    }

    /// A garment in the pack worth changing into
    pub(in crate::analytics) fn garment_to_put_on(agent: &crate::agents::Agent) -> Option<String> {
        use crate::agents::equipment::garment_recipe;

        agent
            .inventory
            .get_all_items()
            .values()
            .filter(|item| item.quantity > 0)
            .filter_map(|item| {
                let recipe = garment_recipe(&item.item_id)?;
                let quality = item.quality.unwrap_or(crate::agents::skills::Quality::Poor);
                let wear = match (item.current_durability, item.max_durability) {
                    (Some(current), Some(max)) if max > 0.0 => (current / max).clamp(0.0, 1.0),
                    _ => 1.0,
                };
                let warmth = Self::garment_warmth(recipe, quality) * wear;

                if warmth > Self::warmth_worn(agent, recipe.slot) + Self::WARMTH_WORTH_CHANGING_FOR
                {
                    Some((recipe.id.to_string(), warmth))
                } else {
                    None
                }
            })
            .max_by(|(_, a), (_, b)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(id, _)| id)
    }

    /// The warmest garment the agent could make right now that would be an
    /// improvement on what it is wearing
    /// Whether this one is carrying anything that will make a hole.
    ///
    /// Asked through `do_these_hands_do`, which is the same question the
    /// executor asks before it refuses - see `verbs::SEW`. Two spellings of
    /// "can this man sew" is how a decision layer comes to spend a settlement's
    /// turns on an action that cannot succeed.
    pub(in crate::analytics) fn has_something_to_pierce_with(
        agent: &crate::agents::Agent,
    ) -> bool {
        Self::do_these_hands_do(
            agent,
            &crate::environment::verbs::Wants::ACapability(
                crate::environment::tags::Capability::PiercingTool,
            ),
        )
    }

    pub(in crate::analytics) fn garment_to_make(agent: &crate::agents::Agent) -> Option<String> {
        // Nothing to make the holes with, nothing to make.
        //
        // The want was put on `sew` and the decision layer was not told, and
        // the measurement is the reason this line exists: `MakeClothing`
        // chosen 150,936 times over eight world-years and refused 150,585 of
        // them - 99.8% - every one of them "Nothing in hand that answers
        // piercing_tool". That is the shape of #215 and #243, where a gate
        // the executor enforces and the decision does not know about turns
        // into the largest refusal in the model.
        if !Self::has_something_to_pierce_with(agent) {
            return None;
        }

        let quality = Self::expected_garment_quality(agent);

        crate::agents::equipment::GARMENT_RECIPES
            .iter()
            .filter(|recipe| agent.knows_how_to_make_garment(recipe.id))
            .filter(|recipe| Self::can_spare_material(agent, recipe))
            .filter(|recipe| {
                Self::worth_making(
                    Self::garment_warmth(recipe, quality),
                    Self::warmth_worn(agent, recipe.slot),
                )
            })
            .max_by(|a, b| {
                Self::garment_warmth(a, quality)
                    .partial_cmp(&Self::garment_warmth(b, quality))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|recipe| recipe.id.to_string())
    }

    /// The best brush cover this one could put up where they stand, from
    /// what is in the pack, as the `Build` that does it (#349).
    ///
    /// A roof before a screen: a brush hut on a dry day, which holds its
    /// builder three turns; a lean-to, which takes one, when it is coming
    /// down or there is no hut in the pack; and a windbreak when there is wind
    /// and no roof to be had. Brush already going up here is carried on with. Nothing where
    /// there is a roof already, or anything built at all.
    pub(in crate::analytics) fn cover_i_could_put_up(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<Action> {
        use crate::world::BuildingType;

        let here = crate::world::Position::new(agent_position.0, agent_position.1);
        if let Some(site) = self
            .world
            .buildings
            .iter()
            .find(|b| b.position == here && !b.is_completed() && b.building_type.falls_apart())
        {
            return Some(Action::Build {
                structure_type: Self::what_brush_is_called(site.building_type).to_string(),
                position: agent_position,
            });
        }
        if self.world.is_out_of_the_weather_at(&here) || self.world.get_building_at(&here).is_some() {
            return None;
        }
        let holding = |what: &str| agent.how_many_i_have(what);
        let affords = |building: BuildingType| {
            crate::environment::tags::what_this_roof_takes(building)
                .is_some_and(|wants| crate::environment::tags::what_would_be_used(wants, &holding).is_ok())
        };
        let weather = &self.world.climate.weather;
        let wet = weather.weather_type.precipitation_intensity() > 0.0;
        let windy = weather.effective_wind_speed() > Self::A_WIND_WORTH_SCREENING;

        let choice = if !wet && affords(BuildingType::BrushHut) {
            BuildingType::BrushHut
        } else if affords(BuildingType::LeanTo) {
            BuildingType::LeanTo
        } else if windy && affords(BuildingType::Windbreak) {
            BuildingType::Windbreak
        } else {
            return None;
        };
        Some(Action::Build {
            structure_type: Self::what_brush_is_called(choice).to_string(),
            position: agent_position,
        })
    }

    /// What `Build` knows each kind of brush by.
    pub(in crate::analytics) fn what_brush_is_called(building: crate::world::BuildingType) -> &'static str {
        match building {
            crate::world::BuildingType::Windbreak => "windbreak",
            crate::world::BuildingType::LeanTo => "leanto",
            _ => "brushhut",
        }
    }

    /// Wind enough to be worth a screen against: the wind the situation
    /// already calls foul weather.
    pub(in crate::analytics) const A_WIND_WORTH_SCREENING: f32 = 8.0;

    /// Putting a roof up, or going to fetch what it needs.
    ///
    /// Building was chosen without ever looking at what the agent was
    /// carrying, so the Construction drive spent an eighth of a settlement's
    /// life restating that it was short of materials. Measured, `Build` failed
    /// 100.0% of the time and the commonest single reason was being
    /// twenty-six wood and all thirty stone short of a house.
    ///
    /// An agent that has what a tent takes puts one up. An agent that does not
    /// goes and gets the thing it is shortest of, which is the same answer a
    /// person would give and turns a wasted turn into a useful one.
    pub(in crate::analytics) fn raising_a_roof(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<Action> {
        use crate::environment::tags::{what_starts_this_roof, what_this_roof_takes, what_would_be_used, Tag};
        use crate::world::BuildingType;

        // What a site of ours is still owed, and these hands are holding:
        // take it there (#371). A tent's skins and a house's poles come in
        // one trip at a time, and this is the trip.
        if let Some(bringing) = self.bringing_to_a_site(agent, agent_position) {
            return Some(bringing);
        }

        let holding = |what: &str| agent.how_many_i_have(what);

        // Which roof this one is after: a house for a household that farms
        // here and has none, a tent for anybody with no roof of their own.
        // With one already, the camp's jobs are the work (`digging_in`).
        let Some(wanted) = self.the_roof_this_one_wants(agent) else {
            return self.digging_in(agent, agent_position);
        };

        // A site of ours for it, going up and owed something these hands do
        // not hold: go and get it. A house's, by the farmstead (#469).
        let farmstead = self.our_own_farmstead(agent).map(|index| {
            let at = self.world.farmsteads[index].at;
            (at.x, at.y)
        });
        let site = match wanted {
            BuildingType::SmallHouse => self.a_house_of_ours(agent, false, farmstead),
            _ => self.a_roof_of_our_own(agent, Some(wanted), false),
        };
        if let Some(site) = site {
            if let Some((tag, _)) = site.still_wants().first().copied() {
                return match tag {
                    Tag::FlexibleCovering => self.skins_for_a_roof(agent, agent_position),
                    Tag::Cordage if agent.how_many_i_have("wood") >= 1 => Some(Action::Craft {
                        item_type: "lashing".to_string(),
                    }),
                    _ => Some(Action::Gather { resource_type: "wood".to_string() }),
                };
            }
            // Owed nothing and not finished: it is the job
            return self.digging_in(agent, agent_position);
        }

        // No site yet, and not a skin to begin a tent with: the skins first,
        // or cover meanwhile. A frame nobody can cover is eight poles spent
        // on nothing, and the poles would have been tonight's brush hut.
        let a_covering_in_hand = crate::environment::tags::everything_that_is(Tag::FlexibleCovering)
            .any(|called| holding(called) > 0);
        // In the tent's own order: its poles, then a skin, then the cord. An
        // empty pack goes for wood; poles and no skin, for skins.
        let poles_in_hand = what_starts_this_roof(wanted)
            .and_then(|wants| what_would_be_used(&wants[..1], &holding).err())
            .is_none();
        if wanted == BuildingType::SkinTent && poles_in_hand && !a_covering_in_hand {
            return self.skins_for_a_roof(agent, agent_position);
        }

        // Start one with the frame in hand.
        let short_of = what_starts_this_roof(wanted)
            .and_then(|wants| what_would_be_used(wants, &holding).err());

        match short_of {
            // A house goes up at the household's farmstead, or by its hearth
            // without one, whoever is standing where (#469); a tent where its
            // builder is
            None => Some(Action::Build {
                structure_type: Self::what_they_call_this_roof(wanted).to_string(),
                position: if wanted == BuildingType::SmallHouse {
                    let home = farmstead.unwrap_or_else(|| Self::where_this_one_lives(agent));
                    (home.0, home.1, agent_position.2)
                } else {
                    agent_position
                },
            }),

            // Cord is made from a branch's bark where a branch is to hand
            Some((Tag::Cordage, _)) if agent.how_many_i_have("wood") >= 1 => Some(Action::Craft {
                item_type: "lashing".to_string(),
            }),

            // **Not a walk to the timber he remembers.** That was built and
            // measured and it costs: over two blocks of 32 worlds it took
            // person-days from 215,333 to 211,833 and settlements out of their
            // first winter from 22 of 64 to 20, and - the number that says
            // what happened - **burrows finished from 22 to 5 and the camp's
            // larder from 30,745 items to 12,340.** Twenty paces spent on
            // timber is twenty paces not spent digging the hole the store goes
            // under. In this model the thing worth doing is nearly always the
            // thing under his feet, and a walk displaces it. See ISSUES_FOUND
            // #194. `Gather` takes from what is within a forage.
            //
            // But a tent short of its frame with brush for a hut in the pack
            // puts the hut up first: cover tonight, the tent when the poles
            // come (#349).
            Some((Tag::Pole, _)) | Some((Tag::Cordage, _)) => {
                let a_hut = what_this_roof_takes(BuildingType::BrushHut)
                    .is_some_and(|wants| what_would_be_used(wants, &holding).is_ok());
                let here = crate::world::Position::new(agent_position.0, agent_position.1);
                if wanted == BuildingType::SkinTent && a_hut && self.world.get_building_at(&here).is_none() {
                    return Some(Action::Build {
                        structure_type: "brushhut".to_string(),
                        position: agent_position,
                    });
                }
                Some(Action::Gather { resource_type: "wood".to_string() })
            }
            Some(_) => self.digging_in(agent, agent_position),
        }
    }

    /// Skins for a roof, and cover meanwhile.
    ///
    /// Hides do not grow on bushes, so they are hunted for - and only with an
    /// animal to take them from: going after skins starts with a spear, and
    /// nobody makes a spear for a roof with nothing in sight to throw it at
    /// (#352). Without one, a brush hut if the pack holds one, and failing
    /// that, digging in: a roof tonight while the tent waits on its skins.
    fn skins_for_a_roof(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<Action> {
        use crate::environment::tags::{what_this_roof_takes, what_would_be_used};
        use crate::world::BuildingType;

        if let Some(hunt) = self
            .the_best_prey_for_its_skin(agent, agent_position)
            .and_then(|_| self.going_after_skins(agent, agent_position))
        {
            return Some(hunt);
        }
        let holding = |what: &str| agent.how_many_i_have(what);
        let a_hut = what_this_roof_takes(BuildingType::BrushHut)
            .is_some_and(|wants| what_would_be_used(wants, &holding).is_ok());
        let here = crate::world::Position::new(agent_position.0, agent_position.1);
        if a_hut && !agent.surroundings.under_shelter && self.world.get_building_at(&here).is_none() {
            return Some(Action::Build {
                structure_type: "brushhut".to_string(),
                position: agent_position,
            });
        }
        self.digging_in(agent, agent_position)
    }

    /// Whether a roof is this one's own, or their household's: their own,
    /// their partner's, or - for somebody grown who has not paired - their
    /// kin's, whose roof they still live under (#371).
    pub(in crate::analytics) fn is_this_roof_ours(
        agent: &crate::agents::Agent,
        belongs: crate::world::Belongs,
    ) -> bool {
        match belongs {
            crate::world::Belongs::To(whose) if whose == agent.id => true,
            crate::world::Belongs::To(whose) => match agent.my_partner() {
                Some(partner) => whose == partner,
                None => agent.is_this_my_kin(whose),
            },
            _ => false,
        }
    }

    /// A roof of this household's, of a kind if one is named: a finished one
    /// when `finished`, and one still going up when not.
    pub(in crate::analytics) fn a_roof_of_our_own(
        &self,
        agent: &crate::agents::Agent,
        kind: Option<crate::world::BuildingType>,
        finished: bool,
    ) -> Option<&crate::world::Building> {
        self.world.buildings.iter().find(|roof| {
            kind.is_none_or(|kind| roof.building_type == kind)
                && roof.is_completed() == finished
                && Self::is_this_roof_ours(agent, roof.belongs())
        })
    }

    /// The age at which somebody puts up a roof of their own.
    pub(in crate::analytics) const OLD_ENOUGH_TO_RAISE_A_ROOF: u32 = 16;

    /// Which roof this one is after, if any (#371).
    ///
    /// **A house** for a household tied to this ground - crops standing on
    /// fields by its hearth - that has no house. That is the line the
    /// construction path draws: a framed hut is what a people puts up once
    /// it stays, and a people stays once it farms.
    ///
    /// **A tent** for anybody grown with no tent or house of their
    /// household's. Brush is cover for a night or a season and not a roof of
    /// one's own; a burrow is a hole.
    pub(in crate::analytics) fn the_roof_this_one_wants(
        &self,
        agent: &crate::agents::Agent,
    ) -> Option<crate::world::BuildingType> {
        use crate::world::BuildingType;

        if agent.state.years_old() < Self::OLD_ENOUGH_TO_RAISE_A_ROOF {
            return None;
        }
        // A house counts only by the household's farmstead, when it has
        // one (#469): a household whose home has gone after its fields
        // builds again there.
        let farmstead = self.our_own_farmstead(agent).map(|index| {
            let at = self.world.farmsteads[index].at;
            (at.x, at.y)
        });
        let a_house = |finished| self.a_house_of_ours(agent, finished, farmstead).is_some();
        if a_house(true) {
            return None;
        }
        if self.tied_to_this_ground(agent) || farmstead.is_some() || a_house(false) {
            return Some(BuildingType::SmallHouse);
        }
        let a_tent = |finished| self.a_roof_of_our_own(agent, Some(BuildingType::SkinTent), finished);
        if a_tent(true).is_some() {
            return None;
        }
        Some(BuildingType::SkinTent)
    }

    /// A house of this household's, finished or going up, within a walk of
    /// its farmstead if it has one (#469).
    pub(in crate::analytics) fn a_house_of_ours(
        &self,
        agent: &crate::agents::Agent,
        finished: bool,
        farmstead: Option<(i32, i32)>,
    ) -> Option<&crate::world::Building> {
        let walk = Self::FIELD_WALK_RADIUS as i32;
        self.world.buildings.iter().find(|roof| {
            roof.building_type == crate::world::BuildingType::SmallHouse
                && roof.is_completed() == finished
                && Self::is_this_roof_ours(agent, roof.belongs())
                && farmstead.is_none_or(|at| Self::within(at, (roof.position.x, roof.position.y), walk))
        })
    }

    /// How far somebody walks to take a site what it is owed: a camp's
    /// width, as for lending a hand.
    pub(in crate::analytics) const HOW_FAR_TO_CARRY_TO_A_SITE: i32 = 2 * Self::HOW_FAR_TO_LEND_A_HAND;

    /// A site of this household's, going up, owed something these hands
    /// hold: hand it over standing on it, or walk there (#371).
    ///
    /// The household's, not the camp's: a tent or a house is somebody's, and
    /// what is carried to it is carried for them. Behind the supper gate, as
    /// any walk back to a roof is.
    pub(in crate::analytics) fn bringing_to_a_site(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<Action> {
        let here = crate::world::Position::new(agent_position.0, agent_position.1);
        let holding = |what: &str| agent.how_many_i_have(what);
        let site = self
            .world
            .buildings
            .iter()
            .filter(|roof| !roof.is_completed() && Self::is_this_roof_ours(agent, roof.belongs()))
            .filter(|roof| {
                (roof.position.x - here.x).abs().max((roof.position.y - here.y).abs())
                    <= Self::HOW_FAR_TO_CARRY_TO_A_SITE
            })
            .filter(|roof| {
                roof.still_wants().iter().any(|(tag, _)| {
                    crate::environment::tags::everything_that_is(*tag).any(|called| holding(called) > 0)
                })
            })
            .min_by_key(|roof| here.distance_to(&roof.position))?;

        let there = (site.position.x, site.position.y, agent_position.2);
        if there == agent_position {
            return Some(Action::Build {
                structure_type: Self::what_they_call_this_roof(site.building_type).to_string(),
                position: agent_position,
            });
        }
        if agent.state.what_the_larder_says.as_ref().is_some_and(|larder| {
            larder.rung == crate::agents::provision::HowLongTheFoodLasts::NotTheDay
        }) {
            return None;
        }
        Some(Action::Move { target: there })
    }

    /// How far a man will walk to lend a hand to a job already going.
    ///
    /// Bounded, and bounded because the walk was measured. Sending somebody
    /// back to a roof unconditionally cost 98,079 person-days against 99,396
    /// over 32 seeded worlds - see `digging_in` - so a job the far side of the
    /// map is not a job, it is a morning gone. This is about a camp, and a
    /// camp is what you can see the smoke of.
    pub(in crate::analytics) const HOW_FAR_TO_LEND_A_HAND: i32 = 20;

    /// **The job this camp has going.**
    ///
    /// Nobody in this model has ever joined a job somebody else started. The
    /// only lookup for a half-built roof was "is there one within two paces of
    /// where I am standing", so a man dug his own burrow beside another man's
    /// half-dug burrow and neither was ever finished; `workers` has sat on
    /// `BuildingState::UnderConstruction` since buildings were written with
    /// nothing to write it, and `SpatialMemoryType::Shelter` has sat in the
    /// memory with no writer either. Those are the same absence seen from
    /// three sides: there was no such thing as *our* job.
    ///
    /// Three rules, and each is doing something:
    ///
    /// 1. **From memory, not from the world.** He goes to a roof he knows
    ///    about - one he started, one he has worked on. Asking the world would
    ///    be the omniscience `nearest_full_pit` was taken out for.
    /// 2. **One he may work on**, by `world::belonging`: his own, his kin's,
    ///    or the camp's. In practice everything the decision layer can raise
    ///    is the camp's, because `is_residential` names only the grand houses
    ///    it cannot build - so this is nearly always yes, and it is here so
    ///    that it stops being yes the day somebody builds a house.
    /// 3. **The one furthest along.** This is the whole of the coordination
    ///    and it is worth being plain about why: a camp that always takes the
    ///    nearest job finishes nothing, and a camp that always takes the one
    ///    nearest done finishes one roof, then the next. Nobody agrees to
    ///    anything and nobody is told what to do - the half-built roof itself
    ///    is what they coordinate through.
    pub(in crate::analytics) fn the_job_this_camp_has_going(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<crate::world::Position> {
        use crate::core::memory::SpatialMemoryType;
        use crate::world::Position;

        let here = Position::new(agent_position.0, agent_position.1);

        agent
            .memory
            .recall_locations(SpatialMemoryType::Shelter)
            .into_iter()
            .filter_map(|remembered| {
                let there = Position::new(remembered.position.0, remembered.position.1);

                if (there.x - here.x).abs() > Self::HOW_FAR_TO_LEND_A_HAND
                    || (there.y - here.y).abs() > Self::HOW_FAR_TO_LEND_A_HAND
                {
                    return None;
                }

                let roof = self
                    .world
                    .buildings
                    .iter()
                    .find(|building| building.position == there)?;

                if roof.is_completed() || !agent.may_i_use(&roof.belongs()).is_mine_to_use() {
                    return None;
                }
                // A site still owed its materials wants carrying to, not
                // hands (#371): `bringing_to_a_site`
                if !roof.still_wants().is_empty() {
                    return None;
                }

                // Furthest along first, nearest second. The ordering is the
                // point; the distance only breaks a tie between two jobs at
                // the same stage.
                let how_far_along = (roof.construction_progress() * 1000.0) as i32;
                Some((there, how_far_along, here.distance_to(&there)))
            })
            .max_by_key(|(_, how_far_along, paces)| (*how_far_along, -(*paces as i32)))
            .map(|(there, _, _)| there)
    }

    /// Digging yourself in, for want of anything to build with.
    ///
    /// Worse than a tent in every way except that it can be done. It wants
    /// ground that will take a hole - the same question the larder asks - and
    /// no roof already standing here, because a settlement that digs a second
    /// burrow on top of the first has spent a morning for nothing.
    pub(in crate::analytics) fn digging_in(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<Action> {
        use crate::world::Position;

        let here = Position::new(agent_position.0, agent_position.1);

        // A roof of one's own that is half up is a reason to go back to it.
        //
        // This used to be a flat "there is a building within two paces, so
        // stop", which was right while nothing could ever finish one and is
        // exactly wrong now that something can: a man dug a burrow, the site
        // was then within two paces of him for ever, and he never went back.
        // Every burrow in every measured world was left half dug for that
        // reason. An unfinished roof is the job; a finished one is the reason
        // there is no job.
        //
        // Ahead of both gates below, and deliberately. Neither applies to
        // carrying on: the hole is already open, so the ground has already
        // answered, and a man who dug half a burrow and then wore his axe out
        // still has hands. Behind them, a settlement would abandon exactly the
        // roofs it had spent the most on.
        let near = self.world.buildings.iter().find(|building| {
            (building.position.x - here.x).abs() <= Self::HOW_CLOSE_TWO_ROOFS_GET
                && (building.position.y - here.y).abs() <= Self::HOW_CLOSE_TWO_ROOFS_GET
        });

        match near {
            // Owed materials: carrying, not digging (#371)
            Some(roof) if !roof.is_completed() && !roof.still_wants().is_empty() => return None,
            Some(roof) if !roof.is_completed() => {
                let there = (roof.position.x, roof.position.y, agent_position.2);

                if there == agent_position {
                    return Some(Action::Build {
                        structure_type: Self::what_they_call_this_roof(roof.building_type)
                            .to_string(),
                        position: agent_position,
                    });
                }

                // Walking back to it is a different matter from finishing it
                // while standing on it, and it waits on supper.
                //
                // The same rung `would_a_better_tool_pay` asks about, for the
                // same reason: a roof pays over a winter, and a winter is no
                // use to somebody with nothing in for tonight. Measured
                // without this, over 32 seeded worlds, person-days came out
                // 98,079 against 99,396 - the walk was costing more than the
                // roof was worth, because `Build` reaches the top of the drive
                // ladder about thirty-six times in eight world-years and the
                // sites were mostly still half dug either way.
                if agent
                    .state
                    .what_the_larder_says
                    .as_ref()
                    .is_some_and(|larder| {
                        larder.rung == crate::agents::provision::HowLongTheFoodLasts::NotTheDay
                    })
                {
                    return None;
                }

                return Some(Action::Move { target: there });
            }
            // A roof already standing here is the reason there is no job.
            Some(_) => return None,
            None => {}
        }

        // **And a job the camp already has going, further off than two paces.**
        //
        // This is what was missing: the lookup above sees only the ground a
        // man is standing on, so two men three paces apart dug two burrows and
        // finished neither. Measured over eight seeded world-years before
        // anything could finish a roof at all, forty-five burrows were dug and
        // forty-five were still going up when the last of the diggers died -
        // and finishing them one at a time was only half the answer, because
        // one man alone still starts a second before he has finished the
        // first.
        //
        // Behind the same supper gate as the walk above, and for the same
        // measured reason: a roof pays over a winter and a winter is no use to
        // somebody with nothing in for tonight.
        if let Some(going_up) = self.the_job_this_camp_has_going(agent, agent_position) {
            let there = (going_up.x, going_up.y, agent_position.2);

            if there == agent_position {
                let what = self
                    .world
                    .buildings
                    .iter()
                    .find(|roof| roof.position == going_up)
                    .map(|roof| Self::what_they_call_this_roof(roof.building_type))
                    .unwrap_or("burrow");

                return Some(Action::Build {
                    structure_type: what.to_string(),
                    position: agent_position,
                });
            }

            if agent
                .state
                .what_the_larder_says
                .as_ref()
                .is_some_and(|larder| {
                    larder.rung == crate::agents::provision::HowLongTheFoodLasts::NotTheDay
                })
            {
                return None;
            }

            return Some(Action::Move { target: there });
        }

        // Something to dig with. The matrix enforces it before the action
        // runs, so choosing this without one spends the turn on a refusal -
        // the pattern that cost a settlement half its winter store three
        // batches ago.
        if agent
            .what_i_have_to_work_with(crate::agents::SkillType::Mining)
            .is_none()
        {
            return None;
        }

        if !self.is_ground_a_pit_will_go_in(here) {
            return None;
        }


        Some(Action::Build {
            structure_type: "burrow".to_string(),
            position: agent_position,
        })
    }

    /// What the `Build` verb calls a roof of this kind.
    ///
    /// The executor takes a string and maps it back to a `BuildingType`, so
    /// carrying on with a roof that is already up needs the spelling that maps
    /// to what is standing there. Anything the decision layer never raises is
    /// not worth a name here and comes back as a tent, which is what the
    /// executor's own fall-through does with a word it does not know.
    pub(in crate::analytics) fn what_they_call_this_roof(
        what: crate::world::BuildingType,
    ) -> &'static str {
        use crate::world::BuildingType;

        match what {
            BuildingType::Burrow => "burrow",
            BuildingType::SmallHouse => "smallhouse",
            BuildingType::MediumHouse => "mediumhouse",
            BuildingType::LargeHouse => "largehouse",
            BuildingType::Workshop => "workshop",
            BuildingType::Storehouse => "storehouse",
            BuildingType::Farm => "farm",
            _ => "tent",
        }
    }

    /// How near one shelter goes to another.
    ///
    /// Two paces. A settlement is people living beside each other, not people
    /// living on top of each other, and without this a camp digs a burrow
    /// every turn for ever.
    pub(in crate::analytics) const HOW_CLOSE_TWO_ROOFS_GET: i32 = 2;

    /// Going to a child of one's own.
    ///
    /// A parent keeps its children near it, and goes to one that has strayed
    /// or that something is stalking. This is the whole of the Protection
    /// drive: it is answered by being where the children are, not by
    /// acquiring anything.
    ///
    /// It matters more than it looks. The young are kept warm by whoever is
    /// beside them, so a parent that wanders off leaves its child to the
    /// weather - and children freezing is what emptied settlements before.
    pub(in crate::analytics) fn protective_action(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<Action> {
        use crate::agents::LifeStage;

        // Somebody of your own, lying ill within reach, and something in the
        // pack for it: that is what looking after your own comes to before
        // it comes to standing between them and a wolf.
        if let Some(sick) = self.one_of_mine_who_is_ill(agent, agent_position) {
            return Some(Action::Treat { who: Some(sick) });
        }

        // And one of your own going bare in the cold.
        //
        // Clothing hangs off two drives now, which is what was asked for and
        // what the model always implied: Shelter is a coat for yourself,
        // Protection is a coat for your child. A garment in hand goes to the
        // child that has none; with none in hand, making one is the errand,
        // and `clothing_action` already knows how to cut flax and sew it.
        //
        // Both of those are behind the ill and in front of the wolf, on the
        // same reasoning as the line above: a thing that is happening to a
        // child now beats a thing that is wearing it down, and a wolf beats
        // both.
        if let Some(bare) = self.one_of_mine_who_is_bare(agent) {
            if Self::garment_to_put_on(agent).is_some() {
                return Some(Action::GiveTo { to: bare });
            }

            if let Some(garment) = Self::garment_to_make(agent) {
                return Some(Action::MakeClothing { garment });
            }
        }

        // Only the small ones. An adolescent can look after itself.
        let mine: Vec<(i32, i32, i32)> = self
            .population
            .agents
            .iter()
            .filter(|child| child.state.is_alive)
            .filter(|child| child.parent_ids.contains(&agent.id))
            .filter(|child| {
                matches!(child.state.life_stage, LifeStage::Infant | LifeStage::Child)
            })
            // And a child too small to walk away is with whichever parent it
            // is kept with, not with both. `the_small_stay_with_their_people`
            // puts it on the first of its parents still living, so to the
            // other parent it was always wherever that one was - more often
            // than not past the leash, or near something with teeth - and
            // that parent walked after it. Measured, a quarter of every
            // parent's turns went on it, and parents gathered and ate at half
            // the rate of anybody else. See ISSUES_FOUND #256.
            //
            // Nor to one in their own arms. A child being carried catches up
            // with whoever carries it at the start of the next turn, so one
            // step taken left it a pace behind - and with anything with teeth
            // about, the parent was sent back for it, a step there and a step
            // back, turn after turn. Measured after the first half of this, 14%
            // of a hungry parent's turns still went on it. A small child is
            // wherever its carrier is; only a child who can walk off can be
            // walked after. See ISSUES_FOUND #259.
            .filter(|child| child.state.years_old() >= LifeStage::KEPT_WITH_A_PARENT_UNTIL)
            .map(|child| child.state.position)
            .collect();

        if mine.is_empty() {
            return None;
        }

        // Anything with teeth near one of them brings a parent at a run
        // A child already at this one's feet is as guarded as walking can
        // make it. Going to it was a `Move` to the tile underfoot, which the
        // walker books as done - and this branch sits above eating, so for as
        // long as a wolf hung about, a parent did nothing else. Traced
        // through a second winter: eight days of it, the reserve falling from
        // 0.60 to 0.43, standing on a pit. See ISSUES_FOUND #255.
        let hunted = mine
            .iter()
            .filter(|child| (child.0, child.1) != (agent_position.0, agent_position.1))
            .find(|child| {
                self.world
                    .get_animals_in_radius((child.0, child.1), Self::DANGER_TO_A_CHILD as f32)
                    .into_iter()
                    .any(|animal| {
                        animal.is_alive()
                            && !animal.is_domesticated
                            && self
                                .world
                                .animals
                                .get_species(&animal.species_id)
                                .map(|species| !species.prey_species.is_empty())
                                .unwrap_or(false)
                    })
            });

        if let Some(child) = hunted {
            return Some(Action::Move {
                target: (child.0, child.1, agent_position.2),
            });
        }

        // Otherwise, the one that has wandered furthest off
        // **A hungry parent with supper in hand eats it first.** A child that
        // has only wandered, and is not near anything with teeth, will still
        // be there in half an hour. Measured over seed 0's first eight
        // years, this branch was what a grown person at hunger 0.9 or more
        // did on 15,707 turns, 3,254 of them holding something to eat; it
        // stood above eating, and in a famine winter a parent trailed a
        // child foraging out at the edge of the leash until they died
        // (#303).
        let hungry_with_supper = agent
            .drives
            .get(crate::core::DriveType::Hunger)
            .is_some_and(|hunger| hunger.is_active())
            && agent.has_edible_food();
        if hungry_with_supper {
            return None;
        }

        // **And a child with somebody grown beside it is minded.** The child's
        // own rule (`keeping_close_to_somebody_grown`) is content with any
        // grown person within reach, or a roof; this one sent the parent
        // after it regardless, so a child foraging beside its aunt drew its
        // father off his work. The two now agree.
        let strayed = mine
            .iter()
            .filter(|child| !self.is_this_child_minded(**child))
            .map(|child| {
                let distance = (child.0 - agent_position.0)
                    .abs()
                    .max((child.1 - agent_position.1).abs());
                (child, distance)
            })
            .max_by_key(|(_, distance)| *distance)
            .filter(|(_, distance)| *distance > Self::CHILD_LEASH);

        strayed.map(|(child, _)| Action::Move {
            target: (child.0, child.1, agent_position.2),
        })
    }

    /// How far an agent will walk to break new ground
    /// Whether a child standing here has somebody grown within a leash of it,
    /// or a roof: the same as the child's own rule for being close enough
    /// (`keeping_close_to_somebody_grown`), so that parent and child agree.
    pub(in crate::analytics) fn is_this_child_minded(&self, at: (i32, i32, i32)) -> bool {
        let near = |x: i32, y: i32| (x - at.0).abs().max((y - at.1).abs()) <= Self::CHILD_LEASH;
        self.world.buildings.iter().any(|roof| near(roof.position.x, roof.position.y))
            || self.population.agents.iter().any(|them| {
                them.state.is_alive
                    && Self::how_far_from_a_grown_person_this_one_may_be(them.state.life_stage).is_none()
                    && near(them.state.position.0, them.state.position.1)
            })
    }

    pub(in crate::analytics) const FIELD_WALK_RADIUS: u32 = 12;


    /// Whether ground at a place is no ground for this one to break: their
    /// household has not settled to farm, or it is more than a walk to a
    /// field from its farmstead (#425, #468, #469). A field is sown for its
    /// harvest, and the harvest goes looking within a walk of home.
    pub(in crate::analytics) fn too_far_out_to_break(&self, agent: &crate::agents::Agent, at: (i32, i32)) -> bool {
        self.the_farmstead_of(agent)
            .is_none_or(|settled| !Self::within(settled, at, Self::FIELD_WALK_RADIUS as i32))
    }

    /// How many fields a farmstead wants within a walk of it
    pub(in crate::analytics) const FIELDS_WANTED: usize = 6;

    /// Getting dressed, in whatever order the situation needs: put on what is
    /// already made, make what there is material for, or go and gather it.
    ///
    /// Only a cold agent bothers. Insulation was always zero before this,
    /// because nothing ever drove an agent to make or wear anything, so cold
    /// was a thing agents endured for their whole lives rather than solved.
    ///
    /// With `immediate_only` this reports only what can be done on the spot,
    /// which is what outranks walking to shelter: pulling on a coat you are
    /// already carrying beats crossing a field to get out of the wind, and
    /// going off to cut flax does not.
    pub(in crate::analytics) fn clothing_action(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
        immediate_only: bool,
    ) -> Option<Action> {
        if !Self::wants_more_clothing(agent) {
            return None;
        }

        if let Some(garment) = Self::garment_to_put_on(agent) {
            return Some(Action::WearClothing { garment });
        }

        if let Some(garment) = Self::garment_to_make(agent) {
            return Some(Action::MakeClothing { garment });
        }

        // And where the only thing wanting is a point to sew with, getting one
        // is the errand. Flint answers `PiercingTool`, `smash:stone` makes
        // flint, and that working is one everybody is born knowing - so the
        // whole of the want is a stone, and a stone is the commonest thing
        // there is. This is what makes the tool load-bearing rather than
        // merely required: wanting a coat is now a reason to go and knap.
        if !Self::has_something_to_pierce_with(agent) {
            if agent.how_many_i_have("stone") > 0 {
                return Some(Action::Work {
                    verb: "smash".to_string(),
                    to: "stone".to_string(),
                });
            }
            if self.could_this_gather_come_to_anything(agent, agent_position, "stone") {
                return Some(Action::Gather {
                    resource_type: "stone".to_string(),
                });
            }
        }

        if immediate_only {
            return None;
        }

        // Gathering reaches only as far as foraging does, so a patch further
        // off than that is somewhere to walk to first
        let (material, patch) = self.material_to_gather(agent, agent_position)?;

        let from = crate::world::Position::new(agent_position.0, agent_position.1);
        if from.distance_to(&patch) > Self::FORAGE_RADIUS {
            return Some(Action::Move {
                target: (patch.x, patch.y, agent_position.2),
            });
        }

        Some(Action::Gather {
            resource_type: material,
        })
    }

    /// Whether standing on this tile counts as being under cover
    pub(in crate::analytics) fn is_shelter_tile(&self, position: &crate::world::Position) -> bool {
        use crate::world::TerrainType;

        let in_building = self
            .world
            .get_building_at(position)
            .map(|building| building.is_a_roof())
            .unwrap_or(false);

        let in_woodland = self
            .world
            .grid
            .get_tile(position)
            .map(|tile| matches!(tile.terrain.terrain_type, TerrainType::Forest))
            .unwrap_or(false);

        in_building || in_woodland
    }

    /// Whether this tile is cover of a particular kind: whose roof it is.
    ///
    /// The same walk as `is_shelter_tile`, asked with a claim in mind. Four
    /// answers between them cover exactly what `is_shelter_tile` covered - a
    /// completed building or a wood - so splitting them takes nothing away
    /// from anybody; what it buys is that `UseOwnedShelter`,
    /// `UseHouseholdShelter` and `ShareCommunalShelter` stop being three names
    /// for one thing. All three were declared `NotYet("shelter has no owner,
    /// so somebody else's is not a different thing from one's own")`, and that
    /// is the sentence this makes untrue.
    pub(in crate::analytics) fn is_this_roof_mine_to_use(
        &self,
        agent: &crate::agents::Agent,
        position: &crate::world::Position,
        which: WhoseRoof,
    ) -> bool {
        use crate::world::TerrainType;

        let roof = self
            .world
            .get_building_at(position)
            .filter(|building| building.is_a_roof());

        match which {
            WhoseRoof::Natural => self
                .world
                .grid
                .get_tile(position)
                .is_some_and(|tile| matches!(tile.terrain.terrain_type, TerrainType::Forest)),

            _ => roof.is_some_and(|building| Self::is_this_building_mine_to_use(agent, building, which)),
        }
    }

    /// Whether this finished building is a roof of the kind asked for, to
    /// this agent. `Natural` is never a building.
    fn is_this_building_mine_to_use(
        agent: &crate::agents::Agent,
        building: &crate::world::Building,
        which: WhoseRoof,
    ) -> bool {
        use crate::world::belonging::{Access, Belongs};

        match which {
            WhoseRoof::Natural => false,

            WhoseRoof::HisOwn => building.belongs() == Belongs::To(agent.id),

            WhoseRoof::AKinsmans => {
                matches!(agent.may_i_use(&building.belongs()), Access::ByKinship(_))
            }

            // Nobody's and everybody's are one case here: an unclaimed roof
            // and the settlement's own are the same thing to walk into.
            WhoseRoof::TheSettlements => {
                matches!(building.belongs(), Belongs::ToUsAll | Belongs::ToNobody)
            }
        }
    }

    /// Closest cover of a given kind the agent can walk to.
    ///
    /// `nearest_shelter_from` with the claim asked on the way past, so the
    /// four ways of getting under a roof search the same map and come back
    /// with different tiles.
    pub(in crate::analytics) fn nearest_roof_of_this_kind(
        &self,
        agent: &crate::agents::Agent,
        position: (i32, i32, i32),
        which: WhoseRoof,
    ) -> Option<crate::world::Position> {
        use crate::world::Position;
        use std::collections::{BTreeSet, VecDeque};

        const MAX_VISITED: usize = 4096;

        // A roof that is a building can only be found if there is such a
        // building somewhere. Most people have no roof of their own and no
        // kinsman's, and each asking walked four thousand cells to learn it,
        // every turn they were cold. See ISSUES_FOUND #306.
        if !matches!(which, WhoseRoof::Natural)
            && !self
                .world
                .buildings
                .iter()
                .filter(|building| building.is_a_roof())
                .any(|building| Self::is_this_building_mine_to_use(agent, building, which))
        {
            return None;
        }

        let start = (position.0, position.1);
        let mut queue = VecDeque::new();
        let mut seen = BTreeSet::new();

        queue.push_back(start);
        seen.insert(start);

        let mut visited = 0usize;

        while let Some(current) = queue.pop_front() {
            visited += 1;
            if visited > MAX_VISITED {
                break;
            }

            let candidate = Position::new(current.0, current.1);

            if self.is_this_roof_mine_to_use(agent, &candidate, which) {
                return Some(candidate);
            }

            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let next = (current.0 + dx, current.1 + dy);

                if !seen.insert(next) {
                    continue;
                }

                if self.is_passable_tile(next.0, next.1) {
                    queue.push_back(next);
                }
            }
        }

        None
    }

    /// Closest cover the agent can actually walk to, by walking distance.
    ///
    /// Reachability rather than raw proximity: a hut across a lake is no use,
    /// and heading for one leaves the agent stepping back and forth in the
    /// weather instead of sheltering. `None` means there is nowhere to go, and
    /// the agent is better off getting on with something it can accomplish.
    pub(in crate::analytics) fn nearest_shelter_from(&self, position: (i32, i32, i32)) -> Option<crate::world::Position> {
        use crate::world::Position;
        use std::collections::{BTreeSet, VecDeque};

        const MAX_VISITED: usize = 4096;

        let start = (position.0, position.1);

        let mut queue = VecDeque::new();
        let mut seen = BTreeSet::new();

        queue.push_back(start);
        seen.insert(start);

        let mut visited = 0usize;

        while let Some(current) = queue.pop_front() {
            visited += 1;
            if visited > MAX_VISITED {
                break;
            }

            let candidate = Position::new(current.0, current.1);

            if self.is_shelter_tile(&candidate) {
                return Some(candidate);
            }

            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let next = (current.0 + dx, current.1 + dy);

                if !seen.insert(next) {
                    continue;
                }

                if self.is_passable_tile(next.0, next.1) {
                    queue.push_back(next);
                }
            }
        }

        None
    }

    /// Whether the agent is currently standing in a completed building
    pub(in crate::analytics) fn agent_has_shelter(&self, agent_index: usize) -> bool {
        use crate::world::Position;

        let agent = &self.population.agents[agent_index];
        let pos = Position::new(agent.state.position.0, agent.state.position.1);

        self.world
            .get_building_at(&pos)
            .map(|building| building.is_a_roof())
            .unwrap_or(false)
    }

    /// One of this agent's own, ill, close enough to hand something to.
    ///
    /// Kin rather than anybody, because `Protection` is the drive for one's
    /// own and a settlement where everybody doses everybody is a settlement
    /// with no herbs left by Tuesday. Nearest first.
    fn one_of_mine_who_is_ill(
        &self,
        agent: &crate::agents::Agent,
        agent_position: (i32, i32, i32),
    ) -> Option<uuid::Uuid> {
        // Nothing to give is nothing to offer.
        agent.what_i_have_for_it_for_somebody_else()?;

        let mut nearest: Option<(i32, uuid::Uuid)> = None;
        for other in self.population.agents.iter() {
            if !other.state.is_alive || other.id == agent.id {
                continue;
            }
            if !other.wants_something_for_it() {
                continue;
            }
            let theirs = other.parent_ids.contains(&agent.id)
                || agent.parent_ids.contains(&other.id)
                || other.parent_ids.iter().any(|p| agent.parent_ids.contains(p));
            if !theirs {
                continue;
            }

            let apart = (agent_position.0 - other.state.position.0)
                .abs()
                .max((agent_position.1 - other.state.position.1).abs());
            if apart > Self::HOW_FAR_YOU_WILL_GO_TO_DOSE_YOUR_OWN {
                continue;
            }
            if nearest.map(|(so_far, _)| apart < so_far).unwrap_or(true) {
                nearest = Some((apart, other.id));
            }
        }

        nearest.map(|(_, who)| who)
    }

    /// How far somebody will carry a remedy to one of their own.
    ///
    /// Across the camp, and no further. Anything past that is a journey and
    /// wants an errand rather than a drive.
    const HOW_FAR_YOU_WILL_GO_TO_DOSE_YOUR_OWN: i32 = 12;
}
