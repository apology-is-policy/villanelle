


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000002280 <swap_original>:
    2280:	48 8b 47 08          	mov    0x8(%rdi),%rax
    2284:	48 39 f0             	cmp    %rsi,%rax
    2287:	0f 97 c1             	seta   %cl
    228a:	48 39 d0             	cmp    %rdx,%rax
    228d:	0f 97 c0             	seta   %al
    2290:	20 c8                	and    %cl,%al
    2292:	48 39 d6             	cmp    %rdx,%rsi
    2295:	74 3b                	je     22d2 <swap_original+0x52>
    2297:	84 c0                	test   %al,%al
    2299:	74 37                	je     22d2 <swap_original+0x52>
    229b:	48 8b 0f             	mov    (%rdi),%rcx
    229e:	48 c1 e6 05          	shl    $0x5,%rsi
    22a2:	48 c1 e2 05          	shl    $0x5,%rdx
    22a6:	c5 f8 10 04 31       	vmovups (%rcx,%rsi,1),%xmm0
    22ab:	c5 f8 10 0c 11       	vmovups (%rcx,%rdx,1),%xmm1
    22b0:	c5 f8 11 0c 31       	vmovups %xmm1,(%rcx,%rsi,1)
    22b5:	c5 f8 11 04 11       	vmovups %xmm0,(%rcx,%rdx,1)
    22ba:	c5 f8 10 44 31 10    	vmovups 0x10(%rcx,%rsi,1),%xmm0
    22c0:	c5 f8 10 4c 11 10    	vmovups 0x10(%rcx,%rdx,1),%xmm1
    22c6:	c5 f8 11 4c 31 10    	vmovups %xmm1,0x10(%rcx,%rsi,1)
    22cc:	c5 f8 11 44 11 10    	vmovups %xmm0,0x10(%rcx,%rdx,1)
    22d2:	34 01                	xor    $0x1,%al
    22d4:	0f b6 c0             	movzbl %al,%eax
    22d7:	c3                   	ret

Disassembly of section .fini:
