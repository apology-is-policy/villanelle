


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
    1c35:	74 31                	je     1c68 <vn2_call_exchange+0x48>
    1c37:	84 c0                	test   %al,%al
    1c39:	75 2d                	jne    1c68 <vn2_call_exchange+0x48>
    1c3b:	48 8b 07             	mov    (%rdi),%rax
    1c3e:	48 c1 e6 05          	shl    $0x5,%rsi
    1c42:	48 c1 e2 05          	shl    $0x5,%rdx
    1c46:	c5 fc 10 04 30       	vmovups (%rax,%rsi,1),%ymm0
    1c4b:	c5 fc 11 44 24 d8    	vmovups %ymm0,-0x28(%rsp)
    1c51:	c5 fc 10 04 10       	vmovups (%rax,%rdx,1),%ymm0
    1c56:	c5 fc 11 04 30       	vmovups %ymm0,(%rax,%rsi,1)
    1c5b:	c5 fc 10 44 24 d8    	vmovups -0x28(%rsp),%ymm0
    1c61:	c5 fc 11 04 10       	vmovups %ymm0,(%rax,%rdx,1)
    1c66:	31 c0                	xor    %eax,%eax
    1c68:	0f b6 c0             	movzbl %al,%eax
    1c6b:	c5 f8 77             	vzeroupper
    1c6e:	c3                   	ret

Disassembly of section .fini:
