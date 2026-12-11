


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000002100 <swap_ordered_bytes>:
    2100:	48 8b 47 08          	mov    0x8(%rdi),%rax
    2104:	48 39 f0             	cmp    %rsi,%rax
    2107:	76 3d                	jbe    2146 <swap_ordered_bytes+0x46>
    2109:	48 39 d0             	cmp    %rdx,%rax
    210c:	76 38                	jbe    2146 <swap_ordered_bytes+0x46>
    210e:	48 39 d6             	cmp    %rdx,%rsi
    2111:	74 33                	je     2146 <swap_ordered_bytes+0x46>
    2113:	48 8b 0f             	mov    (%rdi),%rcx
    2116:	48 89 f7             	mov    %rsi,%rdi
    2119:	48 c1 e7 05          	shl    $0x5,%rdi
    211d:	49 89 d0             	mov    %rdx,%r8
    2120:	49 c1 e0 05          	shl    $0x5,%r8
    2124:	c5 fc 10 04 39       	vmovups (%rcx,%rdi,1),%ymm0
    2129:	c5 fc 11 44 24 d8    	vmovups %ymm0,-0x28(%rsp)
    212f:	c4 a1 7c 10 04 01    	vmovups (%rcx,%r8,1),%ymm0
    2135:	c5 fc 11 04 39       	vmovups %ymm0,(%rcx,%rdi,1)
    213a:	c5 fc 10 44 24 d8    	vmovups -0x28(%rsp),%ymm0
    2140:	c4 a1 7c 11 04 01    	vmovups %ymm0,(%rcx,%r8,1)
    2146:	48 39 d0             	cmp    %rdx,%rax
    2149:	0f 96 c1             	setbe  %cl
    214c:	48 39 f0             	cmp    %rsi,%rax
    214f:	0f 96 c0             	setbe  %al
    2152:	08 c8                	or     %cl,%al
    2154:	0f b6 c0             	movzbl %al,%eax
    2157:	c5 f8 77             	vzeroupper
    215a:	c3                   	ret

Disassembly of section .fini:
