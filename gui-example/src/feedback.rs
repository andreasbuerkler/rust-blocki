//! The Save/Load feedback: the outcome of an attempt (`Feedback`) and
//! the `Saved` / `Loaded` / `Failed` status text the Save/Load buttons
//! show (next to the icon) for a few seconds after an attempt.

/// How long (s) a Save/Load attempt keeps its `Saved`/`Loaded`/`Failed`
/// feedback label before reverting to the default (see `label`).
pub(crate) const FEEDBACK_SECS: f64 = 2.5;

/// The outcome of a Save/Load attempt, reported briefly next to the
/// button (see `label`): `time` is the `InputState::time` of the
/// attempt, `ok` whether it succeeded (drives the "Saved"/"Loaded" vs.
/// "Failed" label), `detail` the error message shown in hover while
/// the attempt is still fresh (failures only — successes carry no
/// detail; their hover falls back to the plain function description).
#[derive(Debug, PartialEq)]
pub struct Feedback {
    pub time: f64,
    pub ok: bool,
    pub detail: Option<String>,
}

impl Feedback {
    /// A successful attempt — no detail: while fresh, the hover shows
    /// the plain function description (see `label`).
    pub fn success(time: f64) -> Self {
        Self {
            time,
            ok: true,
            detail: None,
        }
    }

    /// A failed attempt: `detail` is the error message, shown in hover
    /// while the attempt is still fresh (see `label`).
    pub fn failure(time: f64, detail: impl Into<String>) -> Self {
        Self {
            time,
            ok: false,
            detail: Some(detail.into()),
        }
    }

    /// The Save/Load status text + hover text for a (possibly stale)
    /// feedback entry: while the last attempt is fresh (< `FEEDBACK_SECS`)
    /// the affected button is accompanied by `success_label`
    /// ("Saved"/"Loaded") or "Failed" — drawn just to its right (the
    /// buttons are icon-only, see `Buttons::save_load_buttons`) — and
    /// the hover shows the error message (failures) or the plain
    /// function description (successes and stale); once stale there is
    /// no status text.
    pub fn label(
        feedback: &Option<Feedback>,
        now: f64,
        success_label: &str,
        default_hover: &str,
    ) -> (Option<String>, String) {
        match feedback {
            Some(fb) if now - fb.time < FEEDBACK_SECS => (
                Some(if fb.ok { success_label } else { "Failed" }.to_owned()),
                fb.detail
                    .clone()
                    .unwrap_or_else(|| default_hover.to_owned()),
            ),
            _ => (None, default_hover.to_owned()),
        }
    }
}
