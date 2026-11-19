#include <windows.h>

/* Put these imports in the child IAT so this also checks descendant coverage. */
int main(int argc, char **argv) {
    HANDLE output = GetStdHandle(STD_OUTPUT_HANDLE);
    DWORD mode, written;
    CONSOLE_SCREEN_BUFFER_INFO info;
    if (!GetConsoleMode(output, &mode) || (mode & 4) ||
        !GetConsoleScreenBufferInfo(output, &info)) return 1;
    COORD position = { 4, info.dwCursorPosition.Y };
    if (argc > 1 && argv[1][0] == 'c') {
        if (!SetConsoleCursorPosition(output, position) ||
            !FillConsoleOutputCharacterW(output, L'C', 3, position, &written) ||
            !FillConsoleOutputAttribute(output, 10, 3, position, &written) ||
            !SetConsoleTextAttribute(output, 11) ||
            !SetConsoleCursorPosition(output, (COORD){7, position.Y}) ||
            !WriteConsoleW(output, L"CLASSIC\r\n", 9, &written, 0)) return 2;
    } else {
        if (!SetConsoleTextAttribute(output, 10) ||
            !WriteConsoleA(output, "BEFORE", 6, &written, 0) ||
            !WriteFile(output, "\033[38;2;17", 9, &written, 0) ||
            !WriteConsoleW(output, L";34;51mVT", 9, &written, 0) ||
            !GetConsoleMode(output, &mode) || (mode & 4) ||
            !SetConsoleTextAttribute(output, 12) ||
            !WriteConsoleA(output, "AFTER", 5, &written, 0) ||
            !SetConsoleCursorPosition(output, (COORD){18, position.Y}) ||
            !FillConsoleOutputCharacterW(output, L'Z', 2, (COORD){15, position.Y}, &written) ||
            !FillConsoleOutputAttribute(output, 14, 2, (COORD){15, position.Y}, &written) ||
            !WriteConsoleW(output, L"OK\r\n", 4, &written, 0)) return 3;
    }
    return 0;
}
