use std::{collections::BTreeMap, env, fs, path::PathBuf, process::Command};

fn main() {
    match env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => link_availability_checks(),
        Ok("linux") => {
            // Where the packages have them; in an AppImage they are with all the others.
            engine_arg("-Wl,-rpath,$ORIGIN/../lib/OpenDictate:$ORIGIN/../lib");
            collect_engine_libs();
        }
        _ => collect_engine_libs(),
    }
    tauri_build::build()
}

/// For opendictate-engine only: OpenDictate itself has nothing to do with these libraries.
fn engine_arg(arg: &str) {
    println!("cargo:rustc-link-arg-bin=opendictate-engine={arg}");
}

/// The engine asks which version of macOS it is on before it uses something newer than the oldest
/// one we support. That is a function of clang's own library, which Rust doesn't link.
fn link_availability_checks() {
    let out = Command::new("clang").arg("--print-resource-dir").output().expect("clang has to be installed (xcode-select --install)");
    let library = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()).join("lib/darwin/libclang_rt.osx.a");
    assert!(library.exists(), "{} is missing", library.display());
    engine_arg(&library.display().to_string());
}

/// Puts the engine's shared libraries into `engine-libs`, from where they are packaged (see
/// tauri.linux.conf.json and tauri.windows.conf.json).
fn collect_engine_libs() {
    let dest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("engine-libs");
    // Nothing from an earlier build may end up in a package.
    let _ = fs::remove_dir_all(&dest);
    fs::create_dir_all(&dest).expect("engine-libs can't be created");

    // A library is there under several names (libggml.so, .so.0, .so.0.15): the one it is asked
    // for is the shortest with a version, or the one without if there is no other.
    let mut best: BTreeMap<String, (usize, PathBuf)> = BTreeMap::new();
    for key in ["DEP_TRANSCRIBE_CPP_RUNTIME_DIR", "DEP_TRANSCRIBE_CPP_MODULE_DIR"] {
        println!("cargo:rerun-if-env-changed={key}");
        let Some(dir) = env::var_os(key) else { continue };
        for file in fs::read_dir(&dir).unwrap_or_else(|e| panic!("{key}: {e}")).flatten().map(|f| f.path()) {
            let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let (library, rank) = match name.split_once(".so") {
                Some((stem, "")) => (stem.to_string(), usize::MAX),
                Some((stem, version)) if version.starts_with('.') => (stem.to_string(), version.len()),
                _ if name.ends_with(".dll") => (name, 0),
                _ => continue,
            };
            if best.get(&library).is_none_or(|(r, _)| rank < *r) {
                best.insert(library, (rank, file));
            }
        }
    }
    assert!(!best.is_empty(), "the engine has no libraries");
    for (_, file) in best.values() {
        fs::copy(file, dest.join(file.file_name().unwrap())).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    }

    // On Windows they need Microsoft's, which not every computer has. The workflow says where they are.
    println!("cargo:rerun-if-env-changed=VC_REDIST");
    if let Some(dir) = env::var_os("VC_REDIST") {
        for name in ["msvcp140.dll", "msvcp140_1.dll", "vcruntime140.dll", "vcruntime140_1.dll"] {
            fs::copy(PathBuf::from(&dir).join(name), dest.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
}
