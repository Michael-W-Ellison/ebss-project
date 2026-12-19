"""Log each choice of patch for a food gather (#464). Prints only.

    python3 tools/measure/trace_food_gathers.py TREE

Adds a FOODG line each time the patch for a food gather is chosen (by the
gather itself or by a decision asking ahead): what was chosen and its
worth, and the best ripe Food field in reach. Add ^FOODG to run.sh's grep.
"""
import sys
T = sys.argv[1]
def edit(rel, old, new):
    p = T + "/" + rel; s = open(p).read()
    assert s.count(old) == 1, (rel, old[:60], s.count(old))
    open(p, "w").write(s.replace(old, new))
G = "src/analytics/doing/getting.rs"
edit(G, "        let mut best_worth_gathering: f32 = 0.0;\n", "        let mut best_worth_gathering: f32 = 0.0;\n        let mut p464_field: Option<(f32, u32, u32)> = None;\n        let mut p464_fields_seen = 0u32;\n")
edit(G, """                    if worth > best_worth_gathering {
                        best_worth_gathering = worth;
                        nearest_resource = Some((i, distance));
                    }
""", """                    if gathering_food && resource.on_a_field && resource.resource_type == ResourceType::Food {
                        p464_fields_seen += 1;
                        if p464_field.map_or(true, |f| worth > f.0) { p464_field = Some((worth, distance, resource.what_can_be_taken())); }
                    }
                    if worth > best_worth_gathering {
                        best_worth_gathering = worth;
                        nearest_resource = Some((i, distance));
                    }
""")
edit(G, """        }

        nearest_resource
    }
""", """        }

        if gathering_food {
            let chose = nearest_resource.map(|(i, d)| {
                let r = &self.world.resources[i];
                format!("{:?}{} dist={} takeable={}", r.resource_type, if r.on_a_field { "@field" } else { "" }, d, r.what_can_be_taken())
            }).unwrap_or_else(|| "nothing".to_string());
            let field = p464_field.map(|(w, d, t)| format!("worth={:.3} dist={} takeable={}", w, d, t)).unwrap_or_else(|| "none".to_string());
            println!("FOODG D{:04} chose={} worth={:.3} | ripe_food_fields_in_reach={} best={}", self.current_turn / crate::environment::seasons::TICKS_PER_DAY, chose, best_worth_gathering, p464_fields_seen, field);
        }
        nearest_resource
    }
""")
print("ok")
