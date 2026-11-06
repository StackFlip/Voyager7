// core/alloc's compiler intrinsics require these C symbols. Implement them here
// rather than pulling in a CRT. The platform currently supports Windows x64 only.
// SAFETY: These routines follow the Windows x64 ABI, preserve RSI/RDI, and touch
// exactly the caller-provided ranges. REP cannot be optimized into a self-call.
core::arch::global_asm!(
    ".text",
    ".global memcpy",
    "memcpy:",
    "push rdi",
    "push rsi",
    "mov rax, rcx",
    "mov rdi, rcx",
    "mov rsi, rdx",
    "mov rcx, r8",
    "rep movsb",
    "pop rsi",
    "pop rdi",
    "ret",
    ".global memset",
    "memset:",
    "push rdi",
    "mov r9, rcx",
    "mov rdi, rcx",
    "mov eax, edx",
    "mov rcx, r8",
    "rep stosb",
    "mov rax, r9",
    "pop rdi",
    "ret",
);

// SAFETY: Overlapping moves run backwards when the destination follows the
// source, and otherwise reuse memcpy. Only volatile registers are modified.
core::arch::global_asm!(
    ".global memmove",
    "memmove:",
    "cmp rcx, rdx",
    "jbe memcpy",
    "mov rax, rcx",
    "test r8, r8",
    "jz 3f",
    "2:",
    "dec r8",
    "mov r9b, byte ptr [rdx + r8]",
    "mov byte ptr [rcx + r8], r9b",
    "test r8, r8",
    "jnz 2b",
    "3:",
    "ret",
);

// SAFETY: The caller provides two readable ranges of r8 bytes. Byte comparison
// returns the signed difference of the first unequal unsigned bytes.
core::arch::global_asm!(
    ".global memcmp",
    "memcmp:",
    "mov r9, rcx",
    "xor eax, eax",
    "test r8, r8",
    "jz 3f",
    "2:",
    "movzx eax, byte ptr [r9]",
    "movzx r10d, byte ptr [rdx]",
    "sub eax, r10d",
    "jnz 3f",
    "inc r9",
    "inc rdx",
    "dec r8",
    "jnz 2b",
    "3:",
    "ret",
);

// SAFETY: As required by strlen's C contract, the caller supplies a readable
// NUL-terminated byte string. The terminator bounds the scan.
core::arch::global_asm!(
    ".global strlen",
    "strlen:",
    "xor eax, eax",
    "2:",
    "cmp byte ptr [rcx + rax], 0",
    "je 3f",
    "inc rax",
    "jmp 2b",
    "3:",
    "ret",
);
