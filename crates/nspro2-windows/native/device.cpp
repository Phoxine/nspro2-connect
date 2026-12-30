// Private driver maintenance child. The elevated parent serializes the transaction,
// locks the protected directories and validates the journal, signer and catalog.
#define UNICODE
#define _UNICODE
#include <windows.h>
#include <setupapi.h>
#include <newdev.h>
#include <cfgmgr32.h>
#include <shlobj.h>
#include <sddl.h>
#include <initguid.h>
#include <devguid.h>
#include <devpkey.h>
#include <cstdio>
#include <string>
#include <stdexcept>
#include <vector>

#pragma comment(lib, "setupapi")
#pragma comment(lib, "newdev")
#pragma comment(lib, "cfgmgr32")
#pragma comment(lib, "ole32")
#pragma comment(lib, "advapi32")
#pragma comment(lib, "shell32")
#pragma comment(lib, "crypt32")
#pragma comment(lib, "uuid")

static_assert(sizeof(void*) == 8);
constexpr wchar_t hardware[] = L"Root\\WinUHid\0";
constexpr DEVPROPKEY owner = {{0xab3dec91,0xb259,0x47b0,{0x88,0xcc,0xca,0x39,0x72,0xf3,0x13,0x12}},2};

#define CHECK(x) do { if (!(x)) { DWORD e = GetLastError(); \
    fprintf(stderr, "stop line %d last_error=%08lx\n", __LINE__, e); throw std::runtime_error(#x); } } while (0)

struct Set {
    HDEVINFO h;
    explicit Set(HDEVINFO value) : h(value) { CHECK(h != INVALID_HANDLE_VALUE); }
    Set(const Set&) = delete;
    // The set owns its device records and compatible driver list.
    ~Set() { SetupDiDestroyDeviceInfoList(h); }
};

static std::wstring id(Set& s, SP_DEVINFO_DATA& d) {
    wchar_t buf[MAX_DEVICE_ID_LEN]{};
    CHECK(SetupDiGetDeviceInstanceId(s.h, &d, buf, MAX_DEVICE_ID_LEN, nullptr));
    return buf;
}

static bool matches(Set& s, SP_DEVINFO_DATA& d) {
    DWORD type{}, bytes{};
    if (!SetupDiGetDeviceRegistryProperty(s.h, &d, SPDRP_HARDWAREID, &type, nullptr, 0, &bytes)) {
        DWORD error = GetLastError();
        if (error == ERROR_INVALID_DATA) return false;
        CHECK(error == ERROR_INSUFFICIENT_BUFFER);
    }
    CHECK(bytes >= 4 && bytes <= 65536 && bytes % sizeof(wchar_t) == 0);
    std::vector<wchar_t> ids(bytes / sizeof(wchar_t));
    DWORD used{};
    CHECK(SetupDiGetDeviceRegistryProperty(s.h, &d, SPDRP_HARDWAREID, &type,
        reinterpret_cast<BYTE*>(ids.data()), bytes, &used));
    // Bound every string walk by checking the final double terminator first.
    CHECK(type == REG_MULTI_SZ && used == bytes && !ids.back() && !ids[ids.size()-2]);
    for (auto p = ids.data(); *p; p += wcslen(p) + 1)
        if (!_wcsicmp(p, hardware)) return true;
    return false;
}

struct Reboot {};

static void flags(Set& s, SP_DEVINFO_DATA& d) {
    SP_DEVINSTALL_PARAMS p{};
    p.cbSize = sizeof(p);
    CHECK(SetupDiGetDeviceInstallParams(s.h, &d, &p));
    if (p.Flags & (DI_NEEDRESTART | DI_NEEDREBOOT)) throw Reboot{};
}

static void create(GUID token) {
    Set s(SetupDiCreateDeviceInfoList(&GUID_DEVCLASS_SYSTEM, nullptr));
    SP_DEVINFO_DATA d{};
    d.cbSize = sizeof(d);
    CHECK(SetupDiCreateDeviceInfo(s.h, L"WinUHid", &GUID_DEVCLASS_SYSTEM, nullptr,
        nullptr, DICD_GENERATE_ID, &d));
    CHECK(SetupDiSetDeviceRegistryProperty(s.h, &d, SPDRP_HARDWAREID,
        reinterpret_cast<const BYTE*>(hardware), sizeof(hardware)));
    CHECK(SetupDiCallClassInstaller(DIF_REGISTERDEVICE, s.h, &d));

    // A crash before this durable marker requires manual recovery. Never infer ownership.
    CHECK(SetupDiSetDeviceProperty(s.h, &d, &owner, DEVPROP_TYPE_GUID,
        reinterpret_cast<BYTE*>(&token), sizeof(token), 0));
    flags(s,d);
}

static void bind(Set& s, SP_DEVINFO_DATA& d, const wchar_t* oem) {
    CHECK(SetupDiBuildDriverInfoList(s.h, &d, SPDIT_COMPATDRIVER));
    SP_DRVINFO_DATA node{};
    node.cbSize = sizeof(node);
    CHECK(SetupDiEnumDriverInfo(s.h, &d, SPDIT_COMPATDRIVER, 0, &node));
    SP_DRVINFO_DATA other{};
    other.cbSize = sizeof(other);
    CHECK(!SetupDiEnumDriverInfo(s.h, &d, SPDIT_COMPATDRIVER, 1, &other)
        && GetLastError() == ERROR_NO_MORE_ITEMS);
    SP_DRVINFO_DETAIL_DATA info{};
    info.cbSize = sizeof(info);
    // Only static fields are needed. The optional variable-length ID list may not fit.
    CHECK(SetupDiGetDriverInfoDetail(s.h, &d, &node, &info, sizeof(info), nullptr)
        || GetLastError() == ERROR_INSUFFICIENT_BUFFER);
    CHECK(wmemchr(info.InfFileName, 0, MAX_PATH));
    wchar_t dir[MAX_PATH]{};
    auto n = GetSystemWindowsDirectory(dir, MAX_PATH);
    CHECK(n && n < MAX_PATH);
    CHECK(!_wcsicmp(info.InfFileName, (std::wstring(dir) + L"\\INF\\" + oem).c_str()));
    BOOL reboot{};
    CHECK(DiInstallDevice(nullptr, s.h, &d, &node, 0, &reboot));
    if (reboot) throw Reboot{};
    flags(s,d);
}

static GUID parse_guid(const std::wstring& text) {
    GUID value{};
    // Parse a GUID without any ProgID lookup.
    CHECK(text.size() == 38 && text.front() == L'{' && text.back() == L'}');
    CHECK(IIDFromString(text.c_str(), &value) == S_OK && value != GUID_NULL);
    wchar_t canonical[39]{};
    CHECK(StringFromGUID2(value, canonical, 39) == 39 && !_wcsicmp(text.c_str(), canonical));
    return value;
}

static std::wstring working_directory(bool allow_base) {
    CHECK(IsUserAnAdmin());
    PWSTR folder = nullptr;
    auto hr = SHGetKnownFolderPath(FOLDERID_ProgramFilesX64, 0, nullptr, &folder);
    std::wstring base = SUCCEEDED(hr) && folder ? folder : L"";
    CoTaskMemFree(folder);
    CHECK(!base.empty());
    base += L"\\NSPro2 Connect\\Driver";
    wchar_t exe[MAX_PATH]{}, cwd[MAX_PATH]{};
    auto size = GetModuleFileName(nullptr, exe, MAX_PATH);
    CHECK(size && size < MAX_PATH && !_wcsicmp(exe, (base + L"\\device.exe").c_str()));
    size = GetCurrentDirectory(MAX_PATH, cwd);
    CHECK(size && size < MAX_PATH);
    if (allow_base && !_wcsicmp(cwd, base.c_str())) return cwd;
    base += L"\\";
    CHECK(!_wcsnicmp(cwd, base.c_str(), base.size()));
    parse_guid(cwd + base.size());
    return cwd;
}

static std::wstring local_group() {
    wchar_t host[MAX_COMPUTERNAME_LENGTH + 1]{}, domain[256]{};
    DWORD count = ARRAYSIZE(host);
    CHECK(GetComputerName(host, &count));
    auto account = std::wstring(host) + L"\\NSPro2ConnectUsers";
    alignas(DWORD) BYTE sid[SECURITY_MAX_SID_SIZE]{};
    DWORD bytes = sizeof(sid), chars = ARRAYSIZE(domain);
    SID_NAME_USE kind{};
    CHECK(LookupAccountName(nullptr, account.c_str(), sid, &bytes, domain, &chars, &kind)
        && kind == SidTypeAlias && !_wcsicmp(host, domain));
    PWSTR raw = nullptr;
    CHECK(ConvertSidToStringSid(sid, &raw));
    std::wstring result(raw);
    LocalFree(raw);
    return result;
}

// Hold the three source handles without write/delete sharing through SetupAPI.
// Reparse points and unbounded reads are forbidden even in a protected directory.
struct File {
    HANDLE h;
    explicit File(const std::wstring& path) : h(CreateFile(path.c_str(), GENERIC_READ,
        FILE_SHARE_READ, nullptr, OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT, nullptr)) {
        CHECK(h != INVALID_HANDLE_VALUE);
    }
    File(const File&) = delete;
    ~File() { CloseHandle(h); }

    std::vector<BYTE> read() const {
        BY_HANDLE_FILE_INFORMATION info{};
        CHECK(GetFileInformationByHandle(h, &info) &&
            !(info.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY))
            && !info.nFileSizeHigh && info.nFileSizeLow && info.nFileSizeLow < 1024 * 1024);
        std::vector<BYTE> data(info.nFileSizeLow);
        DWORD used{};
        CHECK(ReadFile(h, data.data(), info.nFileSizeLow, &used, nullptr) && used == data.size());
        return data;
    }
};

static void pin(const std::vector<BYTE>& data, const char* expected) {
    BYTE digest[32]{};
    DWORD size = sizeof(digest);
    CHECK(CryptHashCertificate2(L"SHA256", 0, nullptr, data.data(),
        static_cast<DWORD>(data.size()), digest, &size) && size == sizeof(digest));
    constexpr char hex[] = "0123456789ABCDEF";
    for (BYTE b : digest) {
        CHECK(*expected++ == hex[b >> 4]);
        CHECK(*expected++ == hex[b & 15]);
    }
}

constexpr wchar_t original[] = L"WinUHidDriver.inf";
struct Package {
    File inf{original}, dll{L"WinUHidDriver.dll"}, cat{L"WinUHidDriver.cat"};
    std::vector<BYTE> inf_bytes = inf.read(), dll_bytes = dll.read(), cat_bytes = cat.read();
    Package() {
        CHECK(inf_bytes.size() % sizeof(wchar_t) == 0);
        std::wstring text(inf_bytes.size() / sizeof(wchar_t), 0);
        memcpy(text.data(), inf_bytes.data(), inf_bytes.size());
        auto sid = local_group();
        auto pos = text.find(sid);
        CHECK(pos != std::wstring::npos);
        text.replace(pos, sid.size(), L"S-1-5-21-407260007-407260008-407260009-1707");
        std::vector<BYTE> normalized(text.size() * sizeof(wchar_t));
        memcpy(normalized.data(), text.data(), normalized.size());
        pin(normalized, "0DEFEA2331AEC5BAFEF09DF35D3E661F2712978DA74390B5264E8D9FD2FCFD2E");
        pin(dll_bytes, "5EBB45F79DE85BAE098323BC3F0725A50D902A2A56077F81010DFA45DA092EAB");
    }
};

static bool valid_oem(const std::wstring& name) {
    return name.size() >= 8 && name.size() <= 17 && !_wcsnicmp(name.c_str(), L"oem", 3)
        && name.find_first_not_of(L"0123456789", 3) == name.size() - 4
        && !_wcsicmp(name.c_str() + name.size() - 4, L".inf");
}

struct Find {
    HANDLE h;
    ~Find() { if (h != INVALID_HANDLE_VALUE) FindClose(h); }
};

// Resolve every published third-party package through SetupAPI. Never infer the
// new OEM number by taking the highest one or by parsing localized PnPUtil text.
// No source demands an empty inventory. A source with no expected OEM name
// resolves an interrupted stage to zero or one byte-identical package.
static std::wstring inventory(const std::wstring& expected = {}, const Package* source = nullptr) {
    wchar_t windows[MAX_PATH]{};
    auto n = GetSystemWindowsDirectory(windows, MAX_PATH);
    CHECK(n && n < MAX_PATH);
    auto dir = std::wstring(windows) + L"\\INF\\";
    WIN32_FIND_DATA entry{};
    Find names{FindFirstFile((dir + L"oem*.inf").c_str(), &entry)};
    if (names.h == INVALID_HANDLE_VALUE) {
        CHECK(GetLastError() == ERROR_FILE_NOT_FOUND && expected.empty());
        return {};
    }
    std::wstring found;
    do {
        if (!valid_oem(entry.cFileName)) continue;
        const auto published = dir + entry.cFileName;
        wchar_t path[MAX_PATH]{};
        CHECK(SetupGetInfDriverStoreLocation(published.c_str(), nullptr, nullptr,
            path, ARRAYSIZE(path), nullptr));
        const wchar_t* leaf = wcsrchr(path, L'\\');
        CHECK(leaf);
        if (_wcsicmp(leaf + 1, original)) continue;
        CHECK(source && found.empty()
            && (expected.empty() || !_wcsicmp(expected.c_str(), entry.cFileName)));
        auto store = std::wstring(path, static_cast<size_t>(leaf + 1 - path));
        CHECK(File(published).read() == source->inf_bytes);
        CHECK(File(path).read() == source->inf_bytes);
        CHECK(File(store + L"WinUHidDriver.dll").read() == source->dll_bytes);
        CHECK(File(store + L"WinUHidDriver.cat").read() == source->cat_bytes);
        CHECK(_wcslwr_s(entry.cFileName, ARRAYSIZE(entry.cFileName)) == 0);
        found = entry.cFileName;
    } while (FindNextFile(names.h, &entry));
    CHECK(GetLastError() == ERROR_NO_MORE_FILES && (expected.empty() || !found.empty()));
    return found;
}

