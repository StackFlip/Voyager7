//! Summarize alternating guest trials; nearest-rank p95 and within-block added cost.
use crate::TaskResult;
use std::{collections::BTreeMap, fmt::Write, fs};
type Trials = BTreeMap<(String, String), BTreeMap<u32, f64>>;

pub fn report(path: &str) -> TaskResult {
    let input = fs::read_to_string(path)?;
    if !input.lines().any(|line| line.trim() == "DONE,suite,0,0") {
        return Err("refusing to summarize an incomplete or failed guest suite".into());
    }
    let mut trials = Trials::new();
    for line in input.lines() {
        read_line(line, &mut trials)?;
    }
    let mut output =
        String::from("| Metric | Mode | Median | p95 | n |\n|---|---|---:|---:|---:|\n");
    for ((metric, mode), values) in &trials {
        let sample: Vec<f64> = values.values().copied().collect();
        let (median, p95) = statistics(&sample)?;
        writeln!(
            output,
            "| {metric} | {mode} | {median:.3} | {p95:.3} | {} |",
            sample.len()
        )?;
    }
    output.push_str("\nWithin-block ring minus off; percentile bootstrap median CI, 10,000 resamples, seed 811.\n\n| Metric | Median added | p95 added | 95% CI median | n pairs |\n|---|---:|---:|---|---:|\n");
    for ((metric, mode), hooked) in &trials {
        if mode != "ring" {
            continue;
        }
        let Some(off) = trials.get(&(metric.clone(), "off".into())) else {
            continue;
        };
        let mut changes = Vec::new();
        for (block, hooked) in hooked {
            if let Some(off) = off.get(block) {
                changes.push(hooked - off);
            }
        }
        paired_row(&mut output, metric, &changes)?;
        if metric.ends_with("elapsed s") {
            let percentages: Vec<f64> = hooked
                .iter()
                .filter_map(|(block, ring)| {
                    off.get(block)
                        .filter(|off| **off > 0.0)
                        .map(|off| (ring / off - 1.0) * 100.0)
                })
                .collect();
            paired_row(&mut output, &format!("{metric} (%)"), &percentages)?;
        }
    }
    let destination = std::path::Path::new(path).with_extension("md");
    fs::write(&destination, &output)?;
    println!("{output}\nSaved {}", destination.display());
    Ok(())
}
fn paired_row(output: &mut String, metric: &str, changes: &[f64]) -> TaskResult {
    let (median, p95) = statistics(changes)?;
    let (low, high) = interval(changes)?;
    writeln!(
        output,
        "| {metric} | {median:+.3} | {p95:+.3} | [{low:+.3}, {high:+.3}] | {} |",
        changes.len()
    )?;
    Ok(())
}
fn read_line(line: &str, trials: &mut Trials) -> TaskResult {
    let mut fields = line.trim().split(',');
    let Some(metric) = fields.next() else {
        return Ok(());
    };
    let mode = fields.next().ok_or("missing trial mode")?;
    let block: u32 = fields.next().ok_or("missing block")?.parse()?;
    let mut values = Vec::new();
    for field in fields {
        if !field.is_empty() {
            values.push(field.parse::<f64>()?);
        }
    }
    if ["wc1", "wc4096", "wf1", "wf4096", "notice"].contains(&metric) {
        let elapsed = values.first().copied().ok_or("missing micro elapsed")?;
        let calls = values.get(1).copied().ok_or("missing call count")?;
        if calls <= 0.0 {
            return Err("zero micro call count".into());
        }
        insert(
            trials,
            &format!("{metric} ns/call"),
            mode,
            block,
            elapsed / calls,
        )?;
    } else if ["type", "dir", "lines"].contains(&metric) {
        for (index, (name, divisor)) in [
            ("elapsed s", 1e9),
            ("process CPU s", 1e7),
            ("conhost CPU s", 1e7),
        ]
        .into_iter()
        .enumerate()
        {
            let value = values
                .get(index)
                .copied()
                .ok_or("missing throughput field")?;
            insert(
                trials,
                &format!("{metric} {name}"),
                mode,
                block,
                value / divisor,
            )?;
        }
    }
    Ok(())
}
fn insert(trials: &mut Trials, metric: &str, mode: &str, block: u32, value: f64) -> TaskResult {
    if !value.is_finite() {
        return Err("non-finite measurement".into());
    }
    if trials
        .entry((metric.into(), mode.into()))
        .or_default()
        .insert(block, value)
        .is_some()
    {
        return Err("duplicate trial/block".into());
    }
    Ok(())
}
fn statistics(sample: &[f64]) -> Result<(f64, f64), Box<dyn std::error::Error>> {
    if sample.is_empty() {
        return Err("empty measurement sample".into());
    }
    let mut sorted = sample.to_vec();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.len() / 2;
    let mut median = *sorted.get(middle).ok_or("missing median")?;
    if sorted.len().is_multiple_of(2) {
        median = (median + sorted.get(middle - 1).ok_or("missing lower median")?) / 2.0;
    }
    let p95 = *sorted
        .get((sorted.len() * 95).div_ceil(100) - 1)
        .ok_or("missing p95")?;
    Ok((median, p95))
}
fn interval(sample: &[f64]) -> Result<(f64, f64), Box<dyn std::error::Error>> {
    let mut state = 811_u64;
    let mut medians = Vec::with_capacity(10000);
    let length = u64::try_from(sample.len())?;
    if length == 0 {
        return Err("no paired measurements".into());
    }
    for _ in 0..10000 {
        let mut resample = Vec::with_capacity(sample.len());
        for _ in 0..sample.len() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let index = usize::try_from(state % length)?;
            resample.push(*sample.get(index).ok_or("bootstrap index")?);
        }
        medians.push(statistics(&resample)?.0);
    }
    medians.sort_by(f64::total_cmp);
    Ok((
        *medians.get(249).ok_or("lower CI")?,
        *medians.get(9749).ok_or("upper CI")?,
    ))
}
