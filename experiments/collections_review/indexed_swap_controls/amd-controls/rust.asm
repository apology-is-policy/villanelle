


Disassembly of section .init:

Disassembly of section .plt:

Disassembly of section .plt.got:

Disassembly of section .text:

0000000000002160 <rust_checked_swap>:
    2160:	48 8b 47 08          	mov    0x8(%rdi),%rax
    2164:	48 39 c6             	cmp    %rax,%rsi
    2167:	0f 93 c1             	setae  %cl
    216a:	48 39 c2             	cmp    %rax,%rdx
    216d:	0f 93 c0             	setae  %al
    2170:	08 c8                	or     %cl,%al
    2172:	b8 01 00 00 00       	mov    $0x1,%eax
    2177:	75 32                	jne    21ab <rust_checked_swap+0x4b>
    2179:	31 c0                	xor    %eax,%eax
    217b:	48 39 d6             	cmp    %rdx,%rsi
    217e:	74 2b                	je     21ab <rust_checked_swap+0x4b>
    2180:	48 8b 0f             	mov    (%rdi),%rcx
    2183:	48 c1 e6 05          	shl    $0x5,%rsi
    2187:	48 c1 e2 05          	shl    $0x5,%rdx
    218b:	c5 fc 10 04 31       	vmovups (%rcx,%rsi,1),%ymm0
    2190:	c5 fc 11 44 24 d8    	vmovups %ymm0,-0x28(%rsp)
    2196:	c5 fc 10 04 11       	vmovups (%rcx,%rdx,1),%ymm0
    219b:	c5 fc 11 04 31       	vmovups %ymm0,(%rcx,%rsi,1)
    21a0:	c5 fc 10 44 24 d8    	vmovups -0x28(%rsp),%ymm0
    21a6:	c5 fc 11 04 11       	vmovups %ymm0,(%rcx,%rdx,1)
    21ab:	c5 f8 77             	vzeroupper
    21ae:	c3                   	ret

Disassembly of section .fini:
