


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000002500 <swap_phi_bytes>:
    2500:	48 8b 47 08          	mov    0x8(%rdi),%rax
    2504:	48 39 f0             	cmp    %rsi,%rax
    2507:	0f 96 c1             	setbe  %cl
    250a:	48 39 d0             	cmp    %rdx,%rax
    250d:	0f 96 c0             	setbe  %al
    2510:	08 c8                	or     %cl,%al
    2512:	48 39 d6             	cmp    %rdx,%rsi
    2515:	74 31                	je     2548 <swap_phi_bytes+0x48>
    2517:	84 c0                	test   %al,%al
    2519:	75 2d                	jne    2548 <swap_phi_bytes+0x48>
    251b:	48 8b 07             	mov    (%rdi),%rax
    251e:	48 c1 e6 05          	shl    $0x5,%rsi
    2522:	48 c1 e2 05          	shl    $0x5,%rdx
    2526:	c5 fc 10 04 30       	vmovups (%rax,%rsi,1),%ymm0
    252b:	c5 fc 11 44 24 d8    	vmovups %ymm0,-0x28(%rsp)
    2531:	c5 fc 10 04 10       	vmovups (%rax,%rdx,1),%ymm0
    2536:	c5 fc 11 04 30       	vmovups %ymm0,(%rax,%rsi,1)
    253b:	c5 fc 10 44 24 d8    	vmovups -0x28(%rsp),%ymm0
    2541:	c5 fc 11 04 10       	vmovups %ymm0,(%rax,%rdx,1)
    2546:	31 c0                	xor    %eax,%eax
    2548:	0f b6 c0             	movzbl %al,%eax
    254b:	c5 f8 77             	vzeroupper
    254e:	c3                   	ret

Disassembly of section .fini:
