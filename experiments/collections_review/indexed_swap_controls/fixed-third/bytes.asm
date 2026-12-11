


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000002380 <swap_bytes>:
    2380:	48 8b 47 08          	mov    0x8(%rdi),%rax
    2384:	48 39 f0             	cmp    %rsi,%rax
    2387:	0f 97 c1             	seta   %cl
    238a:	48 39 d0             	cmp    %rdx,%rax
    238d:	0f 97 c0             	seta   %al
    2390:	20 c8                	and    %cl,%al
    2392:	48 39 d6             	cmp    %rdx,%rsi
    2395:	74 2f                	je     23c6 <swap_bytes+0x46>
    2397:	84 c0                	test   %al,%al
    2399:	74 2b                	je     23c6 <swap_bytes+0x46>
    239b:	48 8b 0f             	mov    (%rdi),%rcx
    239e:	48 c1 e6 05          	shl    $0x5,%rsi
    23a2:	48 c1 e2 05          	shl    $0x5,%rdx
    23a6:	c5 fc 10 04 31       	vmovups (%rcx,%rsi,1),%ymm0
    23ab:	c5 fc 11 44 24 d8    	vmovups %ymm0,-0x28(%rsp)
    23b1:	c5 fc 10 04 11       	vmovups (%rcx,%rdx,1),%ymm0
    23b6:	c5 fc 11 04 31       	vmovups %ymm0,(%rcx,%rsi,1)
    23bb:	c5 fc 10 44 24 d8    	vmovups -0x28(%rsp),%ymm0
    23c1:	c5 fc 11 04 11       	vmovups %ymm0,(%rcx,%rdx,1)
    23c6:	34 01                	xor    $0x1,%al
    23c8:	0f b6 c0             	movzbl %al,%eax
    23cb:	c5 f8 77             	vzeroupper
    23ce:	c3                   	ret

Disassembly of section .fini:
