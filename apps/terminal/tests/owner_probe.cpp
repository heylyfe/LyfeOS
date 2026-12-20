#include <windows.h>

#include <array>
#include <iostream>
#include <string>

int wmain(int argc, wchar_t* argv[])
{
    for (int index = 0; index < argc; ++index) {
        std::wcout << L"argv[" << index << L"]=" << argv[index] << L'\n';
    }
    std::array<wchar_t, 32768> directory{};
    const auto length = GetCurrentDirectoryW(static_cast<DWORD>(directory.size()), directory.data());
    if (length == 0 || length >= directory.size()) {
        std::wcerr << L"cwd=<error>\n";
        return 1;
    }
    std::wcout << L"cwd=" << std::wstring(directory.data(), length) << L'\n';
    const std::array<const wchar_t*, 5> names{
        L"TERMINAL_TEST_GLOBAL",
        L"TERMINAL_TEST_PROFILE",
        L"TERMINAL_TEST_SESSION",
        L"TERMINAL_TEST_SHARED",
        L"TERMINAL_TEST_CASE",
    };
    for (const auto* name : names) {
        const auto required = GetEnvironmentVariableW(name, nullptr, 0);
        if (required == 0) {
            std::wcout << name << L"=<unset>\n";
            continue;
        }
        std::wstring value(required, L'\0');
        const auto written = GetEnvironmentVariableW(name, value.data(), required);
        if (written == 0 || written >= required) {
            std::wcout << name << L"=<error>\n";
            continue;
        }
        value.resize(written);
        std::wcout << name << L"=" << value << L'\n';
    }
    std::wcout << L"press Enter to close..." << std::endl;
    std::wcin.get();
    return 0;
}
