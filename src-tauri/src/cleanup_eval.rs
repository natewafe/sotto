//! The model-backed AI cleanup evaluation. Not part of the normal test run:
//! it needs llama-server and a model file.
//!
//! ```text
//! SOTTO_LLAMA_SERVER=<llama-server.exe> SOTTO_TEST_CLEANUP_MODEL=<model.gguf> \
//! SOTTO_LLM_DEVICE=Vulkan1|cpu SOTTO_EVAL_OUT=results.json \
//! cargo test --lib cleanup_eval -- --ignored --nocapture
//! ```
//!
//! Optional: `SOTTO_EVAL_MODE=baseline` (the build before tonight: no rules,
//! no parts, the old per-answer time limit), `SOTTO_EVAL_FILTER=<category or
//! id prefix>`, `SOTTO_EVAL_PROMPT=<file>` (try another system prompt),
//! `SOTTO_EVAL_MIN_PASS=<0..1>` (fail below this share; default 0.85, 0 in
//! baseline mode).
//!
//! It runs every case in `scripts/cleanup_cases.json` through
//! `llm_server::clean_text`, the function the app uses, and scores the text
//! that would be typed.

use crate::local_cleanup;
use crate::managers::llm_server::{clean_text, CleanPlan, Device, ServerProcess};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Lowercase words, punctuation dropped (apostrophes removed so "it's" is
/// "its"), for comparing texts.
pub fn norm_words(text: &str) -> Vec<String> {
    let lowered = text.to_lowercase().replace(['\'', '\u{2019}'], "");
    let spaced: String = lowered
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    spaced.split_whitespace().map(str::to_string).collect()
}

fn norm(text: &str) -> String {
    norm_words(text).join(" ")
}

fn contains_phrase(haystack: &str, needle: &str) -> bool {
    let h = format!(" {} ", norm(haystack));
    let n = norm(needle);
    if n.is_empty() {
        // A needle that is only punctuation ("$") is matched as written.
        return haystack.contains(needle.trim());
    }
    h.contains(&format!(" {n} ")) || haystack.to_lowercase().contains(&needle.to_lowercase())
}

const NUMBER_WORDS: &[&str] = &[
    "zero",
    "oh",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
    "twenty",
    "thirty",
    "forty",
    "fifty",
    "sixty",
    "seventy",
    "eighty",
    "ninety",
    "hundred",
    "thousand",
    "million",
    "point",
    "percent",
    "dollars",
    "dollar",
    "cents",
    "and",
    "a",
    "half",
    "pm",
    "am",
    "oclock",
    "first",
    "second",
    "third",
    "fourth",
    "fifth",
    "sixth",
    "seventh",
    "eighth",
    "ninth",
    "tenth",
    "dot",
    "at",
    "degrees",
    "minus",
    "plus",
    "equals",
];

const FILLERS: &[&str] = &[
    "um", "uh", "er", "erm", "ah", "hmm", "mm", "like", "so", "you", "know",
];

/// Share of the input's words missing from the output. Fillers and words in
/// `exempt` (what the case expects to be removed) are not counted.
pub fn dropped_share(input: &str, output: &str, exempt: &[String]) -> f64 {
    let exempt: std::collections::HashSet<String> =
        exempt.iter().flat_map(|e| norm_words(e)).collect();
    let mut available: BTreeMap<String, usize> = BTreeMap::new();
    for w in norm_words(output) {
        *available.entry(w).or_default() += 1;
    }
    let mut counted = 0usize;
    let mut missing = 0usize;
    let mut previous = String::new();
    let output_has_digits = output.chars().any(|c| c.is_ascii_digit());
    for w in norm_words(input) {
        let stutter = w == previous;
        previous = w.clone();
        // Spoken numbers written as digits or symbols are not lost words.
        let now_a_number = output_has_digits && NUMBER_WORDS.contains(&w.as_str());
        if FILLERS.contains(&w.as_str()) || exempt.contains(&w) || stutter || now_a_number {
            continue;
        }
        counted += 1;
        match available.get_mut(&w) {
            Some(n) if *n > 0 => *n -= 1,
            _ => missing += 1,
        }
    }
    if counted == 0 {
        0.0
    } else {
        missing as f64 / counted as f64
    }
}

/// Why a case failed, or `None` when it passed.
pub fn score(case: &Value, output: &str) -> Option<String> {
    let input = case["input"].as_str().unwrap_or_default();
    let strs = |key: &str| -> Vec<String> {
        case[key]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut why = Vec::new();
    let accept = strs("accept");
    if !accept.is_empty() && !accept.iter().any(|a| norm(a) == norm(output)) {
        why.push("not an accepted answer".to_string());
    }
    for item in strs("must_contain") {
        if !item.split('|').any(|alt| contains_phrase(output, alt)) {
            why.push(format!("missing {item:?}"));
        }
    }
    let must_not = strs("must_not");
    for item in &must_not {
        if contains_phrase(output, item) {
            why.push(format!("kept {item:?}"));
        }
    }
    if let Some(max) = case["max_drop"].as_f64() {
        let share = dropped_share(input, output, &must_not);
        if share > max + 1e-9 {
            why.push(format!("dropped {:.0}% of words", share * 100.0));
        }
    }
    if why.is_empty() {
        None
    } else {
        Some(why.join("; "))
    }
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

#[test]
#[ignore]
fn cleanup_eval() {
    let runtime = PathBuf::from(env("SOTTO_LLAMA_SERVER").expect("SOTTO_LLAMA_SERVER"));
    let model = PathBuf::from(env("SOTTO_TEST_CLEANUP_MODEL").expect("SOTTO_TEST_CLEANUP_MODEL"));
    let device = match env("SOTTO_LLM_DEVICE") {
        Some(d) if !d.eq_ignore_ascii_case("cpu") => Device::Gpu(d),
        _ => Device::Cpu,
    };
    let baseline = env("SOTTO_EVAL_MODE").as_deref() == Some("baseline");
    let prompt = env("SOTTO_EVAL_PROMPT")
        .map(|p| std::fs::read_to_string(p).expect("prompt file"))
        .unwrap_or_else(|| local_cleanup::OPENWHISPR_TUNED_PROMPT.to_string());
    let prompt = prompt.trim().to_string();
    let filter = env("SOTTO_EVAL_FILTER");
    let min_pass: f64 = env("SOTTO_EVAL_MIN_PASS")
        .and_then(|v| v.parse().ok())
        .unwrap_or(if baseline { 0.0 } else { 0.85 });

    let cases_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../scripts/cleanup_cases.json");
    let all: Value = serde_json::from_str(&std::fs::read_to_string(&cases_path).unwrap()).unwrap();
    let cases: Vec<&Value> = all["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| match &filter {
            None => true,
            Some(f) => {
                c["category"].as_str() == Some(f.as_str())
                    || c["id"]
                        .as_str()
                        .is_some_and(|id| id.starts_with(f.as_str()))
            }
        })
        .collect();

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let t0 = Instant::now();
        let server = ServerProcess::spawn(&runtime, &model, &device).unwrap();
        server.wait_ready(Duration::from_secs(180)).await.unwrap();
        let loaded = t0.elapsed();
        server.warm_up(&prompt).await;
        println!(
            "mode={} device={device:?} cold start {loaded:.2?}, with warm-up {:.2?}",
            if baseline { "baseline" } else { "current" },
            t0.elapsed()
        );

        let mut results = Vec::new();
        let mut by_cat: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        for case in &cases {
            let input = case["input"].as_str().unwrap();
            let mut plan = if baseline {
                CleanPlan {
                    rules: false,
                    part_words: 0,
                    budget: crate::managers::llm_server::answer_timeout(input),
                    slots: 1,
                }
            } else {
                CleanPlan::standard(input)
            };
            // Quality runs on a busy machine: no time limit, so a slow answer
            // is scored on its words rather than typed as spoken.
            if env("SOTTO_EVAL_NO_TIMEOUT").is_some() {
                plan.budget = Duration::from_secs(600);
            }
            let started = Instant::now();
            let cleaned = clean_text(input, &plan, |part| {
                let server = &server;
                let prompt = &prompt;
                async move {
                    let max_tokens = local_cleanup::max_tokens_for(&part);
                    server
                        .complete(
                            prompt,
                            &local_cleanup::wrap_transcript(&part),
                            max_tokens,
                            Duration::from_secs(120),
                        )
                        .await
                }
            })
            .await;
            let secs = started.elapsed().as_secs_f64();
            let failure = score(case, &cleaned.text);
            let cat = case["category"].as_str().unwrap().to_string();
            let entry = by_cat.entry(cat.clone()).or_default();
            entry.1 += 1;
            entry.0 += usize::from(failure.is_none());
            let id = case["id"].as_str().unwrap();
            println!(
                "{} {id:5} {secs:5.2}s parts={}/{} {:?} | {}",
                if failure.is_none() { "PASS" } else { "FAIL" },
                cleaned.parts_cleaned,
                cleaned.parts,
                cleaned.first_error,
                if cleaned.text.len() > 160 {
                    format!("{}…", cleaned.text.chars().take(160).collect::<String>())
                } else {
                    cleaned.text.clone()
                }
            );
            if let Some(why) = &failure {
                println!("      {why}");
            }
            results.push(json!({
                "id": id, "category": cat, "sub": case["sub"], "input": input,
                "output": cleaned.text, "ok": failure.is_none(), "why": failure,
                "seconds": secs, "words": input.split_whitespace().count(),
                "parts": cleaned.parts, "parts_cleaned": cleaned.parts_cleaned,
                "error": cleaned.first_error.map(|e| format!("{e:?}")),
                "rules_changed": cleaned.rules_changed,
                "answers": cleaned.answers,
            }));
        }
        server.kill();

        let passed: usize = by_cat.values().map(|v| v.0).sum();
        let total: usize = by_cat.values().map(|v| v.1).sum();
        println!("\nper category:");
        for (cat, (ok, n)) in &by_cat {
            println!("  {cat:10} {ok:3}/{n:3}");
        }
        println!(
            "TOTAL {passed}/{total} ({:.1}%)",
            passed as f64 * 100.0 / total.max(1) as f64
        );
        if let Some(out) = env("SOTTO_EVAL_OUT") {
            let summary: BTreeMap<_, _> = by_cat
                .iter()
                .map(|(k, (ok, n))| (k.clone(), format!("{ok}/{n}")))
                .collect();
            std::fs::write(
                out,
                serde_json::to_string_pretty(&json!({
                    "mode": if baseline { "baseline" } else { "current" },
                    "device": format!("{device:?}"),
                    "model": model.file_name().map(|f| f.to_string_lossy().into_owned()),
                    "summary": summary, "passed": passed, "total": total,
                    "results": results,
                }))
                .unwrap(),
            )
            .unwrap();
        }
        assert!(
            passed as f64 >= total as f64 * min_pass,
            "pass rate {passed}/{total} is below {min_pass}"
        );
    });
}

#[cfg(test)]
mod scoring_tests {
    use super::*;

    #[test]
    fn scoring_reads_alternatives_accepts_and_drops() {
        let case = json!({"input": "Meet at four, no wait, at five.", "must_contain": ["five|5"],
            "must_not": ["four"], "accept": ["Meet at five."]});
        assert_eq!(score(&case, "Meet at five."), None);
        assert!(score(&case, "Meet at 5.").is_some(), "not in accept");
        let case = json!({"input": "Tell him to scratch that idea and start fresh.",
            "must_contain": ["scratch that idea"], "must_not": [], "max_drop": 0.15});
        assert_eq!(
            score(&case, "Tell him to scratch that idea and start fresh."),
            None
        );
        assert!(score(&case, "Start fresh.").is_some());
        assert!(dropped_share("um the the cat sat", "The cat sat.", &[]) < 0.01);
    }
}

/// Scores saved eval results again with the current scoring (no model):
///   SOTTO_EVAL_RESCORE=results.json cargo test --lib cleanup_eval_rescore -- --ignored --nocapture
#[test]
#[ignore]
fn cleanup_eval_rescore() {
    let path = env("SOTTO_EVAL_RESCORE").expect("SOTTO_EVAL_RESCORE");
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let cases_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../scripts/cleanup_cases.json");
    let all: Value = serde_json::from_str(&std::fs::read_to_string(&cases_path).unwrap()).unwrap();
    let by_id: BTreeMap<&str, &Value> = all["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["id"].as_str().unwrap(), c))
        .collect();
    let mut by_cat: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut results = saved.clone();
    for r in results["results"].as_array_mut().unwrap() {
        let Some(case) = by_id.get(r["id"].as_str().unwrap()) else {
            continue;
        };
        let failure = score(case, r["output"].as_str().unwrap());
        let entry = by_cat
            .entry(case["category"].as_str().unwrap().to_string())
            .or_default();
        entry.1 += 1;
        entry.0 += usize::from(failure.is_none());
        if let Some(why) = &failure {
            println!("FAIL {} | {} | {why}", r["id"], r["output"]);
        }
        r["ok"] = json!(failure.is_none());
        r["why"] = json!(failure);
    }
    let passed: usize = by_cat.values().map(|v| v.0).sum();
    let total: usize = by_cat.values().map(|v| v.1).sum();
    for (cat, (ok, n)) in &by_cat {
        println!("  {cat:10} {ok:3}/{n:3}");
    }
    println!("TOTAL {passed}/{total}");
    results["summary"] = json!(by_cat
        .iter()
        .map(|(k, (ok, n))| (k.clone(), format!("{ok}/{n}")))
        .collect::<BTreeMap<_, _>>());
    results["passed"] = json!(passed);
    results["total"] = json!(total);
    std::fs::write(&path, serde_json::to_string_pretty(&results).unwrap()).unwrap();
}
