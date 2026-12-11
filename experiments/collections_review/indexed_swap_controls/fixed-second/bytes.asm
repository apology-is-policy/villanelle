


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000001e00 <swap_bytes>:
    1e00:	48 8b 47 08          	mov    0x8(%rdi),%rax
    1e04:	48 39 f0             	cmp    %rsi,%rax
    1e07:	0f 97 c1             	seta   %cl
    1e0a:	48 39 d0             	cmp    %rdx,%rax
    1e0d:	0f 97 c0             	seta   %al
    1e10:	20 c8                	and    %cl,%al
    1e12:	48 39 d6             	cmp    %rdx,%rsi
    1e15:	74 2f                	je     1e46 <swap_bytes+0x46>
    1e17:	84 c0                	test   %al,%al
    1e19:	74 2b                	je     1e46 <swap_bytes+0x46>
    1e1b:	48 8b 0f             	mov    (%rdi),%rcx
    1e1e:	48 c1 e6 05          	shl    $0x5,%rsi
    1e22:	48 c1 e2 05          	shl    $0x5,%rdx
    1e26:	c5 fc 10 04 31       	vmovups (%rcx,%rsi,1),%ymm0
    1e2b:	c5 fc 11 44 24 d8    	vmovups %ymm0,-0x28(%rsp)
    1e31:	c5 fc 10 04 11       	vmovups (%rcx,%rdx,1),%ymm0
    1e36:	c5 fc 11 04 31       	vmovups %ymm0,(%rcx,%rsi,1)
    1e3b:	c5 fc 10 44 24 d8    	vmovups -0x28(%rsp),%ymm0
    1e41:	c5 fc 11 04 11       	vmovups %ymm0,(%rcx,%rdx,1)
    1e46:	34 01                	xor    $0x1,%al
    1e48:	0f b6 c0             	movzbl %al,%eax
    1e4b:	c5 f8 77             	vzeroupper
    1e4e:	c3                   	ret

Disassembly of section .fini:
