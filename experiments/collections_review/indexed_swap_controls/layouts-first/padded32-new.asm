


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000001c20 <vn2_call_exchange>:
    1c20:	48 8b 47 08          	mov    0x8(%rdi),%rax
    1c24:	48 39 f0             	cmp    %rsi,%rax
    1c27:	0f 96 c1             	setbe  %cl
    1c2a:	48 39 d0             	cmp    %rdx,%rax
    1c2d:	0f 96 c0             	setbe  %al
    1c30:	08 c8                	or     %cl,%al
    1c32:	48 39 d6             	cmp    %rdx,%rsi
    1c35:	74 38                	je     1c6f <vn2_call_exchange+0x4f>
    1c37:	84 c0                	test   %al,%al
    1c39:	75 34                	jne    1c6f <vn2_call_exchange+0x4f>
    1c3b:	48 8b 07             	mov    (%rdi),%rax
    1c3e:	48 c1 e6 05          	shl    $0x5,%rsi
    1c42:	48 c1 e2 05          	shl    $0x5,%rdx
    1c46:	0f b6 0c 30          	movzbl (%rax,%rsi,1),%ecx
    1c4a:	c5 f8 10 44 30 08    	vmovups 0x8(%rax,%rsi,1),%xmm0
    1c50:	48 8b 7c 30 18       	mov    0x18(%rax,%rsi,1),%rdi
    1c55:	c5 fc 10 0c 10       	vmovups (%rax,%rdx,1),%ymm1
    1c5a:	c5 fc 11 0c 30       	vmovups %ymm1,(%rax,%rsi,1)
    1c5f:	48 89 7c 10 18       	mov    %rdi,0x18(%rax,%rdx,1)
    1c64:	c5 f8 11 44 10 08    	vmovups %xmm0,0x8(%rax,%rdx,1)
    1c6a:	88 0c 10             	mov    %cl,(%rax,%rdx,1)
    1c6d:	31 c0                	xor    %eax,%eax
    1c6f:	0f b6 c0             	movzbl %al,%eax
    1c72:	c5 f8 77             	vzeroupper
    1c75:	c3                   	ret

Disassembly of section .fini:
