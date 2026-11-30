fn rss() -> f64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for line in s.lines() {
        if let Some(v) = line.strip_prefix("VmRSS:") {
            return v.split_whitespace().next().unwrap_or("0").parse::<f64>().unwrap_or(0.0) / 1024.0;
        }
    }
    0.0
}
fn main() {
    let before = rss();
    let b = oc_ai::catalog::models_dev::bundled();
    println!("snapshots={} rss_before={:.0}MiB rss_after={:.0}MiB delta={:.0}MiB",
        b.len(), before, rss(), rss() - before);
}
