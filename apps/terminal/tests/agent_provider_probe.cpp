#include <windows.h>

#include <iostream>
#include <string>

int wmain(int argc, wchar_t* argv[])
{
    if (argc < 2) {
        return 2;
    }
    const std::wstring mode(argv[1]);
    if (mode == L"--reply") {
        std::cout << "The fake local provider replied.\n$ echo copy-only\n";
        return 0;
    }
    if (mode == L"--fail") {
        std::cerr << "fake provider failure\n";
        return 7;
    }
    if (mode == L"--timeout") {
        Sleep(10000);
        std::cout << "late reply\n";
        return 0;
    }
    if (mode == L"--large") {
        std::cout << std::string(8192, 'x');
        return 0;
    }
    return 2;
}
