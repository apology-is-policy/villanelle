


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000001da0 <vn2_call_exchange>:
    1da0:	48 8b 47 08          	mov    0x8(%rdi),%rax
    1da4:	48 39 f0             	cmp    %rsi,%rax
    1da7:	0f 96 c1             	setbe  %cl
    1daa:	48 39 d0             	cmp    %rdx,%rax
    1dad:	0f 96 c0             	setbe  %al
    1db0:	08 c8                	or     %cl,%al
    1db2:	48 39 d6             	cmp    %rdx,%rsi
    1db5:	74 55                	je     1e0c <vn2_call_exchange+0x6c>
    1db7:	84 c0                	test   %al,%al
    1db9:	75 51                	jne    1e0c <vn2_call_exchange+0x6c>
    1dbb:	48 8b 07             	mov    (%rdi),%rax
    1dbe:	48 c1 e6 06          	shl    $0x6,%rsi
    1dc2:	48 c1 e2 06          	shl    $0x6,%rdx
    1dc6:	c5 f8 10 04 30       	vmovups (%rax,%rsi,1),%xmm0
    1dcb:	c5 f8 10 0c 10       	vmovups (%rax,%rdx,1),%xmm1
    1dd0:	c5 f8 11 0c 30       	vmovups %xmm1,(%rax,%rsi,1)
    1dd5:	c5 f8 11 04 10       	vmovups %xmm0,(%rax,%rdx,1)
    1dda:	c5 fc 10 44 30 10    	vmovups 0x10(%rax,%rsi,1),%ymm0
    1de0:	c5 fc 10 4c 10 10    	vmovups 0x10(%rax,%rdx,1),%ymm1
    1de6:	c5 fc 11 4c 30 10    	vmovups %ymm1,0x10(%rax,%rsi,1)
    1dec:	c5 fc 11 44 10 10    	vmovups %ymm0,0x10(%rax,%rdx,1)
    1df2:	c5 f8 10 44 30 30    	vmovups 0x30(%rax,%rsi,1),%xmm0
    1df8:	c5 f8 10 4c 10 30    	vmovups 0x30(%rax,%rdx,1),%xmm1
    1dfe:	c5 f8 11 4c 30 30    	vmovups %xmm1,0x30(%rax,%rsi,1)
    1e04:	c5 f8 11 44 10 30    	vmovups %xmm0,0x30(%rax,%rdx,1)
    1e0a:	31 c0                	xor    %eax,%eax
    1e0c:	0f b6 c0             	movzbl %al,%eax
    1e0f:	c5 f8 77             	vzeroupper
    1e12:	c3                   	ret

Disassembly of section .fini:
