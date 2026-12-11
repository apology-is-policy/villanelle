


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000001f30 <swap_original>:
    1f30:	48 8b 47 08          	mov    0x8(%rdi),%rax
    1f34:	48 39 f0             	cmp    %rsi,%rax
    1f37:	0f 97 c1             	seta   %cl
    1f3a:	48 39 d0             	cmp    %rdx,%rax
    1f3d:	0f 97 c0             	seta   %al
    1f40:	20 c8                	and    %cl,%al
    1f42:	48 39 d6             	cmp    %rdx,%rsi
    1f45:	74 3b                	je     1f82 <swap_original+0x52>
    1f47:	84 c0                	test   %al,%al
    1f49:	74 37                	je     1f82 <swap_original+0x52>
    1f4b:	48 8b 0f             	mov    (%rdi),%rcx
    1f4e:	48 c1 e6 05          	shl    $0x5,%rsi
    1f52:	48 c1 e2 05          	shl    $0x5,%rdx
    1f56:	c5 f8 10 04 31       	vmovups (%rcx,%rsi,1),%xmm0
    1f5b:	c5 f8 10 0c 11       	vmovups (%rcx,%rdx,1),%xmm1
    1f60:	c5 f8 11 0c 31       	vmovups %xmm1,(%rcx,%rsi,1)
    1f65:	c5 f8 11 04 11       	vmovups %xmm0,(%rcx,%rdx,1)
    1f6a:	c5 f8 10 44 31 10    	vmovups 0x10(%rcx,%rsi,1),%xmm0
    1f70:	c5 f8 10 4c 11 10    	vmovups 0x10(%rcx,%rdx,1),%xmm1
    1f76:	c5 f8 11 4c 31 10    	vmovups %xmm1,0x10(%rcx,%rsi,1)
    1f7c:	c5 f8 11 44 11 10    	vmovups %xmm0,0x10(%rcx,%rdx,1)
    1f82:	34 01                	xor    $0x1,%al
    1f84:	0f b6 c0             	movzbl %al,%eax
    1f87:	c3                   	ret

Disassembly of section .fini:
