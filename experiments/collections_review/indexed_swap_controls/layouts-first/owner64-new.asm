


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
    1db5:	74 49                	je     1e00 <vn2_call_exchange+0x60>
    1db7:	84 c0                	test   %al,%al
    1db9:	75 45                	jne    1e00 <vn2_call_exchange+0x60>
    1dbb:	48 8b 07             	mov    (%rdi),%rax
    1dbe:	48 c1 e6 06          	shl    $0x6,%rsi
    1dc2:	48 c1 e2 06          	shl    $0x6,%rdx
    1dc6:	c5 f8 10 04 30       	vmovups (%rax,%rsi,1),%xmm0
    1dcb:	c5 fc 10 4c 30 10    	vmovups 0x10(%rax,%rsi,1),%ymm1
    1dd1:	c5 f8 10 54 30 30    	vmovups 0x30(%rax,%rsi,1),%xmm2
    1dd7:	c5 fc 10 1c 10       	vmovups (%rax,%rdx,1),%ymm3
    1ddc:	c5 fc 10 64 10 20    	vmovups 0x20(%rax,%rdx,1),%ymm4
    1de2:	c5 fc 11 64 30 20    	vmovups %ymm4,0x20(%rax,%rsi,1)
    1de8:	c5 fc 11 1c 30       	vmovups %ymm3,(%rax,%rsi,1)
    1ded:	c5 f8 11 04 10       	vmovups %xmm0,(%rax,%rdx,1)
    1df2:	c5 fc 11 4c 10 10    	vmovups %ymm1,0x10(%rax,%rdx,1)
    1df8:	c5 f8 11 54 10 30    	vmovups %xmm2,0x30(%rax,%rdx,1)
    1dfe:	31 c0                	xor    %eax,%eax
    1e00:	0f b6 c0             	movzbl %al,%eax
    1e03:	c5 f8 77             	vzeroupper
    1e06:	c3                   	ret

Disassembly of section .fini:
