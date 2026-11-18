// Own x64 APC callback. No relocated addresses or imports: the parent supplies
// verified remote exports only after the loader reaches this rendezvous.
.text
.p2align 4
.global v7_apc_start
.global v7_apc_end
v7_apc_start:
    push rbx
    push rsi
    push rdi
    sub rsp, 32
    mov rbx, rcx
    mov dword ptr [rbx], 1
2:
    pause
    mov eax, dword ptr [rbx + 4]
    test eax, eax
    jz 2b
    cmp eax, 1
    jne 5f
    mov rcx, qword ptr [rbx + 24]
    call qword ptr [rbx + 8]
    test rax, rax
    jz 3f
    mov rcx, rax
    mov rdx, qword ptr [rbx + 32]
    call qword ptr [rbx + 16]
    test rax, rax
    jz 3f
    mov rcx, qword ptr [rbx + 40]
    call rax
3:
    mov dword ptr [rbx], 2
4:
    pause
    cmp dword ptr [rbx + 4], 1
    je 4b
5:
    mov rsi, qword ptr [rbx + 48]
    test rsi, rsi
    jz 6f
    mov rdi, qword ptr [rbx + 64]
    mov rcx, qword ptr [rbx + 56]
    xor edx, edx
    mov r8d, 0x8000
    call rsi
    mov rax, rsi
    mov rcx, rdi
    xor edx, edx
    mov r8d, 0x8000
    add rsp, 32
    pop rdi
    pop rsi
    pop rbx
    // Tail-call VirtualFree on our code page; return directly to APC dispatcher.
    jmp rax
6:
    add rsp, 32
    pop rdi
    pop rsi
    pop rbx
    ret
v7_apc_end:
