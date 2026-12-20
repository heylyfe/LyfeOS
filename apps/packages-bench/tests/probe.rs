use packages_bench::probe::{validate_index_template, validate_read_only_sql, validate_rest_url};

#[test]
fn accepts_only_single_read_only_sql_statements() {
    assert!(validate_read_only_sql("SELECT id, update_available FROM manifest;").is_ok());
    assert!(
        validate_read_only_sql("WITH rows AS (SELECT id FROM manifest) SELECT id FROM rows")
            .is_ok()
    );
    for sql in [
        "DELETE FROM manifest",
        "SELECT * FROM manifest; DROP TABLE manifest",
        "SELECT * FROM manifest -- comment",
        "PRAGMA table_info(manifest)",
        "SELECT load_extension('x')",
        "WITH x AS (DELETE FROM manifest) SELECT * FROM x",
    ] {
        assert!(validate_read_only_sql(sql).is_err(), "should reject {sql}");
    }
}

#[test]
fn placeholders_must_be_quoted_sql_literals() {
    assert!(validate_index_template("SELECT '{{query}}', '{{id}}', '{{source}}'").is_ok());
    assert!(validate_index_template("SELECT {{query}}").is_err());
    assert!(validate_index_template("SELECT '{{query}}' || {{id}}").is_err());
}

#[test]
fn restricts_rest_urls_to_non_credentialed_read_endpoints() {
    assert!(validate_rest_url("https://packages.example.test/api").is_ok());
    assert!(validate_rest_url("http://localhost:7071/api").is_ok());
    for url in [
        "http://packages.example.test/api",
        "https://user:redacted@packages.example.test/api",
        "https://packages.example.test/api?code=redacted",
        "https://packages.example.test/api#fragment",
    ] {
        assert!(validate_rest_url(url).is_err(), "should reject {url}");
    }
}
