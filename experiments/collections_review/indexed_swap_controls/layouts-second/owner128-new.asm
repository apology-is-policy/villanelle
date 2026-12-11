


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
    2245:	74 67                	je     22ae <vn2_call_exchange+0x7e>
    2247:	84 c0                	test   %al,%al
    2249:	75 63                	jne    22ae <vn2_call_exchange+0x7e>
    224b:	48 8b 07             	mov    (%rdi),%rax
    224e:	48 c1 e6 07          	shl    $0x7,%rsi
    2252:	48 c1 e2 07          	shl    $0x7,%rdx
    2256:	c5 f8 10 04 30       	vmovups (%rax,%rsi,1),%xmm0
    225b:	62 f1 7c 48 10 8c 30 	vmovups 0x10(%rax,%rsi,1),%zmm1
    2262:	10 00 00 00 
    2266:	c5 fc 10 54 30 50    	vmovups 0x50(%rax,%rsi,1),%ymm2
    226c:	c5 f8 10 5c 30 70    	vmovups 0x70(%rax,%rsi,1),%xmm3
    2272:	62 f1 7c 48 10 24 10 	vmovups (%rax,%rdx,1),%zmm4
    2279:	62 f1 7c 48 10 6c 10 	vmovups 0x40(%rax,%rdx,1),%zmm5
    2280:	01 
    2281:	62 f1 7c 48 11 6c 30 	vmovups %zmm5,0x40(%rax,%rsi,1)
    2288:	01 
    2289:	62 f1 7c 48 11 24 30 	vmovups %zmm4,(%rax,%rsi,1)
    2290:	c5 f8 11 04 10       	vmovups %xmm0,(%rax,%rdx,1)
    2295:	62 f1 7c 48 11 8c 10 	vmovups %zmm1,0x10(%rax,%rdx,1)
    229c:	10 00 00 00 
    22a0:	c5 fc 11 54 10 50    	vmovups %ymm2,0x50(%rax,%rdx,1)
    22a6:	c5 f8 11 5c 10 70    	vmovups %xmm3,0x70(%rax,%rdx,1)
    22ac:	31 c0                	xor    %eax,%eax
    22ae:	0f b6 c0             	movzbl %al,%eax
    22b1:	c5 f8 77             	vzeroupper
    22b4:	c3                   	ret

Disassembly of section .fini:
