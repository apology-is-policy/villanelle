0000000000003c40 <rust_lower>:
    3c40:	mov    rax,QWORD PTR [rdi+0x8]
    3c44:	test   rax,rax
    3c47:	je     3c95 <rust_lower+0x55>
    3c49:	mov    rcx,QWORD PTR [rdi]
    3c4c:	mov    esi,DWORD PTR [rsi]
    3c4e:	xor    edi,edi
    3c50:	cmp    rax,0x1
    3c54:	je     3c84 <rust_lower+0x44>
    3c56:	cs nop WORD PTR [rax+rax*1+0x0]
    3c60:	mov    r8,rdi
    3c63:	mov    r9,rax
    3c66:	shr    r9,1
    3c69:	add    rdi,r9
    3c6c:	mov    r10,rdi
    3c6f:	shl    r10,0x5
    3c73:	cmp    DWORD PTR [rcx+r10*1],esi
    3c77:	cmovae rdi,r8
    3c7b:	sub    rax,r9
    3c7e:	cmp    rax,0x1
    3c82:	ja     3c60 <rust_lower+0x20>
    3c84:	mov    rax,rdi
    3c87:	shl    rax,0x5
    3c8b:	cmp    DWORD PTR [rcx+rax*1],esi
    3c8e:	adc    rdi,0x0
    3c92:	mov    rax,rdi
    3c95:	mov    QWORD PTR [rdx],rax
    3c98:	xor    eax,eax
    3c9a:	ret
0000000000003ca0 <rust_upper>:
    3ca0:	mov    rax,QWORD PTR [rdi+0x8]
    3ca4:	test   rax,rax
    3ca7:	je     3cf5 <rust_upper+0x55>
    3ca9:	mov    rcx,QWORD PTR [rdi]
    3cac:	mov    esi,DWORD PTR [rsi]
    3cae:	xor    edi,edi
    3cb0:	cmp    rax,0x1
    3cb4:	je     3ce4 <rust_upper+0x44>
    3cb6:	cs nop WORD PTR [rax+rax*1+0x0]
    3cc0:	mov    r8,rdi
    3cc3:	mov    r9,rax
    3cc6:	shr    r9,1
    3cc9:	add    rdi,r9
    3ccc:	mov    r10,rdi
    3ccf:	shl    r10,0x5
    3cd3:	cmp    DWORD PTR [rcx+r10*1],esi
    3cd7:	cmova  rdi,r8
    3cdb:	sub    rax,r9
    3cde:	cmp    rax,0x1
    3ce2:	ja     3cc0 <rust_upper+0x20>
    3ce4:	mov    rax,rdi
    3ce7:	shl    rax,0x5
    3ceb:	cmp    esi,DWORD PTR [rcx+rax*1]
    3cee:	sbb    rdi,0xffffffffffffffff
    3cf2:	mov    rax,rdi
    3cf5:	mov    QWORD PTR [rdx],rax
    3cf8:	xor    eax,eax
    3cfa:	ret
0000000000003bb0 <rust_first>:
    3bb0:	push   r14
    3bb2:	push   rbx
    3bb3:	mov    rax,QWORD PTR [rdi]
    3bb6:	mov    r9,QWORD PTR [rdi+0x8]
    3bba:	mov    esi,DWORD PTR [rsi]
    3bbc:	mov    rdi,r9
    3bbf:	test   r9,r9
    3bc2:	je     3c03 <rust_first+0x53>
    3bc4:	xor    edi,edi
    3bc6:	cmp    r9,0x1
    3bca:	je     3bf4 <rust_first+0x44>
    3bcc:	mov    r10,r9
    3bcf:	nop
    3bd0:	mov    r11,rdi
    3bd3:	mov    rbx,r10
    3bd6:	shr    rbx,1
    3bd9:	add    rdi,rbx
    3bdc:	mov    r14,rdi
    3bdf:	shl    r14,0x5
    3be3:	cmp    DWORD PTR [rax+r14*1],esi
    3be7:	cmovae rdi,r11
    3beb:	sub    r10,rbx
    3bee:	cmp    r10,0x1
    3bf2:	ja     3bd0 <rust_first+0x20>
    3bf4:	mov    r10,rdi
    3bf7:	shl    r10,0x5
    3bfb:	cmp    DWORD PTR [rax+r10*1],esi
    3bff:	adc    rdi,0x0
    3c03:	test   rax,rax
    3c06:	je     3c27 <rust_first+0x77>
    3c08:	cmp    rdi,r9
    3c0b:	jae    3c27 <rust_first+0x77>
    3c0d:	mov    r9,rdi
    3c10:	shl    r9,0x5
    3c14:	add    rax,r9
    3c17:	cmp    DWORD PTR [rax],esi
    3c19:	jne    3c27 <rust_first+0x77>
    3c1b:	mov    QWORD PTR [rdx],rdi
    3c1e:	mov    QWORD PTR [rcx],rax
    3c21:	xor    eax,eax
    3c23:	pop    rbx
    3c24:	pop    r14
    3c26:	ret
    3c27:	mov    QWORD PTR [r8],rdi
    3c2a:	mov    eax,0x1
    3c2f:	pop    rbx
    3c30:	pop    r14
    3c32:	ret
0000000000003ae0 <plain_lower>:
    3ae0:	mov    rax,QWORD PTR [rdi+0x8]
    3ae4:	test   rax,rax
    3ae7:	je     3b07 <plain_lower+0x27>
    3ae9:	mov    rcx,QWORD PTR [rdi]
    3aec:	mov    esi,DWORD PTR [rsi]
    3aee:	cmp    rax,0x1
    3af2:	jne    3b0d <plain_lower+0x2d>
    3af4:	xor    edi,edi
    3af6:	mov    rax,rdi
    3af9:	shl    rax,0x5
    3afd:	cmp    DWORD PTR [rcx+rax*1],esi
    3b00:	adc    rdi,0x0
    3b04:	mov    rax,rdi
    3b07:	mov    QWORD PTR [rdx],rax
    3b0a:	xor    eax,eax
    3b0c:	ret
    3b0d:	xor    r8d,r8d
    3b10:	jmp    3b2c <plain_lower+0x4c>
    3b12:	data16 data16 data16 data16 cs nop WORD PTR [rax+rax*1+0x0]
    3b20:	sub    rax,r9
    3b23:	mov    r8,rdi
    3b26:	cmp    rax,0x1
    3b2a:	jbe    3af6 <plain_lower+0x16>
    3b2c:	mov    r9,rax
    3b2f:	shr    r9,1
    3b32:	lea    rdi,[r9+r8*1]
    3b36:	mov    r10,rdi
    3b39:	shl    r10,0x5
    3b3d:	cmp    DWORD PTR [rcx+r10*1],esi
    3b41:	jb     3b20 <plain_lower+0x40>
    3b43:	mov    rdi,r8
    3b46:	jmp    3b20 <plain_lower+0x40>
0000000000003b50 <plain_upper>:
    3b50:	mov    rax,QWORD PTR [rdi+0x8]
    3b54:	test   rax,rax
    3b57:	je     3b77 <plain_upper+0x27>
    3b59:	mov    rcx,QWORD PTR [rdi]
    3b5c:	mov    esi,DWORD PTR [rsi]
    3b5e:	xor    edi,edi
    3b60:	cmp    rax,0x1
    3b64:	jne    3b89 <plain_upper+0x39>
    3b66:	mov    rax,rdi
    3b69:	shl    rax,0x5
    3b6d:	cmp    esi,DWORD PTR [rcx+rax*1]
    3b70:	sbb    rdi,0xffffffffffffffff
    3b74:	mov    rax,rdi
    3b77:	mov    QWORD PTR [rdx],rax
    3b7a:	xor    eax,eax
    3b7c:	ret
    3b7d:	nop    DWORD PTR [rax]
    3b80:	sub    rax,r8
    3b83:	cmp    rax,0x1
    3b87:	jbe    3b66 <plain_upper+0x16>
    3b89:	mov    r8,rax
    3b8c:	shr    r8,1
    3b8f:	lea    r9,[r8+rdi*1]
    3b93:	mov    r10,r9
    3b96:	shl    r10,0x5
    3b9a:	cmp    DWORD PTR [rcx+r10*1],esi
    3b9e:	ja     3b80 <plain_upper+0x30>
    3ba0:	mov    rdi,r9
    3ba3:	jmp    3b80 <plain_upper+0x30>
0000000000003a40 <plain_first>:
    3a40:	push   r14
    3a42:	push   rbx
    3a43:	mov    rax,QWORD PTR [rdi]
    3a46:	mov    rdi,QWORD PTR [rdi+0x8]
    3a4a:	mov    esi,DWORD PTR [rsi]
    3a4c:	mov    r9,rdi
    3a4f:	test   rdi,rdi
    3a52:	je     3a6c <plain_first+0x2c>
    3a54:	cmp    rdi,0x1
    3a58:	jne    3a9c <plain_first+0x5c>
    3a5a:	xor    r9d,r9d
    3a5d:	mov    r10,r9
    3a60:	shl    r10,0x5
    3a64:	cmp    DWORD PTR [rax+r10*1],esi
    3a68:	adc    r9,0x0
    3a6c:	test   rax,rax
    3a6f:	je     3a90 <plain_first+0x50>
    3a71:	cmp    r9,rdi
    3a74:	jae    3a90 <plain_first+0x50>
    3a76:	mov    rdi,r9
    3a79:	shl    rdi,0x5
    3a7d:	add    rax,rdi
    3a80:	cmp    DWORD PTR [rax],esi
    3a82:	jne    3a90 <plain_first+0x50>
    3a84:	mov    QWORD PTR [rdx],r9
    3a87:	mov    QWORD PTR [rcx],rax
    3a8a:	xor    eax,eax
    3a8c:	pop    rbx
    3a8d:	pop    r14
    3a8f:	ret
    3a90:	mov    QWORD PTR [r8],r9
    3a93:	mov    eax,0x1
    3a98:	pop    rbx
    3a99:	pop    r14
    3a9b:	ret
    3a9c:	xor    r11d,r11d
    3a9f:	mov    r10,rdi
    3aa2:	jmp    3abc <plain_first+0x7c>
    3aa4:	data16 data16 cs nop WORD PTR [rax+rax*1+0x0]
    3ab0:	sub    r10,rbx
    3ab3:	mov    r11,r9
    3ab6:	cmp    r10,0x1
    3aba:	jbe    3a5d <plain_first+0x1d>
    3abc:	mov    rbx,r10
    3abf:	shr    rbx,1
    3ac2:	lea    r9,[rbx+r11*1]
    3ac6:	mov    r14,r9
    3ac9:	shl    r14,0x5
    3acd:	cmp    DWORD PTR [rax+r14*1],esi
    3ad1:	jb     3ab0 <plain_first+0x70>
    3ad3:	mov    r9,r11
    3ad6:	jmp    3ab0 <plain_first+0x70>
