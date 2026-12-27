use super::*;
use crate::app_storage::sign_ins::*;

#[test]
fn an_accounts_secrets_are_under_its_own_key() {
    let (stores, _, secrets) = new_device();
    assert!(!has_session(&stores, "key"));
    keep_refresh_token(&stores, "key", "refresh").unwrap();
    keep_access_token(&stores, "key", Some("access")).unwrap();
    keep_profile_proof(&stores, "key", Some("proof")).unwrap();
    assert_eq!(secrets.read("Bale.Silo", "key").as_deref(), Some("refresh"));
    assert_eq!(
        secrets.read("Bale.Silo.Access", "key").as_deref(),
        Some("access")
    );
    assert_eq!(
        secrets.read("Bale.Silo.Profile", "key").as_deref(),
        Some("proof")
    );
    assert!(has_session(&stores, "key"));
    assert_eq!(refresh_token(&stores, "key").as_deref(), Some("refresh"));
    assert_eq!(access_token(&stores, "key").as_deref(), Some("access"));
    assert_eq!(profile_proof(&stores, "key").as_deref(), Some("proof"));
    assert!(!has_session(&stores, "other"));
}

#[test]
fn an_empty_secret_leaves_none() {
    let (stores, _, secrets) = new_device();
    for nothing in [None, Some("")] {
        keep_access_token(&stores, "key", Some("before")).unwrap();
        keep_access_token(&stores, "key", nothing).unwrap();
        assert_eq!(secrets.resources().unwrap().len(), 0);
    }
}

#[test]
fn an_account_that_goes_takes_all_its_secrets_and_no_others() {
    let (stores, _, secrets) = new_device();
    for key in ["key", "other"] {
        keep_refresh_token(&stores, key, "refresh").unwrap();
        keep_access_token(&stores, key, Some("access")).unwrap();
        keep_profile_proof(&stores, key, Some("proof")).unwrap();
    }
    forget(&stores, "key");
    assert!(!has_session(&stores, "key"));
    assert_eq!(access_token(&stores, "key"), None);
    assert_eq!(profile_proof(&stores, "key"), None);
    assert_eq!(secrets.resources().unwrap().len(), 3);
}
