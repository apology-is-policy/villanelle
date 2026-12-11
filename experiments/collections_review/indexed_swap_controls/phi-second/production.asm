


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000002300 <swap_production>:
    2300:	48 8b 47 08          	mov    0x8(%rdi),%rax
    2304:	48 39 f0             	cmp    %rsi,%rax
    2307:	0f 97 c1             	seta   %cl
    230a:	48 39 d0             	cmp    %rdx,%rax
    230d:	0f 97 c0             	seta   %al
    2310:	20 c8                	and    %cl,%al
    2312:	48 39 d6             	cmp    %rdx,%rsi
    2315:	74 3b                	je     2352 <swap_production+0x52>
    2317:	84 c0                	test   %al,%al
    2319:	74 37                	je     2352 <swap_production+0x52>
    231b:	48 8b 0f             	mov    (%rdi),%rcx
    231e:	48 c1 e6 05          	shl    $0x5,%rsi
    2322:	48 c1 e2 05          	shl    $0x5,%rdx
    2326:	c5 f8 10 04 31       	vmovups (%rcx,%rsi,1),%xmm0
    232b:	c5 f8 10 0c 11       	vmovups (%rcx,%rdx,1),%xmm1
    2330:	c5 f8 11 0c 31       	vmovups %xmm1,(%rcx,%rsi,1)
    2335:	c5 f8 11 04 11       	vmovups %xmm0,(%rcx,%rdx,1)
    233a:	c5 f8 10 44 31 10    	vmovups 0x10(%rcx,%rsi,1),%xmm0
    2340:	c5 f8 10 4c 11 10    	vmovups 0x10(%rcx,%rdx,1),%xmm1
    2346:	c5 f8 11 4c 31 10    	vmovups %xmm1,0x10(%rcx,%rsi,1)
    234c:	c5 f8 11 44 11 10    	vmovups %xmm0,0x10(%rcx,%rdx,1)
    2352:	34 01                	xor    $0x1,%al
    2354:	0f b6 c0             	movzbl %al,%eax
    2357:	c3                   	ret

Disassembly of section .fini:
