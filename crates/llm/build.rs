use std::{env, fmt::Write, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest_directory = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").ok_or("missing CARGO_MANIFEST_DIR")?);
    let profiles_directory = manifest_directory.join("profiles");
    
    println!("cargo:rerun-if-changed={}", profiles_directory.display());

    let mut files = fs::read_dir(&profiles_directory)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()?;
    files.retain(|path| path.is_file() && path.extension().is_some_and(|extension| extension == "yaml"));
    files.sort();

    let mut generated = String::from("const BUILTIN_MODEL_PROFILE_YAML: &[(&str, &str)] = &[\n");

    for path in files {
        println!("cargo:rerun-if-changed={}", path.display());
    
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("profile filename must be UTF-8")?;
    
        writeln!(
            generated,
            "    ({file_name:?}, include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/profiles/\", {file_name:?}))),"
        )?;
    }
    
    generated.push_str("];\n");

    let output_directory = PathBuf::from(env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?);
    
    fs::write(output_directory.join("builtin_model_profiles.rs"), generated)?;
    
    Ok(())
}
