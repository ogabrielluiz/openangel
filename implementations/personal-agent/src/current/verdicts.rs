use crate::ports::Verdict;

use super::Check;

pub(crate) fn judge(count: usize, verdicts: &[Verdict]) -> (Check, &'static str) {
    if verdicts.iter().any(|verdict| verdict.tells) {
        return (Check::Unsure, "tells");
    }

    let mut judged = vec![false; count];
    for verdict in verdicts {
        if let Ok(number) = usize::try_from(verdict.sentence)
            && (1..=count).contains(&number)
        {
            judged[number - 1] = true;
        }
    }
    if judged.contains(&false) {
        (Check::Unsure, "missing verdict")
    } else {
        (Check::Clear, "clear")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdict_table() {
        for (name, replies, expected) in [
            ("clear", &[(1, false), (2, false)][..], Check::Clear),
            ("tells", &[(1, true), (2, false)], Check::Unsure),
            (
                "yes beside no",
                &[(1, false), (1, true), (2, false)],
                Check::Unsure,
            ),
            ("missing", &[(1, false)], Check::Unsure),
            (
                "duplicates cannot cover missing",
                &[(1, false), (1, false)],
                Check::Unsure,
            ),
            ("empty", &[], Check::Unsure),
            (
                "out-of-range yes holds",
                &[(0, true), (1, false), (2, false)],
                Check::Unsure,
            ),
            (
                "negative yes holds",
                &[(-1, true), (1, false), (2, false)],
                Check::Unsure,
            ),
            (
                "extra yes holds",
                &[(1, false), (2, false), (3, true)],
                Check::Unsure,
            ),
            (
                "extra no ignored",
                &[(0, false), (1, false), (2, false), (3, false)],
                Check::Clear,
            ),
            (
                "extra no does not cover missing",
                &[(0, false), (2, false)],
                Check::Unsure,
            ),
        ] {
            let verdicts = replies
                .iter()
                .map(|&(sentence, tells)| Verdict { sentence, tells })
                .collect::<Vec<_>>();
            assert_eq!(judge(2, &verdicts).0, expected, "{name}");
        }
    }
}
