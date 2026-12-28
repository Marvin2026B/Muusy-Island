use super::*;
use std::mem::{size_of, zeroed};
use windows_sys::Win32::{
    Devices::DeviceAndDriverInstallation::*,
    System::{Registry::*, Threading::*},
    UI::{Controls::Dialogs::*, Shell::*},
};
pub unsafe fn surface(width: i32, height: i32) -> (HDC, HBITMAP, HGDIOBJ, *mut u8) {
    let dc = CreateCompatibleDC(null_mut());
    let mut info: BITMAPINFO = zeroed();
    let mut bits = null_mut();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = width;
    info.bmiHeader.biHeight = -height;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    let old = SelectObject(dc, bmp);
    (dc, bmp, old, bits.cast())
}
pub unsafe fn free(dc: HDC, bmp: HBITMAP, old: HGDIOBJ) {
    SelectObject(dc, old);
    DeleteObject(bmp);
    DeleteDC(dc);
}
pub unsafe fn icon(path: &str) -> Option<tiny_skia::Pixmap> {
    if path.is_empty() || path.starts_with("\\\\") {
        return None;
    }
    let mut info: SHFILEINFOW = zeroed();
    let mut flags = SHGFI_ICON | SHGFI_LARGEICON;
    let mut pidl = null_mut();
    let name = w(path);
    let source = if app_id(path).is_some() {
        if SHParseDisplayName(name.as_ptr(), null_mut(), &mut pidl, 0, null_mut()) < 0
            || pidl.is_null()
        {
            return None;
        }
        flags |= SHGFI_PIDL;
        pidl.cast()
    } else {
        name.as_ptr()
    };
    let result = SHGetFileInfoW(source, 0, &mut info, size_of::<SHFILEINFOW>() as u32, flags);
    if !pidl.is_null() {
        windows_sys::Win32::System::Com::CoTaskMemFree(pidl.cast());
    }
    if result == 0 {
        return None;
    }
    let (dc, bmp, old, bits) = surface(32, 32);
    let mut p = tiny_skia::Pixmap::new(32, 32)?;
    if !bits.is_null() {
        std::ptr::write_bytes(bits, 0, 4096);
        DrawIconEx(dc, 0, 0, info.hIcon, 32, 32, 0, null_mut(), DI_NORMAL);
        GdiFlush();
        p.data_mut()
            .copy_from_slice(std::slice::from_raw_parts(bits, 4096));
        for b in p.data_mut().chunks_exact_mut(4) {
            b.swap(0, 2)
        }
    }
    DestroyIcon(info.hIcon);
    free(dc, bmp, old);
    Some(p)
}
pub unsafe fn pick(hwnd: HWND) -> Option<V> {
    let mut file = [0u16; 2048];
    let mut d: OPENFILENAMEW = zeroed();
    let filter = w("Apps und Verknüpfungen\0*.exe;*.lnk\0\0");
    d.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    d.hwndOwner = hwnd;
    d.lpstrFilter = filter.as_ptr();
    d.lpstrFile = file.as_mut_ptr();
    d.nMaxFile = 2048;
    d.Flags = OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST;
    if GetOpenFileNameW(&mut d) == 0 {
        return None;
    }
    let path = String::from_utf16_lossy(&file[..file.iter().position(|&x| x == 0)?]);
    let name = std::path::Path::new(&path).file_stem()?.to_str()?;
    Some(json!({"name":name,"path":path}))
}
unsafe extern "system" fn find(hwnd: HWND, ptr: LPARAM) -> i32 {
    let target = &mut *(ptr as *mut (String, HWND));
    if IsWindowVisible(hwnd) == 0 || GetWindowTextLengthW(hwnd) == 0 {
        return 1;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if proc.is_null() {
        return 1;
    }
    let mut buf = [0u16; 2048];
    let mut n = 2048;
    let ok = QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &mut n);
    CloseHandle(proc);
    if ok != 0 {
        let file = String::from_utf16_lossy(&buf[..n as usize]).to_lowercase();
        let same = file == target.0
            || target.0.ends_with("\\discord\\discord.exe")
                && file.ends_with("\\discord.exe")
                && file.contains("\\discord\\phoenix-")
            || target.0.ends_with("\\notepad.exe") && file.ends_with("\\notepad.exe");
        if same
            && (!file.ends_with("\\explorer.exe") || {
                let mut class = [0u16; 128];
                let n = GetClassNameW(hwnd, class.as_mut_ptr(), 128);
                String::from_utf16_lossy(&class[..n as usize]) == "CabinetWClass"
            })
        {
            target.1 = hwnd;
            return 0;
        }
    }
    1
}
pub unsafe fn launch(path: &str) -> bool {
    if let Some(id) = app_id(path) {
        use windows::{
            core::PCWSTR,
            Win32::{
                System::Com::{CoCreateInstance, CLSCTX_LOCAL_SERVER},
                UI::Shell::{ApplicationActivationManager, IApplicationActivationManager, AO_NONE},
            },
        };
        let Ok(manager): windows::core::Result<IApplicationActivationManager> =
            CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)
        else {
            return false;
        };
        return manager
            .ActivateApplication(PCWSTR(w(id).as_ptr()), PCWSTR::null(), AO_NONE)
            .is_ok();
    }
    if !valid_choice(path) {
        return false;
    }
    if let Some(dest) = resolve(path) {
        let mut target: (String, HWND) = (dest.to_lowercase(), null_mut());
        EnumWindows(Some(find), (&mut target as *mut (String, HWND)) as isize);
        if !target.1.is_null() {
            if IsIconic(target.1) != 0 {
                ShowWindow(target.1, SW_RESTORE);
            }
            SetForegroundWindow(target.1);
            return true;
        }
    }
    if path.to_lowercase().ends_with(".lnk") {
        return ShellExecuteW(
            null_mut(),
            w("open").as_ptr(),
            w(path).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        ) as usize
            > 32;
    }
    std::process::Command::new(path).spawn().is_ok()
}
pub fn dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("Muusy Island 2")
}
pub fn config() -> V {
    let new = dir().join("settings.json");
    let original = PathBuf::from(std::env::var_os("USERPROFILE").unwrap())
        .join(r"Documents\Muusy Island\island-settings.json");
    let own = new.exists();
    let mut cfg: V = if own {
        serde_json::from_slice(&std::fs::read(new).expect("settings")).expect("invalid settings")
    } else {
        let mut v=std::fs::read(&original).ok().and_then(|b|serde_json::from_slice::<V>(b.strip_prefix(&[239,187,191]).unwrap_or(&b)).ok()).unwrap_or_else(||json!({"size":"Standard","position":"TopCenter","sources":{"youtube":true,"spotify":true,"vlc":true},"apps":[],"hotkeysEnabled":true,"hotkeys":{},"discordApplicationId":"1552350188495183953"}));
        v["autostart"] = json!(false);
        v["presence"] = json!(false);
        v["prismfxEnabled"] = json!(false);
        v
    };
    for (i, key) in KEYS.iter().enumerate() {
        if cfg["hotkeys"][key].is_null() {
            cfg["hotkeys"][key] = json!({"modifiers":3,"key":([32,37,39,73][i])})
        }
    }
    let apps = cfg["apps"].as_array_mut().unwrap();
    apps.resize(4, V::Null);
    for app in apps {
        if !own && st(app, "name") == "Discord" {
            app["path"] = json!(dir().parent().unwrap().join("Discord\\Discord.exe"))
        }
    }
    cfg
}
pub fn save(cfg: &V) -> std::io::Result<()> {
    use windows_sys::Win32::Storage::FileSystem::*;
    std::fs::create_dir_all(dir())?;
    let tmp = dir().join("settings.tmp");
    let path = dir().join("settings.json");
    std::fs::write(&tmp, serde_json::to_vec_pretty(cfg)?)?;
    if unsafe {
        MoveFileExW(
            w(&tmp.to_string_lossy()).as_ptr(),
            w(&path.to_string_lossy()).as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}
pub unsafe fn autostart(on: bool) -> bool {
    let mut k = null_mut();
    if RegOpenKeyExW(
        HKEY_CURRENT_USER,
        w(r"Software\Microsoft\Windows\CurrentVersion\Run").as_ptr(),
        0,
        KEY_SET_VALUE,
        &mut k,
    ) != 0
    {
        return false;
    }
    if on {
        let mut read = null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w(r"Software\Microsoft\Windows\CurrentVersion\Run").as_ptr(),
            0,
            KEY_QUERY_VALUE,
            &mut read,
        ) == 0
        {
            let mut size = 0;
            let conflict = RegQueryValueExW(
                read,
                w("YouTubeMusicDynamicIsland").as_ptr(),
                null_mut(),
                null_mut(),
                null_mut(),
                &mut size,
            ) == 0;
            RegCloseKey(read);
            if conflict {
                RegCloseKey(k);
                return false;
            }
        }
    }
    let key = w("MuusyIsland2");
    let exe = w(&format!(
        "\"{}\"",
        std::env::current_exe().unwrap().display()
    ));
    let rc = if on {
        RegSetValueExW(
            k,
            key.as_ptr(),
            0,
            REG_SZ,
            exe.as_ptr().cast(),
            (exe.len() * 2) as u32,
        )
    } else {
        RegDeleteValueW(k, key.as_ptr())
    };
    RegCloseKey(k);
    rc == 0 || (!on && rc == 2)
}
pub fn prism(on: bool) -> bool {
    let folder = dir().parent().unwrap().join(r"Programs\PrismFX");
    if !folder.join("main.py").is_file() {
        return false;
    }
    std::process::Command::new(folder.join(r".venv\Scripts\pythonw.exe"))
        .current_dir(&folder)
        .arg(folder.join("main.py"))
        .arg("--profile")
        .arg(PathBuf::from(std::env::var_os("USERPROFILE").unwrap()).join(".prismfx"))
        .arg(if on { "--minimized" } else { "--quit" })
        .spawn()
        .is_ok()
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DeviceKind {
    Headphones,
    Mouse,
    Keyboard,
    Other,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    pub kind: DeviceKind,
    pub level: u8,
    pub charging: bool,
}

#[derive(Default)]
struct Container {
    connected: Option<bool>,
    level: Option<u8>,
    class: u32,
    audio: bool,
    mouse: bool,
    keyboard: bool,
    hid: Option<Battery>,
}
impl Container {
    fn observe(&mut self, flag: Option<u8>, level: Option<u8>) {
        if let Some(flag) = flag {
            self.connected = Some(self.connected == Some(true) || flag != 0);
        }
        self.level = self.level.max(level.filter(|v| *v <= 100));
    }
    fn kind(&self) -> DeviceKind {
        match ((self.class >> 8) & 31, self.class & 0xc0) {
            (4, _) => DeviceKind::Headphones,
            (5, 128) => DeviceKind::Mouse,
            (5, 64) => DeviceKind::Keyboard,
            _ if self.mouse => DeviceKind::Mouse,
            _ if self.keyboard => DeviceKind::Keyboard,
            _ if self.audio => DeviceKind::Headphones,
            _ => DeviceKind::Other,
        }
    }
    fn reading(&self) -> Option<Battery> {
        if self.connected == Some(false) {
            return None;
        }
        self.level
            .map(|level| Battery {
                kind: self.kind(),
                level,
                charging: false,
            })
            .or(self.hid)
    }
}
type Containers = std::collections::HashMap<[u8; 16], Container>;
unsafe fn prop<const N: usize>(
    set: HDEVINFO,
    info: &SP_DEVINFO_DATA,
    id: u128,
    pid: u32,
) -> Option<[u8; N]> {
    let key = DEVPROPKEY {
        fmtid: windows_sys::core::GUID::from_u128(id),
        pid,
    };
    let mut buf = [0; N];
    let (mut ty, mut len) = (0, 0);
    (SetupDiGetDevicePropertyW(
        set,
        info,
        &key,
        &mut ty,
        buf.as_mut_ptr(),
        N as u32,
        &mut len,
        0,
    ) != 0
        && len as usize == N)
        .then_some(buf)
}
unsafe fn group(set: HDEVINFO, info: &SP_DEVINFO_DATA) -> Option<[u8; 16]> {
    let id = prop::<16>(set, info, 0x8c7ed2063f8a4827b3abae9e1faefc6c, 2)?;
    (id != [0; 16] && id != 0xffffffffffffffffu128.to_be_bytes()).then_some(id)
}
fn summarize(map: &Containers) -> Vec<Battery> {
    let mut result: Vec<_> = map.values().filter_map(Container::reading).collect();
    result.sort_by_key(|b| (b.kind, b.level, !b.charging));
    result.dedup_by_key(|b| b.kind);
    result.truncate(3);
    result
}
pub unsafe fn battery() -> Vec<Battery> {
    let set = SetupDiGetClassDevsW(null(), null(), null_mut(), DIGCF_ALLCLASSES | DIGCF_PRESENT);
    if set == -1isize {
        return vec![];
    }
    let mut info: SP_DEVINFO_DATA = zeroed();
    info.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
    let mut map = Containers::new();
    for i in 0..4096 {
        if SetupDiEnumDeviceInfo(set, i, &mut info) == 0 {
            break;
        }
        // Bluetooth can expose the level on an inactive hands-free service and
        // the connection on a different node of the same physical device.
        let Some(id) = group(set, &info) else {
            continue;
        };
        let c = map.entry(id).or_default();
        let g = info.ClassGuid;
        let guid = (g.data1 as u128) << 96
            | (g.data2 as u128) << 80
            | (g.data3 as u128) << 64
            | u64::from_be_bytes(g.data4) as u128;
        match guid {
            0x4d36e96be32511cebfc108002be10318 => c.keyboard = true,
            0x4d36e96fe32511cebfc108002be10318 => c.mouse = true,
            0xc166523cfe0c4a94a586f1a80cfbbf3e => c.audio = true,
            _ => {}
        }
        let level = prop::<1>(set, &info, 0x104ea3196ee24701bd478ddbf425bbe5, 2);
        let flag = prop::<1>(set, &info, 0x83da632697a640889453a1923f573b29, 15);
        c.observe(flag.map(|a| a[0]), level.map(|a| a[0]));
        if let Some(raw) = prop::<4>(set, &info, 0x2bd67d8b8beb48d587e06cda3428040a, 10) {
            c.class = c.class.max(u32::from_le_bytes(raw));
        }
    }
    SetupDiDestroyDeviceInfoList(set);
    hid_batteries(&mut map);
    summarize(&map)
}

#[test]
fn split_bluetooth_profiles() {
    for reversed in [false, true] {
        let mut c = Container {
            class: 0x240404,
            ..Default::default()
        };
        if reversed {
            c.observe(Some(1), None)
        }
        c.observe(Some(0), Some(50));
        if !reversed {
            assert_eq!(c.reading(), None);
            c.observe(Some(255), None)
        }
        c.observe(None, Some(255));
        assert_eq!(
            c.reading(),
            Some(Battery {
                kind: DeviceKind::Headphones,
                level: 50,
                charging: false
            })
        );
    }
}
#[test]
fn battery_priority() {
    let mut map = Containers::new();
    for (i, class, level) in [
        (1, 0x580, 30),
        (2, 0x540, 90),
        (3, 0x580, 15),
        (4, 0x404, 50),
        (5, 0, 10),
    ] {
        map.insert(
            [i; 16],
            Container {
                class,
                level: Some(level),
                ..Default::default()
            },
        );
    }
    assert_eq!(
        summarize(&map).iter().map(|b| b.level).collect::<Vec<_>>(),
        [50, 15, 90]
    );
}

use windows_sys::Win32::Devices::HumanInterfaceDevice::*;
unsafe fn hid_report(handle: HANDLE, prep: PHIDP_PREPARSED_DATA) -> Option<Battery> {
    let mut caps = HIDP_CAPS::default();
    if HidP_GetCaps(prep, &mut caps) != HIDP_STATUS_SUCCESS {
        return None;
    }
    for (kind, mut count, len) in [
        (
            HidP_Feature,
            caps.NumberFeatureValueCaps,
            caps.FeatureReportByteLength,
        ),
        (
            HidP_Input,
            caps.NumberInputValueCaps,
            caps.InputReportByteLength,
        ),
    ] {
        if len == 0 || count == 0 || count > 4096 {
            continue;
        }
        let mut all = vec![HIDP_VALUE_CAPS::default(); count as usize];
        if HidP_GetValueCaps(kind, all.as_mut_ptr(), &mut count, prep) != HIDP_STATUS_SUCCESS {
            continue;
        }
        for cap in all.into_iter().take(count as usize) {
            let usage = match cap.UsagePage {
                6 => 0x20,
                0x85 => 0x66,
                _ => continue,
            };
            if cap.IsRange {
                let range = cap.Anonymous.Range;
                if !(range.UsageMin..=range.UsageMax).contains(&usage) {
                    continue;
                }
            } else if cap.Anonymous.NotRange.Usage != usage {
                continue;
            }
            let mut report = vec![0u8; len as usize];
            report[0] = cap.ReportID;
            let read = if kind == HidP_Feature {
                HidD_GetFeature(handle, report.as_mut_ptr().cast(), len as u32)
            } else {
                HidD_GetInputReport(handle, report.as_mut_ptr().cast(), len as u32)
            };
            if !read {
                continue;
            }
            let mut level = 0;
            let mut charging = 0;
            if HidP_GetUsageValue(
                kind,
                cap.UsagePage,
                cap.LinkCollection,
                usage,
                &mut level,
                prep,
                report.as_ptr(),
                len as u32,
            ) != HIDP_STATUS_SUCCESS
            {
                continue;
            }
            let (min, max) = (cap.LogicalMin as i64, cap.LogicalMax as i64);
            if max <= min || !(min..=max).contains(&(level as i64)) {
                continue;
            }
            let percent = ((level as i64 - min) * 100 + (max - min) / 2) / (max - min);
            let power = HidP_GetUsageValue(
                kind,
                0x85,
                cap.LinkCollection,
                0x44,
                &mut charging,
                prep,
                report.as_ptr(),
                len as u32,
            ) == HIDP_STATUS_SUCCESS
                && charging != 0;
            let kind = match (caps.UsagePage, caps.Usage) {
                (1, 2) => DeviceKind::Mouse,
                (1, 6) => DeviceKind::Keyboard,
                _ => DeviceKind::Other,
            };
            return Some(Battery {
                kind,
                level: percent as u8,
                charging: power,
            });
        }
    }
    None
}
unsafe fn hid_batteries(entries: &mut Containers) {
    use windows_sys::Win32::Storage::FileSystem::*;
    let mut guid = zeroed();
    HidD_GetHidGuid(&mut guid);
    let set = SetupDiGetClassDevsW(
        &guid,
        null(),
        null_mut(),
        DIGCF_DEVICEINTERFACE | DIGCF_PRESENT,
    );
    if set == -1 {
        return;
    }
    let mut it: SP_DEVICE_INTERFACE_DATA = zeroed();
    it.cbSize = size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
    for i in 0..512 {
        if SetupDiEnumDeviceInterfaces(set, null(), &guid, i, &mut it) == 0 {
            break;
        }
        let mut buf = [0u32; 1024];
        let detail = buf.as_mut_ptr().cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
        (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
        let mut info: SP_DEVINFO_DATA = zeroed();
        info.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
        if SetupDiGetDeviceInterfaceDetailW(set, &it, detail, 4096, null_mut(), &mut info) == 0 {
            continue;
        }
        let Some(id) = group(set, &info) else {
            continue;
        };
        let container = entries.entry(id).or_default();
        if container.connected == Some(false) || container.reading().is_some() {
            continue;
        }
        let dev = CreateFileW(
            (*detail).DevicePath.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        );
        if dev == INVALID_HANDLE_VALUE {
            continue;
        }
        let mut prep = 0;
        if HidD_GetPreparsedData(dev, &mut prep) {
            if let Some(mut item) = hid_report(dev, prep) {
                if item.kind == DeviceKind::Other {
                    item.kind = container.kind();
                }
                container.hid = Some(item);
            }
            HidD_FreePreparsedData(prep);
        }
        CloseHandle(dev);
    }
    SetupDiDestroyDeviceInfoList(set);
}

fn resolve(path: &str) -> Option<String> {
    if path.to_lowercase().ends_with(".exe") {
        return Some(path.into());
    }
    let (dest, args) = shortcut(path)?;
    // A window belonging to the launcher need not belong to the requested app.
    (args.is_empty()
        && !dest.starts_with("\\\\")
        && dest.to_lowercase().ends_with(".exe")
        && PathBuf::from(&dest).is_file())
    .then_some(dest)
}
fn shortcut(path: &str) -> Option<(String, String)> {
    use windows::{
        core::{Interface, PCWSTR},
        Win32::{
            System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ},
            UI::Shell::{IShellLinkW, ShellLink},
        },
    };
    if path.starts_with("\\\\") {
        return None;
    }

    if !path.to_lowercase().ends_with(".lnk") {
        return None;
    }
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(PCWSTR(w(path).as_ptr()), STGM_READ).ok()?;
        let mut out = [0u16; 2048];
        link.GetPath(&mut out, null_mut(), 0).ok()?;
        let dest = String::from_utf16_lossy(&out[..out.iter().position(|&i| i == 0)?]);
        out.fill(0);
        link.GetArguments(&mut out).ok()?;
        let args = String::from_utf16_lossy(&out[..out.iter().position(|&i| i == 0)?]);
        Some((dest, args))
    }
}
const APPS: &str = r"shell:AppsFolder\";
fn app_id(path: &str) -> Option<&str> {
    let id = path.strip_prefix(APPS)?;
    let (family, entry) = id.split_once('!')?;
    let valid = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    };
    (id.len() <= 256 && family.contains('_') && valid(family) && valid(entry)).then_some(id)
}
fn installed_apps() -> windows::core::Result<Vec<V>> {
    use windows::{core::HSTRING, Management::Deployment::PackageManager};
    let mut apps = Vec::new();
    let packages = PackageManager::new()?.FindPackagesByUserSecurityId(&HSTRING::new())?;
    for package in packages {
        if package.IsFramework().unwrap_or(false) || package.IsResourcePackage().unwrap_or(false) {
            continue;
        }
        let Ok(entries) = package.GetAppListEntriesAsync().and_then(|op| op.join()) else {
            continue;
        };
        for entry in entries {
            let (Ok(id), Ok(name)) = (
                entry.AppUserModelId(),
                entry.DisplayInfo().and_then(|d| d.DisplayName()),
            ) else {
                continue;
            };
            let path = format!("{APPS}{id}");
            if app_id(&path).is_some() && !name.is_empty() {
                apps.push(json!({"name":name.to_string(),"path":path}));
            }
        }
    }
    Ok(apps)
}
pub fn choices(mut v: Vec<V>) -> Vec<V> {
    fn collect(folder: PathBuf, depth: u8, v: &mut Vec<V>) {
        if let Ok(files) = std::fs::read_dir(folder) {
            for file in files.flatten() {
                let Ok(kind) = file.file_type() else { continue };
                let path = file.path();
                if depth > 0 && kind.is_dir() {
                    collect(path, depth - 1, v)
                } else if kind.is_file()
                    && path
                        .extension()
                        .is_some_and(|s| s.eq_ignore_ascii_case("lnk"))
                {
                    let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
                        continue;
                    };
                    if !name.to_lowercase().contains("uninstall") {
                        v.push(json!({"name":name,"path":path}))
                    }
                }
            }
        }
    }
    for (env, sub, depth) in [
        ("APPDATA", r"Microsoft\Windows\Start Menu\Programs", 5),
        ("PROGRAMDATA", r"Microsoft\Windows\Start Menu\Programs", 5),
        ("USERPROFILE", "Desktop", 0),
        ("PUBLIC", "Desktop", 0),
    ] {
        if let Some(base) = std::env::var_os(env) {
            collect(PathBuf::from(base).join(sub), depth, &mut v)
        }
    }
    // A Start menu alias can have a different name from the packaged app.
    let mut names = std::collections::HashSet::new();
    let mut duplicates = std::collections::HashSet::new();
    for a in &v {
        let name = st(a, "name").to_lowercase();
        if !names.insert(name.clone()) {
            duplicates.insert(name);
        }
    }
    for a in &mut v {
        let path = st(a, "path");
        if !duplicates.contains(&st(a, "name").to_lowercase()) && !path.contains(r"\Startup\") {
            continue;
        }
        if let Some((exe, args)) = shortcut(path) {
            let target = args.trim().trim_matches('"');
            if exe.to_lowercase().ends_with(r"\explorer.exe") && app_id(target).is_some() {
                a["path"] = json!(target);
            }
        }
    }
    v.sort_by_cached_key(|a| st(a, "name").to_lowercase());
    // Prefer a registered app over same-name Start menu shortcuts.
    let registered: std::collections::HashSet<_> = v
        .iter()
        .filter(|a| app_id(st(a, "path")).is_some())
        .map(|a| st(a, "name").to_lowercase())
        .collect();
    v.retain(|a| {
        app_id(st(a, "path")).is_some() || !registered.contains(&st(a, "name").to_lowercase())
    });
    v.dedup_by(|a, b| a["path"] == b["path"]);
    v
}
pub fn valid_choice(path: &str) -> bool {
    if app_id(path).is_some() {
        return true;
    }
    let file = std::path::Path::new(path);
    file.is_absolute()
        && !path.starts_with(['\\', '/'])
        && !path.contains('\0')
        && file
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe") || ext.eq_ignore_ascii_case("lnk"))
        && file.is_file()
}

