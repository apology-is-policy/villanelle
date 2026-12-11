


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
    1c35:	74 3d                	je     1c74 <vn2_call_exchange+0x54>
    1c37:	84 c0                	test   %al,%al
    1c39:	75 39                	jne    1c74 <vn2_call_exchange+0x54>
    1c3b:	48 8b 07             	mov    (%rdi),%rax
    1c3e:	48 c1 e6 05          	shl    $0x5,%rsi
    1c42:	48 c1 e2 05          	shl    $0x5,%rdx
    1c46:	c5 f8 10 04 30       	vmovups (%rax,%rsi,1),%xmm0
    1c4b:	c5 f8 10 0c 10       	vmovups (%rax,%rdx,1),%xmm1
    1c50:	c5 f8 11 0c 30       	vmovups %xmm1,(%rax,%rsi,1)
    1c55:	c5 f8 11 04 10       	vmovups %xmm0,(%rax,%rdx,1)
    1c5a:	c5 f8 10 44 30 10    	vmovups 0x10(%rax,%rsi,1),%xmm0
    1c60:	c5 f8 10 4c 10 10    	vmovups 0x10(%rax,%rdx,1),%xmm1
    1c66:	c5 f8 11 4c 30 10    	vmovups %xmm1,0x10(%rax,%rsi,1)
    1c6c:	c5 f8 11 44 10 10    	vmovups %xmm0,0x10(%rax,%rdx,1)
    1c72:	31 c0                	xor    %eax,%eax
    1c74:	0f b6 c0             	movzbl %al,%eax
    1c77:	c3                   	ret

Disassembly of section .fini:
