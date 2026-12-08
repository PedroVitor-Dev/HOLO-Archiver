#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <appmodel.h>
#include <shobjidl.h>
#include <shlwapi.h>
#include <wrl.h>

#include <atomic>
#include <string>

using Microsoft::WRL::ComPtr;
using Microsoft::WRL::Make;
using Microsoft::WRL::RuntimeClass;
using Microsoft::WRL::RuntimeClassFlags;
using Microsoft::WRL::ClassicCom;

namespace {
const CLSID OptionsId = {0x8d46c06b, 0xbc34, 0x477a, {0x9f, 0x06, 0x1f, 0xf7, 0xfe, 0xd7, 0x06, 0x3e}};
const CLSID QuickId = {0x7bef9517, 0x8bd2, 0x4b8c, {0xab, 0xe4, 0xa5, 0xd7, 0x3f, 0x10, 0x9a, 0x7b}};
const CLSID SnapshotDropId = {0xa98a9fbc, 0x91e6, 0x4cbd, {0xa8, 0x5b, 0x9a, 0xbe, 0x8d, 0x53, 0x97, 0x16}};
HMODULE module;
std::atomic_long resident{0};

struct Lifetime {
    Lifetime() { ++resident; }
    ~Lifetime() { --resident; }
};

struct ShellPath {
    PWSTR value = nullptr;
    ~ShellPath() { CoTaskMemFree(value); }
    ShellPath() = default;
    ShellPath(const ShellPath&) = delete;
    ShellPath& operator=(const ShellPath&) = delete;
};

std::wstring StudioPath(bool classic = false)
{
    std::wstring path(32768, L'\0');
    UINT32 length = static_cast<UINT32>(path.size());
    using PackagePath = decltype(&GetCurrentPackagePath2);
    // The classic drop handler also loads in Windows builds without the newer API.
#pragma warning(suppress: 4191)
    auto packagePath = reinterpret_cast<PackagePath>(GetProcAddress(GetModuleHandleW(L"kernelbase.dll"), "GetCurrentPackagePath2"));
    if (!classic && packagePath && packagePath(PackagePathType_EffectiveExternal, &length, path.data()) == ERROR_SUCCESS) {
        path.resize(length - 1);
    } else {
        DWORD count = GetModuleFileNameW(module, path.data(), static_cast<DWORD>(path.size()));
        if (!count || count == path.size())
            return {};
        path.resize(count);
        path.resize(path.find_last_of(L'\\'));
    }
    return path + L"\\HoloStudio.exe";
}

// Quote a filesystem path for the Windows command line parser. Quotes cannot
// occur inside a filesystem path. Double trailing backslashes before the quote.
void AppendPath(std::wstring& command, const std::wstring& path)
{
    command += L" \"";
    command += path;
    for (size_t end = path.size(); end && path[end - 1] == L'\\'; --end)
        command += L'\\';
    command += L'"';
}

HRESULT StartStudio(const std::wstring& studio, std::wstring& command)
{
    STARTUPINFOW startup{};
    startup.cb = sizeof(startup);
    PROCESS_INFORMATION process{};
    if (!CreateProcessW(studio.c_str(), command.data(), nullptr, nullptr, FALSE, 0,
                        nullptr, nullptr, &startup, &process))
        return HRESULT_FROM_WIN32(GetLastError());
    CloseHandle(process.hThread);
    CloseHandle(process.hProcess);
    return S_OK;
}

// HOLO Studio writes the labels in the language chosen in HOLO; the Portuguese source text is the fallback.
std::wstring Label(const wchar_t* name, const wchar_t* fallback)
{
    wchar_t buffer[256] = {};
    DWORD size = sizeof(buffer);
    if (SHRegGetValueW(HKEY_CURRENT_USER, L"Software\\HOLO\\Explorer", name, SRRF_RT_REG_SZ, nullptr, buffer, &size)
            == ERROR_SUCCESS && buffer[0])
        return buffer;
    return fallback;
}

std::wstring QuickTitle(IShellItemArray* items)
{
    const std::wstring fallback = Label(L"Quick", L"Adicionar para .holo");
    DWORD count = 0;
    ComPtr<IShellItem> first;
    if (!items || FAILED(items->GetCount(&count)) || !count || FAILED(items->GetItemAt(0, &first)))
        return fallback;
    ShellPath path;
    if (FAILED(first->GetDisplayName(SIGDN_FILESYSPATH, &path.value)))
        return fallback;
    std::wstring name = path.value;
    size_t slash = name.find_last_of(L'\\');
    if (slash == std::wstring::npos)
        return fallback;
    if (count == 1) {
        name.erase(0, slash + 1);
        SFGAOF attributes = 0;
        if (SUCCEEDED(first->GetAttributes(SFGAO_FOLDER, &attributes)) && !(attributes & SFGAO_FOLDER)) {
            size_t dot = name.find_last_of(L'.');
            if (dot && dot != std::wstring::npos)
                name.resize(dot);
        }
    } else {
        name.resize(slash);
        slash = name.find_last_of(L'\\');
        name = slash == std::wstring::npos ? Label(L"Files", L"Arquivos") : name.substr(slash + 1);
    }
    if (name.empty())
        return fallback;
    // Escape the accelerator character so the displayed name matches the file.
    for (size_t index = 0; (index = name.find(L'&', index)) != std::wstring::npos; index += 2)
        name.insert(index, 1, L'&');
    std::wstring title = Label(L"QuickNamed", L"Adicionar para \"%s.holo\"");
    size_t field = title.find(L"%s");
    if (field == std::wstring::npos)
        return fallback;
    return title.replace(field, 2, name);
}

class Command final : public RuntimeClass<RuntimeClassFlags<ClassicCom>, IExplorerCommand>, private Lifetime {
public:
    explicit Command(bool quick) : quick_(quick) {}

    IFACEMETHODIMP GetTitle(IShellItemArray* items, PWSTR* title) noexcept override
    {
        try {
            return quick_ ? SHStrDupW(QuickTitle(items).c_str(), title)
                          : SHStrDupW(Label(L"Options", L"Adicionar para o arquivo\u2026").c_str(), title);
        } catch (...) { return E_OUTOFMEMORY; }
    }

    IFACEMETHODIMP GetIcon(IShellItemArray*, PWSTR* icon) noexcept override
    {
        try {
            auto path = StudioPath();
            return path.empty() ? E_FAIL : SHStrDupW((L"\"" + path + L"\",0").c_str(), icon);
        } catch (...) { return E_OUTOFMEMORY; }
    }

    IFACEMETHODIMP GetToolTip(IShellItemArray*, PWSTR* tooltip) noexcept override
    {
        *tooltip = nullptr;
        return E_NOTIMPL;
    }

    IFACEMETHODIMP GetCanonicalName(GUID* name) noexcept override
    {
        *name = quick_ ? QuickId : OptionsId;
        return S_OK;
    }

    IFACEMETHODIMP GetState(IShellItemArray* items, BOOL, EXPCMDSTATE* state) noexcept override
    {
        SFGAOF attributes = 0;
        *state = ECS_HIDDEN;
        if (items && SUCCEEDED(items->GetAttributes(SIATTRIBFLAGS_AND, SFGAO_FILESYSTEM, &attributes))
            && (attributes & SFGAO_FILESYSTEM))
            *state = ECS_ENABLED;
        return S_OK;
    }

    IFACEMETHODIMP Invoke(IShellItemArray* items, IBindCtx*) noexcept override
    {
        try {
            DWORD count = 0;
            if (!items || FAILED(items->GetCount(&count)) || !count)
                return E_INVALIDARG;
            auto studio = StudioPath();
            if (studio.empty())
                return E_FAIL;
            std::wstring command;
            AppendPath(command, studio);
            command.erase(0, 1);
            command += quick_ ? L" --explorer-pack --selection" : L" --explorer-pack-options --selection";
            for (DWORD index = 0; index < count; ++index) {
                ComPtr<IShellItem> item;
                HRESULT result = items->GetItemAt(index, &item);
                if (FAILED(result))
                    return result;
                ShellPath path;
                result = item->GetDisplayName(SIGDN_FILESYSPATH, &path.value);
                if (FAILED(result))
                    return result;
                AppendPath(command, path.value);
                if (command.size() >= 32767)
                    return HRESULT_FROM_WIN32(ERROR_FILENAME_EXCED_RANGE);
            }
            return StartStudio(studio, command);
        } catch (...) { return E_OUTOFMEMORY; }
    }

    IFACEMETHODIMP GetFlags(EXPCMDFLAGS* flags) noexcept override
    {
        *flags = ECF_DEFAULT;
        return S_OK;
    }

