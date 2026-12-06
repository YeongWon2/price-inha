//! 호출 하나의 사용량과 그것을 받아 두는 자리(2026-12-06 하네스 점검).
//!
//! [`crate::Usage`]는 잠긴 시험이 직접 만들어 쓰므로 칸을 늘리지 않는다. 캐시 토큰까지 담은 사용량은
//! 공급자에 끼운 [`UsageSink`]로 호출마다 한 번 넘긴다.

use crate::types::StopReason;

/// 호출 하나의 사용량. 비용을 결제 종류별로 셀 수 있게 캐시 쓰기 · 읽기를 따로 둔다.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct CallUsage {
    /// 응답이 알려 준 모델(대체 모델로 돌았으면 그 모델). 없으면 요청한 모델.
    pub model: String,
    /// 캐시가 아닌 입력 토큰.
    pub input_tokens: u64,
    /// 출력 토큰(thinking 포함).
    pub output_tokens: u64,
    /// 캐시에 쓴 입력 토큰.
    pub cache_creation_input_tokens: u64,
    /// 캐시에서 읽은 입력 토큰.
    pub cache_read_input_tokens: u64,
    /// 멈춘 이유.
    pub stop_reason: StopReason,
}

/// 사용량을 받아 두는 자리. 공급자가 성공한 호출마다 한 번 부른다.
pub trait UsageSink: Send + Sync {
    /// 호출 하나의 사용량을 받는다. 오래 걸리는 일을 하지 않는다.
    fn record(&self, call: &CallUsage);
}
