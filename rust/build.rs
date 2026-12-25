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
        r#"1 ICON "assets/muusy-island-icon.ico"
1 VERSIONINFO
FILEVERSION 2,0,0,13
PRODUCTVERSION 2,0,0,13
FILEOS 0x40004
FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "ProductName", "Muusy Island"
   VALUE "ProductVersion", "2.0.0 Alpha 13"
   VALUE "FileDescription", "Muusy Island"
   VALUE "FileVersion", "2.0.0.13"
   VALUE "OriginalFilename", "MuusyIsland2.exe"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x409, 1200
 END
END
"#,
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
