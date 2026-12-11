


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000001c80 <vn2_call_exchange>:
    1c80:	48 8b 47 08          	mov    0x8(%rdi),%rax
    1c84:	48 39 f0             	cmp    %rsi,%rax
    1c87:	0f 96 c1             	setbe  %cl
    1c8a:	48 39 d0             	cmp    %rdx,%rax
    1c8d:	0f 96 c0             	setbe  %al
    1c90:	08 c8                	or     %cl,%al
    1c92:	48 39 d6             	cmp    %rdx,%rsi
    1c95:	0f 84 89 00 00 00    	je     1d24 <vn2_call_exchange+0xa4>
    1c9b:	84 c0                	test   %al,%al
    1c9d:	0f 85 81 00 00 00    	jne    1d24 <vn2_call_exchange+0xa4>
    1ca3:	48 8b 07             	mov    (%rdi),%rax
    1ca6:	48 c1 e6 07          	shl    $0x7,%rsi
    1caa:	48 c1 e2 07          	shl    $0x7,%rdx
    1cae:	c5 f8 10 04 30       	vmovups (%rax,%rsi,1),%xmm0
    1cb3:	c5 f8 10 0c 10       	vmovups (%rax,%rdx,1),%xmm1
    1cb8:	c5 f8 11 0c 30       	vmovups %xmm1,(%rax,%rsi,1)
    1cbd:	c5 f8 11 04 10       	vmovups %xmm0,(%rax,%rdx,1)
    1cc2:	c5 fc 10 44 30 10    	vmovups 0x10(%rax,%rsi,1),%ymm0
    1cc8:	c5 fc 10 4c 10 10    	vmovups 0x10(%rax,%rdx,1),%ymm1
    1cce:	c5 fc 11 4c 30 10    	vmovups %ymm1,0x10(%rax,%rsi,1)
    1cd4:	c5 fc 11 44 10 10    	vmovups %ymm0,0x10(%rax,%rdx,1)
    1cda:	c5 fc 10 44 30 30    	vmovups 0x30(%rax,%rsi,1),%ymm0
    1ce0:	c5 fc 10 4c 10 30    	vmovups 0x30(%rax,%rdx,1),%ymm1
    1ce6:	c5 fc 11 4c 30 30    	vmovups %ymm1,0x30(%rax,%rsi,1)
    1cec:	c5 fc 11 44 10 30    	vmovups %ymm0,0x30(%rax,%rdx,1)
    1cf2:	c5 fc 10 44 30 50    	vmovups 0x50(%rax,%rsi,1),%ymm0
    1cf8:	c5 fc 10 4c 10 50    	vmovups 0x50(%rax,%rdx,1),%ymm1
    1cfe:	c5 fc 11 4c 30 50    	vmovups %ymm1,0x50(%rax,%rsi,1)
    1d04:	c5 fc 11 44 10 50    	vmovups %ymm0,0x50(%rax,%rdx,1)
    1d0a:	c5 f8 10 44 30 70    	vmovups 0x70(%rax,%rsi,1),%xmm0
    1d10:	c5 f8 10 4c 10 70    	vmovups 0x70(%rax,%rdx,1),%xmm1
    1d16:	c5 f8 11 4c 30 70    	vmovups %xmm1,0x70(%rax,%rsi,1)
    1d1c:	c5 f8 11 44 10 70    	vmovups %xmm0,0x70(%rax,%rdx,1)
    1d22:	31 c0                	xor    %eax,%eax
    1d24:	0f b6 c0             	movzbl %al,%eax
    1d27:	c5 f8 77             	vzeroupper
    1d2a:	c3                   	ret

Disassembly of section .fini:
