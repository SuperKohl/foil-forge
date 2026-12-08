use foil_forge::*;
use serde_json::json;
struct N; impl Cad for N { fn run(&mut self,c:&str,_:&serde_json::Value)->Result<serde_json::Value,Fail>{ Ok(if c=="sketch.create"{json!({"sketch":1})}else{json!({})}) } }
fn main(){
  let cases = [
    ("Modellflieger 12 m/s c=150", json!({"medium":"air","speed":12,"chord":150,"design_cl":0.5})),
    ("Segelflug 30 m/s c=900", json!({"medium":"air","speed":30,"chord":900,"design_cl":0.6,"t_max":18})),
    ("Strebe Wasser 8 m/s c=120", json!({"medium":"sea_water","speed":8,"chord":120,"purpose":"symmetric","t_min":10})),
    ("Hydrofoil 10 m/s c=120", json!({"medium":"sea_water","speed":10,"chord":120,"design_cl":0.4,"depth":0.4})),
    ("Hydrofoil 18 m/s c=120", json!({"medium":"sea_water","speed":18,"chord":120,"design_cl":0.4,"depth":0.4})),
  ];
  for (n,p) in cases { let t=std::time::Instant::now(); let o=entry_analyze(&p).unwrap();
    println!("{n}: {} a={} cpmin={} Re={} sigma={} cavfree={} notes={} ({:?})", o["section"],o["alpha_at_design_cl_deg"],o["cp_min"],o["reynolds"],o["cavitation_number"],o["cavitation_free"],o["notes"],t.elapsed()); }
  let o = entry_rotor(&mut N, &json!({"kind":"turbine","radius":600,"hub_radius":60,"speed":8,"tsr":6,"design_cl":0.9})).unwrap();
  println!("Turbine: {} rpm={} stations={}", o["section"], o["rpm"], o["stations"]);
}