pub fn app_catalog() -> std::sync::mpsc::Receiver<Vec<V>> {
    let (send, recv) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        media::init();
        let _ = send.send(choices(installed_apps().unwrap_or_default()));
    });
    recv
}
#[test]
fn dock_validation() {
    assert!(valid_choice(r"shell:AppsFolder\Vendor.App_123!Main"));
    for s in [
        r"shell:AppsFolder\Vendor.App_123!Main /arg",
        r"\\server\bad.lnk",
        r"file:///tmp/x.exe",
        "https://example.com",
        "relative.exe",
    ] {
        assert!(!valid_choice(s))
    }
}
#[test]
#[ignore]
fn local_dock() {
    media::init();
    let apps = choices(installed_apps().unwrap());
    let codex: Vec<_> = apps.iter().filter(|a| st(a, "name") == "Codex").collect();
    assert_eq!(codex.len(), 1);
    let path = st(codex[0], "path");
    assert_eq!(path, r"shell:AppsFolder\OpenAI.Codex_2p2nqsd0c76g0!App");
    assert!(valid_choice(path));
    assert!(unsafe { icon(path) }.is_some());
}

pub fn app_source(path: &str) -> &'static str {
    if app_id(path).is_some() {
        "Windows-App"
    } else if path.to_lowercase().ends_with(".lnk") {
        "Verknüpfung"
    } else {
        "Programm"
    }
}
