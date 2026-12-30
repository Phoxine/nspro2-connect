// Disposable offline VM probe. Run from D:\ROOT.EXE under the lab harness only.
#define UNICODE
#define _UNICODE
#include <windows.h>
#include <setupapi.h>
#include <newdev.h>
#include <cfgmgr32.h>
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

static_assert(sizeof(void*) == 8);
constexpr wchar_t hardware[] = L"Root\\WinUHid\0";
constexpr DEVPROPKEY owner = {{0xab3dec91,0xb259,0x47b0,{0x88,0xcc,0xca,0x39,0x72,0xf3,0x13,0x12}},2};

#define CHECK(x) do { if (!(x)) { DWORD e = GetLastError(); \
    printf("stop line %d last_error=%08lx\n", __LINE__, e); throw std::runtime_error(#x); } } while (0)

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

static void flags(Set& s, SP_DEVINFO_DATA& d) {
    SP_DEVINSTALL_PARAMS p{};
    p.cbSize = sizeof(p);
    CHECK(SetupDiGetDeviceInstallParams(s.h, &d, &p));
    printf("restart=%d reboot=%d\n", !!(p.Flags & DI_NEEDRESTART), !!(p.Flags & DI_NEEDREBOOT));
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
    printf("created=%ls\n", id(s,d).c_str());
    // A crash before this durable marker requires snapshot rollback. Never infer ownership.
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
    printf("candidate=%ls section=%ls\n", info.InfFileName, info.SectionName);
    wchar_t dir[MAX_PATH]{};
    auto n = GetWindowsDirectory(dir, MAX_PATH);
    CHECK(n && n < MAX_PATH);
    CHECK(!_wcsicmp(info.InfFileName, (std::wstring(dir) + L"\\INF\\" + oem).c_str()));
    BOOL reboot{};
    CHECK(DiInstallDevice(nullptr, s.h, &d, &node, 0, &reboot));
    printf("install_reboot=%d\n", reboot);
    flags(s,d);
}

int wmain(int argc, wchar_t** argv) try {
    CHECK(argc == 2 || argc == 4);
    std::wstring action = argv[1];
    GUID token{};
    if (action != L"empty") {
        wchar_t exe[MAX_PATH]{};
        CHECK(argc == 4 && GetModuleFileName(nullptr, exe, MAX_PATH) == 11
            && !_wcsicmp(exe, L"D:\\ROOT.EXE") && GetDriveType(L"D:\\") == DRIVE_CDROM);
        wchar_t model[128]{};
        DWORD size = sizeof(model);
        CHECK(RegGetValue(HKEY_LOCAL_MACHINE, L"HARDWARE\\DESCRIPTION\\System\\BIOS",
            L"SystemProductName", RRF_RT_REG_SZ, nullptr, model, &size) == ERROR_SUCCESS
            && wcsstr(model, L"VirtualBox"));
        CHECK(CLSIDFromString(argv[2], &token) == S_OK && token != GUID_NULL);
        std::wstring inf = argv[3];
        CHECK(inf.size() >= 8 && inf.substr(0,3) == L"oem" &&
            inf.find_first_not_of(L"0123456789",3) == inf.size()-4 && inf.substr(inf.size()-4) == L".inf");
    }
    // Process lifetime owns this global mutex, including all early exits.
    HANDLE lock = CreateMutex(nullptr, TRUE, L"Global\\NSPro2RootLab07");
    CHECK(lock && GetLastError() != ERROR_ALREADY_EXISTS);
    // Deliberately omit DIGCF_PRESENT to include disconnected instances.
    Set s(SetupDiGetClassDevs(nullptr, L"ROOT", nullptr, DIGCF_ALLCLASSES));
    SP_DEVINFO_DATA found{};
    for (DWORD i = 0;; ++i) {
        SP_DEVINFO_DATA d{};
        d.cbSize = sizeof(d);
        if (!SetupDiEnumDeviceInfo(s.h, i, &d)) {
            CHECK(GetLastError() == ERROR_NO_MORE_ITEMS);
            break;
        }
        if (!matches(s,d)) continue;
        printf("instance=%ls\n", id(s,d).c_str());
        CHECK(!found.cbSize && d.ClassGuid == GUID_DEVCLASS_SYSTEM);
        found = d;
    }
    if (!found.cbSize) {
        if (action == L"create") create(token);
        else { CHECK(action == L"empty"); puts("empty"); }
        return 0;
    }
    auto& d = found;
    GUID actual{};
    DWORD used{};
    DEVPROPTYPE type{};
    CHECK(action != L"empty" && SetupDiGetDeviceProperty(s.h, &d, &owner, &type,
        reinterpret_cast<BYTE*>(&actual), sizeof(actual), &used, 0)
        && type == DEVPROP_TYPE_GUID && used == sizeof(actual) && actual == token);
    wchar_t inf[MAX_PATH]{};
    bool installed = !!SetupDiGetDeviceProperty(s.h, &d, &DEVPKEY_Device_DriverInfPath,
        &type, reinterpret_cast<BYTE*>(inf), sizeof(inf), &used, 0);
    if (installed) {
        CHECK(type == DEVPROP_TYPE_STRING && used >= 2 && used <= sizeof(inf)
            && used % 2 == 0 && !inf[used/2-1]);
        printf("bound=%ls\n", inf);
        CHECK(!_wcsicmp(inf, argv[3]));
    } else CHECK(GetLastError() == ERROR_NOT_FOUND);
    ULONG status{}, problem{};
    auto cr = CM_Get_DevNode_Status(&status, &problem, d.DevInst, 0);
    printf("cm=%lu status=%08lx problem=%lu\n", cr, status, problem);
    if (action == L"create") puts("owned; unchanged");
    else if (action == L"bind" && !installed) bind(s,d,argv[3]);
    else if (action == L"remove") {
        SP_REMOVEDEVICE_PARAMS p{};
        p.ClassInstallHeader.cbSize = sizeof(p.ClassInstallHeader);
        p.ClassInstallHeader.InstallFunction = DIF_REMOVE;
        p.Scope = DI_REMOVEDEVICE_GLOBAL;
        CHECK(SetupDiSetClassInstallParams(s.h, &d, &p.ClassInstallHeader, sizeof(p)));
        CHECK(SetupDiCallClassInstaller(DIF_REMOVE, s.h, &d));
        flags(s,d);
    } else {
        CHECK(action == L"check" || action == L"bind");
        CHECK(installed && cr == CR_SUCCESS && (status & DN_STARTED)
            && !(status & DN_HAS_PROBLEM) && !problem);
    }
    return 0;
} catch (const std::exception& e) {
    puts(e.what());
    return 1;
}
