// Private offline maintenance helper. The launcher validates and locks the
// administrator-only working directory and journals the GUID before invoking us.
// No certificate-store edits, arbitrary signing input, or imported private keys.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <objbase.h>
#include <shlobj.h>
#include <ncrypt.h>
#include <wincrypt.h>
#include <wintrust.h>
#include <softpub.h>
#include <filesystem>
#include <array>
#include <sddl.h>
#include <mssip.h>
#include <mscat.h>
#include <cstdio>
#include <stdexcept>
#include <string>
#include <vector>

#pragma comment(lib, "crypt32.lib")
#pragma comment(lib, "wintrust.lib")
#pragma comment(lib, "ncrypt.lib")
#pragma comment(lib, "advapi32.lib")
#pragma comment(lib, "ole32.lib")
#pragma comment(lib, "shell32.lib")

static void require(bool ok, const char *step) {
    if (!ok)
        throw std::runtime_error(step);
}

// Keep the inputs locked against replacement during template validation, catalog creation and
// WinVerifyTrust.
struct Input {
    HANDLE file;
    explicit Input(const wchar_t *path)
        : file(CreateFileW(path, GENERIC_READ, FILE_SHARE_READ, nullptr, OPEN_EXISTING,
                           FILE_FLAG_OPEN_REPARSE_POINT, nullptr)) {
        require(file != INVALID_HANDLE_VALUE, "open input");
    }
    Input(const Input &) = delete;
    ~Input() {
        CloseHandle(file);
    }

    std::vector<BYTE> read() const {
        BY_HANDLE_FILE_INFORMATION info{};
        require(GetFileInformationByHandle(file, &info) &&
                    !(info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) &&
                    info.nNumberOfLinks == 1 && !info.nFileSizeHigh && info.nFileSizeLow &&
                    info.nFileSizeLow < 1024 * 1024,
                "unexpected input type or size");
        std::vector<BYTE> bytes(info.nFileSizeLow);
        DWORD count = 0;
        require(ReadFile(file, bytes.data(), info.nFileSizeLow, &count, nullptr) &&
                    count == bytes.size(),
                "read input");
        return bytes;
    }
};

static std::string hex(const BYTE *bytes, DWORD length) {
    std::string result;
    for (DWORD i = 0; i < length; ++i) {
        char pair[3];
        sprintf_s(pair, "%02X", bytes[i]);
        result += pair;
    }
    return result;
}

static std::string sha256(const std::vector<BYTE> &bytes) {
    BYTE digest[32];
    DWORD size = sizeof(digest);
    require(CryptHashCertificate2(L"SHA256", 0, nullptr, bytes.data(),
                                  static_cast<DWORD>(bytes.size()), digest, &size) &&
                size == sizeof(digest),
            "SHA-256");
    return hex(digest, size);
}

// Wintrust owns the returned member/attribute pointers until CryptCATClose.
static void attribute(HANDLE cat, CRYPTCATMEMBER *member, std::wstring key, std::wstring value) {
    constexpr DWORD flags =
        CRYPTCAT_ATTR_AUTHENTICATED | CRYPTCAT_ATTR_NAMEASCII | CRYPTCAT_ATTR_DATAASCII;
    auto data = reinterpret_cast<BYTE *>(value.data());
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
                size >= sizeof(SIP_INDIRECT_DATA),
            "measure SIP data");
    // The buffer contains a live SIP_INDIRECT_DATA with interior pointers.
    // Pass the structure itself, never a separately DER-encoded blob.
    std::vector<BYTE> buffer(size);
    auto sip = reinterpret_cast<SIP_INDIRECT_DATA *>(buffer.data());
    require(CryptSIPCreateIndirectData(&subject, &size, sip) &&
                sip->Digest.cbData == (compatibility ? 20u : 32u) && sip->Digest.pbData,
            "create SIP data");
    auto digest = hex(sip->Digest.pbData, sip->Digest.cbData);
    std::wstring tag(digest.begin(), digest.end());
    auto member = CryptCATPutMemberInfo(cat, file.data(), tag.data(), &type, subject.dwIntVersion,
                                        size, buffer.data());
    require(member != nullptr, "add catalog member");
    attribute(cat, member, L"File", file);
    attribute(cat, member, L"OSAttr", L"2:10.0");
}

static void generate() {
    wchar_t path[] = L"native\\winuhiddriver.cat";
    auto cat = CryptCATOpen(path, CRYPTCAT_OPEN_CREATENEW, 0, CRYPTCAT_VERSION_2,
                            X509_ASN_ENCODING | PKCS_7_ASN_ENCODING);
    require(cat != INVALID_HANDLE_VALUE && cat, "open output");
    try {
        attribute(cat, nullptr, L"HWID1", L"root\\winuhid");
        attribute(cat, nullptr, L"OS", L"_v100_X64_25H2");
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

static bool verify(const std::wstring &cat, const std::wstring &file, HCATADMIN admin,
                   LONG expected) {
    GUID policy = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    WINTRUST_DATA data{};
    data.cbStruct = sizeof(data);
    data.dwUIChoice = WTD_UI_NONE;
    data.fdwRevocationChecks = WTD_REVOKE_NONE;
    data.dwProvFlags = WTD_CACHE_ONLY_URL_RETRIEVAL | WTD_REVOCATION_CHECK_NONE;
    data.dwStateAction = WTD_STATEACTION_VERIFY;
    WINTRUST_FILE_INFO fi{};
    WINTRUST_CATALOG_INFO ci{};
    wchar_t tag[65]{};
    std::array<BYTE, 32> digest{};
    HANDLE input = CreateFileW(file.c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr, OPEN_EXISTING,
                               FILE_FLAG_OPEN_REPARSE_POINT, nullptr);
    if (input == INVALID_HANDLE_VALUE)
        return false;
    if (file == cat) {
        fi.cbStruct = sizeof(fi);
        fi.pcwszFilePath = file.c_str();
        fi.hFile = input;
        data.dwUnionChoice = WTD_CHOICE_FILE;
        data.pFile = &fi;
    } else {
        DWORD n = static_cast<DWORD>(digest.size());
        if (!CryptCATAdminCalcHashFromFileHandle2(admin, input, &n, digest.data(), 0) || n != 32) {
            CloseHandle(input);
            return false;
        }
        for (size_t i = 0; i < n; ++i)
            swprintf_s(tag + i * 2, 3, L"%02X", digest[i]);
        if (!SetFilePointerEx(input, {}, nullptr, FILE_BEGIN)) {
            CloseHandle(input);
            return false;
        }
        ci.cbStruct = sizeof(ci);
        ci.pcwszCatalogFilePath = cat.c_str();
        ci.pcwszMemberTag = tag;
        ci.pcwszMemberFilePath = file.c_str();
        ci.hMemberFile = input;
        ci.pbCalculatedFileHash = digest.data();
        ci.cbCalculatedFileHash = n;
        ci.hCatAdmin = admin;
        data.dwUnionChoice = WTD_CHOICE_CATALOG;
        data.pCatalog = &ci;
    }
    const LONG status = WinVerifyTrust(static_cast<HWND>(INVALID_HANDLE_VALUE), &policy, &data);
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    const LONG close = WinVerifyTrust(static_cast<HWND>(INVALID_HANDLE_VALUE), &policy, &data);
    CloseHandle(input);
    if (status != expected || close != ERROR_SUCCESS)
        fprintf(stderr, "WinVerifyTrust %ls status=0x%08lx close=0x%08lx\n",
                std::filesystem::path(file).extension().c_str(), status, close);
    return status == expected && close == ERROR_SUCCESS;
}

constexpr DWORD encoding = X509_ASN_ENCODING | PKCS_7_ASN_ENCODING;
constexpr auto unsigned_path = L"native\\winuhiddriver.cat";

static void check_status(SECURITY_STATUS status, const char *operation) {
    if (status != ERROR_SUCCESS) {
        fprintf(stderr, "CNG error 0x%08lx\n", status);
        throw std::runtime_error(operation);
    }
}

// The version directory uses a protected, non-inheriting DACL. Apply the same
// policy to permanent outputs and propagate it to the transient unsigned CAT.
struct PrivateAccess {
    SECURITY_ATTRIBUTES attrs{sizeof(SECURITY_ATTRIBUTES), nullptr, FALSE};
    explicit PrivateAccess(bool directory) {
        auto sddl = directory ? L"O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)"
                              : L"O:BAD:P(A;;FA;;;SY)(A;;FA;;;BA)";
        require(ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    sddl, SDDL_REVISION_1, &attrs.lpSecurityDescriptor, nullptr),
                "output DACL");
    }
    PrivateAccess(const PrivateAccess &) = delete;
    ~PrivateAccess() {
        LocalFree(attrs.lpSecurityDescriptor);
    }
};

static void write_new(const wchar_t *path, const BYTE *data, DWORD size) {
    PrivateAccess access(false);
    auto file = CreateFileW(path, GENERIC_WRITE, 0, &access.attrs, CREATE_NEW,
                            FILE_ATTRIBUTE_NORMAL, nullptr);
    require(file != INVALID_HANDLE_VALUE, "create output");
    DWORD written = 0;
    bool success =
        WriteFile(file, data, size, &written, nullptr) && written == size && FlushFileBuffers(file);
    require(CloseHandle(file) && success, "write output");
}

struct Message {
    HCRYPTMSG handle = CryptMsgOpenToDecode(encoding, 0, 0, 0, nullptr, nullptr);
    explicit Message(const std::vector<BYTE> &bytes) {
        require(handle, "open catalog message");
        if (!CryptMsgUpdate(handle, bytes.data(), static_cast<DWORD>(bytes.size()), TRUE)) {
            CryptMsgClose(handle);
            throw std::runtime_error("decode catalog message");
        }
    }
    Message(const Message &) = delete;
    ~Message() {
        CryptMsgClose(handle);
    }

    std::vector<BYTE> parameter(DWORD id) const {
        DWORD size = 0;
        require(CryptMsgGetParam(handle, id, 0, nullptr, &size) && size && size < 1024 * 1024,
                "catalog parameter size");
        std::vector<BYTE> data(size);
        require(CryptMsgGetParam(handle, id, 0, data.data(), &size), "catalog parameter");
        data.resize(size);
        return data;
    }

    void verify_signer(PCCERT_CONTEXT cert) const {
        for (DWORD id : {CMSG_SIGNER_COUNT_PARAM, CMSG_CERT_COUNT_PARAM}) {
            DWORD count = 0, size = sizeof(count);
            require(CryptMsgGetParam(handle, id, 0, &count, &size) && count == 1,
                    "expect one signer and certificate");
        }
        auto embedded = parameter(CMSG_CERT_PARAM);
        require(embedded.size() == cert->cbCertEncoded &&
                    !memcmp(embedded.data(), cert->pbCertEncoded, embedded.size()) &&
                    CryptMsgControl(handle, 0, CMSG_CTRL_VERIFY_SIGNATURE, cert->pCertInfo),
                "catalog signer mismatch");
    }
};

// Both handles belong to this process. NCryptDeleteKey consumes the key
// handle on success. Never delete a pre-existing key during failure cleanup.
struct Identity {
    NCRYPT_PROV_HANDLE provider{};
    NCRYPT_KEY_HANDLE key{};
    PCCERT_CONTEXT cert{};
    std::wstring name;
    std::vector<BYTE> subject;

    explicit Identity(const wchar_t *argument) {
        GUID id{};
        wchar_t text[39]{};
        require(wcslen(argument) == 38 && argument[0] == L'{' &&
                    CLSIDFromString(argument, &id) == S_OK && id != GUID_NULL &&
                    StringFromGUID2(id, text, 39) == 39 && !_wcsicmp(text, argument),
                "invalid generation GUID");
        name = std::wstring(L"NSPro2Connect-") + text;
        std::wstring cn = L"CN=" + name;
        subject.resize(256);
        DWORD size = static_cast<DWORD>(subject.size());
        require(CertStrToNameW(X509_ASN_ENCODING, cn.c_str(), CERT_X500_NAME_STR, nullptr,
                               subject.data(), &size, nullptr),
                "certificate name");
        subject.resize(size);
        check_status(NCryptOpenStorageProvider(&provider, MS_KEY_STORAGE_PROVIDER, 0),
                     "open key provider");
    }
    Identity(const Identity &) = delete;
    ~Identity() {
        if (cert)
            CertFreeCertificateContext(cert);
        if (key)
            NCryptFreeObject(key);
        if (provider)
            NCryptFreeObject(provider);
    }

    void erase() {
        check_status(NCryptDeleteKey(key, NCRYPT_SILENT_FLAG), "delete machine key");
        key = 0;
    }

    void match() const {
        DWORD policy = 1, count = 0;
        check_status(NCryptGetProperty(key, NCRYPT_EXPORT_POLICY_PROPERTY,
                                       reinterpret_cast<BYTE *>(&policy), sizeof(policy), &count,
                                       0),
                     "key export policy");
        require(count == sizeof(policy) && policy == 0, "unexpected key export policy");
        DWORD size = 0;
        require(CryptExportPublicKeyInfo(key, CERT_NCRYPT_KEY_SPEC, X509_ASN_ENCODING, nullptr,
                                         &size) &&
                    size >= sizeof(CERT_PUBLIC_KEY_INFO),
                "measure public key");
        std::vector<BYTE> bytes(size);
        // The exported structure points inside bytes for this synchronous comparison.
        auto pub = reinterpret_cast<PCERT_PUBLIC_KEY_INFO>(bytes.data());
        require(
            CryptExportPublicKeyInfo(key, CERT_NCRYPT_KEY_SPEC, X509_ASN_ENCODING, pub, &size) &&
                CertComparePublicKeyInfo(X509_ASN_ENCODING, pub,
                                         &cert->pCertInfo->SubjectPublicKeyInfo),
            "machine key mismatch");
    }

    bool load(bool allow_missing) {
        auto bytes = Input(L"signer.cer").read();
        cert = CertCreateCertificateContext(X509_ASN_ENCODING, bytes.data(),
                                            static_cast<DWORD>(bytes.size()));
        require(cert && cert->cbCertEncoded == bytes.size() &&
                    cert->pCertInfo->Subject.cbData == subject.size() &&
                    !memcmp(cert->pCertInfo->Subject.pbData, subject.data(), subject.size()) &&
                    CryptVerifyCertificateSignatureEx(
                        0, X509_ASN_ENCODING, CRYPT_VERIFY_CERT_SIGN_SUBJECT_CERT,
                        const_cast<CERT_CONTEXT *>(cert), CRYPT_VERIFY_CERT_SIGN_ISSUER_CERT,
                        const_cast<CERT_CONTEXT *>(cert), 0, nullptr),
                "signer identity");
        auto status = NCryptOpenKey(provider, &key, name.c_str(), 0,
                                    NCRYPT_MACHINE_KEY_FLAG | NCRYPT_SILENT_FLAG);
        if (allow_missing && status == NTE_BAD_KEYSET)
            return false;
        check_status(status, "open machine key");
        match();
        return true;
    }

    void create() {
        check_status(NCryptCreatePersistedKey(provider, &key, NCRYPT_RSA_ALGORITHM, name.c_str(), 0,
                                              NCRYPT_MACHINE_KEY_FLAG),
                     "create unique machine key");
        DWORD bits = 2048, usage = NCRYPT_ALLOW_SIGNING_FLAG;
        check_status(NCryptSetProperty(key, NCRYPT_LENGTH_PROPERTY, reinterpret_cast<BYTE *>(&bits),
                                       sizeof(bits), 0),
                     "key length");
        check_status(NCryptSetProperty(key, NCRYPT_KEY_USAGE_PROPERTY,
                                       reinterpret_cast<BYTE *>(&usage), sizeof(usage), 0),
                     "key usage");
        check_status(NCryptFinalizeKey(key, 0), "finalize machine key");
        try {
            PSECURITY_DESCRIPTOR acl = nullptr;
            DWORD size = 0;
            require(ConvertStringSecurityDescriptorToSecurityDescriptorW(
                        L"O:BAD:P(A;;GA;;;SY)(A;;GA;;;BA)", SDDL_REVISION_1, &acl, &size),
                    "machine key permissions");
            auto status =
                NCryptSetProperty(key, NCRYPT_SECURITY_DESCR_PROPERTY, static_cast<BYTE *>(acl),
                                  size, OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION);
            LocalFree(acl);
            check_status(status, "restrict machine key to SYSTEM and administrators");
            issue();
            match();
            write_new(L"signer.cer", cert->pbCertEncoded, cert->cbCertEncoded);
        } catch (...) {
            // Nothing has been signed or trusted. Once signer.cer is complete,
            // retain the key for explicit, authenticated recovery or deletion.
            erase();
            throw;
        }
    }

    void issue() {
        CERT_NAME_BLOB dn{static_cast<DWORD>(subject.size()), subject.data()};
        char algorithm[] = szOID_RSA_SHA256RSA;
        CRYPT_ALGORITHM_IDENTIFIER sha{algorithm, {}};
        SYSTEMTIME start{}, end{};
        GetSystemTime(&start);
        end = start;
        ++end.wYear;
        if (end.wMonth == 2 && end.wDay == 29)
            --end.wDay;
        char code_signing[] = szOID_PKIX_KP_CODE_SIGNING;
        char *usage = code_signing;
        CERT_ENHKEY_USAGE eku{1, &usage};
        BYTE buf[128];
        DWORD size = sizeof(buf);
        require(CryptEncodeObject(X509_ASN_ENCODING, X509_ENHANCED_KEY_USAGE, &eku, buf, &size),
                "encode code-signing usage");
        char type[] = szOID_ENHANCED_KEY_USAGE;
        CERT_EXTENSION extension{type, FALSE, {size, buf}};
        CERT_EXTENSIONS extensions{1, &extension};
        cert = CertCreateSelfSignCertificate(key, &dn, CERT_CREATE_SELFSIGN_NO_KEY_INFO, nullptr,
                                             &sha, &start, &end, &extensions);
        require(cert, "issue local code-signing certificate");
    }
};

// Treat dangling reparse points as occupied paths. An unreadable path is
// never evidence of absence, especially when resuming a journaled operation.
static bool present(const wchar_t *path) {
    DWORD attributes = GetFileAttributesW(path);
    if (attributes == INVALID_FILE_ATTRIBUTES) {
        require(GetLastError() == ERROR_FILE_NOT_FOUND, "inspect signing output");
        return false;
    }
    require(!(attributes & FILE_ATTRIBUTE_REPARSE_POINT), "unexpected signing reparse point");
    return true;
}

static void sign_catalog(Identity &identity, bool resume) {
    require(!present(L"WinUHidDriver.cat"), "catalog already exists");
    if (present(L"signer.cer")) {
        require(resume, "signer already exists");
        identity.load(false);
        require(CertVerifyTimeValidity(nullptr, identity.cert->pCertInfo) == 0,
                "interrupted signer is outside its validity period");
    }
    // There is no durable digest for an interrupted unsigned catalog. Only
    // remove an empty directory. Preserve any unknown bytes for inspection.
    if (resume && present(L"native"))
        require(RemoveDirectoryW(L"native"), "inspect interrupted catalog directory");
    // CryptCATOpen may overwrite its output. Never reuse a pre-existing directory.
    PrivateAccess access(true);
    require(CreateDirectoryW(L"native", &access.attrs), "fresh catalog directory");
    std::vector<BYTE> content;
    try {
        generate();
        Message source(Input(unsigned_path).read());
        content = source.parameter(CMSG_CONTENT_PARAM);
    } catch (...) {
        DeleteFileW(unsigned_path);
        RemoveDirectoryW(L"native");
        throw;
    }
    require(DeleteFileW(unsigned_path) && RemoveDirectoryW(L"native"), "remove unsigned catalog");
    // No overwrite flag is ever passed to NCryptCreatePersistedKey. If the
    // process died between key creation and signer.cer, stop for recovery.
    if (!identity.cert)
        identity.create();
    char oid[] = szOID_NIST_sha256;
    CMSG_SIGNER_ENCODE_INFO signer{};
    signer.cbSize = sizeof(signer);
    signer.pCertInfo = identity.cert->pCertInfo;
    signer.hNCryptKey = identity.key;
    signer.dwKeySpec = CERT_NCRYPT_KEY_SPEC;
    signer.HashAlgorithm.pszObjId = oid;
    CERT_BLOB embedded{identity.cert->cbCertEncoded, identity.cert->pbCertEncoded};
    CMSG_SIGNED_ENCODE_INFO info{};
    info.cbSize = sizeof(info);
    info.cSigners = 1;
    info.rgSigners = &signer;
    info.cCertEncoded = 1;
    info.rgCertEncoded = &embedded;
    std::vector<BYTE> result(16384);
    DWORD size = static_cast<DWORD>(result.size());
    require(CryptMsgSignCTL(encoding, content.data(), static_cast<DWORD>(content.size()), &info, 0,
                            result.data(), &size),
            "sign catalog");
    result.resize(size);
    Message signed_message(result);
    signed_message.verify_signer(identity.cert);
    require(signed_message.parameter(CMSG_CONTENT_PARAM) == content, "signed payload mismatch");
    write_new(L"WinUHidDriver.cat", result.data(), size);
}

static void validate_inputs(const Input &inf, const Input &dll) {
    wchar_t computer[MAX_COMPUTERNAME_LENGTH + 1]{};
    DWORD chars = MAX_COMPUTERNAME_LENGTH + 1;
    require(GetComputerNameW(computer, &chars), "computer name");
    std::wstring account = std::wstring(computer) + L"\\NSPro2ConnectUsers";
    BYTE sid[SECURITY_MAX_SID_SIZE];
    DWORD size = sizeof(sid);
    wchar_t domain[256]{};
    chars = 256;
    SID_NAME_USE kind{};
    require(LookupAccountNameW(nullptr, account.c_str(), sid, &size, domain, &chars, &kind) &&
                kind == SidTypeAlias && !_wcsicmp(domain, computer),
            "local group");
    LPWSTR text = nullptr;
    require(ConvertSidToStringSidW(sid, &text), "group SID");
    std::wstring actual = text;
    LocalFree(text);
    auto data = inf.read();
    require(data.size() % 2 == 0, "INF encoding");
    std::wstring content(data.size() / 2, 0);
    memcpy(content.data(), data.data(), data.size());
    auto pos = content.find(actual);
    require(pos != std::wstring::npos, "wrong group SID");
    content.replace(pos, actual.size(), L"S-1-5-21-407260007-407260008-407260009-1707");
    data.resize(content.size() * 2);
    memcpy(data.data(), content.data(), data.size());
    require(sha256(data) == "0DEFEA2331AEC5BAFEF09DF35D3E661F2712978DA74390B5264E8D9FD2FCFD2E",
            "INF template");
    require(sha256(dll.read()) ==
                "5EBB45F79DE85BAE098323BC3F0725A50D902A2A56077F81010DFA45DA092EAB",
            "driver DLL");
}

int wmain(int argc, wchar_t **argv) try {
    require(argc == 3 && IsUserAnAdmin() && SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32),
            "requires elevated maintenance process and generation GUID");
    std::wstring mode = argv[1];
    Identity identity(argv[2]);
    if (mode == L"delete-key") {
        if (identity.load(true))
            identity.erase();
        return 0;
    }
    Input inf(L"WinUHidDriver.inf"), dll(L"WinUHidDriver.dll");
    validate_inputs(inf, dll);
    if (mode == L"make" || mode == L"resume") {
        sign_catalog(identity, mode == L"resume");
        return 0;
    }
    require(mode == L"before" || mode == L"after", "unknown signing operation");
    identity.load(false);
    Input catalog(L"WinUHidDriver.cat");
    Message(catalog.read()).verify_signer(identity.cert);
    auto path = std::filesystem::current_path();
    auto cat = (path / L"WinUHidDriver.cat").wstring();
    HCATADMIN admin = nullptr;
    require(CryptCATAdminAcquireContext2(&admin, nullptr, L"SHA256", nullptr, 0),
            "catalog context");
    LONG expected = mode == L"before" ? CERT_E_UNTRUSTEDROOT : ERROR_SUCCESS;
    bool pass = verify(cat, cat, admin, expected);
    for (auto name : {L"WinUHidDriver.inf", L"WinUHidDriver.dll"}) {
        pass &= verify(cat, path / name, admin, expected);
    }
    require(CryptCATAdminReleaseContext(admin, 0) && pass, "offline catalog trust or membership");
    return 0;
} catch (const std::exception &e) {
    fprintf(stderr, "WinUHid signing: %s\n", e.what());
    return 1;
}