    IFACEMETHODIMP EnumSubCommands(IEnumExplorerCommand** commands) noexcept override
    {
        *commands = nullptr;
        return E_NOTIMPL;
    }

private:
    const bool quick_;
};

class SnapshotDrop final : public RuntimeClass<RuntimeClassFlags<ClassicCom>, IPersistFile, IDropTarget>,
                           private Lifetime {
public:
    IFACEMETHODIMP GetClassID(CLSID* id) noexcept override
    {
        *id = SnapshotDropId;
        return S_OK;
    }

    IFACEMETHODIMP IsDirty() noexcept override { return S_FALSE; }

    IFACEMETHODIMP Load(LPCOLESTR filename, DWORD) noexcept override
    {
        try {
            archive_.clear();
            if (!filename || PathIsRelativeW(filename) || _wcsicmp(PathFindExtensionW(filename), L".holo"))
                return E_INVALIDARG;
            archive_ = filename;
            return S_OK;
        } catch (...) { return E_OUTOFMEMORY; }
    }

    IFACEMETHODIMP Save(LPCOLESTR, BOOL) noexcept override { return E_NOTIMPL; }
    IFACEMETHODIMP SaveCompleted(LPCOLESTR) noexcept override { return E_NOTIMPL; }

    IFACEMETHODIMP GetCurFile(LPOLESTR* filename) noexcept override
    {
        return SHStrDupW(archive_.c_str(), filename);
    }

    IFACEMETHODIMP DragEnter(IDataObject* data, DWORD, POINTL, DWORD* effect) noexcept override
    {
        ComPtr<IShellItem> item;
        eligible_ = !archive_.empty() && FirstFolder(data, item);
        return DragOver(0, {}, effect);
    }

    IFACEMETHODIMP DragOver(DWORD, POINTL, DWORD* effect) noexcept override
    {
        *effect = eligible_ ? (*effect & DROPEFFECT_COPY) : DROPEFFECT_NONE;
        return S_OK;
    }

    IFACEMETHODIMP DragLeave() noexcept override
    {
        eligible_ = false;
        return S_OK;
    }

    IFACEMETHODIMP Drop(IDataObject* data, DWORD, POINTL, DWORD* effect) noexcept override
    {
        const auto allowed = *effect;
        *effect = DROPEFFECT_NONE;
        eligible_ = false;
        try {
            ComPtr<IShellItem> item;
            if (!(allowed & DROPEFFECT_COPY) || archive_.empty() || !FirstFolder(data, item))
                return S_OK;
            ShellPath folder;
            HRESULT result = item->GetDisplayName(SIGDN_FILESYSPATH, &folder.value);
            if (FAILED(result))
                return result;
            auto studio = StudioPath(true);
            if (studio.empty())
                return E_FAIL;
            std::wstring command;
            AppendPath(command, studio);
            command.erase(0, 1);
            command += L" --snapshot-drop";
            AppendPath(command, archive_);
            AppendPath(command, folder.value);
            if (command.size() >= 32767)
                return HRESULT_FROM_WIN32(ERROR_FILENAME_EXCED_RANGE);
            result = StartStudio(studio, command);
            if (SUCCEEDED(result))
                *effect = DROPEFFECT_COPY;
            return result;
        } catch (...) { return E_OUTOFMEMORY; }
    }

private:
    static bool FirstFolder(IDataObject* data, ComPtr<IShellItem>& item) noexcept
    {
        ComPtr<IShellItemArray> items;
        DWORD count = 0;
        SFGAOF flags = 0;
        constexpr SFGAOF wanted = SFGAO_FILESYSTEM | SFGAO_FOLDER | SFGAO_STREAM;
        return data && SUCCEEDED(SHCreateShellItemArrayFromDataObject(data, IID_PPV_ARGS(&items)))
            && SUCCEEDED(items->GetCount(&count)) && count == 1
            && SUCCEEDED(items->GetItemAt(0, &item))
            && SUCCEEDED(item->GetAttributes(wanted, &flags))
            && flags == (SFGAO_FILESYSTEM | SFGAO_FOLDER);
    }

    std::wstring archive_;
    bool eligible_ = false;
};

class Factory final : public RuntimeClass<RuntimeClassFlags<ClassicCom>, IClassFactory>, private Lifetime {
public:
    explicit Factory(REFCLSID clsid) : clsid_(clsid) {}

    IFACEMETHODIMP CreateInstance(IUnknown* outer, REFIID iid, void** instance) noexcept override
    {
        *instance = nullptr;
        if (outer)
            return CLASS_E_NOAGGREGATION;
        if (clsid_ == SnapshotDropId) {
            auto drop = Make<SnapshotDrop>();
            return drop ? drop.CopyTo(iid, instance) : E_OUTOFMEMORY;
        }
        auto command = Make<Command>(clsid_ == QuickId);
        return command ? command.CopyTo(iid, instance) : E_OUTOFMEMORY;
    }

    IFACEMETHODIMP LockServer(BOOL locked) noexcept override {
        if (locked) ++resident;
        else --resident;
        return S_OK;
    }

private:
    const CLSID clsid_;
};
}

BOOL WINAPI DllMain(HINSTANCE instance, DWORD reason, LPVOID)
{
    if (reason == DLL_PROCESS_ATTACH)
        module = instance;
    return TRUE;
}

extern "C" HRESULT WINAPI DllGetClassObject(REFCLSID clsid, REFIID iid, void** instance)
{
    *instance = nullptr;
    if (clsid != QuickId && clsid != OptionsId && clsid != SnapshotDropId)
        return CLASS_E_CLASSNOTAVAILABLE;
    auto factory = Make<Factory>(clsid);
    return factory ? factory.CopyTo(iid, instance) : E_OUTOFMEMORY;
}

extern "C" HRESULT WINAPI DllCanUnloadNow()
{
    return resident.load() == 0 ? S_OK : S_FALSE;
}
