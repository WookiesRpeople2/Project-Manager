use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("openapi.json");
    let contract = format!(
        "{}\n",
        project_manager::http::router::contract().to_pretty_json()?
    );
    if std::fs::read_to_string(&path).is_ok_and(|current| current == contract) {
        return Ok(());
    }
    std::fs::write(&path, contract)?;
    println!("updated {}", path.display());
    Ok(())
}
