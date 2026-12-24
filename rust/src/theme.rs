use super::*;
use windows_sys::Win32::{
    Storage::FileSystem::*,
    System::{Registry::*, Threading::*},
    UI::Shell::*,
};
pub unsafe fn request(a: &mut App) -> bool {
    if !a.owner {
        a.note("Taskleiste wird von der alten Island verwaltet");
        return false;
    }
    let choice = a.draft["taskbarTheme"].clone();
    let name = choice.as_str().unwrap();
    let prompt=format!("Windhawk-Taskleistenstil auf „{name}“ setzen?\nDie aktuellen Stilregeln des Taskbar Styler werden ersetzt.");
    if MessageBoxW(
        a.hwnd,
        w(&prompt).as_ptr(),
        w("Muusy Island · Taskleiste").as_ptr(),
        MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
    ) != IDYES
    {
        return false;
    }
    let exe = w(&std::env::current_exe().unwrap().to_string_lossy());
    let args = w(&format!("--theme {name}"));
    let verb = w("runas");
    let mut s: SHELLEXECUTEINFOW = zeroed();
    s.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    s.lpVerb = verb.as_ptr();
    s.lpFile = exe.as_ptr();
    s.lpParameters = args.as_ptr();
    s.fMask = SEE_MASK_NOCLOSEPROCESS;
    s.hwnd = a.hwnd;
    s.nShow = SW_HIDE;
    if ShellExecuteExW(&mut s) == 0 {
        a.note("Änderung abgebrochen");
        return false;
    }
    let mut code = 1;
    WaitForSingleObject(s.hProcess, 8000);
    GetExitCodeProcess(s.hProcess, &mut code);
    CloseHandle(s.hProcess);
    if code != 0 {
        a.note("Taskbar Styler fehlt oder Änderung fehlgeschlagen")
    }
    code == 0
}
fn rules(name: &str) -> Option<Vec<(String, String)>> {
    if !matches!(name, "muusy" | "clear" | "off") {
        return None;
    }
    let v: V =
        serde_json::from_str(include_str!("../themes.json").trim_start_matches('\u{feff}')).ok()?;
    let mut list = vec![("theme".into(), String::new())];
    for k in ["styleConstants", "themeResourceVariables"] {
        let items = v[name][k].as_array().cloned().unwrap_or_default();
        for i in 0..items.len().max(1) {
            list.push((
                format!("{k}[{i}]"),
                items.get(i).and_then(V::as_str).unwrap_or("").into(),
            ))
        }
    }
    let mut styles = v[name]["controlStyles"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if name != "off" {
        styles.extend(v["animations"]["controlStyles"].as_array()?.iter().cloned())
    }
    if styles.is_empty() {
        styles.push(json!({"target":"","styles":[""]}))
    }
    for (i, s) in styles.iter().enumerate() {
        list.push((format!("controlStyles[{i}].target"), st(s, "target").into()));
        for (j, x) in s["styles"].as_array()?.iter().enumerate() {
            list.push((
                format!("controlStyles[{i}].styles[{j}]"),
                x.as_str()?.into(),
            ))
        }
    }
    Some(list)
}
pub unsafe fn apply(name: &str) -> bool {
    let Some(list) = rules(name) else {
        return false;
    };
    let tx = CreateTransaction(null_mut(), null_mut(), 0, 0, 0, 5000, null());
    if tx == INVALID_HANDLE_VALUE {
        return false;
    }
    let mut parent = null_mut();
    let mut key = null_mut();
    let ok = (|| {
        if RegOpenKeyTransactedW(
            HKEY_LOCAL_MACHINE,
            w(r"SOFTWARE\Windhawk\Engine\Mods\windows-11-taskbar-styler").as_ptr(),
            0,
            KEY_READ | KEY_SET_VALUE,
            &mut parent,
            tx,
            null(),
        ) != 0
            || RegOpenKeyTransactedW(
                parent,
                w("Settings").as_ptr(),
                0,
                KEY_READ | KEY_SET_VALUE,
                &mut key,
                tx,
                null(),
            ) != 0
        {
            return false;
        }
        let mut remove = vec![];
        for i in 0..10000 {
            let mut buf = [0u16; 16384];
            let mut len = 16384;
            let rc = RegEnumValueW(
                key,
                i,
                buf.as_mut_ptr(),
                &mut len,
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            if rc == ERROR_NO_MORE_ITEMS {
                break;
            }
            if rc != 0 {
                return false;
            }
            let n = String::from_utf16_lossy(&buf[..len as usize]);
            if [
                "styleConstants[",
                "controlStyles[",
                "themeResourceVariables[",
            ]
            .iter()
            .any(|k| n.starts_with(k))
            {
                remove.push(n)
            }
        }
        for n in remove {
            if RegDeleteValueW(key, w(&n).as_ptr()) != 0 {
                return false;
            }
        }
        for (n, v) in list {
            let data = w(&v);
            if RegSetValueExW(
                key,
                w(&n).as_ptr(),
                0,
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            ) != 0
            {
                return false;
            }
        }
        RegSetValueExW(
            parent,
            w("SettingsChangeTime").as_ptr(),
            0,
            REG_DWORD,
            ((bridge::now() / 1000) as u32).to_le_bytes().as_ptr(),
            4,
        ) == 0
    })();
    if !key.is_null() {
        RegCloseKey(key);
    }
    if !parent.is_null() {
        RegCloseKey(parent);
    }
    let success = ok && CommitTransaction(tx) != 0;
    if !success {
        RollbackTransaction(tx);
    }
    CloseHandle(tx);
    success
}
#[test]
fn theme_names() {
    for s in ["muusy", "clear", "off"] {
        assert!(rules(s).unwrap().len() >= 5)
    }
    assert!(rules("animations").is_none())
}
