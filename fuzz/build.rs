use std::{env, path::PathBuf};

fn find_protoc() -> Option<PathBuf> {
    if let Some(explicit) = env::var_os("PROTOC") {
        let path = PathBuf::from(explicit);
        if path.is_file() {
            return Some(path);
        }
    }

    if let Some(path_var) = env::var_os("PATH") {
        let exe_names = if cfg!(windows) {
            ["protoc.exe", "protoc"]
        } else {
            ["protoc", "protoc.exe"]
        };
        for dir in env::split_paths(&path_var) {
            for name in exe_names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    if let Some(home) = env::var_os("HOME") {
        for name in ["protoc", "protoc.exe"] {
            let candidate = PathBuf::from(&home).join(".local/bin").join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

fn main() {
    println!("cargo::rerun-if-changed=../proto/chaft/v1/event.proto");

    let mut config = prost_build::Config::new();
    if let Some(protoc) = find_protoc() {
        config.protoc_executable(protoc);
    }

    config
        .compile_protos(&["../proto/chaft/v1/event.proto"], &["../proto"])
        .expect("compile chaft.v1 protobuf definitions for differential fuzzer");
}
