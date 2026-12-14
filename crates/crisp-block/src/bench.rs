//! Benchmark: `cargo test -p crisp-block --release bench -- --ignored --nocapture`

use std::time::Instant;

use crate::{Decision, Engine, ResourceType};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

const WORDS: &[&str] = &["ad", "track", "pixel", "metric", "cdn", "stat", "beacon", "serve", "media", "click"];
const TLDS: &[&str] = &["com", "net", "io", "org", "co.uk"];

fn domain(r: &mut Rng) -> String {
    format!("{}{}.{}", WORDS[r.below(10) as usize], r.below(400_000), TLDS[r.below(5) as usize])
}

#[test]
#[ignore]
fn bench_50k_rules_100k_requests() {
    let mut r = Rng(0x9E3779B97F4A7C15);
    let mut list = String::new();
    let mut domains = Vec::new();
    for n in 0..50_000u64 {
        let d = domain(&mut r);
        let line = match r.below(100) {
            0..=44 => format!("||{d}^"),
            45..=59 => format!("||{d}^$third-party"),
            60..=74 => format!("/path/ads{n}/*"),
            75..=84 => format!("||{d}/banner{n}.js$script,domain=news.com|~sub.news.com"),
            85..=89 => format!("@@||{d}/allow^"),
            90..=94 => format!("||{d}^$image,important"),
            _ => format!("/ads/{n}/track$subdocument"),
        };
        domains.push(d);
        list.push_str(&line);
        list.push('\n');
    }

    let t = Instant::now();
    let engine = Engine::from_list(&list);
    let parse_ms = t.elapsed().as_secs_f64() * 1000.0;
    let s = engine.stats();
    assert_eq!(s.network + s.exception + s.unsupported + s.invalid, 50_000);

    let types = [ResourceType::Script, ResourceType::Image, ResourceType::XmlHttpRequest, ResourceType::SubDocument];
    let mut urls = Vec::with_capacity(100_000);
    for n in 0..100_000u64 {
        let u = if r.below(100) < 4 {
            let d = &domains[r.below(domains.len() as u64) as usize];
            format!("https://{d}/banner{}.js?x={n}", r.below(50_000))
        } else {
            format!("https://{}/assets/{}/file{n}.{}?v={}", domain(&mut r), r.below(1000), ["js", "png", "css"][r.below(3) as usize], r.below(99))
        };
        urls.push((u, types[r.below(4) as usize]));
    }

    let mut times = Vec::with_capacity(urls.len());
    let (mut blocked, mut allowed) = (0usize, 0usize);
    let total = Instant::now();
    for (u, ty) in &urls {
        let t = Instant::now();
        let v = engine.check(u, "https://news.com/article", *ty);
        times.push(t.elapsed().as_nanos() as u64);
        match v.decision {
            Decision::Block => blocked += 1,
            Decision::Allow => allowed += 1,
            Decision::NoMatch => {}
        }
    }
    let total_ms = total.elapsed().as_secs_f64() * 1000.0;
    times.sort_unstable();
    let avg = times.iter().sum::<u64>() as f64 / times.len() as f64 / 1000.0;
    let p99 = times[times.len() * 99 / 100] as f64 / 1000.0;

    let t = Instant::now();
    let (json, es) = engine.to_webkit_json_with_stats();
    let export_ms = t.elapsed().as_secs_f64() * 1000.0;

    println!("rules: {} network, {} exception, {} unsupported, {} invalid", s.network, s.exception, s.unsupported, s.invalid);
    println!("parse+index 50000 rules: {parse_ms:.1} ms");
    println!("100000 checks: total {total_ms:.1} ms, avg {avg:.2} us, p99 {p99:.2} us");
    println!("blocked {blocked}, allowed by exception {allowed}");
    println!("webkit export: {} rules, {} skipped, {} KB, {export_ms:.1} ms", es.exported, es.skipped, json.len() / 1024);
}
