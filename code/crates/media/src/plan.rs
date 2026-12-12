//! Plans which video frames to describe: every step and every segment boundary.

/// Why a frame is described.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    /// A regular step mark (every second by default).
    Step,
    /// The start of a reported video segment.
    SegmentStart,
    /// The end of a reported video segment.
    SegmentEnd,
}

impl Reason {
    /// Returns the name stored in the index.
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::Step => "step",
            Reason::SegmentStart => "segment_start",
            Reason::SegmentEnd => "segment_end",
        }
    }
}

/// One planned frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FramePlan {
    /// Timestamp from the start of the video, in milliseconds.
    pub t_ms: u64,
    /// Every reason that selected this timestamp.
    pub reasons: Vec<Reason>,
}

/// Plans frame timestamps for one video.
///
/// # Arguments
/// * `duration_ms` - video length.
/// * `step_ms` - spacing of the regular marks; must be positive.
/// * `segments` - reported `(start_ms, end_ms)` pairs.
///
/// # Returns
/// Frames sorted by time. No frame lies in the last 100 ms, so ffmpeg can still decode each one:
/// later step marks are dropped and later segment bounds move to 100 ms before the end.
/// Equal timestamps merge their reasons.
pub fn plan_frames(duration_ms: u64, step_ms: u64, segments: &[(u64, u64)]) -> Vec<FramePlan> {
    let last = duration_ms.saturating_sub(100);
    let mut marks: Vec<(u64, Reason)> = Vec::new();
    let step = step_ms.max(1);
    let mut t = 0;
    while t <= last {
        marks.push((t, Reason::Step));
        t += step;
    }
    for &(start, end) in segments {
        marks.push((start.min(last), Reason::SegmentStart));
        marks.push((end.min(last), Reason::SegmentEnd));
    }
    marks.sort();
    let mut out: Vec<FramePlan> = Vec::new();
    for (t_ms, reason) in marks {
        match out.last_mut() {
            Some(f) if f.t_ms == t_ms => {
                if !f.reasons.contains(&reason) {
                    f.reasons.push(reason);
                }
            }
            _ => out.push(FramePlan {
                t_ms,
                reasons: vec![reason],
            }),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_segment_bounds_with_step_marks() {
        let frames = plan_frames(3_000, 1_000, &[(0, 1_500), (1_500, 3_000)]);
        let times: Vec<u64> = frames.iter().map(|f| f.t_ms).collect();
        assert_eq!(times, vec![0, 1_000, 1_500, 2_000, 2_900]);
        assert_eq!(frames[0].reasons, vec![Reason::Step, Reason::SegmentStart]);
        assert_eq!(frames[2].reasons, vec![Reason::SegmentStart, Reason::SegmentEnd]);
        assert_eq!(frames[4].reasons, vec![Reason::SegmentEnd]);
    }
}
