"""Trace every field crop from ripening to its end (#464). Prints only.

    python3 tools/measure/trace_crop_ends.py TREE

Patched into a measurement tree after probe.py. Adds CROP lines: IN (harvest
brought in), FELL (first day of falling, with what stood and what was
picked), GONE (nothing left to pick), each with distance band and how many
live within a walk. Add ^CROP to run.sh's grep; read with crop_ends.py.
"""
import sys
T = sys.argv[1]
def edit(rel, old, new):
    p = T + "/" + rel; s = open(p).read()
    assert s.count(old) == 1, (rel, old[:60], s.count(old))
    open(p, "w").write(s.replace(old, new))
W = "src/world/mod.rs"
edit(W, "use std::collections::BTreeMap;\nuse rand::Rng;\n", """use std::collections::BTreeMap;
use rand::Rng;
pub static P464_RIPE: std::sync::Mutex<BTreeMap<(i32, i32, String), (u32, u32)>> = std::sync::Mutex::new(BTreeMap::new());
pub static P464_OUT: std::sync::Mutex<Vec<((i32, i32), String)>> = std::sync::Mutex::new(Vec::new());
""")
# ripening
edit(W, "                    resource.it_has_ripened();\n", """                    resource.it_has_ripened();
                    P464_RIPE.lock().unwrap().insert((resource.position.x, resource.position.y, format!("{:?}", resource.resource_type)), (today, resource.amount));
""")
# first day of falling
edit(W, "                    self.crops_lost_to_the_season.push(resource.position);\n", """                    self.crops_lost_to_the_season.push(resource.position);
                    let r = P464_RIPE.lock().unwrap().get(&(resource.position.x, resource.position.y, format!("{:?}", resource.resource_type))).copied();
                    P464_OUT.lock().unwrap().push(((resource.position.x, resource.position.y), format!("FELL D{:04} {:?} ripe_on={} stand={} taken={} standing={} workers={}", today, resource.resource_type, r.map(|r| r.0 as i64).unwrap_or(-1), resource.ripe_stand, resource.taken_since_it_ripened, standing_before, resource.put_into_this_crop.len())));
""")
# harvest in, and gone without hands
edit(W, "        let now = self.turn;\n        for resource in self.resources.iter_mut() {\n", "        let now = self.turn;\n        let p464_day = self.days_gone_by;\n        for resource in self.resources.iter_mut() {\n")
edit(W, """            let came_to_an_end = if resource.the_harvest_is_in() {
""", """            let p464_r = P464_RIPE.lock().unwrap().get(&(at.x, at.y, format!("{:?}", resource.resource_type))).copied();
            if resource.the_harvest_is_in() {
                P464_OUT.lock().unwrap().push(((at.x, at.y), format!("IN D{:04} {:?} ripe_on={} stand={} taken={}", p464_day, resource.resource_type, p464_r.map(|r| r.0 as i64).unwrap_or(-1), resource.ripe_stand, resource.taken_since_it_ripened)));
            } else if resource.ripe_stand > 0 && resource.what_can_be_taken() == 0 {
                P464_OUT.lock().unwrap().push(((at.x, at.y), format!("GONE D{:04} {:?} ripe_on={} stand={} taken={} standing={}", p464_day, resource.resource_type, p464_r.map(|r| r.0 as i64).unwrap_or(-1), resource.ripe_stand, resource.taken_since_it_ripened, resource.amount)));
            }
            let came_to_an_end = if resource.the_harvest_is_in() {
""")
edit("src/analytics/happening/soil.rs", """        let fallen = std::mem::take(&mut self.world.field_crop_fallen_where);
""", """        let p464 = std::mem::take(&mut *crate::world::P464_OUT.lock().unwrap());
        for (at, line) in p464 {
            let band = self.how_far_from_home(at);
            let walk = Self::FIELD_WALK_RADIUS as i32;
            let near = self.population.agents.iter().filter(|a| a.state.is_alive).filter(|a| {
                let h = Self::where_this_one_lives(a);
                (h.0 - at.0).abs().max((h.1 - at.1).abs()) <= walk
            }).count();
            println!("CROP {} band={} near={}", line, band, near);
        }
        let fallen = std::mem::take(&mut self.world.field_crop_fallen_where);
""")
print("ok")
