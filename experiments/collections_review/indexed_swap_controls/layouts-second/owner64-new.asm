


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000002290 <vn2_call_exchange>:
    2290:	48 8b 47 08          	mov    0x8(%rdi),%rax
    2294:	48 39 f0             	cmp    %rsi,%rax
    2297:	0f 96 c1             	setbe  %cl
    229a:	48 39 d0             	cmp    %rdx,%rax
    229d:	0f 96 c0             	setbe  %al
    22a0:	08 c8                	or     %cl,%al
    22a2:	48 39 d6             	cmp    %rdx,%rsi
    22a5:	74 41                	je     22e8 <vn2_call_exchange+0x58>
    22a7:	84 c0                	test   %al,%al
    22a9:	75 3d                	jne    22e8 <vn2_call_exchange+0x58>
    22ab:	48 8b 07             	mov    (%rdi),%rax
    22ae:	48 c1 e6 06          	shl    $0x6,%rsi
    22b2:	48 c1 e2 06          	shl    $0x6,%rdx
    22b6:	c5 f8 10 04 30       	vmovups (%rax,%rsi,1),%xmm0
    22bb:	c5 fc 10 4c 30 10    	vmovups 0x10(%rax,%rsi,1),%ymm1
    22c1:	c5 f8 10 54 30 30    	vmovups 0x30(%rax,%rsi,1),%xmm2
    22c7:	62 f1 7c 48 10 1c 10 	vmovups (%rax,%rdx,1),%zmm3
    22ce:	62 f1 7c 48 11 1c 30 	vmovups %zmm3,(%rax,%rsi,1)
    22d5:	c5 f8 11 04 10       	vmovups %xmm0,(%rax,%rdx,1)
    22da:	c5 fc 11 4c 10 10    	vmovups %ymm1,0x10(%rax,%rdx,1)
    22e0:	c5 f8 11 54 10 30    	vmovups %xmm2,0x30(%rax,%rdx,1)
    22e6:	31 c0                	xor    %eax,%eax
    22e8:	0f b6 c0             	movzbl %al,%eax
    22eb:	c5 f8 77             	vzeroupper
    22ee:	c3                   	ret

Disassembly of section .fini:
