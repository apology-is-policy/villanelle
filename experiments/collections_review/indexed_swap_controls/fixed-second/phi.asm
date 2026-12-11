


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000001f00 <swap_phi>:
    1f00:	48 8b 47 08          	mov    0x8(%rdi),%rax
    1f04:	48 39 f0             	cmp    %rsi,%rax
    1f07:	0f 96 c1             	setbe  %cl
    1f0a:	48 39 d0             	cmp    %rdx,%rax
    1f0d:	0f 96 c0             	setbe  %al
    1f10:	08 c8                	or     %cl,%al
    1f12:	48 39 d6             	cmp    %rdx,%rsi
    1f15:	74 3d                	je     1f54 <swap_phi+0x54>
    1f17:	84 c0                	test   %al,%al
    1f19:	75 39                	jne    1f54 <swap_phi+0x54>
    1f1b:	48 8b 07             	mov    (%rdi),%rax
    1f1e:	48 c1 e6 05          	shl    $0x5,%rsi
    1f22:	48 c1 e2 05          	shl    $0x5,%rdx
    1f26:	c5 f8 10 04 30       	vmovups (%rax,%rsi,1),%xmm0
    1f2b:	c5 f8 10 0c 10       	vmovups (%rax,%rdx,1),%xmm1
    1f30:	c5 f8 11 0c 30       	vmovups %xmm1,(%rax,%rsi,1)
    1f35:	c5 f8 11 04 10       	vmovups %xmm0,(%rax,%rdx,1)
    1f3a:	c5 f8 10 44 30 10    	vmovups 0x10(%rax,%rsi,1),%xmm0
    1f40:	c5 f8 10 4c 10 10    	vmovups 0x10(%rax,%rdx,1),%xmm1
    1f46:	c5 f8 11 4c 30 10    	vmovups %xmm1,0x10(%rax,%rsi,1)
    1f4c:	c5 f8 11 44 10 10    	vmovups %xmm0,0x10(%rax,%rdx,1)
    1f52:	31 c0                	xor    %eax,%eax
    1f54:	0f b6 c0             	movzbl %al,%eax
    1f57:	c3                   	ret

Disassembly of section .fini:
