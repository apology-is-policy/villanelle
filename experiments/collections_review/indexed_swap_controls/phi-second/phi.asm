


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000002480 <swap_phi>:
    2480:	48 8b 47 08          	mov    0x8(%rdi),%rax
    2484:	48 39 f0             	cmp    %rsi,%rax
    2487:	0f 96 c1             	setbe  %cl
    248a:	48 39 d0             	cmp    %rdx,%rax
    248d:	0f 96 c0             	setbe  %al
    2490:	08 c8                	or     %cl,%al
    2492:	48 39 d6             	cmp    %rdx,%rsi
    2495:	74 3d                	je     24d4 <swap_phi+0x54>
    2497:	84 c0                	test   %al,%al
    2499:	75 39                	jne    24d4 <swap_phi+0x54>
    249b:	48 8b 07             	mov    (%rdi),%rax
    249e:	48 c1 e6 05          	shl    $0x5,%rsi
    24a2:	48 c1 e2 05          	shl    $0x5,%rdx
    24a6:	c5 f8 10 04 30       	vmovups (%rax,%rsi,1),%xmm0
    24ab:	c5 f8 10 0c 10       	vmovups (%rax,%rdx,1),%xmm1
    24b0:	c5 f8 11 0c 30       	vmovups %xmm1,(%rax,%rsi,1)
    24b5:	c5 f8 11 04 10       	vmovups %xmm0,(%rax,%rdx,1)
    24ba:	c5 f8 10 44 30 10    	vmovups 0x10(%rax,%rsi,1),%xmm0
    24c0:	c5 f8 10 4c 10 10    	vmovups 0x10(%rax,%rdx,1),%xmm1
    24c6:	c5 f8 11 4c 30 10    	vmovups %xmm1,0x10(%rax,%rsi,1)
    24cc:	c5 f8 11 44 10 10    	vmovups %xmm0,0x10(%rax,%rdx,1)
    24d2:	31 c0                	xor    %eax,%eax
    24d4:	0f b6 c0             	movzbl %al,%eax
    24d7:	c3                   	ret

Disassembly of section .fini:
