//! Checks that [`ca_output::HEADER`] matches the published header files in `dataset/`.

use std::path::PathBuf;

fn dataset(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../dataset")
        .join(file)
}

#[test]
fn header_matches_published_output_csv() -> Result<(), csv::Error> {
    assert_eq!(ca_output::read_header(&dataset("output.csv"))?, ca_output::HEADER);
    Ok(())
}

#[test]
fn header_matches_sample_output_csv() -> Result<(), csv::Error> {
    assert_eq!(
        ca_output::read_header(&dataset("sample_output.csv"))?,
        ca_output::HEADER
    );
    Ok(())
}
