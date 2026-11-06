/* Test-only startup for the Windows 7 in-box CRT; never linked into lib-vt. */
#include <stdlib.h>
struct startup_info { int newmode; };
__declspec(dllimport) int __cdecl __getmainargs(int *, char ***, char ***, int, struct startup_info *);
int main(int, char **);
void mainCRTStartup(void) {
    int argc = 0;
    char **argv = NULL, **environment = NULL;
    struct startup_info startup = {0};
    if (__getmainargs(&argc, &argv, &environment, 0, &startup)) exit(2);
    exit(main(argc, argv));
}

/* GCC calls this constructor hook from main; this C harness has no constructors. */
void __main(void) {}
