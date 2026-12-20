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

#define KEY "Software\\DQXPenguinTest"
#define PIPE "\\\\.\\pipe\\DQXPenguinTest"

static DWORD WINAPI deadline(void *unused) {
    (void)unused;
    Sleep(30000);
    ExitProcess(5);
}

int main(void) {
    DWORD token = GetTickCount() ^ GetCurrentProcessId(), bytes, reply;
    HKEY key;
    if (RegCreateKeyExA(HKEY_CURRENT_USER, KEY, 0, NULL, 0, KEY_SET_VALUE,
                        NULL, &key, NULL) != ERROR_SUCCESS)
        return 1;
    LSTATUS status = RegSetValueExA(key, "Token", 0, REG_DWORD,
                                   (BYTE *)&token, sizeof(token));
    RegCloseKey(key);
    if (status != ERROR_SUCCESS)
        return 2;

    HANDLE pipe = CreateNamedPipeA(PIPE, PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE |
                                   PIPE_WAIT, 1, 64, 64, 0, NULL);
    if (pipe == INVALID_HANDLE_VALUE)
        return 3;
    HANDLE timer = CreateThread(NULL, 0, deadline, NULL, 0, NULL);
    if (!timer)
        return 5;
    CloseHandle(timer);
    mark(".ready");
    BOOL ok = (ConnectNamedPipe(pipe, NULL) || GetLastError() == ERROR_PIPE_CONNECTED)
        && WriteFile(pipe, &token, sizeof(token), &bytes, NULL) && bytes == sizeof(token)
        && ReadFile(pipe, &reply, sizeof(reply), &bytes, NULL) && bytes == sizeof(reply)
        && reply == token;
    CloseHandle(pipe);
    RegDeleteKeyA(HKEY_CURRENT_USER, KEY);
    if (!ok)
        return 4;
    mark(".ok");
    return 0;
}
