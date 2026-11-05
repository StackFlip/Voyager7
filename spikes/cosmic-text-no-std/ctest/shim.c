#include <stdlib.h>
#include <stdio.h>
void* ct_malloc(size_t n) { return malloc(n); }
void  ct_free(void* p) { free(p); }
void  ct_abort(void) { fputs("rust panic -> abort\n", stderr); abort(); }
void  rust_eh_personality(void) {}
void  _Unwind_Resume(void) { abort(); }
