//! Thompson-sampling budget recommendations.
//!
//! The module models outcomes per dollar of each eligible (ad, scope) pair as Gamma-Poisson and
//! splits the agent's planned spend between the plan and the other pairs. It only reads trace files
//! and the request CSV. It never writes `output.csv`.
//!
//! Imports: `serde_json` (traces), `csv` (request budgets).
//! Exports: `Options`, `Arm`, `Spend`, `Recommendation`, `recommend`, `cli`.
//! Functions: `cli`, `recommend`, `eligible`, `plan_of`, `locked`, `p_best`, `split`, `request_budgets`,
//! `read_trace`, `print_recommendation`, `report`, `simulate`, and the `Rng` sampling methods.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::Value;

/// Prior shape: one outcome of prior evidence.
const A0: f64 = 1.0;
/// Prior rate: one dollar of prior spend.
const B0: f64 = 1.0;
/// Usage text of the command group.
const USAGE: &str = "usage: campaign-ops bandit <recommend|report> --traces <dir> --requests <csv> \
[--case <id>] [--seed 7] [--samples 4000] [--explore 0.2] [--rounds 20] [--reps 50]";

/// Sampling settings.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// Seed of the random generator.
    pub seed: u64,
    /// Posterior draws used to estimate P(best).
    pub samples: u32,
    /// Share of the planned spend that goes to pairs outside the plan.
    pub explore: f64,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            seed: 7,
            samples: 4000,
            explore: 0.2,
        }
    }
}

/// One eligible (ad, scope) pair.
#[derive(Debug, Clone, PartialEq)]
pub struct Arm {
    /// Ad variant.
    pub ad_id: String,
    /// Scope of the delivery.
    pub scope_id: String,
    /// Observed spend in USD.
    pub spend_usd: f64,
    /// Observed confirmed outcomes.
    pub outcomes: f64,
    /// Spend limit of the ad, when the trace has one.
    pub cap_usd: Option<f64>,
    /// Probability that this pair has the most outcomes per dollar.
    pub p_best: f64,
}

/// Money for one (ad, scope) pair.
#[derive(Debug, Clone, PartialEq)]
pub struct Spend {
    /// Ad variant.
    pub ad_id: String,
    /// Scope of the delivery.
    pub scope_id: String,
    /// Whole dollars.
    pub usd: u64,
}

/// The result for one case.
#[derive(Debug, Clone, PartialEq)]
pub struct Recommendation {
    /// Eligible pairs with their P(best).
    pub arms: Vec<Arm>,
    /// The agent's plan, in whole dollars (rounded down).
    pub plan: Vec<Spend>,
    /// The recommended split.
    pub split: Vec<Spend>,
    /// Why the split is the plan itself, when it is.
    pub unchanged: Option<&'static str>,
}

/// A seeded splitmix64 generator.
struct Rng(u64);

impl Rng {
    /// Returns a uniform number in (0, 1).
    fn uniform(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        ((z >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }

    /// Returns a standard normal number (Box-Muller).
    fn normal(&mut self) -> f64 {
        let (u, v) = (self.uniform(), self.uniform());
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }

    /// Returns a Gamma(shape, rate) number (Marsaglia-Tsang). `shape` must be at least 1.
    fn gamma(&mut self, shape: f64, rate: f64) -> f64 {
        let d = shape - 1.0 / 3.0;
        let c = 1.0 / (9.0 * d).sqrt();
        loop {
            let x = self.normal();
            let v = (1.0 + c * x).powi(3);
            if v > 0.0 && self.uniform().ln() < 0.5 * x * x + d - d * v + d * v.ln() {
                return d * v / rate;
            }
        }
    }

    /// Returns a Poisson(mean) number. Adds Knuth draws of mean 30 at most.
    fn poisson(&mut self, mut mean: f64) -> f64 {
        let mut count = 0.0;
        while mean > 0.0 {
            let step = mean.min(30.0);
            let limit = (-step).exp();
            let mut product = self.uniform();
            while product > limit {
                count += 1.0;
                product *= self.uniform();
            }
            mean -= step;
        }
        count
    }

    /// Returns the index of the largest posterior draw over (spend, outcomes) pairs.
    fn best_draw(&mut self, data: &[(f64, f64)]) -> usize {
        let mut best = (0, f64::MIN);
        for (i, (spend, outcomes)) in data.iter().enumerate() {
            let rate = self.gamma(A0 + outcomes, B0 + spend);
            if rate > best.1 {
                best = (i, rate);
            }
        }
        best.0
    }
}

/// Reads the pairs that meet the limit and have confirmed outcomes.
fn eligible(trace: &Value) -> Vec<Arm> {
    let rows = trace["evidence"].as_array().map_or(&[][..], Vec::as_slice);
    rows.iter()
        .filter(|r| r["meets_limit"] == true && r["outcome_status"] == "confirmed")
        .filter_map(|r| {
            let spend_usd = r["spend_usd"].as_f64().filter(|s| *s > 0.0)?;
            Some(Arm {
                ad_id: r["ad_id"].as_str()?.to_owned(),
                scope_id: r["scope_id"].as_str()?.to_owned(),
                spend_usd,
                outcomes: r["outcomes"].as_f64().filter(|o| *o >= 0.0)?,
                cap_usd: r["ad_limit_usd"].as_f64(),
                p_best: 0.0,
            })
        })
        .collect()
}

/// Reads the agent's plan in whole dollars.
fn plan_of(trace: &Value) -> Vec<Spend> {
    let rows = trace["plan"]["allocations"].as_array();
    rows.map_or(&[][..], Vec::as_slice)
        .iter()
        .filter_map(|r| {
            Some(Spend {
                ad_id: r["ad_id"].as_str()?.to_owned(),
                scope_id: r["scope_id"].as_str()?.to_owned(),
                usd: r["amount_usd"].as_f64()?.floor() as u64,
            })
        })
        .collect()
}

/// Says why the plan cannot be split, if a rule of the request forbids it.
fn locked(trace: &Value) -> Option<&'static str> {
    let spec = &trace["spec"];
    let filled = |key: &str| spec[key].as_array().is_some_and(|a| !a.is_empty());
    if !trace["test"].is_null() {
        Some("the plan is a test with a fixed price")
    } else if filled("booking_options") {
        Some("the request sells fixed booking options")
    } else if filled("shared_caps") || !spec["market_limit_pct"].is_null() {
        Some("the request has shared or market caps")
    } else {
        None
    }
}

/// Estimates P(best) of every arm from `samples` posterior draws.
fn p_best(arms: &mut [Arm], options: &Options) {
    let data: Vec<(f64, f64)> = arms.iter().map(|a| (a.spend_usd, a.outcomes)).collect();
    let mut wins = vec![0u32; arms.len()];
    let mut rng = Rng(options.seed);
    if !data.is_empty() {
        for _ in 0..options.samples {
            wins[rng.best_draw(&data)] += 1;
        }
    }
    for (arm, won) in arms.iter_mut().zip(wins) {
        arm.p_best = f64::from(won) / f64::from(options.samples.max(1));
    }
}

/// Keeps `1 - explore` of each planned amount and splits the rest over the other arms by P(best).
///
/// The plan is cut to `budget` first, so the total never exceeds it. An ad limit can leave money
/// unallocated.
fn split(arms: &[Arm], plan: &[Spend], budget: f64, explore: f64) -> Vec<Spend> {
    let mut room = budget.max(0.0).floor() as u64;
    let mut out: Vec<Spend> = plan.to_vec();
    for s in &mut out {
        s.usd = s.usd.min(room);
        room -= s.usd;
    }
    let others: Vec<&Arm> = arms
        .iter()
        .filter(|a| a.p_best > 0.0)
        .filter(|a| !out.iter().any(|s| s.ad_id == a.ad_id && s.scope_id == a.scope_id))
        .collect();
    let weight: f64 = others.iter().map(|a| a.p_best).sum();
    let total: u64 = out.iter().map(|s| s.usd).sum();
    if weight <= 0.0 || total == 0 {
        return out;
    }
    for s in &mut out {
        s.usd = (s.usd as f64 * (1.0 - explore.clamp(0.0, 1.0))).floor() as u64;
    }
    let pool = total - out.iter().map(|s| s.usd).sum::<u64>();
    let shares: Vec<f64> = others.iter().map(|a| pool as f64 * a.p_best / weight).collect();
    let mut amounts: Vec<u64> = shares.iter().map(|s| s.floor() as u64).collect();
    let mut order: Vec<usize> = (0..shares.len()).collect();
    order.sort_by(|&a, &b| (shares[b].fract()).total_cmp(&shares[a].fract()));
    let left = pool.saturating_sub(amounts.iter().sum());
    for &i in order.iter().take(left as usize) {
        amounts[i] += 1;
    }
    for (arm, amount) in others.iter().zip(amounts) {
        let used: u64 = out.iter().filter(|s| s.ad_id == arm.ad_id).map(|s| s.usd).sum();
        let cap = arm.cap_usd.map_or(u64::MAX, |c| c.floor() as u64);
        let usd = amount.min(cap.saturating_sub(used));
        if usd > 0 {
            out.push(Spend {
                ad_id: arm.ad_id.clone(),
                scope_id: arm.scope_id.clone(),
                usd,
            });
        }
    }
    out
}

/// Recommends a split of the planned spend for one trace.
///
/// # Errors
/// If `budget` or `explore` is not a finite number.
pub fn recommend(trace: &Value, budget: f64, options: &Options) -> Result<Recommendation> {
    anyhow::ensure!(
        budget.is_finite() && options.explore.is_finite(),
        "budget and explore must be finite"
    );
    let mut arms = eligible(trace);
    p_best(&mut arms, options);
    let plan = plan_of(trace);
    let unchanged = locked(trace);
    let explore = if unchanged.is_some() { 0.0 } else { options.explore };
    let split = split(&arms, &plan, budget, explore);
    Ok(Recommendation {
        arms,
        plan,
        split,
        unchanged,
    })
}

/// Reads `case_id -> budget_usd` from the request file.
fn request_budgets(path: &str) -> Result<BTreeMap<String, f64>> {
    let mut reader = csv::Reader::from_path(path).with_context(|| format!("read {path}"))?;
    let header = reader.headers()?.clone();
    let column = |name: &str| {
        header
            .iter()
            .position(|h| h == name)
            .with_context(|| format!("{path} has no column {name}"))
    };
    let (case, budget) = (column("case_id")?, column("budget_usd")?);
    let mut out = BTreeMap::new();
    for row in reader.records() {
        let row = row?;
        let id = row.get(case).context("short row")?.to_owned();
        out.insert(id, row.get(budget).context("short row")?.parse()?);
    }
    Ok(out)
}

/// Reads the trace of one case.
fn read_trace(dir: &str, case: &str) -> Result<Value> {
    let path = Path::new(dir).join(format!("{case}.json"));
    let text = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("parse {}", path.display()))
}

/// Prints one recommendation next to the agent's plan.
fn print_recommendation(case: &str, budget: f64, r: &Recommendation) {
    println!("{case}: budget {budget} USD");
    println!("ad\tscope\toutcomes\tspend_usd\tper_100_usd\tp_best\tplan_usd\trecommended_usd");
    let amount = |list: &[Spend], arm: &Arm| -> u64 {
        list.iter()
            .filter(|s| s.ad_id == arm.ad_id && s.scope_id == arm.scope_id)
            .map(|s| s.usd)
            .sum()
    };
    for a in &r.arms {
        println!(
            "{}\t{}\t{}\t{:.2}\t{:.2}\t{:.3}\t{}\t{}",
            a.ad_id,
            a.scope_id,
            a.outcomes,
            a.spend_usd,
            100.0 * a.outcomes / a.spend_usd,
            a.p_best,
            amount(&r.plan, a),
            amount(&r.split, a)
        );
    }
    let total = |list: &[Spend]| list.iter().map(|s| s.usd).sum::<u64>();
    println!(
        "total plan {} USD, recommended {} USD",
        total(&r.plan),
        total(&r.split)
    );
    if let Some(why) = r.unchanged {
        println!("unchanged: {why}");
    }
}

/// Totals of one simulated policy.
#[derive(Default)]
struct Tally {
    /// Outcomes over all rounds.
    outcomes: f64,
    /// Runs that end on a pair that is not the true best.
    wrong: u32,
}

/// Plays `rounds` rounds of one policy on one case and adds the result to `tally`.
///
/// The true rates are the observed rates. Every pair first gets one noisy probe of
/// `budget / pairs` dollars. Each round the policy puts the whole budget on one pair: the best
/// observed rate (greedy) or the best posterior draw (Thompson sampling).
fn simulate(arms: &[Arm], budget: f64, rounds: u32, thompson: bool, seed: u64, tally: &mut Tally) {
    let rates: Vec<f64> = arms.iter().map(|a| a.outcomes / a.spend_usd).collect();
    let top = rates.iter().copied().fold(0.0, f64::max);
    // The probe stream is separate, so both policies start from the same data.
    let mut probe = Rng(seed);
    let share = budget / arms.len() as f64;
    let mut data: Vec<(f64, f64)> = rates.iter().map(|r| (share, probe.poisson(r * share))).collect();
    let mut rng = Rng(seed ^ 0x5555_5555_5555_5555);
    let observed = |data: &[(f64, f64)]| {
        let mut best = 0;
        for (i, (s, o)) in data.iter().enumerate() {
            if o / s > data[best].1 / data[best].0 {
                best = i;
            }
        }
        best
    };
    for _ in 0..rounds {
        let pick = if thompson {
            rng.best_draw(&data)
        } else {
            observed(&data)
        };
        let got = rng.poisson(rates[pick] * budget);
        data[pick].0 += budget;
        data[pick].1 += got;
        tally.outcomes += got;
    }
    if rates[observed(&data)] < top {
        tally.wrong += 1;
    }
}

/// Prints the numbers over all requests: eligible pairs, uncertain winners and the simulation.
fn report(dir: &str, requests: &str, options: &Options, rounds: u32, reps: u32) -> Result<()> {
    let budgets = request_budgets(requests)?;
    let (mut multi, mut funded, mut uncertain, mut shifted, mut moved) = (0, 0, 0, 0, 0u64);
    let (mut planned, mut locked_cases) = (0u64, 0);
    let (mut greedy, mut thompson) = (Tally::default(), Tally::default());
    let mut oracle = 0.0;
    for (index, (case, budget)) in budgets.iter().enumerate() {
        let r = recommend(&read_trace(dir, case)?, *budget, options)?;
        if r.arms.len() < 2 {
            continue;
        }
        multi += 1;
        let pick = r.plan.iter().max_by_key(|s| s.usd).and_then(|s| {
            r.arms
                .iter()
                .find(|a| a.ad_id == s.ad_id && a.scope_id == s.scope_id)
        });
        if let Some(arm) = pick {
            funded += 1;
            uncertain += u32::from(arm.p_best < 0.8);
            locked_cases += u32::from(r.unchanged.is_some());
        }
        let out: u64 = r
            .split
            .iter()
            .filter(|s| {
                !r.plan
                    .iter()
                    .any(|p| p.ad_id == s.ad_id && p.scope_id == s.scope_id)
            })
            .map(|s| s.usd)
            .sum();
        shifted += u32::from(out > 0);
        moved += out;
        planned += r.plan.iter().map(|s| s.usd).sum::<u64>();
        let top = r
            .arms
            .iter()
            .map(|a| a.outcomes / a.spend_usd)
            .fold(0.0, f64::max);
        oracle += top * budget * f64::from(rounds) * f64::from(reps);
        for rep in 0..reps {
            let seed = options
                .seed
                .wrapping_add((index as u64) << 20)
                .wrapping_add(rep.into());
            simulate(&r.arms, *budget, rounds, false, seed, &mut greedy);
            simulate(&r.arms, *budget, rounds, true, seed, &mut thompson);
        }
    }
    println!(
        "seed {}, samples {}, explore {}",
        options.seed, options.samples, options.explore
    );
    println!("cases: {}", budgets.len());
    println!("cases with at least 2 eligible pairs: {multi}");
    println!("of these, the plan funds an eligible pair: {funded}");
    println!("greedy pick has P(best) below 0.8: {uncertain}");
    println!("funded cases left unchanged by a request rule: {locked_cases}");
    println!("cases where the recommendation moves money: {shifted}");
    println!("money moved: {moved} of {planned} planned USD");
    let runs = f64::from(multi * reps);
    println!("simulation: {rounds} rounds, {reps} repetitions per case, {multi} cases");
    println!("policy\toutcomes per repetition\tshare of best possible\truns ending on a wrong pair");
    for (name, t) in [("greedy", &greedy), ("thompson", &thompson)] {
        println!(
            "{name}\t{:.0}\t{:.2}%\t{:.2}%",
            t.outcomes / f64::from(reps.max(1)),
            100.0 * t.outcomes / oracle,
            100.0 * f64::from(t.wrong) / runs
        );
    }
    Ok(())
}

/// Runs a `campaign-ops bandit` command.
///
/// # Errors
/// On a bad argument or an unreadable trace or request file.
pub async fn cli(args: Vec<String>) -> Result<()> {
    let (command, rest) = args.split_first().context(USAGE)?;
    let mut flags = BTreeMap::new();
    for pair in rest.chunks(2) {
        let [name, value] = pair else {
            anyhow::bail!("{} has no value. {USAGE}", pair[0]);
        };
        let known = [
            "--traces",
            "--requests",
            "--case",
            "--seed",
            "--samples",
            "--explore",
            "--rounds",
            "--reps",
        ];
        anyhow::ensure!(known.contains(&name.as_str()), "unknown flag {name}. {USAGE}");
        flags.insert(name.as_str(), value.as_str());
    }
    let need = |name: &str| flags.get(name).copied().context(USAGE);
    let number = |name: &str, default: &str| {
        let text = flags.get(name).copied().unwrap_or(default).to_owned();
        text.parse::<u32>().with_context(|| format!("bad {name}"))
    };
    let mut options = Options::default();
    if let Some(v) = flags.get("--seed") {
        options.seed = v.parse().context("bad --seed")?;
    }
    options.samples = number("--samples", "4000")?;
    if let Some(v) = flags.get("--explore") {
        options.explore = v.parse().context("bad --explore")?;
    }
    anyhow::ensure!((0.0..=1.0).contains(&options.explore), "--explore must be 0 to 1");
    let (dir, requests) = (need("--traces")?, need("--requests")?);
    match command.as_str() {
        "recommend" => {
            let case = need("--case")?;
            let budget = *request_budgets(requests)?
                .get(case)
                .with_context(|| format!("{case} is not in {requests}"))?;
            let r = recommend(&read_trace(dir, case)?, budget, &options)?;
            print_recommendation(case, budget, &r);
            Ok(())
        }
        "report" => report(
            dir,
            requests,
            &options,
            number("--rounds", "20")?,
            number("--reps", "50")?,
        ),
        _ => anyhow::bail!(USAGE),
    }
}