static std::wstring bound_inf(Set& set, SP_DEVINFO_DATA& d) {
    wchar_t name[MAX_PATH]{};
    DWORD bytes{};
    DEVPROPTYPE type{};
    if (!SetupDiGetDeviceProperty(set.h, &d, &DEVPKEY_Device_DriverInfPath,
        &type, reinterpret_cast<BYTE*>(name), sizeof(name), &bytes, 0)) {
        CHECK(GetLastError() == ERROR_NOT_FOUND);
        return {};
    }
    CHECK(type == DEVPROP_TYPE_STRING && bytes >= 4 && bytes <= sizeof(name)
        && !(bytes % 2) && !name[bytes/2-1] && wcslen(name) == bytes/2-1);
    return name;
}

// Include nonpresent devices. A second consumer anywhere (including outside
// ROOT) blocks maintenance before we touch even our own device instance.
static void device(const std::wstring& action, const GUID& token, const std::wstring& oem) {
    Set s(SetupDiGetClassDevs(nullptr, nullptr, nullptr, DIGCF_ALLCLASSES));
    SP_DEVINFO_DATA found{};
    bool installed = false;
    for (DWORD i = 0;; ++i) {
        SP_DEVINFO_DATA d{};
        d.cbSize = sizeof(d);
        if (!SetupDiEnumDeviceInfo(s.h, i, &d)) {
            CHECK(GetLastError() == ERROR_NO_MORE_ITEMS);
            break;
        }
        auto instance = id(s, d);
        bool root = !_wcsnicmp(instance.c_str(), L"ROOT\\", 5);
        bool named = !_wcsnicmp(instance.c_str(), L"ROOT\\WINUHID\\", 13);
        auto inf = oem.empty() ? std::wstring{} : bound_inf(s, d);
        if (!root || !matches(s, d)) {
            CHECK(!named && (inf.empty() || _wcsicmp(inf.c_str(), oem.c_str())));
            continue;
        }
        CHECK(action != L"absent" && !found.cbSize && named && d.ClassGuid == GUID_DEVCLASS_SYSTEM);
        GUID actual{};
        DWORD used{};
        DEVPROPTYPE type{};
        CHECK(SetupDiGetDeviceProperty(s.h, &d, &owner, &type,
            reinterpret_cast<BYTE*>(&actual), sizeof(actual), &used, 0)
            && type == DEVPROP_TYPE_GUID && used == sizeof(actual) && actual == token);
        installed = !inf.empty();
        CHECK(!installed || !_wcsicmp(inf.c_str(), oem.c_str()));
        found = d;
    }
    if (!found.cbSize) {
        if (action == L"create") create(token);
        else CHECK(action == L"absent" || action == L"remove");
        return;
    }
    if (action == L"create") return;
    if (action == L"bind" && !installed) {
        bind(s, found, oem.c_str());
        return;
    }
    if (action == L"remove") {
        // A live virtual controller is a child of this enumerator. Never tear
        // it down under another session. PnP may still veto the remove request.
        DEVINST child{};
        CHECK(CM_Get_Child(&child, found.DevInst, 0) == CR_NO_SUCH_DEVNODE);
        SP_REMOVEDEVICE_PARAMS p{};
        p.ClassInstallHeader.cbSize = sizeof(p.ClassInstallHeader);
        p.ClassInstallHeader.InstallFunction = DIF_REMOVE;
        p.Scope = DI_REMOVEDEVICE_GLOBAL;
        CHECK(SetupDiSetClassInstallParams(s.h, &found, &p.ClassInstallHeader, sizeof(p)));
        CHECK(SetupDiCallClassInstaller(DIF_REMOVE, s.h, &found));
        flags(s, found);
        return;
    }
    ULONG status{}, problem{};
    CHECK(installed && CM_Get_DevNode_Status(&status, &problem, found.DevInst, 0) == CR_SUCCESS
        && (status & DN_STARTED) && !(status & DN_HAS_PROBLEM) && !problem);
}

