//! Deterministic core latency microbenchmark (`06 §5`).
//!
//! Separates engine/index initialization from hot query execution:
//!   - 20 warmup calls + 500 timed hot queries x 3 runs per (locale, mode)
//!   - Prints JSON with exact p50, p95, p99 microseconds for every workload.

use serde_json::json;
use std::time::Instant;
use takhrij_core::TakhrijEngine;
use takhrij_core::questions::{AskRequestV2, Locale, QuestionBundle};

const DEV_MANIFEST: &[u8] = include_bytes!("../tests/fixtures/dev-questions-bundle/manifest.json");
const DEV_BUNDLE: &[u8] = include_bytes!("../tests/fixtures/dev-questions-bundle/bundle.json");
const DEV_EDITIONS: &[u8] = include_bytes!("../tests/fixtures/dev-questions-bundle/editions.json");
const DEV_GRAPH: &[u8] = include_bytes!("../tests/fixtures/dev-questions-bundle/graph.json");

fn req(q: &str, loc: Locale) -> AskRequestV2 {
    AskRequestV2 {
        schema_version: 2,
        question: q.to_string(),
        input_locale: loc,
        output_locale: loc,
        previous_topic: None,
    }
}

fn percentiles(samples_us: &mut [u64]) -> (u64, u64, u64) {
    samples_us.sort_unstable();
    let n = samples_us.len();
    let p50 = samples_us[n / 2];
    let p95 = samples_us[(n * 95) / 100];
    let p99 = samples_us[(n * 99) / 100];
    (p50, p95, p99)
}

fn measure_runs<F: FnMut(usize)>(mut f: F) -> Vec<serde_json::Value> {
    // 20 warmup calls
    for i in 0..20 {
        f(i);
    }
    let mut runs = Vec::with_capacity(3);
    for _ in 0..3 {
        let mut samples = Vec::with_capacity(500);
        for i in 0..500 {
            let t0 = Instant::now();
            f(i);
            samples.push(t0.elapsed().as_micros() as u64);
        }
        let (p50, p95, p99) = percentiles(&mut samples);
        runs.push(json!({ "p50_us": p50, "p95_us": p95, "p99_us": p99 }));
    }
    runs
}

fn main() {
    let init_t0 = Instant::now();
    let prod = TakhrijEngine::new();
    let init_us = init_t0.elapsed().as_micros() as u64;

    let dev_bundle =
        QuestionBundle::from_raw_files(DEV_MANIFEST, DEV_BUNDLE, DEV_EDITIONS, DEV_GRAPH)
            .expect("valid dev bundle");
    let dev = TakhrijEngine::with_question_bundle(dev_bundle);

    let v1_tr_inputs = [
        "Gıybet haram mı?",
        "Faiz haram mı?",
        "Bakara 2:183",
        "“Dinde zorlama yoktur” hangi ayette geçiyor?",
        "Faiz yasağı günah mı?",
    ];
    let v1_tr = measure_runs(|i| {
        let _ = std::hint::black_box(prod.ask(v1_tr_inputs[i % v1_tr_inputs.len()]));
    });

    let workloads: Vec<(&str, &TakhrijEngine, AskRequestV2)> = vec![
        ("v2_tr_reference", &prod, req("Bakara 2:183", Locale::Tr)),
        (
            "v2_en_reference",
            &prod,
            req("Al-Baqarah 2:183", Locale::En),
        ),
        ("v2_ar_reference", &prod, req("البقرة ٢:١٨٣", Locale::Ar)),
        (
            "v2_tr_search",
            &prod,
            req("“Dinde zorlama yoktur” hangi ayette geçiyor?", Locale::Tr),
        ),
        (
            "v2_en_search",
            &prod,
            req(
                "Which verse contains “There is no compulsion in religion”?",
                Locale::En,
            ),
        ),
        (
            "v2_ar_search",
            &prod,
            req("في أي آية ورد «لَآ إِكْرَاهَ فِى ٱلدِّينِ»؟", Locale::Ar),
        ),
        (
            "v2_tr_explain_dev",
            &dev,
            req("Gıybet haram mı?", Locale::Tr),
        ),
        (
            "v2_en_explain_dev",
            &dev,
            req("Is backbiting forbidden?", Locale::En),
        ),
        (
            "v2_ar_explain_dev",
            &dev,
            req("هل الغيبة حرام؟", Locale::Ar),
        ),
        (
            "v2_tr_abstain",
            &prod,
            req("Faiz yasağı günah mı?", Locale::Tr),
        ),
        (
            "v2_en_abstain",
            &prod,
            req("Is banning usury a sin?", Locale::En),
        ),
        (
            "v2_ar_abstain",
            &prod,
            req("هل تحريم الربا إثم؟", Locale::Ar),
        ),
    ];

    let mut map = serde_json::Map::new();
    map.insert("v1_tr_mixed".into(), json!(v1_tr));
    for (name, eng, r) in workloads {
        let runs = measure_runs(|_| {
            let _ = std::hint::black_box(eng.ask_v2(&r).expect("valid req"));
        });
        map.insert(name.into(), json!(runs));
    }

    let out = json!({
        "engine_init_us": init_us,
        "hot_workloads": map,
    });
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
}
