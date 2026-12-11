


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
    1c95:	74 79                	je     1d10 <vn2_call_exchange+0x90>
    1c97:	84 c0                	test   %al,%al
    1c99:	75 75                	jne    1d10 <vn2_call_exchange+0x90>
    1c9b:	48 8b 07             	mov    (%rdi),%rax
    1c9e:	48 c1 e6 07          	shl    $0x7,%rsi
    1ca2:	48 c1 e2 07          	shl    $0x7,%rdx
    1ca6:	c5 f8 10 04 30       	vmovups (%rax,%rsi,1),%xmm0
    1cab:	c5 fc 10 4c 30 10    	vmovups 0x10(%rax,%rsi,1),%ymm1
    1cb1:	c5 fc 10 54 30 30    	vmovups 0x30(%rax,%rsi,1),%ymm2
    1cb7:	c5 fc 10 5c 30 50    	vmovups 0x50(%rax,%rsi,1),%ymm3
    1cbd:	c5 f8 10 64 30 70    	vmovups 0x70(%rax,%rsi,1),%xmm4
    1cc3:	c5 fc 10 2c 10       	vmovups (%rax,%rdx,1),%ymm5
    1cc8:	c5 fc 10 74 10 20    	vmovups 0x20(%rax,%rdx,1),%ymm6
    1cce:	c5 fc 10 7c 10 40    	vmovups 0x40(%rax,%rdx,1),%ymm7
    1cd4:	c5 7c 10 44 10 60    	vmovups 0x60(%rax,%rdx,1),%ymm8
    1cda:	c5 7c 11 44 30 60    	vmovups %ymm8,0x60(%rax,%rsi,1)
    1ce0:	c5 fc 11 7c 30 40    	vmovups %ymm7,0x40(%rax,%rsi,1)
    1ce6:	c5 fc 11 74 30 20    	vmovups %ymm6,0x20(%rax,%rsi,1)
    1cec:	c5 fc 11 2c 30       	vmovups %ymm5,(%rax,%rsi,1)
    1cf1:	c5 f8 11 04 10       	vmovups %xmm0,(%rax,%rdx,1)
    1cf6:	c5 fc 11 4c 10 10    	vmovups %ymm1,0x10(%rax,%rdx,1)
    1cfc:	c5 fc 11 54 10 30    	vmovups %ymm2,0x30(%rax,%rdx,1)
    1d02:	c5 fc 11 5c 10 50    	vmovups %ymm3,0x50(%rax,%rdx,1)
    1d08:	c5 f8 11 64 10 70    	vmovups %xmm4,0x70(%rax,%rdx,1)
    1d0e:	31 c0                	xor    %eax,%eax
    1d10:	0f b6 c0             	movzbl %al,%eax
    1d13:	c5 f8 77             	vzeroupper
    1d16:	c3                   	ret

Disassembly of section .fini:
