#[path = "../src/adblock.rs"]
mod adblock;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = std::fs::read_to_string(&args[1]).unwrap();
    let t = std::time::Instant::now();
    let out = adblock::convert_abp(&src, &args[1]).unwrap();
    println!("rules={} skipped={} version={} bytes={} time={:?}", out.rules, out.skipped, out.version, out.json.len(), t.elapsed());
    std::fs::write(&args[2], &out.json).unwrap();
}
