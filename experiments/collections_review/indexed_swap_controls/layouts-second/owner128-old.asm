


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000002230 <vn2_call_exchange>:
    2230:	48 8b 47 08          	mov    0x8(%rdi),%rax
    2234:	48 39 f0             	cmp    %rsi,%rax
    2237:	0f 96 c1             	setbe  %cl
    223a:	48 39 d0             	cmp    %rdx,%rax
    223d:	0f 96 c0             	setbe  %al
    2240:	08 c8                	or     %cl,%al
    2242:	48 39 d6             	cmp    %rdx,%rsi
    2245:	0f 84 81 00 00 00    	je     22cc <vn2_call_exchange+0x9c>
    224b:	84 c0                	test   %al,%al
    224d:	75 7d                	jne    22cc <vn2_call_exchange+0x9c>
    224f:	48 8b 07             	mov    (%rdi),%rax
    2252:	48 c1 e6 07          	shl    $0x7,%rsi
    2256:	48 c1 e2 07          	shl    $0x7,%rdx
    225a:	c5 f8 10 04 30       	vmovups (%rax,%rsi,1),%xmm0
    225f:	c5 f8 10 0c 10       	vmovups (%rax,%rdx,1),%xmm1
    2264:	c5 f8 11 0c 30       	vmovups %xmm1,(%rax,%rsi,1)
    2269:	c5 f8 11 04 10       	vmovups %xmm0,(%rax,%rdx,1)
    226e:	62 f1 7c 48 10 84 30 	vmovups 0x10(%rax,%rsi,1),%zmm0
    2275:	10 00 00 00 
    2279:	62 f1 7c 48 10 8c 10 	vmovups 0x10(%rax,%rdx,1),%zmm1
    2280:	10 00 00 00 
    2284:	62 f1 7c 48 11 8c 30 	vmovups %zmm1,0x10(%rax,%rsi,1)
    228b:	10 00 00 00 
    228f:	62 f1 7c 48 11 84 10 	vmovups %zmm0,0x10(%rax,%rdx,1)
    2296:	10 00 00 00 
    229a:	c5 fc 10 44 30 50    	vmovups 0x50(%rax,%rsi,1),%ymm0
    22a0:	c5 fc 10 4c 10 50    	vmovups 0x50(%rax,%rdx,1),%ymm1
    22a6:	c5 fc 11 4c 30 50    	vmovups %ymm1,0x50(%rax,%rsi,1)
    22ac:	c5 fc 11 44 10 50    	vmovups %ymm0,0x50(%rax,%rdx,1)
    22b2:	c5 f8 10 44 30 70    	vmovups 0x70(%rax,%rsi,1),%xmm0
    22b8:	c5 f8 10 4c 10 70    	vmovups 0x70(%rax,%rdx,1),%xmm1
    22be:	c5 f8 11 4c 30 70    	vmovups %xmm1,0x70(%rax,%rsi,1)
    22c4:	c5 f8 11 44 10 70    	vmovups %xmm0,0x70(%rax,%rdx,1)
    22ca:	31 c0                	xor    %eax,%eax
    22cc:	0f b6 c0             	movzbl %al,%eax
    22cf:	c5 f8 77             	vzeroupper
    22d2:	c3                   	ret

Disassembly of section .fini:
