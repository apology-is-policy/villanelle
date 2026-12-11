


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000001c20 <vn2_call_exchange>:
    1c20:	48 8b 47 08          	mov    0x8(%rdi),%rax
    1c24:	48 39 f0             	cmp    %rsi,%rax
    1c27:	0f 97 c1             	seta   %cl
    1c2a:	48 39 d0             	cmp    %rdx,%rax
    1c2d:	0f 97 c0             	seta   %al
    1c30:	20 c8                	and    %cl,%al
    1c32:	48 39 d6             	cmp    %rdx,%rsi
    1c35:	74 3b                	je     1c72 <vn2_call_exchange+0x52>
    1c37:	84 c0                	test   %al,%al
    1c39:	74 37                	je     1c72 <vn2_call_exchange+0x52>
    1c3b:	48 8b 0f             	mov    (%rdi),%rcx
    1c3e:	48 c1 e6 05          	shl    $0x5,%rsi
    1c42:	48 c1 e2 05          	shl    $0x5,%rdx
    1c46:	c5 f8 10 04 31       	vmovups (%rcx,%rsi,1),%xmm0
    1c4b:	c5 f8 10 0c 11       	vmovups (%rcx,%rdx,1),%xmm1
    1c50:	c5 f8 11 0c 31       	vmovups %xmm1,(%rcx,%rsi,1)
    1c55:	c5 f8 11 04 11       	vmovups %xmm0,(%rcx,%rdx,1)
    1c5a:	c5 f8 10 44 31 10    	vmovups 0x10(%rcx,%rsi,1),%xmm0
    1c60:	c5 f8 10 4c 11 10    	vmovups 0x10(%rcx,%rdx,1),%xmm1
    1c66:	c5 f8 11 4c 31 10    	vmovups %xmm1,0x10(%rcx,%rsi,1)
    1c6c:	c5 f8 11 44 11 10    	vmovups %xmm0,0x10(%rcx,%rdx,1)
    1c72:	34 01                	xor    $0x1,%al
    1c74:	0f b6 c0             	movzbl %al,%eax
    1c77:	c3                   	ret

Disassembly of section .fini:
