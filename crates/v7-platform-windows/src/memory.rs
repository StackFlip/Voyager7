// Keep one strong provider. Zig compiler_rt exports weak fallback symbols.
// Test names are distinct from the host libc; Windows aliases supply the C ABI.
// SAFETY: These routines use the Windows x64 ABI, preserve nonvolatile registers,
// access only the provided ranges, and restore DF before returning.
core::arch::global_asm!(
    ".text",
    ".global v7_memcpy",
    "v7_memcpy:",
    "push rdi",
    "push rsi",
    "mov rax, rcx",
    "mov rdi, rcx",
    "mov rsi, rdx",
    "mov rcx, r8",
    "cld",
    "rep movsb",
    "pop rsi",
    "pop rdi",
    "ret",
    ".global v7_memmove",
    "v7_memmove:",
    "cmp rcx, rdx",
    "jbe v7_memcpy",
    "mov rax, rcx",
    "test r8, r8",
    "jz 2f",
    "push rdi",
    "push rsi",
    "lea rdi, [rcx + r8 - 1]",
    "lea rsi, [rdx + r8 - 1]",
    "mov rcx, r8",
    "std",
    "rep movsb",
    "cld",
    "pop rsi",
    "pop rdi",
    "2:",
    "ret",
    ".global v7_memset",
    "v7_memset:",
    "push rdi",
    "mov r9, rcx",
    "mov rdi, rcx",
    "mov eax, edx",
    "mov rcx, r8",
    "cld",
    "rep stosb",
    "mov rax, r9",
    "pop rdi",
    "ret",
    ".global v7_memcmp",
    "v7_memcmp:",
    "cmp r8, 8",
    "jb 3f",
    "2:",
    "mov rax, [rcx]",
    "mov r9, [rdx]",
    "cmp rax, r9",
    "jne 3f",
    "add rcx, 8",
    "add rdx, 8",
    "sub r8, 8",
    "cmp r8, 8",
    "jae 2b",
    "3:",
    "xor eax, eax",
    "test r8, r8",
    "jz 5f",
    "4:",
    "movzx eax, byte ptr [rcx]",
    "movzx r9d, byte ptr [rdx]",
    "sub eax, r9d",
    "jnz 5f",
    "inc rcx",
    "inc rdx",
    "dec r8",
    "jnz 4b",
    "5:",
    "ret",
    ".global v7_strlen",
    "v7_strlen:",
    "xor eax, eax",
    "2:",
    "cmp byte ptr [rcx + rax], 0",
    "je 3f",
    "inc rax",
    "jmp 2b",
    "3:",
    "ret",
);
#[cfg(windows)]
// SAFETY: Aliases have exactly the implementation ABI and contracts above.
core::arch::global_asm!(
    ".global memcpy",
    ".set memcpy, v7_memcpy",
    ".global memmove",
    ".set memmove, v7_memmove",
    ".global memset",
    ".set memset, v7_memset",
    ".global memcmp",
    ".set memcmp, v7_memcmp",
    ".global strlen",
    ".set strlen, v7_strlen",
);
unsafe extern "win64" {
    fn v7_memmove(target: *mut u8, source: *const u8, len: usize) -> *mut u8;
    fn v7_memcmp(left: *const u8, right: *const u8, len: usize) -> i32;
}
pub(crate) fn smoke_check() {
    for len in 0..64 {
        for source in 0..16 {
            for target in 0..16 {
                let original = core::array::from_fn::<_, 80, _>(|index| {
                    u8::try_from(index).unwrap_or_default()
                });
                let mut actual = original;
                let mut expected = original;
                for offset in 0..len {
                    if let (Some(output), Some(input)) = (
                        expected.get_mut(target + offset),
                        original.get(source + offset),
                    ) {
                        *output = *input;
                    }
                }
                // SAFETY: Each range fits in the 80-byte buffer, including overlapping ranges.
                unsafe {
                    assert_eq!(
                        v7_memmove(
                            actual.as_mut_ptr().add(target),
                            actual.as_ptr().add(source),
                            len
                        ),
                        actual.as_mut_ptr().add(target)
                    );
                }
                assert_eq!(actual, expected);
            }
        }
    }
    for len in 0..64 {
        let left = [128_u8; 64];
        let mut right = left;
        // SAFETY: Both arrays contain at least len bytes.
        unsafe {
            assert_eq!(v7_memcmp(left.as_ptr(), right.as_ptr(), len), 0);
        }
        for position in 0..len {
            if let Some(value) = right.get_mut(position) {
                *value = 255;
            }
            // SAFETY: Both arrays contain at least len bytes, including the differing byte.
            unsafe {
                assert!(v7_memcmp(left.as_ptr(), right.as_ptr(), len) < 0);
                assert!(v7_memcmp(right.as_ptr(), left.as_ptr(), len) > 0);
            }
            if let Some(value) = right.get_mut(position) {
                *value = 128;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn overlap_and_comparison() {
        super::smoke_check();
    }
}
