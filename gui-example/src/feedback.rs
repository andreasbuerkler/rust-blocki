//! The Save/Load feedback: the outcome of an attempt (`Feedback`) and
//! the `Saved` / `Loaded` / `Failed` button label the top-row buttons
//! show for a few seconds after an attempt.

/// How long (s) a Save/Load attempt keeps its `Saved`/`Loaded`/`Failed`
/// feedback label before reverting to the default (see `label`).
pub(crate) const FEEDBACK_SECS: f64 = 2.5;

/// The outcome of a Save/Load attempt, reported briefly on the button
/// (see `label`): `time` is the `InputState::time` of the
/// attempt, `ok` whether it succeeded (drives the "Saved"/"Loaded" vs.
/// "Failed" label), `detail` the hover message shown while the attempt
/// is still fresh (< `FEEDBACK_SECS` old).
#[derive(Debug, PartialEq)]
pub struct Feedback {
    pub time: f64,
    pub ok: bool,
    pub detail: String,
}

impl Feedback {
    pub fn success(time: f64, detail: impl Into<String>) -> Self {
        Self { time, ok: true, detail: detail.into() }
    }

    pub fn failure(time: f64, detail: impl Into<String>) -> Self {
        Self { time, ok: false, detail: detail.into() }
    }

    /// The Save/Load button label + hover text for a (possibly stale)
    /// feedback entry: while the last attempt is fresh (< `FEEDBACK_SECS`)
    /// the button shows `success_label` ("Saved"/"Loaded") or "Failed"
    /// plus the attempt's detail message; once stale it reverts to
    /// `default_label` with its plain hover text.
    pub fn label(
        feedback: &Option<Feedback>,
        now: f64,
        default_label: &str,
        success_label: &str,
        default_hover: &str,
    ) -> (String, String) {
        match feedback {
            Some(fb) if now - fb.time < FEEDBACK_SECS => (
                if fb.ok { success_label } else { "Failed" }.to_owned(),
                fb.detail.clone(),
            ),
            _ => (default_label.to_owned(), default_hover.to_owned()),
        }
    }
}
