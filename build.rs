use std::{env, fs, path::PathBuf, process::Command};

fn resource_compiler() -> Option<PathBuf> {
    // A developer prompt normally supplies the compiler directly on PATH.
    if let Some(path) = env::var_os("PATH") {
        if let Some(rc) = env::split_paths(&path)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join("rc.exe"))
            .find(|rc| rc.is_file())
        {
            return Some(rc);
        }
    }

    // In ordinary PowerShell, fall back to the newest installed Windows 10/11 SDK.
    let host = match env::consts::ARCH {
        "aarch64" => "arm64",
        "x86" => "x86",
        _ => "x64",
    };
    let roots = env::var_os("WindowsSdkDir")
        .map(PathBuf::from)
        .into_iter()
        .chain(
            ["ProgramFiles(x86)", "ProgramFiles"]
                .into_iter()
                .filter_map(env::var_os)
                .map(|base| PathBuf::from(base).join("Windows Kits/10")),
        );
    for root in roots {
        let Ok(entries) = fs::read_dir(root.join("bin")) else {
            continue;
        };
        let newest = entries
            .filter_map(Result::ok)
            .filter_map(|dir| {
                let version: Vec<u32> = dir
                    .file_name()
                    .to_str()?
                    .split('.')
                    .map(str::parse)
                    .collect::<Result<_, _>>()
                    .ok()?;
                let exe = dir.path().join(host).join("rc.exe");
                exe.is_file().then_some((version, exe))
            })
            .max();
        if let Some((_, rc)) = newest {
            return Some(rc);
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=assets/orbit.ico");
    println!("cargo:rerun-if-changed=ThirdPartyNotices.txt");
    println!("cargo:rerun-if-env-changed=WindowsSdkDir");
    println!("cargo:rerun-if-env-changed=PATH");
    if !env::var("TARGET")
        .unwrap_or_default()
        .ends_with("windows-msvc")
    {
        return;
    }
    let Some(rc) = resource_compiler() else {
        println!("cargo:warning=Не найден rc.exe из Windows SDK. Orbit будет собран без значка и сведений о версии.");
        return;
    };
    let res = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("orbit.res");
    let status = Command::new(&rc)
        .args(["/nologo", "/fo"])
        .arg(&res)
        .arg("app.rc")
        .status()
        .expect("Не удалось запустить rc.exe");
    assert!(
        status.success(),
        "Ошибка компиляции ресурсов Orbit в rc.exe"
    );
    println!("cargo:rustc-link-arg-bin=Orbit={}", res.display());
}
