// SPDX-License-Identifier: GPL-3.0-or-later
#include <windows.h>

// UMU may redirect standard handles. Signal the driver beside the test EXE.
static void mark(const char *suffix) {
    char path[MAX_PATH];
    DWORD len = GetModuleFileNameA(NULL, path, MAX_PATH);
    if (!len || len >= MAX_PATH - lstrlenA(suffix))
        ExitProcess(6);
    lstrcatA(path, suffix);
    HANDLE file = CreateFileA(path, GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL);
    if (file == INVALID_HANDLE_VALUE)
        ExitProcess(6);
    CloseHandle(file);
}

int main(void) {
    HANDLE pipe = CreateFileA("\\\\.\\pipe\\DQXPenguinTest", GENERIC_READ | GENERIC_WRITE,
                              0, NULL, OPEN_EXISTING, 0, NULL);
    if (pipe == INVALID_HANDLE_VALUE)
        return 1;
    DWORD token, bytes, value, size = sizeof(value);
    BOOL ok = ReadFile(pipe, &token, sizeof(token), &bytes, NULL) && bytes == sizeof(token)
        && RegGetValueA(HKEY_CURRENT_USER, "Software\\DQXPenguinTest", "Token",
                        RRF_RT_REG_DWORD, NULL, &value, &size) == ERROR_SUCCESS
        && size == sizeof(value) && value == token
        && WriteFile(pipe, &value, sizeof(value), &bytes, NULL) && bytes == sizeof(value);
    CloseHandle(pipe);
    if (!ok)
        return 2;
    mark(".ok");
    return 0;
}
