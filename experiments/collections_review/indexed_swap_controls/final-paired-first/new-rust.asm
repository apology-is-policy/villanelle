


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

00000000000021b0 <rust_checked_swap>:
    21b0:	48 8b 47 08          	mov    0x8(%rdi),%rax
    21b4:	48 39 c6             	cmp    %rax,%rsi
    21b7:	0f 93 c1             	setae  %cl
    21ba:	48 39 c2             	cmp    %rax,%rdx
    21bd:	0f 93 c0             	setae  %al
    21c0:	08 c8                	or     %cl,%al
    21c2:	b8 01 00 00 00       	mov    $0x1,%eax
    21c7:	75 32                	jne    21fb <rust_checked_swap+0x4b>
    21c9:	31 c0                	xor    %eax,%eax
    21cb:	48 39 d6             	cmp    %rdx,%rsi
    21ce:	74 2b                	je     21fb <rust_checked_swap+0x4b>
    21d0:	48 8b 0f             	mov    (%rdi),%rcx
    21d3:	48 c1 e6 05          	shl    $0x5,%rsi
    21d7:	48 c1 e2 05          	shl    $0x5,%rdx
    21db:	c5 fc 10 04 31       	vmovups (%rcx,%rsi,1),%ymm0
    21e0:	c5 fc 11 44 24 d8    	vmovups %ymm0,-0x28(%rsp)
    21e6:	c5 fc 10 04 11       	vmovups (%rcx,%rdx,1),%ymm0
    21eb:	c5 fc 11 04 31       	vmovups %ymm0,(%rcx,%rsi,1)
    21f0:	c5 fc 10 44 24 d8    	vmovups -0x28(%rsp),%ymm0
    21f6:	c5 fc 11 04 11       	vmovups %ymm0,(%rcx,%rdx,1)
    21fb:	c5 f8 77             	vzeroupper
    21fe:	c3                   	ret

Disassembly of section .fini:
