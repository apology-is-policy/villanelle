


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000002040 <swap_split_bytes>:
    2040:	48 8b 47 08          	mov    0x8(%rdi),%rax
    2044:	48 39 f0             	cmp    %rsi,%rax
    2047:	0f 96 c1             	setbe  %cl
    204a:	48 39 d0             	cmp    %rdx,%rax
    204d:	0f 96 c0             	setbe  %al
    2050:	08 c8                	or     %cl,%al
    2052:	48 39 d6             	cmp    %rdx,%rsi
    2055:	74 2f                	je     2086 <swap_split_bytes+0x46>
    2057:	84 c0                	test   %al,%al
    2059:	75 2b                	jne    2086 <swap_split_bytes+0x46>
    205b:	48 8b 0f             	mov    (%rdi),%rcx
    205e:	48 c1 e6 05          	shl    $0x5,%rsi
    2062:	48 c1 e2 05          	shl    $0x5,%rdx
    2066:	c5 fc 10 04 31       	vmovups (%rcx,%rsi,1),%ymm0
    206b:	c5 fc 11 44 24 d8    	vmovups %ymm0,-0x28(%rsp)
    2071:	c5 fc 10 04 11       	vmovups (%rcx,%rdx,1),%ymm0
    2076:	c5 fc 11 04 31       	vmovups %ymm0,(%rcx,%rsi,1)
    207b:	c5 fc 10 44 24 d8    	vmovups -0x28(%rsp),%ymm0
    2081:	c5 fc 11 04 11       	vmovups %ymm0,(%rcx,%rdx,1)
    2086:	0f b6 c0             	movzbl %al,%eax
    2089:	c5 f8 77             	vzeroupper
    208c:	c3                   	ret

Disassembly of section .fini:
