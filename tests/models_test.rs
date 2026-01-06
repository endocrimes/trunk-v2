//! Unit tests for database models

use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use trunk_cocoapods::db::models::{Commit, LogLevel, Owner, Pod, PodVersion, Session};

mod common;

fn make_naive_datetime(year: i32, month: u32, day: u32, hour: u32, min: u32, sec: u32) -> NaiveDateTime {
    NaiveDateTime::new(
        NaiveDate::from_ymd_opt(year, month, day).unwrap(),
        NaiveTime::from_hms_opt(hour, min, sec).unwrap(),
    )
}

#[test]
fn test_destination_path_old_pod_before_sharding_cutoff() {
    let version = PodVersion {
        id: 1,
        pod_id: 1,
        name: "1.0.0".to_string(),
        deleted: false,
        created_at: Some(Utc::now().naive_utc()),
        updated_at: Some(Utc::now().naive_utc()),
    };

    // Pod created before 2016-11-11 cutoff
    let old_date = make_naive_datetime(2016, 1, 1, 0, 0, 0);

    let path = version.destination_path("AFNetworking", old_date);
    assert_eq!(path, "Specs/AFNetworking/1.0.0/AFNetworking.podspec.json");
}

#[test]
fn test_destination_path_new_pod_after_sharding_cutoff() {
    let version = PodVersion {
        id: 1,
        pod_id: 1,
        name: "2.0.0".to_string(),
        deleted: false,
        created_at: Some(Utc::now().naive_utc()),
        updated_at: Some(Utc::now().naive_utc()),
    };

    // Pod created after 2016-11-11 cutoff
    let new_date = make_naive_datetime(2020, 6, 15, 0, 0, 0);

    let path = version.destination_path("MyNewPod", new_date);

    // Should have shard prefix format: Specs/{s1}/{s2}/{s3}/Name/Version/Name.podspec.json
    assert!(path.starts_with("Specs/"));
    assert!(path.ends_with("/MyNewPod/2.0.0/MyNewPod.podspec.json"));

    // Count path segments to verify sharding
    let segments: Vec<&str> = path.split('/').collect();
    assert_eq!(segments.len(), 7); // Specs, s1, s2, s3, name, version, file
}

#[test]
fn test_destination_path_exactly_on_cutoff_date() {
    let version = PodVersion {
        id: 1,
        pod_id: 1,
        name: "1.0.0".to_string(),
        deleted: false,
        created_at: Some(Utc::now().naive_utc()),
        updated_at: Some(Utc::now().naive_utc()),
    };

    // Pod created exactly on 2016-11-11 (should use new format)
    let cutoff_date = make_naive_datetime(2016, 11, 11, 0, 0, 0);

    let path = version.destination_path("CutoffPod", cutoff_date);

    // On or after cutoff should use sharded path
    assert!(path.contains("/CutoffPod/1.0.0/CutoffPod.podspec.json"));
}

#[test]
fn test_destination_path_day_before_cutoff() {
    let version = PodVersion {
        id: 1,
        pod_id: 1,
        name: "1.0.0".to_string(),
        deleted: false,
        created_at: Some(Utc::now().naive_utc()),
        updated_at: Some(Utc::now().naive_utc()),
    };

    // Pod created day before cutoff
    let before_cutoff = make_naive_datetime(2016, 11, 10, 23, 59, 59);

    let path = version.destination_path("OldPod", before_cutoff);

    // Before cutoff should use non-sharded path
    assert_eq!(path, "Specs/OldPod/1.0.0/OldPod.podspec.json");
}

#[test]
fn test_data_url_generation() {
    let version = PodVersion {
        id: 1,
        pod_id: 1,
        name: "3.0.0".to_string(),
        deleted: false,
        created_at: Some(Utc::now().naive_utc()),
        updated_at: Some(Utc::now().naive_utc()),
    };

    let old_date = make_naive_datetime(2015, 1, 1, 0, 0, 0);
    let repo = "CocoaPods/Specs";
    let sha = "abc123def456";

    let url = version.data_url("TestPod", old_date, repo, sha);

    assert_eq!(
        url,
        "https://raw.githubusercontent.com/CocoaPods/Specs/abc123def456/Specs/TestPod/3.0.0/TestPod.podspec.json"
    );
}

#[test]
fn test_owner_email_normalization() {
    assert_eq!(Owner::normalize_email("Test@Example.COM"), "test@example.com");
    assert_eq!(Owner::normalize_email("  user@domain.org  "), "user@domain.org");
    assert_eq!(Owner::normalize_email("UPPER@CASE.NET"), "upper@case.net");
}

#[test]
fn test_owner_name_normalization() {
    assert_eq!(Owner::normalize_name("  John Doe  "), "John Doe");
    assert_eq!(Owner::normalize_name("Jane"), "Jane");
    assert_eq!(Owner::normalize_name("   Spaces   Everywhere   "), "Spaces   Everywhere");
}

#[test]
fn test_pod_version_different_versions() {
    let versions = vec!["1.0.0", "2.0.0-beta", "3.0.0.rc1", "10.20.30"];

    for ver in versions {
        let version = PodVersion {
            id: 1,
            pod_id: 1,
            name: ver.to_string(),
            deleted: false,
            created_at: Some(Utc::now().naive_utc()),
            updated_at: Some(Utc::now().naive_utc()),
        };

        let old_date = make_naive_datetime(2015, 1, 1, 0, 0, 0);
        let path = version.destination_path("TestPod", old_date);

        assert!(
            path.contains(&format!("/{}/", ver)),
            "Path should contain version: {}",
            ver
        );
    }
}

#[test]
fn test_sharding_consistency() {
    // Same pod name should always produce same shards
    let version1 = PodVersion {
        id: 1,
        pod_id: 1,
        name: "1.0.0".to_string(),
        deleted: false,
        created_at: Some(Utc::now().naive_utc()),
        updated_at: Some(Utc::now().naive_utc()),
    };

    let version2 = PodVersion {
        id: 2,
        pod_id: 1,
        name: "2.0.0".to_string(),
        deleted: false,
        created_at: Some(Utc::now().naive_utc()),
        updated_at: Some(Utc::now().naive_utc()),
    };

    let new_date = make_naive_datetime(2020, 1, 1, 0, 0, 0);

    let path1 = version1.destination_path("ConsistentPod", new_date);
    let path2 = version2.destination_path("ConsistentPod", new_date);

    // Extract shard prefix (first 4 segments: Specs/s1/s2/s3)
    let prefix1: Vec<&str> = path1.split('/').take(4).collect();
    let prefix2: Vec<&str> = path2.split('/').take(4).collect();

    assert_eq!(prefix1, prefix2, "Same pod should have same shard prefix");
}

// =============================================================================
// Pod Model Tests
// =============================================================================

#[test]
fn test_pod_normalize_name() {
    assert_eq!(Pod::normalize_name("AFNetworking"), "afnetworking");
    assert_eq!(Pod::normalize_name("MyPod"), "mypod");
    assert_eq!(Pod::normalize_name("UPPERCASE"), "uppercase");
    assert_eq!(Pod::normalize_name("MixedCase123"), "mixedcase123");
}

// =============================================================================
// Session Model Tests
// =============================================================================

#[test]
fn test_session_generate_token_length() {
    let token = Session::generate_token();
    assert_eq!(token.len(), 32); // 16 bytes = 32 hex chars
}

#[test]
fn test_session_generate_token_is_hex() {
    let token = Session::generate_token();
    assert!(token.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn test_session_generate_token_is_random() {
    let token1 = Session::generate_token();
    let token2 = Session::generate_token();
    assert_ne!(token1, token2, "Two generated tokens should be different");
}

#[test]
fn test_session_is_valid_future_date() {
    let session = Session {
        id: 1,
        owner_id: 1,
        token: "test".to_string(),
        verification_token: None,
        verified: true,
        valid_until: (Utc::now() + Duration::days(10)).naive_utc(),
        created_from_ip: "127.0.0.1".to_string(),
        description: None,
        created_at: Some(Utc::now().naive_utc()),
        updated_at: Some(Utc::now().naive_utc()),
    };
    assert!(session.is_valid());
}

#[test]
fn test_session_is_valid_past_date() {
    let session = Session {
        id: 1,
        owner_id: 1,
        token: "test".to_string(),
        verification_token: None,
        verified: true,
        valid_until: (Utc::now() - Duration::days(1)).naive_utc(),
        created_from_ip: "127.0.0.1".to_string(),
        description: None,
        created_at: Some(Utc::now().naive_utc()),
        updated_at: Some(Utc::now().naive_utc()),
    };
    assert!(!session.is_valid());
}

#[test]
fn test_session_is_active_verified_and_valid() {
    let session = Session {
        id: 1,
        owner_id: 1,
        token: "test".to_string(),
        verification_token: None,
        verified: true,
        valid_until: (Utc::now() + Duration::days(10)).naive_utc(),
        created_from_ip: "127.0.0.1".to_string(),
        description: None,
        created_at: Some(Utc::now().naive_utc()),
        updated_at: Some(Utc::now().naive_utc()),
    };
    assert!(session.is_active());
}

#[test]
fn test_session_is_active_unverified() {
    let session = Session {
        id: 1,
        owner_id: 1,
        token: "test".to_string(),
        verification_token: Some("verifytoken".to_string()),
        verified: false,
        valid_until: (Utc::now() + Duration::days(10)).naive_utc(),
        created_from_ip: "127.0.0.1".to_string(),
        description: None,
        created_at: Some(Utc::now().naive_utc()),
        updated_at: Some(Utc::now().naive_utc()),
    };
    assert!(!session.is_active());
}

#[test]
fn test_session_is_active_expired() {
    let session = Session {
        id: 1,
        owner_id: 1,
        token: "test".to_string(),
        verification_token: None,
        verified: true,
        valid_until: (Utc::now() - Duration::days(1)).naive_utc(),
        created_from_ip: "127.0.0.1".to_string(),
        description: None,
        created_at: Some(Utc::now().naive_utc()),
        updated_at: Some(Utc::now().naive_utc()),
    };
    assert!(!session.is_active());
}

#[test]
fn test_session_prolonged_valid_until() {
    let new_valid = Session::prolonged_valid_until();
    let now = Utc::now().naive_utc();

    // Should be approximately 128 days from now
    let diff = new_valid - now;
    assert!(diff.num_days() >= 127 && diff.num_days() <= 129);
}

// =============================================================================
// Commit Model Tests
// =============================================================================

#[test]
fn test_commit_validate_sha_valid() {
    assert!(Commit::validate_sha("a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2"));
    assert!(Commit::validate_sha("0123456789abcdef0123456789abcdef01234567"));
    assert!(Commit::validate_sha("ABCDEF0123456789abcdef0123456789ABCDEF01"));
}

#[test]
fn test_commit_validate_sha_invalid_length() {
    assert!(!Commit::validate_sha("short"));
    assert!(!Commit::validate_sha("a1b2c3d4e5f6")); // too short
    assert!(!Commit::validate_sha("a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2a")); // too long
}

#[test]
fn test_commit_validate_sha_invalid_chars() {
    assert!(!Commit::validate_sha("a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1bX")); // X not hex
    assert!(!Commit::validate_sha("a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b!")); // ! not hex
    assert!(!Commit::validate_sha("a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1 2")); // space
}

// =============================================================================
// LogLevel Tests
// =============================================================================

#[test]
fn test_log_level_from_str() {
    assert_eq!("info".parse::<LogLevel>().unwrap(), LogLevel::Info);
    assert_eq!("warning".parse::<LogLevel>().unwrap(), LogLevel::Warning);
    assert_eq!("error".parse::<LogLevel>().unwrap(), LogLevel::Error);
}

#[test]
fn test_log_level_from_str_case_insensitive() {
    assert_eq!("INFO".parse::<LogLevel>().unwrap(), LogLevel::Info);
    assert_eq!("Warning".parse::<LogLevel>().unwrap(), LogLevel::Warning);
    assert_eq!("ERROR".parse::<LogLevel>().unwrap(), LogLevel::Error);
}

#[test]
fn test_log_level_from_str_invalid() {
    assert!("warn".parse::<LogLevel>().is_err()); // "warn" is not valid (must be "warning")
    assert!("debug".parse::<LogLevel>().is_err());
    assert!("critical".parse::<LogLevel>().is_err());
}

#[test]
fn test_log_level_display() {
    assert_eq!(LogLevel::Info.to_string(), "info");
    assert_eq!(LogLevel::Warning.to_string(), "warning");
    assert_eq!(LogLevel::Error.to_string(), "error");
}
