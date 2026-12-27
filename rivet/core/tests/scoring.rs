use serde_json::json;

const BASE: &str = "CVSS:4.0/AV:N/AC:L/AT:N/PR:L/UI:N/VC:N/VI:L/VA:N/SC:N/SI:N/SA:N";

#[test]
fn cvss_reference_scores_and_safety_are_distinct() {
    for (suffix, expected, label) in [
        ("", 5.3, "CVSS-B"),
        ("/S:P", 5.3, "CVSS-B"),
        ("/MSI:S", 7.9, "CVSS-BE"),
    ] {
        let r = rivet_core::scoring::cvss(&format!("{BASE}{suffix}")).unwrap();
        assert_eq!(r["score"], expected);
        assert_eq!(r["nomenclature"], label);
    }
}

#[test]
fn malformed_vectors_never_get_scores() {
    for v in [
        "CVSS:4.0/AV:N".to_owned(),
        format!("{BASE}/AV:P"),
        format!("{BASE}/BOGUS:H"),
        BASE.replace("4.0", "3.1"),
    ] {
        assert!(rivet_core::scoring::cvss(&v).is_err());
    }
}

#[test]
fn denominators_and_missing_records_are_not_silently_removed() {
    let r = rivet_core::scoring::rates(3, 6, 1);
    assert_eq!(r["total"], 10);
    assert_eq!(r["lower_percent"], 30.0);
    assert_eq!(r["upper_percent"], 40.0);
    assert_eq!(r["coverage_percent"], 90.0);
    assert!(r["rate_percent"].is_null());
    assert_eq!(
        rivet_core::scoring::rates(0, 0, 0)["rate_percent"],
        json!(null)
    );
    assert_eq!(rivet_core::scoring::rates(1, 9, 0)["rate_percent"], 10.0);
}
