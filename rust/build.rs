fn main() {
    println!("cargo:rerun-if-changed=assets/muusy-island-icon.ico");
    let root = std::path::PathBuf::from(std::env::var_os("ProgramFiles(x86)").unwrap())
        .join(r"Windows Kits\10\bin");
    let mut tools: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .flatten()
        .map(|d| d.path().join(r"x64\rc.exe"))
        .filter(|p| p.exists())
        .collect();
    tools.sort();
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(
        out.join("app.rc"),
        "1 ICON \"assets/muusy-island-icon.ico\"\n",
    )
    .unwrap();
    let res = out.join("app.res");
    assert!(
        std::process::Command::new(tools.last().expect("Windows SDK"))
            .arg("/nologo")
            .arg("/fo")
            .arg(&res)
            .arg(out.join("app.rc"))
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-arg={}", res.display())
}
