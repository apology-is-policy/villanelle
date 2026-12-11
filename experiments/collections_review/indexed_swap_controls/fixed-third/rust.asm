


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000002550 <rust_checked_swap>:
    2550:	48 8b 47 08          	mov    0x8(%rdi),%rax
    2554:	48 39 c6             	cmp    %rax,%rsi
    2557:	0f 93 c1             	setae  %cl
    255a:	48 39 c2             	cmp    %rax,%rdx
    255d:	0f 93 c0             	setae  %al
    2560:	08 c8                	or     %cl,%al
    2562:	b8 01 00 00 00       	mov    $0x1,%eax
    2567:	75 32                	jne    259b <rust_checked_swap+0x4b>
    2569:	31 c0                	xor    %eax,%eax
    256b:	48 39 d6             	cmp    %rdx,%rsi
    256e:	74 2b                	je     259b <rust_checked_swap+0x4b>
    2570:	48 8b 0f             	mov    (%rdi),%rcx
    2573:	48 c1 e6 05          	shl    $0x5,%rsi
    2577:	48 c1 e2 05          	shl    $0x5,%rdx
    257b:	c5 fc 10 04 31       	vmovups (%rcx,%rsi,1),%ymm0
    2580:	c5 fc 11 44 24 d8    	vmovups %ymm0,-0x28(%rsp)
    2586:	c5 fc 10 04 11       	vmovups (%rcx,%rdx,1),%ymm0
    258b:	c5 fc 11 04 31       	vmovups %ymm0,(%rcx,%rsi,1)
    2590:	c5 fc 10 44 24 d8    	vmovups -0x28(%rsp),%ymm0
    2596:	c5 fc 11 04 11       	vmovups %ymm0,(%rcx,%rdx,1)
    259b:	c5 f8 77             	vzeroupper
    259e:	c3                   	ret

Disassembly of section .fini:
