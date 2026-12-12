//! Rebuilds the crate when a migration changes, because `sqlx::migrate!` embeds the files.

/// Tells cargo to watch the migrations folder.
fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