int wmain(int argc, wchar_t** argv) try {
    CHECK(argc >= 2 && argc <= 4);
    CHECK(SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32));
    std::wstring action = argv[1];
    bool probe = action == L"absent" || action == L"empty";
    auto dir = working_directory(probe);
    // Process lifetime owns this per-invocation mutex, including all early exits.
    HANDLE lock = CreateMutex(nullptr, TRUE, L"Global\\NSPro2ConnectDevice");
    CHECK(lock && GetLastError() != ERROR_ALREADY_EXISTS);
    if (action == L"resolve") {
        CHECK(argc == 2);
        Package package;
        auto name = inventory({}, &package);
        device(L"absent", GUID_NULL, name);
        printf("%ls\n", name.empty() ? L"-" : name.c_str());
        return 0;
    }
    if (probe || action == L"stage") {
        CHECK(argc == 2);
        device(L"absent", GUID_NULL, {});
        if (action != L"absent") inventory();
        if (probe) return 0;
        Package package;
        auto src = dir + L"\\" + original;
        wchar_t dest[MAX_PATH]{};
        PWSTR name = nullptr;
        CHECK(src.size() < MAX_PATH && SetupCopyOEMInf(src.c_str(), nullptr, SPOST_PATH,
            SP_COPY_NOOVERWRITE, dest, MAX_PATH, nullptr, &name));
        CHECK(name && valid_oem(name));
        auto published = inventory(name, &package);
        printf("%ls\n", published.c_str());
        return 0;
    }

    bool package_only = action == L"verify" || action == L"unstage";
    CHECK(package_only || action == L"create" || action == L"bind"
        || action == L"remove" || action == L"check");
    CHECK(argc == (package_only ? 3 : 4));
    std::wstring oem = argv[argc-1];
    CHECK(valid_oem(oem));
    Package package;
    inventory(oem, &package);
    if (!package_only) {
        auto token = parse_guid(argv[2]);
        CHECK(token == parse_guid(dir.substr(dir.find_last_of(L'\\') + 1)));
        device(action, token, oem);
    } else if (action == L"unstage") {
        device(L"absent", GUID_NULL, oem);
        CHECK(SetupUninstallOEMInf(oem.c_str(), 0, nullptr));
        inventory();
    }
    return 0;
} catch (const Reboot&) {
    fputs("Restart required. Keep the maintenance journal and verify after restart.\n", stderr);
    return 2;
} catch (const std::exception& e) {
    fprintf(stderr, "Device maintenance stopped: %s\n", e.what());
    return 1;
}
