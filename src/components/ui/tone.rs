#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Neutral,
    Info,
    Success,
    Warning,
    Error,
}

impl Tone {
    pub(super) fn colors(self) -> &'static str {
        match self {
            Self::Neutral => "bg-s3 text-t2",
            Self::Info => "bg-s2 text-lilac",
            Self::Success => "bg-positive-soft text-pos",
            Self::Warning => "bg-warning-soft text-warn",
            Self::Error => "bg-negative-soft text-neg",
        }
    }
}
