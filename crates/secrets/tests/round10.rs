//! pi-secrets 10차 작업 테스트. 기준: `docs/dev/modules/secrets.md`의 "10차 작업 (… 종류 · 칸 지우기)",
//! server 48차 남은 것 · 보안 검토 5.
//!
//! - `remove(kind)`는 그 종류의 칸 줄을 모두, `remove_slot(slot)`은 그 칸의 줄을 지운다.
//!   있었으면 `true`, 없었으면 `false`(오류 아님, 파일을 건드리지 않는다).
//! - 9차 `remove_provider`와 같은 규칙: 원자 쓰기 · 0600, 다른 종류 · 칸 · 공급자 · 설명 · 모르는 줄은 그대로,
//!   지운 뒤 읽기 `None` · 상태 없음 · 다시 열어도 없음, 지운 값은 이 보관소에서 계속 가린다.
//!
//! 보관 폴더는 모두 임시 폴더, 확인기는 가짜다. 비밀 값은 진짜 키처럼 보이지 않는 글자만 쓴다.

use std::fs;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use pi_secrets::{
    Credentials, ENV_FILE, KeyKind, KeySlot, KeyStatus, ProviderKeys, REDACTED, SecretStore,
    SlotStatus, Verifier, VerifyFailure,
};
use tempfile::tempdir;

const NAVER: ProviderKeys = ProviderKeys::new("naver_news", &["client_id", "client_secret"]);

const BROKER_ID: &str = "test-broker-id-not-real-10";
const BROKER_SECRET: &str = "test-broker-secret-not-real-10";
const AI_KEY: &str = "test-ai-key-not-real-10";
const DATA_KEY: &str = "test-data-key-not-real-10";
const DART_KEY: &str = "test-dart-key-not-real-10";
const ECOS_KEY: &str = "test-ecos-key-not-real-10";
const FRED_KEY: &str = "test-fred-key-not-real-10";
const BACKUP_TOKEN: &str = "test-backup-token-not-real-10";
const NAVER_ID: &str = "test-naver-id-not-real-10";
const NAVER_SECRET: &str = "test-naver-secret-not-real-10";

const BROKER_ID_ENV: &str = "PRICE_INHA_BROKER_CLIENT_ID";
const BROKER_SECRET_ENV: &str = "PRICE_INHA_BROKER_CLIENT_SECRET";
const DART_ENV: &str = "PRICE_INHA_DART_API_KEY";

/// 모든 확인을 받아들이는 가짜 확인기.
struct Pass;

impl Verifier for Pass {
    async fn verify(&self, _kind: KeyKind, _values: &Credentials) -> Result<(), VerifyFailure> {
        Ok(())
    }

    async fn verify_slot(
        &self,
        _slot: KeySlot,
        _values: &Credentials,
    ) -> Result<(), VerifyFailure> {
        Ok(())
    }

    async fn verify_provider(
        &self,
        _keys: ProviderKeys,
        _values: &Credentials,
    ) -> Result<(), VerifyFailure> {
        Ok(())
    }
}

fn open(dir: &Path) -> SecretStore {
    SecretStore::open(dir).unwrap()
}

fn one(field: &str, value: &str) -> Credentials {
    Credentials::new().with(field, value)
}

fn broker() -> Credentials {
    Credentials::new()
        .with("client_id", BROKER_ID)
        .with("client_secret", BROKER_SECRET)
}

fn env_path(dir: &Path) -> PathBuf {
    dir.join(ENV_FILE)
}

fn read_env(dir: &Path) -> String {
    fs::read_to_string(env_path(dir)).unwrap_or_default()
}

fn write_env(dir: &Path, text: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::write(env_path(dir), text).unwrap();
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// 종류와 칸과 공급자를 모두 등록한다.
async fn register_all(store: &SecretStore) {
    store
        .register(KeyKind::Broker, broker(), &Pass)
        .await
        .unwrap();
    store
        .register(KeyKind::AiApiKey, one("api_key", AI_KEY), &Pass)
        .await
        .unwrap();
    store
        .register(KeyKind::Data, one("api_key", DATA_KEY), &Pass)
        .await
        .unwrap();
    for (slot, value) in [
        (KeySlot::Dart, DART_KEY),
        (KeySlot::Ecos, ECOS_KEY),
        (KeySlot::Fred, FRED_KEY),
    ] {
        store
            .register_slot(slot, one("api_key", value), &Pass)
            .await
            .unwrap();
    }
    store
        .register_slot(
            KeySlot::BackupGithubToken,
            one("token", BACKUP_TOKEN),
            &Pass,
        )
        .await
        .unwrap();
    store
        .register_provider(
            NAVER,
            Credentials::new()
                .with("client_id", NAVER_ID)
                .with("client_secret", NAVER_SECRET),
            &Pass,
        )
        .await
        .unwrap();
}

/// 그 종류의 한 칸 값.
fn kind_value(store: &SecretStore, kind: KeyKind, field: &str) -> Option<String> {
    store
        .read(kind)
        .unwrap()
        .map(|found| found.get(field).unwrap().expose().to_owned())
}

/// 그 칸의 한 칸 값.
fn slot_value(store: &SecretStore, slot: KeySlot, field: &str) -> Option<String> {
    store
        .read_slot(slot)
        .unwrap()
        .map(|found| found.get(field).unwrap().expose().to_owned())
}

fn kind_registered(store: &SecretStore, kind: KeyKind) -> bool {
    store
        .status()
        .unwrap()
        .into_iter()
        .find(|status| status.kind == kind)
        .unwrap()
        .registered
}

fn slot_registered(store: &SecretStore, slot: KeySlot) -> bool {
    store
        .slot_status()
        .unwrap()
        .into_iter()
        .find(|status| status.slot == slot)
        .unwrap()
        .registered
}

/// 그 값이 그대로 · URL 인코딩 · Base64로 들어 있어도 가려지고 바이트 검사에 걸린다.
fn assert_hidden(store: &SecretStore, value: &str, what: &str) {
    let encoded = [
        value.to_owned(),
        utf8_percent_encode(value, NON_ALPHANUMERIC).to_string(),
        STANDARD.encode(value),
        URL_SAFE_NO_PAD.encode(value),
    ];
    for shown in &encoded {
        let out = store.redact(&format!("앞 {shown} 뒤"));
        assert!(out.contains(REDACTED), "{what}: 가려지지 않았다");
        for leaked in &encoded {
            assert!(
                !out.contains(leaked.as_str()),
                "{what}: 가린 글에 값이 남았다"
            );
        }
    }
    assert!(
        store.contains_registered(value.as_bytes()),
        "{what}: 바이트 검사에 걸리지 않았다"
    );
}

// ───────────────────────── 1. 종류 지우기 ─────────────────────────

// 검증: C3 E4
#[tokio::test]
async fn 등록한_증권사_키를_지우면_두_칸_모두_빠지고_읽기와_상태는_없음이다() {
    let tmp = tempdir().unwrap();
    let store = open(tmp.path());
    register_all(&store).await;
    assert!(kind_registered(&store, KeyKind::Broker));

    assert!(store.remove(KeyKind::Broker).unwrap());

    assert!(store.read(KeyKind::Broker).unwrap().is_none());
    assert!(!kind_registered(&store, KeyKind::Broker));
    let text = read_env(tmp.path());
    assert!(!text.contains(BROKER_ID_ENV) && !text.contains(BROKER_SECRET_ENV));
    assert!(!text.contains(BROKER_ID) && !text.contains(BROKER_SECRET));
}

// 검증: C3
#[tokio::test]
async fn 종류를_지워도_다른_종류_칸_공급자는_그대로_읽힌다() {
    let tmp = tempdir().unwrap();
    let store = open(tmp.path());
    register_all(&store).await;

    assert!(store.remove(KeyKind::AiApiKey).unwrap());

    assert!(store.read(KeyKind::AiApiKey).unwrap().is_none());
    assert_eq!(
        store.status().unwrap(),
        vec![
            KeyStatus {
                kind: KeyKind::Broker,
                registered: true,
            },
            KeyStatus {
                kind: KeyKind::AiApiKey,
                registered: false,
            },
            KeyStatus {
                kind: KeyKind::Data,
                registered: true,
            },
        ]
    );
    assert_eq!(
        kind_value(&store, KeyKind::Broker, "client_secret").as_deref(),
        Some(BROKER_SECRET)
    );
    assert_eq!(
        kind_value(&store, KeyKind::Data, "api_key").as_deref(),
        Some(DATA_KEY)
    );
    assert_eq!(
        slot_value(&store, KeySlot::Dart, "api_key").as_deref(),
        Some(DART_KEY)
    );
    assert_eq!(
        slot_value(&store, KeySlot::BackupGithubToken, "token").as_deref(),
        Some(BACKUP_TOKEN)
    );
    assert!(store.read_provider(NAVER).unwrap().is_some());
}

// 검증: C3 D9
#[tokio::test]
async fn 자료_종류를_지워도_같은_칸_이름의_다트_칸은_그대로다() {
    let tmp = tempdir().unwrap();
    let store = open(tmp.path());
    register_all(&store).await;

    assert!(store.remove(KeyKind::Data).unwrap());

    assert!(store.read(KeyKind::Data).unwrap().is_none());
    for (slot, value) in [
        (KeySlot::Dart, DART_KEY),
        (KeySlot::Ecos, ECOS_KEY),
        (KeySlot::Fred, FRED_KEY),
    ] {
        assert_eq!(slot_value(&store, slot, "api_key").as_deref(), Some(value));
    }
}

// ───────────────────────── 2. 칸 지우기 ─────────────────────────

// 검증: D9 D7
#[tokio::test]
async fn 등록한_칸을_지우면_참이고_그_칸만_없음이다() {
    let tmp = tempdir().unwrap();
    let store = open(tmp.path());
    register_all(&store).await;

    assert!(store.remove_slot(KeySlot::Dart).unwrap());
    assert!(store.remove_slot(KeySlot::BackupGithubToken).unwrap());

    assert!(store.read_slot(KeySlot::Dart).unwrap().is_none());
    assert!(
        store
            .read_slot(KeySlot::BackupGithubToken)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        store.slot_status().unwrap(),
        vec![
            SlotStatus {
                slot: KeySlot::Dart,
                registered: false,
            },
            SlotStatus {
                slot: KeySlot::Ecos,
                registered: true,
            },
            SlotStatus {
                slot: KeySlot::Fred,
                registered: true,
            },
            SlotStatus {
                slot: KeySlot::BackupGithubToken,
                registered: false,
            },
        ]
    );
    let text = read_env(tmp.path());
    assert!(!text.contains(DART_ENV) && !text.contains(DART_KEY));
    assert!(!text.contains(BACKUP_TOKEN));
    assert_eq!(
        kind_value(&store, KeyKind::Data, "api_key").as_deref(),
        Some(DATA_KEY),
        "같은 칸 이름의 자료 종류는 그대로다"
    );
    assert!(slot_registered(&store, KeySlot::Ecos));
    assert!(kind_registered(&store, KeyKind::Broker));
    assert!(store.read_provider(NAVER).unwrap().is_some());
}

// ───────────────────────── 3. 없는 것을 지우면 거짓 ─────────────────────────

// 검증: C3
#[test]
fn 파일이_없을_때_지우면_거짓이고_파일을_만들지_않는다() {
    let tmp = tempdir().unwrap();
    let store = open(tmp.path());

    assert!(!store.remove(KeyKind::Broker).unwrap());
    assert!(!store.remove_slot(KeySlot::Fred).unwrap());

    assert!(
        !env_path(tmp.path()).exists(),
        "지울 것이 없으면 쓰지 않는다"
    );
}

// 검증: C3
#[tokio::test]
async fn 없는_종류와_칸을_지우면_거짓이고_파일은_글자_그대로다() {
    let tmp = tempdir().unwrap();
    let store = open(tmp.path());
    store
        .register(KeyKind::AiApiKey, one("api_key", AI_KEY), &Pass)
        .await
        .unwrap();
    let before = fs::read(env_path(tmp.path())).unwrap();

    assert!(!store.remove(KeyKind::Broker).unwrap());
    assert!(!store.remove_slot(KeySlot::Ecos).unwrap());

    assert_eq!(fs::read(env_path(tmp.path())).unwrap(), before);
    assert!(store.remove(KeyKind::AiApiKey).unwrap(), "있는 것은 지운다");
    assert!(
        !store.remove(KeyKind::AiApiKey).unwrap(),
        "두 번째는 지울 것이 없다"
    );
}

// ───────────────────────── 4. 파일: 0600 · 값 없음 · 다른 줄 그대로 ─────────────────────────

// 검증: D3 V46
#[cfg(unix)]
#[tokio::test]
async fn 지운_뒤에도_키_파일은_0600이고_설명과_모르는_줄은_글자_그대로다() {
    let tmp = tempdir().unwrap();
    write_env(
        tmp.path(),
        "# 손으로 적은 설명\nSOMETHING_ELSE=keep-me-as-is\n",
    );
    let store = open(tmp.path());
    register_all(&store).await;

    assert!(store.remove(KeyKind::Broker).unwrap());
    assert!(store.remove_slot(KeySlot::Fred).unwrap());

    assert_eq!(mode(&env_path(tmp.path())), 0o600);
    let text = read_env(tmp.path());
    assert!(text.contains("# 손으로 적은 설명\n"), "{text}");
    assert!(text.contains("SOMETHING_ELSE=keep-me-as-is\n"));
    for gone in [BROKER_ID, BROKER_SECRET, FRED_KEY] {
        assert!(!text.contains(gone), "지운 값이 파일에 남았다");
    }
    // 같은 폴더에 임시 파일이 남지 않는다.
    let names: Vec<String> = fs::read_dir(tmp.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    for name in &names {
        let path = tmp.path().join(name);
        if path.is_file() {
            let bytes = fs::read(&path).unwrap();
            for gone in [BROKER_SECRET, FRED_KEY] {
                assert!(
                    !bytes
                        .windows(gone.len())
                        .any(|window| window == gone.as_bytes()),
                    "{name}에 지운 값이 남았다"
                );
            }
        }
    }
}

// ───────────────────────── 5. 가리기는 남긴다 ─────────────────────────

// 검증: E38 N8 E39
#[tokio::test]
async fn 지운_종류와_칸의_값도_이_보관소에서는_계속_가린다() {
    let tmp = tempdir().unwrap();
    let store = open(tmp.path());
    register_all(&store).await;

    assert!(store.remove(KeyKind::Broker).unwrap());
    assert!(store.remove_slot(KeySlot::BackupGithubToken).unwrap());

    assert_hidden(&store, BROKER_ID, "지운 증권사 아이디");
    assert_hidden(&store, BROKER_SECRET, "지운 증권사 비밀");
    assert_hidden(&store, BACKUP_TOKEN, "지운 백업 토큰");
}

// 검증: E38 N8
#[test]
fn 열_뒤_바깥에서_적힌_값도_지울_때_가리기_대상에_오른다() {
    let tmp = tempdir().unwrap();
    let store = open(tmp.path());
    write_env(tmp.path(), &format!("{DART_ENV}={DART_KEY}\n"));

    assert!(store.remove_slot(KeySlot::Dart).unwrap());

    assert_hidden(&store, DART_KEY, "열 뒤 적힌 DART 키");
}

// ───────────────────────── 6. 다시 열어도 없음 · 다시 등록하면 읽힘 ─────────────────────────

// 검증: C3 D9
#[tokio::test]
async fn 다시_연_보관소에서도_지운_종류와_칸은_없음이다() {
    let tmp = tempdir().unwrap();
    {
        let store = open(tmp.path());
        register_all(&store).await;
        assert!(store.remove(KeyKind::Broker).unwrap());
        assert!(store.remove(KeyKind::AiApiKey).unwrap());
        assert!(store.remove_slot(KeySlot::Ecos).unwrap());
    }
    let reopened = open(tmp.path());
    assert!(reopened.read(KeyKind::Broker).unwrap().is_none());
    assert!(reopened.read(KeyKind::AiApiKey).unwrap().is_none());
    assert!(reopened.read_slot(KeySlot::Ecos).unwrap().is_none());
    assert!(!kind_registered(&reopened, KeyKind::Broker));
    assert!(!slot_registered(&reopened, KeySlot::Ecos));
    assert!(reopened.read(KeyKind::Data).unwrap().is_some());
    assert!(reopened.read_slot(KeySlot::Dart).unwrap().is_some());
}

// 검증: C3 C16 E4
#[tokio::test]
async fn 지운_뒤_다시_등록하면_읽힌다() {
    let tmp = tempdir().unwrap();
    let store = open(tmp.path());
    register_all(&store).await;
    assert!(store.remove(KeyKind::Broker).unwrap());
    assert!(store.remove_slot(KeySlot::Dart).unwrap());

    store
        .register(KeyKind::Broker, broker(), &Pass)
        .await
        .unwrap();
    store
        .register_slot(KeySlot::Dart, one("api_key", DART_KEY), &Pass)
        .await
        .unwrap();

    assert_eq!(
        kind_value(&store, KeyKind::Broker, "client_id").as_deref(),
        Some(BROKER_ID)
    );
    assert_eq!(
        slot_value(&store, KeySlot::Dart, "api_key").as_deref(),
        Some(DART_KEY)
    );
}

// 검증: C3
#[test]
fn 손으로_적은_칸_하나뿐인_증권사_줄도_지우고_참이다() {
    let tmp = tempdir().unwrap();
    write_env(tmp.path(), &format!("{BROKER_ID_ENV}={BROKER_ID}\n"));
    let store = open(tmp.path());
    assert!(store.read(KeyKind::Broker).unwrap().is_none());

    assert!(store.remove(KeyKind::Broker).unwrap());

    assert!(!read_env(tmp.path()).contains(BROKER_ID_ENV));
    assert!(!store.remove(KeyKind::Broker).unwrap());
}
