//! 모델마다 받는 요청 칸(2026-12-06 하네스 점검). 사용자가 담당 모델을 고를 수 있어서,
//! 받지 못하는 칸을 보내 400을 받지 않게 모델 이름으로 고른다.

/// thinking 깊이(`output_config.effort`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effort {
    /// `low`.
    Low,
    /// `medium`.
    Medium,
    /// `high`.
    High,
    /// `xhigh`.
    XHigh,
    /// `max`.
    Max,
}

impl Effort {
    /// API에 보내는 글자.
    pub fn as_str(self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
            Effort::XHigh => "xhigh",
            Effort::Max => "max",
        }
    }
}

/// adaptive thinking(과 effort · 묶음 설정)을 받는 모델 이름의 앞부분.
const THINKING_PREFIXES: [&str; 9] = [
    "claude-fable-",
    "claude-mythos-",
    "claude-opus-5",
    "claude-sonnet-5",
    "claude-haiku-5",
    "claude-opus-4-6",
    "claude-opus-4-7",
    "claude-opus-4-8",
    "claude-sonnet-4-6",
];

/// 서버 쪽 대체 모델(`fallbacks: "default"`)을 받는 모델.
const FALLBACK_MODELS: [&str; 6] = [
    "claude-fable-5-2",
    "claude-mythos-5-2",
    "claude-fable-5-1",
    "claude-opus-5-5",
    "claude-opus-5",
    "claude-sonnet-5-5",
];

/// adaptive thinking을 받는 모델인가.
pub(crate) fn thinking(model: &str) -> bool {
    THINKING_PREFIXES
        .iter()
        .any(|prefix| model.starts_with(prefix))
}

/// 서버 쪽 대체 모델을 받는 모델인가.
pub(crate) fn fallback(model: &str) -> bool {
    FALLBACK_MODELS.contains(&model)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 모델_이름으로_고른다() {
        assert!(thinking("claude-sonnet-5-5"));
        assert!(thinking("claude-opus-4-8"));
        assert!(!thinking("claude-haiku-4-5"));
        assert!(!thinking("siheom-model-a"));
        assert!(fallback("claude-sonnet-5-5"));
        assert!(!fallback("claude-sonnet-5"));
        assert!(fallback("claude-mythos-5-2"));
        assert!(!fallback("claude-haiku-5-5"));
    }
}
