//! Windows Update Agent. Runs synchronously on one background thread per request.
//! WUA contacts the service selected by Windows, including managed update servers.
use ::windows::{
    core::{w, Interface, Result as WinResult, BSTR, HRESULT, PCWSTR},
    Win32::{
        Foundation::{
            CloseHandle, ERROR_CANCELLED, E_ACCESSDENIED, REGDB_E_CLASSNOTREG, SYSTEMTIME,
            VARIANT_FALSE, VARIANT_TRUE, WAIT_OBJECT_0,
        },
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
                COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, COINIT_MULTITHREADED,
            },
            LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32},
            Ole::VarUI8FromDec,
            Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE},
            UpdateAgent::*,
            Variant::{VariantClear, VariantTimeToSystemTime, VT_DATE},
        },
        UI::{
            Shell::{
                IsUserAnAdmin, ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC,
                SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
};
use std::{fmt::Write, os::windows::ffi::OsStrExt, sync::Mutex};
type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug, Default)]
pub struct Info {
    pub reboot: bool,
    pub history: Vec<String>,
    pub available: Vec<Item>,
    /// Last successful Automatic Updates search, not the separate Orbit search.
    pub last_check: Option<String>,
}
#[derive(Clone, Debug, Default)]
pub struct Item {
    pub title: String,
    pub size: u64,
    pub id: String,
    pub revision: i32,
    pub allowed: bool,
    pub reason: String,
}

const FILTER:&str="IsInstalled=0 and IsHidden=0 and Type='Software' and DeploymentAction='Installation' and BrowseOnly=0 and IsAssigned=1";
const STALE: &str = "Список обновлений изменился. Выполни проверку ещё раз.";
const BUSY: &str = "Центр обновления занят. Повтори попытку позже.";
const REBOOT: &str = "Для завершения предыдущей установки нужно перезагрузить компьютер.";
const RIGHTS: &str = "Недостаточно прав. Открой Центр обновления в параметрах Windows.";
const MANUAL: &str = "Установи это обновление в параметрах Windows.";
const LICENSE: &str = "Прими условия лицензии в Центре обновления Windows.";
const NETWORK: &str = "Нет связи со службой обновлений. Проверь сеть и повтори попытку.";
const POLICY: &str = "Обновления ограничены системной политикой.";
const NO_SERVICE: &str = "Служба обновлений Windows недоступна.";
const DISABLED: &str = "Служба обновлений Windows отключена.";
const NO_SPACE: &str = "Недостаточно места на диске.";
const DOWNLOAD: &str = "Не удалось скачать обновление. Проверь подключение и место на диске.";
const CANCELLED: &str = "Проверка или установка отменена.";
const FAILED: &str = "Операция не завершена. Проверь журнал обновлений Windows.";
const INSTALLED: &str = "Обновление установлено.";
const RESTART_NEEDED: &str = "Установлено. Для завершения перезагрузи компьютер.";
static OPERATION: Mutex<()> = Mutex::new(());

fn error(code: HRESULT) -> String {
    match code {
        E_ACCESSDENIED | WU_E_NO_USERTOKEN | WU_E_NO_INTERACTIVE_USER => RIGHTS.into(),
        WU_E_WU_DISABLED | WU_E_USER_ACCESS_DISABLED | WU_E_CALL_CANCELLED_BY_POLICY => {
            POLICY.into()
        }
        WU_E_AU_NOSERVICE | WU_E_SERVICE_STOP | REGDB_E_CLASSNOTREG => NO_SERVICE.into(),
        WU_E_NO_CONNECTION | WU_E_TIME_OUT => NETWORK.into(),
        WU_E_OPERATIONINPROGRESS | WU_E_SETUP_IN_PROGRESS | WU_E_EXCLUSIVE_INSTALL_CONFLICT => {
            BUSY.into()
        }
        WU_E_NO_UPDATE | WU_E_NOT_APPLICABLE | WU_E_CALL_CANCELLED_BY_HIDE => STALE.into(),
        WU_E_EULAS_DECLINED => LICENSE.into(),
        WU_E_SOURCE_ABSENT | WU_E_UH_DOESNOTSUPPORTACTION | WU_E_INSTALL_NOT_ALLOWED => {
            MANUAL.into()
        }
        WU_E_DOWNLOAD_FAILED => DOWNLOAD.into(),
        WU_E_CALL_CANCELLED => CANCELLED.into(),
        _ => match code.0 as u32 {
            0x80070422 => DISABLED.into(),
            0x80070070 => NO_SPACE.into(),
            0x80072EE2 | 0x80072EE7 | 0x80072EFD | 0x8024402C => NETWORK.into(),
            _ => format!(
                "Центр обновления Windows сообщил об ошибке 0x{:08X}.",
                code.0 as u32
            ),
        },
    }
}
trait WuaResult<T> {
    fn wua(self) -> Result<T>;
}
impl<T> WuaResult<T> for WinResult<T> {
    fn wua(self) -> Result<T> {
        self.map_err(|e| error(e.code()))
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

fn run<T>(work: impl FnOnce(&IUpdateSession, &IUpdateSearcher) -> Result<T>) -> Result<T> {
    let _exclusive = OPERATION.try_lock().map_err(|_| BUSY)?;
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().wua()?;
        let _apartment = Apartment;
        let session: IUpdateSession =
            CoCreateInstance(&UpdateSession, None, CLSCTX_INPROC_SERVER).wua()?;
        session.SetClientApplicationID(&BSTR::from("Orbit")).wua()?;
        // Keep the user's locale. Setting a foreign locale can block non-admin searches.
        let search = session.CreateUpdateSearcher().wua()?;
        work(&session, &search)
    }
}
fn date(value: f64, with_time: bool) -> Option<String> {
    if !value.is_finite() || value <= 0. {
        return None;
    }
    let mut t = SYSTEMTIME::default();
    if unsafe { VariantTimeToSystemTime(value, &mut t) } == 0 {
        return None;
    }
    let day = format!("{:02}.{:02}.{:04}", t.wDay, t.wMonth, t.wYear);
    Some(if with_time {
        format!("{day} {:02}:{:02} UTC", t.wHour, t.wMinute)
    } else {
        day
    })
}
fn last_check() -> Option<String> {
    unsafe {
        let auto: IAutomaticUpdates2 =
            CoCreateInstance(&AutomaticUpdates, None, CLSCTX_INPROC_SERVER).ok()?;
        let mut value = auto.Results().ok()?.LastSearchSuccessDate().ok()?;
        // VT_EMPTY is normal on a fresh installation.
        let timestamp = if value.Anonymous.Anonymous.vt == VT_DATE {
            date(value.Anonymous.Anonymous.Anonymous.date, true)
        } else {
            None
        };
        let _ = VariantClear(&mut value);
        timestamp
    }
}
fn clean(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn history(search: &IUpdateSearcher) -> Result<Vec<String>> {
    unsafe {
        let count = search.GetTotalHistoryCount().wua()?.clamp(0, 20);
        if count == 0 {
            return Ok(Vec::new());
        }
        let list = search.QueryHistory(0, count).wua()?;
        let mut lines = Vec::new();
        for i in 0..list.Count().wua()? {
            let e = list.get_Item(i).wua()?;
            let status = match e.ResultCode().wua()? {
                code if code == orcSucceeded && e.Operation().wua()? == uoUninstallation => {
                    "Удалено"
                }
                code if code == orcSucceeded => "Установлено",
                code if code == orcSucceededWithErrors => "С ошибками",
                code if code == orcAborted => "Отменено",
                code if code == orcInProgress => "В процессе",
                _ => "Не выполнено",
            };
            let day = date(e.Date().wua()?, false).unwrap_or_else(|| "Без даты".into());
            lines.push(format!(
                "{day} · {status} · {}",
                clean(&e.Title().wua()?.to_string())
            ));
        }
        Ok(lines)
    }
}
fn reboot_required() -> Result<bool> {
    unsafe {
        let system: ISystemInformation =
            CoCreateInstance(&SystemInformation, None, CLSCTX_INPROC_SERVER).wua()?;
        Ok(system.RebootRequired().wua()? != VARIANT_FALSE)
    }
}
fn snapshot(search: &IUpdateSearcher) -> Result<Info> {
    Ok(Info {
        reboot: reboot_required()?,
        history: history(search)?,
        last_check: last_check(),
        available: Vec::new(),
    })
}
pub fn status() -> Result<Info> {
    run(|_, search| snapshot(search))
}

fn preview_title(s: &str) -> bool {
    let lower = s.to_lowercase();
    [
        "preview",
        "предваритель",
        "insider",
        "beta",
        "бета-",
        "предпросмотр",
    ]
    .iter()
    .any(|word| lower.contains(word))
}
fn eligibility(u: &IUpdate, title: &str) -> Result<()> {
    unsafe {
        if u.Type().wua()? != utSoftware
            || u.DeploymentAction().wua()? != daInstallation
            || u.IsHidden().wua()? != VARIANT_FALSE
            || u.IsInstalled().wua()? != VARIANT_FALSE
        {
            return Err(STALE.into());
        }
        if preview_title(title)
            || u.IsBeta().wua()? != VARIANT_FALSE
            || u.cast::<IUpdate3>().wua()?.BrowseOnly().wua()? != VARIANT_FALSE
            || u.AutoSelectOnWebSites().wua()? != VARIANT_TRUE
        {
            return Err(
                "Предварительные и необязательные пакеты доступны только в Windows.".into(),
            );
        }
        if u.EulaAccepted().wua()? != VARIANT_TRUE {
            return Err(LICENSE.into());
        }
        if u.CanRequireSource().wua()? != VARIANT_FALSE
            || u.InstallationBehavior()
                .wua()?
                .CanRequestUserInput()
                .wua()?
                != VARIANT_FALSE
        {
            return Err(MANUAL.into());
        }
    }
    Ok(())
}
fn describe(u: &IUpdate) -> Result<Item> {
    unsafe {
        let identity = u.Identity().wua()?;
        let title = clean(&u.Title().wua()?.to_string());
        let reason = eligibility(u, &title).err().unwrap_or_default();
        let size = u
            .MaxDownloadSize()
            .and_then(|v| VarUI8FromDec(&v))
            .unwrap_or(0);
        Ok(Item {
            title,
            size,
            id: identity.UpdateID().wua()?.to_string(),
            revision: identity.RevisionNumber().wua()?,
            allowed: reason.is_empty(),
            reason,
        })
    }
}
fn search_updates(search: &IUpdateSearcher) -> Result<IUpdateCollection> {
    unsafe {
        search
            .SetCanAutomaticallyUpgradeService(VARIANT_FALSE)
            .wua()?;
        search.SetOnline(VARIANT_TRUE).wua()?;
        let result = search.Search(&BSTR::from(FILTER)).wua()?;
        if result.ResultCode().wua()? != orcSucceeded {
            return Err("Проверка завершилась не полностью. Повтори её позднее.".into());
        }
        result.Updates().wua()
    }
}
pub fn check() -> Result<Info> {
    run(|_, search| {
        let updates = search_updates(search)?;
        let mut info = snapshot(search)?;
        unsafe {
            for i in 0..updates.Count().wua()? {
                let mut item = describe(&updates.get_Item(i).wua()?)?;
                if info.reboot && item.allowed {
                    item.allowed = false;
                    item.reason = REBOOT.to_owned();
                }
                info.available.push(item);
            }
        }
        Ok(info)
    })
}
fn matches_confirmation(chosen: &Item, found: &Item) -> bool {
    chosen.allowed
        && found.allowed
        && !chosen.id.is_empty()
        && chosen.id.eq_ignore_ascii_case(&found.id)
        && chosen.revision == found.revision
        && chosen.title == found.title
        && chosen.size == found.size
}
fn recheck(search: &IUpdateSearcher, item: &Item) -> Result<IUpdate> {
    // Only fixed WUA criteria. Never interpolate the caller's title, ID or revision.
    let list = search_updates(search)?;
    unsafe {
        for i in 0..list.Count().wua()? {
            let u = list.get_Item(i).wua()?;
            let id = u.Identity().wua()?;
            if id
                .UpdateID()
                .wua()?
                .to_string()
                .eq_ignore_ascii_case(&item.id)
            {
                let found = describe(&u)?;
                if !found.allowed {
                    return Err(found.reason);
                }
                if matches_confirmation(item, &found) {
                    return Ok(u);
                }
                break;
            }
        }
    }
    Err(STALE.into())
}
fn ensure_ready(installer: &IUpdateInstaller) -> Result<()> {
    unsafe {
        if installer.IsBusy().wua()? != VARIANT_FALSE {
            return Err(BUSY.to_owned());
        }
        if installer.RebootRequiredBeforeInstallation().wua()? != VARIANT_FALSE
            || reboot_required()?
        {
            return Err(REBOOT.to_owned());
        }
    }
    Ok(())
}
fn operation_result(code: OperationResultCode, hr: i32) -> Result<()> {
    if hr < 0 {
        return Err(error(HRESULT(hr)));
    }
    if code != orcSucceeded {
        return Err(FAILED.into());
    }
    Ok(())
}
fn install(item: &Item) -> Result<bool> {
    if !item.allowed || item.id.is_empty() {
        return Err(MANUAL.into());
    }
    run(|session, search| unsafe {
        if reboot_required()? {
            return Err(REBOOT.to_owned());
        }
        let update = recheck(search, item)?;
        let one: IUpdateCollection =
            CoCreateInstance(&UpdateCollection, None, CLSCTX_INPROC_SERVER).wua()?;
        one.Add(&update).wua()?;
        let installer = session.CreateUpdateInstaller().wua()?;
        installer.SetUpdates(&one).wua()?;
        installer.SetAllowSourcePrompts(VARIANT_FALSE).wua()?;
        installer
            .cast::<IUpdateInstaller2>()
            .wua()?
            .SetForceQuiet(VARIANT_TRUE)
            .wua()?;
        installer
            .cast::<IUpdateInstaller3>()
            .wua()?
            .SetAttemptCloseAppsIfNecessary(VARIANT_FALSE)
            .wua()?;
        ensure_ready(&installer)?;
        if update.IsDownloaded().wua()? == VARIANT_FALSE {
            let downloader = session.CreateUpdateDownloader().wua()?;
            downloader.SetUpdates(&one).wua()?;
            let result = downloader.Download().wua()?;
            let part = result.GetUpdateResult(0).wua()?;
            operation_result(part.ResultCode().wua()?, part.HResult().wua()?)?;
            operation_result(result.ResultCode().wua()?, result.HResult().wua()?)?;
        }
        ensure_ready(&installer)?;
        let result = installer.Install().wua()?;
        let part = result.GetUpdateResult(0).wua()?;
        operation_result(part.ResultCode().wua()?, part.HResult().wua()?)?;
        operation_result(result.ResultCode().wua()?, result.HResult().wua()?)?;
        Ok(result.RebootRequired().wua()? != VARIANT_FALSE
            || part.RebootRequired().wua()? != VARIANT_FALSE)
    })
}

// Exactly one ASCII data argument, never a path, WUA expression or command.
// The child must independently find an eligible update matching every field.
const MODE: &str = "--orbit-install-update";
const MAX_TITLE_BYTES: usize = 4096;
fn payload(item: &Item) -> Option<String> {
    if !item.allowed
        || item.revision < 0
        || item.id.len() != 36
        || !item.id.bytes().enumerate().all(|(index, b)| match index {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
        || item.title.is_empty()
        || item.title.len() > MAX_TITLE_BYTES
        || item.title.chars().any(char::is_control)
    {
        return None;
    }
    let mut data = format!("{}:{}:{}:", item.id, item.revision, item.size);
    for b in item.title.as_bytes() {
        write!(&mut data, "{b:02x}").ok()?;
    }
    Some(data)
}
fn decode(data: &str) -> Option<Item> {
    let mut parts = data.splitn(4, ':');
    let id = parts.next()?.to_owned();
    let revision = parts.next()?.parse().ok()?;
    let size = parts.next()?.parse().ok()?;
    let hex = parts.next()?;
    if hex.len() > 2 * MAX_TITLE_BYTES || !hex.is_ascii() {
        return None;
    }
    let (pairs, tail) = hex.as_bytes().as_chunks::<2>();
    if !tail.is_empty() {
        return None;
    }
    let bytes = pairs
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect::<Option<Vec<_>>>()?;
    let item = Item {
        title: String::from_utf8(bytes).ok()?,
        size,
        id,
        revision,
        allowed: true,
        reason: String::new(),
    };
    // A canonical round trip rejects odd hex lengths, signs, extra fields, etc.
    (payload(&item)? == data).then_some(item)
}

// No files or named IPC. Normal exits and crashes cannot report success.
const DONE: u32 = 0x4f520001;
const NEEDS_REBOOT: u32 = 0x4f520002;
const ERROR_BASE: u32 = 0x4f520100;
const ERRORS: &[&str] = &[
    FAILED, STALE, BUSY, REBOOT, RIGHTS, MANUAL, LICENSE, NETWORK, POLICY, NO_SERVICE, DISABLED,
    NO_SPACE, DOWNLOAD, CANCELLED,
];
fn exit_status(result: Result<bool>) -> u32 {
    match result {
        Ok(false) => DONE,
        Ok(true) => NEEDS_REBOOT,
        Err(reason) => ERROR_BASE + ERRORS.iter().position(|&s| s == reason).unwrap_or(0) as u32,
    }
}
fn outcome(code: u32) -> Result<String> {
    match code {
        DONE => Ok(INSTALLED.into()),
        NEEDS_REBOOT => Ok(RESTART_NEEDED.into()),
        _ => Err(ERRORS
            .get(code.wrapping_sub(ERROR_BASE) as usize)
            .copied()
            .unwrap_or(FAILED)
            .into()),
    }
}

/// Must run before the UI, config, browser and normal command-line handling.
/// This entry point never requests elevation, even if run manually.
pub fn dispatch_install() {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new(MODE)) {
        return;
    }
    let item = args.next().and_then(|s| decode(s.to_str()?));
    let result = match item {
        Some(item) if args.next().is_none() => {
            if unsafe {
                SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32).is_ok()
                    && IsUserAnAdmin().as_bool()
            } {
                install(&item)
            } else {
                Err(RIGHTS.into())
            }
        }
        _ => Err(STALE.into()),
    };
    std::process::exit(exit_status(result) as i32);
}

/// Called on a worker only after the user confirms this particular update.
pub fn install_confirmed(item: &Item) -> Result<String> {
    let _exclusive = OPERATION.try_lock().map_err(|_| BUSY)?;
    let data = payload(item).ok_or(MANUAL)?;
    let exe = std::env::current_exe().map_err(|_| FAILED)?;
    let path: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    let params: Vec<u16> = format!("{MODE} {data}").encode_utf16().chain([0]).collect();
    let process = unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)
            .ok()
            .wua()?;
        let _apartment = Apartment;
        let mut request = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(path.as_ptr()),
            lpParameters: PCWSTR(params.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        if let Err(e) = ShellExecuteExW(&mut request) {
            return Err(if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                "Установка отменена. Запрос прав администратора отклонён.".into()
            } else {
                error(e.code())
            });
        }
        request.hProcess
    };
    if process.is_invalid() {
        return Err(FAILED.into());
    }
    let mut code = 0;
    unsafe {
        let finished = WaitForSingleObject(process, INFINITE) == WAIT_OBJECT_0
            && GetExitCodeProcess(process, &mut code).is_ok();
        let _ = CloseHandle(process);
        if !finished {
            return Err(FAILED.into());
        }
    }
    outcome(code)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Reads the local Windows Update history and reboot flag without an online search"]
    fn real_update_status_read_only() {
        let info = status().expect("Local WUA status unavailable");
        assert!(info.history.len() <= 20);
        assert!(info.available.is_empty());
    }
    #[test]
    fn helper_argument_is_one_bounded_and_unambiguous_value() {
        let selected = Item {
            id: "618dCA45-1875-4fc9-8552-5570b6ac56f7".into(),
            revision: 5,
            size: u64::MAX,
            title: "Обновление «A & B» : \"Загрузка\" (KB123)".into(),
            allowed: true,
            ..Default::default()
        };
        let data = payload(&selected).unwrap();
        assert!(data
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b'-' || b == b':'));
        assert!(matches_confirmation(&selected, &decode(&data).unwrap()));
        assert!(decode(&format!("{data}0")).is_none());
        assert!(decode(&format!("{data}ff")).is_none());
        assert!(decode(&format!("{data}:1")).is_none());
        assert!(decode(&data.replace(":5:", ":-5:")).is_none());
        assert!(decode(&data.replace("618d", " /x ")).is_none());
        assert!(payload(&Item {
            allowed: false,
            ..selected
        })
        .is_none());
    }
    #[test]
    fn only_expected_child_outcomes_can_report_success() {
        assert_eq!(outcome(exit_status(Ok(false))).unwrap(), INSTALLED);
        assert_eq!(outcome(exit_status(Ok(true))).unwrap(), RESTART_NEEDED);
        for &error in ERRORS {
            assert_eq!(outcome(exit_status(Err(error.into()))).unwrap_err(), error);
        }
        for other in [0, 1, 3010, 0xc0000005] {
            assert!(outcome(other).is_err());
        }
    }
    #[test]
    fn identity_and_confirmation_are_bound_to_one_revision() {
        let selected = Item {
            title: "Пакет".into(),
            id: "A".into(),
            size: 30,
            revision: 2,
            allowed: true,
            reason: String::new(),
        };
        assert!(matches_confirmation(&selected, &selected));
        for other in [
            Item {
                id: "B".into(),
                ..selected.clone()
            },
            Item {
                revision: 3,
                ..selected.clone()
            },
            Item {
                title: "Другой пакет".into(),
                ..selected.clone()
            },
            Item {
                size: 40,
                ..selected.clone()
            },
            Item {
                allowed: false,
                ..selected.clone()
            },
        ] {
            assert!(!matches_confirmation(&selected, &other));
        }
    }
    #[test]
    fn partial_results_and_previews_are_not_successes() {
        assert!(operation_result(orcSucceeded, 0).is_ok());
        assert!(operation_result(orcSucceededWithErrors, 0).is_err());
        assert!(operation_result(orcSucceeded, E_ACCESSDENIED.0).is_err());
        assert_eq!(error(E_ACCESSDENIED), RIGHTS);
        assert!(preview_title("Предварительная версия"));
        assert!(preview_title("Windows Update Preview"));
        assert!(!preview_title(
            "Накопительное обновление системы безопасности"
        ));
        assert_eq!(date(0., true), None);
    }
}
