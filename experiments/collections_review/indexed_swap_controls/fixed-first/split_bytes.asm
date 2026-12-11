


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000002400 <swap_split_bytes>:
    2400:	48 8b 47 08          	mov    0x8(%rdi),%rax
    2404:	48 39 f0             	cmp    %rsi,%rax
    2407:	0f 96 c1             	setbe  %cl
    240a:	48 39 d0             	cmp    %rdx,%rax
    240d:	0f 96 c0             	setbe  %al
    2410:	08 c8                	or     %cl,%al
    2412:	48 39 d6             	cmp    %rdx,%rsi
    2415:	74 2f                	je     2446 <swap_split_bytes+0x46>
    2417:	84 c0                	test   %al,%al
    2419:	75 2b                	jne    2446 <swap_split_bytes+0x46>
    241b:	48 8b 0f             	mov    (%rdi),%rcx
    241e:	48 c1 e6 05          	shl    $0x5,%rsi
    2422:	48 c1 e2 05          	shl    $0x5,%rdx
    2426:	c5 fc 10 04 31       	vmovups (%rcx,%rsi,1),%ymm0
    242b:	c5 fc 11 44 24 d8    	vmovups %ymm0,-0x28(%rsp)
    2431:	c5 fc 10 04 11       	vmovups (%rcx,%rdx,1),%ymm0
    2436:	c5 fc 11 04 31       	vmovups %ymm0,(%rcx,%rsi,1)
    243b:	c5 fc 10 44 24 d8    	vmovups -0x28(%rsp),%ymm0
    2441:	c5 fc 11 04 11       	vmovups %ymm0,(%rcx,%rdx,1)
    2446:	0f b6 c0             	movzbl %al,%eax
    2449:	c5 f8 77             	vzeroupper
    244c:	c3                   	ret

Disassembly of section .fini:
