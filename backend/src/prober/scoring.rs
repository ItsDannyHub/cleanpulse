use crate::config::{ScoringProfile, ScoringWeights};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoreInput {
    pub rtt_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
    pub speed_kbps: Option<f64>,
    pub country_blocked: bool,
    pub google_clean: bool,
    pub gemini_ok: bool,
    pub targets_passed: usize,
    pub targets_total: usize,
    pub udp_capable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoreOutput {
    pub score: f64,
    pub eligible: bool,
    pub cap_reason: Option<String>,
}

fn clamp01(v: f64) -> f64 {
    v.clamp(0.0, 1.0)
}

pub fn compute_score(
    input: &ScoreInput,
    profile: ScoringProfile,
    weights: &ScoringWeights,
) -> ScoreOutput {
    if input.country_blocked {
        return ScoreOutput {
            score: 0.0,
            eligible: false,
            cap_reason: Some("blocked_country".into()),
        };
    }

    let rtt = match input.rtt_ms {
        Some(r) if r.is_finite() => r,
        _ => {
            return ScoreOutput {
                score: 0.0,
                eligible: false,
                cap_reason: Some("dead_transport".into()),
            }
        }
    };

    let jitter = input.jitter_ms.unwrap_or(250.0);
    let speed_mbps = input.speed_kbps.unwrap_or(0.0) / 1000.0;

    // Normalized sub-scores [0.0, 1.0]
    let s_latency = clamp01(1.0 - (rtt - 80.0) / (1200.0 - 80.0));
    let s_jitter = clamp01(1.0 - (jitter - 10.0) / (250.0 - 10.0));
    let s_speed = clamp01(speed_mbps / 15.0);
    let s_google = if input.google_clean { 1.0 } else { 0.0 };
    let s_gemini = if input.gemini_ok { 1.0 } else { 0.0 };
    let s_targets = if input.targets_total == 0 {
        1.0
    } else {
        clamp01(input.targets_passed as f64 / input.targets_total as f64)
    };
    let s_udp = if input.udp_capable && jitter <= 100.0 {
        1.0
    } else {
        0.6
    };

    let total_w = weights.gemini
        + weights.google_clean
        + weights.targets
        + weights.speed
        + weights.latency
        + weights.jitter
        + weights.udp;
    let norm = if total_w > 0.0 { total_w } else { 1.0 };

    let mut raw = 100.0
        * (s_gemini * weights.gemini
            + s_google * weights.google_clean
            + s_targets * weights.targets
            + s_speed * weights.speed
            + s_latency * weights.latency
            + s_jitter * weights.jitter
            + s_udp * weights.udp)
        / norm;

    let mut cap_reason = None;
    let mut eligible = true;

    match profile {
        ScoringProfile::AiDev => {
            if !input.google_clean {
                raw = raw.min(39.0);
                eligible = false;
                cap_reason = Some("google_captcha_sorry".into());
            } else if !input.gemini_ok {
                raw = raw.min(39.0);
                eligible = false;
                cap_reason = Some("gemini_blocked".into());
            }
        }
        ScoringProfile::Gaming => {
            if jitter > 200.0 {
                raw *= 0.6;
                cap_reason = Some("high_jitter_penalty".into());
            }
        }
    }

    ScoreOutput {
        score: (raw.clamp(0.0, 100.0) * 10.0).round() / 10.0,
        eligible,
        cap_reason,
    }
}

#[allow(dead_code)]
pub fn select_warm_pool<T: Clone>(items: Vec<(f64, bool, T)>, max_size: usize) -> Vec<T> {
    let mut eligible: Vec<(f64, T)> = items
        .into_iter()
        .filter(|(_, ok, _)| *ok)
        .map(|(score, _, item)| (score, item))
        .collect();
    eligible.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    eligible.into_iter().take(max_size).map(|(_, i)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn good_input() -> ScoreInput {
        ScoreInput {
            rtt_ms: Some(95.0),
            jitter_ms: Some(12.0),
            speed_kbps: Some(12_000.0),
            country_blocked: false,
            google_clean: true,
            gemini_ok: true,
            targets_passed: 3,
            targets_total: 3,
            udp_capable: true,
        }
    }

    #[test]
    fn clean_fast_node_scores_high() {
        let out = compute_score(&good_input(), ScoringProfile::AiDev, &ScoringWeights::ai_dev());
        assert!(out.eligible);
        assert!(out.score >= 90.0, "got {}", out.score);
    }

    #[test]
    fn blocked_country_scores_zero() {
        let mut inp = good_input();
        inp.country_blocked = true;
        let out = compute_score(&inp, ScoringProfile::AiDev, &ScoringWeights::ai_dev());
        assert_eq!(out.score, 0.0);
        assert!(!out.eligible);
        assert_eq!(out.cap_reason.as_deref(), Some("blocked_country"));
    }

    #[test]
    fn google_sorry_caps_ai_dev_score_at_39() {
        let mut inp = good_input();
        inp.google_clean = false;
        let out = compute_score(&inp, ScoringProfile::AiDev, &ScoringWeights::ai_dev());
        assert!(!out.eligible);
        assert!(out.score <= 39.0, "got {}", out.score);
        assert_eq!(out.cap_reason.as_deref(), Some("google_captcha_sorry"));
    }

    #[test]
    fn gaming_preset_prioritizes_latency_and_jitter() {
        let mut inp = good_input();
        inp.google_clean = false;
        inp.gemini_ok = false;
        inp.rtt_ms = Some(60.0);
        inp.jitter_ms = Some(8.0);
        let gaming = compute_score(&inp, ScoringProfile::Gaming, &ScoringWeights::gaming());
        let ai_dev = compute_score(&inp, ScoringProfile::AiDev, &ScoringWeights::ai_dev());
        assert!(gaming.score > ai_dev.score);
        assert!(gaming.score >= 70.0, "got {}", gaming.score);
    }

    #[test]
    fn gaming_high_jitter_applies_penalty() {
        let mut low = good_input();
        low.jitter_ms = Some(15.0);
        let mut high = good_input();
        high.jitter_ms = Some(260.0);
        let s_low = compute_score(&low, ScoringProfile::Gaming, &ScoringWeights::gaming());
        let s_high = compute_score(&high, ScoringProfile::Gaming, &ScoringWeights::gaming());
        assert!(s_high.score < s_low.score * 0.65);
        assert_eq!(s_high.cap_reason.as_deref(), Some("high_jitter_penalty"));
    }
}
