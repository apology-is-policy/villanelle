


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000001d80 <swap_production>:
    1d80:	48 8b 47 08          	mov    0x8(%rdi),%rax
    1d84:	48 39 f0             	cmp    %rsi,%rax
    1d87:	0f 97 c1             	seta   %cl
    1d8a:	48 39 d0             	cmp    %rdx,%rax
    1d8d:	0f 97 c0             	seta   %al
    1d90:	20 c8                	and    %cl,%al
    1d92:	48 39 d6             	cmp    %rdx,%rsi
    1d95:	74 3b                	je     1dd2 <swap_production+0x52>
    1d97:	84 c0                	test   %al,%al
    1d99:	74 37                	je     1dd2 <swap_production+0x52>
    1d9b:	48 8b 0f             	mov    (%rdi),%rcx
    1d9e:	48 c1 e6 05          	shl    $0x5,%rsi
    1da2:	48 c1 e2 05          	shl    $0x5,%rdx
    1da6:	c5 f8 10 04 31       	vmovups (%rcx,%rsi,1),%xmm0
    1dab:	c5 f8 10 0c 11       	vmovups (%rcx,%rdx,1),%xmm1
    1db0:	c5 f8 11 0c 31       	vmovups %xmm1,(%rcx,%rsi,1)
    1db5:	c5 f8 11 04 11       	vmovups %xmm0,(%rcx,%rdx,1)
    1dba:	c5 f8 10 44 31 10    	vmovups 0x10(%rcx,%rsi,1),%xmm0
    1dc0:	c5 f8 10 4c 11 10    	vmovups 0x10(%rcx,%rdx,1),%xmm1
    1dc6:	c5 f8 11 4c 31 10    	vmovups %xmm1,0x10(%rcx,%rsi,1)
    1dcc:	c5 f8 11 44 11 10    	vmovups %xmm0,0x10(%rcx,%rdx,1)
    1dd2:	34 01                	xor    $0x1,%al
    1dd4:	0f b6 c0             	movzbl %al,%eax
    1dd7:	c3                   	ret

Disassembly of section .fini:
