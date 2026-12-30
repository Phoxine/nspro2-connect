// Offline research only. Run in a private copy of the synthetic 06 fixture.
// Never sign or install this output. No device, trust or catalog DB operations.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <wincrypt.h>
#include <mssip.h>
#include <mscat.h>
#include <wintrust.h>
#include <algorithm>
#include <cstdio>
#include <stdexcept>
#include <string>
#include <vector>

static void require(bool ok, const char* step) {
    if (!ok) throw std::runtime_error(step);
}

// Keep the inputs locked against replacement throughout the experiment.
struct Input {
    HANDLE file;
    explicit Input(const wchar_t* path) : file(CreateFileW(path, GENERIC_READ,
        FILE_SHARE_READ, nullptr, OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT, nullptr)) {
        require(file != INVALID_HANDLE_VALUE, "open fixture");
    }
    Input(const Input&) = delete;
    ~Input() { CloseHandle(file); }

    std::vector<BYTE> read() const {
        BY_HANDLE_FILE_INFORMATION info{};
        require(GetFileInformationByHandle(file, &info) &&
            !(info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) &&
            !info.nFileSizeHigh && info.nFileSizeLow && info.nFileSizeLow < 1024 * 1024,
            "unexpected fixture type or size");
        std::vector<BYTE> bytes(info.nFileSizeLow);
        DWORD count = 0;
        require(ReadFile(file, bytes.data(), info.nFileSizeLow, &count, nullptr) &&
            count == bytes.size(), "read fixture");
        return bytes;
    }
};

static std::string hex(const BYTE* bytes, DWORD length) {
    std::string result;
    for (DWORD i = 0; i < length; ++i) {
        char pair[3];
        sprintf_s(pair, "%02X", bytes[i]);
        result += pair;
    }
    return result;
}

static std::string sha256(const std::vector<BYTE>& bytes) {
    BYTE digest[32];
    DWORD size = sizeof(digest);
    require(CryptHashCertificate2(L"SHA256", 0, nullptr, bytes.data(),
        static_cast<DWORD>(bytes.size()), digest, &size) && size == sizeof(digest),
        "SHA-256");
    return hex(digest, size);
}

// Wintrust owns the returned member/attribute pointers until CryptCATClose.
static void attribute(HANDLE cat, CRYPTCATMEMBER* member, std::wstring key, std::wstring value) {
    constexpr DWORD flags = CRYPTCAT_ATTR_AUTHENTICATED | CRYPTCAT_ATTR_NAMEASCII |
        CRYPTCAT_ATTR_DATAASCII;
    auto data = reinterpret_cast<BYTE*>(value.data());
    auto size = static_cast<DWORD>((value.size() + 1) * sizeof(wchar_t));
    auto attr = member ? CryptCATPutAttrInfo(cat, member, key.data(), flags, size, data)
                       : CryptCATPutCatAttrInfo(cat, key.data(), flags, size, data);
    require(attr != nullptr, "catalog attribute");
}

static void add_file(HANDLE cat, std::wstring file, bool compatibility) {
    GUID type{};
    require(CryptSIPRetrieveSubjectGuidForCatalogFile(file.c_str(), nullptr, &type),
        "catalog subject");
    SIP_SUBJECTINFO subject{};
    subject.cbSize = sizeof(subject);
    subject.pgSubjectType = &type;
    subject.hFile = INVALID_HANDLE_VALUE;
    subject.pwsFileName = file.c_str();
    subject.dwEncodingType = X509_ASN_ENCODING | PKCS_7_ASN_ENCODING;
    subject.dwFlags = SPC_INC_PE_RESOURCES_FLAG | SPC_INC_PE_IMPORT_ADDR_TABLE_FLAG;
    // Version 2 compatibility tags mirror Inf2Cat. Only SHA-256 pins the inputs.
    char primary[] = szOID_NIST_sha256, legacy[] = szOID_OIWSEC_sha1;
    subject.DigestAlgorithm.pszObjId = compatibility ? legacy : primary;
    DWORD size = 0;
    require(CryptSIPCreateIndirectData(&subject, &size, nullptr) &&
        size >= sizeof(SIP_INDIRECT_DATA), "measure SIP data");
    // The buffer contains a live SIP_INDIRECT_DATA with interior pointers.
    // Pass the structure itself, never a separately DER-encoded blob.
    std::vector<BYTE> buffer(size);
    auto sip = reinterpret_cast<SIP_INDIRECT_DATA*>(buffer.data());
    require(CryptSIPCreateIndirectData(&subject, &size, sip) &&
        sip->Digest.cbData == (compatibility ? 20u : 32u) && sip->Digest.pbData,
        "create SIP data");
    auto digest = hex(sip->Digest.pbData, sip->Digest.cbData);
    std::wstring tag(digest.begin(), digest.end());
    auto member = CryptCATPutMemberInfo(cat, file.data(), tag.data(), &type,
        subject.dwIntVersion, size, buffer.data());
    require(member != nullptr, "add catalog member");
    attribute(cat, member, L"File", file);
    attribute(cat, member, L"OSAttr", L"2:10.0");
}

static void generate(const wchar_t* platform) {
    // OPEN_CREATENEW can overwrite. Only use a newly created private directory.
    require(CreateDirectoryW(L"native", nullptr), "need a fresh fixture directory");
    wchar_t path[] = L"native\\winuhiddriver.cat";
    auto cat = CryptCATOpen(path, CRYPTCAT_OPEN_CREATENEW, 0, CRYPTCAT_VERSION_2,
        X509_ASN_ENCODING | PKCS_7_ASN_ENCODING);
    require(cat != INVALID_HANDLE_VALUE && cat, "open output");
    try {
        attribute(cat, nullptr, L"HWID1", L"root\\winuhid");
        attribute(cat, nullptr, L"OS", platform);
        for (bool compatibility : {false, true}) {
            add_file(cat, L"winuhiddriver.inf", compatibility);
            add_file(cat, L"winuhiddriver.dll", compatibility);
        }
        require(CryptCATPersistStore(cat), "write unsigned catalog");
    } catch (...) {
        CryptCATClose(cat);
        throw;
    }
    require(CryptCATClose(cat), "close catalog");
}

int main() try {
    Input inf(L"WinUHidDriver.inf"), dll(L"WinUHidDriver.dll"), reference(L"winuhiddriver.cat");
    const auto inf_pin = sha256(inf.read());
    require(sha256(dll.read()) == "5EBB45F79DE85BAE098323BC3F0725A50D902A2A56077F81010DFA45DA092EAB",
        "expected reviewed DLL");
    auto baseline = reference.read();
    const auto pin = sha256(baseline);
    // Only allow reviewed synthetic pairs, even when several cases share an INF.
    struct Fixture {
        const char* inf;
        const char* cat;
        const wchar_t* platform = L"_v100_X64_25H2";
    };
    static constexpr Fixture fixtures[] = {
        {"A3060A68579C5B607B2A2B34774509D51FD953C2FF44CFEC5ABF980EC811F681",
         "7A07968542798E96487E3C6A6E02892DF423FFF61D9DC72F3A58CFFC7E64F4B6", L"_v100_X64_24H2"},
        {"A3060A68579C5B607B2A2B34774509D51FD953C2FF44CFEC5ABF980EC811F681",
         "FB4F6C0E46702CC48B911ACE1EC32E0C647C3767FED68B0EEC2FCC4C3E1BED40",
         L"_v100_X64_24H2,_v100_X64_25H2"},
        {"A3060A68579C5B607B2A2B34774509D51FD953C2FF44CFEC5ABF980EC811F681",
         "0E586279CF51F2F340D22784EE0E9B4EB56E8BF876678A3011498904A7B7CCAC"}, // 06 reference
        {"E4D172ADE65E2575DEA2FF6E4ECA2AF3D044EE83CA368970BE94B6701DACAB88",
         "F2A497BEB18B76E740CB8B65C6E6E3ACD779292552E1E76C9FECD8123D9EA406"}, // comment
        {"A3060A68579C5B607B2A2B34774509D51FD953C2FF44CFEC5ABF980EC811F681",
         "82914AFCD4F140566D31F1280DD5809F02B5DBB3F3F967640DA310330C0D0300"}, // 06 reference
        {"715503563012442E52CF4E6742A9B0B3072D3848A5C3F0166A9BE5A3A812C835",
         "586C10512FBE909CDE9975ACD5A3A1FE0CF34D1F81861275C2CCA932F7ECB814"}, // long
        {"B28A83698962D31551AFF77C4131B81EB8615732CFD028D6D4D470F3E3760C54",
         "E611999099BA10E09EE3F44B2E50E4ABC3190CF68C3DFD4094B2FA81A129240D"}, // short
        {"A3060A68579C5B607B2A2B34774509D51FD953C2FF44CFEC5ABF980EC811F681",
         "DEC8156172B41CEC9A098B481EDA0F7BE14B7352706B64E044B6BBE11A3C660B"}, // standard
        {"970E03DFAB3ABDE02D087DA32E9FD2DDE3D685B8FEB7F6E243668B000BFC7590",
         "02F93B1B356090A6990AF62A93E70BBBF660549E0DF4EF171D201ED45CE023AF"}, // variant
    };
    const wchar_t* platform = nullptr;
    for (const auto& fixture : fixtures) {
        if (inf_pin == fixture.inf && pin == fixture.cat) platform = fixture.platform;
    }
    require(platform != nullptr, "expected synthetic INF and matching unsigned Inf2Cat reference");
    generate(platform);
    auto result = Input(L"native\\winuhiddriver.cat").read();
    // Exact layout of these pinned fixtures only. Compare even the DER
    // tags and lengths, excluding just the list ID and UTC time digits.
    require((baseline.size() == 1147 || baseline.size() == 1178) &&
        result.size() == baseline.size(), "catalog size");
    for (size_t i = 0; i < baseline.size(); ++i) {
        if (i >= 67 && i < 83) continue;
        if (i >= 85 && i < 97) {
            require(result[i] >= '0' && result[i] <= '9', "invalid UTCTime digit");
            continue;
        }
        require(result[i] == baseline[i], "catalog differs from Inf2Cat");
    }
    puts("Unsigned CAT matches Inf2Cat except for list ID and UTC time.");
    return 0;
} catch (const std::exception& error) {
    fprintf(stderr, "Failed: %s\n", error.what());
    return 1;
}
