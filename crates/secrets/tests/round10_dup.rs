//! pi-secrets 10차 보탬 시험 (자동 보안 검토 MEDIUM secret-redaction-gap).
//!
//! 한 칸에 줄이 여럿이면(같은 이름이 두 번 — 옛 값과 새 값) 지울 때 그 줄 값 **하나하나**를 가리기 대상에
//! 올린다. 마지막 값만 올리면 앞의 값이 기록 · 응답에서 가려지지 않는다. 9차 `remove_provider`는 줄마다
//! 올렸다 — 10차 `remove` · `remove_slot`도, 함께 쓰는 지우기로 옮긴 `remove_provider`도 같아야 한다.
//!
//! 값은 모두 보관소를 연 **뒤에** 파일에 적는다(연 때 읽은 값이 아니어서, 지우기가 올리지 않으면 가리지 않는다).

use std::fs;
use std::path::Path;

use pi_secrets::{ENV_FILE, KeyKind, KeySlot, ProviderKeys, REDACTED, SecretStore};
use tempfile::tempdir;

const NAVER: ProviderKeys = ProviderKeys::new("naver_news", &["client_id", "client_secret"]);

const OLD_DART: &str = "test-dart-old-not-real-10d";
const NEW_DART: &str = "test-dart-new-not-real-10d";
const OLD_SECRET: &str = "test-broker-secret-old-not-real-10d";
const NEW_SECRET: &str = "test-broker-secret-new-not-real-10d";
const BROKER_ID: &str = "test-broker-id-not-real-10d";
const OLD_NAVER: &str = "test-naver-secret-old-not-real-10d";
const NEW_NAVER: &str = "test-naver-secret-new-not-real-10d";
const NAVER_ID: &str = "test-naver-id-not-real-10d";

fn write_env(dir: &Path, text: &str) {
    fs::write(dir.join(ENV_FILE), text).unwrap();
}

fn assert_hidden(store: &SecretStore, value: &str, what: &str) {
    let out = store.redact(&format!("앞 {value} 뒤"));
    assert!(
        out.contains(REDACTED) && !out.contains(value),
        "{what}: 가려지지 않았다"
    );
    assert!(
        store.contains_registered(value.as_bytes()),
        "{what}: 바이트 검사에 걸리지 않았다"
    );
}

// 검증: E38 N8
#[test]
fn 같은_칸에_두_줄이_있던_칸을_지우면_두_값_모두_가린다() {
    let tmp = tempdir().unwrap();
    let store = SecretStore::open(tmp.path()).unwrap();
    write_env(
        tmp.path(),
        &format!("PRICE_INHA_DART_API_KEY={OLD_DART}\nPRICE_INHA_DART_API_KEY={NEW_DART}\n"),
    );

    assert!(store.remove_slot(KeySlot::Dart).unwrap());

    assert_hidden(&store, OLD_DART, "앞 줄 DART 값");
    assert_hidden(&store, NEW_DART, "뒤 줄 DART 값");
}

// 검증: E38 N8
#[test]
fn 같은_칸에_두_줄이_있던_종류를_지우면_두_값_모두_가린다() {
    let tmp = tempdir().unwrap();
    let store = SecretStore::open(tmp.path()).unwrap();
    write_env(
        tmp.path(),
        &format!(
            "PRICE_INHA_BROKER_CLIENT_ID={BROKER_ID}\n\
             PRICE_INHA_BROKER_CLIENT_SECRET={OLD_SECRET}\n\
             PRICE_INHA_BROKER_CLIENT_SECRET={NEW_SECRET}\n"
        ),
    );

    assert!(store.remove(KeyKind::Broker).unwrap());

    assert_hidden(&store, BROKER_ID, "증권사 아이디");
    assert_hidden(&store, OLD_SECRET, "앞 줄 증권사 비밀");
    assert_hidden(&store, NEW_SECRET, "뒤 줄 증권사 비밀");
}

// 검증: E38 N8
#[test]
fn 같은_칸에_두_줄이_있던_공급자를_지우면_두_값_모두_가린다() {
    let tmp = tempdir().unwrap();
    let store = SecretStore::open(tmp.path()).unwrap();
    write_env(
        tmp.path(),
        &format!(
            "PRICE_INHA_KEY__NAVER_NEWS__CLIENT_ID={NAVER_ID}\n\
             PRICE_INHA_KEY__NAVER_NEWS__CLIENT_SECRET={OLD_NAVER}\n\
             PRICE_INHA_KEY__NAVER_NEWS__CLIENT_SECRET={NEW_NAVER}\n"
        ),
    );

    assert!(store.remove_provider(NAVER).unwrap());

    assert_hidden(&store, OLD_NAVER, "앞 줄 네이버 비밀");
    assert_hidden(&store, NEW_NAVER, "뒤 줄 네이버 비밀");
}
