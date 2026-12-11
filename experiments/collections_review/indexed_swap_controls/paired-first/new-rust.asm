


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000001c80 <rust_checked_swap>:
    1c80:	48 8b 47 08          	mov    0x8(%rdi),%rax
    1c84:	48 39 c6             	cmp    %rax,%rsi
    1c87:	0f 93 c1             	setae  %cl
    1c8a:	48 39 c2             	cmp    %rax,%rdx
    1c8d:	0f 93 c0             	setae  %al
    1c90:	08 c8                	or     %cl,%al
    1c92:	b8 01 00 00 00       	mov    $0x1,%eax
    1c97:	75 32                	jne    1ccb <rust_checked_swap+0x4b>
    1c99:	31 c0                	xor    %eax,%eax
    1c9b:	48 39 d6             	cmp    %rdx,%rsi
    1c9e:	74 2b                	je     1ccb <rust_checked_swap+0x4b>
    1ca0:	48 8b 0f             	mov    (%rdi),%rcx
    1ca3:	48 c1 e6 05          	shl    $0x5,%rsi
    1ca7:	48 c1 e2 05          	shl    $0x5,%rdx
    1cab:	c5 fc 10 04 31       	vmovups (%rcx,%rsi,1),%ymm0
    1cb0:	c5 fc 11 44 24 d8    	vmovups %ymm0,-0x28(%rsp)
    1cb6:	c5 fc 10 04 11       	vmovups (%rcx,%rdx,1),%ymm0
    1cbb:	c5 fc 11 04 31       	vmovups %ymm0,(%rcx,%rsi,1)
    1cc0:	c5 fc 10 44 24 d8    	vmovups -0x28(%rsp),%ymm0
    1cc6:	c5 fc 11 04 11       	vmovups %ymm0,(%rcx,%rdx,1)
    1ccb:	c5 f8 77             	vzeroupper
    1cce:	c3                   	ret

Disassembly of section .fini:
